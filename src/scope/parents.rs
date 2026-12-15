//! Short-lived parent handles for the Windows writer's complete rereads
//! and final Git inventories. Each phase opens and drops its own set.
//! Continue to query the whole chain and open a new leaf on every visit.
use super::{check_link, io_reason, named_file, read_file, relative, Access};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    path::{Component, Path, PathBuf, Prefix},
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
