//! The file operations of the run's own files (`runstore.rs`), behind a trait so a test can put a power-cut disk under them
//! (`simdisk.rs`, docs/project/deep-sky/persistent-run-testing.md, "The disk-level harness"). The real implementation is `std::fs` and nothing
//! else: every operation here is one the store did before, with its sync made an explicit step (`sync_file`, `sync_dir`) so the harness can tell
//! what a power cut keeps (what was synced) from what it may lose (what was only written).

#![allow(dead_code)]

use std::fs::OpenOptions;
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};

/// One entry of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub len: u64,
}

pub trait RunFs: Send + Sync {
    fn read(&self, path: &Path) -> Result<Vec<u8>>;
    fn exists(&self, path: &Path) -> bool;
    fn list(&self, dir: &Path) -> Result<Vec<DirEntry>>;
    fn create_dir_all(&self, dir: &Path) -> Result<()>;
    /// Creates the file (or empties it) and writes `bytes`. Not synced.
    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<()>;
    /// Appends `bytes` at the end, creating the file if it is absent (`bytes` may be empty). Not synced.
    fn append(&self, path: &Path, bytes: &[u8]) -> Result<()>;
    fn truncate(&self, path: &Path, len: u64) -> Result<()>;
    /// Forces the file's data (and its length) to the disk. It does NOT make the file's name durable: that is `sync_dir`.
    fn sync_file(&self, path: &Path) -> Result<()>;
    /// Forces the folder's entries (a created file, a rename, a removal) to the disk. Best effort: a disk that cannot is not an error.
    fn sync_dir(&self, dir: &Path);
    fn rename(&self, from: &Path, to: &Path) -> Result<()>;
    fn remove_file(&self, path: &Path) -> Result<()>;
    fn remove_dir_all(&self, dir: &Path) -> Result<()>;
}

/// `std::fs`.
pub struct RealFs;

impl RunFs for RealFs {
    fn read(&self, path: &Path) -> Result<Vec<u8>> {
        std::fs::read(path)
    }
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
    fn list(&self, dir: &Path) -> Result<Vec<DirEntry>> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let m = e.metadata()?;
            out.push(DirEntry { name: e.file_name().to_string_lossy().into_owned(), is_dir: m.is_dir(), len: m.len() });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
    fn create_dir_all(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)
    }
    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        std::fs::File::create(path)?.write_all(bytes)
    }
    fn append(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        OpenOptions::new().create(true).append(true).open(path)?.write_all(bytes)
    }
    fn truncate(&self, path: &Path, len: u64) -> Result<()> {
        OpenOptions::new().write(true).open(path)?.set_len(len)
    }
    fn sync_file(&self, path: &Path) -> Result<()> {
        // a read-only descriptor is enough to sync on Linux and macOS; a file we just wrote is opened for writing so it works everywhere
        match OpenOptions::new().write(true).open(path) {
            Ok(f) => f.sync_all(),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(e),
            Err(_) => std::fs::File::open(path)?.sync_all(),
        }
    }
    fn sync_dir(&self, dir: &Path) {
        if let Ok(d) = std::fs::File::open(dir) {
            let _ = d.sync_all();
        }
    }
    fn rename(&self, from: &Path, to: &Path) -> Result<()> {
        std::fs::rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> Result<()> {
        std::fs::remove_file(path)
    }
    fn remove_dir_all(&self, dir: &Path) -> Result<()> {
        std::fs::remove_dir_all(dir)
    }
}

pub fn parent_of(path: &Path) -> PathBuf {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

pub fn not_found(what: &Path) -> Error {
    Error::new(ErrorKind::NotFound, format!("{} not found", what.display()))
}
