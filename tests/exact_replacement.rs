//! Only the test driver edits the workspace. Sash observes both versions via its CLI.
use serde_json::{json, Value};
use std::{collections::BTreeMap, ffi::OsString, fs, path::PathBuf, process::Command};

struct Workspace {
    _temp: tempfile::TempDir,
    root: PathBuf,
}

impl Workspace {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap().join("work");
        fs::create_dir(&root).unwrap();
        Self { _temp: temp, root }
    }

    fn write(&self, name: &str, data: impl AsRef<[u8]>) {
        fs::write(self.root.join(name), data).unwrap();
    }

    fn contents(&self) -> BTreeMap<OsString, Vec<u8>> {
        fs::read_dir(&self.root)
            .unwrap()
            .map(|entry| {
                let file = entry.unwrap();
                (file.file_name(), fs::read(file.path()).unwrap())
            })
            .collect()
    }

    fn call(&self, args: &[&str], code: i32) -> Value {
        let before = self.contents();
        let output = Command::new(env!("CARGO_BIN_EXE_sash"))
            .current_dir(&self.root)
            .env("SASH_STATE_DIR", self.root.parent().unwrap().join("state"))
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        assert_eq!(self.contents(), before, "{args:?} changed workspace files");
        assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
        let data: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|e| panic!("{args:?}: {e}: {output:?}"));
        assert_eq!(data["cli_exit"], code, "{args:?}");
        if args.contains(&"--exact-replacement") && code != 3 {
            let prefix = String::from_utf8_lossy(&output.stdout[..output.stdout.len().min(512)]);
            assert!(prefix.contains("\"verdict\":") && prefix.contains("\"replacement\":"));
        }
        if code == 3 {
            assert!(data["error"].is_string(), "{data}");
        }
        data
    }

    fn baseline(&self, code: i32) -> Value {
        self.call(
            &["find", "OLD", "--also", "NEW", "--scope", "directory"],
            code,
        )
    }

    fn verify(&self, baseline: &Value, code: i32) -> Value {
        let data = self.call(&["verify", id(baseline), "--exact-replacement"], code);
        let verdict = ["passed", "failed", "unknown"][code as usize];
        assert_eq!(data["verdict"], verdict, "{data}");
        let replacement = &data["replacement"];
        assert!(replacement["checked_files"].is_u64(), "{data}");
        assert!(replacement["verified_replacements"].is_u64(), "{data}");
        assert!(replacement["mismatch_count"].is_u64(), "{data}");
        data
    }
}

fn id(data: &Value) -> &str {
    data["id"].as_str().expect("saved search")
}

fn gap(data: &Value, path: &str) {
    assert_eq!(data["complete"], false, "{data}");
    assert!(
        data["issues"].as_array().unwrap().iter().any(|item| {
            item["path"] == path && item["reason"].as_str().is_some_and(|s| !s.is_empty())
        }),
        "missing gap for {path}: {data}"
    );
}

#[test]
fn eol_diagnosis_explains_a_mismatch_without_weakening_the_byte_check() {
    let ws = Workspace::new();
    let wide = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<_>>()
    };
    ws.write("a", "\u{feff}OLD\n\n中\n");
    ws.write("b", "\r\nOLD\r\n");
    ws.write("c", "OLD\n");
    ws.write("d", "OLD\n");
    ws.write("e", wide("\u{feff}OLD\n"));
    ws.write("f", "untouched\r\n");
    let base = ws.baseline(0);
    ws.write("a", "\u{feff}NEW\r\n\n中\r\n");
    ws.write("b", "\nNEW\r\n");
    ws.write("c", "NEW!\r\n");
    ws.write("d", "NEW");
    ws.write("e", wide("\u{feff}NEW\r\n"));
    ws.write("f", "untouched\n");
    let result = ws.verify(&base, 1);
    assert!(result.get("edit_summary").is_none());
    let mismatches = result["replacement"]["mismatches"].as_array().unwrap();
    assert_eq!(mismatches.len(), 6);
    for (item, (path, direction)) in mismatches.iter().zip([
        ("a", Some("crlf_to_lf")),
        ("b", Some("lf_to_crlf")),
        ("c", None),
        ("d", None),
        ("e", Some("crlf_to_lf")),
        ("f", Some("lf_to_crlf")),
    ]) {
        assert_eq!(item["path"], path);
        assert_eq!(item["reason"], "unexpected_bytes");
        assert_eq!(item["matches_after_eol_conversion"].as_str(), direction);
    }
}

#[test]
fn one_time_selection_does_not_diagnose_against_the_unselected_projection() {
    let ws = Workspace::new();
    ws.write("a", "OLD\nOLD\n");
    let base = ws.baseline(0);
    ws.write("a", "NEW\r\nNEW\r\n");
    let result = ws.call(
        &[
            "verify",
            id(&base),
            "--exact-replacement",
            "--keep-line",
            "a:2",
        ],
        1,
    );
    assert_eq!(
        result["replacement"]["mismatches"][0],
        json!({"path":"a", "reason":"unexpected_bytes"})
    );
}

#[test]
fn globs_preserve_existing_targets_bom_unicode_and_crlf() {
    let ws = Workspace::new();
    ws.write("设置 [1].txt", "\u{feff}值 OLD\r\nNEW OLDOLD\r\n");
    ws.write("second.txt", "OLD + NEW");
    ws.write("stable.txt", "no match");
    ws.write("outside.md", "OLD");
    let first = ws.call(
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "--glob",
            "*.txt",
        ],
        0,
    );
    assert_eq!(first["counts"], json!([4, 2]));
    assert_eq!(
        first["baseline"],
        json!({
            "exact_ready":true, "index_ready":false, "index_reason":"git_root_required",
            "keep_on_verify":true
        })
    );
    ws.write("设置 [1].txt", "\u{feff}值 NEW\r\nNEW NEWNEW\r\n");
    ws.write("second.txt", "NEW + NEW");
    ws.write("outside.md", "unrelated edit outside scope");
    let data = ws.verify(&first, 0);
    assert_eq!(data["complete"], true);
    assert_eq!(data["counts"], json!([0, 6]));
    assert_eq!(data["replacement"]["checked_files"], 3);
    assert_eq!(data["replacement"]["verified_replacements"], 4);
    assert_eq!(data["replacement"]["mismatch_count"], 0);
}

#[test]
fn deleting_the_source_is_not_a_rename_to_an_existing_target() {
    let ws = Workspace::new();
    ws.write("app", "OLD: remove me\nNEW: already here\n");
    let first = ws.baseline(0);
    ws.write("app", "NEW: already here\n");
    let presence = ws.call(&["verify", id(&first), "--expect-all", "absent,present"], 0);
    assert_eq!(presence["verdict"], "passed");
    let exact = ws.verify(&first, 1);
    assert_eq!(exact["counts"], json!([0, 1]));
    assert_eq!(exact["replacement"]["mismatch_count"], 1);
}

#[test]
fn matching_counts_cannot_hide_extra_edits_or_line_ending_changes() {
    let ws = Workspace::new();
    ws.write("app", "left OLD\r\nright NEW\r\n");
    let first = ws.baseline(0);
    for changed in ["LEFT NEW\r\nright NEW\r\n", "left NEW\nright NEW\n"] {
        ws.write("app", changed);
        let data = ws.verify(&first, 1);
        assert_eq!(data["counts"], json!([0, 2]));
        assert_eq!(data["replacement"]["mismatch_count"], 1);
    }
    ws.write("app", "left NEW\r\nright NEW\r\n");
    ws.verify(&first, 0);
}

#[test]
fn files_without_either_literal_are_protected_too() {
    let ws = Workspace::new();
    ws.write("app", "OLD");
    ws.write("unrelated", "left");
    let first = ws.baseline(0);
    ws.write("app", "NEW");
    ws.write("unrelated", "lost");
    let data = ws.verify(&first, 1);
    assert_eq!(data["counts"], json!([0, 1]));
    assert_eq!(data["replacement"]["mismatch_count"], 1);
}

#[test]
fn digest_covers_occurrences_beyond_the_retained_hit_budget() {
    let ws = Workspace::new();
    ws.write("many", "OLD\n".repeat(2050));
    let first = ws.baseline(0);
    assert_eq!(first["retained"], 2048);
    assert_eq!(first["capture_complete"], false);
    assert_eq!(first["counts"], json!([2050, 0]));
    let expected = "NEW\n".repeat(2050);
    ws.write("many", &expected);
    let data = ws.verify(&first, 0);
    assert_eq!(data["counts"], json!([0, 2050]));
    assert_eq!(data["replacement"]["verified_replacements"], 2050);
    ws.write("many", format!("{expected}!"));
    let damaged = ws.verify(&first, 1);
    assert_eq!(damaged["counts"], data["counts"]);
    assert_eq!(damaged["replacement"]["mismatch_count"], 1);
}

#[test]
fn unreadable_baseline_is_not_reconstructed_from_a_later_read() {
    let ws = Workspace::new();
    ws.write("app", "OLD");
    ws.write("bad", [0xff]);
    let first = ws.baseline(2);
    gap(&first, "bad");
    assert_eq!(first["baseline"]["exact_ready"], false);
    assert_eq!(first["baseline"]["reason"], "baseline_gap");
    assert_eq!(first["baseline"]["path"], "bad");
    ws.write("app", "NEW");
    gap(&ws.verify(&first, 2), "bad");
    ws.write("bad", "now readable");
    let recovered = ws.verify(&first, 2);
    // The current search is complete. The byte comparison still lacks a baseline.
    assert_eq!(recovered["complete"], true);
    assert_eq!(recovered["replacement"]["complete"], false);
    assert_eq!(
        recovered["replacement"]["unavailable"][0],
        json!({"path":"bad","reason":"baseline_gap"})
    );
}

#[test]
fn new_files_and_missing_legacy_digests_do_not_pass() {
    let ws = Workspace::new();
    ws.write("config", "OLD");
    let first = ws.baseline(0);
    ws.write("config", "NEW");
    let record = ws
        .root
        .parent()
        .unwrap()
        .join("state/results-v1")
        .join(format!("{}.json", id(&first)));
    let mut saved: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    let prior = saved["value"]["extended"]["files"]["config"]
        .as_object_mut()
        .unwrap();
    assert!(prior.remove("replacement").is_some());
    fs::write(record, serde_json::to_vec(&saved).unwrap()).unwrap();
    let missing = ws.verify(&first, 2);
    assert_eq!(
        missing["replacement"]["unavailable"][0]["reason"],
        "replacement_digest_unavailable"
    );

    ws.write("config", "OLD");
    let fresh = ws.baseline(0);
    ws.write("config", "NEW");
    ws.write("extra", "unexpected");
    let failed = ws.verify(&fresh, 1);
    assert_eq!(
        failed["replacement"]["mismatches"][0],
        json!({"path":"extra","reason":"unexpected_file"})
    );
}

#[test]
fn current_gaps_remain_visible_even_with_a_proven_mismatch() {
    let ws = Workspace::new();
    ws.write("app", "OLD");
    ws.write("other", "stable");
    let first = ws.baseline(0);
    ws.write("app", "NEW");
    ws.write("other", [0xff]);
    gap(&ws.verify(&first, 2), "other");
    fs::remove_file(ws.root.join("other")).unwrap();
    gap(&ws.verify(&first, 2), "other");
    ws.write("app", "NEW plus extra");
    let failed = ws.verify(&first, 1);
    gap(&failed, "other");
    assert_eq!(failed["replacement"]["mismatch_count"], 1);
}

#[test]
fn unchanged_target_without_a_source_occurrence_is_inconclusive() {
    let ws = Workspace::new();
    ws.write("app", "NEW already present");
    let first = ws.baseline(0);
    assert_eq!(first["counts"], json!([0, 1]));
    assert_eq!(first["baseline"]["reason"], "no_original_matches");
    let data = ws.verify(&first, 2);
    assert_eq!(data["replacement"]["verified_replacements"], 0);
    assert_eq!(data["replacement"]["mismatch_count"], 0);
}

#[test]
fn impossible_gbk_projection_is_visible_even_beyond_the_first_page() {
    let ws = Workspace::new();
    ws.write("a", "OLD");
    ws.write("legacy.ini", "OLD");
    let first = ws.call(
        &[
            "find",
            "OLD",
            "--also",
            "🙂",
            "--scope",
            "directory",
            "--encoding",
            "legacy.ini=gbk",
            "--limit",
            "1",
            "--compact",
        ],
        0,
    );
    assert_eq!(first["complete"], true);
    assert_eq!(first["compact"], true);
    assert_eq!(first["has_more"], true);
    assert_eq!(first["hits"][0]["path"], "a");
    assert_eq!(first["baseline"]["exact_ready"], false);
    assert_eq!(first["baseline"]["reason"], "replacement_unencodable");
    assert_eq!(first["baseline"]["path"], "legacy.ini");
    let presence = ws.call(
        &[
            "verify",
            id(&first),
            "--pattern",
            "0",
            "--expect",
            "present",
        ],
        0,
    );
    assert_eq!(presence["verdict"], "passed");
    ws.write("a", "🙂");
    let result = ws.verify(&first, 2);
    assert_eq!(
        result["replacement"]["unavailable"][0],
        json!({"path":"legacy.ini","reason":"replacement_unencodable"})
    );
}

#[test]
fn a_successful_unsaved_find_cannot_supply_either_check() {
    let ws = Workspace::new();
    ws.write("app", "OLD");
    let first = ws.call(
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "--no-store",
        ],
        0,
    );
    assert_eq!(first["complete"], true);
    assert!(first["id"].is_null());
    assert_eq!(
        first["baseline"],
        json!({
            "exact_ready":false,"reason":"not_saved","path":".",
            "index_ready":false,"index_reason":"not_saved"
        })
    );
}

#[test]
fn replacement_is_one_non_overlapping_pass_even_if_it_contains_the_source() {
    let ws = Workspace::new();
    ws.write("app", "aaaaa");
    let first = ws.call(&["find", "aa", "--also", "aaa", "--scope", "directory"], 0);
    assert_eq!(first["counts"], json!([2, 1]));
    // "aa" + "aa" + "a" becomes "aaa" + "aaa" + "a".
    ws.write("app", "aaaaaaa");
    let data = ws.verify(&first, 0);
    assert_eq!(data["counts"], json!([3, 2]));
    assert_eq!(data["replacement"]["verified_replacements"], 2);
}

#[test]
fn requires_two_distinct_literals_and_an_exclusive_assertion() {
    let ws = Workspace::new();
    ws.write("app", "OLD");
    for extra in [
        &[][..],
        &["--also", "OLD"],
        &["--also", "NEW", "--also", "THIRD"],
        &["--also", "NEW", "--regex"],
    ] {
        let mut args = vec!["find", "OLD", "--scope", "directory"];
        args.extend_from_slice(extra);
        let first = ws.call(&args, 0);
        assert!(first.get("baseline").is_none());
        ws.call(&["verify", id(&first), "--exact-replacement"], 3);
    }
    let first = ws.baseline(0);
    for (flag, value) in [
        ("--expect", "absent"),
        ("--expect", "present"),
        ("--expect-all", "absent,present"),
        ("--pattern", "0"),
    ] {
        ws.call(
            &["verify", id(&first), "--exact-replacement", flag, value],
            3,
        );
    }
}
