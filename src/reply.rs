mod page;

use serde::{ser::SerializeMap, Serialize, Serializer};
use serde_json::{json, Value};

// Preserve the original rows and diagnostics when a bounded reply is full.
// A stopped preview is returned directly, even with --read-matches.
pub(crate) fn omit_text_check(data: &mut Value) -> bool {
    let review = if data.get("proposal").is_some() {
        &mut data["proposal"]
    } else {
        data
    };
    review
        .as_object_mut()
        .and_then(|o| o.remove("text_check"))
        .is_some()
}

/// Only shorten a fresh CLI review after the full search and any preview.
/// The ordinary response is the fallback, including for zero OLD matches.
/// Keep the selection, evidence, hints and future query options by default.
pub(crate) fn brief_review(data: &mut Value, file_table: bool) {
    let numbered = data["kind"] == "numbered_review" || data["kind"] == "numbered_pair_review";
    let pairs = data["kind"] == "pair_review";
    if (!numbered && !pairs && data["kind"] != "search_review")
        || data["verdict"] != "observed"
        || data["complete"] != true
        || data["boundary"] != "git_root"
        || data["issue_count"] != 0
        || data["hit_capture_complete"] != true
        || data["baseline"]["exact_ready"] != true
        || data["baseline"]["index_ready"] != true
        || !data["id"].is_string()
        || !data["storage_error"].is_null()
        || !data["review"]["files"].is_array()
    {
        return;
    }
    // Reviews retain source hits only, including for simultaneous pairs.
    // NEW can contribute to counts even when its locations were not saved.
    let query = data["query"].as_object_mut().expect("review query");
    for key in ["regex", "commit", "hit_pattern", "limit"] {
        query.remove(key);
    }
    if query.get("context").and_then(Value::as_u64) == Some(0) {
        query.remove("context");
    }
    for key in ["paths", "encoding"] {
        if query
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
        {
            query.remove(key);
        }
    }
    if pairs {
        data["kind"] = json!("brief_pair_review");
    } else if !numbered {
        data["kind"] = json!("brief_review");
    }
    let object = data.as_object_mut().expect("review object");
    for key in [
        "started_ms",
        "ended_ms",
        "total",
        "retained",
        "capture_complete",
        "hit_pattern",
        "hit_capture_complete",
        "issues_truncated",
        "issue_count",
    ] {
        object.remove(key);
    }
    if numbered && file_table {
        numbered_table(data);
    }
}

// Keep the original order and each file's own rows. Split only after a
// common slash, even when names share part of a Unicode component.
fn numbered_table(data: &mut Value) {
    let files = data["review"]["files"].as_array_mut().unwrap();
    let Some(first) = files.first() else { return };
    let path = first["path"].as_str().unwrap();
    let prefix = path
        .rmatch_indices('/')
        .map(|(i, _)| &path[..=i])
        .find(|p| {
            files
                .iter()
                .all(|f| f["path"].as_str().unwrap().starts_with(p))
        })
        .unwrap_or("")
        .to_owned();
    let mut columns = vec!["file", "suffix", "encoding", "count", "rows"];
    let context = files.iter().any(|f| f.get("nearby").is_some());
    if context {
        columns.push("nearby");
    }
    for file in files {
        let mut row = vec![
            file["file"].take(),
            Value::String(file["path"].as_str().unwrap()[prefix.len()..].to_owned()),
            file["encoding"].take(),
            file["count"].take(),
            file["rows"].take(),
        ];
        if context {
            row.push(
                file.get_mut("nearby")
                    .map(Value::take)
                    .unwrap_or_else(|| json!([])),
            );
        }
        *file = Value::Array(row);
    }
    data["review"]["path_prefix"] = json!(prefix);
    data["review"]["columns"] = json!(columns);
    data["kind"] = json!(if data["kind"] == "numbered_pair_review" {
        "numbered_pair_table"
    } else {
        "numbered_table"
    });
}

/// Limit hit fields on the wire only. Keep query, paging and coverage evidence.
pub(crate) fn locations(data: &mut Value) {
    if let Some(hits) = data.get_mut("hits").and_then(Value::as_array_mut) {
        for hit in hits {
            *hit = json!({
                "path": hit["path"], "pattern": hit["pattern"],
                "line": hit["line"], "column": hit["column"]
            });
        }
        data["locations"] = json!(true);
    }
}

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
            "framework",
            "outcome",
            "stage",
            "unconfirmed",
            "observation",
            "boundary",
            "complete",
            "clean",
            "changes_truncated",
            "confirmed",
            "total",
            "issue_count",
            "capture_complete",
            "source_count",
            "hit_pattern",
            "hit_capture_complete",
            "keep_line_count",
            "keep_hit_count",
            "display_limited",
            "stale_count",
            "id",
            "baseline_id",
            "planned_replacements",
            "protected_occurrences",
            "files_checked",
            "verify_keep_lines",
            "verify_keep_hits",
            "reason",
            "resume_offsets",
            "search_hint",
            "stream",
            "offset",
            "next_offset",
            "next_range",
            "missing_range",
            "missing_ranges",
            "tail_offset",
            "lossy",
            "compact",
            "omitted_hits",
            "page",
            "has_more",
            "expect",
            "baseline_pattern",
            "storage_error",
            "storage_hint",
            "baseline",
            "text_check",
            "auto_utf16_without_hits",
            "hint_code",
            "hint",
            "counts",
            "excluded",
            "stdin_complete",
            "streams",
            "index_entries",
            "replacement",
            "edit_summary",
            "checks",
            "issues_truncated",
            "issues",
            "stale_paths",
            "previews_omitted",
            "diagnosis",
            "proposal",
            "text",
        ];
        let mut map = serializer.serialize_map(Some(object.len()))?;
        for key in first {
            if let Some(value) = object.get(key) {
                if key == "edit_summary" {
                    map.serialize_entry(key, &EditSummary(value))?;
                } else if matches!(key, "diagnosis" | "proposal") {
                    // A clipped JSON view should show uncertainty before child text.
                    map.serialize_entry(key, &DecisionFirst(value))?;
                } else {
                    map.serialize_entry(key, value)?;
                }
            }
        }
        for (key, value) in object {
            if !first.contains(&key.as_str()) {
                if matches!(key.as_str(), "read" | "changes")
                    && matches!(
                        self.0["kind"].as_str(),
                        Some("read_changes" | "review_checks")
                    )
                {
                    // A partial Git inventory can contain a long list of paths.
                    // Put each part's own exit code and gaps ahead of its payload.
                    map.serialize_entry(key, &DecisionFirst(value))?;
                } else {
                    map.serialize_entry(key, value)?;
                }
            }
        }
        map.end()
    }
}

// A clipped list must not look exhaustive to a text-only consumer.
struct EditSummary<'a>(&'a Value);

impl Serialize for EditSummary<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Some(fields) = self.0.as_object() else {
            return self.0.serialize(serializer);
        };
        let mut map = serializer.serialize_map(Some(fields.len()))?;
        for arrays in [false, true] {
            for (key, value) in fields {
                if value.is_array() == arrays {
                    map.serialize_entry(key, value)?;
                }
            }
        }
        map.end()
    }
}

#[derive(Clone, Copy)]
pub(crate) enum CliJson {
    Utf8,
    Ascii,
}

impl CliJson {
    pub(crate) fn select(json: bool, ascii: bool) -> Option<Self> {
        if ascii {
            Some(Self::Ascii)
        } else {
            json.then_some(Self::Utf8)
        }
    }

    fn encode(self, data: &Value) -> String {
        let ordered = DecisionFirst(data);
        match self {
            Self::Utf8 => serde_json::to_string(&ordered).expect("serialize JSON value"),
            Self::Ascii => {
                let mut bytes = Vec::new();
                let mut serializer = serde_json::Serializer::with_formatter(&mut bytes, Ascii);
                ordered
                    .serialize(&mut serializer)
                    .expect("serialize JSON value");
                String::from_utf8(bytes).expect("ASCII JSON")
            }
        }
    }

    // A successful shell pipeline may mask a nonzero child status.
    pub(crate) fn print(self, mut data: Value, exit: u8) {
        data["cli_exit"] = json!(exit);
        println!("{}", self.encode(&data));
    }
}

struct Ascii;

impl serde_json::ser::Formatter for Ascii {
    fn write_string_fragment<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        fragment: &str,
    ) -> std::io::Result<()> {
        // serde_json already handles quotes, backslashes and controls.
        // JSON uses a pair of UTF-16 escapes for supplementary characters.
        if fragment.is_ascii() {
            return writer.write_all(fragment.as_bytes());
        }
        for unit in fragment.encode_utf16() {
            if unit < 128 {
                writer.write_all(&[unit as u8])?;
            } else {
                write!(writer, "\\u{unit:04x}")?;
            }
        }
        Ok(())
    }
}

#[test]
fn review_checks_put_the_decision_and_saved_id_before_the_rows() {
    let data = json!({
        "kind":"review_checks","complete":false,"cli_exit":2,
        "proposal":{"id":"R1","cli_exit":0,"baseline":{"exact_ready":true},
                    "review":{"files":[{"path":"配置".repeat(500)}]}},
        "read":{"items":[{"text":"文档"}],"complete":true,"cli_exit":0},
        "changes":{"changes":[],"complete":false,"cli_exit":2}
    });
    for format in [CliJson::Utf8, CliJson::Ascii] {
        let wire = format.encode(&data);
        assert_eq!(serde_json::from_str::<Value>(&wire).unwrap(), data);
        let (header, proposal) = wire.split_once("\"proposal\":{").unwrap();
        assert!(header.contains("\"complete\":false") && header.contains("\"cli_exit\":2"));
        let (status, _) = proposal.split_once("\"review\":{").unwrap();
        assert!(status.contains("\"id\":\"R1\"") && status.contains("\"exact_ready\":true"));
        for (part, payload, code) in [("read", "items", 0), ("changes", "changes", 2)] {
            let (_, part) = wire.split_once(&format!("\"{part}\":{{")).unwrap();
            let (status, _) = part.split_once(&format!("\"{payload}\":[")).unwrap();
            assert!(status.contains(&format!("\"cli_exit\":{code}")));
        }
    }
}

#[test]
fn combined_read_exposes_partial_status_before_long_lists() {
    let data = json!({
        "kind":"read_changes","complete":false,"cli_exit":2,
        "read":{"items":[{"text":"文档"}],"complete":true,"cli_exit":0},
        "changes":{"changes":[{"path":"文档"}],"changes_truncated":true,
                   "issues":[{"reason":"assume_unchanged"}],"complete":false,
                   "clean":false,"cli_exit":2}
    });
    for format in [CliJson::Utf8, CliJson::Ascii] {
        let wire = format.encode(&data);
        assert_eq!(serde_json::from_str::<Value>(&wire).unwrap(), data);
        let (_, changes) = wire.split_once("\"changes\":{").unwrap();
        let (header, _) = changes.split_once("\"changes\":[").unwrap();
        for key in [
            "cli_exit",
            "complete",
            "clean",
            "changes_truncated",
            "issues",
        ] {
            assert!(header.contains(key), "{key}");
        }
        let (_, read) = wire.split_once("\"read\":{").unwrap();
        let (header, _) = read.split_once("\"items\":[").unwrap();
        assert!(header.contains("cli_exit") && header.contains("complete"));
    }
}

#[test]
fn summary_counts_and_omissions_precede_the_lists() {
    let data = json!({"verdict":"passed","edit_summary":{
        "changed_paths":["文档"],"old_locations":[],"old_locations_truncated":true,
        "old_count":1,"changed_path_count":1,"changed_paths_truncated":false
    }});
    for format in [CliJson::Utf8, CliJson::Ascii] {
        let wire = format.encode(&data);
        assert_eq!(serde_json::from_str::<Value>(&wire).unwrap(), data);
        let paths = wire.find("\"changed_paths\"").unwrap();
        for key in [
            "old_count",
            "changed_path_count",
            "old_locations_truncated",
            "changed_paths_truncated",
        ] {
            assert!(wire.find(key).unwrap() < paths);
        }
    }
}

#[test]
fn ascii_reply_preserves_keys_values_literals_and_decision_order() {
    let data = json!({"中文": ["🦀", "café", "e\u{301}", "中\"\\\n\t\u{0}", r"\u4e2d"],
                      "cli_exit":2, "verdict":"unknown", "total":3});
    let wire = CliJson::Ascii.encode(&data);
    assert!(wire.is_ascii() && wire.contains(r"\ud83e\udd80"));
    assert!(wire.starts_with(r#"{"verdict":"unknown","cli_exit":2,"total":3"#));
    assert_eq!(serde_json::from_str::<Value>(&wire).unwrap(), data);
    assert!(CliJson::Utf8.encode(&data).contains("中文"));
}
