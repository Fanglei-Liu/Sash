//! Bounded reads of literal paths under the host-selected workspace root.
//! A follow-up request observes the current file. Compare the full-file hash
//! before joining pages. Keep the same filesystem sandbox as for search.

use crate::{scope, text};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

const MAX_FILES: usize = 16;
const MAX_PATH_BYTES: usize = 8 * 1024;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_LINES: usize = 2_000;
const TEXT_BUDGET: usize = 32 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Batch {
    pub items: Vec<Item>,
    /// Every requested range was served up to its limit or EOF.
    pub complete: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Item {
    pub path: String,
    /// Hash of the original bytes, including any BOM and line endings.
    pub sha256: Option<String>,
    pub encoding: Option<String>,
    pub text: String,
    /// Inclusive, one-based line range. Empty ranges have end = start - 1.
    pub start: usize,
    pub end: usize,
    pub next_line: Option<usize>,
    pub issue: Option<String>,
}

/// Charge JSON string contents without allocating an escaped copy. Metadata
/// has separate bounds on path lengths and item count.
fn json_bytes(s: &str) -> usize {
    s.bytes()
        .map(|b| match b {
            b'"' | b'\\' | b'\n' | b'\r' | b'\t' | 8 | 12 => 2,
            0..=7 | 11 | 14..=31 => 6,
            _ => 1,
        })
        .sum()
}

fn reserved(component: &str) -> bool {
    // Also reject Windows short names for hidden metadata directories.
    let short = cfg!(windows)
        && component.len() <= 8
        && component
            .split_once('~')
            .is_some_and(|(_, tail)| !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()));
    short
        || [".git", ".sash", ".local"]
            .iter()
            .any(|name| component.eq_ignore_ascii_case(name))
}

fn fill(
    root: &Path,
    item: &mut Item,
    lines: usize,
    encoding: &str,
    remaining: &mut usize,
) -> Result<(), String> {
    if item.path.split(['/', '\\']).any(reserved) {
        return Err("reserved_path".into());
    }
    let raw = scope::read_file(root, &item.path, MAX_FILE_BYTES)?;
    item.sha256 = Some(format!("{:x}", Sha256::digest(&raw)));
    let (codec, decoded) = text::decode_text(&raw, encoding)?;
    item.encoding = Some(codec.into());
    let mut source = decoded
        .split_inclusive('\n')
        .skip(item.start - 1)
        .peekable();
    if item.start > 1 && source.peek().is_none() {
        return Err("start_out_of_range".into());
    }

    for line in source.by_ref().take(lines) {
        let cost = json_bytes(line);
        if cost > TEXT_BUDGET {
            // Retrying the same line alone could never make progress.
            return Err("line_too_long".into());
        }
        if cost > *remaining {
            item.next_line = Some(item.end + 1);
            return Err("output_limit".into());
        }
        *remaining -= cost;
        item.text.push_str(line);
        item.end += 1;
    }
    if source.next().is_some() {
        item.next_line = Some(item.end + 1);
    }
    Ok(())
}

/// Preserve request order, duplicates and partial successes. A normal next
/// page is different from failure to serve the requested lines.
pub fn batch(
    root: &Path,
    paths: &[String],
    start: usize,
    lines: usize,
    encoding: &str,
) -> Result<Batch, String> {
    if !(1..=MAX_FILES).contains(&paths.len()) {
        return Err(format!("expected 1 to {MAX_FILES} paths"));
    }
    if start == 0 || !(1..=MAX_LINES).contains(&lines) || start.checked_add(lines - 1).is_none() {
        return Err(format!(
            "expected a positive start and 1 to {MAX_LINES} lines"
        ));
    }
    if paths.iter().any(|p| p.len() > MAX_PATH_BYTES)
        || paths.iter().map(|p| json_bytes(p)).sum::<usize>() > MAX_PATH_BYTES
    {
        return Err("path budget exceeded".into());
    }
    if encoding.len() > 16 {
        return Err("unsupported encoding".into());
    }
    let _ = text::decode_text(&[], encoding)?;

    let mut remaining = TEXT_BUDGET;
    let mut items = Vec::with_capacity(paths.len());
    for path in paths {
        let mut item = Item {
            path: path.clone(),
            start,
            end: start - 1,
            ..Item::default()
        };
        item.issue = fill(root, &mut item, lines, encoding, &mut remaining).err();
        items.push(item);
    }
    let complete = items.iter().all(|item| item.issue.is_none());
    Ok(Batch { items, complete })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn range_keeps_line_endings_and_hashes_the_whole_file() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let paths = ["file".into()];
        let raw = b"\xef\xbb\xbfone\r\ntwo\r\nthree";
        fs::write(root.join("file"), raw).unwrap();
        let first = batch(root, &paths, 2, 1, "auto").unwrap();
        let item = &first.items[0];
        assert!(first.complete);
        assert_eq!(item.encoding.as_deref(), Some("utf-8"));
        assert_eq!(item.text, "two\r\n");
        assert_eq!((item.start, item.end, item.next_line), (2, 2, Some(3)));
        assert_eq!(item.sha256, Some(format!("{:x}", Sha256::digest(raw))));
        let last = batch(root, &paths, 3, 20, "auto").unwrap();
        assert_eq!(last.items[0].text, "three");
        assert_eq!(last.items[0].next_line, None);
        assert_eq!(last.items[0].sha256, item.sha256);
        fs::write(root.join("file"), b"\xef\xbb\xbfONE\r\ntwo\r\nthree").unwrap();
        let edited = batch(root, &paths, 2, 1, "auto").unwrap();
        assert_ne!(edited.items[0].sha256, item.sha256);
    }

    #[test]
    fn empty_file_and_past_eof_are_distinct() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("empty"), b"").unwrap();
        fs::write(root.join("newline"), b"\n").unwrap();
        let paths = ["empty".into(), "newline".into()];
        let page = batch(root, &paths, 1, 1, "auto").unwrap();
        assert!(page.complete);
        assert_eq!(page.items[0].end, 0);
        assert_eq!(page.items[1].end, 1);
        assert_eq!(page.items[1].next_line, None);
        let past = batch(root, &paths, 2, 1, "auto").unwrap();
        assert!(!past.complete);
        for item in past.items {
            assert_eq!(item.issue.as_deref(), Some("start_out_of_range"));
            assert!(item.text.is_empty());
        }
    }

    #[test]
    fn retain_good_items_around_failed_and_unsafe_reads() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("ok"), "中文\n").unwrap();
        fs::write(root.join("bad"), [0xff]).unwrap();
        let paths = [
            "ok",
            "bad",
            "missing",
            "../ok",
            ".git/config",
            "sub/.SASH/a",
            ".local/b",
            "ok",
        ]
        .map(String::from);
        let result = batch(root, &paths, 1, 10, "auto").unwrap();
        assert!(!result.complete);
        assert_eq!(result.items.len(), paths.len());
        assert_eq!(result.items[0].text, "中文\n");
        assert_eq!(result.items[0], result.items[7]);
        assert!(result.items[1].issue.is_some());
        assert_eq!(result.items[2].issue.as_deref(), Some("not_found"));
        assert_eq!(result.items[3].issue.as_deref(), Some("unsafe_path"));
        for item in &result.items[4..7] {
            assert_eq!(item.issue.as_deref(), Some("reserved_path"));
            assert!(item.sha256.is_none());
        }
    }

    #[test]
    fn explicit_gbk_is_strict() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("cfg"), [0xd6, 0xd0, 0xce, 0xc4]).unwrap();
        let paths = ["cfg".into()];
        let bad = batch(dir.path(), &paths, 1, 10, "auto").unwrap();
        assert!(!bad.complete);
        let gbk = batch(dir.path(), &paths, 1, 10, "gbk").unwrap();
        assert!(gbk.complete);
        assert_eq!(gbk.items[0].text, "中文");
        assert_eq!(gbk.items[0].sha256, bad.items[0].sha256);
    }

    #[cfg(windows)]
    #[test]
    fn refuses_windows_absolute_paths_streams_devices_and_metadata_aliases() {
        let dir = tempdir().unwrap();
        let paths = [r"C:\outside", "file:stream", "NUL", r"GIT~1\config"].map(String::from);
        let result = batch(dir.path(), &paths, 1, 1, "auto").unwrap();
        assert!(!result.complete);
        for item in &result.items[..3] {
            assert_eq!(item.issue.as_deref(), Some("unsafe_path"));
        }
        assert_eq!(result.items[3].issue.as_deref(), Some("reserved_path"));
    }

    #[cfg(unix)]
    #[test]
    fn refuses_absolute_paths_and_linked_directories() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("workspace");
        fs::create_dir(&root).unwrap();
        let outside = dir.path().join("outside");
        fs::write(&outside, "private").unwrap();
        std::os::unix::fs::symlink(dir.path(), root.join("link")).unwrap();
        let paths = [
            outside.to_string_lossy().into_owned(),
            "link/outside".into(),
        ];
        let result = batch(&root, &paths, 1, 1, "auto").unwrap();
        assert!(!result.complete);
        assert_eq!(result.items[0].issue.as_deref(), Some("unsafe_path"));
        assert_eq!(
            result.items[1].issue.as_deref(),
            Some("link_or_reparse_point")
        );
        assert!(result
            .items
            .iter()
            .all(|item| item.text.is_empty() && item.sha256.is_none()));
    }

    #[test]
    fn escaped_budget_across_files_is_resumable_only_for_whole_lines() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let full = "\t".repeat(TEXT_BUDGET / 2 - 1) + "\n";
        fs::write(root.join("full"), full.clone() + "resume").unwrap();
        fs::write(root.join("next"), "tail").unwrap();
        let paths = ["full".into(), "next".into()];
        let result = batch(root, &paths, 1, 2, "auto").unwrap();
        assert!(!result.complete);
        assert_eq!(result.items[0].text, full);
        assert_eq!(result.items[0].next_line, Some(2));
        assert_eq!(result.items[1].next_line, Some(1));
        for item in &result.items {
            assert_eq!(item.issue.as_deref(), Some("output_limit"));
        }
        let tail = batch(root, &paths[..1], 2, 1, "auto").unwrap();
        assert_eq!(tail.items[0].text, "resume");
        fs::write(root.join("full"), "文".repeat(TEXT_BUDGET / 3 + 1)).unwrap();
        let huge = batch(root, &paths, 1, 1, "auto").unwrap();
        assert_eq!(huge.items[0].issue.as_deref(), Some("line_too_long"));
        assert_eq!(huge.items[0].next_line, None);
        assert_eq!(huge.items[1].text, "tail");
    }

    #[test]
    fn reject_unbounded_requests_and_large_inputs() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let paths = ["big".into()];
        assert!(batch(root, &[], 1, 1, "auto").is_err());
        assert!(batch(root, &vec!["x".into(); MAX_FILES + 1], 1, 1, "auto").is_err());
        assert!(batch(root, &["x".repeat(MAX_PATH_BYTES + 1)], 1, 1, "auto").is_err());
        for (start, lines) in [(0, 1), (1, 0), (1, MAX_LINES + 1), (usize::MAX, 2)] {
            assert!(batch(root, &paths, start, lines, "auto").is_err());
        }
        assert!(batch(root, &paths, 1, 1, "unknown").is_err());
        fs::File::create(root.join("big"))
            .unwrap()
            .set_len(MAX_FILE_BYTES + 1)
            .unwrap();
        let large = batch(root, &paths, 1, 1, "auto").unwrap();
        assert_eq!(large.items[0].issue.as_deref(), Some("too_large"));
    }
}
