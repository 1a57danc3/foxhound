//! Step P0 of hardware ray tracing: a census of the programs that trace rays
//! (`VICTORY_HW_RT_CENSUS=1`, off by default; logging only, the translation is unchanged).
//! For each program with the GPU's node-test instructions (`image_bvh64_intersect_ray`,
//! `image_bvh_intersect_ray`) it says how many there are, the loops they sit in, whether such a
//! loop keeps a stack in shared memory, whether it samples a texture inside (a sign of
//! candidate processing, an alpha test, which a first stage of lifting leaves out), and how many
//! memory loads follow the loop (the reads a lifted query must account for). Programs are found
//! by the instruction alone.

use crate::ir::{Exit, Program};

/// Whether the census is asked for.
pub(super) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT_CENSUS").is_some_and(|v| v == "1"))
}

/// One loop holding node tests: its blocks (header..=latch, in program order) and what it holds.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct TraceLoop {
    pub header: usize,
    pub latch: usize,
    pub tests64: usize,
    pub tests32: usize,
    pub shared_ops: usize,
    pub samples: usize,
    pub loads_after: usize,
}

fn successors(exit: &Exit) -> Vec<usize> {
    match *exit {
        Exit::Jump(b) => vec![b],
        Exit::Branch { taken, not_taken } => vec![taken, not_taken],
        _ => Vec::new(),
    }
}

/// The loops of `p` that hold node tests: for each test, the innermost loop around it, a back
/// edge `latch -> header` with `header <= block <= latch` (blocks are in program order).
pub(super) fn trace_loops(p: &Program) -> Vec<TraceLoop> {
    let tests = |b: usize| -> (usize, usize) {
        p.blocks[b].insts.iter().fold((0, 0), |(a, c), i| match i.name() {
            "image_bvh64_intersect_ray" => (a + 1, c),
            "image_bvh_intersect_ray" => (a, c + 1),
            _ => (a, c),
        })
    };
    let back: Vec<(usize, usize)> = (0..p.blocks.len())
        .flat_map(|latch| successors(&p.blocks[latch].exit).into_iter().filter(move |&h| h <= latch).map(move |h| (h, latch)))
        .collect();
    let mut loops: Vec<TraceLoop> = Vec::new();
    for b in 0..p.blocks.len() {
        let (t64, t32) = tests(b);
        if t64 + t32 == 0 {
            continue;
        }
        let Some(&(header, latch)) = back.iter().filter(|&&(h, l)| h <= b && b <= l).min_by_key(|&&(h, l)| l - h) else {
            continue;
        };
        if loops.iter().any(|l| l.header == header && l.latch == latch) {
            continue;
        }
        let body = header..=latch;
        let (tests64, tests32) = body.clone().map(tests).fold((0, 0), |(a, c), (x, y)| (a + x, c + y));
        let names = || body.clone().flat_map(|k| p.blocks[k].insts.iter().map(|i| i.name()));
        let shared_ops = names().filter(|n| n.starts_with("ds_")).count();
        let samples = names().filter(|n| n.starts_with("image_sample") || n.starts_with("image_gather")).count();
        let loads_after = p.blocks[latch + 1..]
            .iter()
            .flat_map(|blk| blk.insts.iter())
            .filter(|i| {
                let n = i.name();
                n.starts_with("global_load") || n.starts_with("buffer_load") || n.starts_with("s_load") || n.starts_with("s_buffer_load")
            })
            .count();
        loops.push(TraceLoop { header, latch, tests64, tests32, shared_ops, samples, loads_after });
    }
    loops
}

/// The census line of a program with node tests, if the census is on and it has any.
pub(super) fn note(p: &Program, digest: &[u8; 16]) {
    if !on() {
        return;
    }
    let loops = trace_loops(p);
    let outside = p
        .blocks
        .iter()
        .flat_map(|b| b.insts.iter())
        .filter(|i| i.name().starts_with("image_bvh"))
        .count()
        .saturating_sub(loops.iter().map(|l| l.tests64 + l.tests32).sum());
    if loops.is_empty() && outside == 0 {
        return;
    }
    let id: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let described: Vec<String> = loops
        .iter()
        .map(|l| {
            let template = if l.tests64 > 0 && l.tests32 == 0 { "A?" } else if l.tests32 > 0 && l.tests64 == 0 { "B?" } else { "mixed" };
            let opaque = if l.samples == 0 { "opaque-only" } else { "samples inside (candidates?)" };
            format!(
                "loop {}..{}: tests {}x64 {}x32, shared ops {}, {opaque}, loads after {}, template {template}",
                l.header, l.latch, l.tests64, l.tests32, l.shared_ops, l.loads_after
            )
        })
        .collect();
    tracing::info!(program = %id, outside_loops = outside, "ray-tracing census: {}", described.join("; "));
}
