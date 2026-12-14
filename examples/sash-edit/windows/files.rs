use std::fs::{File, OpenOptions};
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::path::{Component, Path, PathBuf, Prefix};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    Storage::FileSystem::{
        FileIdInfo, FileStandardInfo, FindClose, FindFirstFileW, GetDriveTypeW,
        GetFileInformationByHandleEx, GetFinalPathNameByHandleW, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO,
        FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FILE_STANDARD_INFO, WIN32_FIND_DATAW,
    },
};

pub(super) type Identity = (u64, [u8; 16]);

fn local_drive(root: &Path) -> Result<(), &'static str> {
    const DRIVE_FIXED: u32 = 3;
    let Some(Component::Prefix(prefix)) = root.components().next() else {
        return Err("unsupported_root");
    };
    let Prefix::VerbatimDisk(letter) = prefix.kind() else {
        return Err("unsupported_root");
    };
    let drive = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: drive is a live, NUL-terminated UTF-16 drive root.
    if unsafe { GetDriveTypeW(drive.as_ptr()) } != DRIVE_FIXED {
        return Err("unsupported_root");
    }
    Ok(())
}

// Look up the long name directly, including on volumes with 8.3 aliases.
// Use handles below for current attributes, which directory data can cache.
fn literal_entry(path: &Path, part: &str) -> Result<(), &'static str> {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut entry = WIN32_FIND_DATAW::default();
    // SAFETY: wide is NUL-terminated and entry is a writable result buffer.
    let search = unsafe { FindFirstFileW(wide.as_ptr(), &mut entry) };
    if search == INVALID_HANDLE_VALUE {
        return Err("path_spelling");
    }
    // SAFETY: FindFirstFileW returned this search handle and we close it once.
    if unsafe { FindClose(search) } == 0 {
        return Err("path_spelling");
    }
    let actual = entry.cFileName.iter().copied().take_while(|&c| c != 0);
    if !actual.eq(part.encode_utf16()) {
        return Err("path_spelling");
    }
    if entry.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("link_or_reparse_point");
    }
    Ok(())
}

fn check_type(file: &File, directory: bool) -> Result<(), &'static str> {
    let info = file.metadata().map_err(|_| "unsafe_file")?;
    if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("link_or_reparse_point");
    }
    if (directory && !info.is_dir()) || (!directory && !info.is_file()) {
        return Err("unsafe_file");
    }
    Ok(())
}

// Retain the ancestors through both opens and the file identity comparison.
struct Probe {
    path: PathBuf,
    file: File,
    _parents: Vec<File>,
}

// The caller supplies a canonical root and a validated slash-separated name.
fn probe(root: &Path, name: &str) -> Result<Probe, &'static str> {
    local_drive(root)?;
    let mut parents = Vec::new();
    let mut path = root.to_owned();
    for part in name.split('/') {
        // An attributes-only open can still allow a directory rename on Windows.
        // Request list access for sharing checks, without enumerating any names.
        let parent = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)
            .map_err(|_| "unsafe_parent")?;
        check_type(&parent, true)?;
        parents.push(parent);
        path.push(part);
        literal_entry(&path, part)?;
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&path)
        .map_err(|_| "open_failed")?;
    Ok(Probe {
        path,
        file,
        _parents: parents,
    })
}

fn identity(path: &Path, file: &File) -> Result<Identity, &'static str> {
    check_type(file, false)?;
    let handle = file.as_raw_handle();
    let expected = path.as_os_str().encode_wide();
    let mut actual = vec![0u16; expected.clone().count() + 1];
    // SAFETY: file stays open and actual has room for the requested UTF-16 units.
    let len =
        unsafe { GetFinalPathNameByHandleW(handle, actual.as_mut_ptr(), actual.len() as u32, 0) }
            as usize;
    if len == 0 || len >= actual.len() || !expected.eq(actual[..len].iter().copied()) {
        return Err("path_spelling");
    }
    let mut standard = FILE_STANDARD_INFO::default();
    let mut id = FILE_ID_INFO::default();
    // SAFETY: file stays open. Each information class has its matching writable
    // Win32 structure and exact byte count.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileStandardInfo,
            std::ptr::from_mut(&mut standard).cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        ) != 0
            && GetFileInformationByHandleEx(
                handle,
                FileIdInfo,
                std::ptr::from_mut(&mut id).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            ) != 0
    };
    if !ok
        || standard.DeletePending
        || standard.NumberOfLinks != 1
        || id.FileId.Identifier == [0; 16]
    {
        return Err("unsafe_file");
    }
    Ok((id.VolumeSerialNumber, id.FileId.Identifier))
}

pub(super) fn open(root: &Path, name: &str) -> Result<(File, Identity), &'static str> {
    let observed = probe(root, name)?;
    let id = identity(&observed.path, &observed.file)?;
    // Keep the observed object alive through the second open to prevent ID reuse.
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&observed.path)
        .map_err(|_| "open_failed")?;
    if identity(&observed.path, &file)? != id {
        return Err("file_identity_changed");
    }
    Ok((file, id))
}

pub(super) fn recheck(
    root: &Path,
    name: &str,
    file: &File,
    id: &Identity,
) -> Result<(), &'static str> {
    let current = probe(root, name)?;
    if identity(&current.path, &current.file)? != *id || identity(&current.path, file)? != *id {
        return Err("file_identity_changed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn literal_path_and_held_identity_are_required() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("Src")).unwrap();
        let path = root.join("Src").join("示例.txt");
        fs::write(&path, b"unchanged").unwrap();
        assert!(open(&root, "src/示例.txt").is_err());
        assert!(open(&root, "Src/示例.TXT").is_err());
        let (file, id) = open(&root, "Src/示例.txt").unwrap();
        recheck(&root, "Src/示例.txt", &file, &id).unwrap();
        assert!(OpenOptions::new().write(true).open(&path).is_err());
        let wrong = (id.0 ^ 1, id.1);
        assert!(recheck(&root, "Src/示例.txt", &file, &wrong).is_err());
        assert_eq!(fs::read(path).unwrap(), b"unchanged");
    }

    #[test]
    fn refuses_hard_links_and_missing_targets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::write(root.join("source"), b"text").unwrap();
        let observed = probe(&root, "source").unwrap();
        let id = identity(&observed.path, &observed.file).unwrap();
        fs::hard_link(root.join("source"), root.join("alias")).unwrap();
        assert_eq!(
            recheck(&root, "source", &observed.file, &id),
            Err("unsafe_file")
        );
        assert!(open(&root, "source").is_err());
        assert!(open(&root, "alias").is_err());
        assert!(open(&root, "missing").is_err());
        assert!(!root.join("missing").exists());
    }

    #[test]
    fn parent_rename_is_blocked_until_the_probe_releases_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let parent = root.join("src");
        let moved = root.join("moved");
        fs::create_dir(&parent).unwrap();
        fs::write(parent.join("item"), b"original").unwrap();
        let observed = probe(&root, "src/item").unwrap();
        // An open child can itself block a rename. Isolate the parent guard.
        drop(observed.file);
        assert_eq!(parent.canonicalize().unwrap(), parent);
        assert_eq!(moved.parent(), Some(root.as_path()));
        assert!(!moved.exists());
        assert!(fs::rename(&parent, &moved).is_err());
        drop(observed._parents);
        fs::rename(&parent, &moved).unwrap();
        assert_eq!(fs::read(moved.join("item")).unwrap(), b"original");
    }

    #[test]
    fn refuses_directory_reparse_points() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("real")).unwrap();
        fs::write(root.join("real").join("text"), b"text").unwrap();
        if let Err(error) = std::os::windows::fs::symlink_dir(root.join("real"), root.join("link"))
        {
            // Windows can require the symbolic link privilege outside Developer Mode.
            assert_eq!(error.raw_os_error(), Some(1314));
            return;
        }
        assert_eq!(
            open(&root, "link/text").unwrap_err(),
            "link_or_reparse_point"
        );
    }
}
