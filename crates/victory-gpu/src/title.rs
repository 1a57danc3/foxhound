//! What the title profile says of the title's shaders, for the GPU crate
//! (`docs/title-profile-format.md`): which shaders play a role, by the hash
//! the frame listings print or by name. Without a profile no shader plays any
//! role, and each feature that needs one says once that it is off.

use victory_profile::ShaderId;

/// A shader's id from the 16 hex digits the frame listings print.
fn hash_id(hash: &str) -> Option<ShaderId> {
    (hash.len() == 16).then(|| u64::from_str_radix(hash, 16).ok()).flatten().map(ShaderId::Hash)
}

/// Whether the shader whose listed hash is `hash` plays `role`.
pub(crate) fn plays(hash: &str, role: &str) -> bool {
    match (victory_profile::get(), hash_id(hash)) {
        (Some(profile), Some(id)) => profile.plays(id, role),
        _ => false,
    }
}

/// The listed hashes (16 hex digits) of the shaders that play `role`.
pub(crate) fn hashes(role: &str) -> Vec<String> {
    victory_profile::shaders(role)
        .iter()
        .filter_map(|id| match id {
            ShaderId::Hash(h) => Some(format!("{h:016x}")),
            _ => None,
        })
        .collect()
}

/// The name the profile gives for `role` (the first, if it gives several).
pub(crate) fn name(role: &str) -> Option<crate::ambient::Name> {
    victory_profile::shaders(role).iter().find_map(|id| match *id {
        ShaderId::Name { len, fnv } => Some(crate::ambient::Name { len: len as usize, fnv }),
        _ => None,
    })
}

/// Says once that `feature` is off for want of a title profile, or of the
/// roles it needs in it.
pub(crate) fn without(feature: &'static str) {
    static SAID: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if !said.contains(&feature) {
        said.push(feature);
        tracing::info!(
            profile = victory_profile::get().is_some(),
            "{feature}: off, as the title profile names no shaders for it (docs/title-profile-format.md)"
        );
    }
}
