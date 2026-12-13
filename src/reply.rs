use serde::{ser::SerializeMap, Serialize, Serializer};
use serde_json::{json, Value};

/// Project only the outgoing page. The saved query and original hits stay
/// intact. A confirmed "present" can pass even with unread files, so the
/// verdict alone is never enough to suppress examples.
pub(crate) fn compact(data: &mut Value) {
    data["compact"] = json!(false);
    if data["complete"] != true
        || !data["id"].is_string()
        || !data["storage_error"].is_null()
        || (data.get("replacement").is_some() && data["replacement"]["complete"] != true)
    {
        return;
    }
    let passed = data["verdict"] == "passed";
    if !passed && data["verdict"] != "observed" {
        return;
    }
    let Some(hits) = data.get_mut("hits").and_then(Value::as_array_mut) else {
        return;
    };
    if passed {
        let omitted = hits.len();
        hits.clear();
        data["omitted_hits"] = json!(omitted);
    } else {
        for hit in hits.iter_mut().filter_map(Value::as_object_mut) {
            for key in ["sha256", "byte_start", "byte_end"] {
                hit.remove(key);
            }
            for key in ["before", "after"] {
                if hit
                    .get(key)
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty)
                {
                    hit.remove(key);
                }
            }
        }
    }
    data["compact"] = json!(true);
}

// A text-only host may cut off long messages. Put the decision and coverage
// before any untrusted file excerpts. Both representations stay equivalent.
pub(crate) struct DecisionFirst<'a>(pub &'a serde_json::Value);

impl Serialize for DecisionFirst<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Some(object) = self.0.as_object() else {
            return self.0.serialize(serializer);
        };
        let first = [
            "verdict",
            "cli_exit",
            "error",
            "kind",
            "status",
            "code",
            "timed_out",
            "observation",
            "boundary",
            "complete",
            "confirmed",
            "total",
            "issue_count",
            "capture_complete",
            "hit_pattern",
            "hit_capture_complete",
            "display_limited",
            "stale_count",
            "id",
            "compact",
            "omitted_hits",
            "page",
            "has_more",
            "expect",
            "baseline_pattern",
            "storage_error",
            "storage_hint",
            "baseline",
            "hint_code",
            "hint",
            "counts",
            "index_entries",
            "replacement",
            "checks",
            "issues_truncated",
            "issues",
            "stale_paths",
        ];
        let mut map = serializer.serialize_map(Some(object.len()))?;
        for key in first {
            if let Some(value) = object.get(key) {
                map.serialize_entry(key, value)?;
            }
        }
        for (key, value) in object {
            if !first.contains(&key.as_str()) {
                map.serialize_entry(key, value)?;
            }
        }
        map.end()
    }
}

/// A shell may convert a nonzero exit to 1 or mask it with a successful
/// pipeline. Expose the exit we actually return in the JSON reply.
pub(crate) fn print_cli(mut data: serde_json::Value, exit: u8) {
    data["cli_exit"] = serde_json::json!(exit);
    println!(
        "{}",
        serde_json::to_string(&DecisionFirst(&data)).expect("serialize JSON value")
    );
}
