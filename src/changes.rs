//! A bounded inventory of Git's view of a working tree. No file contents,
//! diffs, branch names, config values or child diagnostics leave this module.
//! Requires a trusted Git installation and stable repository configuration
//! throughout the query. The commands do not form an atomic snapshot.

use crate::{process, scope};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const MAX_GIT_BYTES: usize = 8 * 1024 * 1024;
const MAX_CHANGES: usize = 200;
const MAX_ISSUES: usize = 50;
const BAD_RECORD: &str = "invalid_git_status_record";

// A mandatory final NUL and no empty records. In particular, a missing rename
// source cannot silently absorb the next record through empty-field skipping.
fn records(input: &[u8]) -> Result<impl Iterator<Item = &[u8]>, String> {
    if !input.is_empty()
        && (!input.ends_with(&[0]) || input[0] == 0 || input.windows(2).any(|w| w == [0, 0]))
    {
        return Err("invalid_git_nul_stream".into());
    }
    Ok(input.split(|&c| c == 0).filter(|s| !s.is_empty()))
}

// Only config *names* are requested, including conditional includes. A global
// Git LFS installation commonly defines a driver even in a plain repository.
// Disable all driver commands by name and make any required conversion fail
// closed, instead of silently comparing unfiltered bytes. Reject unfamiliar
// names, unbounded argv and config-driven hooks before reading the index.
fn drivers(keys: &[u8]) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    for key in records(keys)? {
        let Some(dot) = key.iter().position(|&c| c == b'.') else {
            return Err("invalid_git_config_key".into());
        };
        if key[..dot].eq_ignore_ascii_case(b"hook") {
            return Err("unsupported_git_hook_config".into());
        }
        if !key[..dot].eq_ignore_ascii_case(b"filter") {
            continue;
        }
        let name = std::str::from_utf8(&key[dot + 1..])
            .ok()
            .and_then(|key| key.rsplit_once('.'))
            .map(|(name, _)| name)
            .filter(|s| {
                (1..=64).contains(&s.len())
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            })
            .ok_or("unsupported_git_filter_name")?;
        names.insert(name.to_owned());
        if names.len() > 32 {
            return Err("too_many_git_filters".into());
        }
    }
    Ok(names)
}

fn git(
    root: &Path,
    deadline: Instant,
    filters: &BTreeSet<String>,
    args: &[&str],
    limit: usize,
    stop: Option<&AtomicBool>,
) -> Result<process::Run, String> {
    let mut command = scope::git_command(root)?;
    command.args([
        "--no-optional-locks",
        "-c",
        "status.submoduleSummary=false",
        "-c",
        "status.showStash=false",
    ]);
    for name in filters {
        for setting in ["clean=", "smudge=", "process=", "required=true"] {
            command.arg("-c").arg(format!("filter.{name}.{setting}"));
        }
    }
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err("git_timeout".into());
    }
    let run = process::run_command(command, vec![], left, limit, stop)?;
    if run.timed_out {
        return Err("git_timeout".into());
    }
    if run.code != Some(0) {
        return Err(format!(
            "git_{}_failed_with_external_filters_disabled",
            args[0]
        ));
    }
    if !run.stdout.complete || !run.stderr.complete {
        return Err("git_output_incomplete_or_too_large".into());
    }
    Ok(run)
}

#[derive(Default, Serialize)]
struct Counts {
    staged: usize,
    unstaged: usize,
    untracked: usize,
    conflicts: usize,
    renamed: usize,
    copied: usize,
}

#[derive(Default)]
struct Inventory {
    counts: Counts,
    total: usize,
    changes: Vec<Value>,
    issue_count: usize,
    issues: Vec<scope::Issue>,
    change_bytes: usize,
    issue_bytes: usize,
    limited: bool,
}

impl Inventory {
    fn issue(&mut self, path: &str, reason: &str) {
        if self
            .issues
            .iter()
            .any(|i| i.path == path && i.reason == reason)
        {
            return;
        }
        self.issue_count += 1;
        if self.issues.len() >= MAX_ISSUES {
            return;
        }
        let issue = scope::Issue {
            path: path.into(),
            reason: reason.into(),
        };
        let size = serde_json::to_vec(&issue).unwrap().len() + 1;
        if self.issue_bytes + size <= 12 * 1024 {
            self.issue_bytes += size;
            self.issues.push(issue);
        }
    }

    fn path<'a>(&mut self, raw: &'a [u8]) -> Option<&'a str> {
        if raw.len() > 4096 {
            self.issue(".", "git_path_too_long");
            return None;
        }
        let Ok(path) = std::str::from_utf8(raw) else {
            self.issue(
                &format!("<non-utf8:{}>", raw.escape_ascii()),
                "path_not_utf8",
            );
            return None;
        };
        if path.ends_with('/') {
            self.issue(path, "unexpanded_directory");
            return None;
        }
        match scope::index_path(path) {
            Ok(name) => Some(name),
            Err(reason) => {
                self.issue(path, &reason);
                None
            }
        }
    }

    // ls-files -v --stage marks skip-worktree and assume-unchanged entries,
    // which status can silently skip. Gitlink contents are never inspected.
    fn index(&mut self, bytes: &[u8]) -> Result<(), String> {
        for entry in records(bytes)? {
            let tab = entry
                .iter()
                .position(|&c| c == b'\t')
                .ok_or("invalid_git_index")?;
            let fields: Vec<_> = entry[..tab].splitn(4, |&c| c == b' ').collect();
            if fields.len() != 4
                || !matches!(fields[0], b"H" | b"S" | b"M" | b"h" | b"s" | b"m")
                || !valid_mode(fields[1])
                || !valid_oid(fields[2])
                || !matches!(fields[3], b"0" | b"1" | b"2" | b"3")
            {
                return Err("invalid_git_index".into());
            }
            let reason = match (fields[0], fields[1]) {
                (_, b"160000") => "submodule_contents_not_checked",
                (b"S" | b"s", _) => "skip_worktree",
                (b"h" | b"m", _) => "assume_unchanged",
                _ => continue,
            };
            if let Some(path) = self.path(&entry[tab + 1..]) {
                self.issue(path, reason);
            }
        }
        Ok(())
    }

    fn status(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut parts = records(bytes)?;
        while let Some(row) = parts.next() {
            if row.starts_with(b"# ") || row.starts_with(b"! ") {
                continue;
            }
            let change = if let Some(path) = row.strip_prefix(b"? ") {
                if path.is_empty() {
                    return Err(BAD_RECORD.into());
                }
                Change {
                    raw: path,
                    source: None,
                    xy: "??",
                    kind: "untracked",
                    similarity: None,
                    submodule: false,
                }
            } else {
                let mut change = tracked(row)?;
                if matches!(change.kind, "rename" | "copy") {
                    change.source = Some(parts.next().ok_or("missing_git_rename_source")?);
                }
                change
            };
            self.record(change);
        }
        Ok(())
    }

    fn record(&mut self, change: Change<'_>) {
        self.total += 1;
        // Conflict XY denotes the two merge sides, not index vs. worktree.
        let ordinary = !matches!(change.kind, "conflict" | "untracked");
        let staged = ordinary && change.xy.as_bytes()[0] != b'.';
        let unstaged = ordinary && change.xy.as_bytes()[1] != b'.';
        self.counts.staged += usize::from(staged);
        self.counts.unstaged += usize::from(unstaged);
        match change.kind {
            "untracked" => self.counts.untracked += 1,
            "conflict" => self.counts.conflicts += 1,
            "rename" => self.counts.renamed += 1,
            "copy" => self.counts.copied += 1,
            _ => {}
        }
        let Some(path) = self.path(change.raw) else {
            return;
        };
        if change.submodule {
            self.issue(path, "submodule_contents_not_checked");
        }
        let source = match change.source {
            None => None,
            Some(raw) => match self.path(raw) {
                Some(name) => Some(name),
                None => return,
            },
        };
        if self.limited {
            return;
        }
        let item = json!({
            "path":path, "source":source, "xy":change.xy, "kind":change.kind,
            "staged":staged, "unstaged":unstaged, "similarity":change.similarity,
            "submodule":change.submodule,
        });
        let size = serde_json::to_vec(&item).unwrap().len() + 1;
        if self.changes.len() >= MAX_CHANGES || self.change_bytes + size > 40 * 1024 {
            self.limited = true;
            self.issue(".", "change_display_limit");
            return;
        }
        self.change_bytes += size;
        self.changes.push(item);
    }

    fn finish(self) -> Value {
        let complete = self.issue_count == 0 && self.changes.len() == self.total;
        let clean = if self.total > 0 {
            Some(false)
        } else {
            complete.then_some(true)
        };
        json!({
            "schema_version":1, "verdict":"observed", "complete":complete, "clean":clean,
            "total":self.total, "counts":self.counts, "changes":self.changes,
            "changes_truncated":self.total > self.changes.len(),
            "issues":self.issues, "issue_count":self.issue_count,
            "issues_truncated":self.issue_count > self.issues.len(),
        })
    }
}

struct Change<'a> {
    raw: &'a [u8],
    source: Option<&'a [u8]>,
    xy: &'a str,
    kind: &'static str,
    similarity: Option<u8>,
    submodule: bool,
}

fn valid_mode(mode: &[u8]) -> bool {
    mode.len() == 6 && mode.iter().all(|c| (b'0'..=b'7').contains(c))
}

fn valid_oid(oid: &[u8]) -> bool {
    matches!(oid.len(), 40 | 64) && oid.iter().all(u8::is_ascii_hexdigit)
}

fn tracked(row: &[u8]) -> Result<Change<'_>, String> {
    // Split only the fixed metadata. A filename can begin with a space, a
    // newline, a tab or something that looks like a second status record.
    let (columns, modes, oids) = match row.first() {
        Some(b'1') => (9, 3, 2),
        Some(b'2') => (10, 3, 2),
        Some(b'u') => (11, 4, 3),
        _ => return Err(BAD_RECORD.into()),
    };
    let f: Vec<_> = row.splitn(columns, |&c| c == b' ').collect();
    if f.len() != columns
        || f[0].len() != 1
        || f[columns - 1].is_empty()
        || f[1].len() != 2
        || !matches!(
            f[2],
            b"N..." | [b'S', b'C' | b'.', b'M' | b'.', b'U' | b'.']
        )
        || !f[3..3 + modes].iter().all(|m| valid_mode(m))
        || !f[3 + modes..3 + modes + oids].iter().all(|h| valid_oid(h))
    {
        return Err(BAD_RECORD.into());
    }
    let xy = std::str::from_utf8(f[1]).map_err(|_| BAD_RECORD)?;
    let mut change = Change {
        raw: f[columns - 1],
        source: None,
        xy,
        kind: "tracked",
        similarity: None,
        submodule: f[2][0] == b'S' || f[3..3 + modes].contains(&b"160000".as_slice()),
    };
    if f[0] == b"u" {
        if !matches!(xy, "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU") {
            return Err(BAD_RECORD.into());
        }
        change.kind = "conflict";
        return Ok(change);
    }
    let renamed = f[0] == b"2";
    if xy == ".."
        || !xy.bytes().all(|b| b".MATDRC".contains(&b))
        || renamed != xy.contains(['R', 'C'])
    {
        return Err(BAD_RECORD.into());
    }
    if renamed {
        let (&tag, score) = f[8].split_first().ok_or(BAD_RECORD)?;
        if !f[1].contains(&tag) || !score.iter().all(u8::is_ascii_digit) {
            return Err(BAD_RECORD.into());
        }
        change.kind = match tag {
            b'R' => "rename",
            b'C' => "copy",
            _ => return Err(BAD_RECORD.into()),
        };
        let score = std::str::from_utf8(score)
            .ok()
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|&n| n <= 100)
            .ok_or(BAD_RECORD)?;
        change.similarity = Some(score);
    }
    Ok(change)
}

// Use the size only to schedule work. A compressed or split index can
// expand beyond the per-stream limit, so always check Git's actual output.
// Avoid starting a potentially expensive status scan alongside a large
// index. Leave worktree indirection and unusual index paths to Git alone.
fn overlap_inventory(root: &Path, git_dir: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        git_dir.is_dir()
            && fs::symlink_metadata(root.join(".git/index")).is_ok_and(|m| {
                m.is_file() && m.file_attributes() & 0x400 == 0 && m.len() < MAX_GIT_BYTES as u64
            })
    }
    #[cfg(not(windows))]
    {
        let _ = (root, git_dir);
        false
    }
}

// Apply index errors first even when status finishes first. If the worker
// thread cannot be created, neither Git command has started yet.
fn inventory_pair<I: Send, S>(
    overlap: bool,
    index: impl Fn() -> Result<I, String> + Sync,
    status: impl FnOnce(Option<&AtomicBool>) -> Result<S, String>,
) -> Result<(I, S), String> {
    if !overlap {
        return Ok((index()?, status(None)?));
    }
    // Only a hard index failure makes status unusable. A partial inventory
    // still needs all available changes. No data is published via this flag.
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let Ok(worker) = std::thread::Builder::new().spawn_scoped(scope, || {
            index().inspect_err(|_| stop.store(true, Ordering::Relaxed))
        }) else {
            return Ok((index()?, status(None)?));
        };
        let status = status(Some(&stop));
        let index = worker.join().map_err(|_| "git_index_worker_failed")??;
        Ok((index, status?))
    })
}

pub fn changes(root: &Path) -> Result<Value, String> {
    // Porcelain paths always use the repository root. Do not silently widen
    // an MCP binding to a parent repository when called from a subdirectory.
    let meta = fs::symlink_metadata(root.join(".git")).map_err(|_| "git_root_required")?;
    if !meta.is_file() && !meta.is_dir() {
        return Err("git_root_required".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("git_root_reparse_point".into());
        }
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    let none = BTreeSet::new();
    let check = git(
        root,
        deadline,
        &none,
        &["rev-parse", "--is-inside-work-tree", "--show-prefix"],
        4096,
        None,
    )?;
    if check.stdout.data != b"true\n\n" || check.stderr.total != 0 {
        return Err("git_root_required".into());
    }
    let config = git(
        root,
        deadline,
        &none,
        &["config", "--includes", "--list", "--name-only", "-z"],
        512 * 1024,
        None,
    )?;
    if config.stderr.total != 0 {
        return Err("git_config_warning".into());
    }
    let filters = drivers(&config.stdout.data)?;
    drop(config);
    // Start neither command until root and filter checks have succeeded.
    // Both use the original deadline. Drop raw index bytes in the reader.
    let (mut inventory, status) = inventory_pair(
        overlap_inventory(root, &meta),
        || {
            let index = git(
                root,
                deadline,
                &filters,
                &["ls-files", "-v", "--stage", "-z"],
                MAX_GIT_BYTES,
                None,
            )?;
            let mut inventory = Inventory::default();
            if index.stderr.total != 0 {
                inventory.issue(".", "git_index_warning");
            }
            inventory.index(&index.stdout.data)?;
            Ok(inventory)
        },
        |stop| {
            // "dirty" includes Gitlink pointer changes (even staged deletions) but
            // does not run child status commands inside submodule working trees.
            git(
                root,
                deadline,
                &filters,
                &[
                    "status",
                    "--porcelain=v2",
                    "-z",
                    "--untracked-files=all",
                    "--ignore-submodules=dirty",
                    "--renames",
                ],
                MAX_GIT_BYTES,
                stop,
            )
        },
    )?;
    if status.stderr.total != 0 {
        inventory.issue(".", "git_status_warning");
    }
    inventory.status(&status.stdout.data)?;
    Ok(inventory.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_index_failure_takes_precedence_over_a_status_failure() {
        for overlap in [true, false] {
            assert_eq!(
                inventory_pair::<(), ()>(overlap, || Err("index".into()), |_| Err("status".into())),
                Err("index".into())
            );
            assert_eq!(
                inventory_pair(overlap, || Ok(()), |_| Err::<(), _>("status".into())),
                Err("status".into())
            );
        }
        assert_eq!(
            inventory_pair::<(), ()>(
                false,
                || Err("index".into()),
                |_| panic!("unexpected status")
            ),
            Err("index".into())
        );
    }

    #[cfg(windows)]
    #[test]
    fn overlap_only_for_a_small_local_index() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let git = root.join(".git");
        fs::create_dir(&git).unwrap();
        let meta = fs::symlink_metadata(&git).unwrap();
        assert!(!overlap_inventory(root, &meta));
        let file = fs::File::create(git.join("index")).unwrap();
        file.set_len(MAX_GIT_BYTES as u64 - 1).unwrap();
        assert!(overlap_inventory(root, &meta));
        file.set_len(MAX_GIT_BYTES as u64).unwrap();
        assert!(!overlap_inventory(root, &meta));
    }

    #[test]
    fn status_can_start_before_the_index_reader_finishes() {
        let (send, receive) = std::sync::mpsc::channel();
        let receive = std::sync::Mutex::new(receive);
        let pair = inventory_pair(
            true,
            || {
                receive
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .map_err(|e| e.to_string())
            },
            |stop| {
                send.send("index").unwrap();
                assert!(!stop.unwrap().load(Ordering::Relaxed));
                Ok("status")
            },
        );
        assert_eq!(pair.unwrap(), ("index", "status"));
    }

    #[test]
    fn failed_index_stops_a_pending_status_without_losing_the_index_error() {
        let result = inventory_pair::<(), ()>(
            true,
            || Err("invalid_index".into()),
            |stop| {
                let stop = stop.unwrap();
                let deadline = Instant::now() + Duration::from_secs(5);
                while !stop.load(Ordering::Relaxed) {
                    assert!(Instant::now() < deadline, "index did not signal status");
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err("cancelled".into())
            },
        );
        assert_eq!(result, Err("invalid_index".into()));
    }

    fn parse(raw: &[u8]) -> Value {
        let mut inventory = Inventory::default();
        inventory.status(raw).unwrap();
        inventory.finish()
    }

    #[test]
    fn separates_both_sides_conflicts_and_untracked_names() {
        let oid = "a".repeat(40);
        let input = format!(
            "# future.header value\0\
             1 MM N... 100644 100644 100644 {oid} {oid} first file\0\
             1 .D N... 100644 100644 000000 {oid} {oid} gone\0\
             u UU N... 100644 100644 100644 100644 {oid} {oid} {oid} both\0\
             ? 中文 [1].txt\0"
        );
        let data = parse(input.as_bytes());
        assert_eq!(data["total"], 4);
        assert_eq!(data["counts"]["staged"], 1);
        assert_eq!(data["counts"]["unstaged"], 2);
        assert_eq!(data["counts"]["conflicts"], 1);
        assert_eq!(data["counts"]["untracked"], 1);
        assert_eq!(data["changes"][2]["kind"], "conflict");
        assert_eq!(data["changes"][2]["staged"], false);
        assert_eq!(data["changes"][3]["path"], "中文 [1].txt");
        assert_eq!(data["complete"], true);
        assert_eq!(data["clean"], false);
        assert_eq!(parse(b"")["clean"], true);
    }

    #[test]
    fn parses_two_nul_terminated_paths_in_target_then_source_order() {
        let oid = "b".repeat(64);
        let input = format!(
            "2 RM N... 100644 100644 100644 {oid} {oid} R100  new\tfile\0? old\nfile\0\
             2 C. N... 100644 100644 100644 {oid} {oid} C75 another\0source\0\
             ? last\0"
        );
        let data = parse(input.as_bytes());
        assert_eq!(data["total"], 3);
        assert_eq!(data["counts"]["renamed"], 1);
        assert_eq!(data["counts"]["copied"], 1);
        let rename = &data["changes"][0];
        assert_eq!(rename["path"], " new\tfile");
        assert_eq!(rename["source"], "? old\nfile");
        assert_eq!(rename["similarity"], 100);
        assert_eq!(rename["unstaged"], true);
        assert_eq!(data["changes"][1]["kind"], "copy");
        assert_eq!(data["changes"][2]["path"], "last");
    }

    #[test]
    fn rejects_truncated_or_malformed_records() {
        let oid = "f".repeat(40);
        let row = format!("2 R. N... 100644 100644 100644 {oid} {oid} R100 new\0");
        let invalid = row.replace("R100", "R101") + "old\0";
        for input in [
            "? incomplete",
            "? \0",
            "1 M. N...\0",
            "x future\0",
            "? x\0\0",
            row.as_str(),
            invalid.as_str(),
        ] {
            assert!(
                Inventory::default().status(input.as_bytes()).is_err(),
                "{input:?}"
            );
        }
    }

    #[test]
    fn unrepresentable_or_unsafe_names_cannot_hide_a_change() {
        let data = parse(b"? a\xff\0? ../outside\0? nested/\0? fine\0");
        assert_eq!(data["total"], 4);
        assert_eq!(data["counts"]["untracked"], 4);
        assert_eq!(data["issue_count"], 3);
        assert_eq!(data["issues"][0]["reason"], "path_not_utf8");
        assert_eq!(data["changes"][0]["path"], "fine");
        assert_eq!(data["clean"], false);
        assert_eq!(data["complete"], false);
    }

    #[test]
    fn excluded_index_entries_leave_gaps_even_on_empty_status() {
        let oid = "c".repeat(40);
        let index = format!(
            "H 160000 {oid} 0\tvendor/lib\0\
             S 100644 {oid} 0\tsparse\0\
             h 100644 {oid} 0\tassumed\0\
             H 100644 {oid} 0\tordinary\0"
        );
        let mut inventory = Inventory::default();
        inventory.index(index.as_bytes()).unwrap();
        let data = inventory.finish();
        assert_eq!(data["issue_count"], 3);
        assert_eq!(
            data["issues"][0]["reason"],
            "submodule_contents_not_checked"
        );
        assert_eq!(data["complete"], false);
        assert!(data["clean"].is_null());
        let removed = format!("1 D. N... 160000 000000 000000 {oid} {oid} vendor/lib\0");
        let data = parse(removed.as_bytes());
        assert_eq!(data["changes"][0]["submodule"], true);
        assert_eq!(data["complete"], false);
    }

    #[test]
    fn driver_names_are_checked_before_building_any_arguments() {
        let keys = b"core.fsmonitor\0filter.lfs.clean\0filter.lfs.process\0filter.My.Fmt.smudge\0";
        let names = drivers(keys).unwrap();
        assert_eq!(names.len(), 2);
        assert!(names.contains("My.Fmt") && names.contains("lfs"));
        for keys in [
            &b"hook.helper.command\0"[..],
            b"filter.x=y.process\0",
            b"filter.\xff.clean\0",
            b"filter.incomplete.clean",
        ] {
            assert!(drivers(keys).is_err());
        }
    }

    #[test]
    fn keeps_counting_after_the_display_budget() {
        let data = parse(&b"? name\0".repeat(MAX_CHANGES + 7));
        assert_eq!(data["total"], MAX_CHANGES + 7);
        assert_eq!(data["counts"]["untracked"], MAX_CHANGES + 7);
        assert_eq!(data["changes"].as_array().unwrap().len(), MAX_CHANGES);
        assert_eq!(data["changes_truncated"], true);
        assert_eq!(data["complete"], false);
        assert!(serde_json::to_vec(&data).unwrap().len() < 64 * 1024);
    }
}
