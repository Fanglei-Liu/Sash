//! External edits are judged against one observation of every source literal.
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const CHAIN: &[&str] = &["find", "--pair", "A", "B", "--pair", "B", "C"];

fn git(root: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            cmd.env_remove(key);
        }
    }
    let out = cmd
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
}

fn repo(text: &str) -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-q", "--template="]);
    fs::write(root.join("app.ini"), text).unwrap();
    git(&root, &["add", "--", "app.ini"]);
    (temp, root)
}

fn call(root: &Path, args: &[&str], code: i32) -> Value {
    let mut args = args.to_vec();
    let position = args.iter().position(|&a| a == "--").unwrap_or(args.len());
    args.insert(position, "--json");
    let out = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(&args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["cli_exit"], code);
    if code != 0 {
        assert!(data.get("receipt").is_none(), "{data}");
    }
    data
}

#[test]
fn paired_exceptions_chosen_after_review_match_a_fresh_baseline() {
    let (_temp, root) = repo("partly staged\n");
    let index = fs::read(root.join(".git/index")).unwrap();
    let main = root.join("app.ini");
    let help = root.join("提示.ini");
    let wide = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<_>>()
    };
    fs::write(&main, "🎞 a bb a\r\na bb\r\nbb").unwrap();
    fs::write(&help, wide("\u{feff}bb\r\nbb")).unwrap();
    let query = [
        "find", "--pair", "a", "long", "--pair", "bb", "a", "--scope", "working", "--review",
        "--brief",
    ];
    let keep = ["--keep-line", "提示.ini:2", "--keep-line", "app.ini:2"];
    let early = call(&root, &[&query[..], &keep].concat(), 0);
    let late = call(&root, &query, 0);
    assert_eq!(late["baseline"]["keep_on_verify"], true);
    assert_eq!(late["baseline"]["planned_replacements"], 8);
    assert_eq!(early["baseline"]["planned_replacements"], 5);
    assert_ne!(early["baseline"]["keep_on_verify"], true);
    let id = late["id"].as_str().unwrap();
    let record = root
        .parent()
        .unwrap()
        .join("state/results-v1")
        .join(format!("{id}.json"));
    let original = fs::read(&record).unwrap();
    let check = ["verify", id, "--receipt"];
    for (lines, reason) in [
        (vec!["app.ini:1", "app.ini:1"], "duplicate_keep_line"),
        (vec!["app.ini:90"], "keep_line_without_match"),
        (
            vec![
                "app.ini:1",
                "app.ini:2",
                "app.ini:3",
                "提示.ini:1",
                "提示.ini:2",
            ],
            "no_planned_replacements",
        ),
    ] {
        let args: Vec<_> = check
            .iter()
            .copied()
            .chain(lines.into_iter().flat_map(|line| ["--keep-line", line]))
            .collect();
        assert_eq!(call(&root, &args, 3)["error"], reason);
    }
    let verify = |exit| call(&root, &[&check[..], &keep].concat(), exit);

    let expected = "🎞 long a long\r\na bb\r\na";
    fs::write(&main, expected).unwrap();
    verify(1); // The second source also occurs on its own in another file.
    fs::write(&help, wide("\u{feff}a\r\nbb")).unwrap();
    let ok = verify(0);
    let reference = call(
        &root,
        &["verify", early["id"].as_str().unwrap(), "--receipt"],
        0,
    );
    assert_eq!(ok["receipt"], reference["receipt"]);
    assert_eq!(ok["replacement"]["keep_line_source"], "verify");
    assert_eq!(ok["replacement"]["planned_replacements"], 5);
    assert_eq!(ok["replacement"]["verified_replacements"], 5);
    assert_eq!(ok["edit_summary"]["protected_occurrences"], 3);
    assert_eq!(ok["index_entries"]["verdict"], "passed");
    assert_eq!(fs::read(&record).unwrap(), original);
    call(&root, &check, 1); // No mutation of the original saved rule.
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);

    fs::write(&main, expected.replace("a bb\r\n", "a a\r\n")).unwrap();
    verify(1);
    fs::write(&main, expected.replace("\r\n", "\n")).unwrap();
    verify(1);
    fs::write(&main, expected).unwrap();
    git(&root, &["add", "--", "app.ini"]);
    assert_eq!(verify(1)["index_entries"]["verdict"], "failed");
}

#[test]
fn only_the_original_paired_review_can_defer_choices() {
    let (_temp, root) = repo("A B\nA B\n");
    let saved = call(&root, &[CHAIN, &["--review"]].concat(), 0);
    let id = saved["id"].as_str().unwrap();
    let failed = call(&root, &["verify", id, "--receipt"], 1);
    let rechecked = failed["id"].as_str().unwrap();
    assert_ne!(rechecked, id);

    // Both snapshots observed identical bytes and complete source positions.
    // Only the first one issued a review for choosing original lines.
    fs::write(root.join("app.ini"), "B C\nA B\n").unwrap();
    let check = |baseline, exit| {
        call(
            &root,
            &["verify", baseline, "--receipt", "--keep-line", "app.ini:2"],
            exit,
        )
    };
    assert_eq!(check(rechecked, 3)["error"], "keep_on_verify_unavailable");
    assert_eq!(check(id, 0)["replacement"]["verified_replacements"], 2);
}

#[test]
fn an_exception_cannot_hide_an_entire_canceled_edit() {
    let (_temp, root) = repo("ABC\nA");
    let saved = call(
        &root,
        &["find", "--pair", "A", "AB", "--pair", "BC", "C", "--review"],
        0,
    );
    assert_eq!(saved["baseline"]["keep_on_verify"], true);
    let id = saved["id"].as_str().unwrap();
    // The two active changes on the first line would yield the original
    // bytes. No evidence distinguishes this outcome from skipping the file.
    let outcome = call(
        &root,
        &["verify", id, "--receipt", "--keep-line", "app.ini:2"],
        1,
    );
    assert_ne!(outcome["replacement"]["verdict"], "passed");
    fs::write(root.join("app.ini"), "ABC\nAB").unwrap();
    call(
        &root,
        &["verify", id, "--receipt", "--keep-line", "app.ini:1"],
        0,
    );
}

#[test]
fn chain_preserves_both_sources_on_kept_rows_and_checks_the_whole_scope() {
    let (_temp, root) = repo("already staged\n");
    let index = || fs::read(root.join(".git/index")).unwrap();
    let before = index();
    let wide = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    let app = root.join("app.ini");
    let help = root.join("帮助.txt");
    let stable = root.join("stable.txt");
    fs::write(&app, "🚢 A B C\r\nA B A\r\n").unwrap();
    fs::write(&help, wide("\u{feff}🙂 B\r\n")).unwrap();
    fs::write(&stable, "v=300\n").unwrap();
    let flags = [
        "--scope",
        "working",
        "--keep-line",
        "app.ini:2",
        "--limit",
        "1",
    ];
    let saved = call(&root, &[CHAIN, &flags].concat(), 0);
    assert_eq!(saved["counts"], json!([3, 3, 3, 1]));
    assert_eq!(saved["baseline"]["exact_ready"], true);
    assert_eq!(saved["baseline"]["index_ready"], true);
    assert_eq!(saved["baseline"]["planned_replacements"], 3);
    let id = saved["id"].as_str().unwrap();
    let verify = ["verify", id, "--receipt"];
    let correct = "🚢 B C C\r\nA B A\r\n";
    fs::write(&app, correct).unwrap();

    // This file contains only the second source. An unchanged file must fail.
    let missed = call(&root, &verify, 1);
    assert_eq!(missed["replacement"]["mismatches"][0]["path"], "帮助.txt");
    fs::write(&help, wide("\u{feff}🙂 C\r\n")).unwrap();
    fs::write(&stable, "v=301\n").unwrap();
    let wrong = call(&root, &verify, 1);
    assert_eq!(wrong["replacement"]["mismatches"][0]["path"], "stable.txt");
    fs::write(&stable, "v=300\n").unwrap();
    // Moving a replacement to the protected line leaves every count intact.
    fs::write(&app, "🚢 A C C\r\nB B A\r\n").unwrap();
    let moved = call(&root, &verify, 1);
    assert_eq!(moved["replacement"]["mismatches"][0]["path"], "app.ini");
    fs::write(&app, correct).unwrap();
    let ok = call(&root, &verify, 0);
    assert_eq!(ok["counts"], json!([2, 2, 2, 3]));
    assert_eq!(ok["counts"], moved["counts"]);
    assert_eq!(ok["replacement"]["original_occurrences"], 6);
    assert_eq!(ok["replacement"]["verified_replacements"], 3);
    assert_eq!(ok["edit_summary"]["protected_occurrences"], 3);
    assert_eq!(ok["edit_summary"]["old_count"], 4);
    assert_eq!(ok["receipt"]["changed"], json!(["app.ini", "帮助.txt"]));
    // The newly produced B is a remaining source, not a protected occurrence.
    assert_eq!(
        ok["receipt"]["remaining"],
        json!([
            {"path":"app.ini","pattern":0,"positions":[[2,1],[2,5]]},
            {"path":"app.ini","pattern":2,"positions":[[1,3],[2,3]]}
        ])
    );
    assert_eq!(index(), before);
    git(&root, &["add", "--", "app.ini"]);
    let staged = call(&root, &verify, 1);
    assert_eq!(staged["replacement"]["verdict"], "passed");
    assert_eq!(staged["index_entries"]["verdict"], "failed");
}

#[test]
fn sequential_replacement_and_unchanged_swaps_do_not_pass() {
    let original = "A B\n";
    let (_temp, root) = repo(original);
    let app = root.join("app.ini");
    let chain = call(&root, CHAIN, 0);
    let swap = call(&root, &["find", "--pair", "A", "B", "--pair", "B", "A"], 0);
    let check = |search: &Value, code| {
        call(
            &root,
            &[
                "verify",
                search["id"].as_str().unwrap(),
                "--exact-replacement",
                "--same-index",
            ],
            code,
        )
    };
    let unchanged = check(&swap, 1);
    assert_eq!(unchanged["counts"], swap["counts"]);
    fs::write(&app, original.replace('A', "B").replace('B', "C")).unwrap();
    assert_eq!(check(&chain, 1)["replacement"]["verdict"], "failed");
    fs::write(&app, "B A\n").unwrap();
    let swapped = check(&swap, 0);
    assert_eq!(swapped["counts"], swap["counts"]);
    assert_eq!(swapped["replacement"]["verified_replacements"], 2);
}

#[test]
fn conflicting_original_intervals_have_a_unicode_position_before_any_edit() {
    let original = "hit_pattern pattern_map\r\n🚢 x hit_pattern_map\r\n";
    let (_temp, root) = repo(original);
    let args = [
        "find",
        "--pair",
        "hit_pattern",
        "query",
        "--pair",
        "pattern_map",
        "options",
    ];
    let result = call(&root, &args, 0);
    let base = &result["baseline"];
    assert_eq!(base["exact_ready"], false);
    assert_eq!(base["reason"], "overlapping_replacements");
    assert!(base["planned_replacements"].is_null());
    assert_eq!(base["path"], "app.ini");
    assert_eq!(
        base["conflict"],
        json!({"line":2,"column":9,"previous_pair":0,"pair":1})
    );
    assert_eq!(fs::read_to_string(root.join("app.ini")).unwrap(), original);
    let id = result["id"].as_str().unwrap();
    let verify = call(&root, &["verify", id, "--exact-replacement"], 2);
    assert_eq!(verify["verdict"], "unknown");
}

#[test]
fn missing_second_source_positions_prevent_a_partial_receipt() {
    let (_temp, root) = repo(&format!("{}B\n", "A\n".repeat(2050)));
    let first = call(&root, CHAIN, 0);
    assert_eq!(first["baseline"]["exact_ready"], true);
    let id = first["id"].as_str().unwrap();
    fs::write(root.join("app.ini"), format!("{}C\n", "B\n".repeat(2050))).unwrap();
    let limited = call(&root, &["verify", id, "--receipt"], 2);
    assert_eq!(limited["reason"], "receipt_incomplete_locations");
    assert_eq!(limited["replacement"]["verdict"], "passed");
    assert_eq!(limited["index_entries"]["verdict"], "passed");
    assert_eq!(limited["edit_summary"]["old_count"], 2050);
    let exact = call(
        &root,
        &["verify", id, "--exact-replacement", "--same-index"],
        0,
    );
    assert_eq!(exact["replacement"]["verified_replacements"], 2051);
}

#[test]
fn absent_rules_and_canceling_edits_cannot_prove_a_change() {
    let (_temp, root) = repo("ABC\n");
    for (args, reason) in [
        (["A", "AB", "--pair", "BC", "C"], "pairs_cancel_out"),
        (["A", "B", "--pair", "absent", "Z"], "pair_without_matches"),
    ] {
        let saved = call(&root, &[&["find", "--pair"][..], &args].concat(), 0);
        assert_eq!(saved["baseline"]["exact_ready"], false);
        assert_eq!(saved["baseline"]["reason"], reason);
        let id = saved["id"].as_str().unwrap();
        if reason == "pair_without_matches" {
            assert_eq!(saved["baseline"]["pair"], 1);
            fs::write(root.join("app.ini"), "BBC\n").unwrap();
        }
        let checked = call(&root, &["verify", id, "--receipt"], 2);
        assert!(checked.get("receipt").is_none());
    }
}

#[test]
fn flag_names_remain_literals_and_single_pattern_rechecks_drop_the_rules() {
    let (_temp, root) = repo("--color color_key\n");
    let saved = call(
        &root,
        &[
            "find",
            "--simultaneous",
            "--also=--style",
            "--also",
            "color_key",
            "--also",
            "style_key",
            "--",
            "--color",
        ],
        0,
    );
    let id = saved["id"].as_str().unwrap();
    assert_eq!(saved["baseline"]["exact_ready"], true);
    fs::write(root.join("app.ini"), "--style style_key\n").unwrap();
    let checked = call(
        &root,
        &["verify", id, "--pattern", "2", "--expect", "absent"],
        0,
    );
    assert_eq!(checked["query"]["query"], "color_key");
    assert!(checked["query"].get("simultaneous").is_none());
    let all = call(
        &root,
        &["verify", id, "--exact-replacement", "--same-index"],
        0,
    );
    assert_eq!(all["replacement"]["verified_replacements"], 2);
    call(
        &root,
        &[
            "verify",
            id,
            "--exact-replacement",
            "--keep-line",
            "app.ini:1",
        ],
        3,
    );
    call(&root, &["plan", id], 3);
}

#[test]
fn missing_pair_values_cannot_consume_storage_or_format_flags() {
    let (temp, root) = repo("A B C\n");
    let incomplete = ["find", "--pair", "A", "B", "--pair", "C"];
    call(&root, &incomplete, 3);
    call(&root, &[&incomplete[..], &["--no-store"]].concat(), 3);
    assert!(!temp.path().join("state").exists());
}

#[test]
fn ordinary_receipt_recovers_late_sources_without_changing_saved_pages() {
    let padding = "C\r\n".repeat(2400);
    let (_temp, root) = repo(&format!("{padding}🪶 A B A\r\nA B\n"));
    let options = ["--keep-line", "app.ini:2402", "--limit", "1"];
    let saved = call(&root, &[CHAIN, &options].concat(), 0);
    let reviewed = call(&root, &[CHAIN, &options, &["--review"]].concat(), 0);
    let id = saved["id"].as_str().unwrap();
    let verify = |id, exit| call(&root, &["verify", id, "--receipt"], exit);
    fs::write(root.join("app.ini"), format!("{padding}🪶 B C B\r\nA B\n")).unwrap();
    let result = verify(id, 0);
    assert_eq!(result["query"], saved["query"]);
    assert_eq!(result["retained"], 2048);
    assert_eq!(result["capture_complete"], false);
    assert_eq!(result["edit_summary"]["old_locations_truncated"], true);
    assert_eq!(result["counts"], json!([1, 3, 3, 2401]));
    assert_eq!(
        result["receipt"]["remaining"],
        json!([
            {"path":"app.ini","pattern":0,"positions":[[2402,1]]},
            {"path":"app.ini","pattern":2,"positions":[[2401,3],[2401,7],[2402,3]]}
        ])
    );
    let focused = verify(reviewed["id"].as_str().unwrap(), 0);
    assert_eq!(result["receipt"], focused["receipt"]);
    let fresh = result["id"].as_str().unwrap();
    for key in [id, fresh] {
        let page = call(&root, &["show", key, "--page", "2048"], 0);
        assert_eq!(page["hits"][0]["pattern"], 3);
        assert_eq!(page["hits"][0]["line"], 2048);
    }
    git(&root, &["add", "--", "app.ini"]);
    let rejected = verify(id, 1);
    assert_eq!(rejected["index_entries"]["verdict"], "failed");
}

#[test]
fn frequent_destinations_do_not_hide_source_rows_or_final_positions() {
    let padding = "C\r\n".repeat(2500);
    let (_temp, root) = repo(&format!("{padding}🚢 A B A\r\nA B\n"));
    let standard = call(&root, CHAIN, 0);
    assert_eq!(standard["retained"], 2048);
    assert_eq!(standard["capture_complete"], false);
    let flags = [
        "--review",
        "--keep-line",
        "app.ini:2502",
        "--context",
        "1",
        "--limit",
        "1",
    ];
    let report = call(&root, &[CHAIN, &flags].concat(), 0);
    assert_eq!(report["kind"], "pair_review");
    assert_eq!(report["counts"], json!([3, 2, 2, 2500]));
    assert_eq!(report["hit_capture_complete"], true);
    assert_eq!(report["capture_complete"], false);
    assert_eq!(report["source_count"], 5);
    assert_eq!(report["baseline"]["planned_replacements"], 3);
    assert_eq!(
        report["review"]["files"],
        json!([{
            "path":"app.ini", "encoding":"utf-8", "count":5,
            "rows":[[2501,[[0,3],[2,5],[0,7]],"🚢 A B A"],[2502,[[0,1],[2,3]],"A B"]],
            "nearby":[[2500,"C"]]
        }])
    );
    let brief = call(&root, &[CHAIN, &flags, &["--brief"]].concat(), 0);
    assert_eq!(brief["kind"], "brief_pair_review");
    assert_eq!(brief["review"], report["review"]);
    assert_eq!(brief["query"]["keep_lines"], json!(["app.ini:2502"]));
    let id = report["id"].as_str().unwrap();
    fs::write(root.join("app.ini"), format!("{padding}🚢 B C B\r\nA B\n")).unwrap();
    let before = call(&root, &["show", id, "--page", "2"], 0);
    assert_eq!(before["hits"][0]["pattern"], 2);
    assert_eq!(before["hits"][0]["text"], "🚢 A B A");
    let after = call(&root, &["verify", id, "--receipt"], 0);
    assert_eq!(after["counts"], json!([1, 3, 3, 2501]));
    assert_eq!(after["source_count"], 4);
    assert_eq!(after["hit_capture_complete"], true);
    assert_eq!(
        after["receipt"]["remaining"],
        json!([
            {"path":"app.ini","pattern":0,"positions":[[2502,1]]},
            {"path":"app.ini","pattern":2,"positions":[[2501,3],[2501,7],[2502,3]]}
        ])
    );
    let after_id = after["id"].as_str().unwrap();
    let page = call(&root, &["show", after_id, "--page", "3"], 0);
    assert_eq!(page["hits"][0]["line"], 2502);
    let single = call(
        &root,
        &["verify", id, "--pattern", "3", "--expect", "present"],
        0,
    );
    assert_eq!(single["counts"], json!([2501]));
    assert!(single["query"].get("source_hits_only").is_none());
}

#[test]
fn paired_late_choices_need_every_source_and_reversible_gbk_bytes() {
    let (_temp, root) = repo("partly staged\n");
    let file = root.join("app.ini");
    let args = [
        "find",
        "--pair",
        "X",
        "Y",
        "--pair",
        "€",
        "中",
        "--encoding",
        "app.ini=gbk",
        "--review",
    ];
    // Two different byte sequences decode to the same second source.
    fs::write(&file, b"X\r\n\xa2\xe3\r\n\x80").unwrap();
    let ambiguous = call(&root, &args, 0);
    assert_eq!(ambiguous["baseline"]["exact_ready"], true);
    assert_ne!(ambiguous["baseline"]["keep_on_verify"], true);
    let id = ambiguous["id"].as_str().unwrap();
    let refused = call(
        &root,
        &["verify", id, "--receipt", "--keep-line", "app.ini:2"],
        3,
    );
    assert_eq!(refused["error"], "keep_on_verify_unavailable");

    // Find-time choices can project directly from the original bytes.
    let kept = call(
        &root,
        &[&args[..], &["--keep-line", "app.ini:2"]].concat(),
        0,
    );
    fs::write(&file, b"Y\r\n\xa2\xe3\r\n\xd6\xd0").unwrap();
    call(
        &root,
        &["verify", kept["id"].as_str().unwrap(), "--receipt"],
        0,
    );
    fs::write(&file, b"X\r\n\xd6\xd0\r\nX").unwrap();
    let ready = call(
        &root,
        &[
            "find",
            "--pair",
            "X",
            "Y",
            "--pair",
            "中",
            "国",
            "--encoding",
            "app.ini=gbk",
            "--review",
        ],
        0,
    );
    assert_eq!(ready["baseline"]["keep_on_verify"], true);
    let id = ready["id"].as_str().unwrap();
    fs::write(&file, b"Y\r\n\xd6\xd0\r\nY").unwrap();
    let args = ["verify", id, "--receipt", "--keep-line", "app.ini:2"];
    let ok = call(&root, &args, 0);
    assert_eq!(
        ok["receipt"]["remaining"],
        json!([{"path":"app.ini","pattern":2,"positions":[[2,1]]}])
    );
    let record = root
        .parent()
        .unwrap()
        .join("state/results-v1")
        .join(format!("{id}.json"));
    let mut data: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    // A saved result must still contain positions for every pair.
    let hits = data["value"]["paired_sources_v1"]["hits"]
        .as_array_mut()
        .unwrap();
    assert_eq!(hits.len(), 3);
    hits.remove(1);
    fs::write(record, serde_json::to_vec(&data).unwrap()).unwrap();
    assert_eq!(call(&root, &args, 3)["error"], "keep_on_verify_unavailable");
}

#[test]
fn numbered_pair_review_keeps_source_patterns_mapping_and_pages() {
    let (_temp, root) = repo("A B\n");
    fs::write(root.join("0.ini"), "C\n".repeat(2500)).unwrap();
    fs::write(root.join("1"), "# B\n").unwrap();
    fs::write(root.join("z.ini"), "B\n").unwrap();
    let args = [CHAIN, &["--scope", "working", "--review", "--limit", "1"]].concat();
    let plain = call(&root, &[args.as_slice(), &["--brief"]].concat(), 0);
    let mut review = call(&root, &[args.as_slice(), &["--numbered"]].concat(), 0);
    assert_eq!(review["kind"], "numbered_pair_review");
    assert_eq!(review["counts"], json!([1, 3, 3, 2500]));
    assert_eq!(
        review["review"]["files"][1]["rows"],
        json!([[1, [[0, 1], [2, 3]], "A B"]])
    );
    for (i, name) in ["1", "app.ini", "z.ini"].iter().enumerate() {
        let row = review["review"]["files"][i].as_object_mut().unwrap();
        assert_eq!(row.remove("file"), Some(json!(i + 1)));
        assert_eq!(row["path"], *name);
    }
    for field in [
        "review",
        "query",
        "counts",
        "baseline",
        "boundary",
        "observation",
        "complete",
        "issues",
    ] {
        assert_eq!(review[field], plain[field], "{field}");
    }
    let id = review["id"].as_str().unwrap();
    let page = call(&root, &["show", id, "--page", "4"], 0);
    assert_eq!(page["hits"][0]["path"], "z.ini");
    assert_eq!(page["hits"][0]["pattern"], 2);
    fs::write(root.join("app.ini"), "B C\n").unwrap();
    fs::write(root.join("z.ini"), "C\n").unwrap();
    let after = call(&root, &["verify", id, "--receipt", "--keep-line", "1:1"], 0);
    assert_eq!(
        after["receipt"],
        json!({
            "changed":["app.ini","z.ini"],
            "remaining":[{"path":"1","pattern":2,"positions":[[1,3]]},
                         {"path":"app.ini","pattern":2,"positions":[[1,1]]}]
        })
    );
}

#[test]
fn paired_table_splits_only_at_complete_directories_and_preserves_exceptions() {
    let (_temp, root) = repo("A B\n");
    fs::create_dir(root.join("app")).unwrap();
    fs::write(root.join("app/keep.ini"), "# B\n").unwrap();
    let args = [
        CHAIN,
        &[
            "--scope",
            "working",
            "--review",
            "--numbered",
            "--file-table",
        ],
    ]
    .concat();
    let table = call(&root, &args, 0);
    assert_eq!(table["kind"], "numbered_pair_table");
    assert_eq!(
        table["review"],
        json!({
            "path_prefix": "",
            "columns": ["file","suffix","encoding","count","rows"],
            "files": [
                [1,"app.ini","utf-8",2,[[1,[[0,1],[2,3]],"A B"]]],
                [2,"app/keep.ini","utf-8",1,[[1,[[2,3]],"# B"]]]
            ]
        })
    );
    fs::write(root.join("app.ini"), "B C\n").unwrap();
    // The independent verifier still requires a literal path. A writer
    // selection by number never changes the meaning of --keep-line.
    let id = table["id"].as_str().unwrap();
    let wrong = call(&root, &["verify", id, "--receipt", "--keep-line", "2:1"], 3);
    assert_eq!(wrong["error"], "keep_line_file_unavailable");
    let after = call(
        &root,
        &["verify", id, "--receipt", "--keep-line", "app/keep.ini:1"],
        0,
    );
    assert_eq!(
        after["receipt"],
        json!({
            "changed":["app.ini"],
            "remaining":[{"path":"app.ini","pattern":2,"positions":[[1,1]]},
                         {"path":"app/keep.ini","pattern":2,"positions":[[1,3]]}]
        })
    );
}

#[test]
fn numbered_pair_records_validate_source_counts_and_projection_evidence() {
    let (_temp, root) = repo("A B\n");
    let result = call(&root, &[CHAIN, &["--review", "--numbered"]].concat(), 0);
    let id = result["id"].as_str().unwrap();
    let record = root
        .parent()
        .unwrap()
        .join("state/results-v1")
        .join(format!("{id}.json"));
    let saved: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    for (pointer, value) in [
        ("/hits/0/pattern", json!(1)),
        ("/hits/1/pattern", json!(4)),
        ("/counts/0", json!(2)),
        ("/files/app.ini/counts/2", json!(2)),
    ] {
        let mut data = saved.clone();
        *data["value"]["numbered_pairs_v1"]
            .pointer_mut(pointer)
            .unwrap() = value;
        fs::write(&record, serde_json::to_vec(&data).unwrap()).unwrap();
        assert_eq!(
            call(&root, &["show", id], 3)["error"],
            "incompatible_result"
        );
    }
    let mut data = saved;
    data["value"]["numbered_pairs_v1"]["files"]["app.ini"]["planned"] = json!(0);
    fs::write(&record, serde_json::to_vec(&data).unwrap()).unwrap();
    assert_eq!(
        call(&root, &["show", id], 3)["error"],
        "incompatible_result"
    );
}

#[test]
fn paired_review_refuses_ambiguous_or_partial_source_information() {
    let (_temp, root) = repo("A B\n");
    let args = [CHAIN, &["--review", "--brief"]].concat();
    for (text, reason) in [
        ("A\n".to_owned(), "review_baseline_unavailable"),
        (format!("{}A B\n", "x".repeat(1100)), "review_clipped_line"),
        (
            format!("{}B\n", "A\n".repeat(2048)),
            "review_incomplete_capture",
        ),
    ] {
        fs::write(root.join("app.ini"), text).unwrap();
        let result = call(&root, &args, 2);
        assert_eq!(result["verdict"], "unknown");
        assert_eq!(result["kind"], "pair_review");
        assert_eq!(result["reason"], reason);
        assert!(result.get("review").is_none());
        assert!(result.get("hits").is_some());
        let numbered = call(&root, &[CHAIN, &["--review", "--numbered"]].concat(), 2);
        assert_eq!(numbered["reason"], reason);
        assert_eq!(numbered["kind"], "pair_review");
        assert!(numbered.get("review").is_none());
    }
}

#[test]
fn paired_search_is_explicit_and_cannot_mix_single_pair_modes() {
    let (_temp, root) = repo("A B C\n");
    for extra in [
        &["X"][..],
        &["--also", "D"],
        &["--regex"],
        &["--commit", "HEAD"],
        &["--hit-pattern", "0"],
        &["--review", "--preview-all"],
        &["--review", "--preview-keep-prefix", "x"],
        &["--review", "--preview-keep-new"],
        &["--review", "--numbered", "--keep-line", "app.ini:1"],
        &["--review", "--numbered", "--brief"],
        &["--plan"],
        &["--no-store"],
    ] {
        let error = call(&root, &[CHAIN, extra].concat(), 3);
        assert!(error["error"].is_string(), "{extra:?}");
    }
    for args in [
        &["find", "--pair", "A", "B"][..],
        &["find", "--pair", "A", "B", "--pair", "A", "C"],
        &["find", "--pair", "A", "B", "--pair", "C", "C"],
    ] {
        call(&root, args, 3);
    }
    let plain = call(
        &root,
        &["find", "A", "--also", "B", "--also", "B", "--also", "C"],
        0,
    );
    call(
        &root,
        &[
            "verify",
            plain["id"].as_str().unwrap(),
            "--exact-replacement",
        ],
        3,
    );
}
