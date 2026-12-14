//! Local, immutable query results. Each operation checks the configured
//! directory. The per-user state directory must be trusted by its owner.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::env;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SCHEMA: u32 = 1;
const TTL: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_RECORD: u64 = 16 * 1024 * 1024;
const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_COUNT: usize = 128;
const ID_CHARS: usize = 24;

/// Keep storage failures distinct from the search verdict or native exit.
/// Never include the configured path or any user content in this hint.
pub(crate) fn unsaved(data: &mut serde_json::Value, reason: String) {
    let hint = match reason.as_str() {
        "unsafe_state_dir" | "state_in_workspace" | "state_dir_not_private" | "state_dir_unavailable" => {
            "Use a private absolute SASH_STATE_DIR outside the workspace without '..', links or junctions."
        }
        "state_permission_denied" => "Check write access to the private SASH_STATE_DIR.",
        "result_too_large" => "This record exceeds the local size limit.",
        _ => "Check result storage before relying on a saved ID.",
    };
    let action = match data["kind"].as_str() {
        Some("run") => "No output was saved. Do not automatically repeat the command.",
        Some("replacement_plan") => "No plan was issued. Save a fresh baseline before editing.",
        _ if data["verdict"] == "observed" => {
            "Get a saved find ID before editing if you need verification."
        }
        _ => "No new ID was saved. Keep the original baseline ID.",
    };
    data["storage_error"] = serde_json::json!(reason);
    data["storage_hint"] = serde_json::json!(format!("{hint} {action}"));
}

#[derive(Serialize, Deserialize)]
struct Record<T> {
    schema: u32,
    id: String,
    root: PathBuf,
    saved_at: u64,
    value: T,
}

fn io_error(e: io::Error) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => "result_not_found".into(),
        io::ErrorKind::PermissionDenied => "state_permission_denied".into(),
        kind => format!("state_io: {kind}"),
    }
}

fn timestamp(t: SystemTime) -> Result<u64, String> {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| "invalid_system_clock".into())
}

fn state_dir() -> Result<PathBuf, String> {
    if let Some(dir) = env::var_os("SASH_STATE_DIR") {
        return Ok(PathBuf::from(dir));
    }
    #[cfg(windows)]
    if let Some(dir) = env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty()) {
        return Ok(PathBuf::from(dir).join("sash"));
    }
    let base = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/state"))
        })
        .ok_or("state_dir_unavailable")?;
    Ok(base.join("sash"))
}

fn linked(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.is_file() && meta.nlink() != 1 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

fn valid_id(id: &str) -> bool {
    id.len() == ID_CHARS + 1 && id.starts_with('R') && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

struct Store {
    root: PathBuf,
    dir: PathBuf,
}

impl Store {
    fn open(root: &Path, state: &Path, create: bool) -> Result<Self, String> {
        if !state.is_absolute() || state.components().any(|c| c == Component::ParentDir) {
            return Err("unsafe_state_dir".into());
        }
        #[cfg(windows)]
        {
            use std::path::Prefix;
            match state.components().next() {
                Some(Component::Prefix(p))
                    if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) => {}
                _ => return Err("unsafe_state_dir".into()),
            }
        }
        let root = root.canonicalize().map_err(io_error)?;
        let dir = state.join("results-v1");
        // Walk from the volume root down. Check the workspace boundary before
        // creating anything, even when the override has several missing parents.
        for path in dir.ancestors().collect::<Vec<_>>().into_iter().rev() {
            let meta = match fs::symlink_metadata(path) {
                Ok(meta) => meta,
                Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
                    let mut builder = fs::DirBuilder::new();
                    builder.recursive(false);
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::DirBuilderExt;
                        builder.mode(0o700);
                    }
                    if let Err(e) = builder.create(path) {
                        if e.kind() != io::ErrorKind::AlreadyExists {
                            return Err(io_error(e));
                        }
                    }
                    fs::symlink_metadata(path).map_err(io_error)?
                }
                Err(e) => return Err(io_error(e)),
            };
            if linked(&meta) || !meta.is_dir() {
                return Err("unsafe_state_dir".into());
            }
            let resolved = path.canonicalize().map_err(io_error)?;
            if resolved.starts_with(&root)
                || (cfg!(windows)
                    && resolved.to_string_lossy().to_lowercase()
                        == root.to_string_lossy().to_lowercase())
            {
                return Err("state_in_workspace".into());
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if fs::symlink_metadata(&dir).map_err(io_error)?.mode() & 0o077 != 0 {
                return Err("state_dir_not_private".into());
            }
        }
        Ok(Self { root, dir })
    }

    fn save<T: Serialize>(&self, value: &T) -> Result<String, String> {
        let mut pending = tempfile::Builder::new()
            .prefix("R")
            .rand_bytes(ID_CHARS)
            .suffix(".part")
            .tempfile_in(&self.dir)
            .map_err(io_error)?;
        let id = pending
            .path()
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| valid_id(s))
            .ok_or("invalid_generated_id")?
            .to_owned();
        let record = Record {
            schema: SCHEMA,
            root: self.root.clone(),
            id: id.clone(),
            saved_at: timestamp(SystemTime::now())?,
            value,
        };
        let mut data = Bounded(Vec::new());
        serde_json::to_writer(&mut data, &record).map_err(|err| {
            if err.is_io() {
                "result_too_large"
            } else {
                "result_encode_failed"
            }
        })?;
        pending.write_all(&data.0).map_err(io_error)?;
        pending.as_file().sync_all().map_err(io_error)?;
        let path = self.dir.join(format!("{id}.json"));
        // Readers see a complete file or no file. Never overwrite a prior ID.
        let file = pending
            .persist_noclobber(&path)
            .map_err(|e| io_error(e.error))?;
        drop(file);
        if let Err(e) = prune(&self.dir, &path, MAX_COUNT, MAX_BYTES) {
            remove(&path)?;
            return Err(e);
        }
        Ok(id)
    }

    fn load<T: DeserializeOwned>(&self, id: &str, now: u64) -> Result<T, String> {
        if !valid_id(id) {
            return Err("invalid_result_id".into());
        }
        let path = self.dir.join(format!("{id}.json"));
        let meta = fs::symlink_metadata(&path).map_err(io_error)?;
        if !meta.is_file() || linked(&meta) {
            return Err("unsafe_result_file".into());
        }
        if meta.len() > MAX_RECORD {
            return Err("result_too_large".into());
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
            options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let file = options.open(&path).map_err(io_error)?;
        let opened = file.metadata().map_err(io_error)?;
        if !opened.is_file() || linked(&opened) {
            return Err("unsafe_result_file".into());
        }
        let mut data = Vec::new();
        file.take(MAX_RECORD + 1)
            .read_to_end(&mut data)
            .map_err(io_error)?;
        if data.len() as u64 > MAX_RECORD {
            return Err("result_too_large".into());
        }
        let record: Record<T> = serde_json::from_slice(&data).map_err(|_| "invalid_result")?;
        if record.schema != SCHEMA || record.id != id {
            return Err("incompatible_result".into());
        }
        if record.root != self.root {
            return Err("result_root_mismatch".into());
        }
        let age = now
            .checked_sub(record.saved_at)
            .ok_or("invalid_result_time")?;
        if age >= TTL.as_secs() {
            remove(&path)?;
            return Err("result_expired".into());
        }
        Ok(record.value)
    }
}

// Cap serialized bytes, including the envelope and JSON escaping.
struct Bounded(Vec<u8>);

impl Write for Bounded {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > MAX_RECORD as usize - self.0.len() {
            return Err(io::Error::other("result_too_large"));
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn remove(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_error(e)),
    }
}

// Prune on publication. Only exact store-owned basenames are eligible, and
// recently created .part files belong to writers still in progress.
fn prune(dir: &Path, keep: &Path, max_count: usize, max_bytes: u64) -> Result<(), String> {
    let now = SystemTime::now();
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let name = entry.file_name();
        let Some((id, ext @ ("json" | "part"))) = name.to_str().and_then(|s| s.rsplit_once('.'))
        else {
            continue;
        };
        if !valid_id(id) {
            continue;
        }
        let path = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(io_error(e)),
        };
        if linked(&meta) || !meta.is_file() {
            continue;
        }
        let modified = meta.modified().map_err(io_error)?;
        if path != keep && now.duration_since(modified).unwrap_or_default() >= TTL {
            remove(&path)?;
        } else if ext == "json" {
            entries.push((path == keep, modified, path, meta.len()));
        }
    }
    entries.sort_unstable();
    let mut bytes = 0u64;
    for (i, (_, _, path, size)) in entries.into_iter().rev().enumerate() {
        bytes = bytes.saturating_add(size);
        if i >= max_count || bytes > max_bytes {
            remove(&path)?;
        }
    }
    Ok(())
}

pub fn save<T: Serialize>(root: &Path, value: &T) -> Result<String, String> {
    Store::open(root, &state_dir()?, true)?.save(value)
}

pub fn load<T: DeserializeOwned>(root: &Path, id: &str) -> Result<T, String> {
    Store::open(root, &state_dir()?, false)?.load(id, timestamp(SystemTime::now())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::{tempdir, TempDir};

    fn fixture() -> (TempDir, Store) {
        let temp = tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let root = base.join("workspace");
        fs::create_dir(&root).unwrap();
        let store = Store::open(&root, &base.join("state"), true).unwrap();
        (temp, store)
    }

    #[test]
    fn opaque_unique_ids_are_bound_to_schema_and_workspace() {
        let (_temp, store) = fixture();
        let id = store.save(&"保留原文\n").unwrap();
        assert_ne!(store.save(&"保留原文\n").unwrap(), id);
        let now = timestamp(SystemTime::now()).unwrap();
        for _ in 0..2 {
            assert_eq!(store.load::<String>(&id, now).unwrap(), "保留原文\n");
        }
        let state = store.dir.parent().unwrap();
        let other = Store::open(state, state, false);
        assert_eq!(other.err().unwrap(), "state_in_workspace");
        let other_root = store.root.join("nested");
        fs::create_dir(&other_root).unwrap();
        let other = Store::open(&other_root, state, false).unwrap();
        assert_eq!(
            other.load::<String>(&id, now).unwrap_err(),
            "result_root_mismatch"
        );
        let file = store.dir.join(format!("{id}.json"));
        let mut record: Record<String> = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        record.schema += 1;
        fs::write(file, serde_json::to_vec(&record).unwrap()).unwrap();
        assert_eq!(
            store.load::<String>(&id, now).unwrap_err(),
            "incompatible_result"
        );
    }

    #[test]
    fn rejects_traversal_oversize_and_workspace_before_writing() {
        let (_temp, store) = fixture();
        for id in [
            "",
            "..",
            "../secret",
            "R123.json",
            "R01234567890123456789012/",
        ] {
            assert_eq!(
                store.load::<String>(id, 0).unwrap_err(),
                "invalid_result_id"
            );
        }
        let nested = store.root.join("must-not-create/state");
        assert!(Store::open(&store.root, &nested, true).is_err());
        assert!(!store.root.join("must-not-create").exists());
        assert!(Store::open(&store.root, Path::new("relative"), true).is_err());
        let large = "x".repeat(MAX_RECORD as usize);
        assert_eq!(store.save(&large).unwrap_err(), "result_too_large");
        assert_eq!(fs::read_dir(&store.dir).unwrap().count(), 0);
    }

    #[test]
    fn load_enforces_expiration_without_waiting_for_a_write() {
        let (_temp, store) = fixture();
        let id = store.save(&42).unwrap();
        let path = store.dir.join(format!("{id}.json"));
        let record: Record<u32> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let expires = record.saved_at + TTL.as_secs();
        assert_eq!(store.load::<u32>(&id, expires - 1).unwrap(), 42);
        assert_eq!(
            store.load::<u32>(&id, expires).unwrap_err(),
            "result_expired"
        );
        assert!(!path.exists());
    }

    #[test]
    fn cleanup_respects_both_budgets_and_unrelated_files() {
        let (_temp, store) = fixture();
        let now = SystemTime::now();
        let seed = |i: u32, ext: &str, age: Duration| {
            let path = store.dir.join(format!("R{i:024}.{ext}"));
            let mut f = fs::File::create(&path).unwrap();
            f.write_all(b"abcd").unwrap();
            f.set_modified(now - age).unwrap();
            path
        };
        let keep = seed(1, "json", Duration::ZERO);
        let newer = seed(2, "json", Duration::from_secs(120));
        let older = seed(3, "json", Duration::from_secs(240));
        let expired = seed(4, "json", TTL * 2);
        let abandoned = seed(5, "part", TTL * 2);
        let writing = seed(6, "part", Duration::ZERO);
        let other = store.dir.join("notes.json");
        fs::write(&other, "untouched").unwrap();
        prune(&store.dir, &keep, 2, MAX_BYTES).unwrap();
        assert!(newer.exists() && !older.exists());
        assert!(!expired.exists() && !abandoned.exists());
        prune(&store.dir, &keep, MAX_COUNT, 7).unwrap();
        assert!(!newer.exists() && keep.exists() && writing.exists());
        assert_eq!(fs::read_to_string(other).unwrap(), "untouched");
    }

    #[cfg(unix)]
    #[test]
    fn rejects_linked_directories_and_records() {
        use std::os::unix::fs::symlink;
        let (_temp, store) = fixture();
        let state = store.dir.parent().unwrap();
        let alias = state.join("alias");
        symlink(&store.root, &alias).unwrap();
        assert!(Store::open(&store.root, &alias, true).is_err());
        assert!(!store.root.join("results-v1").exists());
        let id = store.save(&1).unwrap();
        let file = store.dir.join(format!("{id}.json"));
        let moved = state.join("outside");
        fs::rename(&file, &moved).unwrap();
        symlink(moved, &file).unwrap();
        let now = timestamp(SystemTime::now()).unwrap();
        assert_eq!(
            store.load::<u32>(&id, now).unwrap_err(),
            "unsafe_result_file"
        );
    }
}
