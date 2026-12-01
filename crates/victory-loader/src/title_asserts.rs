//! Debug assertions left in the title that end a run on some PCs, made to fall through to where
//! the function goes on without them (`VICTORY_TITLE_ASSERTS=0`: left as they are).
//!
//! A site is named by its offset in the image and the length and BLAKE3 hash of the bytes there,
//! compared first (another build, or bytes that differ: left alone, said in the log). Nothing of the
//! title's code is kept here.
//!
//! After VIctory-AMD ecd57c1d (eikkapine), "a debug assertion in the title that crashed play on
//! Windows 10 (0x80000003) is made a nop"; there with the bytes themselves, here with their hash.

/// An assertion's `int3` and the bytes around it.
pub struct Site {
    /// Offset of the bytes compared, in the image.
    pub at: usize,
    pub len: usize,
    /// BLAKE3 of those `len` bytes, hexadecimal.
    pub hash: &'static str,
    /// Where in them the `int3` is.
    pub int3: usize,
    pub what: &'static str,
}

/// The sites (the supported build's executable, image offsets).
pub const SITES: [Site; 1] = [
    // In play on Windows 10 (an RX 7600 there: 0x80000003 at image+0x4dcbc9d, every time). The
    // `int3` lies between a jump back and a jump to the function's common exit; as a `nop` it goes
    // on to that exit, which the function takes without the assertion.
    Site {
        at: 0x4dcbc97,
        len: 9,
        hash: "14e4fe18e81c603b6d6d4295105a53b1841214bf5c393c5f96b3e18df00d5eda",
        int3: 6,
        what: "a debug assertion before the common exit",
    },
];

/// Whether the sites are changed: `VICTORY_TITLE_ASSERTS=0` leaves them.
pub fn on() -> bool {
    std::env::var_os("VICTORY_TITLE_ASSERTS").is_none_or(|v| v != "0")
}

/// What became of a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    Done,
    /// Its bytes are not the ones expected (another build), or its `int3` is not one: left alone.
    Differs,
    Failed(&'static str),
}

/// `bytes` of `site`, with its `int3` made a `nop`, if they are the ones expected.
pub fn changed(site: &Site, bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() != site.len || bytes.get(site.int3) != Some(&0xcc) || blake3::hash(bytes).to_hex().as_str() != site.hash {
        return None;
    }
    let mut out = bytes.to_vec();
    out[site.int3] = 0x90;
    Some(out)
}

/// Changes each of [`SITES`] in the image of `size` bytes at `base`, unless switched off; a line
/// each in the log.
///
/// # Safety
/// The image stays mapped and no thread runs its code yet.
#[cfg(windows)]
pub unsafe fn apply(base: usize, size: usize) {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if !on() {
        tracing::info!("the title's debug assertions are left as they are (VICTORY_TITLE_ASSERTS=0)");
        return;
    }
    for site in &SITES {
        let done = (|| {
            if site.at.checked_add(site.len).is_none_or(|end| end > size) {
                return Changed::Failed("outside the image");
            }
            let at = base + site.at;
            // SAFETY: inside the mapped image (checked above).
            let there = unsafe { std::slice::from_raw_parts(at as *const u8, site.len) };
            let Some(code) = changed(site, there) else {
                return Changed::Differs;
            };
            let mut old = 0;
            // SAFETY: the site's bytes, made writable for this and put back; nothing runs them yet.
            unsafe {
                if VirtualProtect(at as *const _, site.len, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
                    return Changed::Failed("Windows would not make it writable");
                }
                std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, site.len);
                VirtualProtect(at as *const _, site.len, old, &mut old);
                FlushInstructionCache(GetCurrentProcess(), at as *const _, site.len);
            }
            Changed::Done
        })();
        let offset = format_args!("{:#x}", site.at + site.int3);
        match done {
            Changed::Done => tracing::info!(site = %offset, what = site.what, "the title's assertion goes on (VICTORY_TITLE_ASSERTS=0 leaves it)"),
            Changed::Differs => tracing::warn!(site = %offset, what = site.what, "the title's assertion left alone: the bytes there are not the ones expected (another build?)"),
            Changed::Failed(why) => tracing::warn!(site = %offset, why, "the title's assertion left alone"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only bytes of the expected hash, with an `int3` where the site says, are changed, and only
    /// that byte.
    #[test]
    fn only_the_expected_bytes_and_only_the_int3() {
        let site = Site { at: 0, len: 4, hash: "", int3: 2, what: "test" };
        let bytes = [0x90u8, 0x90, 0xcc, 0xc3];
        let site = Site { hash: Box::leak(blake3::hash(&bytes).to_hex().to_string().into_boxed_str()), ..site };
        assert_eq!(changed(&site, &bytes), Some(vec![0x90, 0x90, 0x90, 0xc3]));
        assert_eq!(changed(&site, &[0x90, 0x90, 0xcc, 0xc2]), None);
        assert_eq!(changed(&site, &bytes[..3]), None);
        let off = Site { int3: 1, ..site };
        assert_eq!(changed(&off, &bytes), None);
        for site in &SITES {
            assert!(site.int3 < site.len && site.hash.len() == 64);
        }
    }
}
