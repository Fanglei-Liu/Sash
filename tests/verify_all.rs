//! Exercise the installed CLI contract with isolated files and result storage.
use serde_json::{json, Value};
use std::{fs, path::PathBuf, process::Command};

struct Workspace {
    _temp: tempfile::TempDir,
    root: PathBuf,
    state: PathBuf,
}

impl Workspace {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let root = base.join("work");
        fs::create_dir(&root).unwrap();
        Self {
            _temp: temp,
            root,
            state: base.join("state"),
        }
    }

    fn write(&self, name: &str, data: impl AsRef<[u8]>) {
        fs::write(self.root.join(name), data).unwrap();
    }

    fn call(&self, args: &[&str], code: i32) -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_sash"))
            .current_dir(&self.root)
            .env("SASH_STATE_DIR", &self.state)
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
        serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|e| panic!("{args:?}: {e}: {output:?}"))
    }

    fn verify(&self, baseline: &Value, expectations: &str, code: i32) -> Value {
        self.call(
            &["verify", id(baseline), "--expect-all", expectations],
            code,
        )
    }

    fn stored_count(&self) -> usize {
        fs::read_dir(self.state.join("results-v1"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .count()
    }
}

fn id(data: &Value) -> &str {
    data["id"].as_str().expect("a saved observation")
}

fn assert_checks(data: &Value, verdict: &str, expected: &[(&str, usize, &str)]) {
    assert_eq!(data["verdict"], verdict, "{data}");
    let checks = data["checks"].as_array().expect("one check per pattern");
    assert_eq!(checks.len(), expected.len());
    for (i, &(expect, confirmed, result)) in expected.iter().enumerate() {
        assert_eq!(checks[i]["pattern"], i);
        assert_eq!(checks[i]["expect"], expect);
        assert_eq!(checks[i]["confirmed"], confirmed);
        assert_eq!(checks[i]["verdict"], result);
        assert!(checks[i]["delta"].is_object());
    }
}

#[test]
fn many_files_keep_page_order_and_a_survivor_despite_gaps() {
    let ws = Workspace::new();
    for i in (0..72).rev() {
        ws.write(&format!("item-{i:02}"), "OLD");
    }
    let first = ws.call(
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "--limit",
            "10",
        ],
        0,
    );
    let page = |data: &Value| ws.call(&["show", id(data), "--page", "4"], 0);
    let before = page(&first);
    for i in 0..71 {
        ws.write(&format!("item-{i:02}"), "NEW");
    }
    ws.write("item-32", [0xff]);
    fs::remove_file(ws.root.join("item-01")).unwrap();
    let result = ws.verify(&first, "absent,present", 1);
    assert_checks(
        &result,
        "failed",
        &[("absent", 1, "failed"), ("present", 69, "passed")],
    );
    assert_eq!(result["complete"], false);
    assert_eq!(result["issue_count"], 2);
    assert_eq!(result["issues"][0]["path"], "item-32");
    assert_eq!(result["issues"][1]["reason"], "scope_shrank");
    let after = ws.call(&["show", id(&result), "--page", "4"], 2);
    assert_eq!(after["issues"], result["issues"]);
    assert_eq!(after["hits"][0]["path"], "item-31");
    assert_eq!(after["hits"][1]["path"], "item-33");
    let original = page(&first);
    assert_eq!(original["hits"], before["hits"]);
    assert_eq!(original["stale_paths"].as_array().unwrap().len(), 10);
    ws.write("item-71", "NEW");
    let unknown = ws.verify(&first, "absent,present", 2);
    assert_checks(
        &unknown,
        "unknown",
        &[("absent", 0, "unknown"), ("present", 70, "passed")],
    );
}

#[test]
fn regex_rechecks_preserve_each_baseline_and_both_saved_pages() {
    let ws = Workspace::new();
    ws.write("a", "OLD_1 NEW_1 OLD_2 OLD_3");
    let first = ws.call(
        &[
            "find",
            "OLD_[0-9]",
            "--also",
            "NEW_[0-9]",
            "--regex",
            "--scope",
            "directory",
            "--limit",
            "1",
        ],
        0,
    );
    let page = |data: &Value| ws.call(&["show", id(data), "--page", "2"], 0);
    let before = page(&first);
    assert_eq!(first["counts"], json!([3, 1]));
    assert_eq!(before["hits"][0]["pattern"], 1);

    ws.write("a", "NEW_1 NEW_2");
    let updated = ws.verify(&first, "absent,present", 0);
    assert_checks(
        &updated,
        "passed",
        &[("absent", 0, "passed"), ("present", 2, "passed")],
    );
    assert_eq!(updated["complete"], true);
    assert_eq!(updated["issues"], json!([]));
    assert_eq!(updated["total"], 2);
    assert_eq!(updated["counts"], json!([0, 2]));
    assert_eq!(updated["query"], first["query"]);
    assert_ne!(id(&first), id(&updated));
    assert_eq!(updated["checks"][0]["delta"]["removed"], 3);
    assert_eq!(updated["checks"][1]["delta"]["added"], 1);
    assert_eq!(updated["checks"][1]["delta"]["remaining"], 1);
    let after = page(&updated);
    assert_ne!(before["hits"], after["hits"]);
    assert_eq!(after["hits"][0]["pattern"], 1);

    let retry = ws.verify(&updated, "absent,present", 0);
    assert_eq!(retry["counts"], updated["counts"]);
    assert_eq!(retry["checks"][0]["delta"]["removed"], 0);
    assert_eq!(retry["checks"][1]["delta"]["added"], 0);
    assert_eq!(retry["checks"][1]["delta"]["remaining"], 2);

    ws.write("a", "OLD_9");
    let regressed = ws.verify(&retry, "absent,present", 1);
    assert_checks(
        &regressed,
        "failed",
        &[("absent", 1, "failed"), ("present", 0, "failed")],
    );
    assert_eq!(regressed["checks"][0]["delta"]["added"], 1);
    assert_eq!(regressed["checks"][1]["delta"]["removed"], 2);
    for (base, frozen) in [(&first, before), (&updated, after)] {
        let shown = page(base);
        assert_eq!(shown["hits"], frozen["hits"]);
        assert_eq!(shown["counts"], frozen["counts"]);
        assert_eq!(shown["stale_paths"], json!(["a"]));
    }
}

#[test]
fn a_confirmed_counterexample_beats_unknown_in_either_order() {
    let ws = Workspace::new();
    ws.write("a", "OLD NEW KEEP");
    let base = ws.call(
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--also",
            "KEEP",
            "--scope",
            "directory",
        ],
        0,
    );
    ws.write("a", "KEEP");
    ws.write("bad", [0xff]);
    let unknown = ws.verify(&base, "absent,present,present", 2);
    assert_checks(
        &unknown,
        "unknown",
        &[
            ("absent", 0, "unknown"),
            ("present", 0, "unknown"),
            ("present", 1, "passed"),
        ],
    );
    assert_eq!(unknown["complete"], false);
    assert_eq!(unknown["issues"][0]["path"], "bad");
    let last = ws.verify(&base, "absent,present,absent", 1);
    assert_checks(
        &last,
        "failed",
        &[
            ("absent", 0, "unknown"),
            ("present", 0, "unknown"),
            ("absent", 1, "failed"),
        ],
    );
    ws.write("a", "OLD KEEP");
    let first = ws.verify(&base, "absent,present,present", 1);
    assert_checks(
        &first,
        "failed",
        &[
            ("absent", 1, "failed"),
            ("present", 0, "unknown"),
            ("present", 1, "passed"),
        ],
    );
    ws.write("a", "OLD NEW KEEP");
    let proven = ws.verify(&base, "present,present,present", 0);
    assert_checks(
        &proven,
        "passed",
        &[
            ("present", 1, "passed"),
            ("present", 1, "passed"),
            ("present", 1, "passed"),
        ],
    );
    assert_eq!(proven["complete"], false);
}

#[test]
fn changed_encoding_is_not_a_witness_even_if_the_raw_counts_match() {
    let ws = Workspace::new();
    ws.write("legacy", [0xff, 0xfe, 0x2d, 0x4e]); // UTF-16LE 中
    let base = ws.call(
        &[
            "find",
            "中",
            "--also",
            "N",
            "--also",
            "OK",
            "--scope",
            "directory",
        ],
        0,
    );
    ws.write("legacy", [0x2d, 0x4e]); // Same UTF-16LE, also valid UTF-8 "-N".
    ws.write("other", "OK");
    let checked = ws.verify(&base, "absent,present,present", 2);
    assert_eq!(checked["counts"], json!([0, 1, 1]));
    assert_eq!(checked["issues"][0]["reason"], "encoding_changed");
    assert_checks(
        &checked,
        "unknown",
        &[
            ("absent", 0, "unknown"),
            ("present", 0, "unknown"),
            ("present", 1, "passed"),
        ],
    );
    assert_eq!(checked["checks"][0]["delta"]["removed"], 0);
    assert_eq!(checked["checks"][1]["delta"]["added"], 0);
    let retry = ws.verify(&checked, "absent,absent,present", 2);
    assert_eq!(retry["checks"][1]["verdict"], "unknown");
}

#[test]
fn duplicate_patterns_and_unretained_hits_still_count_without_storing() {
    let ws = Workspace::new();
    ws.write("a", "before");
    let first = ws.call(
        &[
            "find",
            "x",
            "--also",
            "end",
            "--also",
            "x",
            "--scope",
            "directory",
            "--limit",
            "1",
        ],
        0,
    );
    ws.write("a", format!("{}end", "x".repeat(2200)));
    let saved = ws.stored_count();
    let result = ws.call(
        &[
            "verify",
            id(&first),
            "--expect-all",
            "present,absent,present",
            "--no-store",
        ],
        1,
    );
    assert_checks(
        &result,
        "failed",
        &[
            ("present", 2200, "passed"),
            ("absent", 1, "failed"),
            ("present", 2200, "passed"),
        ],
    );
    assert_eq!(result["counts"], json!([2200, 1, 2200]));
    assert_eq!(result["total"], 4401);
    assert_eq!(result["capture_complete"], false);
    assert_eq!(result["complete"], true);
    assert_eq!(result["hits"].as_array().unwrap().len(), 1);
    assert!(result["id"].is_null());
    assert_eq!(ws.stored_count(), saved);
}

#[test]
fn unchanged_totals_do_not_cancel_moves_between_files() {
    let ws = Workspace::new();
    ws.write("a", "X X");
    ws.write("b", "Y");
    let base = ws.call(&["find", "X", "--also", "Y", "--scope", "directory"], 0);
    ws.write("a", "Y");
    ws.write("b", "X X");
    let moved = ws.verify(&base, "present,present", 0);
    assert_eq!(moved["counts"], base["counts"]);
    for (n, count) in [2, 1].into_iter().enumerate() {
        let delta = &moved["checks"][n]["delta"];
        assert_eq!(delta["added"], count);
        assert_eq!(delta["removed"], count);
        assert_eq!(delta["remaining"], 0);
    }
}

#[test]
fn rejects_wrong_arity_unknown_values_and_conflicting_switches_without_saving() {
    let ws = Workspace::new();
    ws.write("a", "NEW");
    let pair = ws.call(&["find", "OLD", "--also", "NEW", "--scope", "directory"], 0);
    let single = ws.call(&["find", "OLD", "--scope", "directory"], 0);
    let saved = ws.stored_count();
    for args in [
        &["--expect-all"][..],
        &["--expect-all", "absent"],
        &["--expect-all", "absent,present,present"],
        &["--expect-all", "absent,maybe"],
        &["--expect-all", "absent,,present"],
        &["--expect-all", "absent,present", "--expect", "absent"],
        &["--expect", "present", "--expect-all", "absent,present"],
        &["--pattern", "0", "--expect-all", "absent,present"],
    ] {
        let mut command = vec!["verify", id(&pair)];
        command.extend_from_slice(args);
        let result = ws.call(&command, 3);
        assert!(result["error"].is_string(), "{command:?}");
    }
    ws.verify(&single, "absent", 3);
    ws.verify(&single, "absent,present", 3);
    assert_eq!(ws.stored_count(), saved);
}
