//! FSR on PC: AMD's PC FidelityFX upscaler (`amd_fidelityfx_upscaler_dx12.dll` from the folder the
//! player names, `VICTORY_FIDELITYFX_DIR`, else `fidelityfx` beside the executable) takes the title's upscalings on the host device, on any
//! card: FSR 4 where the driver offers it, otherwise the newest FSR 3.1 (`VICTORY_FSR_VERSION=3`:
//! 3.1 always). Chosen with `VICTORY_FSR_PC=1`, never together with DLSS (the launcher offers one
//! upscaler). The title's own context is still made (at the sizes its console build accepts) for
//! its queries; ours is made beside it at the sizes the title asked for, and each upscale dispatch
//! is recorded at its place of the title's list with the title's textures' host copies
//! ([`victory_gpu::external::record_at`]). With it the title has an upscale on the Series X profile
//! too, where its console build accepts no size, so FSR 3 frame generation gets its inputs there.
//!
//! Ported from VIctory-Belobug-AMD's `crates/victory-hle/src/modules/fidelityfx.rs` (eikkapine,
//! GPL-3.0-or-later, as this): the provider's loading and choice, the chain made for the host,
//! resource states and the dispatch's checks. AMD's DLLs are not part of this repository.

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_void};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};

use victory_gpu::object::Object;

/// The PC builds that have the five functions: the upscaler itself, else the SDK's loader, which
/// finds the upscalers itself (FSR 3.1 in the upscaler DLL beside it, FSR 4 from AMD's driver).
const DLLS: [&str; 2] = ["amd_fidelityfx_upscaler_dx12.dll", "amd_fidelityfx_loader_dx12.dll"];

const OK: u32 = 0;

const CREATE_UPSCALE: u64 = 0x1_0000;
const HOST_BACKEND: u64 = 2;
const GET_VERSIONS: u64 = 4;
const OVERRIDE_VERSION: u64 = 5;
const DISPLAY_RESOLUTION_MOTION_VECTORS: u32 = 1 << 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Header {
    pub(super) kind: u64,
    pub(super) next: *mut Header,
}

/// The upscaler's creation: flags, largest render and output sizes, a message callback.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct CreateUpscale {
    pub(super) header: Header,
    pub(super) flags: u32,
    pub(super) max_render: [u32; 2],
    pub(super) max_output: [u32; 2],
    pub(super) message: usize,
}

#[repr(C)]
struct Backend {
    header: Header,
    device: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Resource {
    pub(super) resource: *mut c_void,
    pub(super) description: [u32; 8],
    pub(super) state: u32,
}

/// One upscaling as the API lays it out: the list, seven resources (colour, depth, motion vectors,
/// exposure, reactive, transparency, output), jitter, motion scale, sizes, then the rest, which
/// passes through as it is.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Dispatch {
    pub(super) header: Header,
    pub(super) list: *mut c_void,
    pub(super) resources: [Resource; 7],
    pub(super) jitter: [f32; 2],
    pub(super) motion_scale: [f32; 2],
    pub(super) render_size: [u32; 2],
    pub(super) upscale_size: [u32; 2],
    pub(super) settings: [u32; 10],
}

const _: () = assert!(size_of::<CreateUpscale>() == 0x30);
const _: () = assert!(size_of::<Resource>() == 0x30);
const _: () = assert!(size_of::<Dispatch>() == 0x1b0);

#[repr(C)]
struct GetVersions {
    header: Header,
    create_kind: u64,
    device: *mut c_void,
    count: *mut u64,
    ids: *mut u64,
    names: *mut *const c_char,
}

#[repr(C)]
struct OverrideVersion {
    header: Header,
    id: u64,
}

type Create = unsafe extern "C" fn(*mut *mut c_void, *mut Header, *const c_void) -> u32;
type Destroy = unsafe extern "C" fn(*mut *mut c_void, *const c_void) -> u32;
type Call = unsafe extern "C" fn(*mut *mut c_void, *mut Header) -> u32;

struct Host {
    create: Create,
    destroy: Destroy,
    dispatch: Call,
    /// The host device (a raw COM pointer; it lives as long as the process).
    device: usize,
    provider_id: u64,
    provider_name: String,
}

// SAFETY: the device is free-threaded; the rest is code of a loaded module, kept loaded.
unsafe impl Send for Host {}
// SAFETY: as above.
unsafe impl Sync for Host {}

static HOST: OnceLock<Option<Host>> = OnceLock::new();

/// Our context beside a title's: the SDK's handle, its creation (whose descriptions the SDK keeps
/// pointers to until destroy), whether it is live.
struct Ours {
    handle: Box<*mut c_void>,
    creation: Box<CreateUpscale>,
    _backend: Box<Backend>,
    _version: Box<OverrideVersion>,
    live: bool,
}

// SAFETY: the boxes are only read by the SDK after creation, under [`CONTEXTS`]' lock.
unsafe impl Send for Ours {}

/// Ours, by the title's context handle.
static CONTEXTS: Mutex<Option<HashMap<usize, Ours>>> = Mutex::new(None);

macro_rules! once {
    ($level:ident, $($arg:tt)*) => {{
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::$level!($($arg)*));
    }};
}

/// Whether FSR on PC is asked for (`VICTORY_FSR_PC=1`) and not DLSS.
fn asked() -> bool {
    std::env::var("VICTORY_FSR_PC").is_ok_and(|v| v.trim() == "1")
        && !std::env::var("VICTORY_DLSS").is_ok_and(|v| v.trim() == "1")
}

/// Whether FSR on PC serves the title's upscalings: asked for, and AMD's DLL loaded from the
/// player's folder with a provider for this card. Loaded on the first question (the host device
/// must exist by then: the title asks once it has made its own).
pub fn serving() -> bool {
    HOST.get_or_init(|| {
        if !asked() {
            return None;
        }
        let dir = victory_gpu::streamline::fidelityfx_dir();
        match load(&dir) {
            Ok(host) => {
                tracing::info!(folder = %dir.display(), provider = host.provider_name, "FSR on PC: AMD's upscaler takes the title's upscalings (VICTORY_FSR_PC=1)");
                Some(host)
            }
            Err(why) => {
                tracing::warn!(folder = %dir.display(), "FSR on PC: {why}; the title's own upscaling runs (VICTORY_FIDELITYFX_DIR)");
                None
            }
        }
    })
    .is_some()
}

/// Whether FSR on PC is asked for, before the title has asked anything: the title's own context
/// is then made at the sizes its console build accepts.
pub fn chosen() -> bool {
    asked()
}

fn load(dir: &Path) -> Result<Host, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    let Some(path) = DLLS.iter().map(|dll| dir.join(dll)).find(|p| p.is_file()) else {
        return Err(format!("neither {} nor {} there", DLLS[0], DLLS[1]));
    };
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let dll = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    victory_gpu::streamline::signed(&path)?;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // Its own folder and System32 only, never the current folder.
    let search = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
    // SAFETY: a NUL-terminated path to the player's FidelityFX build.
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), search) };
    if module.is_null() {
        return Err(format!("{dll} did not load ({})", std::io::Error::last_os_error()));
    }
    let find = |name: &CStr| {
        // SAFETY: a loaded module and a NUL-terminated name.
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }
            .map(|f| f as *const c_void)
            .ok_or_else(|| format!("{dll} has no {}", name.to_string_lossy()))
    };
    let device = victory_gpu::external::host_device_raw().ok_or("there is no host GPU")? as usize;
    // SAFETY: the SDK's exports, with their declared signatures; the module stays loaded.
    let query = unsafe { std::mem::transmute::<*const c_void, Call>(find(c"ffxQuery")?) };
    let (provider_id, provider_name) = select_version(query, device)?;
    // SAFETY: as above.
    unsafe {
        Ok(Host {
            create: std::mem::transmute::<*const c_void, Create>(find(c"ffxCreateContext")?),
            destroy: std::mem::transmute::<*const c_void, Destroy>(find(c"ffxDestroyContext")?),
            dispatch: std::mem::transmute::<*const c_void, Call>(find(c"ffxDispatch")?),
            device,
            provider_id,
            provider_name,
        })
    }
}

/// The providers the SDK offers the host device, and the one to ask for ([`choose`]).
fn select_version(query: Call, device: usize) -> Result<(u64, String), String> {
    let mut count = 0u64;
    let mut ask = GetVersions {
        header: Header { kind: GET_VERSIONS, next: null_mut() },
        create_kind: CREATE_UPSCALE,
        device: device as *mut c_void,
        count: &mut count,
        ids: null_mut(),
        names: null_mut(),
    };
    // SAFETY: a version query naming the host device.
    let code = unsafe { query(null_mut(), &mut ask.header) };
    if code != OK || count == 0 {
        return Err(format!("it offers no upscaler for this card (code {code})"));
    }
    let mut names = vec![null::<c_char>(); count as usize];
    let mut ids = vec![0u64; names.len()];
    ask.names = names.as_mut_ptr();
    ask.ids = ids.as_mut_ptr();
    // SAFETY: as above, with room for `count` entries.
    let code = unsafe { query(null_mut(), &mut ask.header) };
    if code != OK {
        return Err(format!("its upscalers' names could not be asked (code {code})"));
    }
    let offered: Vec<(u64, String)> = ids
        .into_iter()
        .zip(names)
        .filter(|(_, name)| !name.is_null())
        // SAFETY: NUL-terminated names the SDK owns.
        .map(|(id, name)| (id, unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned()))
        .collect();
    let want_3 = std::env::var("VICTORY_FSR_VERSION").is_ok_and(|v| v.trim() == "3");
    tracing::info!(offered = ?offered.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(), want_3, "FSR on PC: the upscalers AMD's DLL offers this card");
    choose(offered, want_3)
}

/// FSR 4 (a `4.` name) where offered and not `want_3`; otherwise the newest FSR 3.1; with
/// neither, what was offered is said.
fn choose(offered: Vec<(u64, String)>, want_3: bool) -> Result<(u64, String), String> {
    if !want_3 && let Some(at) = offered.iter().position(|(_, name)| name.starts_with("4.")) {
        return Ok(offered.into_iter().nth(at).unwrap_or_default());
    }
    let newest = offered
        .iter()
        .enumerate()
        .filter_map(|(at, (_, name))| fsr_3_1_patch(name).map(|patch| (patch, at)))
        .max_by_key(|&(patch, _)| patch);
    match newest {
        Some((_, at)) => Ok(offered.into_iter().nth(at).unwrap_or_default()),
        None => {
            let names: Vec<&str> = offered.iter().map(|(_, name)| name.as_str()).collect();
            Err(format!(
                "it offers this card neither FSR 4 nor FSR 3.1 (offered: {})",
                if names.is_empty() { "nothing".into() } else { names.join(", ") }
            ))
        }
    }
}

/// The patch number of an FSR 3.1 provider's name (`3.1.5` gives 5); `None` for any other.
fn fsr_3_1_patch(name: &str) -> Option<u32> {
    let patch = name.strip_prefix("3.1.")?;
    let digits = patch.len() - patch.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    patch[..digits].parse().ok()
}

/// Makes our context for the title's context `title` at the sizes the title asked for (`asked`).
pub(super) fn create(title: usize, asked: CreateUpscale) {
    let Some(Some(host)) = HOST.get() else { return };
    let mut creation = Box::new(asked);
    let mut backend = Box::new(Backend { header: Header { kind: HOST_BACKEND, next: null_mut() }, device: host.device as *mut c_void });
    let mut version = Box::new(OverrideVersion { header: Header { kind: OVERRIDE_VERSION, next: null_mut() }, id: host.provider_id });
    creation.header.next = &raw mut backend.header;
    backend.header.next = &raw mut version.header;
    let mut handle = Box::new(null_mut::<c_void>());
    // SAFETY: a PC chain on the host device; the boxes live as long as the context.
    let code = unsafe { (host.create)(&mut *handle, &mut creation.header, null()) };
    if code != OK {
        tracing::error!(code, render = ?asked.max_render, output = ?asked.max_output, flags = format_args!("{:#x}", asked.flags), "FSR on PC: our upscaler context was not made");
        return;
    }
    tracing::info!(provider = host.provider_name, render = ?asked.max_render, output = ?asked.max_output, flags = format_args!("{:#x}", asked.flags), "FSR on PC: our upscaler context made beside the title's");
    let mut contexts = CONTEXTS.lock().unwrap_or_else(|e| e.into_inner());
    contexts.get_or_insert_with(HashMap::new).insert(
        title,
        Ours { handle, creation, _backend: backend, _version: version, live: true },
    );
}

/// Lets ours go with the title's context `title`, once the title's submitted work has run.
pub(super) fn destroy(title: usize) {
    let Some(Some(host)) = HOST.get() else { return };
    let ours = CONTEXTS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|c| c.remove(&title));
    if let Some(mut ours) = ours {
        victory_gpu::external::settle();
        ours.live = false;
        // SAFETY: our context, made by this provider.
        unsafe { (host.destroy)(&mut *ours.handle, null()) };
    }
}

/// A FidelityFX resource state as the host resource state it means; `None` for generic read and
/// indirect arguments, which a host texture cannot be in.
fn host_state(state: u32) -> Option<u32> {
    Some(match state {
        0x1 | 0x80 => 0,
        0x2 => 0x8,
        0x4 => 0x40,
        0x8 => 0x80,
        0xc => 0xc0,
        0x10 => 0x800,
        0x20 => 0x400,
        0x100 => 0x4,
        0x200 => 0x10,
        _ => return None,
    })
}

fn fits(extent: [u32; 2], most: [u32; 2]) -> bool {
    extent[0] != 0 && extent[1] != 0 && extent[0] <= most[0] && extent[1] <= most[1]
}

/// The output size of a dispatch on a context of these largest sizes, if it fits them.
fn dispatch_output(render: [u32; 2], output: [u32; 2], max_render: [u32; 2], max_output: [u32; 2]) -> Option<[u32; 2]> {
    let output = if output == [0, 0] { max_output } else { output };
    (fits(render, max_render) && fits(output, max_output) && fits(render, output)).then_some(output)
}

/// The size a resource of the dispatch must cover: the output's for the output (and the motion
/// vectors when they are at display size), none for the exposure, the render size for the rest.
fn minimum_extent(index: usize, flags: u32, render: [u32; 2], output: [u32; 2]) -> [u32; 2] {
    match index {
        6 => output,
        2 if flags & DISPLAY_RESOLUTION_MOTION_VECTORS != 0 => output,
        3 => [1, 1],
        _ => render,
    }
}

/// Records the title's upscaling `d` on its context `title` with ours, at its place of the title's
/// list; whether it will run. False: no context of ours, sizes outside it, or no host list.
pub(super) fn dispatch(title: usize, d: &Dispatch) -> bool {
    let Some(Some(host)) = HOST.get() else { return false };
    let (max_render, max_output, flags) = {
        let contexts = CONTEXTS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ours) = contexts.as_ref().and_then(|c| c.get(&title)) else {
            once!(warn, "FSR on PC: an upscaling on a context of the title's we have none beside; none ran");
            return false;
        };
        (ours.creation.max_render, ours.creation.max_output, ours.creation.flags)
    };
    if let Some(index) = [0, 1, 2, 6].into_iter().find(|&i| d.resources[i].resource.is_null()) {
        once!(warn, index, "FSR on PC: an upscaling without a texture it needs; none ran");
        return false;
    }
    let Some(output) = dispatch_output(d.render_size, d.upscale_size, max_render, max_output) else {
        once!(warn, render = ?d.render_size, output = ?d.upscale_size, ?max_render, ?max_output, "FSR on PC: an upscaling outside its context's sizes; none ran");
        return false;
    };
    let d = SendDispatch(*d);
    victory_gpu::external::record_at(
        d.0.list.cast::<Object>().cast_const(),
        Box::new(move |list| {
            let d = d;
            record(list, host, title, d.0, output, flags)
        }),
    )
}

/// A dispatch's description, moved to where the title's list is translated.
#[derive(Clone, Copy)]
struct SendDispatch(Dispatch);
// SAFETY: plain words and the title's object addresses, which live until the list has run.
unsafe impl Send for SendDispatch {}

fn record(list: &victory_gpu::external::Recording<'_>, host: &Host, title: usize, mut d: Dispatch, output: [u32; 2], flags: u32) -> bool {
    let target = d.resources[6].resource.cast::<Object>().cast_const();
    for (index, r) in d.resources.iter_mut().enumerate() {
        if r.resource.is_null() {
            continue;
        }
        let resource = r.resource.cast::<Object>().cast_const();
        if index < 6 && list.prepare_input(resource).is_none() {
            once!(warn, index, "FSR on PC: an input could not be made ready; the upscaling did not run");
            return false;
        }
        let wanted = host_state(r.state);
        let Some((texture, width, height, _)) = wanted.and_then(|w| list.texture_raw(resource, w).filter(|&(_, _, _, state)| state == w)) else {
            once!(warn, index, state = r.state, "FSR on PC: a texture has no host copy in its state; the upscaling did not run");
            return false;
        };
        let needed = minimum_extent(index, flags, d.render_size, output);
        if width < u64::from(needed[0]) || height < needed[1] {
            once!(warn, index, ?needed, width, height, "FSR on PC: a texture smaller than the upscaling; it did not run");
            return false;
        }
        r.resource = texture;
    }
    d.list = list.commands_raw();
    let mut contexts = CONTEXTS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ours) = contexts.as_mut().and_then(|c| c.get_mut(&title)).filter(|o| o.live) else {
        return false;
    };
    // SAFETY: the PC dispatch on host objects, on our live context, under its lock.
    let code = unsafe { (host.dispatch)(&mut *ours.handle, &raw mut d.header) };
    drop(contexts);
    if code != OK {
        once!(warn, code, "FSR on PC: AMD's upscaler refused the upscaling");
        return false;
    }
    victory_gpu::external::written(target);
    once!(info, render = ?d.render_size, ?output, provider = host.provider_name, "FSR on PC: the first upscaling recorded");
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(names: &[&str]) -> Vec<(u64, String)> {
        names.iter().zip(1..).map(|(name, id)| (id, name.to_string())).collect()
    }

    /// FSR 4 where offered; otherwise the newest 3.1; with neither, said so. (The AMD build's
    /// test, with its FSR 4 rule widened to any 4.x the driver offers.)
    #[test]
    fn the_provider_is_4_or_else_the_newest_3_1() {
        assert_eq!(choose(offered(&["3.1.5", "4.1.2", "2.3.4"]), false), Ok((2, "4.1.2".into())));
        assert_eq!(choose(offered(&["3.1.5", "4.1.2"]), true), Ok((1, "3.1.5".into())));
        assert_eq!(choose(offered(&["2.3.4", "3.1.4", "3.1.5"]), false), Ok((3, "3.1.5".into())));
        assert_eq!(choose(offered(&["3.1.10", "3.1.9"]), false), Ok((1, "3.1.10".into())));
        assert!(choose(offered(&["2.3.4"]), false).unwrap_err().contains("2.3.4"));
        assert!(choose(Vec::new(), false).unwrap_err().contains("nothing"));
        assert_eq!(fsr_3_1_patch("3.1.5-beta"), Some(5));
        assert_eq!(fsr_3_1_patch("3.10.0"), None);
    }

    #[test]
    fn sizes_and_states_as_the_pc_backend_reads_them() {
        assert_eq!(dispatch_output([1280, 720], [0, 0], [1280, 720], [2560, 1440]), Some([2560, 1440]));
        assert_eq!(dispatch_output([1281, 720], [0, 0], [1280, 720], [2560, 1440]), None);
        assert_eq!(minimum_extent(2, 0x2b, [1280, 720], [2560, 1440]), [2560, 1440]);
        assert_eq!(minimum_extent(3, 0, [1280, 720], [2560, 1440]), [1, 1]);
        assert_eq!(host_state(0xc), Some(0xc0));
        assert_eq!(host_state(0x14), None);
    }
}
