use serde::{ser::SerializeMap, Serialize, Serializer};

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
            "display_limited",
            "stale_count",
            "id",
            "page",
            "has_more",
            "expect",
            "baseline_pattern",
            "storage_error",
            "hint",
            "counts",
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
