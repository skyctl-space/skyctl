//! A disk that loses power (tests only). Everything the run's files do goes through `runfs::RunFs`; this implements it in memory and keeps every
//! operation in order, so that `crash(k, choice)` can build what a POWER cut after the k-th operation leaves, which is stricter than the process
//! cut of `crashpoints.rs` (there, what was written stays):
//!
//! * **Data** a file was given since its last `sync_file` may be lost, or cut at any byte of its last write (a torn append). What was synced stays.
//! * **Names**: a created file, a rename, a removal or a new folder that no `sync_dir` of its folder followed may be undone, in order: the first
//!   `m` of the unsynced ones of a folder survive, the others never happened. So a rename can be undone, and a file made but not named durably can
//!   be gone with every line synced into it.
//! * **Holes** (an extra, off by default): the unsynced appends after the cut may leave their length but not their bytes (zeros), which no
//!   journal line can survive: the run must then be refused safely, never counted wrongly and never changed.
//!
//! It models what a journalling file system promises at the least (ext4 on the box's disk). It cannot show what a real SD card or SSD does when it
//! lies about a sync, or the order a real writeback chooses: that is the hardware checklist ("The box's disk keeps what it synced").

use crate::runfs::{not_found, parent_of, DirEntry, RunFs};
use std::collections::BTreeMap;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug)]
enum Op {
    Mkdir(PathBuf),
    Create(PathBuf, usize),
    Append(usize, Vec<u8>),
    Truncate(usize, u64),
    SyncFile(usize),
    Rename(PathBuf, PathBuf),
    Remove(PathBuf),
    RemoveTree(PathBuf),
    SyncDir(PathBuf),
}

impl Op {
    /// The folder whose entries this operation changes.
    fn entry_dir(&self) -> Option<PathBuf> {
        match self {
            Op::Mkdir(p) | Op::Create(p, _) | Op::Remove(p) | Op::RemoveTree(p) => Some(parent_of(p)),
            Op::Rename(_, to) => Some(parent_of(to)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Dir,
    File(usize),
}

#[derive(Clone, Debug, Default)]
struct Live {
    entries: BTreeMap<PathBuf, Node>,
    inodes: Vec<Vec<u8>>,
}

impl Live {
    fn apply_entry(&mut self, op: &Op) {
        match op {
            Op::Mkdir(p) => {
                self.entries.insert(p.clone(), Node::Dir);
            }
            Op::Create(p, ino) => {
                self.entries.insert(p.clone(), Node::File(*ino));
            }
            Op::Rename(from, to) => {
                if let Some(n) = self.entries.remove(from) {
                    self.entries.insert(to.clone(), n);
                }
            }
            Op::Remove(p) => {
                self.entries.remove(p);
            }
            Op::RemoveTree(p) => {
                self.entries.retain(|k, _| !k.starts_with(p));
            }
            _ => {}
        }
    }

    fn content(&mut self, ino: usize) -> &mut Vec<u8> {
        while self.inodes.len() <= ino {
            self.inodes.push(Vec::new());
        }
        &mut self.inodes[ino]
    }
}

/// How a power cut chooses what survives. Deterministic: the same choice on the same operations gives the same disk.
#[derive(Clone, Debug)]
pub enum Choice {
    /// Per folder, the first `dirs` of its unsynced entry operations survive; per file, its unsynced data is all lost, all kept, or the last append
    /// is cut at `tear`/8 of its length.
    Level { dirs: usize, data: DataFate },
    /// Every decision from a seeded generator; a torn append is cut at any byte; with `holes` the appends after the cut may leave zeros.
    Random { seed: u64, holes: bool },
}

#[derive(Clone, Copy, Debug)]
pub enum DataFate {
    Lost,
    Kept,
    Torn(usize),
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % (n as u64).max(1)) as usize
    }
}

struct Inner {
    initial: Live,
    live: Live,
    ops: Vec<Op>,
}

pub struct SimFs {
    /// Folders at and above it exist and are durable (the test's temp folder).
    base: PathBuf,
    inner: Mutex<Inner>,
}

impl SimFs {
    pub fn new(base: impl Into<PathBuf>) -> SimFs {
        SimFs { base: base.into(), inner: Mutex::new(Inner { initial: Live::default(), live: Live::default(), ops: Vec::new() }) }
    }

    /// How many operations have been done (a point in time for "this was acknowledged by then").
    pub fn op_count(&self) -> usize {
        self.inner.lock().unwrap().ops.len()
    }

    /// Every file and its bytes, by path (what a reader would see).
    pub fn dump(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let g = self.inner.lock().unwrap();
        g.live.entries.iter().filter_map(|(p, n)| if let Node::File(i) = n { Some((p.clone(), g.live.inodes.get(*i).cloned().unwrap_or_default())) } else { None }).collect()
    }

    /// The disk after a power cut that came after operation `k` (`k <= op_count()`). The result is a new disk whose content is all durable.
    pub fn crash(&self, k: usize, choice: &Choice) -> SimFs {
        let g = self.inner.lock().unwrap();
        let ops = &g.ops[..k.min(g.ops.len())];
        let mut rng = match choice {
            Choice::Random { seed, .. } => Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            Choice::Level { .. } => Rng(1),
        };
        let holes = matches!(choice, Choice::Random { holes: true, .. });

        // names: per folder, the unsynced entry operations, of which the first m survive
        let mut last_sync: BTreeMap<PathBuf, usize> = BTreeMap::new();
        for (i, op) in ops.iter().enumerate() {
            if let Op::SyncDir(d) = op {
                last_sync.insert(d.clone(), i);
            }
        }
        let mut pending: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
        for (i, op) in ops.iter().enumerate() {
            if let Some(d) = op.entry_dir() {
                if last_sync.get(&d).is_none_or(|&s| i > s) {
                    pending.entry(d).or_default().push(i);
                }
            }
        }
        let mut survives = vec![true; ops.len()];
        for idx in pending.values() {
            let m = match choice {
                Choice::Level { dirs, .. } => (*dirs).min(idx.len()),
                Choice::Random { .. } => rng.below(idx.len() + 1),
            };
            for &i in &idx[m..] {
                survives[i] = false;
            }
        }
        let mut out = g.initial.clone();
        for (i, op) in ops.iter().enumerate() {
            if survives[i] {
                out.apply_entry(op);
            }
        }

        // data: per inode, what was synced stays; of the rest a prefix survives, the last of it maybe cut
        let mut inos: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, op) in ops.iter().enumerate() {
            match op {
                Op::Append(ino, _) | Op::Truncate(ino, _) | Op::SyncFile(ino) => inos.entry(*ino).or_default().push(i),
                _ => {}
            }
        }
        for (ino, idx) in inos {
            let last_sync = idx.iter().rev().find(|&&i| matches!(ops[i], Op::SyncFile(_)));
            let mut content = g.initial.inodes.get(ino).cloned().unwrap_or_default();
            let mut unsynced: Vec<usize> = Vec::new();
            for &i in &idx {
                match &ops[i] {
                    Op::SyncFile(_) => {}
                    _ => {
                        if last_sync.is_some_and(|&s| i < s) {
                            apply_data(&mut content, &ops[i], None);
                        } else {
                            unsynced.push(i);
                        }
                    }
                }
            }
            let (keep, tear) = match choice {
                Choice::Level { data: DataFate::Lost, .. } => (0, None),
                Choice::Level { data: DataFate::Kept, .. } => (unsynced.len(), None),
                Choice::Level { data: DataFate::Torn(q), .. } => (unsynced.len().saturating_sub(1), Some(*q)),
                Choice::Random { .. } => {
                    let keep = rng.below(unsynced.len() + 1);
                    (keep, if rng.below(2) == 0 { Some(usize::MAX) } else { None })
                }
            };
            for (j, &i) in unsynced.iter().enumerate() {
                if j < keep {
                    apply_data(&mut content, &ops[i], None);
                } else if j == keep && tear.is_some() {
                    let cut = match (&ops[i], tear) {
                        (Op::Append(_, b), Some(usize::MAX)) => Some(rng.below(b.len() + 1)),
                        (Op::Append(_, b), Some(q)) => Some(b.len() * q.min(8) / 8),
                        _ => None,
                    };
                    if let Some(c) = cut {
                        apply_data(&mut content, &ops[i], Some(c));
                    }
                } else if holes && rng.below(2) == 0 {
                    if let Op::Append(_, b) = &ops[i] {
                        content.extend(std::iter::repeat_n(0u8, b.len()));
                    }
                }
            }
            *out.content(ino) = content;
        }
        let initial = out.clone();
        SimFs { base: self.base.clone(), inner: Mutex::new(Inner { initial, live: out, ops: Vec::new() }) }
    }

    // ---- the live view -------------------------------------------------------------------------------------------------------------------

    fn reachable_dir(&self, live: &Live, dir: &Path) -> bool {
        if dir == self.base || !dir.starts_with(&self.base) {
            return true;
        }
        let mut p = dir;
        while p != self.base {
            if live.entries.get(p) != Some(&Node::Dir) {
                return false;
            }
            match p.parent() {
                Some(q) => p = q,
                None => return false,
            }
        }
        true
    }

    fn file(&self, live: &Live, path: &Path) -> Option<usize> {
        match live.entries.get(path) {
            Some(Node::File(i)) if self.reachable_dir(live, &parent_of(path)) => Some(*i),
            _ => None,
        }
    }

    fn record(g: &mut Inner, op: Op) {
        g.live.apply_entry(&op);
        match &op {
            Op::Append(i, _) | Op::Truncate(i, _) => {
                let (live, op2) = (&mut g.live, op.clone());
                apply_data(live.content(*i), &op2, None);
            }
            _ => {}
        }
        g.ops.push(op);
    }

    fn new_inode(g: &mut Inner) -> usize {
        g.live.inodes.push(Vec::new());
        g.live.inodes.len() - 1
    }
}

fn apply_data(content: &mut Vec<u8>, op: &Op, cut: Option<usize>) {
    match op {
        Op::Append(_, b) => content.extend_from_slice(&b[..cut.unwrap_or(b.len()).min(b.len())]),
        Op::Truncate(_, len) => content.truncate(*len as usize),
        _ => {}
    }
}

impl RunFs for SimFs {
    fn read(&self, path: &Path) -> Result<Vec<u8>> {
        let g = self.inner.lock().unwrap();
        match self.file(&g.live, path) {
            Some(i) => Ok(g.live.inodes.get(i).cloned().unwrap_or_default()),
            None => Err(not_found(path)),
        }
    }
    fn exists(&self, path: &Path) -> bool {
        let g = self.inner.lock().unwrap();
        self.file(&g.live, path).is_some() || (g.live.entries.get(path) == Some(&Node::Dir) && self.reachable_dir(&g.live, &parent_of(path)))
    }
    fn list(&self, dir: &Path) -> Result<Vec<DirEntry>> {
        let g = self.inner.lock().unwrap();
        if !self.reachable_dir(&g.live, dir) {
            return Err(not_found(dir));
        }
        let mut out = Vec::new();
        for (p, n) in g.live.entries.iter() {
            if p.parent() == Some(dir) && self.reachable_dir(&g.live, dir) {
                let (is_dir, len) = match n {
                    Node::Dir => (true, 0),
                    Node::File(i) => (false, g.live.inodes.get(*i).map(|c| c.len() as u64).unwrap_or(0)),
                };
                out.push(DirEntry { name: p.file_name().unwrap().to_string_lossy().into_owned(), is_dir, len });
            }
        }
        Ok(out)
    }
    fn create_dir_all(&self, dir: &Path) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        let mut chain = Vec::new();
        let mut p = dir;
        while p != self.base && p.starts_with(&self.base) {
            chain.push(p.to_path_buf());
            match p.parent() {
                Some(q) => p = q,
                None => break,
            }
        }
        for d in chain.into_iter().rev() {
            if g.live.entries.get(&d) != Some(&Node::Dir) {
                SimFs::record(&mut g, Op::Mkdir(d));
            }
        }
        Ok(())
    }
    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if !self.reachable_dir(&g.live, &parent_of(path)) {
            return Err(not_found(path));
        }
        let ino = SimFs::new_inode(&mut g);
        SimFs::record(&mut g, Op::Create(path.to_path_buf(), ino));
        if !bytes.is_empty() {
            SimFs::record(&mut g, Op::Append(ino, bytes.to_vec()));
        }
        Ok(())
    }
    fn append(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        let ino = match self.file(&g.live, path) {
            Some(i) => i,
            None => {
                if !self.reachable_dir(&g.live, &parent_of(path)) {
                    return Err(not_found(path));
                }
                let i = SimFs::new_inode(&mut g);
                SimFs::record(&mut g, Op::Create(path.to_path_buf(), i));
                i
            }
        };
        if !bytes.is_empty() {
            SimFs::record(&mut g, Op::Append(ino, bytes.to_vec()));
        }
        Ok(())
    }
    fn truncate(&self, path: &Path, len: u64) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        let ino = self.file(&g.live, path).ok_or_else(|| not_found(path))?;
        SimFs::record(&mut g, Op::Truncate(ino, len));
        Ok(())
    }
    fn sync_file(&self, path: &Path) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        let ino = self.file(&g.live, path).ok_or_else(|| not_found(path))?;
        SimFs::record(&mut g, Op::SyncFile(ino));
        Ok(())
    }
    fn sync_dir(&self, dir: &Path) {
        let mut g = self.inner.lock().unwrap();
        SimFs::record(&mut g, Op::SyncDir(dir.to_path_buf()));
    }
    fn rename(&self, from: &Path, to: &Path) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if self.file(&g.live, from).is_none() {
            return Err(not_found(from));
        }
        if parent_of(from) != parent_of(to) {
            return Err(Error::new(ErrorKind::Unsupported, "the model renames inside one folder"));
        }
        SimFs::record(&mut g, Op::Rename(from.to_path_buf(), to.to_path_buf()));
        Ok(())
    }
    fn remove_file(&self, path: &Path) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        if self.file(&g.live, path).is_none() {
            return Err(not_found(path));
        }
        SimFs::record(&mut g, Op::Remove(path.to_path_buf()));
        Ok(())
    }
    fn remove_dir_all(&self, dir: &Path) -> Result<()> {
        let mut g = self.inner.lock().unwrap();
        SimFs::record(&mut g, Op::RemoveTree(dir.to_path_buf()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fs() -> (SimFs, PathBuf) {
        let b = PathBuf::from("/sim");
        (SimFs::new(&b), b)
    }

    fn lost() -> Choice {
        Choice::Level { dirs: 0, data: DataFate::Lost }
    }
    fn kept() -> Choice {
        Choice::Level { dirs: usize::MAX, data: DataFate::Kept }
    }

    #[test]
    fn what_was_synced_stays_and_what_was_only_written_is_lost() {
        let (f, b) = fs();
        let p = b.join("a");
        f.append(&p, b"one\n").unwrap();
        f.sync_file(&p).unwrap();
        f.sync_dir(&b);
        f.append(&p, b"two\n").unwrap();
        let n = f.op_count();
        assert_eq!(f.crash(n, &lost()).read(&p).unwrap(), b"one\n");
        assert_eq!(f.crash(n, &kept()).read(&p).unwrap(), b"one\ntwo\n");
        assert_eq!(f.crash(n, &Choice::Level { dirs: 0, data: DataFate::Torn(4) }).read(&p).unwrap(), b"one\ntw");
    }

    #[test]
    fn a_file_whose_name_was_never_synced_may_be_gone_with_its_data() {
        let (f, b) = fs();
        let p = b.join("a");
        f.append(&p, b"x").unwrap();
        f.sync_file(&p).unwrap();
        let n = f.op_count();
        assert!(!f.crash(n, &lost()).exists(&p), "the name was not synced");
        assert!(f.crash(n, &kept()).exists(&p));
        f.sync_dir(&b);
        assert_eq!(f.crash(f.op_count(), &lost()).read(&p).unwrap(), b"x");
    }

    #[test]
    fn a_rename_that_no_folder_sync_followed_can_be_undone() {
        let (f, b) = fs();
        let (old, tmp) = (b.join("s"), b.join("s.tmp"));
        f.write_new(&old, b"old").unwrap();
        f.sync_file(&old).unwrap();
        f.sync_dir(&b);
        f.write_new(&tmp, b"new").unwrap();
        f.sync_file(&tmp).unwrap();
        f.rename(&tmp, &old).unwrap();
        let n = f.op_count();
        assert_eq!(f.crash(n, &lost()).read(&old).unwrap(), b"old");
        assert_eq!(f.crash(n, &kept()).read(&old).unwrap(), b"new");
        f.sync_dir(&b);
        assert_eq!(f.crash(f.op_count(), &lost()).read(&old).unwrap(), b"new");
    }
}
