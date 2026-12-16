//! Bind a saved verification to the approved edit before exposing its receipt.
use super::{valid_id, Args};
use sash_agent::verify;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

// Keep failed checks useful without returning excerpts, queries or an unchecked receipt.
pub(super) fn summary(doc: &Value) -> Value {
    let mut result = json!({"cli_exit":verify::exit(doc)});
    for key in [
        "verdict",
        "complete",
        "baseline_id",
        "id",
        "boundary",
        "counts",
        "index_entries",
        "replacement",
        "edit_summary",
        "issue_count",
        "issues_truncated",
        "issues",
        "storage_error",
        "storage_hint",
    ] {
        if let Some(value) = doc.get(key) {
            result[key] = value.clone();
        }
    }
    result
}

// Only called after check() has bound every group to the approved edit.
fn header(verified: &Value, scope: &str, kind: &str) -> Value {
    let exact = &verified["replacement"];
    json!({
        "schema_version": 1,
        "kind": kind,
        "verdict": verified["verdict"],
        "baseline_id": verified["baseline_id"],
        "id": verified["id"],
        "scope": scope,
        "checked_files": exact["checked_files"],
        "edits": exact["verified_replacements"],
        "counts": verified["counts"],
        "index_entries": verified["index_entries"]["verdict"],
    })
}

pub(super) fn brief(verified: &mut Value, scope: &str) -> Value {
    let mut result = header(verified, scope, "edit_receipt");
    result["changed"] = verified["receipt"]["changed"].take();
    result["remaining"] = verified["receipt"]["remaining"].take();
    result
}

// resolve_numbers expands each approved list in input order. Preserve the
// original numbers even if every source in an earlier file was kept.
pub(super) fn file_numbers(args: &Args) -> Result<BTreeMap<&str, usize>, &'static str> {
    let error = "invalid_file_numbers";
    if args.write.len() != args.write_files.len() || args.keep_line.len() != args.keep_row.len() {
        return Err(error);
    }
    let mut numbers: BTreeMap<_, _> = args
        .write
        .iter()
        .map(String::as_str)
        .zip(args.write_files.iter().copied())
        .collect();
    for (kept, &(number, _)) in args.keep_line.iter().zip(&args.keep_row) {
        let (path, _) = kept.rsplit_once(':').ok_or(error)?;
        if numbers
            .insert(path, number)
            .is_some_and(|prior| prior != number)
        {
            return Err(error);
        }
    }
    // Every source file is either written or protected. The review assigns
    // consecutive numbers in path order before applying any exceptions.
    if numbers.is_empty() || !numbers.values().copied().eq(1..=numbers.len()) {
        return Err(error);
    }
    Ok(numbers)
}

pub(super) fn numbered(
    verified: &Value,
    scope: &str,
    numbers: &BTreeMap<&str, usize>,
) -> Result<Value, &'static str> {
    let number = |path: &Value| {
        path.as_str()
            .and_then(|s| numbers.get(s))
            .copied()
            .ok_or("receipt_paths")
    };
    let receipt = &verified["receipt"];
    let changed = receipt["changed"]
        .as_array()
        .ok_or("receipt_paths")?
        .iter()
        .map(number)
        .collect::<Result<Vec<_>, _>>()?;
    let mut remaining = Vec::new();
    for group in receipt["remaining"].as_array().ok_or("receipt_paths")? {
        remaining.push(json!([
            number(&group["path"])?,
            group["pattern"],
            group["positions"]
        ]));
    }
    let mut result = header(verified, scope, "numbered_pair_receipt");
    result["changed"] = json!(changed);
    result["remaining"] = Value::Array(remaining);
    Ok(result)
}

#[derive(Debug, PartialEq)]
pub(super) struct Expected {
    pub files: usize,
    pub protected: usize,
    pub remaining: Option<Value>,
}

pub(super) fn check(
    doc: &Value,
    args: &Args,
    written: &[String],
    expected: Expected,
) -> Result<(), &'static str> {
    let Expected {
        files: files_checked,
        protected,
        remaining,
    } = expected;
    if verify::exit(doc) != 0 {
        return Err("verify_refused");
    }
    let query = &doc["query"];
    if doc["schema_version"] != 1
        || doc["baseline_id"] != args.id
        || doc["boundary"] != "git_root"
        || query["scope"] != args.scope
        || doc["complete"] != true
        || doc["index_entries"]["verdict"] != "passed"
    {
        return Err("verify_incomplete");
    }
    let exact = &doc["replacement"];
    let edit = &doc["edit_summary"];
    let original = args
        .expect
        .checked_add(protected)
        .ok_or("verify_mismatch")?;
    if doc["verdict"] != "passed"
        || exact["verdict"] != "passed"
        || exact["complete"] != true
        || doc["issues"] != json!([])
        || exact["verified_replacements"] != args.expect
        || exact["original_occurrences"] != original
        || exact["checked_files"] != files_checked
        || exact["baseline_files_read"] != files_checked
        || edit["changed_path_count"] != args.write.len()
        || written.len() != args.write.len()
        || edit["protected_occurrences"] != protected
    {
        return Err("verify_mismatch");
    }
    let receipt = &doc["receipt"];
    if receipt.as_object().is_none_or(|obj| obj.len() != 2)
        || !doc["id"].as_str().is_some_and(valid_id)
        || doc["id"] == args.id
        || !doc["storage_error"].is_null()
        || doc["issue_count"] != 0
        || doc["issues_truncated"] != false
        || doc["observation"] != "rechecked"
    {
        return Err("receipt_incomplete");
    }
    let counts = &doc["counts"];
    let paired = args.terms.len() > 2;
    if query["query"] != args.terms[0]
        || query["also"] != json!(&args.terms[1..])
        || (query["simultaneous"] == true) != paired
        || query["regex"] != false
        || query.get("commit") != Some(&Value::Null)
        || !counts
            .as_array()
            .is_some_and(|n| n.len() == args.terms.len() && n.iter().all(Value::is_u64))
        || exact["confirmed_counts"] != *counts
        || exact["mismatch_count"] != 0
        || exact["unavailable_count"] != 0
    {
        return Err("receipt_mismatch");
    }
    let changed = receipt["changed"].as_array().ok_or("receipt_paths")?;
    if !changed.iter().eq(written) {
        return Err("receipt_paths");
    }
    let paths = edit["changed_paths"].as_array().ok_or("receipt_prefix")?;
    if !changed.starts_with(paths)
        || edit["changed_paths_truncated"] != (paths.len() < written.len())
    {
        return Err("receipt_prefix");
    }
    if paired {
        // A swap can leave both OLDs in the same file. Compare every
        // position by original source pattern, including fully kept files.
        let predicted = remaining.ok_or("receipt_mismatch")?;
        if query["source_hits_only"] != true
            || query.get("keep_lines").is_some()
            || exact["planned_replacements"] != args.expect
            || (!args.keep_line.is_empty() && exact["keep_line_source"] != "verify")
            || receipt["remaining"] != predicted
        {
            return Err("receipt_mismatch");
        }
        return Ok(());
    }
    if edit["old_count"] != counts[0]
        || remaining.is_some()
        || (!args.keep_hit.is_empty()
            && (exact["keep_hit_source"] != "verify"
                || doc["keep_hit_count"] != args.keep_hit.len()
                || exact["planned_replacements"] != args.expect))
    {
        return Err("receipt_mismatch");
    }
    // A fully protected file may have no writes. OLD can also occur inside NEW.
    let saved = match query.get("keep_lines") {
        Some(value) => value.as_array().ok_or("receipt_group")?.as_slice(),
        None => &[],
    };
    let mut allowed: BTreeSet<_> = written.iter().map(String::as_str).collect();
    // Earlier edits may shift the columns. Check the file here, after
    // verification has independently reprojected every original interval.
    for hit in &args.keep_hit {
        let (path, _) = hit.split_once(':').ok_or("receipt_group")?;
        allowed.insert(path);
    }
    let lines = saved
        .iter()
        .map(Value::as_str)
        .chain(args.keep_line.iter().map(|line| Some(line.as_str())));
    for line in lines {
        let (path, _) = line
            .and_then(|s| s.rsplit_once(':'))
            .ok_or("receipt_group")?;
        allowed.insert(path);
    }
    locations(&receipt["remaining"], edit, |path| allowed.contains(path))
}

// Check the bounded preview against the full, ordered positions in one pass.
fn locations(
    groups: &Value,
    edit: &Value,
    allowed: impl Fn(&str) -> bool,
) -> Result<(), &'static str> {
    let prefix = edit["old_locations"].as_array().ok_or("receipt_prefix")?;
    let mut previous = "";
    let mut count = 0usize;
    for group in groups.as_array().ok_or("receipt_paths")? {
        let path = group["path"].as_str().ok_or("receipt_group")?;
        let positions = group["positions"].as_array().ok_or("receipt_group")?;
        if group.as_object().is_none_or(|obj| obj.len() != 2)
            || path <= previous
            || !allowed(path)
            || positions.is_empty()
        {
            return Err("receipt_group");
        }
        previous = path;
        let mut last = [0, 0];
        for pair in positions {
            let [line, column] = <[u64; 2]>::deserialize(pair).map_err(|_| "receipt_position")?;
            if line == 0 || column == 0 || [line, column] <= last {
                return Err("receipt_position");
            }
            last = [line, column];
            if prefix
                .get(count)
                .is_some_and(|row| *row != json!({"path":path, "line":line, "column":column}))
            {
                return Err("receipt_prefix");
            }
            count += 1;
        }
    }
    if edit["old_count"] != count {
        return Err("receipt_count");
    }
    if prefix.len() > count || edit["old_locations_truncated"] != (prefix.len() < count) {
        return Err("receipt_prefix");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_summary_omits_text_and_unchecked_receipt() {
        let doc = json!({"verdict":"unknown","cli_exit":0,"query":{},"hits":[],"receipt":{}});
        assert_eq!(summary(&doc), json!({"verdict":"unknown","cli_exit":2}));
    }

    #[test]
    fn check_positions_beyond_the_preview() {
        let edit = json!({"old_count":2,"old_locations_truncated":true,
                          "old_locations":[{"path":"a","line":1,"column":3}]});
        let mut groups = json!([{"path":"a","positions":[[1,3],[1,7]]}]);
        assert_eq!(locations(&groups, &edit, |p| p == "a"), Ok(()));
        assert_eq!(locations(&groups, &edit, |_| false), Err("receipt_group"));
        let wrong = json!([{"path":"a","positions":[[1,4],[1,7]]}]);
        assert_eq!(locations(&wrong, &edit, |_| true), Err("receipt_prefix"));
        for bad in [json!([1, 3]), json!([2, 0]), json!([2, 1, 1])] {
            groups[0]["positions"][1] = bad;
            assert_eq!(locations(&groups, &edit, |_| true), Err("receipt_position"));
        }
    }
}
