//! Enumerate literal, root-relative paths. Git supplies names, never file contents.
//! Directory checks assume cooperative writers. Callers must keep the host's
//! filesystem sandbox in force to protect against concurrent link substitution.

#[cfg(windows)]
pub(crate) mod parents;
#[cfg(all(test, windows))]
mod writer_scan_tests;

use crate::filters::Globs;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::env;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Tracked,
    Working,
    Directory,
}

/// The starting point of an observation. Scope rules and literal path
/// filters still apply even at the root of a checkout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Boundary {
    GitRoot,
    GitSubdirectory,
    Directory,
    FixedCommit,
}

#[derive(Debug, Default)]
pub struct Listing {
    pub boundary: Option<Boundary>,
    pub index_sha256: Option<String>,
    pub files: Vec<String>,
    pub issues: Vec<Issue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Issue {
    pub path: String,
    pub reason: String,
    /// First invalid UTF-8 sequence in the observed bytes, including any BOM.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalid_utf8_at: Option<usize>,
}

impl Issue {
    pub fn new(path: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            reason: reason.into(),
            invalid_utf8_at: None,
        }
    }
}

impl Listing {
    fn issue(&mut self, path: &str, reason: &str) {
        self.issues.push(Issue::new(path, reason));
    }
}

fn io_reason(error: io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => "not_found".into(),
        io::ErrorKind::PermissionDenied => "permission_denied".into(),
        kind => format!("io_error: {kind}"),
    }
}

#[cfg(windows)]
fn valid_name(name: &str) -> bool {
    // Reject alternate data streams, device aliases and Win32 spelling aliases.
    if name.contains(':') || name.ends_with([' ', '.']) {
        return false;
    }
    let stem = name.split('.').next().unwrap_or("").trim_end();
    if stem.len() > "CONOUT$".len() {
        return true;
    }
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
    {
        return false;
    }
    !stem.split_at_checked(3).is_some_and(|(prefix, digit)| {
        (prefix.eq_ignore_ascii_case("COM") || prefix.eq_ignore_ascii_case("LPT"))
            && matches!(
                digit,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
    })
}

// "." selects the whole root. Parent components are rejected even if the final
// path would land under the root. No globbing, case folding or Git pathspecs.
fn checked_parts<'a>(name: &'a str, mut visit: impl FnMut(&'a str)) -> Result<(), String> {
    if name.is_empty() || name.contains('\0') {
        return Err("unsafe_path".into());
    }
    for component in Path::new(name).components() {
        match component {
            Component::CurDir => continue,
            Component::Normal(part) => {
                let part = part.to_str().ok_or("path_not_utf8")?;
                #[cfg(windows)]
                if !valid_name(part) {
                    return Err("unsafe_path".into());
                }
                visit(part);
            }
            _ => return Err("unsafe_path".into()),
        }
    }
    Ok(())
}

pub(crate) fn relative(name: &str) -> Result<String, String> {
    let mut parts = Vec::new();
    checked_parts(name, |part| parts.push(part))?;
    Ok(parts.join("/"))
}

fn check_link(meta: &Metadata) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err("link_or_reparse_point".into());
        }
    }
    if meta.file_type().is_symlink() {
        return Err("link_or_reparse_point".into());
    }
    Ok(())
}

fn metadata(path: &Path) -> Result<Metadata, String> {
    let meta = fs::symlink_metadata(path).map_err(io_reason)?;
    check_link(&meta)?;
    Ok(meta)
}

// The caller has already validated the relative name. Check each ancestor
// before descending. Concurrent Git requests can share a check started
// after both requests arrived. A later request always needs a fresh check.
fn checked_parent(root: &Path, name: &str) -> Result<PathBuf, String> {
    let mut path = root.to_owned();
    for part in name.split('/') {
        metadata(&path)?;
        path.push(part);
    }
    Ok(path)
}

fn check_regular(meta: &Metadata) -> Result<(), String> {
    check_link(meta)?;
    if !meta.is_file() {
        return Err("not_regular_file".into());
    }
    Ok(())
}

fn regular_file(root: &Path, name: &str) -> Result<PathBuf, String> {
    let path = checked_parent(root, name)?;
    check_regular(&fs::symlink_metadata(&path).map_err(io_reason)?)?;
    Ok(path)
}

#[cfg(windows)]
fn verbatim_drive(root: &Path) -> bool {
    matches!(root.components().next(), Some(Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::VerbatimDisk(_)))
}

pub fn read_file(root: &Path, path: &str, max: u64) -> Result<Vec<u8>, String> {
    let name = relative(path)?;
    #[cfg(windows)]
    if verbatim_drive(root) {
        // OPEN_REPARSE_POINT opens the leaf itself. Inspect the handle
        // before reading. If opening failed, retain the path diagnostic.
        return match open_leaf(&checked_parent(root, &name)?) {
            Ok(file) => CheckedFile::new(file)?.read(max),
            Err(reason) => {
                regular_file(root, &name)?;
                Err(reason)
            }
        };
    }
    read_checked(regular_file(root, &name)?, max)
}

fn open_leaf(path: &Path) -> Result<fs::File, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options.open(path).map_err(io_reason)
}

fn read_checked(path: PathBuf, max: u64) -> Result<Vec<u8>, String> {
    CheckedFile::new(open_leaf(&path)?)?.read(max)
}

#[derive(Debug)]
struct CheckedFile {
    file: fs::File,
    before: Metadata,
}

impl CheckedFile {
    fn new(file: fs::File) -> Result<Self, String> {
        let before = file.metadata().map_err(io_reason)?;
        check_regular(&before)?;
        Ok(Self { file, before })
    }

    fn read(self, max: u64) -> Result<Vec<u8>, String> {
        let Self { mut file, before } = self;
        if before.len() > max {
            return Err("too_large".into());
        }
        let mut data = Vec::with_capacity(before.len().min(8 * 1024 * 1024) as usize + 1);
        (&mut file)
            .take(max.saturating_add(1))
            .read_to_end(&mut data)
            .map_err(io_reason)?;
        if data.len() as u64 > max {
            return Err("too_large".into());
        }
        let after = file.metadata().map_err(io_reason)?;
        if data.len() as u64 != before.len()
            || after.len() != before.len()
            || before.modified().ok() != after.modified().ok()
        {
            return Err("changed_during_read".into());
        }
        Ok(data)
    }
}

// Ancestors passed checked_parent. The same handle supplies the leaf
// attributes, normalized Git spelling and bytes, in that order.
// Keep the path-based fallback for non-drive roots and unavailable handles.
#[cfg(windows)]
fn named_file(root: &Path, path: &Path) -> Result<Option<CheckedFile>, String> {
    if !verbatim_drive(root) {
        return Ok(None);
    }
    let Ok(file) = open_leaf(path) else {
        return Ok(None);
    };
    checked_name(path, file)
}

#[cfg(windows)]
fn checked_name(path: &Path, file: fs::File) -> Result<Option<CheckedFile>, String> {
    use std::os::windows::{ffi::OsStrExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;

    let Ok(before) = file.metadata() else {
        return Ok(None);
    };
    check_regular(&before)?;
    let checked = CheckedFile { file, before };
    let expected = path.as_os_str().encode_wide();
    let mut buffer = vec![0u16; expected.clone().count() + 1];
    // SAFETY: file stays open and the buffer has space for the requested
    // number of UTF-16 code units, including the terminating zero.
    let len = unsafe {
        GetFinalPathNameByHandleW(
            checked.file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    if len == 0 {
        return Ok(None);
    }
    if len >= buffer.len() || !expected.eq(buffer[..len].iter().copied()) {
        return Err("ambiguous_git_path".into());
    }
    Ok(Some(checked))
}

// A Git inventory needs a current spelling and file type, never the contents.
// Inspect both on one handle with no data access, including for locked files.
#[cfg(windows)]
fn inventory_leaf(path: &Path) -> Result<bool, String> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

    let Ok(file) = OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    else {
        return Ok(false);
    };
    Ok(checked_name(path, file)?.is_some())
}

fn under(path: &str, prefix: &str) -> bool {
    prefix.is_empty()
        || path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|s| s.starts_with('/'))
}

fn selected(path: &str, filters: &[String]) -> bool {
    filters.iter().any(|prefix| under(path, prefix))
}

fn excluded(name: &str, names: &[&str]) -> bool {
    if cfg!(windows) {
        names.iter().any(|n| name.eq_ignore_ascii_case(n))
    } else {
        names.contains(&name)
    }
}

fn directory(root: &Path, filters: &[String], globs: &Globs, listing: &mut Listing) {
    let mut stack = vec![String::new()];
    while let Some(dir) = stack.pop() {
        let folder = root.join(&dir);
        if let Err(reason) = metadata(&folder) {
            listing.issue(&dir, &reason);
            continue;
        }
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(e) => {
                listing.issue(&dir, &io_reason(e));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    listing.issue(&dir, &io_reason(e));
                    continue;
                }
            };
            let name = match entry.file_name().into_string() {
                Ok(name) => name,
                Err(raw) => {
                    if selected(&dir, filters) {
                        let escaped = raw.as_encoded_bytes().escape_ascii();
                        let prefix = if dir.is_empty() { "." } else { &dir };
                        listing.issue(&format!("{prefix}/<non-utf8:{escaped}>"), "path_not_utf8");
                    }
                    continue;
                }
            };
            let path = if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            };
            let wanted = selected(&path, filters);
            if !wanted && !filters.iter().any(|p| under(p, &path)) {
                continue;
            }
            let file = wanted && globs.matches(&path);
            let descend = globs.can_descend(&path);
            if !file && !descend {
                continue;
            }
            if excluded(&name, &[".git"]) {
                continue;
            }
            if relative(&path).is_err() {
                listing.issue(&path, "unsafe_path");
                continue;
            }
            match metadata(&entry.path()) {
                Err(reason) => listing.issue(&path, &reason),
                Ok(meta) if meta.is_dir() => {
                    if descend && !excluded(&name, &[".sash", ".local", "target", "node_modules"]) {
                        stack.push(path);
                    }
                }
                Ok(meta) if file && !meta.is_file() => listing.issue(&path, "not_regular_file"),
                Ok(_) if file => listing.files.push(path),
                Ok(_) => {}
            }
        }
    }
}

fn git_executable(root: &Path) -> Result<PathBuf, String> {
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    // Only a trusted launcher may select an installation. No project file
    // or MCP request participates. Never fall back if the selection fails.
    if let Some(value) = env::var_os("SASH_GIT_EXE") {
        let invalid = || "invalid_git_executable".to_owned();
        let path = Path::new(&value);
        let named_git = |p: &Path| {
            p.file_name().is_some_and(|n| {
                if cfg!(windows) {
                    n.eq_ignore_ascii_case(std::ffi::OsStr::new(name))
                } else {
                    n == name
                }
            })
        };
        if !path.is_absolute()
            || !named_git(path)
            || path.components().any(|p| p == Component::ParentDir)
        {
            return Err(invalid());
        }
        let exe = path.canonicalize().map_err(|_| invalid())?;
        let workspace = root.canonicalize().map_err(|_| invalid())?;
        if !exe.is_file() || !named_git(&exe) || exe.starts_with(workspace) {
            return Err(invalid());
        }
        return Ok(exe);
    }
    // Never use the Windows current-directory lookup or a workspace-local Git.
    let search = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&search)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .filter_map(|path| path.canonicalize().ok())
        .find(|path| path.is_file() && !path.starts_with(root))
        .ok_or_else(|| "git_not_found".into())
}

pub(crate) fn git_command(root: &Path) -> Result<Command, String> {
    // Dropping a host's repository selection could give a valid answer
    // about a different checkout. Never follow or disclose those paths.
    if ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR"]
        .iter()
        .any(|key| env::var_os(key).is_some())
    {
        return Err("git_context_override".into());
    }
    let mut command = Command::new(git_executable(root)?);
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            command.env_remove(key);
        }
    }
    command
        .current_dir(root)
        .stdin(Stdio::null())
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.untrackedCache=false",
            "-c",
            "submodule.recurse=false",
        ]);
    Ok(command)
}

pub(crate) fn index_command(root: &Path) -> Result<Command, String> {
    // Fixed commit reads use git_command directly and never consult the index.
    if env::var_os("GIT_INDEX_FILE").is_some() {
        return Err("git_context_override".into());
    }
    git_command(root)
}

fn index_entry(record: &[u8]) -> Result<(&[u8], Option<&'static str>), String> {
    let tab = record
        .iter()
        .position(|&b| b == b'\t')
        .ok_or("invalid_git_index_record")?;
    let mut fields = record[..tab].split(|&b| b == b' ');
    let mode = fields.next();
    let _oid = fields.next();
    let reason = match (mode, fields.next()) {
        (_, Some(b"1" | b"2" | b"3")) => Some("unmerged_index"),
        (Some(b"100644" | b"100755"), Some(b"0")) => None,
        (Some(b"120000"), Some(b"0")) => Some("link_or_reparse_point"),
        (Some(b"160000"), Some(b"0")) => Some("submodule"),
        _ => Some("invalid_git_index_record"),
    };
    Ok((&record[tab + 1..], reason))
}

// With -t, Git labels each record before any user-controlled bytes. An
// untracked path can itself look exactly like a stage record (including a tab).
fn working_entry(record: &[u8]) -> Result<(&[u8], Option<&'static str>), String> {
    match record {
        [b'?', b' ', path @ ..] if !path.is_empty() => {
            // Git can collapse an untracked nested checkout to "name/".
            // Filter it as a blocked ancestor. A file glob that misses
            // the marker can still match a hidden descendant.
            match path.strip_suffix(b"/") {
                Some([]) => Err("invalid_git_working_record".into()),
                Some(dir) => Ok((dir, Some("untracked_directory"))),
                None => Ok((path, None)),
            }
        }
        [b'H' | b'S' | b'M', b' ', entry @ ..] => {
            index_entry(entry).map_err(|_| "invalid_git_working_record".into())
        }
        _ => Err("invalid_git_working_record".into()),
    }
}

pub(crate) fn index_path(raw: &str) -> Result<&str, String> {
    // Compare with the normalized components without rebuilding every index
    // path. Keep validating after a mismatch so unsafe paths take precedence.
    let mut original = raw.split('/');
    let mut canonical = true;
    checked_parts(raw, |part| canonical &= original.next() == Some(part))?;
    if !canonical || original.next().is_some() {
        return Err("ambiguous_git_path".into());
    }
    Ok(raw)
}

#[cfg(windows)]
fn verify_spelling(canonical_root: &Path, path: &Path, name: &str) -> Result<(), String> {
    let resolved = path.canonicalize().map_err(io_reason)?;
    let relative = resolved
        .strip_prefix(canonical_root)
        .map_err(|_| "ambiguous_git_path")?;
    if relative
        .to_str()
        .is_none_or(|p| p.replace('\\', "/") != name)
    {
        return Err("ambiguous_git_path".into());
    }
    Ok(())
}

type AcceptRead<'a> = dyn FnMut(&str, Result<Vec<u8>, String>) -> usize + 'a;

/// The caller charges bytes in sorted order and returns the number of
/// further reads guaranteed to start within the remaining byte budget.
pub(crate) struct FirstRead<'a> {
    pub max_files: usize,
    pub max_file: u64,
    pub allowance: usize,
    pub accept: &'a mut AcceptRead<'a>,
}

fn git_boundary(root: &Path) -> Result<Boundary, String> {
    // A linked worktree can have a .git file. Never ask for a parent path.
    match fs::symlink_metadata(root.join(".git")) {
        Ok(meta) => {
            check_link(&meta)?;
            Ok(Boundary::GitRoot)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Boundary::GitSubdirectory),
        Err(e) => Err(io_reason(e)),
    }
}

fn stage_listing(
    root: &Path,
    at_root: bool,
    working: bool,
) -> Result<std::process::Output, String> {
    let mut command = index_command(root)?;
    if at_root {
        // An invalid .git directory can make ls-files silently discover a
        // parent repository. Keep Git's own discovery and ownership checks,
        // but require it to stop before looking in the parent.
        if let Some(parent) = root.parent() {
            let sep = if cfg!(windows) { b';' } else { b':' };
            if parent.as_os_str().as_encoded_bytes().contains(&sep) {
                // This name cannot be represented as one Git ceiling entry.
                // Check the prefix explicitly for this uncommon case.
                let prefix = git_command(root)?
                    .args(["rev-parse", "--is-inside-work-tree", "--show-prefix"])
                    .output()
                    .map_err(|e| format!("git_start: {}", io_reason(e)))?;
                if !prefix.status.success() || prefix.stdout != b"true\n\n" {
                    return Err("git_root_unverified".into());
                }
            } else {
                command.env("GIT_CEILING_DIRECTORIES", parent);
            }
        }
    }
    command.args(["ls-files", "-z", "--stage"]);
    if working {
        command.args(["-t", "--cached", "--others", "--exclude-standard"]);
    }
    let output = command
        .output()
        .map_err(|e| format!("git_start: {}", io_reason(e)))?;
    if !output.status.success() {
        return Err(format!("git_ls_files_failed: {}", output.status));
    }
    Ok(output)
}

// The untagged --stage stream is exactly the sequence hashed in git_files.
// Validate its framing without resolving names, opening tracked files or
// asking Git about untracked paths. Even paths outside the filters matter.
fn stage_digest(bytes: &[u8]) -> Option<String> {
    if !bytes.is_empty() {
        for record in bytes.strip_suffix(&[0])?.split(|&b| b == 0) {
            let (path, problem) = index_entry(record).ok()?;
            if path.is_empty() || problem == Some("invalid_git_index_record") {
                return None;
            }
        }
    }
    Some(format!("{:x}", Sha256::digest(bytes)))
}

pub(crate) fn stable_index(root: &Path) -> Option<String> {
    let observe = || {
        if git_boundary(root).ok()? != Boundary::GitRoot {
            return None;
        }
        let output = stage_listing(root, true, false).ok()?;
        if !output.stderr.is_empty() {
            return None;
        }
        stage_digest(&output.stdout)
    };
    let first = observe()?;
    (first == observe()?).then_some(first)
}

// Only the separate editor operates during an approved quiet period.
// Read-only CLI and MCP requests must never restrict directory renames.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Shared,
    Writer,
}

fn git_files(
    root: &Path,
    filters: &[String],
    globs: &Globs,
    listing: &mut Listing,
    working: bool,
    scan: &mut Option<FirstRead<'_>>,
    _access: Access,
) -> Result<(), String> {
    let output = stage_listing(root, listing.boundary == Some(Boundary::GitRoot), working)?;
    if !output.stderr.is_empty() {
        listing.issue(".", "git_warning");
    }
    // Compare only Git's stage records, never the raw index file. Ignore
    // refresh metadata, status tags and untracked rows. Hash before search
    // filters, since a staging change elsewhere in the checkout matters too.
    let mut index = (listing.boundary == Some(Boundary::GitRoot)
        && output.stderr.is_empty()
        && (output.stdout.is_empty() || output.stdout.ends_with(&[0])))
    .then(Sha256::new);
    let mut candidates = Vec::new();
    for record in output.stdout.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        let (raw, problem) = if working {
            working_entry(record)?
        } else {
            index_entry(record)?
        };
        if problem == Some("invalid_git_index_record") {
            index = None;
        }
        if let Some(digest) = &mut index {
            if !working || !record.starts_with(b"? ") {
                digest.update(if working { &record[2..] } else { record });
                digest.update([0]);
            }
        }
        let Ok(raw) = std::str::from_utf8(raw) else {
            if filters.iter().any(|f| {
                f.is_empty()
                    || raw
                        .strip_prefix(f.as_bytes())
                        .is_some_and(|s| s.starts_with(b"/"))
            }) {
                listing.issue(
                    &format!("<non-utf8:{}>", raw.escape_ascii()),
                    "path_not_utf8",
                );
            }
            continue;
        };
        if !globs.matches(raw) && !(problem.is_some() && globs.can_descend(raw)) {
            continue;
        }
        let path = match index_path(raw) {
            Ok(path) => path,
            Err(reason) => {
                listing.issue(raw, &reason);
                continue;
            }
        };
        let blocked_ancestor = problem.is_some() && filters.iter().any(|p| under(p, path));
        if !(selected(path, filters) || blocked_ancestor) {
            continue;
        }
        if let Some(reason) = problem {
            listing.issue(path, reason);
        } else {
            candidates.push(path.to_owned());
        }
    }
    listing.index_sha256 = index.map(|digest| format!("{:x}", digest.finalize()));
    drop(output);
    #[cfg(windows)]
    let base = root.canonicalize().map_err(io_reason);
    #[cfg(windows)]
    let canonical = base.as_deref().is_ok_and(|p| p == root);
    #[cfg(windows)]
    let concurrent =
        parents::Concurrent::new(root, _access, if canonical { &candidates } else { &[] });
    // Consume a pending first scan only after parsing the entire Git output.
    // Over the file cap we need the complete list of valid paths first.
    let mut visited = 0;
    if let Some(read) = scan.take_if(|read| candidates.len() <= read.max_files) {
        candidates.sort_unstable();
        candidates.dedup();
        #[cfg(windows)]
        let probe = if canonical {
            parents::FirstScan::new(root, _access, &candidates)
        } else {
            None
        };
        #[cfg(windows)]
        let mut accepted = 0;
        let mut allowance = read.allowance;
        visited = crate::ordered::visit_reads(
            &candidates,
            allowance,
            |path| -> Result<_, String> {
                #[cfg(windows)]
                if canonical {
                    let opened = match &probe {
                        Some(scan) => scan.open(path)?,
                        None => named_file(root, &concurrent.git_path(path)?)?,
                    };
                    if let Some(checked) = opened {
                        return Ok(checked.read(read.max_file));
                    }
                }
                let file = regular_file(root, path)?;
                #[cfg(windows)]
                verify_spelling(base.as_deref().map_err(Clone::clone)?, &file, path)?;
                Ok(read_checked(file, read.max_file))
            },
            |result| match result {
                Ok(Ok(bytes)) => bytes.capacity(),
                _ => 0,
            },
            |path, checked| {
                #[cfg(windows)]
                if let Some(scan) = &probe {
                    accepted += 1;
                    scan.observe(
                        accepted,
                        matches!(&checked, Ok(Ok(bytes)) if bytes.len() < crate::ordered::SMALL),
                    );
                }
                // A failed open is a read issue, distinct from a rejected path.
                match checked {
                    Ok(result) => {
                        listing.files.push(path.clone());
                        allowance = (read.accept)(path, result);
                    }
                    Err(reason) => listing.issue(path, &reason),
                }
                allowance
            },
        );
    }
    // Keep reporting path problems beyond the byte budget without requesting
    // data access. Enumeration-only callers always take this branch.
    #[cfg(windows)]
    let held = if visited == 0 && scan.is_none() && canonical {
        parents::Held::acquire(root, _access, candidates.iter().map(String::as_str))
    } else {
        None
    };
    crate::ordered::visit_all(
        &candidates[visited..],
        |path| {
            #[cfg(windows)]
            if verbatim_drive(root) && canonical {
                let file = match &held {
                    Some(dirs) => dirs.checked_path(path)?,
                    None => concurrent.git_path(path)?,
                };
                if inventory_leaf(&file)? {
                    return Ok(());
                }
            }
            let file = regular_file(root, path);
            #[cfg(windows)]
            let file = file.and_then(|file| {
                verify_spelling(base.as_deref().map_err(Clone::clone)?, &file, path)
            });
            file.map(|_| ())
        },
        |path, checked| match checked {
            Ok(()) => listing.files.push(path.clone()),
            Err(reason) => listing.issue(path, &reason),
        },
    );
    Ok(())
}

pub fn enumerate(root: &Path, scope: Scope, paths: &[String]) -> Result<Listing, String> {
    enumerate_filtered(root, scope, paths, &Globs::default(), Access::Shared)
}

pub(crate) fn enumerate_filtered(
    root: &Path,
    scope: Scope,
    paths: &[String],
    globs: &Globs,
    access: Access,
) -> Result<Listing, String> {
    enumerate_with(root, scope, paths, globs, None, access)
}

pub(crate) fn enumerate_with(
    root: &Path,
    scope: Scope,
    paths: &[String],
    globs: &Globs,
    mut scan: Option<FirstRead<'_>>,
    access: Access,
) -> Result<Listing, String> {
    if !metadata(root)?.is_dir() {
        return Err("not_directory".into());
    }
    let mut listing = Listing::default();
    let mut filters = Vec::new();
    if paths.is_empty() {
        filters.push(String::new());
    }
    for path in paths {
        match relative(path) {
            Ok(name) => filters.push(name),
            Err(reason) => listing.issue(path, &reason),
        }
    }
    if !filters.is_empty() {
        match scope {
            Scope::Directory => {
                listing.boundary = Some(Boundary::Directory);
                directory(root, &filters, globs, &mut listing);
            }
            Scope::Tracked | Scope::Working => {
                listing.boundary = Some(git_boundary(root)?);
                let working = scope == Scope::Working;
                if let Err(reason) = git_files(
                    root,
                    &filters,
                    globs,
                    &mut listing,
                    working,
                    &mut scan,
                    access,
                ) {
                    // If the combined listing failed, try to retain tracked
                    // evidence. Never certify this as a complete working scan.
                    if !working
                        || !(reason.starts_with("git_ls_files_failed:")
                            || reason == "invalid_git_working_record")
                    {
                        return Err(reason);
                    }
                    listing.issue(".", &reason);
                    git_files(
                        root,
                        &filters,
                        globs,
                        &mut listing,
                        false,
                        &mut scan,
                        access,
                    )?;
                }
            }
        }
    }
    for prefix in filters {
        if !listing.files.iter().any(|f| under(f, &prefix))
            && !listing.issues.iter().any(|i| under(&i.path, &prefix))
            && !paths.is_empty()
        {
            listing.issue(
                if prefix.is_empty() { "." } else { &prefix },
                "no_candidates",
            );
        }
    }
    listing.files.sort_unstable();
    listing.files.dedup();
    listing
        .issues
        .sort_by(|a, b| (&a.path, &a.reason).cmp(&(&b.path, &b.reason)));
    listing.issues.dedup();
    if let Some(read) = scan {
        crate::ordered::visit_reads(
            &listing.files[..listing.files.len().min(read.max_files)],
            read.allowance,
            |path| read_file(root, path, read.max_file),
            |result| result.as_ref().map_or(0, Vec::capacity),
            |path, result| (read.accept)(path, result),
        );
    }
    Ok(listing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn literal_paths_and_limits() {
        let temp = tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        for dir in [
            "src",
            "src2",
            ".git",
            ".sash",
            ".local",
            "target",
            "src/node_modules",
        ] {
            fs::create_dir(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("file"), b"abcd").unwrap();
        }
        fs::write(root.join("src/.测试 [1]"), b"").unwrap();
        fs::write(root.join("src/.测试 1"), b"").unwrap();
        let listing = enumerate(&root, Scope::Directory, &[]).unwrap();
        assert_eq!(
            listing.files,
            ["src/.测试 1", "src/.测试 [1]", "src/file", "src2/file"]
        );
        assert!(listing.issues.is_empty());
        let paths = [
            "./src/.测试 [1]".into(),
            "absent".into(),
            "../outside".into(),
        ];
        let listing = enumerate(&root, Scope::Directory, &paths).unwrap();
        assert_eq!(listing.files, ["src/.测试 [1]"]);
        assert_eq!(listing.issues[0].reason, "unsafe_path");
        assert_eq!(listing.issues[1].reason, "no_candidates");
        let listing =
            enumerate(&root, Scope::Directory, &["src".into(), "src/file".into()]).unwrap();
        assert_eq!(listing.files.len(), 3);
        assert_eq!(read_file(&root, "src/file", 4).unwrap(), b"abcd");
        assert_eq!(read_file(&root, "src/file", 3).unwrap_err(), "too_large");
        assert!(read_file(&root, "src/../src2/file", 4).is_err());
        assert!(read_file(&root, &root.join("src/file").to_string_lossy(), 4).is_err());
        assert!(read_file(&root, "src/.测试 1", 0).unwrap().is_empty());
    }

    #[test]
    fn git_scopes_read_the_worktree_and_report_missing_tracked_files() {
        let temp = tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let git = |args: &[&str]| {
            let result = git_command(&root)
                .unwrap()
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env(
                    "GIT_CONFIG_GLOBAL",
                    if cfg!(windows) { "NUL" } else { "/dev/null" },
                )
                .args(args)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        };
        git(&["init", "-q", "--template="]);
        fs::create_dir(root.join(".hidden")).unwrap();
        fs::write(root.join(".hidden/name [1]"), "old").unwrap();
        fs::write(root.join("deleted"), "old").unwrap();
        fs::write(root.join(".gitignore"), "/ignored\n").unwrap();
        git(&["add", "--", ".hidden/name [1]", "deleted", ".gitignore"]);
        fs::write(root.join(".hidden/name [1]"), "new").unwrap();
        fs::remove_file(root.join("deleted")).unwrap();
        fs::write(root.join("new-file"), "new").unwrap();
        fs::write(root.join("ignored"), "ignored").unwrap();

        let tracked = enumerate(&root, Scope::Tracked, &[]).unwrap();
        assert_eq!(tracked.files, [".gitignore", ".hidden/name [1]"]);
        assert_eq!(tracked.issues, [Issue::new("deleted", "not_found")]);
        assert_eq!(read_file(&root, ".hidden/name [1]", 3).unwrap(), b"new");
        let working = enumerate(&root, Scope::Working, &[]).unwrap();
        assert_eq!(
            working.files,
            [".gitignore", ".hidden/name [1]", "new-file"]
        );
        assert_eq!(working.issues, tracked.issues);
        assert!(tracked.index_sha256.is_some());
        assert_eq!(tracked.index_sha256, working.index_sha256);
        assert_eq!(stable_index(&root), working.index_sha256);
        assert_eq!(stable_index(&root.join(".hidden")), None);
        // A narrow selection skips missing files outside it, but the evidence
        // still covers every stage record, including those paths.
        for scope in [Scope::Tracked, Scope::Working] {
            let subset = enumerate(&root, scope, &[".hidden".into()]).unwrap();
            assert_eq!(subset.files, [".hidden/name [1]"]);
            assert!(subset.issues.is_empty());
            assert_eq!(subset.index_sha256, tracked.index_sha256);
        }
        let ignored = enumerate(&root, Scope::Working, &["ignored".into()]).unwrap();
        assert_eq!(ignored.issues[0].reason, "no_candidates");

        // A read error is still a valid path. Stop after one successful
        // read, but keep the missing tracked path and the untracked tail
        // in the listing. Exercise both the fused and over-cap paths.
        for max_files in [4, 2] {
            let mut results = Vec::new();
            let scan = FirstRead {
                max_files,
                max_file: 3,
                allowance: 1,
                accept: &mut |path, result| {
                    let next = usize::from(result.is_err());
                    results.push((path.to_owned(), result));
                    next
                },
            };
            let listing = enumerate_with(
                &root,
                Scope::Working,
                &[],
                &Globs::default(),
                Some(scan),
                Access::Shared,
            )
            .unwrap();
            assert_eq!(listing.files, working.files);
            assert_eq!(listing.issues, working.issues);
            assert_eq!(listing.index_sha256, working.index_sha256);
            assert_eq!(
                results,
                [
                    (".gitignore".into(), Err("too_large".into())),
                    (".hidden/name [1]".into(), Ok(b"new".to_vec())),
                ]
            );
        }
    }

    #[test]
    fn index_only_requires_whole_records_and_hashes_path_bytes_verbatim() {
        let valid = b"100644 abc 0\tname\twith\xff\n\x00120000 abc 0\tlink\0";
        assert_eq!(
            stage_digest(valid),
            Some(format!("{:x}", Sha256::digest(valid)))
        );
        assert!(stage_digest(b"").is_some());
        for malformed in [
            &valid[..valid.len() - 1],
            b"\0",
            b"100644 abc 0\t\0",
            b"broken\0",
            b"100644 abc 9\tfile\0",
        ] {
            assert_eq!(stage_digest(malformed), None);
        }
    }

    #[test]
    fn index_records_preserve_tabs_and_reject_special_entries() {
        assert_eq!(
            index_entry(b"100644 abc 0\tone\ttwo").unwrap(),
            (&b"one\ttwo"[..], None)
        );
        for (record, reason) in [
            ("120000 abc 0\tlink", "link_or_reparse_point"),
            ("160000 abc 0\tsub", "submodule"),
            ("100755 abc 3\tfile", "unmerged_index"),
        ] {
            assert_eq!(index_entry(record.as_bytes()).unwrap().1, Some(reason));
        }
        assert!(index_entry(b"broken").is_err());
    }

    #[test]
    fn working_records_use_git_tags_even_for_stage_shaped_names() {
        for path in [
            "100644 abc 0\tfake",
            "H 120000 abc 0\tx",
            "? space\nline",
            " 中文",
        ] {
            let record = format!("? {path}");
            assert_eq!(
                working_entry(record.as_bytes()).unwrap(),
                (path.as_bytes(), None)
            );
        }
        for tag in ["H", "S"] {
            let record = format!("{tag} 100755 abc 0\t? one\ttwo");
            assert_eq!(
                working_entry(record.as_bytes()).unwrap(),
                (&b"? one\ttwo"[..], None)
            );
        }
        assert_eq!(
            working_entry(b"M 100644 abc 2\tconflict").unwrap().1,
            Some("unmerged_index")
        );
        assert_eq!(
            working_entry(b"? outside/nested/").unwrap(),
            (&b"outside/nested"[..], Some("untracked_directory"))
        );
        for record in ["? ", "? /", "R unknown", "H missing_stage", "unlabeled"] {
            assert_eq!(
                working_entry(record.as_bytes()).unwrap_err(),
                "invalid_git_working_record"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_read_uses_the_checked_handle_even_after_a_name_is_reused() {
        let temp = tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let folder = root.join("名字 [1] 🦀");
        fs::create_dir(&folder).unwrap();
        let path = folder.join("Example.txt");
        fs::write(&path, b"first").unwrap();
        assert!(inventory_leaf(&path).unwrap());
        let file = named_file(&root, &path).unwrap().unwrap();
        fs::rename(&path, folder.join("moved.txt")).unwrap();
        fs::write(&path, b"second").unwrap();
        assert_eq!(file.read(5).unwrap(), b"first");
        let fresh = named_file(&root, &path).unwrap().unwrap();
        assert_eq!(fresh.read(5).unwrap_err(), "too_large");
        let alias = folder.join("example.txt");
        if alias.is_file() {
            assert_eq!(named_file(&root, &alias).unwrap_err(), "ambiguous_git_path");
        }
    }

    #[test]
    fn read_keeps_the_original_size_check_and_leaf_errors() {
        let dir = tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let item = root.join("item");
        fs::write(&item, "one").unwrap();
        let checked = CheckedFile::new(open_leaf(&item).unwrap()).unwrap();
        fs::write(&item, "longer").unwrap();
        assert_eq!(checked.read(16).unwrap_err(), "changed_during_read");
        assert_eq!(read_file(&root, "item", 6).unwrap(), b"longer");
        assert_eq!(read_file(&root, "item", 5).unwrap_err(), "too_large");
        assert_eq!(read_file(&root, ".", 16).unwrap_err(), "not_regular_file");
        fs::remove_file(&item).unwrap();
        assert_eq!(read_file(&root, "item", 16).unwrap_err(), "not_found");
        fs::create_dir(&item).unwrap();
        assert_eq!(
            read_file(&root, "item", 16).unwrap_err(),
            "not_regular_file"
        );
    }

    #[cfg(windows)]
    #[test]
    fn fast_leaf_check_is_limited_to_verbatim_drive_roots() {
        assert!(verbatim_drive(Path::new(r"\\?\D:\repo")));
        for root in [
            r"D:\repo",
            r"\\server\share",
            r"\\?\UNC\server\share",
            "repo",
        ] {
            assert!(!verbatim_drive(Path::new(root)), "{root}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn exclusive_writer_prevents_reads_until_it_closes() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("locked");
        fs::write(&path, "locked").unwrap();
        let locked = OpenOptions::new()
            .write(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(read_file(&root, "locked", 12).is_err());
        assert!(named_file(&root, &path).unwrap().is_none());
        assert!(inventory_leaf(&path).unwrap());
        drop(locked);
        assert_eq!(read_file(&root, "locked", 12).unwrap(), b"locked");
    }

    #[test]
    fn borrowed_index_names_agree_with_relative_spelling_and_error_priority() {
        let pieces = [
            "", ".", "..", "src", "a.b", "aux.txt", "未", "c:", "b ", "a\0c",
        ];
        for a in pieces {
            for b in pieces {
                for sep in ["/", "//", "/./", "\\"] {
                    let raw = format!("{a}{sep}{b}");
                    let expected = relative(&raw).and_then(|name| {
                        if name.is_empty() || name != raw {
                            Err("ambiguous_git_path".into())
                        } else {
                            Ok(name)
                        }
                    });
                    assert_eq!(index_path(&raw).map(str::to_owned), expected, "{raw:?}");
                }
            }
        }
    }

    #[test]
    fn index_names_must_match_the_full_normalized_path() {
        for raw in ["a/b.ini", ".hidden", "src/报告 ①/🦀.txt"] {
            assert_eq!(index_path(raw).unwrap(), raw);
        }
        for raw in [".", "./file", "a/./b", "a//b", "a/", "a/."] {
            assert_eq!(index_path(raw).unwrap_err(), "ambiguous_git_path", "{raw}");
        }
        for raw in ["", "a\0b", "../file", "./a/../b", "a//b/.."] {
            assert_eq!(index_path(raw).unwrap_err(), "unsafe_path", "{raw:?}");
        }
        #[cfg(unix)]
        assert_eq!(index_path(r"a\b.ini").unwrap(), r"a\b.ini");
    }

    #[cfg(windows)]
    #[test]
    fn windows_device_stems_remain_case_insensitive() {
        for name in ["cOnOut$.log", "conin$ .cfg", "lPt².ini", "CoM³", "coM¹.txt"] {
            assert_eq!(index_path(&format!("./{name}")).unwrap_err(), "unsafe_path");
        }
        for name in ["conout$x", "COM0", "lpt10.ini", "COM⁴", "a界", ".con"] {
            assert_eq!(index_path(name).unwrap(), name);
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_rejects_aliases_and_streams() {
        assert_eq!(index_path(r"a\b.ini").unwrap_err(), "ambiguous_git_path");
        assert_eq!(index_path("a/b.ini").unwrap(), "a/b.ini");
        let temp = tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        fs::write(root.join("MixedCase.txt"), [0xc2, 0xa9]).unwrap();
        let alias = root.join("mixedcase.txt");
        if alias.is_file() {
            assert!(verify_spelling(&root, &alias, "mixedcase.txt").is_err());
        }
        for name in [
            r"C:\outside",
            r"C:file",
            r"\\host\share",
            r"..\test",
            "file:stream",
            "NUL.txt",
            "foo/aux",
            "COM1",
            "a/.. /b",
        ] {
            assert!(relative(name).is_err(), "{name}");
        }
        assert_eq!(relative(r".\src\file").unwrap(), "src/file");
    }

    #[cfg(unix)]
    #[test]
    fn rejects_links_at_any_depth() {
        use std::os::unix::fs::symlink;
        let temp = tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let outside = tempdir().unwrap();
        fs::write(outside.path().join("secret"), "secret").unwrap();
        symlink(outside.path(), root.join("link")).unwrap();
        symlink(outside.path().join("secret"), root.join("file")).unwrap();
        let listing = enumerate(&root, Scope::Directory, &[]).unwrap();
        assert!(listing.files.is_empty());
        assert_eq!(listing.issues.len(), 2);
        for path in ["link/secret", "file"] {
            assert_eq!(
                read_file(&root, path, 12).unwrap_err(),
                "link_or_reparse_point"
            );
        }
    }

    // APFS rejects this fixture before the directory walker can observe it.
    #[cfg(target_os = "linux")]
    #[test]
    fn reports_unrepresentable_names() {
        use std::os::unix::ffi::OsStrExt;
        let temp = tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        fs::write(root.join(std::ffi::OsStr::from_bytes(b"bad\xff")), "data").unwrap();
        let listing = enumerate(&root, Scope::Directory, &[]).unwrap();
        assert!(listing.files.is_empty());
        assert_eq!(listing.issues[0].reason, "path_not_utf8");
    }
}
