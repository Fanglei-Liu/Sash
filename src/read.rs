//! Bounded reads of literal paths under the host-selected workspace root.
//! A follow-up request observes the current file. Compare the full-file hash
//! before joining pages. Keep the same filesystem sandbox as for search.

use crate::{scope, text};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

mod written;
pub use written::Written;

/// Maximum number of paths or ranges in one read, including review pages.
pub const MAX_FILES: usize = 16;
const MAX_PATH_BYTES: usize = 8 * 1024;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// Maximum lines per file or range, independent of the shared text budget.
pub const MAX_LINES: usize = 2_000;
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
    /// Start of the first invalid UTF-8 sequence in the original file, including any BOM.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalid_utf8_at: Option<usize>,
}

/// Charge JSON string contents without allocating an escaped copy. Metadata
/// has separate bounds on path lengths and item count.
pub fn json_bytes(s: &str) -> usize {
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

/// One independently positioned request. Omit the encoding when using
/// a saved search. The command line accepts PATH:START[-END][:ENCODING].
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Range {
    pub path: String,
    /// First line, starting at 1.
    pub start: usize,
    /// Number of lines, default 1 and maximum 2000.
    #[serde(default = "one_line")]
    pub lines: usize,
    pub encoding: Option<String>,
}

fn one_line() -> usize {
    1
}

impl std::str::FromStr for Range {
    type Err = &'static str;

    fn from_str(spec: &str) -> Result<Self, Self::Err> {
        const BAD: &str = "expected PATH:START[-END][:ENCODING] with inclusive line numbers";
        let number = |s: &str| {
            s.parse::<usize>()
                .ok()
                .filter(|n| *n > 0 && s.bytes().all(|c| c.is_ascii_digit()))
                .ok_or(BAD)
        };
        let (path, rest) = spec
            .split_once(':')
            .filter(|(p, _)| !p.is_empty())
            .ok_or(BAD)?;
        let (span, encoding) = match rest.split_once(':') {
            Some((_, "")) => return Err(BAD),
            Some((span, enc)) => (span, Some(enc.to_owned())),
            None => (rest, None),
        };
        let (first, last) = span.split_once('-').unwrap_or((span, span));
        let start = number(first)?;
        let lines = number(last)?.checked_sub(start).ok_or(BAD)? + 1;
        Ok(Self {
            path: path.into(),
            start,
            lines,
            encoding,
        })
    }
}

fn fill(item: &mut Item, decoded: &str, lines: usize) -> Result<(), String> {
    let mut source = decoded
        .split_inclusive('\n')
        .skip(item.start - 1)
        .peekable();
    if item.start > 1 && source.peek().is_none() {
        return Err("start_out_of_range".into());
    }
    let mut available = TEXT_BUDGET;
    for line in source.by_ref().take(lines) {
        let cost = json_bytes(line);
        if cost > TEXT_BUDGET {
            return Err("line_too_long".into());
        }
        if cost > available {
            item.next_line = Some(item.end + 1);
            return Err("output_limit".into());
        }
        available -= cost;
        item.text.push_str(line);
        item.end += 1;
    }
    if source.next().is_some() {
        item.next_line = Some(item.end + 1);
    }
    Ok(())
}

// A, B, A must give B its turn before the last range of A. Each temporary
// item holds at most TEXT_BUDGET bytes, even before this shared limit.
fn limit(item: &mut Item, remaining: &mut usize) {
    let mut bytes = 0;
    for (i, line) in item.text.split_inclusive('\n').enumerate() {
        let cost = json_bytes(line);
        if cost > *remaining {
            item.text.truncate(bytes);
            item.end = item.start - 1 + i;
            item.next_line = Some(item.end + 1);
            item.issue = Some("output_limit".into());
            break;
        }
        *remaining -= cost;
        bytes += line.len();
    }
}

pub fn batch(
    root: &Path,
    paths: &[String],
    start: usize,
    lines: usize,
    encoding: &str,
) -> Result<Batch, String> {
    read_paths(root, paths, start, lines, Some(encoding), None)
}

pub fn read_paths(
    root: &Path,
    paths: &[String],
    start: usize,
    lines: usize,
    encoding: Option<&str>,
    if_unchanged: Option<&str>,
) -> Result<Batch, String> {
    let requests = path_requests(paths, start, lines, encoding)?;
    ranges(root, &requests, if_unchanged)
}

fn path_requests(
    paths: &[String],
    start: usize,
    lines: usize,
    encoding: Option<&str>,
) -> Result<Vec<Range>, String> {
    if !(1..=MAX_FILES).contains(&paths.len()) {
        return Err(format!("expected 1 to {MAX_FILES} paths"));
    }
    if encoding.is_some_and(|s| s.len() > 16) {
        return Err("unsupported encoding".into());
    }
    if paths.iter().any(|p| p.len() > MAX_PATH_BYTES) {
        return Err("path budget exceeded".into());
    }
    Ok(paths
        .iter()
        .map(|path| Range {
            path: path.clone(),
            start,
            lines,
            encoding: encoding.map(str::to_owned),
        })
        .collect())
}

/// Select a common line count before applying a host's tighter wire limit.
/// An early path must not spend the entire shared budget on its own.
pub fn read_page(
    root: &Path,
    paths: &[String],
    start: usize,
    encoding: Option<&str>,
    if_unchanged: Option<&str>,
) -> Result<Batch, String> {
    let requests = path_requests(paths, start, MAX_LINES, encoding)?;
    let mut items = observe(root, &requests, if_unchanged)?;
    let mut costs = vec![0; MAX_LINES];
    let mut height = MAX_LINES;
    for item in &items {
        for (row, line) in item.text.split_inclusive('\n').enumerate() {
            costs[row] += json_bytes(line);
        }
        // fill stopped before this line. A page ending just before it is valid.
        if item.issue.as_deref() == Some("output_limit") {
            height = height.min(item.end - (start - 1));
        }
    }
    let mut used = 0;
    for (row, cost) in costs.into_iter().take(height).enumerate() {
        used += cost;
        if used > TEXT_BUDGET {
            height = row;
            break;
        }
    }
    let last = (start - 1) + height;
    for item in &mut items {
        // A shared page never advances only some nonempty paths. If even
        // one row per path exceeds 32 KiB, ask the caller to split the list.
        if item.end > last {
            let bytes = item
                .text
                .split_inclusive('\n')
                .take(height)
                .map(str::len)
                .sum();
            item.text.truncate(bytes);
            item.end = last;
            item.next_line = Some(last + 1);
            if height == 0 {
                item.issue.get_or_insert_with(|| "output_limit".into());
            }
        }
        if height != 0 && item.issue.as_deref() == Some("output_limit") {
            item.issue = None;
        }
    }
    let complete = items.iter().all(|item| item.issue.is_none());
    Ok(Batch { items, complete })
}

/// Group identical paths for one full-file observation. Serve independently
/// decoded ranges in caller order and never read a path from a saved record.
pub fn ranges(
    root: &Path,
    requests: &[Range],
    if_unchanged: Option<&str>,
) -> Result<Batch, String> {
    observe(root, requests, if_unchanged).map(limit_batch)
}

// Each item is still independently bounded by fill. The two paging modes
// allocate the shared budget after observing each distinct file once.
fn observe(
    root: &Path,
    requests: &[Range],
    if_unchanged: Option<&str>,
) -> Result<Vec<Item>, String> {
    if !(1..=MAX_FILES).contains(&requests.len()) {
        return Err(format!("expected 1 to {MAX_FILES} paths"));
    }
    let mut paths = std::collections::BTreeMap::<String, Vec<usize>>::new();
    let mut budget = MAX_PATH_BYTES;
    let mut items = Vec::with_capacity(requests.len());
    for (i, q) in requests.iter().enumerate() {
        if q.start == 0
            || !(1..=MAX_LINES).contains(&q.lines)
            || q.start.checked_add(q.lines - 1).is_none()
        {
            return Err(format!(
                "expected a positive start and 1 to {MAX_LINES} lines"
            ));
        }
        if q.path.len() > budget {
            return Err("path budget exceeded".into());
        }
        budget = budget
            .checked_sub(json_bytes(&q.path))
            .ok_or("path budget exceeded")?;
        if let Some(enc) = &q.encoding {
            if if_unchanged.is_some() {
                return Err("if_unchanged_inherits_search_encoding".into());
            }
            if enc.len() > 16 {
                return Err("unsupported encoding".into());
            }
            text::decode_text(&[], enc).map_err(|issue| issue.reason)?;
        }
        // Use the same relative spelling as search for membership, encoding
        // and deduplication. Preserve the requested spelling in the reply.
        let issue = if q.path.split(['/', '\\']).any(reserved) {
            Some("reserved_path".into())
        } else {
            match scope::relative(&q.path) {
                Ok(name) if !name.is_empty() => {
                    paths.entry(name).or_default().push(i);
                    None
                }
                Ok(_) => Some("unsafe_path".into()),
                Err(reason) => Some(reason),
            }
        };
        items.push(Item {
            path: q.path.clone(),
            start: q.start,
            end: q.start - 1,
            issue,
            ..Item::default()
        });
    }

    let saved = if_unchanged
        .map(|id| {
            crate::verify::load(root, id, false).map_err(|e| match e.as_str() {
                "commit_history_requires_cli" => "if_unchanged_requires_working_tree".to_owned(),
                _ => e,
            })
        })
        .transpose()?;
    if saved.as_ref().is_some_and(|s| s.query.commit.is_some()) {
        return Err("if_unchanged_requires_working_tree".into());
    }
    let rules = saved
        .as_ref()
        .map(|s| {
            s.query.check_saved_encoding()?;
            s.query.rules()
        })
        .transpose()?;
    for (path, indices) in paths {
        let path = path.as_str();
        let read = || -> Result<_, String> {
            // A verification can retain a first-pass digest even when
            // a later read found a race or lost evidence of UTF-16.
            let expected = saved
                .as_ref()
                .map(|s| {
                    if s.unmatched_encoding() || s.issues.iter().any(|issue| issue.path == path) {
                        return Err("search_gap");
                    }
                    s.files.get(path).ok_or("not_in_search")
                })
                .transpose()?;
            let codec = rules
                .as_ref()
                .map(|r| crate::search::codec_for(r, path))
                .transpose()?;
            let raw = scope::read_file(root, path, MAX_FILE_BYTES)?;
            let digest = format!("{:x}", Sha256::digest(&raw));
            if expected.is_some_and(|f| f.sha256 != digest) {
                return Err("changed_since_search".into());
            }
            Ok((raw, digest, codec))
        };
        let (raw, digest, codec) = match read() {
            Ok(data) => data,
            Err(reason) => {
                for i in indices {
                    items[i].issue = Some(reason.clone());
                }
                continue;
            }
        };
        let mut groups = std::collections::BTreeMap::<&str, Vec<usize>>::new();
        for i in indices {
            items[i].sha256 = Some(digest.clone());
            let enc = codec.or(requests[i].encoding.as_deref()).unwrap_or("auto");
            groups.entry(enc).or_default().push(i);
        }
        for (encoding, group) in groups {
            match text::decode_text(&raw, encoding) {
                Ok((codec, decoded)) => {
                    for i in group {
                        items[i].encoding = Some(codec.into());
                        items[i].issue = fill(&mut items[i], &decoded, requests[i].lines).err();
                    }
                }
                Err(err) => {
                    for i in group {
                        items[i].issue = Some(err.reason.clone());
                        items[i].invalid_utf8_at = err.invalid_utf8_at;
                    }
                }
            }
        }
    }
    Ok(items)
}

fn limit_batch(mut items: Vec<Item>) -> Batch {
    let mut remaining = TEXT_BUDGET;
    for item in &mut items {
        limit(item, &mut remaining);
    }
    let complete = items.iter().all(|item| item.issue.is_none());
    Batch { items, complete }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn independent_requests_charge_the_text_budget_in_input_order() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let body = "a\n".to_owned() + &"x".repeat(TEXT_BUDGET - 5);
        fs::write(root.join("z"), body).unwrap();
        fs::write(root.join("b"), "文\n").unwrap();
        let asks =
            ["z:1", "b:1", "./z:2", "z:3", "../outside:1"].map(|s| s.parse::<Range>().unwrap());
        let page = ranges(root, &asks, None).unwrap();
        let rows = &page.items;
        assert!(!page.complete);
        assert_eq!(rows[0].text, "a\n");
        assert_eq!(rows[1].text, "文\n");
        assert_eq!(rows[2].path, "./z");
        assert_eq!(rows[2].text, "");
        assert_eq!(rows[2].sha256, rows[0].sha256);
        assert_eq!(rows[2].next_line, Some(2));
        assert_eq!(rows[2].issue.as_deref(), Some("output_limit"));
        assert_eq!(rows[3].issue.as_deref(), Some("start_out_of_range"));
        assert_eq!(rows[4].issue.as_deref(), Some("unsafe_path"));
    }

    #[test]
    fn bad_specs_cannot_turn_into_whole_file_reads() {
        for spec in ["", ":1", "a:", "a:+1", "a:0", "a:1-", "a:5-4", "a:1:"] {
            assert!(spec.parse::<Range>().is_err(), "{spec}");
        }
        let dir = tempdir().unwrap();
        for spec in ["a:1-2001", "a:1:utf-32", "a:2:gbk:bad"] {
            assert!(ranges(dir.path(), &[spec.parse().unwrap()], None).is_err());
        }
        let max = Range {
            path: "a".into(),
            start: usize::MAX,
            lines: 2,
            encoding: None,
        };
        assert!(ranges(dir.path(), &[max], None).is_err());
    }

    #[test]
    fn repeated_path_with_distinct_decoders_has_one_digest() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("设置 [2]"), [0xc2, 0xa9]).unwrap();
        let asks = ["设置 [2]:1:gbk", "设置 [2]:1:utf-8", "设置 [2]:1"]
            .map(|s| s.parse::<Range>().unwrap());
        let batch = ranges(dir.path(), &asks, None).unwrap();
        assert!(batch.complete);
        let rows = &batch.items;
        assert_eq!(rows[0].encoding.as_deref(), Some("gbk"));
        assert_ne!(rows[0].text, rows[1].text);
        assert_eq!(rows[1].text, "©");
        assert_eq!(rows[1], rows[2]);
        assert_eq!(rows[0].sha256, rows[1].sha256);
    }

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
