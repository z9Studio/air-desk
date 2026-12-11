use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use vexel_core::CoreError;
use vexel_proto::FileEntry;

/// Default chunk size for streamed file transfers (256 KiB).
pub const FILE_CHUNK_SIZE: usize = 256 * 1024;

/// Resolves `requested` safely inside `root`, rejecting `..` and symlink escapes outside `root`.
pub fn resolve_safe_path(root: &Path, requested: &str) -> Result<PathBuf, CoreError> {
    let canon_root = fs::canonicalize(root).map_err(|err| {
        CoreError::Storage(format!(
            "failed to canonicalize root {}: {err}",
            root.display()
        ))
    })?;

    let trimmed = requested.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == "/" {
        return Ok(canon_root);
    }

    let mut clean = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir | Component::RootDir => {}
            Component::ParentDir => {
                if !clean.pop() {
                    return Err(CoreError::Validation(
                        "path traversal outside root directory is forbidden".to_owned(),
                    ));
                }
            }
            Component::Prefix(_) => {
                return Err(CoreError::Validation(
                    "drive prefixes are not allowed".to_owned(),
                ));
            }
        }
    }

    let joined = canon_root.join(&clean);
    if joined.exists() {
        let canon = fs::canonicalize(&joined)
            .map_err(|err| CoreError::Storage(format!("failed to resolve path: {err}")))?;
        if !canon.starts_with(&canon_root) {
            return Err(CoreError::Validation(
                "symlink escape outside root directory is forbidden".to_owned(),
            ));
        }
        return Ok(canon);
    }

    // For new files/dirs not yet created, validate nearest existing ancestor without following symlinks on leaf.
    if let Ok(meta) = fs::symlink_metadata(&joined)
        && meta.file_type().is_symlink()
    {
        return Err(CoreError::Validation(
            "dangling symlink target is forbidden".to_owned(),
        ));
    }
    let mut ancestor = joined.parent();
    while let Some(dir) = ancestor {
        if dir.exists() {
            let canon_parent = fs::canonicalize(dir)
                .map_err(|err| CoreError::Storage(format!("failed to resolve parent: {err}")))?;
            if !canon_parent.starts_with(&canon_root) {
                return Err(CoreError::Validation(
                    "symlink parent outside root directory is forbidden".to_owned(),
                ));
            }
            break;
        }
        ancestor = dir.parent();
    }
    Ok(joined)
}

/// Lists entries in a directory sorted folders-first, then alphabetically.
pub fn list_directory(dir: &Path) -> Result<Vec<FileEntry>, CoreError> {
    let read_dir = fs::read_dir(dir).map_err(|err| {
        CoreError::Storage(format!("failed to read dir {}: {err}", dir.display()))
    })?;
    let mut entries = Vec::new();
    for item in read_dir {
        let Ok(entry) = item else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified_epoch_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
        entries.push(FileEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            is_dir: meta.is_dir(),
            size_bytes: if meta.is_dir() { 0 } else { meta.len() },
            modified_epoch_secs,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

/// Computes BLAKE3 digest hex and total size of `path`.
pub fn file_digest_blake3(path: &Path) -> Result<(u64, String), CoreError> {
    let mut file = File::open(path)
        .map_err(|err| CoreError::Storage(format!("open {} failed: {err}", path.display())))?;
    let total = file
        .metadata()
        .map_err(|err| CoreError::Storage(err.to_string()))?
        .len();
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|err| CoreError::Storage(err.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok((total, hasher.finalize().to_hex().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_safe_path_blocks_traversal_and_symlinks() {
        let dir = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("outside");
        let outside_file = outside.path().join("secret.txt");
        fs::write(&outside_file, b"secret").expect("write secret");

        assert!(resolve_safe_path(dir.path(), "../../etc/passwd").is_err());

        let docs = dir.path().join("docs");
        fs::create_dir_all(&docs).expect("mkdir");
        fs::write(docs.join("hello.txt"), b"ok").expect("write ok");
        let ok = resolve_safe_path(dir.path(), "docs/hello.txt").expect("safe");
        assert_eq!(ok, fs::canonicalize(docs.join("hello.txt")).expect("canon"));

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), dir.path().join("escape")).expect("symlink");
            assert!(resolve_safe_path(dir.path(), "escape/secret.txt").is_err());
        }
    }
}
