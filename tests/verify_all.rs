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

    fn git(&self, args: &[&str]) {
        let mut git = Command::new("git");
        for (key, _) in std::env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("GIT_")
            {
                git.env_remove(key);
            }
        }
        let output = git
            .current_dir(&self.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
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

#[test]
fn same_index_never_degrades_to_a_presence_check() {
    let ws = Workspace::new();
    for presence in [
        &["--expect", "absent"][..],
        &["--pattern", "0"],
        &["--expect-all", "absent,present"],
    ] {
        for options in [
            [&["--same-index"][..], presence],
            [presence, &["--same-index"][..]],
        ] {
            let mut args = vec!["verify", "invalid"];
            args.extend(options.concat());
            let error = ws.call(&args, 3);
            assert_eq!(error["error"], "same_index_requires_exact_replacement");
            assert!(error["hint"]
                .as_str()
                .unwrap()
                .contains("--exact-replacement"));
            assert!(error.get("verdict").is_none() && error.get("id").is_none());
        }
    }
}

fn index_only(ws: &Workspace, base: &Value, flags: &[&str], code: i32, reason: Option<&str>) {
    let saved = ws.stored_count();
    let mut args = vec!["verify", id(base), "--same-index"];
    args.extend_from_slice(flags);
    let result = ws.call(&args, code);
    let verdict = ["passed", "failed", "unknown"][code as usize];
    assert_eq!(result["cli_exit"], code);
    assert_eq!(result["kind"], "index_only");
    assert_eq!(result["worktree_checked"], false);
    assert_eq!(result["baseline_id"], id(base));
    assert_eq!(result["verdict"], verdict);
    assert_eq!(
        result["index_entries"],
        json!({"verdict": verdict, "reason": reason})
    );
    for field in [
        "id",
        "complete",
        "counts",
        "query",
        "hits",
        "issues",
        "files_read",
        "replacement",
        "edit_summary",
    ] {
        assert!(result.get(field).is_none(), "{field}: {result}");
    }
    assert!(!result.to_string().contains("private-fixture"));
    assert_eq!(ws.stored_count(), saved);
}

#[test]
fn positions_preserve_gaps_pages_and_original_text_in_storage() {
    let ws = Workspace::new();
    let path = "材料-🚀.cfg";
    ws.write(path, "🌍名 OLD private\nNEW private\n");
    ws.write("missing.cfg", [0xff]);
    ws.git(&["init", "-q", "--template="]);
    ws.git(&["add", "--", "."]);
    let args = ["find", "OLD", "--also", "NEW", "--scope", "tracked"];
    let search = ws.call(&[&args[..], &["--locations", "--limit", "1"]].concat(), 2);
    assert_eq!(search["locations"], true);
    assert_eq!(search["complete"], false);
    assert_eq!(search["has_more"], true);
    assert_eq!(search["counts"], json!([1, 1]));
    assert_eq!(search["issues"][0]["code"], "invalid_utf8");
    assert_eq!(search["issues"][0]["invalid_utf8_at"], 0);
    assert_eq!(
        search["hits"],
        json!([{"path":path,"line":1,"column":4,"pattern":0}])
    );
    assert!(!search.to_string().contains("private"));
    let review = ws.call(&[&args[..], &["--review", "--brief"]].concat(), 2);
    assert_eq!(review["reason"], "review_incomplete_search");
    assert_eq!(review["baseline"]["index_recheck"]["verdict"], "passed");
    assert_eq!(review["baseline"]["exact_ready"], false);
    assert_eq!(review["issues"], search["issues"]);
    let stored = ws.call(&["show", id(&search)], 2);
    assert_eq!(stored["hits"][0]["text"], "🌍名 OLD private");
    assert!(stored.get("locations").is_none());
    ws.write(path, "changed\n");
    let page = ws.call(&["show", id(&search), "--page", "2", "--locations"], 2);
    assert_eq!(page["stale_paths"], json!([path]));
    assert_eq!(page["has_more"], false);
    assert_eq!(page["issues"], search["issues"]);
    assert_eq!(
        page["hits"],
        json!([{"path":path,"line":2,"column":1,"pattern":1}])
    );
    assert!(!page.to_string().contains("private"));
}

#[test]
fn locations_are_json_and_never_stand_in_for_a_review() {
    let ws = Workspace::new();
    ws.write("工具.txt", "OLD secret\n");
    let run = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sash"))
            .current_dir(&ws.root)
            .env("SASH_STATE_DIR", &ws.state)
            .args(["find", "OLD", "--also", "NEW", "--locations"])
            .args(extra)
            .output()
            .unwrap()
    };
    for args in [
        vec!["--scope", "directory", "--no-store"],
        vec!["--scope", "directory", "--no-store", "--ascii-json"],
    ] {
        let out = run(&args);
        assert!(out.status.success(), "{out:?}");
        if args.contains(&"--ascii-json") {
            assert!(out.stdout.is_ascii());
        }
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(doc["hits"][0]["path"], "工具.txt");
        assert!(doc["id"].is_null());
        assert!(!doc.to_string().contains("secret"));
    }
    for flag in [
        "--review",
        "--compact",
        "--brief",
        "--preview-all",
        "--plan",
        "--numbered",
        "--read-matches",
        "--changes",
        "--context=1",
        "--page-bytes=512",
    ] {
        let out = run(&[flag]);
        assert!(!out.status.success(), "{flag}");
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(doc["cli_exit"], 3, "{flag}");
        assert!(
            doc["error"].as_str().unwrap().contains("cannot be used"),
            "{flag}"
        );
    }
}

#[test]
fn location_pages_never_turn_a_retention_limit_into_a_complete_capture() {
    let ws = Workspace::new();
    ws.write("many.txt", "OLD secret\n".repeat(2500));
    let first = ws.call(
        &[
            "find",
            "OLD",
            "--locations",
            "--scope",
            "directory",
            "--limit",
            "100",
        ],
        0,
    );
    assert_eq!(first["complete"], true);
    assert_eq!(first["capture_complete"], false);
    assert_eq!(first["total"], 2500);
    let retained = first["retained"].as_u64().unwrap();
    let page = retained.div_ceil(100).to_string();
    let last = ws.call(&["show", id(&first), "--page", &page, "--locations"], 0);
    assert_eq!(last["has_more"], false);
    assert_eq!(last["capture_complete"], false);
    assert_eq!(
        last["hits"].as_array().unwrap().last().unwrap()["line"],
        retained
    );
    assert!(!last.to_string().contains("secret"));
}

#[test]
fn stopped_search_distinguishes_decoded_nul_and_checks_staging_separately() {
    let ws = Workspace::new();
    ws.write("ok.cfg", "OLD\n");
    ws.write("gap.cfg", b"OLD\0");
    ws.git(&["init", "-q", "--template="]);
    ws.git(&["add", "--", "ok.cfg"]);
    let args = [
        "find",
        "OLD",
        "--also",
        "NEW",
        "--scope",
        "working",
        "--compact",
    ];
    let result = ws.call(&args, 2);
    assert_eq!(result["verdict"], "observed");
    assert_eq!(result["complete"], false);
    assert_eq!(result["compact"], false);
    assert_eq!(result["counts"], json!([1, 0]));
    assert_eq!(result["hits"][0]["path"], "ok.cfg");
    assert_eq!(
        result["issues"],
        json!([{
            "path": "gap.cfg", "code": "decoded_nul",
            "reason": "binary data or ambiguous encoding (control byte in decoded text)"
        }])
    );
    assert_eq!(result["baseline"]["exact_ready"], false);
    assert_eq!(
        result["baseline"]["index_recheck"],
        json!({"verdict":"passed","reason":null})
    );
    let page = ws.call(&["show", id(&result)], 2);
    assert_eq!(page["issues"], result["issues"]);
    assert!(page.get("baseline").is_none());

    for other in [
        ws.call(&[&args[..], &["--no-store"]].concat(), 2),
        ws.call(&["find", "OLD", "--also", "NEW", "--scope", "directory"], 2),
        ws.call(&["find", "OLD", "--scope", "working"], 2),
    ] {
        assert_eq!(other["issues"][0]["code"], "decoded_nul");
        assert!(other["baseline"].get("index_recheck").is_none());
    }
    ws.write("gap.cfg", b"OLD\x01");
    let non_nul = ws.call(&args, 2);
    assert_eq!(
        non_nul["issues"][0]["reason"],
        result["issues"][0]["reason"]
    );
    assert!(non_nul["issues"][0].get("code").is_none());
    ws.write("gap.cfg", "OLD");
    let complete = ws.call(&args, 0);
    assert_eq!(complete["baseline"]["index_ready"], true);
    assert!(complete["baseline"].get("index_recheck").is_none());
}

#[test]
fn index_only_ignores_read_gaps_but_detects_staging_outside_the_query() {
    let ws = Workspace::new();
    ws.write("main.cfg", "OLD private-fixture\n");
    ws.write("broken.cfg", [0xff]);
    ws.write("outside", "before\n");
    ws.git(&["init", "-q", "--template="]);
    ws.git(&["add", "--", "main.cfg", "broken.cfg", "outside"]);
    let base = ws.call(&["find", "OLD", "--also", "NEW", "-g", "*.cfg"], 2);
    assert_eq!(base["baseline"]["exact_ready"], false);
    assert_eq!(base["baseline"]["index_ready"], true);
    assert_eq!(base["baseline"]["index_recheck"]["verdict"], "passed");
    let record = ws
        .state
        .join("results-v1")
        .join(format!("{}.json", id(&base)));
    let saved = fs::read(&record).unwrap();
    index_only(&ws, &base, &[], 0, None);
    ws.write("outside", "private-fixture changed\n");
    index_only(&ws, &base, &["--compact"], 0, None);
    ws.git(&["add", "--", "outside"]);
    ws.write("outside", "before\n");
    index_only(&ws, &base, &[], 1, Some("staged_entries_changed"));
    let bad = ws.call(
        &[
            "verify",
            id(&base),
            "--same-index",
            "--keep-line",
            "main.cfg:1",
        ],
        3,
    );
    assert!(bad.get("verdict").is_none());
    assert_eq!(ws.stored_count(), 1);
    assert_eq!(fs::read(record).unwrap(), saved);
}

#[test]
fn index_only_requires_both_a_git_root_and_a_saved_index_digest() {
    let ws = Workspace::new();
    ws.write("file", "private-fixture\n");
    let directory = ws.call(&["find", "private-fixture", "--scope", "directory"], 0);
    index_only(
        &ws,
        &directory,
        &["--compact"],
        2,
        Some("git_root_required"),
    );

    ws.git(&["init", "-q", "--template="]);
    ws.git(&["add", "--", "file"]);
    let single = ws.call(&["find", "private-fixture"], 0);
    index_only(&ws, &single, &[], 0, None);
    // Simulate a record from before the index digest was saved.
    let path = ws
        .state
        .join("results-v1")
        .join(format!("{}.json", id(&single)));
    let mut legacy: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(legacy["value"]
        .as_object_mut()
        .unwrap()
        .remove("index_sha256")
        .is_some());
    fs::write(path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    index_only(&ws, &single, &[], 2, Some("baseline_index_unavailable"));
}

#[test]
fn selected_locations_survive_dense_earlier_matches_and_rechecks() {
    let ws = Workspace::new();
    ws.write("a", "NEW\n".repeat(2100));
    ws.write("b", format!("{}NEW OLD\n", "NEW\n".repeat(2100)));
    ws.write("c", "OLD\r\n");
    let source = ws.call(
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "--hit-pattern",
            "0",
            "--limit",
            "1",
            "--compact",
        ],
        0,
    );
    assert_eq!(source["counts"], json!([2, 4201]));
    assert_eq!(source["total"], 4203);
    assert_eq!(source["retained"], 2);
    assert_eq!(source["capture_complete"], false);
    assert_eq!(source["hit_capture_complete"], true);
    assert_eq!(source["hit_pattern"], 0);
    assert_eq!(source["has_more"], true);
    assert_eq!(source["hits"][0]["path"], "b");
    assert_eq!(source["hits"][0]["line"], 2101);
    assert_eq!(source["hits"][0]["column"], 5);
    assert_eq!(source["baseline"]["exact_ready"], true);

    ws.write("b", format!("{}NEW NEW\n", "NEW\n".repeat(2100)));
    ws.write("c", "NEW\r\n");
    let page = ws.call(&["show", id(&source), "--page", "2"], 0);
    assert_eq!(page["stale_paths"], json!(["c"]));
    assert_eq!(page["hits"][0]["text"], "OLD");
    assert_eq!(page["hit_pattern"], 0);
    assert_eq!(page["has_more"], false);
    let both = ws.verify(&source, "absent,present", 0);
    assert_checks(
        &both,
        "passed",
        &[("absent", 0, "passed"), ("present", 4203, "passed")],
    );
    for result in [
        both,
        ws.call(&["verify", id(&source), "--exact-replacement"], 0),
    ] {
        assert_eq!(result["verdict"], "passed");
        assert_eq!(result["counts"], json!([0, 4203]));
        assert_eq!(result["hits"], json!([]));
        assert_eq!(result["hit_pattern"], 0);
        assert_eq!(result["capture_complete"], false);
        assert_eq!(result["hit_capture_complete"], true);
    }
    let other = ws.call(
        &[
            "verify",
            id(&source),
            "--pattern",
            "1",
            "--expect",
            "present",
        ],
        0,
    );
    assert_eq!(other["counts"], json!([4203]));
    assert_eq!(other["hits"][0]["path"], "a");
    assert!(other.get("hit_pattern").is_none());
    // Changing a file whose locations were excluded must still fail.
    ws.write("a", "NEW\r\n".repeat(2100));
    let changed = ws.call(&["verify", id(&source), "--exact-replacement"], 1);
    assert_eq!(changed["replacement"]["mismatches"][0]["path"], "a");
}

#[test]
fn location_limit_is_independent_of_coverage_and_pattern_index() {
    let ws = Workspace::new();
    let invalid = ws.call(
        &["find", "OLD", "--scope", "directory", "--hit-pattern", "1"],
        3,
    );
    assert_eq!(invalid["error"], "invalid_pattern_index");
    ws.write("a", "NEW\n".repeat(2050));
    ws.write("b", "OLD");
    ws.write("bad", [0xff]);
    let dense = ws.call(
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "--hit-pattern",
            "1",
            "--no-store",
        ],
        2,
    );
    assert_eq!(dense["counts"], json!([1, 2050]));
    assert_eq!(dense["hits"][0]["pattern"], 1);
    assert_eq!(dense["retained"], 2048);
    assert_eq!(dense["hit_capture_complete"], false);
    assert_eq!(dense["complete"], false);
    assert!(dense["id"].is_null());
    let saved = ws.call(
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "--hit-pattern",
            "1",
        ],
        2,
    );
    let partial = ws.verify(&saved, "absent,present", 1);
    assert_checks(
        &partial,
        "failed",
        &[("absent", 1, "failed"), ("present", 2050, "passed")],
    );
    let verified = ws.call(
        &[
            "verify",
            id(&saved),
            "--pattern",
            "1",
            "--expect",
            "present",
        ],
        0,
    );
    assert_eq!(verified["confirmed"], 2050);
    assert_eq!(verified["hits"][0]["pattern"], 0);
    assert!(verified.get("hit_pattern").is_none());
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
