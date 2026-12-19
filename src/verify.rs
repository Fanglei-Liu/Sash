//! File checks perform a fresh scan. Staging alone needs only Git entries.
//! Showing a page never changes the observation.
mod paired;
mod plan;
mod review;
mod selection;
use crate::{
    filters::Globs,
    scope::{self, Issue},
    search::{self, Query, Snapshot, MAX_FILE},
    store, text,
};
pub use paired::{numbered_paired_plan, paired_plan, paired_plan_with_files, PairedPlan};
pub use plan::{
    find_plan, numbered_plan, replacement_plan, replacement_plan_with_hits, writer_plan,
    writer_plan_with_files, writer_plan_with_hits, NumberedPlan,
};
pub use review::{find_review, numbered_review, review_with_preview, PreviewOptions};
pub use selection::valid_edit_path;
use selection::{Exceptions, Selection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::LazyLock,
};

#[derive(Debug, Clone, Copy, clap::ValueEnum, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Expect {
    Absent,
    Present,
}

fn same(root: &Path, path: &str, digest: &str) -> bool {
    scope::read_file(root, path, MAX_FILE).is_ok_and(|bytes| search::hash(&bytes) == digest)
}

struct Confirmed {
    counts: Vec<usize>,
    paths: BTreeSet<String>,
    verified_selections: BTreeSet<String>,
    endings: BTreeMap<String, &'static str>,
}

fn check_current(root: &Path, s: &mut Snapshot, old: &Snapshot) -> Confirmed {
    check_selected(root, s, Some(old), None, scope::Access::Shared)
}

// A new plan also needs a stable second read and a final inventory, even
// when it has no earlier observation to compare against.
fn check_selected(
    root: &Path,
    s: &mut Snapshot,
    old: Option<&Snapshot>,
    selection: Option<&Selection<'_>>,
    access: scope::Access,
) -> Confirmed {
    let mut verified_selections = BTreeSet::new();
    let mut endings = BTreeMap::new();
    let mut gaps: BTreeSet<_> = s.issues.iter().map(|i| i.path.clone()).collect();
    let mut report = |path: &str, reason: &str| {
        if gaps.insert(path.into()) {
            s.issues.push(Issue::new(path, reason));
        }
    };
    // A missing UTF-16 BOM can leave perfectly valid UTF-8 for different
    // characters. Keep this evidence through retries, even across read errors.
    for path in old.into_iter().flat_map(|s| &s.auto_utf16) {
        if !s.files.contains_key(path) {
            s.auto_utf16.insert(path.clone());
        }
    }
    // Only exact checks know the expected bytes. Limit diagnostic work to
    // the same number of candidates as the mismatch sample, in path order.
    // A selection made at verify time does not have a saved target digest.
    let mut budget = 20;
    let rules = LazyLock::new(|| s.query.rules().ok());
    let entries: Vec<_> = s
        .files
        .iter()
        .map(|(path, file)| {
            let expected = selection.and_then(|plan| {
                if budget == 0 || plan.changed_count(path).is_some() {
                    return None;
                }
                let target = expected_digest(old?.files.get(path)?).ok()?;
                if target == file.sha256 {
                    return None;
                }
                budget -= 1;
                Some(target)
            });
            (path, file, expected)
        })
        .collect();
    #[cfg(windows)]
    let held =
        scope::parents::Held::acquire(root, access, entries.iter().map(|(p, _, _)| p.as_str()));
    let read = |path: &str| {
        #[cfg(windows)]
        if let Some(dirs) = &held {
            return dirs.read(path, MAX_FILE);
        }
        scope::read_file(root, path, MAX_FILE)
    };
    crate::ordered::visit_all(
        &entries,
        |&(path, file, expected)| {
            let bytes = read(path).ok()?;
            (search::hash(&bytes) == file.sha256).then(|| {
                (
                    bytes.is_empty() || bytes.starts_with(&[0xef, 0xbb, 0xbf]),
                    selection.zip(old).is_some_and(|(plan, prior)| {
                        plan.confirmed(prior, path, &bytes, &file.sha256, || {
                            search::codec_for(rules.as_ref()?, path).ok()
                        })
                    }),
                    expected.and_then(|target| {
                        let codec = search::codec_for(rules.as_ref()?, path).ok()?;
                        crate::text::endings::matches_after_conversion(&bytes, codec, target)
                    }),
                )
            })
        },
        |&(path, _, _), checked| {
            let prior_utf16 = old.is_some_and(|s| s.auto_utf16.contains(path));
            match checked {
                None => {
                    report(path, "changed_during_verify");
                    if prior_utf16 {
                        s.auto_utf16.insert(path.clone());
                    }
                }
                Some((false, _, _)) if prior_utf16 && !s.auto_utf16.contains(path) => {
                    report(path, "encoding_changed");
                    s.auto_utf16.insert(path.clone());
                }
                Some((_, true, _)) => {
                    verified_selections.insert(path.clone());
                }
                Some((_, _, Some(direction))) => {
                    endings.insert(path.clone(), direction);
                }
                _ => {}
            }
        },
    );
    // Close all reread handles before asking Git for an independent inventory.
    #[cfg(windows)]
    drop(held);
    let mut boundary_changed =
        old.is_some_and(|s0| s0.boundary.is_some() && s0.boundary != s.boundary);
    let mut last = match Globs::compile(&s.query.globs).and_then(|globs| {
        scope::enumerate_filtered(root, s.query.scope, &s.query.paths, &globs, access)
    }) {
        Ok(listing) => {
            boundary_changed |= listing.boundary != s.boundary;
            if s.index_sha256 != listing.index_sha256 {
                // Never reuse an unstable stage observation as a new baseline.
                s.index_sha256 = None;
            }
            for i in listing.issues {
                report(&i.path, &i.reason);
            }
            let last: BTreeSet<_> = listing.files.into_iter().collect();
            for path in &last {
                if !s.files.contains_key(path) {
                    report(path, "scope_changed_during_verify");
                }
            }
            for path in s.files.keys() {
                if !last.contains(path) {
                    report(path, "scope_changed_during_verify");
                }
            }
            last
        }
        Err(reason) => {
            s.index_sha256 = None;
            report(".", &reason);
            BTreeSet::new()
        }
    };
    if let Some(old) = old {
        // A budget stop or root listing failure leaves the previous membership
        // unknowable, even if the current (possibly smaller) tree fits.
        if old.issues.iter().any(|i| {
            (i.path == "." && i.reason != "empty_scope")
            // A failed directory lookup may have hidden a subtree. A
            // regular file with the same name cannot recover that inventory.
            || (old.query.scope == scope::Scope::Directory
                && (matches!(i.reason.as_str(), "permission_denied" | "not_found")
                    || i.reason.starts_with("io_error:")))
        }) {
            report(".", "baseline_membership_unknown");
        }
        // A missing decoder prefix is a declaration, not an observed file.
        let prior_gaps = old
            .issues
            .iter()
            .filter(|i| i.reason != "encoding_path_unmatched")
            .map(|i| &i.path);
        for path in old.files.keys().chain(prior_gaps) {
            if path != "." && !s.files.contains_key(path) {
                report(path, "scope_shrank");
            }
        }
    }
    s.ended_ms = search::timestamp();
    s.observation = Some(search::Observation::Rechecked);
    let mut confirmed = vec![0; s.counts.len()];
    if boundary_changed {
        s.index_sha256 = None;
        // Keep this visible even when "." already has another gap or the
        // page of per-file issues is full. Counts remain observable only.
        s.issues
            .insert(0, Issue::new(".", "scope_boundary_changed"));
        last.clear();
    }
    if s.unmatched_encoding() {
        last.clear();
    }
    last.retain(|path| s.files.contains_key(path) && !gaps.contains(path));
    for path in &last {
        for (sum, n) in confirmed.iter_mut().zip(&s.files[path].counts) {
            *sum += n;
        }
    }
    Confirmed {
        counts: confirmed,
        paths: last,
        verified_selections,
        endings,
    }
}

#[test]
fn second_pass_detects_equal_size_and_timestamp_edits_and_new_paths() {
    use std::fs::{self, File};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for i in 0..64 {
        fs::write(root.join(format!("{i:02}")), "old").unwrap();
    }
    let query = Query {
        query: "old".into(),
        simultaneous: false,
        source_hits_only: false,
        commit: None,
        also: vec!["new".into()],
        hit_pattern: None,
        keep_lines: Vec::new(),
        regex: false,
        scope: scope::Scope::Directory,
        paths: vec![],
        globs: vec![],
        encoding: vec![],
        encoding_paths: vec![],
        context: 0,
        limit: 10,
    };
    let old = search::scan(&root, query.clone()).unwrap();
    let mut now = search::scan(&root, query).unwrap();
    let path = root.join("33");
    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    fs::write(&path, "new").unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), mtime);
    fs::write(root.join("extra"), "old").unwrap();
    assert_eq!(check_current(&root, &mut now, &old).counts, [63, 0]);
    assert_eq!(now.issues.len(), 2);
    assert_eq!(now.issues[0].path, "33");
    assert_eq!(now.issues[0].reason, "changed_during_verify");
    assert_eq!(now.issues[1].path, "extra");
    assert_eq!(now.issues[1].reason, "scope_changed_during_verify");
}

#[test]
fn budget_gap_in_baseline_cannot_be_erased_by_a_smaller_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("a"), "new").unwrap();
    let query = Query {
        query: "old".into(),
        simultaneous: false,
        source_hits_only: false,
        commit: None,
        also: vec![],
        hit_pattern: None,
        keep_lines: Vec::new(),
        regex: false,
        scope: scope::Scope::Directory,
        paths: vec![],
        globs: vec![],
        encoding: vec![],
        encoding_paths: vec![],
        context: 0,
        limit: 10,
    };
    let mut old = search::scan(&root, query.clone()).unwrap();
    old.issues.push(Issue::new(".", "scan_budget"));
    let mut now = search::scan(&root, query).unwrap();
    assert_eq!(check_current(&root, &mut now, &old).counts, [0]);
    assert_eq!(now.issues[0].reason, "baseline_membership_unknown");

    // Simulate a previously unlistable directory now occupied by file a.
    old.files.clear();
    old.issues = vec![Issue::new("a", "permission_denied")];
    let mut replacement = search::scan(&root, old.query.clone()).unwrap();
    check_current(&root, &mut replacement, &old);
    assert_eq!(replacement.issues[0].reason, "baseline_membership_unknown");
}

#[cfg(test)]
fn fixture_git(root: &Path, args: &[&str]) {
    let output = scope::git_command(root)
        .unwrap()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

#[cfg(windows)]
#[test]
fn final_git_inventory_checks_spelling_and_type_without_reading_contents() {
    use std::{fs, os::windows::fs::OpenOptionsExt};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fixture_git(&root, &["init", "--quiet", "--template="]);
    for name in ["MixedCase.txt", "item", "locked", "stable"] {
        fs::write(root.join(name), b"OLD").unwrap();
    }
    fixture_git(&root, &["add", "-f", "--", "."]);
    let query: Query = serde_json::from_value(json!({
        "query":"OLD","scope":"tracked","paths":[],"encoding":[],"context":0,"limit":10
    }))
    .unwrap();
    let old = search::scan(&root, query.clone()).unwrap();
    let mut now = search::scan(&root, query).unwrap();
    assert!(old.issues.is_empty() && now.issues.is_empty());
    assert_eq!(now.counts, [4]);

    let original = root.join("MixedCase.txt");
    let temp = root.join("intermediate");
    fs::rename(&original, &temp).unwrap();
    fs::rename(&temp, root.join("mixedcase.txt")).unwrap();
    let alias = original.is_file();
    if alias {
        // On a case-insensitive volume the independent byte check still passes.
        assert!(same(
            &root,
            "MixedCase.txt",
            &now.files["MixedCase.txt"].sha256
        ));
    }
    let item = root.join("item");
    fs::remove_file(&item).unwrap();
    fs::create_dir(&item).unwrap();
    let locked = root.join("locked");
    let writer = fs::OpenOptions::new()
        .write(true)
        .share_mode(0)
        .open(&locked)
        .unwrap();
    assert!(scope::read_file(&root, "locked", MAX_FILE).is_err());

    // Check the inventory directly. A prior read error can mask its diagnosis.
    let listing = scope::enumerate(&root, scope::Scope::Tracked, &[]).unwrap();
    assert!(listing
        .issues
        .iter()
        .any(|i| i.path == "item" && i.reason == "not_regular_file"));
    if fs::symlink_metadata(&locked).is_ok() && locked.canonicalize().is_ok() {
        assert!(listing.files.iter().any(|path| path == "locked"));
    }
    let confirmed = check_current(&root, &mut now, &old);
    assert_eq!(confirmed.counts, [1]);
    assert_eq!(confirmed.paths.len(), 1);
    assert!(confirmed.paths.contains("stable"));
    if alias {
        assert!(now
            .issues
            .iter()
            .any(|i| i.path == "MixedCase.txt" && i.reason == "ambiguous_git_path"));
    }
    assert!(now
        .issues
        .iter()
        .any(|i| i.path == "locked" && i.reason == "changed_during_verify"));
    drop(writer);
    assert_eq!(scope::read_file(&root, "locked", MAX_FILE).unwrap(), b"OLD");
}

#[test]
fn batched_recheck_detects_content_stage_and_inventory_changes() {
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fixture_git(&root, &["init", "--quiet", "--template="]);
    for i in 0..257 {
        fs::write(root.join(format!("item{i:03}")), "OLD").unwrap();
    }
    fixture_git(&root, &["add", "-f", "--", "."]);
    let query: Query = serde_json::from_value(json!({
        "query":"OLD","also":["NEW"],"scope":"working","paths":[],
        "encoding":[],"context":0,"limit":10
    }))
    .unwrap();
    let old = search::scan(&root, query.clone()).unwrap();
    let mut now = search::scan(&root, query).unwrap();
    assert_eq!(now.counts, [257, 0]);
    assert_eq!(compare_index(&old, &now), ("passed", None));
    // Both sides of a batch boundary and the last single-item batch.
    for name in ["item007", "item008", "item256"] {
        fs::write(root.join(name), "NEW").unwrap();
    }
    fixture_git(&root, &["add", "-f", "--", "item007"]);
    fs::write(root.join("extra"), "OLD").unwrap();
    assert_eq!(check_current(&root, &mut now, &old).counts, [254, 0]);
    assert!(now.index_sha256.is_none());
    for name in ["item007", "item008", "item256"] {
        assert!(now
            .issues
            .iter()
            .any(|i| i.path == name && i.reason == "changed_during_verify"));
    }
    assert!(now
        .issues
        .iter()
        .any(|i| i.path == "extra" && i.reason == "scope_changed_during_verify"));
}

#[test]
fn stage_changes_between_verify_passes_do_not_become_a_fresh_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let git = |args: &[&str]| fixture_git(&root, args);
    git(&["init", "--quiet", "--template="]);
    std::fs::write(root.join("file"), b"OLD").unwrap();
    git(&["add", "-f", "--", "file"]);
    let query: Query = serde_json::from_value(json!({
        "query":"OLD","also":["NEW"],"scope":"working","paths":[],
        "encoding":[],"context":0,"limit":10
    }))
    .unwrap();
    let mut old = search::scan(&root, query.clone()).unwrap();
    std::fs::write(root.join("file"), b"NEW").unwrap();
    let mut now = search::scan(&root, query.clone()).unwrap();
    assert_eq!(compare_index(&old, &now), ("passed", None));
    git(&["add", "-f", "--", "file"]);
    let confirmed = check_current(&root, &mut now, &old);
    assert_eq!(confirmed.counts, [0, 1]);
    assert_eq!(
        compare_index(&old, &now),
        ("unknown", Some("index_unverified"))
    );
    assert!(now.index_sha256.is_none());
    let stable = search::scan(&root, query).unwrap();
    assert_eq!(compare_index(&old, &stable).0, "failed");
    old.index_sha256 = None;
    assert_eq!(
        compare_index(&old, &stable),
        ("unknown", Some("baseline_index_unavailable"))
    );
}

#[derive(Default, Clone, Copy)]
struct Delta {
    removed: usize,
    remaining: usize,
    added: usize,
}

impl Delta {
    fn record(&mut self, before: usize, after: usize) {
        self.removed += before.saturating_sub(after);
        self.remaining += before.min(after);
        self.added += after.saturating_sub(before);
    }

    fn summary(self, changed_paths: usize) -> Value {
        json!({"removed":self.removed,"remaining":self.remaining,
            "added":self.added,"changed_paths":changed_paths})
    }
}

// Gaps and byte changes apply to a path, regardless of which term we count.
// Visit current files only. A missing file is not evidence of a removed hit.
fn compare_files(
    old: &Snapshot,
    new: &Snapshot,
    mut visit: impl FnMut(&str, Option<&search::File>, &search::File, bool),
) -> usize {
    let gaps: BTreeSet<_> = new.issues.iter().map(|i| &i.path).collect();
    let mut changed_paths = 0;
    for (path, file) in &new.files {
        if gaps.contains(path) {
            continue;
        }
        let prior = old.files.get(path);
        let changed = prior.is_none_or(|f| f.sha256 != file.sha256);
        changed_paths += usize::from(changed);
        visit(path, prior, file, changed);
    }
    changed_paths
}

fn delta(old: &Snapshot, new: &Snapshot) -> Value {
    let mut total = Delta::default();
    let mut changes = Vec::new();
    let changed_paths = compare_files(old, new, |path, prior, file, changed| {
        let before = prior.map(|f| f.count);
        total.record(before.unwrap_or(0), file.count);
        if changed && changes.len() < 50 {
            changes.push(json!({"path":path,"before":before,"after":file.count}));
        }
    });
    let mut summary = total.summary(changed_paths);
    summary["changes_truncated"] = json!(changed_paths > changes.len());
    summary["changes"] = json!(changes);
    summary
}

fn pattern_deltas(old: &Snapshot, new: &Snapshot) -> impl Iterator<Item = Value> {
    let mut totals = vec![Delta::default(); new.counts.len()];
    let changed_paths = compare_files(old, new, |_, prior, file, _| {
        for (n, total) in totals.iter_mut().enumerate() {
            total.record(prior.map_or(0, |f| f.counts[n]), file.counts[n]);
        }
    });
    totals.into_iter().map(move |d| d.summary(changed_paths))
}

fn render(s: &Snapshot, id: Option<&str>, page: usize, verdict: &str) -> Result<Value, String> {
    let start = page
        .checked_sub(1)
        .and_then(|n| n.checked_mul(s.query.limit))
        .ok_or("invalid_page")?;
    if start >= s.hits.len() && start != 0 {
        return Err("page_not_retained".into());
    }
    let end = s.hits.len().min(start.saturating_add(s.query.limit));
    let mut data = json!({
        "schema_version":1,"query":s.query,"id":id,"page":page,"observation":s.observation,
        "boundary":s.boundary,
        "counts":if s.counts.is_empty(){vec![s.total]}else{s.counts.clone()},
        "hits":&s.hits[start..end],"total":s.total,"retained":s.hits.len(),
        "capture_complete":s.total==s.hits.len(),"has_more":end<s.hits.len(),
        "complete":s.issues.is_empty(),"files_read":s.files.len(),
        "issues":&s.issues[..s.issues.len().min(100)],"issue_count":s.issues.len(),
        "issues_truncated":s.issues.len()>100,"verdict":verdict,
        "started_ms":s.started_ms,"ended_ms":s.ended_ms
    });
    // Preserve the existing reason for clients grouping gaps by category.
    // Only a new observation can distinguish decoded NUL from other controls.
    for issue in data["issues"].as_array_mut().unwrap() {
        if issue["reason"] == text::NUL_REASON {
            issue["reason"] = json!(text::CONTROL_REASON);
            issue["code"] = json!("decoded_nul");
        } else if issue["invalid_utf8_at"].is_u64() {
            issue["code"] = json!("invalid_utf8");
        }
    }
    if !s.query.keep_lines.is_empty() {
        data["keep_line_count"] = json!(s.query.keep_lines.len());
    }
    if let Some(n) = s.query.hit_pattern {
        let count = s.counts.get(n).ok_or("incompatible_result")?;
        data["hit_pattern"] = json!(n);
        data["hit_capture_complete"] = json!(*count == s.hits.len());
    } else if s.query.source_hits_only {
        let count = originals(&s.counts);
        data["source_count"] = json!(count);
        data["hit_capture_complete"] = json!(count == s.hits.len());
    }
    if s.unmatched_encoding() {
        data["hint_code"] = json!("encoding_path_unmatched");
        data["hint"] = json!("No selected file matched an encoding path. Check case, paths and file filters, then start a new search.");
    } else if s
        .issues
        .iter()
        .any(|i| i.reason == "encoding_scope_ambiguous")
    {
        data["hint_code"] = json!("encoding_scope_ambiguous");
        data["hint"] = json!("Encoding globs are root-relative. Use **/*.ini=gbk for all levels or **/*.ini=auto followed by *.ini=gbk for root files only. Adapt the suffix and encoding, then start a new search.");
    } else if s
        .issues
        .iter()
        .any(|i| i.reason == "no_candidates" && i.path.contains(['*', '?']))
    {
        data["hint"] = json!("Paths are literal. To match file names use --glob 'src/*.rs' in the CLI or globs=[\"src/*.rs\"] in sash_find.");
    } else if let [glob] = s.query.globs.as_slice() {
        // An exact dotfile can exist alongside many suffix matches. Even
        // a successful verification applies only to the name requested.
        let name = glob.rsplit('/').next().unwrap_or_default();
        if name.starts_with('.') && !name.contains(['*', '?', '[', '{']) {
            data["hint_code"] = json!("literal_dotfile");
            data["hint"] = json!("This glob selects an exact dotfile name. For a suffix, keep the same directory and add * before the name, e.g. **/.env selects only .env while **/*.env also selects app.env.");
        }
    }
    // A complete scan can still omit a multibyte filename, or read it
    // with a fallback decoder. Keep the original selection on rechecks.
    if data.get("hint").is_none()
        && s.query
            .globs
            .iter()
            .chain(&s.query.encoding)
            .any(|pattern| pattern.contains(['?', '[']))
    {
        data["hint_code"] = json!("byte_glob");
        data["hint"] = json!("In file and encoding globs, ? and bracket classes match UTF-8 bytes. Check non-ASCII names with --path and --encoding-path (MCP paths and encoding_paths) before editing.");
    }
    Ok(data)
}

// Older clients must reject unfamiliar query semantics instead of treating
// a regular expression as a literal. The loader still accepts legacy records.
#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    NumberedPairs(review::NumberedPairs<Snapshot>),
    Sources { paired_sources_v1: Snapshot },
    Pairs { simultaneous_v1: Snapshot },
    Numbered(review::Numbered<Snapshot>),
    Literal { literal_encoding: Snapshot },
    Selective { selective: Snapshot },
    Focused { focused: Snapshot },
    Guarded { scoped_encoding: Snapshot },
    Filtered { filtered: Snapshot },
    Fixed { pinned: Snapshot },
    Extended { extended: Snapshot },
    Legacy(Snapshot),
}

// All saved paired searches, including numbered reviews, share these checks.
fn check_pair_record(s: &Snapshot, sources: bool) -> Result<(), String> {
    if !s.query.simultaneous || sources != s.query.source_hits_only {
        return Err("incompatible_result".into());
    }
    s.query.check_pairs()?;
    let kept = s.query.kept()?;
    let len = 1 + s.query.also.len();
    let mut totals = vec![0usize; len];
    for (path, file) in &s.files {
        if file.counts.len() != len
            || file.counts.iter().any(|&n| n > MAX_FILE as usize)
            || file
                .planned
                .is_some_and(|n| !kept.contains_key(path.as_str()) || n > originals(&file.counts))
        {
            return Err("incompatible_result".into());
        }
        for (total, n) in totals.iter_mut().zip(&file.counts) {
            *total = total.checked_add(*n).ok_or("incompatible_result")?;
        }
    }
    if totals != s.counts
        || s.hits
            .iter()
            .any(|h| h.hit.pattern >= len || (sources && !h.hit.pattern.is_multiple_of(2)))
    {
        return Err("incompatible_result".into());
    }
    Ok(())
}

pub(crate) fn load(root: &Path, id: &str, history: bool) -> Result<Snapshot, String> {
    let record = store::load(root, id)?;
    let sources = matches!(&record, Stored::Sources { .. });
    let loaded = match record {
        Stored::NumberedPairs(record) => return record.checked(),
        Stored::Pairs { simultaneous_v1: s }
        | Stored::Sources {
            paired_sources_v1: s,
        } => {
            check_pair_record(&s, sources)?;
            return Ok(s);
        }
        Stored::Numbered(record) => record.checked(),
        Stored::Literal {
            literal_encoding: s,
        } => {
            if s.query.encoding_paths.is_empty()
                || !s.query.encoding.is_empty()
                || (!s.query.keep_lines.is_empty() && s.query.replacement().is_none())
            {
                return Err("incompatible_result".into());
            }
            if !history && s.query.commit.is_some() {
                return Err("commit_history_requires_cli".into());
            }
            Ok(s)
        }
        Stored::Selective { selective: s }
            if !s.query.keep_lines.is_empty() && s.query.replacement().is_some() =>
        {
            Ok(s)
        }
        Stored::Selective { .. } => Err("incompatible_result".into()),
        Stored::Focused { focused: s } if history || s.query.commit.is_none() => Ok(s),
        Stored::Focused { .. } => Err("commit_history_requires_cli".into()),
        Stored::Guarded { scoped_encoding: s } if history || s.query.commit.is_none() => Ok(s),
        Stored::Guarded { .. } => Err("commit_history_requires_cli".into()),
        Stored::Filtered { filtered } if history || filtered.query.commit.is_none() => Ok(filtered),
        Stored::Filtered { .. } => Err("commit_history_requires_cli".into()),
        Stored::Fixed { pinned } if history => Ok(pinned),
        Stored::Fixed { .. } => Err("commit_history_requires_cli".into()),
        Stored::Extended { extended: s } | Stored::Legacy(s) => Ok(s),
    };
    match loaded {
        Ok(s) if s.query.simultaneous || s.query.source_hits_only => {
            Err("incompatible_result".into())
        }
        other => other,
    }
}

fn save_snapshot(root: &Path, s: &Snapshot) -> Result<String, String> {
    if s.query.source_hits_only {
        #[derive(Serialize)]
        struct Sources<'a> {
            paired_sources_v1: &'a Snapshot,
        }
        store::save(
            root,
            &Sources {
                paired_sources_v1: s,
            },
        )
    } else if s.query.simultaneous {
        // Never let a client unaware of simultaneous rules replay one pair.
        #[derive(Serialize)]
        struct Pairs<'a> {
            simultaneous_v1: &'a Snapshot,
        }
        store::save(root, &Pairs { simultaneous_v1: s })
    } else if !s.query.encoding_paths.is_empty() {
        // Even a selective or focused reader must not fall back to auto.
        #[derive(Serialize)]
        struct Literal<'a> {
            literal_encoding: &'a Snapshot,
        }
        store::save(
            root,
            &Literal {
                literal_encoding: s,
            },
        )
    } else if !s.query.keep_lines.is_empty() {
        // Older clients must never report all OLD replaced for a selective plan.
        #[derive(Serialize)]
        struct Selective<'a> {
            selective: &'a Snapshot,
        }
        store::save(root, &Selective { selective: s })
    } else if s.query.hit_pattern.is_some() {
        // Older versions would retain unrelated excerpts on recheck.
        #[derive(Serialize)]
        struct Focused<'a> {
            focused: &'a Snapshot,
        }
        store::save(root, &Focused { focused: s })
    } else if s.query.guarded_encoding() {
        // Older versions would decode new nested candidates implicitly.
        #[derive(Serialize)]
        struct Guarded<'a> {
            scoped_encoding: &'a Snapshot,
        }
        store::save(root, &Guarded { scoped_encoding: s })
    } else if !s.query.globs.is_empty() {
        // Older readers ignore unknown query fields. Use a distinct envelope
        // so they cannot silently recheck these IDs with a wider scope.
        #[derive(Serialize)]
        struct Filtered<'a> {
            filtered: &'a Snapshot,
        }
        store::save(root, &Filtered { filtered: s })
    } else if s.query.commit.is_some() {
        #[derive(Serialize)]
        struct Fixed<'a> {
            pinned: &'a Snapshot,
        }
        store::save(root, &Fixed { pinned: s })
    } else if s.query.regex || !s.query.also.is_empty() {
        #[derive(Serialize)]
        struct Extended<'a> {
            extended: &'a Snapshot,
        }
        store::save(root, &Extended { extended: s })
    } else {
        store::save(root, s)
    }
}

fn observed(root: &Path, s: &Snapshot, no_store: bool, verdict: &str) -> Result<Value, String> {
    let saved = (!no_store).then(|| save_snapshot(root, s)).transpose();
    observation(s, verdict, saved)
}

fn observation(
    s: &Snapshot,
    verdict: &str,
    saved: Result<Option<String>, String>,
) -> Result<Value, String> {
    let mut data = render(
        s,
        saved.as_ref().ok().and_then(|id| id.as_deref()),
        1,
        verdict,
    )?;
    if let Err(reason) = saved {
        store::unsaved(&mut data, reason);
    }
    Ok(data)
}

// Called only for validated replacement queries. A source can also be
// another rule's target. Count its source index once, including in swaps.
fn originals(counts: &[usize]) -> usize {
    counts.iter().step_by(2).sum()
}

fn expected_digest(file: &search::File) -> Result<&str, &str> {
    match &file.replacement {
        Some(Err(reason)) => Err(reason),
        _ if originals(&file.counts) == 0 => Ok(&file.sha256),
        Some(Ok(hash)) => Ok(hash),
        None => Err("replacement_digest_unavailable"),
    }
}

// Validate the baseline, never the user's edited copy. Removing a protected
// occurrence must be detected as a mismatch against the original projection.
fn planned_count(s: &Snapshot) -> Result<usize, (&str, &str)> {
    let mut n = originals(&s.counts);
    if s.query.simultaneous && s.counts.iter().step_by(2).any(|&n| n == 0) {
        return Err((".", "pair_without_matches"));
    }
    for (path, lines) in s.query.kept().map_err(|reason| (".", reason))? {
        let file = s
            .files
            .get(path)
            .ok_or((path, "keep_line_file_unavailable"))?;
        let count = originals(&file.counts);
        if count == 0 {
            return Err((path, "keep_line_without_match"));
        }
        expected_digest(file).map_err(|reason| (path, reason))?;
        let changed = file.planned.ok_or((path, "missing_line_projection"))?;
        let kept = count
            .checked_sub(changed)
            .filter(|&n| n >= lines.len())
            .ok_or((path, "incompatible_result"))?;
        n = n.checked_sub(kept).ok_or((path, "incompatible_result"))?;
    }
    Ok(n)
}

// Check the saved evidence before an edit, independently of whether the
// search itself was complete.
fn replacement_baseline(s: &Snapshot, saved: bool) -> Value {
    let planned = planned_count(s);
    let gap = if !saved {
        Some((".", "not_saved"))
    } else if let Some(issue) = s.issues.first() {
        Some((issue.path.as_str(), "baseline_gap"))
    } else if originals(&s.counts) == 0 {
        Some((".", "no_original_matches"))
    } else if let Err(reason) = planned {
        Some(reason)
    } else if planned == Ok(0) {
        Some((".", "no_planned_replacements"))
    } else {
        s.files.iter().find_map(|(path, file)| {
            expected_digest(file)
                .err()
                .map(|reason| (path.as_str(), reason))
        })
    };
    let index = if !saved {
        Some("not_saved")
    } else if s.boundary != Some(scope::Boundary::GitRoot) {
        Some("git_root_required")
    } else {
        s.index_sha256
            .is_none()
            .then_some("baseline_index_unavailable")
    };
    let mut data = json!({"exact_ready":gap.is_none(),"index_ready":index.is_none()});
    if gap.is_none() && selection::eligible(s) {
        data["keep_on_verify"] = json!(true);
    }
    if gap.is_none() && selection::eligible_hits(s) {
        data["keep_hit_on_verify"] = json!(true);
    }
    if s.query.simultaneous || !s.query.keep_lines.is_empty() {
        data["planned_replacements"] = json!(planned
            .ok()
            .filter(|_| !s.query.simultaneous || gap.is_none()));
    }
    if let Some((path, reason)) = gap {
        data["path"] = json!(path);
        data["reason"] = json!(reason);
        if reason == "pair_without_matches" {
            data["pair"] = json!(s.counts.iter().step_by(2).position(|&n| n == 0));
        }
        if let Some([line, column, previous_pair, pair]) =
            s.files.get(path).and_then(|file| file.conflict)
        {
            data["conflict"] = json!({
                "line":line,"column":column,"previous_pair":previous_pair,"pair":pair
            });
        }
    }
    if let Some(reason) = index {
        data["index_reason"] = json!(reason);
    }
    data
}

pub fn find(root: &Path, query: Query, no_store: bool) -> Result<Value, String> {
    let s = search::scan_for_storage(root, query, !no_store)?;
    search_result(root, &s, no_store, false)
}

fn search_result(
    root: &Path,
    s: &Snapshot,
    no_store: bool,
    numbered: bool,
) -> Result<Value, String> {
    let mut data = if numbered && !no_store && review::can_number(s) {
        let saved = if s.query.simultaneous {
            store::save(
                root,
                &review::NumberedPairs {
                    numbered_pairs_v1: s,
                },
            )
        } else {
            store::save(root, &review::Numbered { numbered_v1: s })
        };
        observation(s, "observed", saved.map(Some))?
    } else {
        observed(root, s, no_store, "observed")?
    };
    if s.query.simultaneous || s.query.replacement().is_some() {
        let mut base = replacement_baseline(s, data["id"].is_string());
        // A stopped search may be the last request. Compare staged entries
        // now without claiming complete coverage or rerunning the search.
        if !s.issues.is_empty() && base["index_ready"] == true {
            base["index_recheck"] = index_report(root, s);
        }
        data["baseline"] = base;
    }
    Ok(data)
}

pub fn show(root: &Path, id: &str, page: usize, history: bool) -> Result<Value, String> {
    let mut s = load(root, id, history)?;
    let incompatible = s.query.check_saved_encoding().err();
    if let Some(reason) = incompatible {
        s.issues.insert(0, Issue::new(".", reason));
    }
    let verdict = if incompatible.is_some() {
        "unknown"
    } else {
        "observed"
    };
    let mut data = render(&s, Some(id), page, verdict)?;
    if let Some(reason) = incompatible {
        data["hint_code"] = json!(reason);
        data["hint"] = json!("Historical page only. An old encoding rule may have missed files. Check the encoding paths and start a new search.");
    }
    let paths: BTreeSet<_> = data["hits"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|h| h["path"].as_str())
        .collect();
    let stale: Vec<_> = paths
        .into_iter()
        .filter(|&p| s.files.get(p).is_none_or(|f| !same(root, p, &f.sha256)))
        .collect();
    data["stale_paths"] = json!(stale);
    Ok(data)
}

fn baseline(root: &Path, id: &str, history: bool) -> Result<Snapshot, String> {
    let mut old = load(root, id, history)?;
    old.query.check_saved_encoding()?;
    // Recover the available evidence from older, auto-only observations.
    if old.query.encoding.is_empty()
        && old.query.encoding_paths.is_empty()
        && old.auto_utf16.is_empty()
    {
        old.auto_utf16.extend(
            old.hits
                .iter()
                .filter(|h| h.encoding.starts_with("utf-16"))
                .map(|h| h.path.clone()),
        );
    }
    Ok(old)
}

fn recheck(root: &Path, old: &Snapshot, no_store: bool) -> Result<(Snapshot, Vec<usize>), String> {
    let mut now = search::scan_for_storage(root, old.query.clone(), !no_store)?;
    let confirmed = if now.query.commit.is_some() {
        if now.unmatched_encoding() {
            vec![0; now.counts.len()]
        } else {
            now.counts.clone()
        }
    } else {
        check_current(root, &mut now, old).counts
    };
    Ok((now, confirmed))
}

fn decide(expect: Expect, confirmed: usize, complete: bool) -> &'static str {
    match (expect, confirmed > 0, complete) {
        (Expect::Absent, true, _) | (Expect::Present, false, true) => "failed",
        (Expect::Present, true, _) | (Expect::Absent, false, true) => "passed",
        _ => "unknown",
    }
}

fn compare_index(old: &Snapshot, now: &Snapshot) -> (&'static str, Option<&'static str>) {
    if now.boundary != Some(scope::Boundary::GitRoot) {
        return ("unknown", Some("git_root_required"));
    }
    compare_entries(old, || now.index_sha256.clone())
}

fn compare_entries(
    old: &Snapshot,
    observe: impl FnOnce() -> Option<String>,
) -> (&'static str, Option<&'static str>) {
    if old.boundary != Some(scope::Boundary::GitRoot) {
        return ("unknown", Some("git_root_required"));
    }
    let Some(original) = old
        .index_sha256
        .as_ref()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    else {
        return ("unknown", Some("baseline_index_unavailable"));
    };
    match observe() {
        None => ("unknown", Some("index_unverified")),
        Some(current) if *original != current => ("failed", Some("staged_entries_changed")),
        Some(_) => ("passed", None),
    }
}

fn index_report(root: &Path, old: &Snapshot) -> Value {
    let (verdict, reason) = compare_entries(old, || scope::stable_index(root));
    json!({"verdict": verdict, "reason": reason})
}

/// A stopped edit can still need a staging check. No query is rerun, so
/// never create a saved page or attach a claim about worktree coverage.
pub fn index_only(root: &Path, id: &str, history: bool) -> Result<Value, String> {
    let old = load(root, id, history)?;
    let entries = index_report(root, &old);
    Ok(json!({
        "schema_version": 1, "kind": "index_only", "baseline_id": id,
        "worktree_checked": false, "verdict": entries["verdict"],
        "index_entries": entries
    }))
}

// Budget the UTF-8 JSON array including escaping, brackets and commas.
// Stop at the first omitted example so that the list is always a prefix.
fn examples_within_budget(rows: impl Iterator<Item = Value>) -> Vec<Value> {
    let mut remaining = 4096 - 2;
    let mut result = Vec::new();
    for row in rows.take(20) {
        let bytes = row.to_string().len() + usize::from(!result.is_empty());
        if bytes > remaining {
            break;
        }
        result.push(row);
        remaining -= bytes;
    }
    result
}

// Only a byte-exact pass has a fully verified path set. The old term can
// still occur inside NEW or across a substitution boundary. Use the new
// scan for locations, not the original keep-line instructions.
fn edit_summary(now: &Snapshot, changed: &[&str], protected: usize) -> Value {
    let paths = examples_within_budget(changed.iter().map(|path| json!(path)));
    let old_count = originals(&now.counts);
    let locations = examples_within_budget(
        now.hits
            .iter()
            .filter(|h| h.hit.pattern.is_multiple_of(2))
            .map(|h| {
                let mut location = json!({"path":h.path, "line":h.hit.line, "column":h.hit.column});
                if now.query.simultaneous {
                    location["pattern"] = json!(h.hit.pattern);
                }
                location
            }),
    );
    json!({
        "changed_path_count":changed.len(),
        "changed_paths_truncated":paths.len() < changed.len(),
        "changed_paths":paths,
        "protected_occurrences":protected,
        "old_count":old_count,
        "old_locations_truncated":locations.len() < old_count,
        "old_locations":locations,
    })
}

#[test]
fn example_limit_counts_json_escaping_and_separators() {
    let rows = [json!("a"), json!("\\".repeat(2044)), json!("b")];
    let kept = examples_within_budget(rows.into_iter());
    assert_eq!(kept.len(), 2);
    assert_eq!(serde_json::to_vec(&kept).unwrap().len(), 4096);
    assert!(examples_within_budget([json!("文".repeat(1400)), json!("a")].into_iter()).is_empty());
}

/// Compare the raw-byte outcome for every selected file, even those without
/// an OLD hit. A confirmed mismatch is decisive alongside a separate gap.
pub fn exact_replacement(
    root: &Path,
    id: &str,
    no_store: bool,
    history: bool,
    same_index: bool,
) -> Result<Value, String> {
    exact_with_lines(root, id, no_store, history, same_index, &[])
}

/// A line choice here applies only to this assertion. Keep both the original
/// search and the newly saved observation free of retroactive query changes.
pub fn exact_with_lines(
    root: &Path,
    id: &str,
    no_store: bool,
    history: bool,
    same_index: bool,
    keep_lines: &[String],
) -> Result<Value, String> {
    exact_with_hits(root, id, no_store, history, same_index, keep_lines, &[])
}

pub fn exact_with_hits(
    root: &Path,
    id: &str,
    no_store: bool,
    history: bool,
    same_index: bool,
    lines: &[String],
    hits: &[String],
) -> Result<Value, String> {
    let check = if same_index {
        EditCheck::BytesAndIndex
    } else {
        EditCheck::Bytes
    };
    check_edit(
        root,
        id,
        no_store,
        history,
        check,
        Exceptions { lines, hits },
        None,
    )
}

/// Require both checks and an addressable, exhaustive list of OLD locations.
pub fn edit_receipt(root: &Path, id: &str, keep_lines: &[String]) -> Result<Value, String> {
    edit_receipt_with_hits(root, id, keep_lines, &[])
}

pub fn edit_receipt_with_hits(
    root: &Path,
    id: &str,
    lines: &[String],
    hits: &[String],
) -> Result<Value, String> {
    check_edit(
        root,
        id,
        false,
        true,
        EditCheck::Receipt(scope::Access::Shared),
        Exceptions { lines, hits },
        None,
    )
}

/// Receipt for the separate writer in a quiet checkout. Windows may
/// briefly prevent parent directory renames during each complete pass.
pub fn writer_receipt(root: &Path, id: &str, keep_lines: &[String]) -> Result<Value, String> {
    writer_receipt_with_read(root, id, keep_lines, None)
}

/// Optionally include complete text from the same verified observation.
/// A failed byte, index, coverage or storage check never releases that text.
pub fn writer_receipt_with_read(
    root: &Path,
    id: &str,
    keep_lines: &[String],
    written: Option<crate::read::Written>,
) -> Result<Value, String> {
    writer_receipt_with_hits(root, id, keep_lines, &[], written)
}

pub fn writer_receipt_with_hits(
    root: &Path,
    id: &str,
    lines: &[String],
    hits: &[String],
    written: Option<crate::read::Written>,
) -> Result<Value, String> {
    check_edit(
        root,
        id,
        false,
        true,
        EditCheck::Receipt(scope::Access::Writer),
        Exceptions { lines, hits },
        written,
    )
}

/// MCP must reject CLI-only history IDs before interpreting their queries.
pub fn workspace_receipt(root: &Path, id: &str, keep_lines: &[String]) -> Result<Value, String> {
    workspace_receipt_with_hits(root, id, keep_lines, &[])
}

pub fn workspace_receipt_with_hits(
    root: &Path,
    id: &str,
    lines: &[String],
    hits: &[String],
) -> Result<Value, String> {
    check_edit(
        root,
        id,
        false,
        false,
        EditCheck::Receipt(scope::Access::Shared),
        Exceptions { lines, hits },
        None,
    )
}

#[derive(PartialEq)]
enum EditCheck {
    Bytes,
    BytesAndIndex,
    Receipt(scope::Access),
}

fn check_edit(
    root: &Path,
    id: &str,
    no_store: bool,
    history: bool,
    check: EditCheck,
    exceptions: Exceptions<'_>,
    mut written: Option<crate::read::Written>,
) -> Result<Value, String> {
    let old = baseline(root, id, history)?;
    if !old.query.simultaneous && old.query.replacement().is_none() {
        return Err("replacement_requires_two_distinct_working_tree_literals".into());
    }
    let size = 1 + old.query.also.len();
    if old.counts.len() != size || old.files.values().any(|f| f.counts.len() != size) {
        return Err("incompatible_result".into());
    }
    let original_occurrences = originals(&old.counts);
    let selection = Selection::select(&old, exceptions)?;
    let keep_lines = exceptions.lines;
    let mut extra = search::ReceiptGroups::new();
    let access = match check {
        EditCheck::Receipt(access) => access,
        _ => scope::Access::Shared,
    };
    let mut now = if matches!(check, EditCheck::Receipt(_)) {
        search::scan_for_receipt(
            root,
            old.query.clone(),
            &mut extra,
            written.as_mut(),
            access,
        )?
    } else {
        search::scan_for_storage(root, old.query.clone(), !no_store)?
    };
    let confirmed = check_selected(root, &mut now, Some(&old), Some(&selection), access);
    let mut mismatches: Vec<(&str, &str)> = Vec::new();
    let mut unavailable: Vec<(&str, &str)> = Vec::new();
    let mut checked_files = 0;
    let mut verified_replacements = 0;
    let mut changed = Vec::new();
    let previous_gaps = old
        .issues
        .iter()
        .map(|i| i.path.as_str())
        .collect::<BTreeSet<_>>();
    for issue in &old.issues {
        unavailable.push((&issue.path, "baseline_gap"));
    }
    let planned = planned_count(&old).and_then(|n| {
        n.checked_sub(selection.protected)
            .ok_or((".", "incompatible_result"))
    });
    if original_occurrences == 0 {
        unavailable.push((".", "no_original_matches"));
    } else if let Err((path, reason)) = planned {
        // File-level projection errors are also checked in the loop below.
        if !old
            .files
            .get(path)
            .is_some_and(|file| expected_digest(file).is_err())
        {
            unavailable.push((path, reason));
        }
    } else if planned == Ok(0) {
        unavailable.push((".", "no_planned_replacements"));
    }
    let reliable_baseline = !old.unmatched_encoding();
    for path in confirmed.paths.iter().filter(|_| reliable_baseline) {
        if previous_gaps.contains(path.as_str()) {
            continue;
        }
        let Some(before) = old.files.get(path) else {
            if old.issues.is_empty() {
                mismatches.push((path, "unexpected_file"));
            } else {
                unavailable.push((path, "no_baseline_file"));
            }
            continue;
        };
        let expected = match expected_digest(before) {
            Ok(hash) => hash,
            Err(reason) => {
                unavailable.push((path, reason));
                continue;
            }
        };
        checked_files += 1;
        let current = &now.files[path].sha256;
        let chosen = selection.changed_count(path);
        let matches = if chosen.is_some() {
            confirmed.verified_selections.contains(path)
        } else {
            current == expected
        };
        if matches {
            verified_replacements += chosen
                .or(before.planned)
                .unwrap_or_else(|| originals(&before.counts));
            if *current != before.sha256 {
                changed.push(path.as_str());
            }
        } else {
            mismatches.push((path, "unexpected_bytes"));
        }
    }
    let complete =
        unavailable.is_empty() && now.issues.is_empty() && checked_files == old.files.len();
    let verdict = if !mismatches.is_empty() {
        "failed"
    } else if !complete || planned != Ok(verified_replacements) {
        "unknown"
    } else {
        "passed"
    };
    let mut data = observed(root, &now, no_store, verdict)?;
    data["baseline_id"] = json!(id);
    let examples = |rows: &[(&str, &str)]| {
        rows.iter()
            .take(20)
            .map(|&(path, reason)| {
                let mut item = json!({"path":path,"reason":reason});
                if reason == "unexpected_bytes" {
                    if let Some(direction) = confirmed.endings.get(path) {
                        item["matches_after_eol_conversion"] = json!(direction);
                    }
                }
                item
            })
            .collect::<Vec<_>>()
    };
    data["replacement"] = json!({
        "complete":complete, "confirmed_counts":confirmed.counts,
        "original_occurrences":original_occurrences, "verified_replacements":verified_replacements,
        "checked_files":checked_files, "baseline_files_read":old.files.len(),
        "mismatch_count":mismatches.len(), "mismatches":examples(&mismatches),
        "unavailable_count":unavailable.len(), "unavailable":examples(&unavailable),
    });
    if old.query.simultaneous
        || !old.query.keep_lines.is_empty()
        || !keep_lines.is_empty()
        || !exceptions.hits.is_empty()
    {
        data["replacement"]["planned_replacements"] = json!(planned
            .ok()
            .filter(|_| !old.query.simultaneous || unavailable.is_empty()));
    }
    if !keep_lines.is_empty() {
        data["keep_line_count"] = json!(keep_lines.len());
        data["replacement"]["keep_line_source"] = json!("verify");
    }
    if !exceptions.hits.is_empty() {
        data["keep_hit_count"] = json!(exceptions.hits.len());
        data["replacement"]["keep_hit_source"] = json!("verify");
    }
    if verdict == "passed" {
        data["edit_summary"] =
            edit_summary(&now, &changed, original_occurrences - verified_replacements);
    }
    if check != EditCheck::Bytes {
        let (index, reason) = compare_index(&old, &now);
        data["index_entries"] = json!({"verdict":index, "reason":reason});
        data["replacement"]["verdict"] = json!(verdict);
        data["verdict"] = json!(combine(verdict, index));
    }
    if matches!(check, EditCheck::Receipt(_)) && data["verdict"] == "passed" {
        add_receipt(&mut data, &now, &changed, extra);
        if let Some(text) = written.filter(|_| data.get("receipt").is_some()) {
            let id = data["id"].as_str().ok_or("receipt_not_saved")?;
            let readback = text.finish(&changed, id)?;
            data["readback"] = readback;
        }
    }
    Ok(data)
}

// Locations refer to the freshly verified bytes, including OLD inside NEW or
// across replacement boundaries. Text excerpts can be clipped independently
// of their exact coordinates. A missing OLD position invalidates the list.
fn add_receipt(
    data: &mut Value,
    now: &Snapshot,
    changed: &[&str],
    mut extra: search::ReceiptGroups,
) {
    let mut groups = BTreeMap::<(&str, usize), Vec<[usize; 2]>>::new();
    for entry in &now.hits {
        if entry.hit.pattern.is_multiple_of(2) {
            groups
                .entry((&entry.path, entry.hit.pattern))
                .or_default()
                .push([entry.hit.line, entry.hit.column]);
        }
    }
    for ((path, pattern), positions) in &mut extra {
        let saved = groups.entry((path, *pattern)).or_default();
        if positions.starts_with(saved) {
            *saved = std::mem::take(positions);
        }
    }
    if !data["id"].is_string()
        || groups.values().map(Vec::len).sum::<usize>() != originals(&now.counts)
    {
        // Keep both independent verdicts and the bounded edit summary.
        data["verdict"] = json!("unknown");
        data["reason"] = if !data["id"].is_string() {
            json!("receipt_not_saved")
        } else {
            json!("receipt_incomplete_locations")
        };
        return;
    }
    let remaining: Vec<_> = groups
        .into_iter()
        .map(|((path, pattern), positions)| {
            let mut group = json!({"path":path, "positions":positions});
            if now.query.simultaneous {
                group["pattern"] = json!(pattern);
            }
            group
        })
        .collect();
    data["receipt"] = json!({"changed": changed, "remaining": remaining});
}

fn combine(a: &str, b: &str) -> &'static str {
    match (a, b) {
        ("failed", _) | (_, "failed") => "failed",
        ("passed", "passed") => "passed",
        _ => "unknown",
    }
}

/// Check all conditions against one observation interval. Even a failed
/// condition does not short-circuit the remaining evidence.
pub fn verify_all(
    root: &Path,
    id: &str,
    expectations: &[Expect],
    no_store: bool,
    history: bool,
) -> Result<Value, String> {
    let old = baseline(root, id, history)?;
    let size = 1 + old.query.also.len();
    if size < 2 || expectations.len() != size {
        return Err("expected_one_condition_per_pattern".into());
    }
    if old.files.values().any(|file| file.counts.len() != size) {
        return Err("incompatible_result".into());
    }
    let (now, confirmed) = recheck(root, &old, no_store)?;
    let mut overall = "passed";
    let mut checks = Vec::with_capacity(size);
    let deltas = pattern_deltas(&old, &now);
    for (n, (&expect, delta)) in expectations.iter().zip(deltas).enumerate() {
        let verdict = decide(expect, confirmed[n], now.issues.is_empty());
        overall = combine(overall, verdict);
        checks.push(json!({"pattern":n,"expect":expect,"confirmed":confirmed[n],
            "verdict":verdict,"delta":delta}));
    }
    let mut data = observed(root, &now, no_store, overall)?;
    data["checks"] = json!(checks);
    data["baseline_id"] = json!(id);
    Ok(data)
}

pub fn verify(
    root: &Path,
    id: &str,
    expect: Expect,
    no_store: bool,
    pattern: Option<usize>,
    history: bool,
) -> Result<Value, String> {
    let mut old = baseline(root, id, history)?;
    if !old.query.also.is_empty() || pattern.is_some() {
        let n = pattern.ok_or("choose_pattern_index")?;
        if n > old.query.also.len() {
            return Err("invalid_pattern_index".into());
        }
        if n > 0 {
            old.query.query = old.query.also[n - 1].clone();
        }
        old.query.also.clear();
        old.query.simultaneous = false;
        old.query.source_hits_only = false;
        // A single-condition recheck searches only the requested term.
        old.query.hit_pattern = None;
        old.query.keep_lines.clear();
        for file in old.files.values_mut() {
            if !file.counts.is_empty() {
                file.count = *file.counts.get(n).ok_or("incompatible_result")?;
            }
        }
    }
    let (now, counts) = recheck(root, &old, no_store)?;
    let confirmed = counts[0];
    let verdict = decide(expect, confirmed, now.issues.is_empty());
    let mut data = observed(root, &now, no_store, verdict)?;
    data["expect"] = json!(expect);
    data["baseline_pattern"] = json!(pattern.unwrap_or(0));
    data["baseline_id"] = json!(id);
    data["confirmed"] = json!(confirmed);
    data["delta"] = delta(&old, &now);
    Ok(data)
}

pub fn exit(data: &Value) -> u8 {
    match data["verdict"].as_str() {
        Some("passed") => 0,
        Some("failed") => 1,
        Some("observed") if data["complete"] == true => 0,
        _ => 2,
    }
}
