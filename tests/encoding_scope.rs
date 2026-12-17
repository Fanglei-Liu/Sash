//! A valid UTF-8 fallback can hide a GBK match even when every file was read.
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn repo() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/app.ini"), [0xc2, 0xa9]).unwrap(); // GBK 漏, UTF-8 ©
    for args in [["init", "-q", "--template="], ["add", "--", "src/app.ini"]] {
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
        let out = git
            .current_dir(&root)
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
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["cli_exit"], code);
    data
}

#[test]
fn normalized_encoding_prevents_false_absence() {
    let (_temp, root) = repo();
    for rule in [
        "./src/app.ini=gbk",
        "src/./app.ini=gbk",
        #[cfg(windows)]
        r".\src\app.ini=gbk",
    ] {
        let found = call(
            &root,
            &["find", "漏", "--path", "./src/app.ini", "--encoding", rule],
            0,
        );
        assert_eq!(found["query"]["encoding"], json!(["src/app.ini=gbk"]));
        assert_eq!(found["total"], 1);
        assert_eq!(found["hits"][0]["encoding"], "gbk");
        let id = found["id"].as_str().unwrap();
        let check = call(&root, &["verify", id, "--expect", "absent"], 1);
        assert_eq!(check["verdict"], "failed");
        assert_eq!(check["confirmed"], 1);
        let read = call(&root, &["read", "src/app.ini", "--if-unchanged", id], 0);
        assert_eq!(read["items"][0]["text"], "漏");
    }
}

#[test]
fn review_reads_use_saved_encoding_and_never_expand_directories() {
    let (_temp, root) = repo();
    let review = |path, code| {
        call(
            &root,
            &[
                "find",
                "漏",
                "--also",
                "NEW",
                "--encoding-path",
                "src=gbk",
                "--path",
                path,
                "--review",
                "--numbered",
                "--file-table",
                "--read-paths",
            ],
            code,
        )
    };
    let directory = review("src", 2);
    assert_eq!(directory["proposal"]["cli_exit"], 0);
    assert_eq!(directory["read"]["items"][0]["issue"], "not_in_search");
    assert_eq!(directory["read"]["items"][0]["text"], "");
    let hint = directory["read"]["hint"].as_str().unwrap();
    for fragment in [
        "--read-paths",
        "Keep the filters",
        "--read-matches",
        "authorized",
    ] {
        assert!(hint.contains(fragment));
    }

    let result = review("src/app.ini", 0);
    assert!(result["read"].get("hint").is_none());
    assert_eq!(result["proposal"]["kind"], "numbered_table");
    let id = result["proposal"]["id"].as_str().unwrap();
    assert_eq!(result["read"]["baseline_id"], id);
    assert_eq!(result["read"]["items"][0]["encoding"], "gbk");
    assert_eq!(result["read"]["items"][0]["text"], "漏");
    fs::write(root.join("src/app.ini"), b"other").unwrap();
    let stale = call(&root, &["read", "src/app.ini", "--if-unchanged", id], 2);
    assert_eq!(stale["items"][0]["issue"], "changed_since_search");
    assert_eq!(stale["items"][0]["text"], "");
    assert!(stale.get("hint").is_none());
}

#[test]
fn mixed_paths_explain_partial_reads_without_expanding_the_scope() {
    let (_temp, root) = repo();
    let mut args = vec![
        "find",
        "漏",
        "--also",
        "NEW",
        "--encoding-path",
        "src=gbk",
        "--path",
        "src/app.ini",
        "--path",
        "src",
        "--review",
        "--brief",
        "--read-paths",
        "--lang",
        "zh",
    ];
    let partial = call(&root, &args, 2);
    assert_eq!(partial["complete"], false);
    assert_eq!(partial["proposal"]["cli_exit"], 0);
    assert_eq!(partial["proposal"]["counts"], json!([1, 0]));
    let read = &partial["read"];
    assert_eq!(read["cli_exit"], 2);
    assert_eq!(read["baseline_id"], partial["proposal"]["id"]);
    assert!(read["hint"].as_str().unwrap().contains("保留原筛选条件"));
    let items = &read["items"];
    assert_eq!(items.as_array().unwrap().len(), 2);
    assert_eq!(items[0]["text"], "漏");
    assert_eq!(items[1]["issue"], "not_in_search");
    assert_eq!(items[1]["text"], "");
    assert!(items[1]["sha256"].is_null());

    args.extend(["--page-bytes", "8192"]);
    let bounded = call(&root, &args, 2);
    assert!(bounded["read"].get("hint").is_none());
    assert_eq!(bounded["read"]["items"], *items);
}

#[test]
fn review_page_size_only_changes_the_guarded_read() {
    let (_temp, root) = repo();
    let file = "src/app.ini";
    // The final line and the first both need the saved decoder.
    let mut bytes = vec![0xc2, 0xa9, b'\r', b'\n'];
    bytes.extend(b"pad\n".repeat(1999));
    bytes.extend([0xc2, 0xa9]);
    fs::write(root.join(file), &bytes).unwrap();
    let review = |size| {
        let mut args = vec![
            "find",
            "漏",
            "--also",
            "NEW",
            "--path",
            file,
            "--encoding-path",
            "src=gbk",
            "--review",
            "--numbered",
            "--file-table",
            "--read-paths",
        ];
        if let Some(n) = size {
            args.extend(["--lines", n]);
        }
        call(&root, &args, 0)
    };
    let default = review(None);
    assert_eq!(default["read"]["items"][0]["next_line"], 101);
    for (flag, next) in [("1", 2), ("2000", 2001)] {
        let result = review(Some(flag));
        let proposal = &result["proposal"];
        assert_eq!(proposal["query"], default["proposal"]["query"]);
        assert_eq!(proposal["counts"], json!([2, 0]));
        assert_eq!(result["complete"], true);
        let id = proposal["id"].as_str().unwrap();
        let read = &result["read"];
        assert_eq!(read["items"][0]["next_line"], next);
        assert_eq!(read["items"][0]["encoding"], "gbk");
        assert_eq!(
            read,
            &call(
                &root,
                &["read", file, "--if-unchanged", id, "--lines", flag],
                0
            )
        );
    }
    let id = default["proposal"]["id"].as_str().unwrap();
    let tail = ["read", file, "--start", "2001", "--if-unchanged", id];
    assert_eq!(call(&root, &tail, 0)["items"][0]["text"], "漏");
    bytes[4] = b'm';
    fs::write(root.join(file), bytes).unwrap();
    let changed = call(&root, &tail, 2);
    assert_eq!(changed["items"][0]["issue"], "changed_since_search");
    assert_eq!(changed["items"][0]["text"], "");
}

#[test]
fn review_and_plan_save_ordered_canonical_rules() {
    let (_temp, root) = repo();
    let find = |mode| {
        call(
            &root,
            &[
                "find",
                "漏",
                "--also",
                "NEW",
                mode,
                "--encoding",
                "**/*.ini=auto",
                "--encoding",
                "./src/./*.ini=gbk",
            ],
            0,
        )
    };
    let review = find("--review");
    let plan = find("--plan");
    assert_eq!(review["review"]["files"][0]["encoding"], "gbk");
    assert_eq!(plan["files"][0]["ranges"], json!([[0, 2]]));
    for id in [&review["id"], &plan["baseline_id"]] {
        let page = call(&root, &["show", id.as_str().unwrap()], 0);
        assert_eq!(
            page["query"]["encoding"],
            json!(["**/*.ini=auto", "src/*.ini=gbk"])
        );
    }
}

#[test]
fn dotted_bare_rule_still_guards_nested_files() {
    let (_temp, root) = repo();
    let gap = call(&root, &["find", "漏", "--encoding", "./*.ini=gbk"], 2);
    assert_eq!(gap["query"]["encoding"], json!(["*.ini=gbk"]));
    assert_eq!(gap["complete"], false);
    assert_eq!(gap["issues"][0]["reason"], "encoding_scope_ambiguous");
    let id = gap["id"].as_str().unwrap();
    assert_eq!(call(&root, &["verify", id], 2)["verdict"], "unknown");
}

#[test]
fn invalid_encoding_paths_cannot_silently_fall_back() {
    let (_temp, root) = repo();
    for rule in [
        "src/../src/*.ini=gbk",
        "src//*.ini=gbk",
        "src/=gbk",
        "/src/*.ini=gbk",
        "C:/src/*.ini=gbk",
        #[cfg(windows)]
        r"..\src\*.ini=gbk",
    ] {
        let rejected = call(&root, &["find", "漏", "--encoding", rule], 3);
        assert_eq!(rejected["error"], "invalid_encoding_glob", "{rule}");
    }
}

#[test]
fn legacy_rules_allow_history_and_index_only() {
    let (_temp, root) = repo();
    // Reproduce a pre-fix record. The unmatched rule left the UTF-8 hit intact.
    let base = call(&root, &["find", "©", "--also", "NEW"], 0);
    let id = base["id"].as_str().unwrap();
    let path = root
        .parent()
        .unwrap()
        .join("state/results-v1")
        .join(format!("{id}.json"));
    let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    const REASON: &str = "encoding_rule_requires_new_search";
    for rule in ["./src/*.ini=gbk", "src//*.ini=gbk"] {
        record["value"]["extended"]["query"]["encoding"] = json!([rule]);
        fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
        let history = call(&root, &["show", id], 2);
        assert_eq!(history["hits"], base["hits"]);
        assert_eq!(history["query"]["encoding"], json!([rule]));
        assert_eq!(history["verdict"], "unknown");
        assert_eq!(history["complete"], false);
        assert_eq!(history["hint_code"], REASON);
        for args in [
            &["verify", id, "--pattern", "0"][..],
            &["verify", id, "--expect-all", "absent,present"],
            &["verify", id, "--exact-replacement", "--same-index"],
            &["plan", id],
            &["read", "src/app.ini", "--if-unchanged", id],
        ] {
            assert_eq!(call(&root, args, 3)["error"], REASON, "{args:?}");
        }
        let index = call(&root, &["verify", id, "--same-index"], 0);
        assert_eq!(index["verdict"], "passed");
        assert_eq!(index["worktree_checked"], false);
    }
}
