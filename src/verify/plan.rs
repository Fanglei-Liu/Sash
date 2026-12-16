//! A plan describes candidate bytes only. It neither mutates the checkout
//! nor reserves it against a concurrent change after the final observation.
use super::selection::Exceptions;
use super::{
    baseline, check_selected, compare_index, expected_digest, planned_count, save_snapshot, scope,
    search, Query, Selection, Snapshot,
};
use crate::text;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::Path,
};

const MAX_EDITS: usize = 65_536;
const MAX_TARGETS: usize = 1_024;
const MAX_FILES_JSON: usize = 2 * 1024 * 1024;

fn refused(id: Option<&str>, verdict: &str, path: &str, reason: &str) -> Value {
    json!({
        "schema_version":1,"kind":"replacement_plan","baseline_id":id,
        "complete":false,"verdict":verdict,"path":path,"reason":reason
    })
}

struct Changes {
    encoding: String,
    ranges: Vec<[usize; 2]>,
}

/// Reconstruct the exact edits from fresh file contents. A complete search
/// may have only a fraction of the occurrences in its display cache.
pub fn replacement_plan(root: &Path, id: &str, keep_lines: &[String]) -> Result<Value, String> {
    replacement_plan_with_hits(root, id, keep_lines, &[])
}

pub fn replacement_plan_with_hits(
    root: &Path,
    id: &str,
    lines: &[String],
    hits: &[String],
) -> Result<Value, String> {
    let old = baseline(root, id, true)?;
    replay(
        root,
        id,
        &old,
        Exceptions { lines, hits },
        false,
        scope::Access::Shared,
    )
}

/// Replay for the separate writer in a quiet checkout. The CLI uses
/// replacement_plan so that read-only plans do not hold directories.
pub fn writer_plan(root: &Path, id: &str, keep_lines: &[String]) -> Result<Value, String> {
    writer_plan_with_files(root, id, keep_lines, &[]).map(|(plan, _)| plan)
}

/// Plan and expand file exceptions against the same saved review. The writer
/// must use the returned list of lines again for its independent receipt.
pub fn writer_plan_with_files(
    root: &Path,
    id: &str,
    keep_lines: &[String],
    keep_files: &[String],
) -> Result<(Value, Vec<String>), String> {
    writer_plan_with_hits(root, id, keep_lines, keep_files, &[])
}

/// The receipt uses the expanded lines and the same original columns.
pub fn writer_plan_with_hits(
    root: &Path,
    id: &str,
    keep_lines: &[String],
    keep_files: &[String],
    hits: &[String],
) -> Result<(Value, Vec<String>), String> {
    let old = baseline(root, id, true)?;
    let lines = super::selection::expand_files(&old, keep_lines, keep_files)?;
    let plan = replay(
        root,
        id,
        &old,
        Exceptions {
            lines: &lines,
            hits,
        },
        false,
        scope::Access::Writer,
    )?;
    Ok((plan, lines))
}

/// Explicit path selection and the independent plan to check against it.
/// The caller must match the proposed targets, literals, scope and count.
pub struct NumberedPlan<T = Value> {
    pub write: Vec<String>,
    pub keep_lines: Vec<String>,
    pub plan: T,
}

/// Expand file numbers against the saved review only. Never number the
/// current directory or the smaller set of files left after exceptions.
/// Used by the Windows writer in a quiet checkout. Like writer_plan,
/// this may briefly prevent directory renames during verification.
pub fn numbered_plan(
    root: &Path,
    id: &str,
    files: &[usize],
    keep: &[(usize, usize)],
) -> Result<NumberedPlan, String> {
    let record: super::review::Numbered<Snapshot> = crate::store::load(root, id)?;
    let old = record.checked()?;
    let (write, keep_lines) = resolve_numbers(&old, files, keep)?;
    let plan = replay(
        root,
        id,
        &old,
        Exceptions {
            lines: &keep_lines,
            hits: &[],
        },
        true,
        scope::Access::Writer,
    )?;
    Ok(NumberedPlan {
        write,
        keep_lines,
        plan,
    })
}

pub(super) fn resolve_numbers(
    old: &Snapshot,
    files: &[usize],
    keep: &[(usize, usize)],
) -> Result<(Vec<String>, Vec<String>), String> {
    if !(1..=64).contains(&files.len())
        || keep.len() > 128
        || files.iter().collect::<BTreeSet<_>>().len() != files.len()
        || keep.iter().collect::<BTreeSet<_>>().len() != keep.len()
    {
        return Err("invalid_selection".into());
    }
    let paths: Vec<_> = super::review::groups(old)
        .into_keys()
        .map(|(path, _)| path)
        .collect();
    let path = |n: usize| {
        n.checked_sub(1)
            .and_then(|i| paths.get(i))
            .copied()
            .ok_or("invalid_file_number")
    };
    let write = files
        .iter()
        .map(|&n| path(n).map(str::to_owned))
        .collect::<Result<_, _>>()?;
    let mut keep_lines = Vec::with_capacity(keep.len());
    for &(n, line) in keep {
        keep_lines.push(format!("{}:{line}", path(n)?));
    }
    Ok((write, keep_lines))
}

fn replay(
    root: &Path,
    id: &str,
    old: &Snapshot,
    exceptions: Exceptions<'_>,
    numbered: bool,
    access: scope::Access,
) -> Result<Value, String> {
    if old.query.replacement().is_none() {
        return Err("replacement_requires_two_distinct_working_tree_literals".into());
    }
    if old.counts.len() != 2 || old.files.values().any(|f| f.counts.len() != 2) {
        return Err("incompatible_result".into());
    }
    if old.boundary != Some(scope::Boundary::GitRoot) {
        return Err("git_root_required".into());
    }
    if let Some(issue) = old.issues.first() {
        return Ok(refused(Some(id), "unknown", &issue.path, "baseline_gap"));
    }
    let selection = Selection::select(old, exceptions)?;
    let mut query = old.query.clone();
    query.keep_lines.extend_from_slice(exceptions.lines);
    generate(
        root,
        query,
        Some((id, old)),
        selection,
        exceptions,
        numbered,
        access,
    )
}

/// Keep an ordinary saved query for show/verify, without requiring an
/// intermediate CLI call to fetch hashes, byte ranges or the next page.
pub fn find_plan(root: &Path, query: Query) -> Result<Value, String> {
    if query.replacement().is_none() {
        return Err("replacement_requires_two_distinct_working_tree_literals".into());
    }
    generate(
        root,
        query,
        None,
        Selection::default(),
        Exceptions::default(),
        false,
        scope::Access::Shared,
    )
}

fn generate(
    root: &Path,
    query: Query,
    prior: Option<(&str, &Snapshot)>,
    selection: Selection<'_>,
    exceptions: Exceptions<'_>,
    numbered: bool,
    access: scope::Access,
) -> Result<Value, String> {
    if query.scope == scope::Scope::Directory {
        return Err("git_root_required".into());
    }
    let id = prior.map(|(id, _)| id);
    let unknown = |path: &str, reason: &str| Ok(refused(id, "unknown", path, reason));
    let failed = |path: &str, reason: &str| Ok(refused(id, "failed", path, reason));
    let mut edits = BTreeMap::<String, Changes>::new();
    let mut remaining = MAX_EDITS;
    let check_hits = numbered || !exceptions.lines.is_empty() || !exceptions.hits.is_empty();
    let mut now = search::scan_projected(
        root,
        query,
        prior.is_none() || check_hits,
        access,
        &selection.kept_hits,
        &mut |path, encoding, range| {
            remaining = remaining.checked_sub(1).ok_or("plan_budget")?;
            if let Some(changes) = edits.get_mut(path) {
                changes.ranges.push(range);
            } else {
                if edits.len() >= MAX_TARGETS {
                    return Err("plan_budget");
                }
                edits.insert(
                    path.into(),
                    Changes {
                        encoding: encoding.into(),
                        ranges: vec![range],
                    },
                );
            }
            Ok(())
        },
    )?;
    if now.boundary != Some(scope::Boundary::GitRoot) {
        return Err("git_root_required".into());
    }
    let confirmed = check_selected(root, &mut now, prior.map(|(_, s)| s), None, access);
    if let Some(issue) = now.issues.first() {
        let mut blocked = refused(id, "unknown", &issue.path, &issue.reason);
        blocked["issue_count"] = json!(now.issues.len());
        return Ok(blocked);
    }
    let old = prior.map_or(&now, |(_, s)| s);
    let new = now.query.replacement().ok_or("incompatible_result")?;
    if let (verdict, Some(reason)) = compare_index(old, &now) {
        return Ok(refused(id, verdict, ".", reason));
    }
    if old.counts[0] == 0 {
        return unknown(".", "no_original_matches");
    }
    let planned = match planned_count(old) {
        Ok(n) => n
            .checked_sub(selection.protected)
            .ok_or("incompatible_result")?,
        Err((path, reason)) => return unknown(path, reason),
    };
    if planned == 0 {
        return unknown(".", "no_planned_replacements");
    }
    if planned > MAX_EDITS {
        return unknown(".", "plan_budget");
    }
    // Include unmodified files and files whose every occurrence is protected.
    // check_selected detects a shrinking scope and an unstable final inventory.
    for (path, file) in &now.files {
        let Some(before) = old.files.get(path) else {
            return failed(path, "unexpected_file");
        };
        if before.sha256 != file.sha256 {
            return failed(path, "changed_since_search");
        }
        if before.counts != file.counts {
            return unknown(path, "incompatible_result");
        }
        let original_projection = match expected_digest(before) {
            Ok(hash) => hash,
            Err(reason) => return unknown(path, reason),
        };
        let after = match expected_digest(file) {
            Ok(after) => after,
            Err(reason) => return unknown(path, reason),
        };
        let count = file.planned.unwrap_or(file.counts[0]);
        let selected = selection.changed_count(path);
        if selected.is_some()
            && old.query.hit_pattern == Some(0)
            && before.gbk_old_roundtrips
            && !file.gbk_old_roundtrips
        {
            return unknown(path, "incompatible_projection");
        }
        if selected.unwrap_or(before.planned.unwrap_or(before.counts[0])) != count
            || edits.get(path).map_or(0, |e| e.ranges.len()) != count
            || (selected.is_none() && original_projection != after)
        {
            return unknown(path, "incompatible_projection");
        }
    }
    // Numbered approvals and verify-time exceptions both depend on saved hits.
    if confirmed.paths.len() != old.files.len()
        || now.counts != old.counts
        || MAX_EDITS - remaining != planned
        || (check_hits && now.hits != old.hits)
    {
        return unknown(".", "incompatible_result");
    }

    let mut files = Vec::with_capacity(edits.len());
    let mut bytes = 2;
    for (path, change) in edits {
        let file = &now.files[&path];
        let replacement =
            text::literal_bytes(&change.encoding, new).ok_or("replacement_unencodable")?;
        let mut hex = String::with_capacity(2 * replacement.len());
        for byte in replacement.as_ref() {
            write!(hex, "{byte:02x}").unwrap();
        }
        let item = json!({
            "path":path,"encoding":change.encoding, "ranges":change.ranges,
            "replacement_hex":hex, "before_sha256":file.sha256,
            "after_sha256":expected_digest(file)?
        });
        bytes += usize::from(!files.is_empty())
            + serde_json::to_vec(&item).map_err(|e| e.to_string())?.len();
        if bytes > MAX_FILES_JSON {
            return unknown(".", "plan_budget");
        }
        files.push(item);
    }
    // Do not issue a plan without a durable baseline for the host's final
    // exact check. Never create or replace an ID on the saved-search path.
    let baseline_id = match id {
        Some(saved) => saved.to_owned(),
        None => match save_snapshot(root, &now) {
            Ok(saved) => saved,
            Err(reason) => {
                let mut blocked = refused(None, "unknown", ".", "not_saved");
                crate::store::unsaved(&mut blocked, reason);
                return Ok(blocked);
            }
        },
    };
    let mut plan = json!({
        "schema_version":1,"kind":"replacement_plan","baseline_id":baseline_id,
        "supports_receipt":true,
        "complete":true,"verdict":"observed","boundary":now.boundary,"scope":now.query.scope,
        "started_ms":now.started_ms,"ended_ms":now.ended_ms,
        "index_entries":{"verdict":"passed"},"old":old.query.query,"new":new,
        "counts":now.counts,"planned_replacements":planned,
        "protected_occurrences":old.counts[0]-planned,"verify_keep_lines":exceptions.lines,
        "files_checked":now.files.len(),"files":files
    });
    if !exceptions.hits.is_empty() {
        plan["verify_keep_hits"] = json!(exceptions.hits);
    }
    Ok(plan)
}
