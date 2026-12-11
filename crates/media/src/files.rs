use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use vexel_core::CoreError;
use vexel_proto::FileEntry;

/// Default chunk size for streamed file transfers (256 KiB).
pub const FILE_CHUNK_SIZE: usize = 256 * 1024;

/// Resolves `requested` safely inside `root`, rejecting `..` traversal outside `root`.
pub fn resolve_safe_path(root: &Path, requested: &str) -> Result<PathBuf, CoreError> {
    let trimmed = requested.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == "/" {
        return Ok(root.to_path_buf());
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
    Ok(root.join(clean))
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

/// Reads a bounded chunk from `path` at `offset`.
pub fn read_file_chunk(path: &Path, offset: u64, max_len: usize) -> Result<Vec<u8>, CoreError> {
    let mut file = File::open(path)
        .map_err(|err| CoreError::Storage(format!("open {} failed: {err}", path.display())))?;
    file.seek(SeekFrom::Start(offset))
        .map_err(|err| CoreError::Storage(err.to_string()))?;
    let mut buf = vec![0u8; max_len];
    let n = file
        .read(&mut buf)
        .map_err(|err| CoreError::Storage(err.to_string()))?;
    buf.truncate(n);
    Ok(buf)
}

/// Writes a chunk at `offset`, creating parent directories and file if absent.
pub fn write_file_chunk(path: &Path, offset: u64, data: &[u8]) -> Result<(), CoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| CoreError::Storage(err.to_string()))?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(offset == 0)
        .open(path)
        .map_err(|err| CoreError::Storage(format!("write {} failed: {err}", path.display())))?;
    file.seek(SeekFrom::Start(offset))
        .map_err(|err| CoreError::Storage(err.to_string()))?;
    file.write_all(data)
        .map_err(|err| CoreError::Storage(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_safe_path_blocks_traversal() {
        let root = Path::new("/tmp/vexel-root");
        assert!(resolve_safe_path(root, "../../etc/passwd").is_err());
        let ok = resolve_safe_path(root, "docs/hello.txt").expect("safe");
        assert_eq!(ok, root.join("docs/hello.txt"));
    }
}
