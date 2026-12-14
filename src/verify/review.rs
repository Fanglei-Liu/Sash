//! A complete, read-only projection of the original OLD hits. Saved pages
//! keep their ordinary shape and remain usable for plan, show and verify.
use super::{scope, search_result, Query, Snapshot};
use crate::text::Hit;
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

pub fn find_review(root: &Path, mut query: Query) -> Result<Value, String> {
    if query.replacement().is_none() {
        return Err("replacement_requires_two_distinct_working_tree_literals".into());
    }
    if query.scope == scope::Scope::Directory {
        return Err("git_root_required".into());
    }
    if !query.keep_lines.is_empty() || query.hit_pattern.is_some_and(|p| p != 0) {
        return Err("review_requires_old_hits_before_line_selection".into());
    }
    query.hit_pattern = Some(0);
    let (s, mut data) = search_result(root, query, false)?;
    data["kind"] = json!("search_review");
    if let Some(reason) = refusal(&s, &data) {
        // Keep counts, the diagnostic first page, and any saved ID. A
        // complete scan can still be insufficient to review every line.
        data["verdict"] = json!("unknown");
        data["reason"] = json!(reason);
        return Ok(data);
    }
    let object = data.as_object_mut().expect("search result object");
    for field in ["page", "has_more", "hits"] {
        object.remove(field);
    }
    let mut groups = BTreeMap::new();
    for entry in &s.hits {
        groups
            .entry((&entry.path, &entry.encoding))
            .or_insert_with(Vec::new)
            .push(&entry.hit);
    }
    let files: Vec<_> = groups
        .into_iter()
        .map(|((path, encoding), hits)| file_review(path, encoding, &hits))
        .collect();
    data["review"] = json!({"files": files});
    Ok(data)
}

fn refusal(s: &Snapshot, data: &Value) -> Option<&'static str> {
    if !s.issues.is_empty() {
        Some("review_incomplete_search")
    } else if !data["id"].is_string() {
        Some("review_not_saved")
    } else if data["baseline"]["index_ready"] != true {
        Some("review_index_unavailable")
    } else if data["hit_capture_complete"] != true {
        Some("review_incomplete_capture")
    } else if s.hits.iter().any(|e| e.hit.clipped) {
        Some("review_clipped_line")
    } else if s.counts[0] != 0 && data["baseline"]["exact_ready"] != true {
        Some("review_baseline_unavailable")
    } else {
        None
    }
}

fn file_review(path: &str, encoding: &str, hits: &[&Hit]) -> Value {
    // A line may recur across pages or in overlapping context windows.
    // Only the matched rows carry selectable OLD columns.
    let mut rows = BTreeMap::new();
    let mut nearby = BTreeMap::new();
    for h in hits {
        let (columns, _) = rows.entry(h.line).or_insert_with(|| {
            for (index, text) in h.before.iter().enumerate() {
                nearby.insert(h.line - h.before.len() + index, text);
            }
            for (index, text) in h.after.iter().enumerate() {
                nearby.insert(h.line + 1 + index, text);
            }
            (Vec::new(), &h.text)
        });
        columns.push(h.column);
    }
    for line in rows.keys() {
        nearby.remove(line);
    }
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(line, (columns, text))| (line, columns, text))
        .collect();
    let mut file = json!({"path": path, "encoding": encoding, "count": hits.len(), "rows": rows});
    if !nearby.is_empty() {
        file["nearby"] = json!(nearby.into_iter().collect::<Vec<_>>());
    }
    file
}
