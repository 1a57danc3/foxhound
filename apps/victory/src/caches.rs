//! `victory caches`: the shader translations of other builds in the cache folder, and with
//! `--delete` their removal (the launcher's "Clear old caches" asks first).
//!
//! Each translator keeps its entries in a folder of its own under `shaders`
//! (`t-` and its fingerprint, `shader_cache::translator_stamp`). What is another's: the other `t-`
//! folders and temporary files a stopped write left; with `--older` also the two-hex-digit
//! folders of the builds before the stamp (0.8.2 and earlier, which still read them: kept unless
//! asked, so that such a build started beside this one does not translate everything again). Nothing else is touched: not this build's folder, not `pipelines`
//! (the host library is rebuilt from what runs use, `VICTORY_LIBRARY_REBUILD`), not the patched
//! images, and never the data folder, where the saves are.
//!
//! The lines it prints, for the launcher:
//! `current <stamp>`, then `other <bytes> <name>` for each, then `total <bytes> <count>`, then
//! `older <bytes> <count>` for the older builds' folders left out (none with `--older`), and with
//! `--delete` `deleted <bytes> <count>` (and `kept <name> <why>` for one that would not go).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};

/// Whether `name` (a folder or file directly in `shaders`) is another build's (with `older`,
/// the builds' before the stamp too, [`older_build`]).
fn others(name: &str, current: &str, dir: bool, older: bool) -> bool {
    if dir {
        (name.starts_with("t-") && name != current) || (older && older_build(name))
    } else {
        name.starts_with(".tmp-")
    }
}

/// A two-hex-digit folder: the builds before the translator's stamp kept their entries in these.
fn older_build(name: &str) -> bool {
    name.len() == 2 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Bytes under `path`, links not followed.
fn bytes(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if !meta.is_dir() {
        return meta.len();
    }
    std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| bytes(&e.path())).sum()
}

/// Whether `path` is a link or junction (a reparse point): never followed or removed through.
#[cfg(windows)]
fn reparse(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_type().is_symlink() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub fn run(delete: bool, older: bool) -> Result<()> {
    let cfg = victory_core::Config::load()?;
    let root = cfg.cache_subdir("shaders")?;
    let current = victory_hle::modules::d3d12x::translator_stamp();
    println!("current {current}");
    // The saves live in the data folder: refuse a cache folder that is it or holds it.
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (cache, data) = (canon(&cfg.cache_dir), canon(&cfg.data_dir));
    ensure!(
        !data.starts_with(&cache) && !cache.starts_with(&data),
        "the cache folder {} and the data folder {} overlap: nothing is removed",
        cache.display(),
        data.display()
    );
    let Ok(entries) = std::fs::read_dir(&root) else {
        println!("total 0 0");
        return Ok(());
    };
    let mut found: Vec<(PathBuf, String, u64)> = Vec::new();
    let (mut left_bytes, mut left) = (0u64, 0usize);
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else { continue };
        if reparse(&meta) {
            continue;
        }
        if !others(&name, &current, meta.is_dir(), older) {
            if meta.is_dir() && older_build(&name) {
                left_bytes += bytes(&entry.path());
                left += 1;
            }
            continue;
        }
        let size = bytes(&entry.path());
        println!("other {size} {name}");
        found.push((entry.path(), name, size));
    }
    let total: u64 = found.iter().map(|f| f.2).sum();
    println!("total {total} {}", found.len());
    println!("older {left_bytes} {left}");
    if !delete {
        return Ok(());
    }
    let (mut freed, mut gone) = (0u64, 0usize);
    for (path, name, size) in found {
        // (Directly in `shaders`, as listed: checked again before it goes.)
        if path.parent() != Some(root.as_path()) || name == current {
            println!("kept {name} not where it was listed");
            continue;
        }
        let removed = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        match removed.with_context(|| format!("removing {}", path.display())) {
            Ok(()) => {
                freed += size;
                gone += 1;
            }
            // (In use by a running build, or read only: left, the rest goes on.)
            Err(e) => println!("kept {name} {e:#}"),
        }
    }
    println!("deleted {freed} {gone}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::others;

    #[test]
    fn only_other_builds_folders_and_stopped_writes() {
        let current = "t-0123456789abcdef";
        for older in [false, true] {
            assert!(others("t-fedcba9876543210", current, true, older));
            assert!(!others(current, current, true, older));
            assert!(!others("3g", current, true, older));
            assert!(!others("pipelines", current, true, older));
            assert!(!others("abc", current, true, older));
            assert!(others(".tmp-1234-5", current, false, older));
            assert!(!others("t-fedcba9876543210", current, false, older));
            assert!(!others("notes.txt", current, false, older));
        }
        // The builds before the stamp (0.8.2 and earlier read them): two-hex-digit folders, only
        // when asked.
        assert!(!others("3f", current, true, false));
        assert!(others("3f", current, true, true));
    }
}
