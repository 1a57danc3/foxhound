//! Applying a title profile's patch groups (`docs/title-profile-format.md`)
//! to the executable's image: before it is mapped (the prepared copy, by
//! image offset through the section table), or once mapped (the image in
//! memory, before any of its code runs). Each group is all or nothing: every
//! site's stock bytes are checked first and nothing is written if one
//! differs, or if the group asks for a value this run has not given.

use victory_profile::{Profile, Refused, Values};

use crate::PreparedImage;

/// Applies `group` to the prepared image `image`; the number of bytes
/// written.
pub fn apply_prepared(profile: &Profile, group: &str, values: &Values, image: &mut PreparedImage) -> Result<usize, Refused> {
    let at = |image: &PreparedImage, offset: u64, len: usize| -> Option<std::ops::Range<usize>> {
        let file = image.info.rva_to_file_offset(u32::try_from(offset).ok()?)? as usize;
        let end = file.checked_add(len)?;
        (end <= image.bytes.len()).then_some(file..end)
    };
    let runs = profile.writes(group, values, |offset, len| at(image, offset, len).map(|r| image.bytes[r].to_vec()))?;
    let mut written = 0;
    for (offset, bytes) in &runs {
        // Inside the image: every run lies within a site checked above.
        let Some(r) = at(image, *offset, bytes.len()) else {
            return Err(Refused::Stock { group: group.to_string(), offset: *offset });
        };
        image.bytes[r].copy_from_slice(bytes);
        written += bytes.len();
    }
    tracing::info!(group, written, "title profile: patch group applied");
    Ok(written)
}

/// Applies `group` to the image of `size` bytes mapped at `base`; the number
/// of bytes written.
///
/// # Safety
/// The image stays mapped and no thread runs its code yet.
#[cfg(windows)]
pub unsafe fn apply_mapped(profile: &Profile, group: &str, values: &Values, base: usize, size: usize) -> Result<usize, Refused> {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let inside = |offset: u64, len: usize| usize::try_from(offset).ok().and_then(|o| o.checked_add(len)).is_some_and(|end| end <= size);
    let runs = profile.writes(group, values, |offset, len| {
        // SAFETY: inside the mapped image (checked).
        inside(offset, len).then(|| unsafe { std::slice::from_raw_parts((base + offset as usize) as *const u8, len) }.to_vec())
    })?;
    let mut written = 0;
    for (offset, bytes) in &runs {
        let at = base + *offset as usize;
        let len = bytes.len();
        let mut old = 0;
        // SAFETY: bytes of a site checked above, made writable for this and
        // put back; nothing runs them yet.
        unsafe {
            if VirtualProtect(at as *const _, len, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
                tracing::warn!(group, offset = %format_args!("{offset:#x}"), "title profile: Windows would not make a patch site writable");
                return Err(Refused::Stock { group: group.to_string(), offset: *offset });
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, len);
            VirtualProtect(at as *const _, len, old, &mut old);
            FlushInstructionCache(GetCurrentProcess(), at as *const _, len);
        }
        written += len;
    }
    tracing::info!(group, written, "title profile: patch group applied");
    Ok(written)
}
