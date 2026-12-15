use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn call(root: &Path, args: &[&str], code: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data["cli_exit"], code, "{args:?}");
    let prefix = String::from_utf8_lossy(&output.stdout[..output.stdout.len().min(512)]);
    assert!(prefix.contains("\"cli_exit\":"));
    if data.get("hits").is_some() {
        for field in [
            "verdict",
            "complete",
            "boundary",
            "issue_count",
            "id",
            "capture_complete",
        ] {
            assert!(prefix.contains(&format!("\"{field}\":")), "late {field}");
        }
    }
    data
}

#[test]
fn changed_page_is_frozen_and_shrinking_scope_is_inconclusive() {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().canonicalize().unwrap().join("tree");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a"), "old\nold\n").unwrap();
    fs::write(root.join("b"), "stable").unwrap();
    let first = call(
        &root,
        &["find", "old", "--scope", "directory", "--limit", "1"],
        0,
    );
    let id = first["id"].as_str().unwrap();
    fs::write(root.join("a"), "new\nnew\n").unwrap();
    let page = call(&root, &["show", id, "--page", "2"], 0);
    assert_eq!(page["hits"][0]["text"], "old");
    assert_eq!(page["stale_paths"][0], "a");
    let verified = call(&root, &["verify", id], 0);
    assert_eq!(verified["delta"]["removed"], 2);
    fs::remove_file(root.join("a")).unwrap();
    let lost = call(&root, &["verify", id], 2);
    assert_eq!(lost["issues"][0]["reason"], "scope_shrank");
    assert_eq!(lost["delta"]["removed"], 0);
    fs::write(root.join("c"), "old").unwrap();
    let present = call(&root, &["verify", id, "--expect", "present"], 0);
    assert_eq!(present["verdict"], "passed");
    assert_eq!(present["complete"], false);
    assert_eq!(present["delta"]["added"], 1);
    let absent = call(&root, &["verify", id], 1);
    assert_eq!(absent["verdict"], "failed");
}

#[test]
fn multi_pattern_baseline_can_check_both_sides_of_a_rename() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a"), "OLD_1 NEW_2 OLD_3").unwrap();
    let first = call(
        &root,
        &[
            "find",
            "OLD_[0-9]",
            "--regex",
            "--also",
            "NEW_[0-9]",
            "--scope",
            "directory",
        ],
        0,
    );
    assert_eq!(first["counts"], serde_json::json!([2, 1]));
    assert_eq!(first["hits"][1]["pattern"], 1);
    let id = first["id"].as_str().unwrap();
    fs::write(root.join("a"), "NEW_1 NEW_2 NEW_3").unwrap();
    call(&root, &["verify", id], 3);
    call(&root, &["verify", id, "--pattern", "2"], 3);
    let removed = call(&root, &["verify", id, "--pattern", "0"], 0);
    assert_eq!(removed["delta"]["removed"], 2);
    let added = call(
        &root,
        &["verify", id, "--pattern", "1", "--expect", "present"],
        0,
    );
    assert_eq!(added["delta"]["added"], 2);
    assert_eq!(added["confirmed"], 3);
    let frozen = call(&root, &["show", id], 0);
    assert_eq!(first["hits"], frozen["hits"]);
}

#[test]
fn joint_deltas_compare_each_term_per_file_and_exclude_unconfirmed_removals() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("tree");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a"), "A A B").unwrap();
    fs::write(root.join("b"), "B").unwrap();
    fs::write(root.join("lost"), "A A").unwrap();
    fs::write(root.join("quiet"), "one").unwrap();
    // Losing this BOM exposes two new ASCII matches, both unconfirmed.
    fs::write(root.join("utf16"), [0xff, 0xfe, b'B', b'A']).unwrap();
    let first = call(
        &root,
        &[
            "find",
            "A",
            "--also",
            "B",
            "--also",
            "C",
            "--scope",
            "directory",
        ],
        0,
    );
    let id = first["id"].as_str().unwrap();
    fs::write(root.join("a"), "A C C").unwrap();
    fs::write(root.join("fresh"), "B B").unwrap();
    fs::remove_file(root.join("lost")).unwrap();
    fs::write(root.join("quiet"), "two").unwrap();
    fs::write(root.join("utf16"), b"BA").unwrap();

    let now = call(
        &root,
        &["verify", id, "--expect-all", "absent,present,present"],
        1,
    );
    assert_eq!(now["complete"], false);
    let checks = now["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 3);
    // B moved between files. A global count subtraction would miss the removal.
    for (i, (removed, remaining, added)) in
        [(1, 1, 0), (1, 1, 2), (0, 0, 2)].into_iter().enumerate()
    {
        assert_eq!(checks[i]["pattern"], i);
        assert_eq!(checks[i]["confirmed"], remaining + added);
        assert_eq!(
            checks[i]["delta"],
            serde_json::json!({"removed":removed,"remaining":remaining,"added":added,"changed_paths":3})
        );
    }
}

#[test]
fn one_term_keeps_the_first_fifty_changes_in_order() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("tree");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("00"), "old").unwrap();
    let first = call(&root, &["find", "old", "--scope", "directory"], 0);
    let id = first["id"].as_str().unwrap();
    for i in (0..51).rev() {
        fs::write(root.join(format!("{i:02}")), "new").unwrap();
    }
    let now = call(&root, &["verify", id], 0);
    let delta = &now["delta"];
    assert_eq!(delta["changed_paths"], 51);
    assert_eq!(delta["changes_truncated"], true);
    let changes = delta["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 50);
    assert_eq!(
        changes[0],
        serde_json::json!({"path":"00","before":1,"after":0})
    );
    assert_eq!(
        changes[49],
        serde_json::json!({"path":"49","before":null,"after":0})
    );
}

#[test]
fn losing_a_utf16_bom_cannot_disguise_the_original_text() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    let file = root.join("legacy.ini");
    fs::write(&file, [0xff, 0xfe, 0x2d, 0x4e]).unwrap();
    let first = call(&root, &["find", "中", "--scope", "directory"], 0);
    let explicit = call(
        &root,
        &[
            "find",
            "中",
            "--scope",
            "directory",
            "--encoding",
            "*.ini=utf-16le",
        ],
        0,
    );
    let id = first["id"].as_str().unwrap();
    // These bytes are both UTF-16LE for 中 and ASCII for "-N".
    fs::write(&file, [0x2d, 0x4e]).unwrap();
    let lost = call(&root, &["verify", id], 2);
    assert_eq!(lost["issues"][0]["reason"], "encoding_changed");
    assert_eq!(lost["verdict"], "unknown");
    assert_eq!(lost["delta"]["removed"], 0);
    call(&root, &["verify", lost["id"].as_str().unwrap()], 2);
    let found = call(&root, &["verify", explicit["id"].as_str().unwrap()], 1);
    assert_eq!(found["confirmed"], 1);
    fs::write(&file, b"\xef\xbb\xbfnew").unwrap();
    call(&root, &["verify", id], 0);
    fs::write(&file, b"").unwrap();
    call(&root, &["verify", id], 0);
}

#[test]
fn encoding_guard_also_covers_a_file_without_baseline_hits() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    let file = root.join("a");
    fs::write(&file, [0xfe, 0xff, 0x4e, 0x20]).unwrap();
    let first = call(&root, &["find", "中", "--scope", "directory"], 0);
    assert_eq!(first["total"], 0);
    fs::write(&file, [0x4e, 0x2d]).unwrap();
    let id = first["id"].as_str().unwrap();
    call(&root, &["verify", id], 2);
    fs::write(root.join("b"), "中").unwrap();
    let counterexample = call(&root, &["verify", id], 1);
    assert_eq!(counterexample["confirmed"], 1);
    assert_eq!(counterexample["complete"], false);
}

#[test]
fn a_nested_encoding_gap_blocks_an_incorrect_replacement_pass() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir_all(root.join("nested")).unwrap();
    let raw = [0xc2, 0xa9]; // GBK 漏, UTF-8 ©
    fs::write(root.join("root.ini"), raw).unwrap();
    fs::write(root.join("nested/child.ini"), raw).unwrap();
    let find = |rules: &[&str], code| {
        let mut args = vec![
            "find",
            "漏",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "-g",
            "*.ini",
        ];
        for rule in rules {
            args.extend(["--encoding", rule]);
        }
        call(&root, &args, code)
    };
    let ambiguous = find(&["*.ini=gbk"], 2);
    assert_eq!(ambiguous["hint_code"], "encoding_scope_ambiguous");
    assert_eq!(ambiguous["total"], 1);
    assert_eq!(ambiguous["files_read"], 1);
    assert_eq!(ambiguous["issues"][0]["path"], "nested/child.ini");
    let recursive = find(&["**/*.ini=gbk"], 0);
    assert_eq!(recursive["total"], 2);
    let explicit = find(&["**/*.ini=auto", "*.ini=gbk"], 0);
    assert_eq!(explicit["total"], 1);
    assert_eq!(explicit["files_read"], 2);
    fs::write(root.join("root.ini"), b"NEW").unwrap();
    for (base, code, verdict) in [
        (&ambiguous, 2, "unknown"),
        (&recursive, 1, "failed"),
        (&explicit, 0, "passed"),
    ] {
        let id = base["id"].as_str().unwrap();
        let check = call(&root, &["verify", id, "--exact-replacement"], code);
        assert_eq!(check["verdict"], verdict);
        call(
            &root,
            &["verify", id, "--expect-all", "absent,present"],
            code,
        );
    }
}

#[test]
fn a_literal_dotfile_hint_never_changes_the_selected_set() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("tree");
    fs::create_dir_all(root.join("src/.nested")).unwrap();
    fs::write(root.join("src/.nested/app.env"), "OLD").unwrap();
    let exact = ["find", "OLD", "--scope", "directory", "-g", "src/**/.env"];
    let missing = call(&root, &exact, 2);
    assert_eq!(missing["files_read"], 0);
    assert_eq!(missing["hint_code"], "literal_dotfile");
    fs::write(root.join("src/.env"), "NEW").unwrap();
    let narrow = call(&root, &exact, 0);
    assert_eq!(narrow["files_read"], 1);
    assert_eq!(narrow["total"], 0);
    let id = narrow["id"].as_str().unwrap();
    for action in ["show", "verify"] {
        let data = call(&root, &[action, id], 0);
        assert_eq!(data["hint_code"], "literal_dotfile");
        assert_eq!(data["files_read"], 1);
    }
    let wide = call(
        &root,
        &[
            "find",
            "OLD",
            "--scope",
            "directory",
            "--path",
            "src",
            "-g",
            "*.env",
        ],
        0,
    );
    assert_eq!(wide["files_read"], 2);
    assert_eq!(wide["total"], 1);
    assert!(wide.get("hint_code").is_none());
}

#[test]
fn path_metacharacters_never_silently_expand_and_glob_ids_are_isolated() {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().canonicalize().unwrap().join("tree");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("app[1].txt"), "OLD").unwrap();
    fs::write(root.join("app1.txt"), "NEW").unwrap();
    let literal = call(
        &root,
        &[
            "find",
            "OLD",
            "--scope",
            "directory",
            "--path",
            "app[1].txt",
        ],
        0,
    );
    assert_eq!(literal["total"], 1);
    let mistake = call(
        &root,
        &["find", "OLD", "--scope", "directory", "--path", "*.txt"],
        2,
    );
    assert_eq!(mistake["files_read"], 0);
    assert!(mistake["hint"].as_str().unwrap().contains("--glob"));
    let selected = call(
        &root,
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "-g",
            "app[1].txt",
        ],
        0,
    );
    assert_eq!(selected["counts"], serde_json::json!([0, 1]));
    let id = selected["id"].as_str().unwrap();
    let record = fs::read(
        base.path()
            .join("state/results-v1")
            .join(format!("{id}.json")),
    )
    .unwrap();
    let saved: Value = serde_json::from_slice(&record).unwrap();
    assert_eq!(
        saved["value"]["filtered"]["query"]["globs"][0],
        "app[1].txt"
    );
    for key in ["query", "extended", "pinned"] {
        assert!(saved["value"].get(key).is_none());
    }
    let answer = call(&root, &["verify", id, "--expect-all", "absent,present"], 0);
    assert_eq!(answer["files_read"], 1);
}

#[test]
fn no_store_and_invalid_input_never_create_state() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a"), "new").unwrap();
    let first = call(
        &root,
        &["find", "old", "--scope", "directory", "--no-store"],
        0,
    );
    assert!(first["id"].is_null());
    call(&root, &["find", "old", "--context", "6"], 3);
    call(&root, &["show", "../other"], 3);
    call(&root, &["show", "--no-such-option"], 3);
    assert!(!temp.path().join("state").exists());
}
