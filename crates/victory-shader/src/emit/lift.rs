//! Step P2 of hardware ray tracing: which traversal loops could become inline ray queries
//! ([`super::rayquery`]), recognised by their structure, and why not where not.
//! `VICTORY_HW_RT_LIFT=report` (off by default) prints one line per loop; nothing is lifted yet.
//!
//! A first stage takes only opaque-only loops of the first template: a natural loop holding the
//! GPU's 64-bit node test (`image_bvh64_intersect_ray`) and no 32-bit one, a stack it pushes and
//! pops in shared memory, no texture read inside (an alpha test would need candidate handling),
//! and an edge out of the loop. The loads after it that read what the loop wrote are counted:
//! each must be classified as a committed-hit field before a loop is lifted, so a loop with any
//! is reported as a candidate with that many reads to classify.

use crate::ir::{Exit, Program};

/// Whether the report is asked for.
pub(super) fn report() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_HW_RT_LIFT").is_ok_and(|v| v.trim() == "report"))
}

/// A block as the recogniser sees it: its instructions' names, successors and predecessors.
#[derive(Clone, Debug, Default)]
pub(super) struct BlockView {
    pub names: Vec<&'static str>,
    pub succs: Vec<usize>,
    pub preds: Vec<usize>,
    /// Loads (by position in `names`) whose address reads a value defined in the loop around:
    /// filled per loop by [`views`]' caller; for hand-written tests, set directly.
    /// (Not read yet: the recogniser takes the count through its `loop_reads` argument.)
    #[allow(dead_code)]
    pub loop_reads: usize,
}

/// Why a loop is not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// It holds a 32-bit node test (the second template, a later stage).
    SecondTemplate,
    /// No push and pop of a stack in shared memory (a stack in registers is not recognised yet).
    NoStack,
    /// A texture read inside: candidate (any-hit) processing, a later stage.
    NotOpaque,
    /// No edge leaves the loop.
    NoExit,
}

/// The verdict on one loop with node tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Recognised; `reads` loads after it read what it wrote and must be classified first.
    Candidate { header: usize, reads: usize },
    Not { header: usize, why: Why },
}

fn successors(exit: &Exit) -> Vec<usize> {
    match *exit {
        Exit::Jump(b) => vec![b],
        Exit::Branch { taken, not_taken } => vec![taken, not_taken],
        _ => Vec::new(),
    }
}

/// `p`'s blocks as the recogniser sees them (loop reads left 0: [`recognise`] counts them from
/// `p` itself when given it).
pub(super) fn views(p: &Program) -> Vec<BlockView> {
    p.blocks
        .iter()
        .map(|b| BlockView { names: b.insts.iter().map(|i| i.name()).collect(), succs: successors(&b.exit), preds: b.preds.clone(), loop_reads: 0 })
        .collect()
}

/// The natural loops of `blocks`: each header with its blocks (every block that reaches one of
/// its latches without passing it), back edges going to lower indices.
fn natural_loops(blocks: &[BlockView]) -> Vec<(usize, Vec<usize>)> {
    let mut latches: std::collections::BTreeMap<usize, Vec<usize>> = std::collections::BTreeMap::new();
    for (latch, b) in blocks.iter().enumerate() {
        for &h in &b.succs {
            if h <= latch {
                latches.entry(h).or_default().push(latch);
            }
        }
    }
    latches
        .into_iter()
        .map(|(header, latches)| {
            let mut inside = std::collections::BTreeSet::from([header]);
            let mut stack = latches;
            while let Some(b) = stack.pop() {
                if inside.insert(b) {
                    stack.extend(blocks[b].preds.iter().copied());
                }
            }
            (header, inside.into_iter().collect())
        })
        .collect()
}

/// The verdict on each innermost loop around a node test, in header order. `loop_reads(body)`:
/// the loads after the loop that read values it defined.
pub(super) fn recognise(blocks: &[BlockView], loop_reads: impl Fn(&[usize]) -> usize) -> Vec<Verdict> {
    let is_test = |n: &str| n == "image_bvh64_intersect_ray" || n == "image_bvh_intersect_ray";
    let loops = natural_loops(blocks);
    let mut chosen: Vec<usize> = Vec::new();
    for (b, view) in blocks.iter().enumerate() {
        if !view.names.iter().any(|n| is_test(n)) {
            continue;
        }
        if let Some(k) = (0..loops.len()).filter(|&k| loops[k].1.binary_search(&b).is_ok()).min_by_key(|&k| loops[k].1.len())
            && !chosen.contains(&k)
        {
            chosen.push(k);
        }
    }
    chosen.sort_unstable_by_key(|&k| loops[k].0);
    chosen
        .into_iter()
        .map(|k| {
            let (header, body) = (&loops[k].0, &loops[k].1);
            let header = *header;
            let names = || body.iter().flat_map(|&b| blocks[b].names.iter().copied());
            let not = |why| Verdict::Not { header, why };
            if names().any(|n| n == "image_bvh_intersect_ray") {
                return not(Why::SecondTemplate);
            }
            if names().any(|n| n.starts_with("image_sample") || n.starts_with("image_gather") || n.starts_with("image_load")) {
                return not(Why::NotOpaque);
            }
            let push = names().any(|n| n.starts_with("ds_write") || n.starts_with("ds_store"));
            let pop = names().any(|n| n.starts_with("ds_read") || n.starts_with("ds_load"));
            if !(push && pop) {
                return not(Why::NoStack);
            }
            let leaves = body.iter().any(|&b| blocks[b].succs.iter().any(|s| body.binary_search(s).is_err()));
            if !leaves {
                return not(Why::NoExit);
            }
            Verdict::Candidate { header, reads: loop_reads(body) }
        })
        .collect()
}

/// The report's lines for `p`, if asked for and it has node tests.
pub(super) fn note(p: &Program, digest: &[u8; 16]) {
    if !report() {
        return;
    }
    let blocks = views(p);
    let loop_reads = |body: &[usize]| -> usize {
        let mut written: std::collections::HashSet<_> = body
            .iter()
            .flat_map(|&b| p.blocks[b].insts.iter().flat_map(|i| i.writes.iter().map(|w| w.1)).chain(p.blocks[b].phis.iter().map(|ph| ph.value)))
            .collect();
        let last = *body.last().expect("a loop has its header");
        loop {
            let grown: Vec<_> = p.blocks[last + 1..]
                .iter()
                .flat_map(|b| b.phis.iter())
                .filter(|ph| !written.contains(&ph.value) && ph.args.iter().any(|a| written.contains(a)))
                .map(|ph| ph.value)
                .collect();
            if grown.is_empty() {
                break;
            }
            written.extend(grown);
        }
        p.blocks[last + 1..]
            .iter()
            .flat_map(|b| b.insts.iter())
            .filter(|i| {
                let n = i.name();
                (n.starts_with("global_load") || n.starts_with("buffer_load") || n.starts_with("s_load") || n.starts_with("s_buffer_load"))
                    && i.reads.iter().any(|r| written.contains(&r.1))
            })
            .count()
    };
    let verdicts = recognise(&blocks, loop_reads);
    if verdicts.is_empty() {
        return;
    }
    let id: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let said: Vec<String> = verdicts
        .iter()
        .map(|v| match v {
            Verdict::Candidate { header, reads } => format!("loop at {header}: candidate, {reads} reads after it to classify"),
            Verdict::Not { header, why } => format!("loop at {header}: not lifted ({why:?})"),
        })
        .collect();
    // (stderr, as the translator's other diagnostics.)
    eprintln!("ray-query lifting: program {id}: {}", said.join("; "));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blocks from names and successors; predecessors filled in.
    fn blocks(spec: &[(&[&'static str], &[usize])]) -> Vec<BlockView> {
        let mut out: Vec<BlockView> = spec.iter().map(|(n, s)| BlockView { names: n.to_vec(), succs: s.to_vec(), ..Default::default() }).collect();
        for b in 0..out.len() {
            for s in out[b].succs.clone() {
                out[s].preds.push(b);
            }
        }
        out
    }

    const TEST64: &str = "image_bvh64_intersect_ray";

    #[test]
    fn a_stack_walk_with_one_node_test_and_an_exit_is_a_candidate() {
        // 0: set up; 1: pop, test, push, back to 1 or out to 2; 2: after.
        let b = blocks(&[(&["s_mov_b32"], &[1]), (&["ds_read_b32", TEST64, "ds_write_b32"], &[1, 2]), (&["global_load_dword"], &[])]);
        assert_eq!(recognise(&b, |_| 1), [Verdict::Candidate { header: 1, reads: 1 }]);
    }

    #[test]
    fn a_continue_is_one_loop() {
        // Two back edges to header 1 (from 2 and 3): one loop, one verdict.
        let b = blocks(&[
            (&[], &[1]),
            (&["ds_read_b32", TEST64], &[2, 3]),
            (&["ds_write_b32"], &[1, 3]),
            (&[], &[1, 4]),
            (&[], &[]),
        ]);
        assert_eq!(recognise(&b, |_| 0), [Verdict::Candidate { header: 1, reads: 0 }]);
    }

    #[test]
    fn what_is_not_taken_says_why() {
        let second = blocks(&[(&[], &[1]), (&["ds_read_b32", "image_bvh_intersect_ray", "ds_write_b32"], &[1, 2]), (&[], &[])]);
        assert_eq!(recognise(&second, |_| 0), [Verdict::Not { header: 1, why: Why::SecondTemplate }]);
        let alpha = blocks(&[(&[], &[1]), (&["ds_read_b32", TEST64, "image_sample_lz", "ds_write_b32"], &[1, 2]), (&[], &[])]);
        assert_eq!(recognise(&alpha, |_| 0), [Verdict::Not { header: 1, why: Why::NotOpaque }]);
        let registers = blocks(&[(&[], &[1]), (&[TEST64, "v_mov_b32"], &[1, 2]), (&[], &[])]);
        assert_eq!(recognise(&registers, |_| 0), [Verdict::Not { header: 1, why: Why::NoStack }]);
        let endless = blocks(&[(&[], &[1]), (&["ds_read_b32", TEST64, "ds_write_b32"], &[1])]);
        assert_eq!(recognise(&endless, |_| 0), [Verdict::Not { header: 1, why: Why::NoExit }]);
    }

    #[test]
    fn a_node_test_outside_any_loop_gives_no_verdict() {
        let b = blocks(&[(&[TEST64], &[1]), (&[], &[])]);
        assert!(recognise(&b, |_| 0).is_empty());
    }
}
