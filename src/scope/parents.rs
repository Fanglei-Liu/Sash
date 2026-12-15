//! Windows Git path checks. Read-only callers can share an overlapping
//! lookup. Only the writer holds parent handles across calls.
use super::{
    check_link, checked_parent, io_reason, named_file, read_file, relative, Access, CheckedFile,
};
use crate::ordered::{FULL_ROUND, SMALL};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex, OnceLock, RwLock,
    },
};
use windows_sys::Win32::Storage::FileSystem::{
    GetDriveTypeW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY,
    FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
};

const MIN_FILES: usize = 64;
const MAX_PARENTS: usize = 32;
const MAX_DEPTH: usize = 8;

fn local(root: &Path) -> bool {
    const DRIVE_FIXED: u32 = 3;
    let Some(Component::Prefix(p)) = root.components().next() else {
        return false;
    };
    let Prefix::VerbatimDisk(letter) = p.kind() else {
        return false;
    };
    let drive = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: the array contains a live, NUL-terminated drive root.
    unsafe { GetDriveTypeW(drive.as_ptr()) == DRIVE_FIXED }
}

fn check_dir(dir: &File) -> Result<(), String> {
    let meta = dir.metadata().map_err(io_reason)?;
    check_link(&meta)?;
    if !meta.is_dir() {
        return Err("not_directory".into());
    }
    Ok(())
}

fn hold(path: &Path) -> Option<File> {
    // Attributes-only opens can allow a rename despite omitting SHARE_DELETE.
    // List access participates in sharing checks. No directory cache is read.
    let dir = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    check_dir(&dir).ok()?;
    Some(dir)
}

fn split(name: &str) -> (&str, &str) {
    name.rsplit_once('/').unwrap_or(("", name))
}

// One lookup can cover other requests for this exact directory only if
// they registered before it started. A sequential caller always checks again.
#[derive(Default)]
struct Flight {
    arrived: AtomicUsize,
    passed: Mutex<usize>,
}

impl Flight {
    fn register(&self) -> usize {
        // At most one ticket per candidate in this finite Git listing.
        self.arrived.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn check(
        &self,
        ticket: usize,
        inspect: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut passed = self.passed.lock().unwrap();
        if ticket > *passed {
            // A failed lookup revokes permission even for older waiters
            // that have yet to take the lock. They must inspect again.
            *passed = 0;
            let through = self.arrived.load(Ordering::SeqCst);
            inspect()?;
            *passed = through;
        }
        Ok(())
    }
}

pub(super) struct Concurrent<'root> {
    root: &'root Path,
    dirs: BTreeMap<String, Flight>,
}

// A deep path or too many parents need not disable sharing everywhere.
// Prefer runs long enough for a full round of readers. Git can split a
// directory across runs, so this may miss a chance to share a check.
// Never reorder the paths or retain a map of every parent in the tree.
fn dense_parents(names: &[String]) -> BTreeMap<String, Flight> {
    let mut dirs = BTreeMap::new();
    for run in names.chunk_by(|a, b| split(a).0 == split(b).0) {
        if run.len() < FULL_ROUND || run[0].split('/').count() > MAX_DEPTH {
            continue;
        }
        dirs.entry(split(&run[0]).0.to_owned()).or_default();
        if dirs.len() == MAX_PARENTS {
            break;
        }
    }
    dirs
}

impl<'root> Concurrent<'root> {
    pub(super) fn new(root: &'root Path, access: Access, names: &[String]) -> Self {
        let mut dirs = BTreeMap::new();
        if access == Access::Shared && names.len() >= 256 && local(root) {
            for name in names {
                let parent = split(name).0;
                if dirs.contains_key(parent) {
                    continue;
                }
                if dirs.len() == MAX_PARENTS || name.split('/').count() > MAX_DEPTH {
                    dirs = dense_parents(names);
                    break;
                }
                dirs.insert(parent.to_owned(), Flight::default());
            }
        }
        Self { root, dirs }
    }

    // Git candidates passed index_path. Each caller still opens its own
    // leaf and verifies its spelling after dropping the lock.
    pub(super) fn git_path(&self, name: &str) -> Result<PathBuf, String> {
        let Some(flight) = self.dirs.get(split(name).0) else {
            return checked_parent(self.root, name);
        };
        let ticket = flight.register();
        flight.check(ticket, || checked_parent(self.root, name).map(drop))?;
        let mut path = self.root.to_owned();
        path.extend(name.split('/'));
        Ok(path)
    }
}

#[cfg(test)]
mod overlap_tests;

struct Chain {
    path: PathBuf,
    dirs: Vec<File>,
}

pub(crate) struct Held<'root> {
    root: &'root Path,
    chains: BTreeMap<String, Chain>,
}

impl<'root> Held<'root> {
    pub(crate) fn acquire<'a>(
        root: &'root Path,
        access: Access,
        names: impl ExactSizeIterator<Item = &'a str> + Clone,
    ) -> Option<Self> {
        if access != Access::Writer || names.len() < MIN_FILES {
            return None;
        }
        // Estimate density before opening any directories. Git may split
        // one directory across tracked and untracked rows. Counting runs
        // can only overestimate the number of different parents.
        let limit = (names.len() / 8).min(MAX_PARENTS);
        let mut runs = 0;
        let mut last = None;
        for name in names.clone() {
            let parent = split(name).0;
            if last != Some(parent) {
                runs += 1;
                if runs > limit || name.split('/').count() > MAX_DEPTH {
                    return None;
                }
                last = Some(parent);
            }
        }
        if !local(root) {
            return None;
        }
        // On an unsupported path, sharing conflict or unavailable access,
        // release the entire set and use ordinary per-path checks.
        let mut chains = BTreeMap::new();
        for name in names {
            let key = split(name).0;
            if chains.contains_key(key) {
                continue;
            }
            if !key.is_empty() && relative(key).ok()? != key {
                return None;
            }
            let mut path = root.to_owned();
            let mut dirs = vec![hold(&path)?];
            if !key.is_empty() {
                for part in key.split('/') {
                    path.push(part);
                    dirs.push(hold(&path)?);
                }
            }
            if path.canonicalize().ok()?.as_os_str() != path.as_os_str() {
                return None;
            }
            chains.insert(key.to_owned(), Chain { path, dirs });
        }
        Some(Self { root, chains })
    }

    // Only the last component may vary within a held chain. Validate
    // it before joining so it cannot reset or escape the parent path.
    pub(super) fn checked_path(&self, name: &str) -> Result<PathBuf, String> {
        let (key, leaf) = split(name);
        if name.starts_with('/')
            || leaf.is_empty()
            || leaf.contains(['\\', '\0'])
            || !super::valid_name(leaf)
        {
            return Err("unsafe_path".into());
        }
        let chain = self.chains.get(key).ok_or("unknown_parent")?;
        for dir in &chain.dirs {
            check_dir(dir)?;
        }
        Ok(chain.path.join(leaf))
    }

    pub(crate) fn read(&self, name: &str, max: u64) -> Result<Vec<u8>, String> {
        let path = self.checked_path(name)?;
        match named_file(self.root, &path)? {
            Some(file) => file.read(max),
            None => read_file(self.root, name, max),
        }
    }
}

// Only a writer's first scan of a phase can use this window. A worker can
// reach a large leaf before the consumer finishes the small-file sample.
// Whichever decision arrives first initializes the slot. Taking the handles
// out of the slot is permanent, including when the next files are small.
pub(super) struct FirstScan<'root, 'paths> {
    root: &'root Path,
    paths: &'paths [String],
    slot: OnceLock<RwLock<Option<Held<'root>>>>,
}

impl<'root, 'paths> FirstScan<'root, 'paths> {
    pub(super) fn new(root: &'root Path, access: Access, paths: &'paths [String]) -> Option<Self> {
        (access == Access::Writer && paths.len() >= MIN_FILES).then(|| Self {
            root,
            paths,
            slot: OnceLock::new(),
        })
    }

    fn stop(&self) {
        let slot = self.slot.get_or_init(RwLock::default);
        if slot.read().unwrap().is_some() {
            slot.write().unwrap().take();
        }
    }

    pub(super) fn observe(&self, accepted: usize, small: bool) {
        if !small {
            self.stop();
        } else if accepted == FULL_ROUND {
            self.slot.get_or_init(|| {
                RwLock::new(Held::acquire(
                    self.root,
                    Access::Writer,
                    self.paths.iter().map(String::as_str),
                ))
            });
        }
    }

    fn leaf(&self, name: &str) -> Result<Option<CheckedFile>, String> {
        if let Some(slot) = self.slot.get() {
            if let Some(dirs) = slot.read().unwrap().as_ref() {
                return named_file(self.root, &dirs.checked_path(name)?);
            }
        }
        named_file(self.root, &checked_parent(self.root, name)?)
    }

    pub(super) fn open(&self, name: &str) -> Result<Option<CheckedFile>, String> {
        // Drop the guard before either reading bytes or using the original
        // path fallback. An unavailable length also ends parent reuse.
        let leaf = self.leaf(name);
        if !matches!(&leaf, Ok(Some(file)) if file.before.len() < SMALL as u64) {
            self.stop();
        }
        leaf
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn checkout() -> (tempfile::TempDir, PathBuf, Vec<String>) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let names = (0..64)
            .map(|i| format!("src/模块 {}/item{i}", i / 16))
            .collect::<Vec<_>>();
        for name in &names {
            let path = test_path(&root, name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"old").unwrap();
        }
        (temp, root, names)
    }

    fn test_path(root: &Path, name: &str) -> PathBuf {
        root.join(relative(name).unwrap())
    }

    #[test]
    fn read_ahead_can_end_reuse_before_the_last_sample_arrives() {
        let (_temp, root, names) = checkout();
        let later = &names[FULL_ROUND];
        let file = test_path(&root, later);
        for large in [true, false] {
            if large {
                fs::write(&file, vec![0; SMALL]).unwrap();
            } else {
                fs::remove_file(&file).unwrap();
            }
            let scan = FirstScan::new(&root, Access::Writer, &names).unwrap();
            for n in 1..FULL_ROUND {
                scan.observe(n, true);
            }
            // A worker has opened the next leaf. Its result is still
            // pending when the consumer receives the last small sample.
            let next = scan.open(later).unwrap();
            assert_eq!(next.is_some(), large);
            scan.observe(FULL_ROUND, true);
            assert!(scan.slot.get().unwrap().read().unwrap().is_none());
        }
    }

    #[test]
    fn writer_reopens_each_leaf_while_ancestors_are_held() {
        let (_temp, root, names) = checkout();
        let parent = root.join("src");
        let moved = root.join("moved");
        let held = Held::acquire(&root, Access::Writer, names.iter().map(String::as_str)).unwrap();
        let first = &names[0];
        let file = test_path(&root, first);
        assert_eq!(held.read(first, 3).unwrap(), b"old");
        assert_eq!(held.read(first, 2).unwrap_err(), "too_large");
        assert!(held.read("src/模块 0/ITEM0", 10).is_err());
        for bad in ["..", ".", "C:other", "sub\\name", "CON", "item0:stream", ""] {
            assert!(held.checked_path(&format!("src/模块 0/{bad}")).is_err());
        }
        // No leaf is open here. A directory handle must still prevent
        // an ancestor rename, and a replacement leaf must be observed.
        assert!(fs::rename(&parent, &moved).is_err());
        fs::rename(&file, parent.join("previous")).unwrap();
        fs::write(&file, b"new").unwrap();
        assert_eq!(held.read(first, 3).unwrap(), b"new");
        fs::rename(&file, parent.join("second")).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(held.read(first, 3).is_err());
        assert!(!super::super::inventory_leaf(&held.checked_path(first).unwrap()).unwrap_or(false));
        drop(held);
        fs::rename(parent, moved).unwrap();
    }

    #[test]
    fn writer_releases_partial_chains_and_shared_reads_never_pin() {
        let (_temp, root, names) = checkout();
        let acquire = |access| Held::acquire(&root, access, names.iter().map(String::as_str));
        assert!(acquire(Access::Shared).is_none());
        assert!(Held::acquire(
            &root,
            Access::Writer,
            names[..63].iter().map(String::as_str)
        )
        .is_none());
        let sparse = (0..64).map(|i| names[(i % 4) * 16].as_str());
        assert!(Held::acquire(&root, Access::Writer, sparse).is_none());
        let last = root.join("src").join("模块 3");
        let conflict = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY)
            .share_mode(FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(last)
            .unwrap();
        assert!(acquire(Access::Writer).is_none());
        assert_eq!(read_file(&root, &names[63], 3).unwrap(), b"old");
        let first = root.join("src").join("模块 0");
        let moved = root.join("src").join("moved");
        fs::rename(&first, &moved).unwrap();
        fs::rename(&moved, &first).unwrap();
        drop(conflict);
        assert!(acquire(Access::Writer).is_some());
    }

    #[test]
    fn writer_does_not_reuse_a_linked_parent_or_an_aliased_name() {
        let (_temp, root, names) = checkout();
        let acquire = |access| Held::acquire(&root, access, names.iter().map(String::as_str));
        let bad = names
            .iter()
            .map(|name| name.replacen("src/", "SRC/", 1))
            .collect::<Vec<_>>();
        assert!(Held::acquire(&root, Access::Writer, bad.iter().map(String::as_str)).is_none());
        let parent = root.join("src");
        let real = root.join("real");
        fs::rename(&parent, &real).unwrap();
        if let Err(error) = std::os::windows::fs::symlink_dir(&real, &parent) {
            assert_eq!(error.raw_os_error(), Some(1314));
            return;
        }
        assert!(acquire(Access::Writer).is_none());
        assert_eq!(
            read_file(&root, &names[0], 3).unwrap_err(),
            "link_or_reparse_point"
        );
    }
}
