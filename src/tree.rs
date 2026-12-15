//! Read raw objects from a local Git commit. No revision expressions, replace
//! refs, checkout filters, pathspecs, symlink following or on-demand fetch.
//! Requires Git 2.45+ for the explicit --no-lazy-fetch switch. As with scope,
//! the Git installation, repository configuration and object store are trusted.

use crate::{
    filters::Globs,
    process,
    scope::{self, Issue},
};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

const MAX_FILE: usize = 8 * 1024 * 1024;
const MAX_SCAN: usize = 512 * 1024 * 1024;
const MAX_FILES: usize = 40_000;
const MAX_TREE: usize = 16 * 1024 * 1024;
const MAX_BATCH: usize = 16 * 1024 * 1024;
const MAX_BATCH_FILES: usize = 4096;
// SHA-256 hex, type, decimal u64 size, delimiters and final LF.
const HEADER_BYTES: usize = 96;
const BAD_BATCH: &str = "invalid_git_object_response";
const BAD_TREE: &str = "invalid_git_tree_record";

#[derive(Debug)]
pub struct Fixed {
    pub commit: String,
    pub blobs: BTreeMap<String, String>,
    pub issues: Vec<Issue>,
}

fn valid_oid(oid: &str) -> bool {
    matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit())
}

struct Local<'a> {
    root: &'a Path,
    deadline: Instant,
}

impl<'a> Local<'a> {
    fn open(root: &'a Path, width: usize) -> Result<Self, String> {
        let meta = fs::symlink_metadata(root.join(".git")).map_err(|_| "git_root_required")?;
        if !meta.is_dir() && !meta.is_file() {
            return Err("git_root_required".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err("git_root_reparse_point".into());
            }
        }
        let local = Self {
            root,
            deadline: Instant::now() + Duration::from_secs(60),
        };
        // A 40-digit prefix must never be interpreted as an abbreviated SHA-256.
        let identity = local.git(
            &[
                "rev-parse",
                "--is-inside-work-tree",
                "--show-prefix",
                "--show-object-format=storage",
            ],
            vec![],
            4096,
        )?;
        match identity.as_slice() {
            b"true\n\nsha1\n" if width == 40 => Ok(local),
            b"true\n\nsha256\n" if width == 64 => Ok(local),
            b"true\n\nsha1\n" | b"true\n\nsha256\n" => Err("wrong_git_object_format".into()),
            _ => Err("git_root_required".into()),
        }
    }

    fn git(&self, args: &[&str], input: Vec<u8>, limit: usize) -> Result<Vec<u8>, String> {
        let mut command = scope::git_command(self.root)?;
        command
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_PROTOCOL_FROM_USER", "0")
            .args([
                "--no-replace-objects",
                "--no-lazy-fetch",
                "--no-optional-locks",
            ])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("git_object_timeout".into());
        }
        let result = process::run_command(command, input, left, limit, None)?;
        if result.timed_out {
            return Err("git_object_timeout".into());
        }
        if result.code != Some(0) {
            return Err(format!("git_{}_failed_local_objects_only", args[0]));
        }
        if !result.stdin_complete || !result.stdout.complete || !result.stderr.complete {
            return Err("git_object_stream_incomplete_or_too_large".into());
        }
        if result.stderr.total != 0 {
            return Err("git_object_warning".into());
        }
        Ok(result.stdout.data)
    }
}

fn under(name: &[u8], prefix: &[u8]) -> bool {
    prefix.is_empty()
        || name == prefix
        || name
            .strip_prefix(prefix)
            .is_some_and(|tail| tail.starts_with(b"/"))
}

fn issue(path: &str, reason: &str) -> Issue {
    Issue {
        path: path.into(),
        reason: reason.into(),
    }
}

fn parse_filtered_tree(
    commit: String,
    paths: &[String],
    globs: &Globs,
    data: &[u8],
) -> Result<Fixed, String> {
    if !data.is_empty() && !data.ends_with(&[0]) {
        return Err(BAD_TREE.into());
    }
    let mut fixed = Fixed {
        commit,
        blobs: BTreeMap::new(),
        issues: vec![],
    };
    let mut filters = BTreeMap::new();
    for path in paths {
        match scope::relative(path) {
            Ok(name) => {
                filters.insert(name, false);
            }
            Err(reason) => fixed.issues.push(issue(path, &reason)),
        }
    }
    let mut selected = 0;
    let mut remaining = data;
    while !remaining.is_empty() {
        let end = remaining.iter().position(|&c| c == 0).ok_or(BAD_TREE)?;
        let row = &remaining[..end];
        remaining = &remaining[end + 1..];
        let tab = row.iter().position(|&c| c == b'\t').ok_or(BAD_TREE)?;
        let raw = &row[tab + 1..];
        let header = std::str::from_utf8(&row[..tab]).map_err(|_| BAD_TREE)?;
        let mut fields = header.split(' ');
        let mode = fields.next().ok_or(BAD_TREE)?;
        let kind = fields.next().ok_or(BAD_TREE)?;
        let oid = fields.next().ok_or(BAD_TREE)?;
        if fields.next().is_some()
            || raw.is_empty()
            || !valid_oid(oid)
            || oid.len() != fixed.commit.len()
        {
            return Err(BAD_TREE.into());
        }
        let problem = match (mode, kind) {
            ("100644" | "100755", "blob") => None,
            ("120000", "blob") => Some("link_or_reparse_point"),
            ("160000", "commit") => Some("submodule"),
            _ => Some("unsupported_git_tree_entry"),
        };
        // Match the actual Git bytes. This also keeps invalid UTF-8 outside
        // the selected subtree from making a narrow search inconclusive.
        if let Ok(path) = std::str::from_utf8(raw) {
            if !globs.matches(path) && !(problem.is_some() && globs.can_descend(path)) {
                continue;
            }
        }
        let mut wanted = paths.is_empty();
        for (prefix, seen) in &mut filters {
            if under(raw, prefix.as_bytes()) || (problem.is_some() && under(prefix.as_bytes(), raw))
            {
                *seen = true;
                wanted = true;
            }
        }
        if !wanted {
            continue;
        }
        if selected >= MAX_FILES {
            fixed.issues.push(issue(".", "scan_budget"));
            return Ok(fixed);
        }
        selected += 1;
        if raw.len() > 4096 {
            fixed.issues.push(issue(".", "git_path_too_long"));
            continue;
        }
        let Ok(name) = std::str::from_utf8(raw) else {
            let escaped = format!("<non-utf8:{}>", raw.escape_ascii());
            fixed.issues.push(issue(&escaped, "path_not_utf8"));
            continue;
        };
        match (scope::index_path(name), problem) {
            (Err(reason), _) => fixed.issues.push(issue(name, &reason)),
            (Ok(_), Some(reason)) => fixed.issues.push(issue(name, reason)),
            (Ok(path), None) => {
                if fixed
                    .blobs
                    .insert(path.to_owned(), oid.to_owned())
                    .is_some()
                {
                    return Err("duplicate_git_tree_path".into());
                }
            }
        }
    }
    for (prefix, seen) in filters {
        if !seen {
            let path = if prefix.is_empty() { "." } else { &prefix };
            fixed.issues.push(issue(path, "no_candidates"));
        }
    }
    if fixed.blobs.is_empty() && fixed.issues.is_empty() {
        fixed.issues.push(issue(".", "empty_scope"));
    }
    Ok(fixed)
}

/// The input revision must already be the full storage-format commit ID.
/// A tag or tree is rejected even when ls-tree could peel it implicitly.
pub fn list(root: &Path, revision: &str, paths: &[String]) -> Result<Fixed, String> {
    list_filtered(root, revision, paths, &Globs::default())
}

pub(crate) fn list_filtered(
    root: &Path,
    revision: &str,
    paths: &[String],
    globs: &Globs,
) -> Result<Fixed, String> {
    if !valid_oid(revision) {
        return Err("full_git_commit_required".into());
    }
    if paths.len() > 128 || paths.iter().any(|p| p.len() > 4096) {
        return Err("query_out_of_bounds".into());
    }
    let commit = revision.to_ascii_lowercase();
    let local = Local::open(root, commit.len())?;
    let metadata = local.git(
        &["cat-file", "--batch-check"],
        format!("{commit}\n").into_bytes(),
        HEADER_BYTES,
    )?;
    let mut bytes = metadata.as_slice();
    match header(&mut bytes, &commit)? {
        Some(("commit", _)) if bytes.is_empty() => {}
        None => return Err("commit_not_available_locally".into()),
        _ => return Err("full_git_commit_required".into()),
    }
    let tree = local.git(
        &["ls-tree", "--full-tree", "-r", "-z", &commit],
        vec![],
        MAX_TREE,
    )?;
    parse_filtered_tree(commit, paths, globs, &tree)
}

// The protocol is LF-delimited for ASCII headers, length-delimited for the
// actual bytes. Never split an entire object response on LF or NUL.
fn header<'a>(bytes: &mut &'a [u8], expected: &str) -> Result<Option<(&'a str, usize)>, String> {
    let data = *bytes;
    let end = data
        .iter()
        .take(HEADER_BYTES)
        .position(|&b| b == b'\n')
        .ok_or(BAD_BATCH)?;
    let line = std::str::from_utf8(&data[..end]).map_err(|_| BAD_BATCH)?;
    *bytes = &data[end + 1..];
    let fields = line
        .strip_prefix(expected)
        .and_then(|s| s.strip_prefix(' '))
        .ok_or(BAD_BATCH)?;
    if fields == "missing" {
        return Ok(None);
    }
    let (kind, size) = fields.split_once(' ').ok_or(BAD_BATCH)?;
    if !matches!(kind, "blob" | "tag" | "tree" | "commit")
        || !size.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(BAD_BATCH.into());
    }
    let size = size.parse().map_err(|_| BAD_BATCH)?;
    Ok(Some((kind, size)))
}

fn body<'a>(bytes: &mut &'a [u8], expected: &str, size: usize) -> Result<&'a [u8], String> {
    if size > MAX_FILE || header(bytes, expected)? != Some(("blob", size)) {
        return Err(BAD_BATCH.into());
    }
    let data = *bytes;
    if data.get(size) != Some(&b'\n') {
        return Err(BAD_BATCH.into());
    }
    *bytes = &data[size + 1..];
    Ok(&data[..size])
}

struct Pending<'a> {
    path: &'a str,
    oid: &'a str,
    size: Result<usize, &'static str>,
}

fn request<'a>(oids: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut result = Vec::new();
    for oid in oids {
        result.extend_from_slice(oid.as_bytes());
        result.push(b'\n');
    }
    result
}

// Check sizes before requesting any content. Include rejected paths in the
// plan so even interleaved missing objects do not force one process per file.
fn plan<'a>(rows: &[(&'a str, &'a str)], mut bytes: &[u8]) -> Result<Vec<Pending<'a>>, String> {
    let mut left = MAX_SCAN;
    let mut items = Vec::with_capacity(rows.len());
    for &(path, oid) in rows {
        let size = match header(&mut bytes, oid)? {
            None => Err("blob_not_available_locally"),
            Some(("blob", n)) if n > MAX_FILE => Err("too_large"),
            Some(("blob", n)) if n > left => Err("scan_budget"),
            Some(("blob", n)) => {
                left -= n;
                Ok(n)
            }
            Some(_) => Err("expected_git_blob"),
        };
        items.push(Pending { path, oid, size });
    }
    if !bytes.is_empty() {
        return Err(BAD_BATCH.into());
    }
    Ok(items)
}

fn batch_size(pending: &[Pending<'_>]) -> (usize, usize) {
    let mut content = 0;
    let mut count = 0;
    for entry in pending.iter().take(MAX_BATCH_FILES) {
        let next = content + entry.size.unwrap_or(0);
        if next > MAX_BATCH {
            break;
        }
        content = next;
        count += 1;
    }
    (count, content)
}

fn read_rows(
    root: &Path,
    width: usize,
    rows: &[(&str, &str)],
    mut consume: impl FnMut(&str, Result<&[u8], String>),
) -> Result<(), String> {
    if rows.len() > MAX_FILES
        || rows.iter().any(|&(_, oid)| {
            !valid_oid(oid) || oid.len() != width || oid.bytes().any(|b| b.is_ascii_uppercase())
        })
    {
        return Err("invalid_git_blob_list".into());
    }
    if rows.is_empty() {
        return Ok(());
    }
    let local = Local::open(root, width)?;
    let metadata = local.git(
        &["cat-file", "--batch-check"],
        request(rows.iter().map(|&(_, id)| id)),
        HEADER_BYTES * rows.len(),
    )?;
    let items = plan(rows, &metadata)?;
    let mut pending = items.as_slice();
    while !pending.is_empty() {
        let (count, content) = batch_size(pending);
        debug_assert!(count != 0);
        let (batch, rest) = pending.split_at(count);
        pending = rest;
        let input = request(batch.iter().filter(|p| p.size.is_ok()).map(|p| p.oid));
        let output = if input.is_empty() {
            vec![]
        } else {
            local.git(
                &["cat-file", "--batch"],
                input,
                content + count * HEADER_BYTES,
            )?
        };
        let mut bytes = output.as_slice();
        for entry in batch {
            match entry.size {
                Ok(size) => consume(entry.path, Ok(body(&mut bytes, entry.oid, size)?)),
                Err(reason) => consume(entry.path, Err(reason.into())),
            }
        }
        if !bytes.is_empty() {
            return Err(BAD_BATCH.into());
        }
    }
    Ok(())
}

/// Visit regular blobs in path order. Keep Fixed::issues in the result.
/// Discard the observation on a protocol/process error, even after callbacks.
pub fn visit(
    root: &Path,
    fixed: &Fixed,
    consume: impl FnMut(&str, Result<&[u8], String>),
) -> Result<(), String> {
    if !valid_oid(&fixed.commit) || fixed.blobs.len() > MAX_FILES {
        return Err("invalid_fixed_tree".into());
    }
    let rows: Vec<_> = fixed
        .blobs
        .iter()
        .map(|(p, h)| (p.as_str(), h.as_str()))
        .collect();
    read_rows(root, fixed.commit.len(), &rows, consume)
}

/// Single local object by full ID. Batch a whole search with visit instead.
pub fn blob(root: &Path, oid: &str) -> Result<Vec<u8>, String> {
    if !valid_oid(oid) {
        return Err("full_git_blob_required".into());
    }
    let oid = oid.to_ascii_lowercase();
    let mut result = Err("blob_not_available_locally".to_owned());
    read_rows(root, oid.len(), &[("", &oid)], |_, data| {
        result = data.map(|raw| raw.to_vec());
    })?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_revision_expressions_and_batch_injection() {
        let id = "a".repeat(40);
        assert!(valid_oid(&id));
        assert!(valid_oid(&"A".repeat(64)));
        for bad in [
            "HEAD",
            "HEAD~1",
            "--help",
            "deadbeef",
            &format!("{id}^{{commit}}"),
            &format!("{id}\n{id}"),
            &"g".repeat(40),
            &"0".repeat(41),
        ] {
            assert!(!valid_oid(bad));
        }
    }

    #[test]
    fn selects_literal_paths_without_decoding_symlinks_or_gitlinks() {
        let id = "1".repeat(40);
        let stream = format!(
            "100755 blob {id}\tsrc/name [1].rs\0\
             100644 blob {id}\tsrc2/extra\0\
             120000 blob {id}\tsrc/link\0\
             160000 commit {id}\tdeps/code\0"
        );
        let paths = ["./src".into(), "deps/code/a".into(), "absent".into()];
        let tree = parse_tree(id.clone(), &paths, stream.as_bytes()).unwrap();
        assert_eq!(tree.blobs.len(), 1);
        assert_eq!(tree.blobs["src/name [1].rs"], id);
        assert!(tree
            .issues
            .contains(&issue("src/link", "link_or_reparse_point")));
        assert!(tree.issues.contains(&issue("deps/code", "submodule")));
        assert!(tree.issues.contains(&issue("absent", "no_candidates")));
    }

    fn parse_tree(commit: String, paths: &[String], data: &[u8]) -> Result<Fixed, String> {
        parse_filtered_tree(commit, paths, &Globs::default(), data)
    }

    #[test]
    fn glob_selection_precedes_budget_and_tracks_blocked_ancestors() {
        let id = "a".repeat(40);
        let filter = Globs::compile(&["src/**/*.rs".into()]).unwrap();
        let mut rows = format!("100644 blob {id}\tsrc/unselected.txt\0").repeat(MAX_FILES);
        rows.push_str(&format!(
            "100644 blob {id}\tsrc/a.rs\0\
                               120000 blob {id}\tsrc/link\0\
                               160000 commit {id}\tdeps/other\0"
        ));
        let fixed =
            parse_filtered_tree(id, &["src".into(), "deps".into()], &filter, rows.as_bytes())
                .unwrap();
        assert_eq!(fixed.blobs.len(), 1);
        assert!(fixed.blobs.contains_key("src/a.rs"));
        assert_eq!(
            fixed.issues,
            [
                issue("src/link", "link_or_reparse_point"),
                issue("deps", "no_candidates")
            ]
        );
    }

    #[test]
    fn rejects_ambiguous_or_incomplete_tree_output() {
        let id = "1".repeat(64);
        let row = format!("100644 blob {id}\tdir/name\0");
        for data in [
            row.trim_end_matches('\0'),
            &row.repeat(2),
            "invalid\0",
            "\0",
        ] {
            assert!(parse_tree(id.clone(), &[], data.as_bytes()).is_err());
        }
        assert!(parse_tree("2".repeat(40), &[], row.as_bytes()).is_err());
        let stream = format!("{row}100644 blob {id}\tdir/").into_bytes();
        let data = [stream.as_slice(), b"bad\xff\0"].concat();
        let tree = parse_tree(id.clone(), &[], &data).unwrap();
        assert_eq!(tree.issues[0].reason, "path_not_utf8");
        let tree = parse_tree(id, &["dir/name".into()], &data).unwrap();
        assert!(tree.issues.is_empty());
        assert_eq!(tree.blobs.len(), 1);
    }

    #[test]
    fn missing_and_oversized_blobs_are_never_requested() {
        let id = "e".repeat(40);
        let rows = [
            ("small", id.as_str()),
            ("missing", id.as_str()),
            ("huge", id.as_str()),
            ("wrong", id.as_str()),
        ];
        let metadata = format!(
            "{id} blob 1\n{id} missing\n{id} blob {}\n{id} tree 2\n",
            MAX_FILE + 1
        );
        let items = plan(&rows, metadata.as_bytes()).unwrap();
        assert_eq!(items[0].size, Ok(1));
        assert_eq!(items[1].size, Err("blob_not_available_locally"));
        assert_eq!(items[2].size, Err("too_large"));
        assert_eq!(items[3].size, Err("expected_git_blob"));
        assert_eq!(batch_size(&items), (4, 1));
        assert!(plan(&rows[..1], metadata.as_bytes()).is_err());
        assert!(plan(&rows, b"").is_err());
    }

    #[test]
    fn enforces_aggregate_and_per_process_budgets_before_reading() {
        let oid = "d".repeat(64);
        let count = MAX_SCAN / MAX_FILE + 1;
        let rows = vec![("file", oid.as_str()); count];
        let metadata = format!("{oid} blob {MAX_FILE}\n").repeat(count);
        let items = plan(&rows, metadata.as_bytes()).unwrap();
        assert_eq!(items[count - 1].size, Err("scan_budget"));
        assert_eq!(batch_size(&items), (MAX_BATCH / MAX_FILE, MAX_BATCH));
        let count = MAX_BATCH_FILES + 10;
        let rows = vec![("file", oid.as_str()); count];
        let metadata = format!("{oid} blob 0\n").repeat(count);
        let items = plan(&rows, metadata.as_bytes()).unwrap();
        assert_eq!(batch_size(&items), (MAX_BATCH_FILES, 0));
    }

    #[test]
    fn parses_binary_bytes_including_nul_lf_and_invalid_utf8() {
        let first = "a".repeat(40);
        let second = "b".repeat(40);
        let mut stream = format!("{first} blob 4\n").into_bytes();
        stream.extend_from_slice(b"x\0\n\xff\n");
        stream.extend_from_slice(format!("{second} blob 0\n\n").as_bytes());
        let mut bytes = stream.as_slice();
        assert_eq!(body(&mut bytes, &first, 4).unwrap(), b"x\0\n\xff");
        assert_eq!(body(&mut bytes, &second, 0).unwrap(), b"");
        assert!(bytes.is_empty());
    }

    #[test]
    fn rejects_substituted_oids_types_sizes_and_truncated_payloads() {
        let id = "d".repeat(40);
        for row in [
            format!("{} blob 2\nok\n", "f".repeat(40)),
            format!("{id} commit 2\nok\n"),
            format!("{id} blob 3\nabc\n"),
            format!("{id} blob 2\nok"),
            format!("{id} blob 2\no\n"),
            format!("{id} missing\n"),
        ] {
            let mut bytes = row.as_bytes();
            assert!(body(&mut bytes, &id, 2).is_err());
        }
    }
}
