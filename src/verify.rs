//! A verification performs a fresh scan. Showing a page never changes the observation.
use crate::{
    scope::{self, Issue},
    search::{self, Query, Snapshot, MAX_FILE},
    store,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Copy, clap::ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Expect {
    Absent,
    Present,
}

fn issue(s: &mut Snapshot, path: &str, reason: &str) {
    if !s.issues.iter().any(|i| i.path == path) {
        s.issues.push(Issue {
            path: path.into(),
            reason: reason.into(),
        });
    }
}

fn same(root: &Path, path: &str, digest: &str) -> bool {
    scope::read_file(root, path, MAX_FILE).is_ok_and(|bytes| search::hash(&bytes) == digest)
}

fn check_current(root: &Path, s: &mut Snapshot, old: &Snapshot) -> usize {
    for (path, file) in &s.files {
        if !same(root, path, &file.sha256) {
            s.issues.push(Issue {
                path: path.clone(),
                reason: "changed_during_verify".into(),
            });
        }
    }
    let confirmed = match scope::enumerate(root, s.query.scope, &s.query.paths) {
        Ok(listing) => {
            for i in listing.issues {
                issue(s, &i.path, &i.reason)
            }
            let last: BTreeSet<_> = listing.files.into_iter().collect();
            for path in &last {
                if !s.files.contains_key(path) {
                    issue(s, path, "scope_changed_during_verify");
                }
            }
            let lost: Vec<_> = s
                .files
                .keys()
                .filter(|p| !last.contains(*p))
                .cloned()
                .collect();
            for path in lost {
                issue(s, &path, "scope_changed_during_verify");
            }
            // Only content still in the final listing is a confirmed witness.
            let gaps: BTreeSet<_> = s.issues.iter().map(|i| &i.path).collect();
            s.files
                .iter()
                .filter(|(p, _)| last.contains(*p) && !gaps.contains(*p))
                .map(|(_, f)| f.count)
                .sum()
        }
        Err(reason) => {
            issue(s, ".", &reason);
            0
        }
    };
    for path in old.files.keys().chain(old.issues.iter().map(|i| &i.path)) {
        if path != "." && !s.files.contains_key(path) {
            issue(s, path, "scope_shrank");
        }
    }
    s.ended_ms = search::timestamp();
    confirmed
}

fn delta(old: &Snapshot, new: &Snapshot) -> Value {
    let mut changes = Vec::new();
    let (mut removed, mut remaining, mut added, mut changed_paths) = (0, 0, 0, 0);
    let gaps: BTreeSet<_> = new.issues.iter().map(|i| &i.path).collect();
    for (path, file) in &new.files {
        if gaps.contains(path) {
            continue;
        }
        let prior = old.files.get(path);
        let before = prior.map_or(0, |f| f.count);
        let after = file.count;
        remaining += before.min(after);
        added += after.saturating_sub(before);
        removed += before.saturating_sub(after);
        if prior.is_none_or(|f| f.sha256 != file.sha256) {
            changed_paths += 1;
            if changes.len() < 50 {
                changes.push(json!({"path":path,"before":prior.map(|f|f.count),"after":after}));
            }
        }
    }
    json!({"removed":removed,"remaining":remaining,"added":added,
        "changed_paths":changed_paths,"changes":changes,"changes_truncated":changed_paths>changes.len()})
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
    Ok(json!({
        "schema_version":1,"query":s.query,"id":id,"page":page,
        "hits":&s.hits[start..end],"total":s.total,"retained":s.hits.len(),
        "capture_complete":s.total==s.hits.len(),"has_more":end<s.hits.len(),
        "complete":s.issues.is_empty(),"files_read":s.files.len(),
        "issues":&s.issues[..s.issues.len().min(100)],"issue_count":s.issues.len(),
        "issues_truncated":s.issues.len()>100,"verdict":verdict,
        "started_ms":s.started_ms,"ended_ms":s.ended_ms
    }))
}

fn observed(root: &Path, s: &Snapshot, no_store: bool, verdict: &str) -> Result<Value, String> {
    let saved = if no_store {
        Ok(None)
    } else {
        store::save(root, s).map(Some)
    };
    let mut data = render(
        s,
        saved.as_ref().ok().and_then(|id| id.as_deref()),
        1,
        verdict,
    )?;
    if let Err(reason) = saved {
        data["storage_error"] = json!(reason);
    }
    Ok(data)
}

pub fn find(root: &Path, query: Query, no_store: bool) -> Result<Value, String> {
    observed(root, &search::scan(root, query)?, no_store, "observed")
}

pub fn show(root: &Path, id: &str, page: usize) -> Result<Value, String> {
    let s: Snapshot = store::load(root, id)?;
    let mut data = render(&s, Some(id), page, "observed")?;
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

pub fn verify(root: &Path, id: &str, expect: Expect, no_store: bool) -> Result<Value, String> {
    let old: Snapshot = store::load(root, id)?;
    let mut now = search::scan(root, old.query.clone())?;
    let confirmed = check_current(root, &mut now, &old);
    let verdict = match (expect, confirmed > 0, now.issues.is_empty()) {
        (Expect::Absent, true, _) | (Expect::Present, false, true) => "failed",
        (Expect::Present, true, _) | (Expect::Absent, false, true) => "passed",
        _ => "unknown",
    };
    let mut data = observed(root, &now, no_store, verdict)?;
    data["expect"] = json!(expect);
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
