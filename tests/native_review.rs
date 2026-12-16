//! Review all OLD hits and verify the final locations without fetching extra pages.
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const REVIEW: &[&str] = &["find", "OLD", "--also", "NEW", "--review"];

#[test]
fn redirected_git_state_cannot_supply_a_review_or_clean_inventory() {
    let (_dir, root) = repo(b"OLD");
    let baseline = call(&root, REVIEW, 0);
    let id = baseline["id"].as_str().unwrap();
    let check = |key: &str, args: &[&str], code: i32| {
        let out = Command::new(env!("CARGO_BIN_EXE_sash"))
            .current_dir(&root)
            .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
            .env(key, "private-git-override")
            .args(args)
            .arg("--ascii-json")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{key} {args:?} {out:?}");
        for bytes in [&out.stdout, &out.stderr] {
            assert!(!String::from_utf8_lossy(bytes).contains("private-git-override"));
        }
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    for key in [
        "GIT_INDEX_FILE",
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
    ] {
        for args in [
            REVIEW,
            &["find", "OLD", "--scope", "working"],
            &["changes"],
            &["verify", id, "--expect-all", "present,absent"],
        ] {
            let refused = check(key, args, 3);
            assert_eq!(refused["error"], "git_context_override");
            assert!(refused["hint"].as_str().unwrap().contains(key));
        }
        let index = check(key, &["verify", id, "--same-index"], 2);
        assert_eq!(index["verdict"], "unknown");
        assert_eq!(index["index_entries"]["reason"], "index_unverified");
        let local = check(key, &["find", "OLD", "--scope", "directory"], 0);
        assert_eq!(local["total"], 1);
    }
}

fn repo(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("project");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a.ini"), bytes).unwrap();
    git(&root, &["init", "-q", "--template="]);
    git(&root, &["add", "--", "a.ini"]);
    (dir, root)
}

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
    assert!(out.status.success(), "{out:?}");
}

fn call(root: &Path, args: &[&str], code: i32) -> Value {
    let d = response(root, args, code);
    if code != 0 {
        assert!(d.get("review").is_none(), "{args:?}");
        assert!(d.get("preview").is_none(), "{args:?}");
    }
    d
}

fn response(root: &Path, args: &[&str], code: i32) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    if args.contains(&"--ascii-json") {
        assert!(out.stdout.is_ascii());
    }
    let d: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(d["cli_exit"], code);
    if code != 0 {
        assert!(d.get("receipt").is_none(), "{args:?}");
    }
    d
}

#[test]
fn numbered_review_groups_only_old_files_and_keeps_saved_pages() {
    let (_dir, root) = repo(b"OLD\n# OLD OLD\n");
    fs::write(root.join("0.cfg"), "NEW").unwrap();
    fs::write(root.join("1"), "OLD").unwrap();
    fs::write(root.join("费用 [1].ini"), b"\xc2\xa9=OLD\r\n").unwrap();
    let args = [
        REVIEW,
        &[
            "--scope",
            "working",
            "--limit",
            "1",
            "--context",
            "1",
            "--encoding-path",
            "费用 [1].ini=gbk",
            "--ascii-json",
        ],
    ]
    .concat();
    let standard = call(&root, &[args.as_slice(), &["--brief"]].concat(), 0);
    let mut d = call(&root, &[args.as_slice(), &["--numbered"]].concat(), 0);
    assert_eq!(d["kind"], "numbered_review");
    assert_eq!(d["files_read"], 4);
    assert_eq!(d["counts"], json!([5, 1]));
    assert_eq!(d["review"]["files"][2]["rows"], json!([[1, [3], "漏=OLD"]]));
    assert_eq!(
        d["review"]["files"][1]["rows"][1],
        json!([2, [3, 7], "# OLD OLD"])
    );
    for (i, path) in ["1", "a.ini", "费用 [1].ini"].iter().enumerate() {
        let file = d["review"]["files"][i].as_object_mut().unwrap();
        assert_eq!(file.remove("file"), Some(json!(i + 1)));
        assert_eq!(file["path"], *path);
    }
    for field in [
        "query",
        "review",
        "baseline",
        "counts",
        "boundary",
        "complete",
        "observation",
        "issues",
    ] {
        assert_eq!(d[field], standard[field], "{field}");
    }
    let id = d["id"].as_str().unwrap();
    let page = call(&root, &["show", id, "--page", "5", "--json"], 0);
    assert_eq!(page["hits"][0]["path"], "费用 [1].ini");
    assert_eq!(page["query"]["hit_pattern"], 0);
    let plan = call(&root, &["plan", id, "--keep-line", "a.ini:2", "--json"], 0);
    assert_eq!(plan["planned_replacements"], 3);
    assert_eq!(plan["protected_occurrences"], 2);
}

#[test]
fn file_table_keeps_original_numbers_rows_context_and_saved_paths() {
    let (_dir, root) = repo(b"NEW");
    let names = ["配置/共同/区域 1/test.ini", "配置/共同/区域 2/test.ini"];
    for (name, body) in names.iter().zip(["before\n🚢OLD OLD\nafter\n", "OLD\n"]) {
        fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
        fs::write(root.join(name), body).unwrap();
    }
    let args = [
        REVIEW,
        &[
            "--scope",
            "working",
            "--numbered",
            "--ascii-json",
            "--context",
            "1",
            "--limit",
            "1",
        ],
    ]
    .concat();
    let normal = call(&root, &args, 0);
    let mut table = call(&root, &[args.as_slice(), &["--file-table"]].concat(), 0);
    assert_eq!(table["kind"], "numbered_table");
    assert_eq!(
        table["review"],
        json!({
            "path_prefix": "配置/共同/",
            "columns": ["file","suffix","encoding","count","rows","nearby"],
            "files": [
                [1,"区域 1/test.ini","utf-8",2,[[2,[2,6],"🚢OLD OLD"]],[[1,"before"],[3,"after"]]],
                [2,"区域 2/test.ini","utf-8",1,[[1,[1],"OLD"]],[]]
            ]
        })
    );
    let id = table["id"].as_str().unwrap();
    let page = call(&root, &["show", id, "--page", "3", "--json"], 0);
    assert_eq!(page["hits"][0]["path"], names[1]);
    for key in ["id", "kind", "review"] {
        table[key] = normal[key].clone();
    }
    assert_eq!(table, normal);
}

#[test]
fn file_table_requires_a_complete_numbered_review() {
    let (_dir, root) = repo(b"NEW");
    call(&root, &["find", "OLD", "--file-table"], 3);
    for flags in [vec![], vec!["--brief"], vec!["--preview-all"]] {
        call(&root, &[REVIEW, &["--file-table"], &flags].concat(), 3);
    }
    let args = [REVIEW, &["--numbered", "--file-table"]].concat();
    let empty = call(&root, &args, 0);
    assert_eq!(empty["kind"], "search_review");
    assert_eq!(empty["review"], json!({"files":[]}));
    for bytes in [format!("OLD{}", "x".repeat(1500)).into_bytes(), vec![255]] {
        fs::write(root.join("a.ini"), bytes).unwrap();
        let failed = call(&root, &args, 2);
        assert_eq!(failed["kind"], "search_review");
    }
}

#[test]
fn numbered_review_never_numbers_a_partial_result_or_a_preview() {
    let (_dir, root) = repo(b"NEW");
    call(&root, &["find", "OLD", "--numbered"], 3);
    let args = [REVIEW, &["--numbered"]].concat();
    for flag in [
        "--brief",
        "--preview-all",
        "--preview-keep-new",
        "--no-store",
        "--compact",
        "--plan",
    ] {
        call(&root, &[args.as_slice(), &[flag]].concat(), 3);
    }
    call(
        &root,
        &[args.as_slice(), &["--preview-keep-prefix", "#"]].concat(),
        3,
    );
    let empty = call(&root, &args, 0);
    assert_eq!(empty["kind"], "search_review");
    assert_eq!(empty["review"]["files"], json!([]));
    for bytes in [format!("OLD{}", "x".repeat(1500)).into_bytes(), vec![255]] {
        fs::write(root.join("a.ini"), bytes).unwrap();
        let failed = call(&root, &args, 2);
        assert_eq!(failed["kind"], "search_review");
    }
    let (other, root) = repo(b"OLD");
    fs::write(other.path().join("state"), "blocked").unwrap();
    let failed = call(&root, &args, 2);
    assert!(failed["storage_error"].is_string());
    assert_eq!(failed["kind"], "search_review");
}

#[test]
fn failed_review_storage_skips_extra_checks_and_zero_hits_do_not_enable_edits() {
    let args = [
        REVIEW,
        &["--path", "a.ini", "--read-paths", "--changes", "--brief"],
    ]
    .concat();
    let (blocked, root) = repo(b"OLD\nprivate line");
    fs::write(blocked.path().join("state"), "blocked").unwrap();
    let failed = call(&root, &args, 2);
    assert_eq!(failed["reason"], "review_not_saved");
    assert!(failed["storage_error"].is_string());
    assert!(failed.get("read").is_none() && failed.get("changes").is_none());
    assert!(!failed.to_string().contains("private line"));

    let (_empty, root) = repo(b"NEW");
    let result = call(&root, &args, 0);
    assert_eq!(result["complete"], true);
    assert_eq!(result["proposal"]["kind"], "search_review");
    assert_eq!(result["proposal"]["review"]["files"], json!([]));
    assert_eq!(result["proposal"]["baseline"]["exact_ready"], false);
    assert_eq!(result["read"]["items"][0]["text"], "NEW");
}

#[test]
fn brief_review_keeps_every_old_row_and_the_saved_page_size() {
    let (_dir, root) = repo("🚢OLD OLD\n# OLD\nNEW\n".as_bytes());
    fs::create_dir(root.join("legacy")).unwrap();
    fs::write(root.join("legacy/b.ini"), b"\xc2\xa9=OLD\r\n").unwrap();
    let args = [
        REVIEW,
        &[
            "--scope",
            "working",
            "--suffix",
            ".ini",
            "--encoding-path",
            "legacy=gbk",
            "--context",
            "1",
            "--limit",
            "1",
            "--preview-keep-prefix",
            "#",
            "--ascii-json",
        ],
    ]
    .concat();
    let full = call(&root, &args, 0);
    let short = call(&root, &[&args[..], &["--brief"]].concat(), 0);
    assert_eq!(full["kind"], "search_review");
    assert_eq!(full["capture_complete"], false);
    assert_eq!(full["hit_capture_complete"], true);
    assert_eq!(short["kind"], "brief_review");
    for field in [
        "verdict",
        "complete",
        "boundary",
        "baseline",
        "issues",
        "files_read",
        "counts",
        "review",
        "preview",
        "observation",
    ] {
        assert_eq!(short[field], full[field], "{field}");
    }
    assert_eq!(short["counts"], json!([4, 1]));
    assert_eq!(
        short["review"]["files"][0]["rows"][0],
        json!([1, [2, 6], "🚢OLD OLD"])
    );
    assert_eq!(short["review"]["files"][0]["nearby"], json!([[3, "NEW"]]));
    assert_eq!(
        short["review"]["files"][1]["rows"],
        json!([[1, [3], "漏=OLD"]])
    );
    assert_eq!(
        short["query"],
        json!({
            "query":"OLD","also":["NEW"],"scope":"working","globs":["*.ini"],
            "encoding_paths":["legacy=gbk"],"context":1
        })
    );
    assert!(short.to_string().len() < full.to_string().len());
    let id = short["id"].as_str().unwrap();
    let page = call(&root, &["show", id, "--page", "2", "--json"], 0);
    assert_eq!(page["query"], full["query"]);
    assert_eq!(page["hits"].as_array().unwrap().len(), 1);
    fs::write(root.join("a.ini"), "🚢NEW NEW\n# OLD\nNEW\n").unwrap();
    fs::write(root.join("legacy/b.ini"), b"\xc2\xa9=NEW\r\n").unwrap();
    let receipt = call(
        &root,
        &["verify", id, "--receipt", "--keep-line", "a.ini:2"],
        0,
    );
    assert_eq!(
        receipt["receipt"]["remaining"],
        json!([{"path":"a.ini","positions":[[2,3]]}])
    );
    assert_eq!(receipt["index_entries"]["verdict"], "passed");
}

#[test]
fn review_checks_text_even_in_files_with_no_source_hits() {
    let (_dir, root) = repo(b"OLD\n");
    fs::write(root.join(".gitignore"), b"ignored.ini\n").unwrap();
    fs::write(root.join("ignored.ini"), b"\0").unwrap();
    fs::write(root.join("other.txt"), b"\xff").unwrap();
    let silent = root.join("silent.ini");
    fs::write(&silent, b"\xef\xbb\xbfNEW\r\n").unwrap();
    fs::write(root.join("empty.ini"), b"").unwrap();
    let args = [
        REVIEW,
        &[
            "--brief",
            "--suffix",
            ".ini",
            "--encoding",
            "**/*.ini=utf-8",
        ],
    ]
    .concat();
    let tracked = call(&root, &args, 0);
    assert_eq!(tracked["files_read"], 1);
    assert!(tracked.get("text_check").is_none());

    let working = [&args[..], &["--scope", "working"]].concat();
    let d = call(&root, &working, 0);
    assert_eq!(d["kind"], "brief_review");
    assert_eq!(d["counts"], json!([1, 1]));
    assert_eq!(d["files_read"], 3);
    assert_eq!(d["review"]["files"].as_array().unwrap().len(), 1);
    assert_eq!(
        d["text_check"],
        json!({
            "strictly_decoded":{"utf-8":3},"nul_free":true,"without_old":2
        })
    );
    assert!(!d.to_string().contains("silent.ini"));
    let page = call(&root, &["show", d["id"].as_str().unwrap(), "--json"], 0);
    assert!(page.get("text_check").is_none());

    for bytes in [b"NEW\0".as_slice(), b"NEW\xff", b"\xff\xfeX\0"] {
        fs::write(&silent, bytes).unwrap();
        let gap = call(&root, &working, 2);
        assert_eq!(gap["reason"], "review_incomplete_search");
        assert_eq!(gap["issues"][0]["path"], "silent.ini");
        assert!(gap.get("text_check").is_none());
    }
}

#[test]
fn review_counts_sources_inside_existing_targets_and_decodes_unmatched_gbk() {
    let (_dir, root) = repo(b"topic.v2");
    fs::write(root.join("extra.ini"), b"\xd6\xd0").unwrap();
    let d = response(
        &root,
        &[
            "find",
            "topic",
            "--also",
            "topic.v2",
            "--scope",
            "working",
            "--encoding-path",
            "extra.ini=gbk",
            "--review",
            "--preview-keep-new",
        ],
        2,
    );
    assert_eq!(d["preview"]["unavailable"], "no_edits");
    assert_eq!(d["counts"], json!([1, 1]));
    assert_eq!(d["review"]["files"][0]["path"], "a.ini");
    assert_eq!(
        d["text_check"],
        json!({
            "strictly_decoded":{"utf-8":1,"gbk":1},"nul_free":true,"without_old":1
        })
    );
}

#[test]
fn review_reports_auto_detected_utf16_even_without_a_matching_line() {
    let (_dir, root) = repo(b"OLD");
    fs::create_dir_all(root.join("src/nested")).unwrap();
    fs::write(root.join("src/a.csv"), b"\xef\xbb\xbfOLD").unwrap();
    fs::write(root.join("src/nested/b.csv"), b"\xff\xfeX\0").unwrap();
    fs::write(root.join("src/nested/c.csv"), b"\xfe\xff\0X").unwrap();
    fs::write(root.join("src/other.md"), b"\xff\xfeY\0").unwrap();
    git(&root, &["add", "--", "src"]);
    let index = fs::read(root.join(".git/index")).unwrap();
    let review = |extra: &[&str], code| {
        let select = ["--path", "src", "--suffix", ".csv", "--ascii-json"];
        call(&root, &[REVIEW, &select, extra].concat(), code)
    };
    for flags in [&[][..], &["--brief"], &["--numbered", "--file-table"]] {
        let d = review(flags, 0);
        assert_eq!(d["auto_utf16_without_hits"], 2);
        assert_eq!(d["hint_code"], "auto_utf16");
        assert!(d["hint"].as_str().unwrap().contains("UTF-8"));
        assert_eq!(d["counts"], json!([1, 0]));
        assert_eq!(d["files_read"], 3);
        assert_eq!(
            d["text_check"],
            json!({
                "strictly_decoded":{"utf-8":1,"utf-16le":1,"utf-16be":1},
                "nul_free":true,"without_old":2
            })
        );
        assert_eq!(d["review"]["files"].as_array().unwrap().len(), 1);
        assert!(!d.to_string().contains("nested"));
    }
    let combined = review(&["--brief", "--read-matches", "--page-bytes", "2048"], 0);
    assert_eq!(combined["proposal"]["auto_utf16_without_hits"], 2);
    assert_eq!(combined["proposal"]["text_check"]["without_old"], 2);
    assert_eq!(combined["read"]["items"].as_array().unwrap().len(), 1);
    for rule in [
        ["--encoding-path", "src=utf-8"],
        ["--encoding", "**/*.csv=utf-8"],
    ] {
        let d = review(&rule, 2);
        assert_eq!(d["verdict"], "unknown");
        assert_eq!(d["complete"], false);
        assert_eq!(d["baseline"]["exact_ready"], false);
        assert_eq!(d["issue_count"], 2);
        assert!(d.get("auto_utf16_without_hits").is_none());
    }
    let mixed = review(&["--encoding-path", "src/nested/b.csv=utf-16le"], 0);
    assert_eq!(mixed["auto_utf16_without_hits"], 1);
    let explicit = review(&["--encoding-path", "src/nested=utf-16le"], 2);
    assert!(explicit.get("auto_utf16_without_hits").is_none());
    assert_eq!(explicit["issues"][0]["path"], "src/nested/c.csv");
    let other_hint = call(
        &root,
        &[REVIEW, &["--path", "src", "--glob", "[abc].csv"]].concat(),
        0,
    );
    assert_eq!(other_hint["hint_code"], "byte_glob");
    assert_eq!(other_hint["auto_utf16_without_hits"], 2);
    fs::write(root.join("src/a.csv"), b"unrelated").unwrap();
    let zero = review(&[], 0);
    assert_eq!(zero["auto_utf16_without_hits"], 2);
    assert_eq!(zero["text_check"]["without_old"], 3);
    assert_eq!(zero["review"]["files"], json!([]));
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
}

#[test]
fn review_counts_only_implicit_utf16_files_missing_from_the_source_rows() {
    let (_dir, root) = repo(b"");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/a"), b"\xff\xfeO\0L\0D\0").unwrap();
    fs::write(root.join("src/b"), b"\xff\xfeN\0E\0W\0").unwrap();
    fs::write(root.join("src/c"), b"\xff\xfeX\0X\0").unwrap();
    fs::write(root.join("src/d"), b"other").unwrap();
    git(&root, &["add", "--", "src"]);
    let select = ["--path", "src", "--encoding-path", "src/a=utf-16le"];
    let simple = call(&root, &[REVIEW, &select].concat(), 0);
    assert_eq!(simple["auto_utf16_without_hits"], 2);
    let pairs = [
        "find", "--pair", "OLD", "NEW", "--pair", "X", "Y", "--review",
    ];
    let paired = call(&root, &[&pairs[..], &select].concat(), 0);
    assert_eq!(paired["auto_utf16_without_hits"], 1);
    assert_eq!(
        paired["text_check"],
        json!({
            "strictly_decoded":{"utf-8":1,"utf-16le":3},"nul_free":true,"without_old":2
        })
    );
    assert_eq!(paired["review"]["files"].as_array().unwrap().len(), 2);
    let visible = call(
        &root,
        &[&pairs[..], &select, &["--encoding-path", "src/b=utf-16le"]].concat(),
        0,
    );
    assert!(visible.get("auto_utf16_without_hits").is_none());
    assert!(visible.get("hint_code").is_none());
}

#[test]
fn byte_glob_hint_keeps_file_and_decoder_selection_distinct() {
    let (_dir, root) = repo(b"");
    fs::create_dir(root.join("rosters")).unwrap();
    fs::write(root.join("rosters/ab.csv"), b"plain").unwrap();
    // The same bytes mean 漏 in GBK and © in UTF-8.
    fs::write(root.join("rosters/周末.csv"), [0xc2, 0xa9]).unwrap();
    git(&root, &["add", "--", "rosters"]);
    let find = |args: &[&str], code| {
        let query = ["find", "漏", "--also", "©", "--ascii-json"];
        call(&root, &[&query[..], args].concat(), code)
    };
    // Two question marks cover ab but not the six UTF-8 bytes of 周末.
    for (glob, decoder, files, counts) in [
        ("??.csv", "rosters/*.csv=gbk", 1, json!([0, 0])),
        ("[周a][末b].csv", "rosters/*.csv=gbk", 1, json!([0, 0])),
        ("*.csv", "rosters/??.csv=gbk", 2, json!([0, 1])),
    ] {
        let d = find(&["-g", glob, "--encoding", decoder], 0);
        assert_eq!(d["complete"], true);
        assert_eq!(d["files_read"], files);
        assert_eq!(d["counts"], counts);
        assert_eq!(d["hint_code"], "byte_glob");
        assert!(d["hint"].as_str().unwrap().contains("UTF-8"));
        let id = d["id"].as_str().unwrap();
        let expect = if counts[1] == 1 {
            "absent,present"
        } else {
            "absent,absent"
        };
        for action in [
            &["show", id, "--json"][..],
            &["verify", id, "--expect-all", expect, "--compact"],
        ] {
            let again = call(&root, action, 0);
            assert_eq!(again["hint_code"], "byte_glob");
            assert_eq!(again["counts"], counts);
        }
    }
    let exact = find(
        &[
            "--path",
            "rosters/周末.csv",
            "--encoding-path",
            "rosters/周末.csv=gbk",
        ],
        0,
    );
    assert_eq!(exact["counts"], json!([1, 0]));
    assert_eq!(exact["hits"][0]["encoding"], "gbk");
    assert!(exact.get("hint_code").is_none());
    let gap = find(&["-g", "*.csv", "--encoding", "??.csv=gbk"], 2);
    assert_eq!(gap["hint_code"], "encoding_scope_ambiguous");
}

#[test]
fn brief_review_preserves_filters_hints_and_exception_limits() {
    let (_dir, root) = repo(b"not selected");
    fs::create_dir(root.join("nested")).unwrap();
    fs::write(root.join("nested/.env"), b"\x80\r\n\xa2\xe3").unwrap();
    fs::write(root.join("nested/app.env"), b"OLD").unwrap();
    let query = [
        "find",
        "€",
        "--also",
        "x",
        "--scope",
        "working",
        "--path",
        "nested",
        "-g",
        "nested/.env",
        "--encoding",
        "nested/.env=gbk",
        "--review",
        "--brief",
    ];
    let result = call(&root, &query, 0);
    assert_eq!(result["kind"], "brief_review");
    assert_eq!(result["hint_code"], "literal_dotfile");
    assert!(result["hint"].is_string());
    assert_eq!(result["counts"], json!([2, 0]));
    assert_eq!(result["query"]["paths"], json!(["nested"]));
    assert_eq!(result["query"]["globs"], json!(["nested/.env"]));
    assert_eq!(result["query"]["encoding"], json!(["nested/.env=gbk"]));
    assert_ne!(result["baseline"]["keep_on_verify"], true);
}

#[test]
fn brief_review_falls_back_to_the_diagnostic_report() {
    let (_dir, root) = repo(b"NEW\n");
    call(&root, &["find", "OLD", "--brief"], 3);
    let args = [REVIEW, &["--brief"]].concat();
    let empty = call(&root, &args, 0);
    assert_eq!(empty["kind"], "search_review");
    assert_eq!(empty["baseline"]["reason"], "no_original_matches");
    let file = root.join("a.ini");
    fs::write(&file, "# OLD\n").unwrap();
    let none = response(
        &root,
        &[&args[..], &["--preview-keep-prefix", "#"]].concat(),
        2,
    );
    assert_eq!(none["kind"], "search_review");
    assert_eq!(none["preview"]["unavailable"], "no_edits");
    assert_eq!(none["review"]["files"][0]["count"], 1);
    fs::write(&file, [0xff]).unwrap();
    let gap = call(&root, &args, 2);
    assert_eq!(gap["kind"], "search_review");
    assert_eq!(gap["issues"][0]["path"], "a.ini");
    fs::write(&file, format!("OLD{}", "x".repeat(1500))).unwrap();
    let clipped = call(&root, &args, 2);
    assert_eq!(clipped["kind"], "search_review");
    assert_eq!(clipped["hits"][0]["clipped"], true);
    let (other, root) = repo(b"OLD");
    fs::write(other.path().join("state"), "blocked").unwrap();
    let blocked = call(&root, &args, 2);
    assert_eq!(blocked["kind"], "search_review");
    assert!(blocked["storage_error"].is_string());
    assert_eq!(blocked["hits"][0]["text"], "OLD");
}

#[test]
fn preview_counts_occurrences_without_changing_the_saved_query() {
    let text = "🚢Keep OLD OLD\r\n 🚢Keep OLD\r\n🚢keep OLD OLD\r\n";
    let (_dir, root) = repo(text.as_bytes());
    fs::write(root.join("保留.ini"), "🚢KeepMore OLD\n").unwrap();
    fs::write(root.join("b.ini"), "OLD\n").unwrap();
    let args = [
        REVIEW,
        &["--scope", "working", "--limit", "1", "--ascii-json"],
    ]
    .concat();
    let plain = call(&root, &args, 0);
    assert!(plain.get("preview").is_none());
    let all = call(&root, &[&args[..], &["--preview-all"]].concat(), 0);
    assert_eq!(
        all["preview"],
        json!({
            "rule":{"all":true},"expect":7,"write":["a.ini","b.ini","保留.ini"],"keep_lines":[]
        })
    );
    let selected = call(
        &root,
        &[&args[..], &["--preview-keep-prefix", "🚢Keep"]].concat(),
        0,
    );
    assert_eq!(
        selected["preview"],
        json!({
            "rule":{"keep_prefix":"🚢Keep"},"expect":4,"write":["a.ini","b.ini"],
            "keep_lines":["a.ini:1","保留.ini:1"]
        })
    );
    for d in [&all, &selected] {
        assert_eq!(d["review"], plain["review"]);
        assert_eq!(d["query"], plain["query"]);
        assert_eq!(d["verdict"], "observed");
    }
    let id = selected["id"].as_str().unwrap();
    let page = call(&root, &["show", id, "--page", "2", "--json"], 0);
    assert_eq!(page["query"], plain["query"]);
    assert_eq!(page["hits"][0]["line"], 1);
    assert!(page.get("preview").is_none());
    // Choose a different rule. The suggestion must not protect any lines itself.
    for path in ["a.ini", "b.ini", "保留.ini"] {
        let file = root.join(path);
        let content = fs::read_to_string(&file).unwrap();
        fs::write(file, content.replace("OLD", "NEW")).unwrap();
    }
    let verified = call(&root, &["verify", id, "--receipt"], 0);
    assert_eq!(verified["replacement"]["verified_replacements"], 7);
    assert_eq!(verified["receipt"]["remaining"], json!([]));
}

#[test]
fn file_preview_preserves_matching_rows_and_requires_explicit_selection_on_replay() {
    let config = b"endpoint=OLD\nbackup=OLD OLD\n";
    let (_dir, root) = repo(config);
    let file = "compat/a [v2].ini";
    let legacy = "compat/history.ini";
    fs::create_dir(root.join("compat")).unwrap();
    fs::write(root.join(file), config).unwrap();
    fs::write(root.join("compat/a v.ini"), config).unwrap();
    fs::write(root.join(legacy), b"\xc2\xa9=OLD\r\n").unwrap();
    let args = [
        REVIEW,
        &[
            "--scope",
            "working",
            "--brief",
            "--limit",
            "1",
            "--encoding-path",
            "compat/history.ini=gbk",
        ],
    ]
    .concat();
    let plain = call(&root, &args, 0);
    let selected = call(
        &root,
        &[
            &args[..],
            &["--preview-keep-file", legacy, "--preview-keep-file", file],
        ]
        .concat(),
        0,
    );
    for key in ["query", "counts", "baseline", "review"] {
        assert_eq!(selected[key], plain[key]);
    }
    assert_eq!(selected["counts"], json!([10, 0]));
    assert_eq!(selected["review"]["files"][3]["encoding"], "gbk");
    assert_eq!(
        selected["preview"],
        json!({
            "rule":{"keep_files":[legacy, file]}, "expect":6, "write":["a.ini","compat/a v.ini"],
            "keep_lines":["compat/a [v2].ini:1","compat/a [v2].ini:2","compat/history.ini:1"]
        })
    );
    // Neither the review ID nor the stored query carries permission or exceptions.
    let id = selected["id"].as_str().unwrap();
    let page = call(&root, &["show", id, "--json"], 0);
    assert!(page.get("preview").is_none());
    assert!(page["query"].get("keep_lines").is_none());
    let plan = call(&root, &["plan", id, "--json"], 0);
    assert_eq!(plan["planned_replacements"], 10);
    let mut approved = vec!["plan", id, "--json"];
    for line in selected["preview"]["keep_lines"].as_array().unwrap() {
        approved.extend(["--keep-line", line.as_str().unwrap()]);
    }
    assert_eq!(call(&root, &approved, 0)["planned_replacements"], 6);
    assert_eq!(fs::read(root.join(file)).unwrap(), config);
}

#[test]
fn file_prefix_and_existing_target_rules_share_one_line_limit() {
    let (_dir, root) = repo(b"OLD OLD_NEW\n");
    fs::write(root.join("b.ini"), "OLD_NEW\n# OLD\nOLD\n").unwrap();
    let args = [
        "find",
        "OLD",
        "--also",
        "OLD_NEW",
        "--scope",
        "working",
        "--review",
        "--preview-keep-new",
        "--preview-keep-prefix",
        "# ",
        "--preview-keep-file",
        "a.ini",
    ];
    let d = call(&root, &args, 0);
    assert_eq!(
        d["preview"],
        json!({
            "rule":{"keep_new":true,"keep_prefix":"# ","keep_files":["a.ini"]},
            "expect":1,"write":["b.ini"],"keep_lines":["a.ini:1","b.ini:1","b.ini:2"]
        })
    );
    // Only the selected file may override the mixed OLD/NEW check.
    fs::write(root.join("b.ini"), "# OLD\nOLD OLD_NEW\nOLD").unwrap();
    assert_eq!(
        response(&root, &args, 2)["preview"]["unavailable"],
        "mixed_old_and_new_line"
    );
    fs::write(root.join("b.ini"), "OLD_NEW\nOLD\n").unwrap();
    assert_eq!(
        response(&root, &args, 2)["preview"]["unavailable"],
        "prefix_not_found"
    );
    // File and prefix overlap. Multiple hits on one line consume one exception.
    let lines = "# OLD OLD\n".repeat(127);
    fs::write(root.join("a.ini"), &lines).unwrap();
    let selected = call(&root, &args, 0);
    assert_eq!(
        selected["preview"]["keep_lines"].as_array().unwrap().len(),
        128
    );
    assert_eq!(selected["preview"]["expect"], 1);
    fs::write(root.join("a.ini"), lines + "OLD\n").unwrap();
    let over = response(&root, &args, 2);
    assert_eq!(over["preview"]["unavailable"], "too_many_exceptions");
    assert!(over["preview"].get("keep_lines").is_none());
}

#[test]
fn every_preview_file_must_match_old_in_scope_without_expanding_the_search() {
    let (_dir, root) = repo(b"OLD\n");
    fs::create_dir(root.join("compat")).unwrap();
    fs::write(root.join("compat/no.ini"), "NEW\n").unwrap();
    fs::write(root.join("compat/keep.ini"), "OLD\n").unwrap();
    fs::write(root.join("outside.txt"), "OLD private_marker").unwrap();
    let base = [
        REVIEW,
        &[
            "--scope",
            "working",
            "--suffix",
            ".ini",
            "--preview-keep-file",
            "compat/keep.ini",
        ],
    ]
    .concat();
    for missing in [
        "compat",
        "compat/no.ini",
        "compat/KEEP.ini",
        "outside.txt",
        "missing.ini",
    ] {
        let d = response(
            &root,
            &[&base[..], &["--preview-keep-file", missing]].concat(),
            2,
        );
        assert_eq!(d["verdict"], "unknown");
        assert_eq!(d["counts"], json!([2, 1]));
        assert_eq!(d["review"]["files"].as_array().unwrap().len(), 2);
        assert!(!d.to_string().contains("private_marker"));
        assert_eq!(
            d["preview"],
            json!({
                "rule":{"keep_files":["compat/keep.ini",missing]}, "unavailable":"keep_file_not_found"
            })
        );
    }
    let none = response(
        &root,
        &[&base[..], &["--preview-keep-file", "a.ini"]].concat(),
        2,
    );
    assert_eq!(none["preview"]["unavailable"], "no_edits");
    fs::write(root.join("compat/keep.ini"), [0xff]).unwrap();
    let gap = call(&root, &base, 2);
    assert_eq!(gap["complete"], false);
    assert_eq!(gap["issues"][0]["path"], "compat/keep.ini");
}

#[test]
#[cfg(unix)]
fn a_windows_device_alias_cannot_be_suggested_as_a_write_target() {
    let (_dir, root) = repo(b"OLD\n");
    fs::write(root.join("Aux.ini"), "OLD\n").unwrap();
    let options = ["--scope", "working", "--preview-keep-file", "a.ini"];
    let result = response(&root, &[REVIEW, &options].concat(), 2);
    assert_eq!(result["preview"]["unavailable"], "unsupported_preview_path");
    assert!(result["preview"].get("write").is_none());
}

#[test]
fn invalid_preview_files_and_conflicts_are_rejected_before_search() {
    let (_dir, root) = repo(b"OLD");
    for invalid in [
        "",
        "../a.ini",
        "./a.ini",
        "a//b",
        "a/",
        r"a\b",
        "/a.ini",
        ".git/config",
        "a:stream",
        "*.ini",
        "x?",
        "x\u{202e}a",
        "a.",
        "a ",
        "AUX.ini",
        &"x".repeat(4097),
    ] {
        let d = call(
            &root,
            &[REVIEW, &["--preview-keep-file", invalid]].concat(),
            3,
        );
        assert_eq!(d["error"], "invalid_preview_file", "{invalid:?}");
    }
    let files: Vec<_> = (0..129).map(|i| format!("file{i}")).collect();
    let mut args = REVIEW.to_vec();
    for file in &files {
        args.extend(["--preview-keep-file", file]);
    }
    assert_eq!(call(&root, &args, 3)["error"], "too_many_preview_files");
    let keep = &["--preview-keep-file", "a.ini"][..];
    assert_eq!(
        call(&root, &[REVIEW, keep, keep].concat(), 3)["error"],
        "duplicate_preview_file"
    );
    call(&root, &[REVIEW, keep, &["--numbered"]].concat(), 3);
    call(
        &root,
        &[REVIEW, keep, &["--numbered", "--file-table"]].concat(),
        3,
    );
    let pair = &[
        "find", "--pair", "OLD", "NEW", "--pair", "A", "B", "--review",
    ][..];
    assert_eq!(
        call(&root, &[pair, keep].concat(), 3)["error"],
        "paired_review_requires_external_selection"
    );
    assert!(!root.parent().unwrap().join("state").exists());
}

#[test]
fn preview_keeps_versioned_lines_and_explicit_prefixes_without_saving_a_selection() {
    let source = "🚢通道 通道\r\n历史 通道 通道.v2\r\n通道.v2\r\n通道\r\n";
    let (_dir, root) = repo(source.as_bytes());
    fs::write(root.join("b.ini"), "通道.v2").unwrap();
    let args = [
        "find",
        "通道",
        "--also",
        "通道.v2",
        "--scope",
        "working",
        "--review",
        "--brief",
        "--preview-keep-prefix",
        "历史 ",
        "--ascii-json",
    ];
    let prefix = call(&root, &args, 0);
    assert_eq!(prefix["preview"]["expect"], 5);
    let both = call(&root, &[&args[..], &["--preview-keep-new"]].concat(), 0);
    assert_eq!(both["kind"], "brief_review");
    assert_eq!(both["counts"], json!([7, 3]));
    assert_eq!(both["review"], prefix["review"]);
    assert_eq!(
        both["preview"],
        json!({
            "rule":{"keep_prefix":"历史 ","keep_new":true},"expect":3,"write":["a.ini"],
            "keep_lines":["a.ini:2","a.ini:3","b.ini:1"]
        })
    );
    let id = both["id"].as_str().unwrap();
    let plan = call(&root, &["plan", id, "--json"], 0);
    assert_eq!(plan["planned_replacements"], 7);
    assert_eq!(fs::read(root.join("a.ini")).unwrap(), source.as_bytes());
}

#[test]
fn keep_new_preview_checks_every_old_span_and_refuses_partial_line_choices() {
    let (_dir, root) = repo(b"v-xyxy v-xyxy\nxy");
    let preview = ["--review", "--preview-keep-new", "--brief"];
    let args = [&["find", "xy", "--also", "v-xyxy"][..], &preview].concat();
    let d = call(&root, &args, 0);
    assert_eq!(
        d["preview"],
        json!({"rule":{"keep_new":true},"expect":1,"write":["a.ini"],"keep_lines":["a.ini:1"]})
    );
    let missing = response(
        &root,
        &[&args[..], &["--preview-keep-prefix", "#"]].concat(),
        2,
    );
    assert_eq!(missing["preview"]["unavailable"], "prefix_not_found");

    for (old, new, text, reason) in [
        ("xy", "abc", "xy\nabc", "new_does_not_contain_old"),
        ("xy", "xyz", "xyZ", "new_not_found"),
        ("xy", "xyz", "xyz", "no_edits"),
        ("xy", "xyz", "xyz xy\nxy", "mixed_old_and_new_line"),
        ("xy", "xyz", "xy xyz\nxy", "mixed_old_and_new_line"),
        // The first aa overlaps the start of aab but isn't inside it.
        ("aa", "aab", "aaab\naa", "mixed_old_and_new_line"),
        // The middle aa straddles two adjacent aaa spans.
        ("aa", "aaa", "aaaaaa\naa", "mixed_old_and_new_line"),
    ] {
        fs::write(root.join("a.ini"), text).unwrap();
        let args = [&["find", old, "--also", new][..], &preview].concat();
        let d = response(&root, &args, 2);
        assert_eq!(d["verdict"], "unknown");
        assert_eq!(d["kind"], "search_review");
        assert!(d["review"]["files"].is_array());
        assert_eq!(
            d["preview"],
            json!({"rule":{"keep_new":true},"unavailable":reason})
        );
    }
}

#[test]
fn unavailable_preview_preserves_review_without_selection_fields() {
    let (_dir, root) = repo(b"OLD\nOLD\n");
    let refusal = |prefix: Option<&str>, reason: &str| {
        let mut args = [REVIEW, &["--scope", "working"]].concat();
        let rule = if let Some(prefix) = prefix {
            args.extend(["--preview-keep-prefix", prefix]);
            json!({"keep_prefix":prefix})
        } else {
            args.push("--preview-all");
            json!({"all":true})
        };
        let d = response(&root, &args, 2);
        assert_eq!(d["verdict"], "unknown");
        assert!(d["review"]["files"].is_array());
        assert_eq!(d["preview"], json!({"rule":rule,"unavailable":reason}));
    };
    refusal(Some("#"), "prefix_not_found");
    refusal(Some("OLD"), "no_edits");
    let file = root.join("a.ini");
    fs::write(&file, "OLD OLD\n").unwrap();
    refusal(Some("OLD"), "no_edits");
    fs::write(root.join(".gitignore"), "# OLD\n").unwrap();
    refusal(None, "working_ignore_rule");
    fs::write(root.join(".gitignore"), "# NEW\n").unwrap();
    fs::write(&file, "NEW\n").unwrap();
    refusal(None, "no_edits");
    fs::write(&file, "# OLD\n".repeat(129) + "OLD\n").unwrap();
    refusal(Some("#"), "too_many_exceptions");
    for i in 0..64 {
        fs::write(root.join(format!("b{i}.ini")), "OLD").unwrap();
    }
    refusal(None, "too_many_targets");
    fs::write(file, [0xff]).unwrap();
    let gap = call(&root, &[REVIEW, &["--preview-all"]].concat(), 2);
    assert_eq!(gap["complete"], false);
    assert_eq!(gap["issues"][0]["path"], "a.ini");
}

#[test]
fn preview_rejects_unusable_literals_without_hiding_the_original() {
    let (_dir, root) = repo(b"OLD\n");
    // BEL already prevents a byte-exact baseline, even without a preview.
    let invalid = call(
        &root,
        &[
            "find",
            "OLD",
            "--also",
            "N\u{7}EW",
            "--review",
            "--preview-all",
        ],
        2,
    );
    assert_eq!(invalid["reason"], "review_baseline_unavailable");
    for new in ["N\tEW", "N\u{202e}EW", "-NEW"] {
        let d = response(
            &root,
            &[
                "find",
                "OLD",
                &format!("--also={new}"),
                "--review",
                "--preview-all",
            ],
            2,
        );
        assert_eq!(d["review"]["files"][0]["count"], 1);
        assert_eq!(d["preview"]["unavailable"], "unsupported_preview_literal");
        assert!(d["preview"].get("write").is_none());
    }
}

#[test]
fn incompatible_modes_never_silently_drop_a_review_option() {
    let (_dir, root) = repo(b"OLD\nOLD.v2\n");
    for flags in [
        &["--preview-all"][..],
        &["--preview-keep-prefix", "#"],
        &["--preview-keep-file", "a.ini"],
        &["--preview-keep-new"],
        &["--brief"],
    ] {
        for mode in ["--plan", "--compact", "--no-store"] {
            let args = [
                &["find", "OLD", "--also", "OLD.v2"][..],
                flags,
                &[mode, "--ascii-json"],
            ]
            .concat();
            let d = call(&root, &args, 3);
            assert!(d.get("id").is_none());
        }
    }
    assert!(!root.parent().unwrap().join("state").exists());
}

#[test]
fn preview_requires_compatible_rules_and_a_review() {
    let (_dir, root) = repo(b"OLD");
    for flags in [
        &["--preview-all"][..],
        &["--preview-keep-prefix", "#"],
        &["--preview-keep-file", "a.ini"],
        &["--preview-keep-new"],
    ] {
        call(&root, &[&REVIEW[..4], flags, &["--ascii-json"]].concat(), 3);
        call(&root, &[REVIEW, flags, flags].concat(), 3);
    }
    for keep in [
        &["--preview-keep-prefix", "#"][..],
        &["--preview-keep-new"],
        &["--preview-keep-file", "a.ini"],
    ] {
        call(&root, &[REVIEW, &["--preview-all"], keep].concat(), 3);
    }
    for prefix in ["", "a\nb", "#\u{7}", "a\u{202e}b", "\u{2068}"] {
        call(
            &root,
            &[REVIEW, &["--preview-keep-prefix", prefix]].concat(),
            3,
        );
    }
}

#[test]
fn review_crosses_page_boundaries_and_preserves_the_original_baseline() {
    let text = "OLD\n".repeat(99) + "north\n🚢=OLD OLD\r\nsouth\nNEW\n";
    let (_dir, root) = repo(text.as_bytes());
    let index = || fs::read(root.join(".git/index")).unwrap();
    let before = index();
    let args = ["--limit", "100", "--context", "1", "--ascii-json"];
    let d = call(&root, &[REVIEW, &args].concat(), 0);
    assert_eq!(d["counts"], json!([101, 1]));
    assert_eq!(d["query"]["hit_pattern"], 0);
    assert_eq!(d["hit_capture_complete"], true);
    assert_eq!(d["capture_complete"], false);
    assert_eq!(d["baseline"]["exact_ready"], true);
    assert_eq!(d["baseline"]["index_ready"], true);
    assert_eq!(d["baseline"]["keep_on_verify"], true);
    for key in ["hits", "page", "has_more"] {
        assert!(d.get(key).is_none());
    }
    let f = &d["review"]["files"][0];
    assert_eq!(f["path"], "a.ini");
    assert_eq!(f["encoding"], "utf-8");
    assert_eq!(f["count"], 101);
    assert_eq!(f["rows"].as_array().unwrap().len(), 100);
    assert_eq!(f["rows"][99], json!([101, [3, 7], "🚢=OLD OLD"]));
    assert_eq!(f["nearby"], json!([[100, "north"], [102, "south"]]));

    let id = d["id"].as_str().unwrap();
    let page = call(&root, &["show", id, "--page", "2", "--json"], 0);
    assert_eq!(page["hits"][0]["column"], 7);
    assert!(page["hits"][0]["sha256"].is_string());
    let keep = ["--keep-line", "a.ini:101", "--json"];
    let plan = call(&root, &[&["plan", id][..], &keep].concat(), 0);
    assert_eq!(plan["supports_receipt"], true);
    assert_eq!(plan["planned_replacements"], 99);
    assert_eq!(fs::read(root.join("a.ini")).unwrap(), text.as_bytes());
    assert_eq!(index(), before);

    fs::write(root.join("a.ini"), text.replacen("OLD", "NEW", 99)).unwrap();
    let verify = ["verify", id, "--exact-replacement", "--same-index"];
    let v = call(&root, &[&verify[..], &keep].concat(), 0);
    assert_eq!(v["replacement"]["verified_replacements"], 99);
    assert_eq!(v["index_entries"]["verdict"], "passed");
    assert_eq!(v["counts"], json!([2, 100]));
    assert!(v.get("receipt").is_none());
    let receipt = call(
        &root,
        &[&["verify", id, "--receipt"][..], &keep].concat(),
        0,
    );
    assert_eq!(
        receipt["receipt"],
        json!({
            "changed":["a.ini"],"remaining":[{"path":"a.ini","positions":[[101,3],[101,7]]}]
        })
    );
    assert_eq!(index(), before);
}

#[test]
fn receipt_lists_new_matches_at_join_boundaries_and_fully_protected_files() {
    let (_dir, root) = repo("🚢aabbb\r\n".as_bytes());
    fs::write(root.join("保留.ini"), "ab ab").unwrap();
    let first = call(
        &root,
        &[
            "find", "ab", "--also", "b", "--scope", "working", "--review", "--limit", "1",
        ],
        0,
    );
    let id = first["id"].as_str().unwrap();
    let args = [
        "verify",
        id,
        "--receipt",
        "--keep-line",
        "保留.ini:1",
        "--ascii-json",
    ];
    fs::write(root.join("a.ini"), "🚢abbb\r\n").unwrap();
    let d = call(&root, &args, 0);
    assert_eq!(
        d["receipt"],
        json!({
            "changed":["a.ini"], "remaining":[
                {"path":"a.ini","positions":[[1,2]]},
                {"path":"保留.ini","positions":[[1,1],[1,4]]}
            ]
        })
    );
    assert_eq!(d["baseline_id"], id);
    assert_ne!(d["id"], id);
    assert_eq!(d["compact"], true);
    assert_eq!(d["hits"], json!([]));
    let page = call(
        &root,
        &["show", d["id"].as_str().unwrap(), "--page", "3", "--json"],
        0,
    );
    assert_eq!(page["hits"][0]["column"], 4);
    assert_eq!(page["hits"][0]["path"], "保留.ini");
}

#[test]
fn receipt_requires_complete_stable_bytes_and_an_unchanged_index() {
    let (_dir, root) = repo(b"OLD");
    let first = call(&root, REVIEW, 0);
    let id = first["id"].as_str().unwrap();
    let args = ["verify", id, "--receipt"];
    let wrong = call(&root, &args, 1);
    assert_eq!(wrong["replacement"]["verdict"], "failed");
    fs::write(root.join("a.ini"), [0xff]).unwrap();
    let gap = call(&root, &args, 2);
    assert_eq!(gap["complete"], false);
    fs::write(root.join("a.ini"), "NEW").unwrap();
    let ok = call(&root, &args, 0);
    assert_eq!(ok["receipt"], json!({"changed":["a.ini"],"remaining":[]}));
    git(&root, &["add", "--", "a.ini"]);
    let staged = call(&root, &args, 1);
    assert_eq!(staged["replacement"]["verdict"], "passed");
    assert_eq!(staged["index_entries"]["verdict"], "failed");
}

#[test]
fn receipt_does_not_truncate_or_conflate_capture_and_verification() {
    for n in [1024, 1025] {
        let (_dir, root) = repo("OLD\n".repeat(n).as_bytes());
        let first = call(
            &root,
            &[
                "find", "OLD", "--also", "OLDOLD", "--review", "--limit", "1",
            ],
            0,
        );
        let id = first["id"].as_str().unwrap();
        let mut args = vec![
            "verify",
            id,
            "--receipt",
            "--same-index",
            "--exact-replacement",
            "--compact",
        ];
        let after = if n == 1024 {
            "OLDOLD\n".repeat(n)
        } else {
            args.extend(["--keep-line", "a.ini:1"]);
            format!("OLD\n{}", "OLDOLD\n".repeat(n - 1))
        };
        fs::write(root.join("a.ini"), after).unwrap();
        let d = call(&root, &args, if n == 1024 { 0 } else { 2 });
        assert_eq!(
            d["edit_summary"]["old_locations"].as_array().unwrap().len(),
            20
        );
        assert_eq!(d["edit_summary"]["old_locations_truncated"], true);
        assert_eq!(d["replacement"]["verdict"], "passed");
        assert_eq!(d["index_entries"]["verdict"], "passed");
        if n == 1024 {
            let rows = d["receipt"]["remaining"][0]["positions"]
                .as_array()
                .unwrap();
            assert_eq!(rows.len(), 2048);
            assert_eq!(rows[2047], json!([1024, 4]));
            assert_eq!(d["capture_complete"], false);
        } else {
            assert_eq!(d["verdict"], "unknown");
            assert_eq!(d["reason"], "receipt_incomplete_locations");
            assert_eq!(d["counts"][0], 2049);
            assert!(d["id"].is_string());
            assert_eq!(d["hits"].as_array().unwrap().len(), 1);
            args.retain(|arg| *arg != "--receipt");
            let plain = call(&root, &args, 0);
            assert!(plain.get("receipt").is_none());
        }
    }
}

#[test]
fn receipt_only_needs_old_coordinates_even_when_after_text_is_clipped() {
    let (_dir, root) = repo(b"OLD");
    let new = format!("{}OLD", "x".repeat(1300));
    let first = call(&root, &["find", "OLD", "--also", &new, "--review"], 0);
    fs::write(root.join("a.ini"), new).unwrap();
    let id = first["id"].as_str().unwrap();
    let d = call(&root, &["verify", id, "--receipt"], 0);
    assert_eq!(
        d["receipt"]["remaining"][0]["positions"],
        json!([[1, 1301]])
    );
    let p = call(&root, &["show", d["id"].as_str().unwrap(), "--json"], 0);
    assert_eq!(p["hits"][0]["clipped"], true);
}

#[test]
fn receipt_keeps_a_partial_group_once_and_recovers_later_files() {
    let padding = "bba\n".repeat(2045);
    let (_dir, root) = repo(format!("aaa\n{padding}aaa\n").as_bytes());
    let utf16 = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    fs::write(root.join("b.ini"), utf16("\u{feff}🐋 aaa\r\n")).unwrap();
    git(&root, &["add", "--", "b.ini"]);
    let first = call(&root, &["find", "aa", "--also", "bba", "--json"], 0);
    assert_eq!(first["capture_complete"], true);
    fs::write(root.join("a.ini"), format!("bbaa\n{padding}bbaa\n")).unwrap();
    fs::write(root.join("b.ini"), utf16("\u{feff}🐋 bbaa\r\n")).unwrap();
    let d = call(
        &root,
        &["verify", first["id"].as_str().unwrap(), "--receipt"],
        0,
    );
    assert_eq!(d["query"], first["query"]);
    assert_eq!(
        d["receipt"]["remaining"],
        json!([
            {"path":"a.ini","positions":[[1,3],[2047,3]]},
            {"path":"b.ini","positions":[[1,5]]},
        ])
    );
}

#[test]
fn capturing_only_new_cannot_prove_missing_old_locations() {
    let (_dir, root) = repo(b"OLD");
    let first = call(
        &root,
        &[
            "find",
            "OLD",
            "--also",
            "pre_OLD",
            "--hit-pattern",
            "1",
            "--json",
        ],
        0,
    );
    fs::write(root.join("a.ini"), "pre_OLD").unwrap();
    let d = call(
        &root,
        &["verify", first["id"].as_str().unwrap(), "--receipt"],
        2,
    );
    assert_eq!(d["reason"], "receipt_incomplete_locations");
    assert_eq!(d["counts"], json!([1, 1]));
    assert_eq!(d["hit_capture_complete"], true);
    assert_eq!(d["replacement"]["verdict"], "passed");
    assert_eq!(d["index_entries"]["verdict"], "passed");
}

#[test]
fn receipt_rejects_unrelated_or_unsaved_checks() {
    let (_dir, root) = repo(b"OLD");
    for flags in [
        &["--expect", "absent"][..],
        &["--pattern", "0"],
        &["--expect-all", "absent,present"],
        &["--no-store"],
    ] {
        let args = ["verify", "unused", "--receipt"];
        let d = call(&root, &[&args[..], flags].concat(), 3);
        let error = d["error"].as_str().unwrap();
        assert!(error.contains("--receipt") && error.contains(flags[0]));
    }
}

#[test]
fn empty_and_full_review_are_distinct_from_incomplete_capture() {
    let (_dir, root) = repo(b"NEW");
    let empty = call(&root, REVIEW, 0);
    assert_eq!(empty["review"]["files"], json!([]));
    assert_eq!(empty["baseline"]["exact_ready"], false);
    let file = root.join("a.ini");
    fs::write(&file, "OLD\n".repeat(2048)).unwrap();
    let d = call(&root, &[REVIEW, &["--limit", "1"]].concat(), 0);
    let f = &d["review"]["files"][0];
    assert_eq!(f["rows"].as_array().unwrap().len(), 2048);
    assert_eq!(f["rows"][2047], json!([2048, [1], "OLD"]));
    assert!(f.get("nearby").is_none());
    fs::write(&file, "OLD\n".repeat(2049)).unwrap();
    let short = call(&root, REVIEW, 2);
    assert_eq!(short["counts"], json!([2049, 0]));
    assert_eq!(short["retained"], 2048);
    assert_eq!(short["hit_capture_complete"], false);
}

#[test]
fn keep_evidence_when_a_review_cannot_be_completed() {
    let (_dir, root) = repo(b"OLD");
    let file = root.join("a.ini");
    fs::write(&file, format!("OLD{}", "x".repeat(1500))).unwrap();
    let clipped = call(&root, REVIEW, 2);
    assert_eq!(clipped["hits"][0]["clipped"], true);
    fs::write(&file, format!("OLD\n{}", "x".repeat(1500))).unwrap();
    let context = call(&root, &[REVIEW, &["--context", "1"]].concat(), 2);
    assert_eq!(context["hits"][0]["clipped"], true);
    assert_eq!(call(&root, REVIEW, 0)["review"]["files"][0]["count"], 1);
    fs::write(file, [0xff]).unwrap();
    let gap = call(&root, REVIEW, 2);
    assert_eq!(gap["complete"], false);
    assert_eq!(gap["issues"][0]["path"], "a.ini");

    let (dir, root) = repo(b"OLD");
    fs::write(dir.path().join("state"), "blocked").unwrap();
    let blocked = call(&root, REVIEW, 2);
    assert!(blocked["storage_error"].is_string());
    assert_eq!(blocked["hits"][0]["text"], "OLD");
}

#[test]
fn review_retains_distinct_gbk_bytes_and_context_across_files() {
    let input = b"[archive]\r\n\x80=OLD\r\n[live]\r\n\xa2\xe3=OLD\r\n";
    let (_dir, root) = repo(input);
    let second = root.join("b.ini");
    let utf16 = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    fs::write(&second, utf16("\u{feff}[remote]\n🚢OLD")).unwrap();
    fs::write(root.join("elsewhere.md"), "OLD").unwrap();
    let args = [
        "--scope",
        "working",
        "-g",
        "*.ini",
        "--encoding",
        "a.ini=gbk",
        "--context",
        "1",
        "--ascii-json",
    ];
    let d = call(&root, &[REVIEW, &args].concat(), 0);
    assert_eq!(d["counts"], json!([3, 0]));
    assert_eq!(
        d["review"]["files"],
        json!([
            {"path":"a.ini","encoding":"gbk","count":2,
             "rows":[[2,[3],"€=OLD"], [4,[3],"€=OLD"]],"nearby":[[1,"[archive]"],[3,"[live]"]]},
            {"path":"b.ini","encoding":"utf-16le","count":1,
             "rows":[[2,[2],"🚢OLD"]],"nearby":[[1,"[remote]"]]}
        ])
    );
    assert_eq!(d["baseline"]["keep_on_verify"], true);
    let args = [
        "verify",
        d["id"].as_str().unwrap(),
        "--keep-line",
        "a.ini:2",
        "--exact-replacement",
        "--same-index",
        "--json",
    ];
    let first = root.join("a.ini");
    let edited = b"[archive]\r\n\x80=OLD\r\n[live]\r\n\xa2\xe3=NEW\r\n";
    fs::write(&first, edited).unwrap();
    fs::write(second, utf16("\u{feff}[remote]\n🚢NEW")).unwrap();
    let verified = call(&root, &args, 0);
    assert_eq!(verified["counts"], json!([1, 2]));
    assert_eq!(verified["replacement"]["verified_replacements"], 2);
    // The displayed text is unchanged after this re-encoding. The bytes differ.
    fs::write(first, b"[archive]\r\n\x80=OLD\r\n[live]\r\n\x80=NEW\r\n").unwrap();
    assert_eq!(call(&root, &args, 1)["replacement"]["mismatch_count"], 1);
}

#[test]
fn gbk_aliases_need_a_fresh_baseline_to_protect_one_line() {
    let raw = b"\x80\r\n\xa2\xe3";
    let (_dir, root) = repo(raw);
    let query = [
        "find",
        "€",
        "--also",
        "x",
        "--encoding",
        "a.ini=gbk",
        "--ascii-json",
    ];
    let first = call(&root, &[&query[..], &["--review"]].concat(), 0);
    assert_eq!(first["review"]["files"][0]["count"], 2);
    assert_ne!(first["baseline"]["keep_on_verify"], true);
    let keep = ["--keep-line", "a.ini:2"];
    call(&root, &[&query[..], &["--review"], &keep].concat(), 3);
    let new = call(&root, &[&query[..], &keep].concat(), 0);
    assert_ne!(new["id"], first["id"]);
    assert_eq!(new["baseline"]["exact_ready"], true);
    assert_eq!(new["baseline"]["index_ready"], true);
    assert_eq!(new["baseline"]["planned_replacements"], 1);
    let file = root.join("a.ini");
    assert_eq!(fs::read(&file).unwrap(), raw);
    let verify = [
        "verify",
        new["id"].as_str().unwrap(),
        "--exact-replacement",
        "--same-index",
        "--ascii-json",
    ];
    fs::write(&file, b"x\r\n\xa2\xe3").unwrap();
    let verified = call(&root, &verify, 0);
    assert_eq!(verified["replacement"]["verified_replacements"], 1);
    assert_eq!(verified["index_entries"]["verdict"], "passed");
    fs::write(&file, b"x\r\n\x80").unwrap();
    call(&root, &verify, 1);
    fs::write(&file, b"#\x80\r\n\xa2\xe3").unwrap();
    let d = response(
        &root,
        &[&query[..], &["--review", "--preview-keep-prefix", "#"]].concat(),
        2,
    );
    assert_eq!(d["preview"]["unavailable"], "exceptions_unavailable");
    assert_eq!(d["review"]["files"][0]["count"], 2);
}

#[test]
fn incompatible_modes_never_issue_a_review() {
    let (_dir, root) = repo(b"OLD");
    for args in [
        &["--plan"][..],
        &["--compact"],
        &["--no-store"],
        &["--regex"],
        &["--scope", "directory"],
        &["--hit-pattern", "1"],
        &["--keep-line", "a.ini:1"],
    ] {
        let d = call(&root, &[REVIEW, args].concat(), 3);
        assert!(d["error"].is_string());
    }
}
