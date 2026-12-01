//! Hardware ray tracing on the host card (`VICTORY_HW_RT=1`, off by default): the platform
//! builder library's calls become host DXR structures, keyed by the console structure's address.
//! Step P1 (structures built beside the title's own library, which still runs) of the private plan.
//!
//! This module holds the rules that do not depend on what a run shows: whether the card can (DXR
//! tier 1.1 and shader model 6.5, said once with the reason), the structures' budget per card
//! tier and vendor, the sizes told to the title, the registry of host structures by console
//! address, and which may go when the budget is passed (never one a live top level names). The
//! builds themselves are recorded by the callers (the library's interposer), at the title's
//! place in its list.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Whether hardware ray tracing is asked for (`VICTORY_HW_RT=1`). Whether the card can do it is
/// [`card_can`].
pub fn asked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT").is_some_and(|v| v == "1"))
}

/// What the card offers for it: its ray-tracing tier (10 for 1.0, 11 for 1.1) and highest shader
/// model (0x65 for 6.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardCaps {
    pub tier: u32,
    pub shader_model: u32,
}

/// Whether a card with `caps` can take the route; else why not (said once at start, and the
/// route stays off: the title's own path runs).
pub fn card_can(caps: CardCaps) -> Result<(), &'static str> {
    if caps.tier < 11 {
        return Err("the card has no DXR tier 1.1 (inline ray queries)");
    }
    if caps.shader_model < 0x65 {
        return Err("the card's driver offers no shader model 6.5");
    }
    Ok(())
}

/// What [`start`] decided: whether the route runs, and the structures' budget in bytes.
static STARTED: std::sync::OnceLock<(bool, u64)> = std::sync::OnceLock::new();

/// At the host device's creation, with the route asked for: whether the card can take it
/// (`caps`: the ray-tracing tier as 10/11 and the shader model), and the budget from its maker and
/// memory of its own (`card`: PCI vendor id, bytes; `None` for a software adapter, which cannot).
/// Said once either way; a device made again later keeps the first decision.
pub(crate) fn start(caps: CardCaps, card: Option<(u32, u64)>) {
    let decided = match (card_can(caps), card) {
        (Ok(()), Some((vendor, own))) => {
            let vendor = vendor_of(vendor);
            // (Own memory stands for DXGI's local budget until the first memory line: about
            // 0.92 of it, so the tier comes out the same.)
            let budget = budget(own / 100 * 92, vendor);
            tracing::info!(?vendor, budget_mb = budget >> 20, "hardware ray tracing: on (VICTORY_HW_RT); structures' budget");
            (true, budget)
        }
        (Ok(()), None) => {
            tracing::warn!("hardware ray tracing asked for, but no card was chosen for the device: off");
            (false, 0)
        }
        (Err(why), _) => {
            tracing::warn!(tier = caps.tier, "hardware ray tracing asked for, but {why}: off, the title's own path runs");
            (false, 0)
        }
    };
    let _ = STARTED.set(decided);
}

/// Whether hardware ray tracing runs (asked for, and the card can).
pub fn enabled() -> bool {
    STARTED.get().is_some_and(|s| s.0)
}

/// The structures' budget in bytes (0 when the route does not run).
pub fn budget_bytes() -> u64 {
    STARTED.get().map_or(0, |s| s.1)
}

/// The maker of a PCI vendor id.
pub fn vendor_of(id: u32) -> Vendor {
    match id {
        0x10de => Vendor::Nvidia,
        0x1002 | 0x1022 => Vendor::Amd,
        0x8086 => Vendor::Intel,
        _ => Vendor::Other,
    }
}

/// The card's maker, for the structures' budget (AMD's take about twice the bytes per triangle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Other,
}

/// The structures' budget in bytes: structures, build scratch and compaction temporaries
/// together, inside the card's local budget `local` (bytes, DXGI). By tier: 6, 8, 12 and 16 GB
/// cards (the private plan's table), never more than 12% of the local budget.
pub fn budget(local: u64, vendor: Vendor) -> u64 {
    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;
    let (nvidia, amd) = match local {
        l if l < 7 * GB => (256 * MB, 384 * MB),
        l if l < 10 * GB => (384 * MB, 640 * MB),
        l if l < 14 * GB => (768 * MB, 1228 * MB),
        _ => (1536 * MB, 2048 * MB),
    };
    let tier = if vendor == Vendor::Amd { amd } else { nvidia };
    tier.min(local / 100 * 12)
}

/// What the title is told a structure takes (its prebuild's result size, or the compacted size
/// written at a build): the console's own size, at least 256 and a multiple of 256. Never the
/// host's: the title places its own memory by it, and the host structure lives in ours.
pub fn safe_size(console: u64) -> u64 {
    console.max(256).next_multiple_of(256)
}

/// A host structure's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Top,
    Bottom,
}

/// What the registry keeps of a host structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    /// Bytes it holds of the budget (the structure; its scratch is counted while a build runs).
    pub bytes: u64,
    /// The frame a top level last named it (bottom levels), or it was built (top levels).
    pub named: u64,
    /// Of a top level: the bottom levels (console addresses) its instances name.
    pub names: BTreeSet<u64>,
}

/// The host structures by console address, with the bytes they hold.
#[derive(Default, Debug)]
pub struct Registry {
    entries: BTreeMap<u64, Entry>,
    bytes: u64,
}

impl Registry {
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn get(&self, console: u64) -> Option<&Entry> {
        self.entries.get(&console)
    }

    /// A structure built (again) at `console`: it takes the place of what was there.
    pub fn built(&mut self, console: u64, kind: Kind, bytes: u64, frame: u64, names: BTreeSet<u64>) {
        if let Some(old) = self.entries.remove(&console) {
            self.bytes -= old.bytes;
        }
        if kind == Kind::Top {
            for b in &names {
                if let Some(e) = self.entries.get_mut(b) {
                    e.named = frame;
                }
            }
        }
        self.bytes += bytes;
        self.entries.insert(console, Entry { kind, bytes, named: frame, names });
    }

    /// The title let the memory at `console` go: its structure goes with it.
    pub fn gone(&mut self, console: u64) -> Option<Entry> {
        let e = self.entries.remove(&console)?;
        self.bytes -= e.bytes;
        Some(e)
    }

    /// Whether the top level at `console` names a bottom level the registry no longer holds
    /// (evicted, or its memory let go): such a top level is rebuilt, or its instances masked,
    /// before any query is bound to it.
    pub fn stale(&self, console: u64) -> bool {
        self.entries.get(&console).is_some_and(|e| e.kind == Kind::Top && e.names.iter().any(|b| !self.entries.contains_key(b)))
    }

    /// The bottom levels that may go to bring the registry under `budget`: never one a live top
    /// level names (`live`: the top levels built this frame or still in flight), least recently
    /// named first, down to 90% of the budget, at most `most` of them.
    pub fn to_evict(&self, budget: u64, live: &[u64], most: usize) -> Vec<u64> {
        if self.bytes <= budget {
            return Vec::new();
        }
        let named: BTreeSet<u64> = live.iter().filter_map(|t| self.entries.get(t)).flat_map(|e| e.names.iter().copied()).collect();
        let mut free: Vec<(u64, u64, u64)> = self
            .entries
            .iter()
            .filter(|(a, e)| e.kind == Kind::Bottom && !named.contains(a))
            .map(|(&a, e)| (e.named, a, e.bytes))
            .collect();
        free.sort_unstable();
        let target = budget / 10 * 9;
        let mut left = self.bytes;
        let mut out = Vec::new();
        for (_, a, bytes) in free {
            if left <= target || out.len() >= most {
                break;
            }
            left -= bytes;
            out.push(a);
        }
        out
    }
}

/// One triangle geometry of a bottom level, as the title gave it (console addresses).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub flags: u32,
    pub transform: u64,
    pub index_format: u32,
    pub vertex_format: u32,
    pub index_count: u32,
    pub vertex_count: u32,
    pub index_buffer: u64,
    pub vertex_buffer: u64,
    pub vertex_stride: u64,
}

/// What a build was asked with: a top level's instance descriptions (console address and count),
/// or a bottom level's geometries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inputs {
    Top { instances: u64, count: u32, flags: u32 },
    Bottom { geometries: Vec<Geometry>, flags: u32 },
}

/// The DXR build flag a refit's source must have been built with.
pub const ALLOW_UPDATE: u32 = 0x1;
/// The DXR build flag of a refit.
pub const PERFORM_UPDATE: u32 = 0x20;

/// The builds asked for and their inputs, until their frame.
#[derive(Default)]
struct Asked {
    backlog: Backlog,
    inputs: BTreeMap<(u64, bool), Inputs>,
    /// Calls seen by kind: builds, refits, copies, rehydrates, dropped (inputs that cannot be read).
    seen: [u64; 5],
}

static ASKED: std::sync::Mutex<Option<Asked>> = std::sync::Mutex::new(None);

fn asked_state<T>(f: impl FnOnce(&mut Asked) -> T) -> T {
    let mut a = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    f(a.get_or_insert_with(Asked::default))
}

/// The title's library was asked to build `dest` from `inputs` (`postbuild`: it asked for
/// postbuild information too): kept for its frame. Only while the route runs.
pub fn asked_build(dest: u64, inputs: Inputs, postbuild: bool) {
    if !enabled() {
        return;
    }
    let (kind, flags, input_bytes) = match &inputs {
        Inputs::Top { count, flags, .. } => (Kind::Top, *flags, u64::from(*count) * 64),
        Inputs::Bottom { geometries, flags } => (
            Kind::Bottom,
            *flags,
            geometries.iter().map(|g| u64::from(g.vertex_count) * g.vertex_stride + u64::from(g.index_count) * 4).sum(),
        ),
    };
    let refit = flags & PERFORM_UPDATE != 0;
    asked_state(|a| {
        a.seen[usize::from(refit)] += 1;
        a.backlog.ask(Request { console: dest, kind, input_bytes, refit, postbuild });
        a.inputs.insert((dest, refit), inputs);
    });
}

/// The title's library was asked to copy `source` to `dest` (`mode` 1: compact).
pub fn asked_copy(dest: u64, source: u64, mode: u32) {
    if !enabled() {
        return;
    }
    let _ = (dest, source, mode);
    asked_state(|a| a.seen[2] += 1);
}

/// A shipped structure is to be unpacked at `dest` (its inputs follow from the census).
pub fn asked_rehydrate(dest: u64) {
    if !enabled() {
        return;
    }
    let _ = dest;
    asked_state(|a| a.seen[3] += 1);
}

/// A build's inputs could not be read (said in the five-second line).
pub fn dropped() {
    asked_state(|a| a.seen[4] += 1);
}

/// For the five-second line: builds, refits, copies, rehydrates and dropped calls so far, and the
/// builds waiting.
pub fn seen() -> ([u64; 5], usize) {
    asked_state(|a| (a.seen, a.backlog.len()))
}

/// The counts at the last line, to say what came since.
static LAST_SEEN: std::sync::Mutex<[u64; 5]> = std::sync::Mutex::new([0; 5]);

/// The five-second line while the route runs: the builder library's calls since the last line
/// (builds, refits, copies, rehydrates, dropped) and the builds waiting.
pub(crate) fn line() {
    if !enabled() {
        return;
    }
    let (now, waiting) = seen();
    let mut last = LAST_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let d: [u64; 5] = std::array::from_fn(|i| now[i] - last[i]);
    *last = now;
    if d.iter().all(|&n| n == 0) && waiting == 0 {
        return;
    }
    tracing::info!(
        builds = d[0],
        refits = d[1],
        copies = d[2],
        rehydrates = d[3],
        dropped = d[4],
        waiting,
        budget_mb = budget_bytes() >> 20,
        "hardware ray tracing: the builder library's calls since the last line"
    );
}

/// A build asked for, waiting for its frame (the per-frame caps keep a submission well inside
/// Windows' 2 s limit).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub console: u64,
    pub kind: Kind,
    /// Bytes of its inputs (vertices and indices, or instances).
    pub input_bytes: u64,
    /// A refit of the structure there (same geometry count and flags, ALLOW_UPDATE on the source).
    pub refit: bool,
    /// The title asked for postbuild information: never deferred.
    pub postbuild: bool,
}

/// The builds waiting, in the order first asked; a newer request for the same structure takes
/// the older one's place.
#[derive(Default, Debug)]
pub struct Backlog {
    waiting: VecDeque<Request>,
}

impl Backlog {
    /// A refit depends on its structure built whole (ALLOW_UPDATE, the same geometry count and
    /// flags), so it never waits beside a full build of the same address: a refit asked while
    /// one waits is dropped (the build makes the structure current), and a newer full build drops
    /// a waiting refit there.
    pub fn ask(&mut self, r: Request) {
        if r.refit && self.waiting.iter().any(|w| w.console == r.console && !w.refit) {
            return;
        }
        if !r.refit {
            self.waiting.retain(|w| !(w.console == r.console && w.refit));
        }
        if let Some(old) = self.waiting.iter_mut().find(|w| w.console == r.console && w.refit == r.refit) {
            *old = r;
        } else {
            self.waiting.push_back(r);
        }
    }

    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// This frame's share: every request with postbuild information, then in order up to `builds`
    /// builds of at most `input_bytes` of inputs (one always goes, whatever its size) and
    /// `refits` refits. Requests with postbuild information count into the builds and bytes taken
    /// too (they go whatever the caps say).
    pub fn take(&mut self, builds: usize, input_bytes: u64, refits: usize) -> Vec<Request> {
        let mut out = Vec::new();
        let (mut nb, mut bytes, mut nr) = (0usize, 0u64, 0usize);
        let mut kept = VecDeque::with_capacity(self.waiting.len());
        while let Some(r) = self.waiting.pop_front() {
            let fits = if r.refit {
                nr < refits
            } else {
                nb < builds && (nb == 0 || bytes + r.input_bytes <= input_bytes)
            };
            if r.postbuild || fits {
                if r.refit {
                    nr += 1;
                } else {
                    nb += 1;
                    bytes += r.input_bytes;
                }
                out.push(r);
            } else {
                kept.push_back(r);
            }
        }
        self.waiting = kept;
        out
    }

    /// The memory at `console` went: what waits there goes too.
    pub fn gone(&mut self, console: u64) {
        self.waiting.retain(|w| w.console != console);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;

    #[test]
    fn the_card_needs_tier_1_1_and_shader_model_6_5() {
        assert!(card_can(CardCaps { tier: 11, shader_model: 0x66 }).is_ok());
        assert!(card_can(CardCaps { tier: 10, shader_model: 0x66 }).is_err());
        assert!(card_can(CardCaps { tier: 11, shader_model: 0x64 }).is_err());
    }

    #[test]
    fn vendors_by_pci_id() {
        assert_eq!(vendor_of(0x10de), Vendor::Nvidia);
        assert_eq!(vendor_of(0x1002), Vendor::Amd);
        assert_eq!(vendor_of(0x8086), Vendor::Intel);
        assert_eq!(vendor_of(0x1414), Vendor::Other);
    }

    #[test]
    fn budgets_by_tier_and_vendor() {
        // DXGI's local budgets of 6, 8, 12 and 16 GB cards (about 5.5, 7.3, 10.9 and 15 GiB).
        assert_eq!(budget(5632 * MB, Vendor::Nvidia), 256 * MB);
        assert_eq!(budget(7475 * MB, Vendor::Amd), 640 * MB);
        assert_eq!(budget(11162 * MB, Vendor::Nvidia), 768 * MB);
        assert_eq!(budget(15 * GB, Vendor::Nvidia), 1536 * MB);
        // The AMD top tier is held to 12% of the local budget.
        assert_eq!(budget(15 * GB, Vendor::Amd), 15 * GB / 100 * 12);
        // Never past 12% of the local budget.
        assert_eq!(budget(3 * GB, Vendor::Amd), 3 * GB / 100 * 12);
    }

    #[test]
    fn sizes_told_are_the_consoles_256_aligned() {
        assert_eq!(safe_size(0), 256);
        assert_eq!(safe_size(300), 512);
        assert_eq!(safe_size(1024), 1024);
    }

    #[test]
    fn eviction_spares_what_a_live_top_level_names() {
        let mut r = Registry::default();
        r.built(0x1000, Kind::Bottom, 100, 1, BTreeSet::new());
        r.built(0x2000, Kind::Bottom, 100, 2, BTreeSet::new());
        r.built(0x3000, Kind::Bottom, 100, 3, BTreeSet::new());
        r.built(0x9000, Kind::Top, 10, 4, BTreeSet::from([0x1000]));
        assert_eq!(r.bytes(), 310);
        // Over 250, down to 225: one goes. 0x1000 is named by the live top level (and was named
        // at frame 4), so the least recently named free one goes.
        assert_eq!(r.to_evict(250, &[0x9000], 8), [0x2000]);
        assert_eq!(r.to_evict(250, &[], 8), [0x2000]);
        // Down to 90 of 100: all three free ones, oldest first, 0x1000 last.
        assert_eq!(r.to_evict(100, &[], 8), [0x2000, 0x3000, 0x1000]);
        assert_eq!(r.to_evict(100, &[0x9000], 8), [0x2000, 0x3000]);
        assert_eq!(r.to_evict(100, &[], 1), [0x2000]);
        assert!(r.to_evict(400, &[], 8).is_empty());
        r.gone(0x2000);
        assert_eq!(r.bytes(), 210);
        // A top level naming a bottom level gone is stale.
        assert!(!r.stale(0x9000));
        r.gone(0x1000);
        assert!(r.stale(0x9000));
    }

    #[test]
    fn the_backlog_keeps_order_caps_a_frame_and_never_defers_postbuild() {
        let req = |console, input_bytes, refit, postbuild| Request { console, kind: Kind::Bottom, input_bytes, refit, postbuild };
        let mut b = Backlog::default();
        b.ask(req(1, 50 * MB, false, false));
        b.ask(req(2, 50 * MB, false, false));
        b.ask(req(3, 10, false, true));
        b.ask(req(4, 10, true, false));
        b.ask(req(1, 60 * MB, false, false)); // takes the first one's place
        assert_eq!(b.len(), 4);
        let now = b.take(8, 64 * MB, 0);
        assert_eq!(now.iter().map(|r| r.console).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(now[0].input_bytes, 60 * MB);
        assert_eq!(b.take(8, 64 * MB, 1).iter().map(|r| r.console).collect::<Vec<_>>(), [2, 4]);
        assert!(b.is_empty());
    }

    #[test]
    fn a_refit_never_waits_beside_a_full_build_of_its_address() {
        let req = |console, refit| Request { console, kind: Kind::Bottom, input_bytes: 10, refit, postbuild: false };
        // A refit asked while a build of its address waits is dropped.
        let mut b = Backlog::default();
        b.ask(req(7, false));
        b.ask(req(7, true));
        assert_eq!(b.len(), 1);
        // A newer full build drops a waiting refit of its address.
        let mut b = Backlog::default();
        b.ask(req(7, true));
        b.ask(req(8, true));
        b.ask(req(7, false));
        assert_eq!(b.take(8, 1 << 30, 8).iter().map(|r| (r.console, r.refit)).collect::<Vec<_>>(), [(8, true), (7, false)]);
        // So a build held back by the byte cap never lets its refit go first.
        let big = |console| Request { console, kind: Kind::Bottom, input_bytes: 100, refit: false, postbuild: false };
        let mut b = Backlog::default();
        b.ask(big(1));
        b.ask(big(9));
        b.ask(req(9, true));
        assert_eq!(b.take(8, 150, 8).iter().map(|r| (r.console, r.refit)).collect::<Vec<_>>(), [(1, false)]);
        assert_eq!(b.take(8, 150, 8).iter().map(|r| (r.console, r.refit)).collect::<Vec<_>>(), [(9, false)]);
    }
}
