//! Only the test driver applies edits. A failed preflight offers no partial plan.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn git(root: &Path, args: &[&str]) {
    let mut git = Command::new("git");
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            git.env_remove(key);
        }
    }
    let output = git
        .current_dir(root)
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

fn repo() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-q", "--template="]);
    (temp, root)
}

fn call(root: &Path, args: &[&str], code: i32) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(args)
        .arg("--ascii-json")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    assert!(out.stdout.is_ascii());
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["cli_exit"], code, "{doc}");
    if args[0] == "plan" || args.contains(&"--plan") {
        if code == 0 {
            assert_eq!(doc["kind"], "replacement_plan");
            assert_eq!(doc["verdict"], "observed");
            assert_eq!(doc["complete"], true);
            assert!(doc.get("hits").is_none());
            if args[0] == "plan" {
                assert_eq!(doc["baseline_id"], args[1]);
            }
        } else {
            for field in ["files", "payload", "ranges", "replacement_hex"] {
                assert!(doc.get(field).is_none(), "{args:?}: {doc}");
            }
        }
    }
    doc
}

fn id(doc: &Value) -> &str {
    doc["id"].as_str().expect("saved baseline")
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn one_issue_withholds_the_entire_plan_even_after_valid_files() {
    let (_dir, root) = repo();
    fs::write(root.join("a"), "X").unwrap();
    let last = root.join("z.ini");
    fs::write(&last, "X ".repeat(65_536)).unwrap();
    git(&root, &["add", "--", "a", "z.ini"]);
    let mut args = [
        "find",
        "X",
        "--also",
        "Y",
        "--plan",
        "--encoding",
        "*.ini=gbk",
    ];
    let overflow = call(&root, &args, 2);
    assert_eq!(overflow["reason"], "plan_budget");
    fs::write(&last, "X").unwrap();
    args[3] = "🙂";
    let unencodable = call(&root, &args, 2);
    assert_eq!(unencodable["reason"], "replacement_unencodable");
    assert_eq!(fs::read(root.join("a")).unwrap(), b"X");
    assert_eq!(fs::read(last).unwrap(), b"X");
}

#[test]
fn working_scope_requires_a_stable_inventory_even_when_old_hits_were_not_saved() {
    let (_dir, root) = repo();
    fs::write(root.join("a"), "X X Y").unwrap();
    let query = [
        "find",
        "X",
        "--also",
        "Y",
        "--scope",
        "working",
        "--hit-pattern",
        "1",
    ];
    let first = call(&root, &query, 0);
    assert_eq!(first["hits"].as_array().unwrap().len(), 1);
    let args = ["plan", id(&first)];
    let plan = call(&root, &args, 0);
    assert_eq!(plan["files"][0]["ranges"], json!([[0, 1], [2, 3]]));
    fs::write(root.join("extra"), "unrelated").unwrap();
    assert_eq!(call(&root, &args, 1)["reason"], "unexpected_file");
}

#[test]
fn a_human_can_recover_the_baseline_and_a_failed_save_gives_no_edits() {
    let (_dir, root) = repo();
    fs::write(root.join("a"), "X").unwrap();
    git(&root, &["add", "--", "a"]);
    let mut command = Command::new(env!("CARGO_BIN_EXE_sash"));
    command
        .current_dir(&root)
        .args(["find", "X", "--also", "Y", "--plan", "--lang", "zh"]);
    let result = command
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .output()
        .unwrap();
    let blocked = command
        .env("SASH_STATE_DIR", root.join("state"))
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(blocked.status.code(), Some(2));
    let doc: Value = serde_json::from_slice(&blocked.stdout).unwrap();
    assert_eq!(doc["reason"], "not_saved");
    assert!(doc["baseline_id"].is_null() && doc.get("files").is_none());
    assert!(!doc["storage_hint"]
        .as_str()
        .unwrap()
        .contains("original baseline"));
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    let saved = text
        .split_whitespace()
        .next()
        .unwrap()
        .strip_prefix("baseline_id=")
        .unwrap();
    assert_eq!(call(&root, &["plan", saved], 0)["planned_replacements"], 1);
}

#[test]
fn projected_bytes_must_keep_the_original_bom_interpretation() {
    let (_dir, root) = repo();
    let file = root.join("a");
    fs::write(&file, "X").unwrap();
    git(&root, &["add", "--", "a"]);
    for (raw, encoding, new) in [
        (&b"X"[..], "a=auto", "\u{feff}value"),
        (b"X\0", "a=utf-16le", "\u{fffe}"),
        (b"\xef\xbbX", "a=gbk", "\u{7dfb}"),
    ] {
        fs::write(&file, raw).unwrap();
        let args = ["find", "X", "--also", new, "--encoding", encoding];
        let first = call(&root, &args, 0);
        assert_eq!(first["baseline"]["exact_ready"], false);
        let plan = call(&root, &[&args[..], &["--plan"]].concat(), 2);
        assert_eq!(plan["reason"], "replacement_changes_bom");
        assert_eq!(fs::read(&file).unwrap(), raw);
    }
    fs::write(&file, "\u{feff}X").unwrap();
    call(
        &root,
        &["find", "X", "--also", "\u{feff}value", "--plan"],
        0,
    );
}

#[test]
fn plan_round_trips_original_offsets_across_encodings_without_writing() {
    let (_dir, root) = repo();
    let wide = |s: &str, le| {
        s.encode_utf16()
            .flat_map(|x| if le { x.to_le_bytes() } else { x.to_be_bytes() })
            .collect::<Vec<_>>()
    };
    let old = "\u{feff}A\r\nxx\nA";
    let new = "\u{feff}中\r\nxx\n中";
    // The GBK lead/trail pair contains an apparent ASCII A. Keep both euro spellings.
    let samples = [
        (
            "a",
            "utf-8",
            old.as_bytes().to_vec(),
            new.as_bytes().to_vec(),
            "e4b8ad",
            [[3, 4], [9, 10]],
        ),
        (
            "b",
            "utf-16le",
            wide(old, true),
            wide(new, true),
            "2d4e",
            [[2, 4], [14, 16]],
        ),
        (
            "c",
            "utf-16be",
            wide(old, false),
            wide(new, false),
            "4e2d",
            [[2, 4], [14, 16]],
        ),
        (
            "旧 [2].ini",
            "gbk",
            b"\x80\x81AA\xa2\xe3A".to_vec(),
            b"\x80\x81A\xd6\xd0\xa2\xe3\xd6\xd0".to_vec(),
            "d6d0",
            [[3, 4], [6, 7]],
        ),
    ];
    fs::write(root.join("a"), "pending").unwrap();
    git(&root, &["add", "--", "a"]);
    let index = fs::read(root.join(".git/index")).unwrap();
    for (name, _, before, _, _, _) in &samples {
        fs::write(root.join(name), before).unwrap();
    }
    fs::write(root.join("untouched"), "private-body-marker").unwrap();
    let query = ["find", "A", "--also", "中", "--scope", "working"];
    let options = ["--encoding", "*.ini=gbk", "--limit", "1", "--compact"];
    let args = [query.as_slice(), &options].concat();
    let first = call(&root, &args, 0);
    let plan = call(&root, &["plan", id(&first)], 0);
    assert_eq!(plan["planned_replacements"], 8);
    assert_eq!(plan["protected_occurrences"], 0);
    assert_eq!(plan["files_checked"], 5);
    assert!(!plan.to_string().contains("private-body-marker"));
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
    let files = plan["files"].as_array().unwrap();
    assert_eq!(files.len(), samples.len());
    for (path, encoding, before, after, hex, ranges) in &samples {
        let row = files.iter().find(|row| row["path"] == *path).unwrap();
        assert!(row.get("text").is_none() && row.get("content").is_none());
        assert_eq!(row["encoding"], *encoding);
        assert_eq!(row["ranges"], json!(ranges));
        assert_eq!(row["replacement_hex"], *hex);
        assert_eq!(row["before_sha256"], digest(before));
        assert_eq!(row["after_sha256"], digest(after));
        assert_eq!(fs::read(root.join(path)).unwrap(), *before);
    }
    for (name, _, _, after, _, _) in samples {
        fs::write(root.join(name), after).unwrap();
    }
    let checked = call(
        &root,
        &["verify", id(&first), "--exact-replacement", "--same-index"],
        0,
    );
    assert_eq!(checked["replacement"]["verified_replacements"], 8);
}

#[test]
fn find_plan_saves_the_original_hits_and_line_exceptions_for_verification() {
    let (_dir, root) = repo();
    let path = root.join("a");
    fs::write(&path, "staged").unwrap();
    git(&root, &["add", "--", "a"]);
    let index = fs::read(root.join(".git/index")).unwrap();
    let before = "OLD NEW\r\nOLD OLD";
    fs::write(&path, before).unwrap();
    let args = [
        "find",
        "OLD",
        "--also",
        "NEW",
        "--keep-line",
        "a:2",
        "--plan",
    ];
    let plan = call(&root, &args, 0);
    let saved = plan["baseline_id"].as_str().unwrap();
    assert_eq!(plan["counts"], json!([3, 1]));
    assert_eq!(plan["planned_replacements"], 1);
    assert_eq!(plan["protected_occurrences"], 2);
    assert_eq!(plan["files"][0]["ranges"], json!([[0, 3]]));
    let page = call(&root, &["show", saved], 0);
    assert_eq!(page["hits"].as_array().unwrap().len(), 4);
    assert_eq!(page["hits"][0]["text"], "OLD NEW");
    assert_eq!(page["hits"][2]["text"], "OLD OLD");
    let replay = call(&root, &["plan", saved], 0);
    for field in [
        "files",
        "counts",
        "planned_replacements",
        "protected_occurrences",
    ] {
        assert_eq!(replay[field], plan[field], "{field}");
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    fs::write(&path, "NEW NEW\r\nOLD OLD").unwrap();
    let checked = call(
        &root,
        &["verify", saved, "--exact-replacement", "--same-index"],
        0,
    );
    assert_eq!(checked["counts"], json!([2, 2]));
    assert_eq!(checked["index_entries"]["verdict"], "passed");
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
}

#[test]
fn projection_uses_all_original_matches_beyond_the_retention_limit() {
    let (_dir, root) = repo();
    fs::write(root.join("a"), "X ".repeat(2050)).unwrap();
    git(&root, &["add", "--", "a"]);
    let first = call(&root, &["find", "X", "--also", "XY", "--limit", "1"], 0);
    assert_eq!(first["capture_complete"], false);
    let plan = call(&root, &["plan", id(&first)], 0);
    let f = &plan["files"][0];
    assert_eq!(plan["planned_replacements"], 2050);
    assert_eq!(f["after_sha256"], digest("XY ".repeat(2050).as_bytes()));
    let ranges = f["ranges"].as_array().unwrap();
    assert_eq!(ranges.len(), 2050);
    for (i, r) in ranges.iter().enumerate() {
        assert_eq!(*r, json!([i * 2, i * 2 + 1]));
    }
}

#[test]
fn line_exceptions_can_be_saved_or_chosen_per_call() {
    let (_dir, root) = repo();
    fs::write(root.join("a"), "ab ab\r\nab").unwrap();
    fs::write(root.join("b"), "ab").unwrap();
    git(&root, &["add", "--", "a", "b"]);
    let find = ["find", "ab", "--also", "abc"];
    let keep = ["--keep-line", "a:1", "--keep-line", "b:1"];
    let plain = call(&root, &find, 0);
    let saved = call(&root, &[find, keep].concat(), 0);
    let args = [&["plan", id(&plain)][..], &keep].concat();
    let chosen = call(&root, &args, 0);
    let fixed = call(&root, &["plan", id(&saved)], 0);
    assert_eq!(chosen["files"], fixed["files"]);
    assert_eq!(chosen["files"].as_array().unwrap().len(), 1);
    assert_eq!(chosen["files"][0]["path"], "a");
    assert_eq!(chosen["files"][0]["ranges"], json!([[7, 9]]));
    assert_eq!(chosen["protected_occurrences"], 3);
    assert_eq!(chosen["planned_replacements"], 1);
    assert_eq!(
        call(&root, &["plan", id(&plain)], 0)["planned_replacements"],
        4
    );
    call(&root, &["plan", id(&saved), "--keep-line", "a:2"], 3);
    call(&root, &["plan", id(&plain), "--keep-line", "a:3"], 3);
    call(&root, &["plan", id(&plain), "--keep-line", "../a:1"], 3);
}

#[test]
fn gbk_line_choice_from_an_ordinary_search_matches_a_preselected_plan() {
    let (_dir, root) = repo();
    let file = root.join("legacy.ini");
    let original = b"\x81AA\r\nA\n\x80A";
    fs::write(&file, original).unwrap();
    git(&root, &["add", "--", "legacy.ini"]);
    let find = [
        "find",
        "A",
        "--also",
        "中",
        "--encoding",
        "*.ini=gbk",
        "--limit",
        "1",
    ];
    let keep = ["--keep-line", "legacy.ini:2"];
    let search = call(&root, &find, 0);
    assert_eq!(search["baseline"]["keep_on_verify"], true);
    let late = call(&root, &[&["plan", id(&search)][..], &keep].concat(), 0);
    let fixed = call(&root, &[&find[..], &keep, &["--plan"]].concat(), 0);
    assert_eq!(late["files"], fixed["files"]);
    assert_eq!(late["files"][0]["ranges"], json!([[2, 3], [8, 9]]));
    assert_eq!(late["verify_keep_lines"], json!(["legacy.ini:2"]));
    assert_eq!(late["protected_occurrences"], 1);
    assert_eq!(fs::read(&file).unwrap(), original);
    fs::write(&file, b"\x81A\xd6\xd0\r\nA\n\x80\xd6\xd0").unwrap();
    let verify = ["verify", id(&search), "--exact-replacement", "--same-index"];
    let result = call(&root, &[&verify[..], &keep].concat(), 0);
    assert_eq!(result["replacement"]["verified_replacements"], 2);
    assert_eq!(result["index_entries"]["verdict"], "passed");

    // Mixed original spellings cannot be reconstructed from a literal.
    fs::write(&file, b"\x80\n\xa2\xe3").unwrap();
    let alias = call(
        &root,
        &["find", "€", "--also", "x", "--encoding", "*.ini=gbk"],
        0,
    );
    call(&root, &[&["plan", id(&alias)][..], &keep].concat(), 3);
    let full = call(&root, &["plan", id(&alias)], 0);
    assert_eq!(full["files"][0]["ranges"], json!([[0, 1], [2, 4]]));
}

#[test]
fn same_length_drift_in_a_non_matching_file_or_staged_entries_blocks_every_edit() {
    let (_dir, root) = repo();
    fs::write(root.join("a"), "OLD").unwrap();
    fs::write(root.join("z"), "one").unwrap();
    git(&root, &["add", "--", "a", "z"]);
    let first = call(&root, &["find", "OLD", "--also", "NEW"], 0);
    let plan = ["plan", id(&first)];
    fs::write(root.join("z"), "two").unwrap();
    call(&root, &plan, 1);
    git(&root, &["add", "--", "z"]);
    fs::write(root.join("z"), "one").unwrap();
    call(&root, &plan, 1);
    assert_eq!(fs::read(root.join("a")).unwrap(), b"OLD");
}

#[test]
fn incomplete_and_ineligible_queries_never_produce_partial_plans() {
    let (_dir, root) = repo();
    fs::write(root.join("a"), "OLD").unwrap();
    fs::write(root.join("z"), [0xff]).unwrap();
    git(&root, &["add", "--", "a", "z"]);
    call(&root, &["find", "OLD", "--also", "NEW", "--plan"], 2);
    let gap = call(&root, &["find", "OLD", "--also", "NEW"], 2);
    call(&root, &["plan", id(&gap)], 2);
    fs::write(root.join("z"), "valid").unwrap();
    call(&root, &["plan", id(&gap)], 2);
    for args in [
        &["find", "OLD"][..],
        &["find", "OLD", "--also", "OLD"],
        &["find", "OLD", "--also", "NEW", "--regex"],
        &["find", "OLD", "--also", "NEW", "--scope", "directory"],
    ] {
        let first = call(&root, args, 0);
        call(&root, &["plan", id(&first)], 3);
        call(&root, &[args, &["--plan"]].concat(), 3);
    }
    for option in ["--no-store", "--compact"] {
        call(
            &root,
            &["find", "OLD", "--also", "NEW", "--plan", option],
            3,
        );
    }
}
