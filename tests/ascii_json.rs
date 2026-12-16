use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn check(root: &Path, args: &[&str], expected: i32) -> Value {
    let response = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(response.status.code(), Some(expected), "{response:?}");
    assert!(response.stderr.is_empty());
    assert!(response.stdout.is_ascii());
    let data: Value = serde_json::from_slice(&response.stdout).unwrap();
    assert_eq!(data["cli_exit"], expected);
    data
}

#[test]
fn unicode_survives_compact_search_saved_pages_and_recheck() {
    let temp = tempfile::tempdir().unwrap();
    // macOS can present a temporary directory through a symlink. The result
    // store requires the actual path, including for the sibling state folder.
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    let name = "文档🦀.txt";
    let old = "值🦀";
    fs::write(root.join(name), old).unwrap();
    let hit = check(
        &root,
        &[
            "find",
            old,
            "--also",
            "新",
            "--scope",
            "directory",
            "--compact",
            "--ascii-json",
        ],
        0,
    );
    assert_eq!(hit["compact"], true, "{hit}");
    assert_eq!(hit["hits"][0]["path"], name);
    let id = hit["id"].as_str().unwrap();
    let page = check(&root, &["--ascii-json", "show", id], 0);
    assert_eq!(page["hits"][0]["text"], old);
    fs::write(root.join(name), "新").unwrap();
    let verified = check(
        &root,
        &["verify", id, "--exact-replacement", "--ascii-json"],
        0,
    );
    assert_eq!(verified["verdict"], "passed");
}

#[test]
fn ascii_json_applies_to_errors_and_preserves_doctor_redaction() {
    let temp = tempfile::tempdir().unwrap();
    for flag in ["--ascii-json", "--json"] {
        for args in [
            [flag, "output", "invalid", "--raw"],
            ["output", "invalid", flag, "--raw"],
            ["output", "invalid", "--raw", flag],
        ] {
            let error = check(temp.path(), &args, 3);
            assert!(error["error"].as_str().unwrap().contains("--raw"));
        }
    }
    let bad = check(
        temp.path(),
        &[
            "--ascii-json",
            "--lang",
            "zh",
            "doctor",
            "--handoff",
            "private_value",
        ],
        3,
    );
    assert_eq!(bad["error"], "invalid_handoff_sample");
    assert!(bad["hint"].as_str().unwrap().contains("固定示例"));
    assert!(!bad.to_string().contains("private_value"));
    let info = check(
        temp.path(),
        &["guide", "--lang", "zh", "--json", "--ascii-json"],
        0,
    );
    assert!(info["guide"].as_str().unwrap().contains("复查"));
}

#[test]
fn a_review_with_one_literal_explains_both_paths_without_saving_a_search() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("work");
    fs::create_dir(&root).unwrap();
    let base = [
        "find",
        "private_column",
        "--scope",
        "working",
        "--path",
        "reports",
        "--suffix",
        ".sql",
        "--review",
        "--brief",
        "--ascii-json",
    ];
    let mut args = base.to_vec();
    let en = check(&root, &args, 3);
    args.extend(["--lang=zh", "--read-matches", "--page-bytes", "512"]);
    let zh = check(&root, &args, 3);
    for error in [&en, &zh] {
        assert_eq!(
            error["error"],
            "replacement_requires_two_distinct_working_tree_literals"
        );
        assert_eq!(error["schema_version"], 1);
        let hint = error["hint"].as_str().unwrap();
        assert!(hint.contains("sash find OLD --also NEW --review"));
        assert!(hint.contains("sash find OLD --ascii-json"));
        assert!(error.get("id").is_none() && error.get("read").is_none());
        assert!(!error.to_string().contains("private_column"));
    }
    assert!(en["hint"].as_str().unwrap().contains("search only"));
    assert!(zh["hint"].as_str().unwrap().contains("仅搜索"));
    assert!(!temp.path().join("state").exists());
}

#[test]
fn a_missing_target_hint_is_specific_to_a_literal_review() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("work");
    fs::create_dir(&root).unwrap();
    for flags in [
        &["--review", "--also", "OLD"][..],
        &["--review", "--also", "A", "--also", "B"],
        &["--review", "--regex"],
        &[
            "--review",
            "--commit",
            "0123456789012345678901234567890123456789",
        ],
        &["--review", "--scope", "directory"],
        &["--review", "--keep-line", "file.txt:2"],
        &["--review", "--hit-pattern", "1"],
        &["--plan"],
    ] {
        let mut args = vec!["find", "OLD", "--ascii-json"];
        args.extend_from_slice(flags);
        let error = check(&root, &args, 3);
        assert!(error.get("hint").is_none(), "{error}");
    }
    let invalid = check(
        &root,
        &[
            "find",
            "OLD",
            "--review",
            "--suffix",
            "*.sql",
            "--ascii-json",
        ],
        3,
    );
    assert_eq!(invalid["error"], "invalid_suffix");
    assert!(invalid["hint"].as_str().unwrap().contains("--suffix"));
    assert!(!temp.path().join("state").exists());
}

#[test]
fn a_cat_typo_suggests_a_bounded_read_without_reading_the_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("cat"), "private_contents").unwrap();
    let err = check(root, &["cat", "cat", "--ascii-json"], 3);
    let hint = err["hint"].as_str().unwrap();
    for term in ["sash read", "100", "issue", "next_line"] {
        assert!(hint.contains(term));
    }
    assert!(!err.to_string().contains("private_contents"));
    let zh = check(root, &["--ascii-json", "--lang=zh", "cat", "x"], 3);
    assert!(zh["hint"].as_str().unwrap().contains("解码文本"));
    let actual = check(root, &["read", "cat", "--ascii-json"], 0);
    assert_eq!(actual["items"][0]["text"], "private_contents");
    let other = check(root, &["--ascii-json", "unknown", "cat"], 3);
    assert!(other.get("hint").is_none());
    let other = check(root, &["--ascii-json", "en", "cat"], 3);
    assert!(other.get("hint").is_none());
    let zh = check(root, &["--lang", "zh", "--ascii-json", "cat"], 3);
    assert!(zh["hint"].as_str().unwrap().contains("解码文本"));
}

#[test]
fn review_read_flags_explain_a_misplaced_filename_without_opening_it() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("work");
    fs::create_dir(&root).unwrap();
    let file = "生产 config.yaml";
    fs::write(root.join(file), "OLD private_column").unwrap();
    let base = [
        "find", "OLD", "--also", "NEW", "--review", "--brief", "--path", ".",
    ];
    for flag in ["--read-paths", "--read-matches"] {
        for language in ["en", "zh"] {
            let mut args = vec!["--ascii-json", "--lang", language];
            args.extend(base);
            args.extend([flag, file]);
            let err = check(&root, &args, 3);
            let hint = err["hint"].as_str().unwrap_or_default();
            for term in ["--path FILE", "--read-paths", "--read-matches"] {
                assert!(hint.contains(term), "{err}");
            }
            assert_eq!(hint.contains("目录"), language == "zh");
            assert!(!hint.contains(file));
            assert!(!err.to_string().contains("private_column"));
            assert!(err.get("id").is_none() && err.get("read").is_none());
        }
    }
    for extra in [
        &["--read-paths", "--unknown"][..],
        &["--read-paths", "--changes", file],
        &["--read-paths", "--read-matches"],
        &["--read-paths", "--", file],
        &["--unknown", "--read-paths", file],
    ] {
        let mut args = vec!["--ascii-json"];
        args.extend(base);
        args.extend_from_slice(extra);
        assert!(check(&root, &args, 3).get("hint").is_none());
    }
    assert!(!temp.path().join("state").exists());
}

#[test]
fn additional_review_checks_require_a_saved_review_and_explicit_read_paths() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("work");
    fs::create_dir(&root).unwrap();
    for flags in [
        &["--changes"][..],
        &["--path", "x", "--read-paths"],
        &["--review", "--read-paths"],
        &["--no-store", "--changes"],
        &["--plan", "--path", "x", "--read-paths"],
        &["--compact", "--path", "x", "--read-paths"],
        &["--review", "--path", "x", "--lines", "150"],
        &["--review", "--read-paths", "--lines", "150"],
        &["--path", "x", "--read-paths", "--lines", "150"],
        &["--no-store", "--path", "x", "--lines", "150"],
        &["--plan", "--path", "x", "--lines", "150"],
        &["--compact", "--path", "x", "--lines", "150"],
    ] {
        let mut args = vec!["find", "A", "--also", "B", "--ascii-json"];
        args.extend_from_slice(flags);
        let error = check(&root, &args, 3);
        assert!(error["error"].as_str().unwrap().contains("--"), "{error}");
        assert!(error.get("read").is_none() && error.get("changes").is_none());
    }
    assert!(!temp.path().join("state").exists());
}

#[test]
fn review_page_size_errors_are_json_before_a_search() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("work");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("x"), "A").unwrap();
    for flags in [
        &["--lines", "1"][..],
        &["--lines=1"],
        &["--changes", "--review", "--lines", "1"],
        &["--review", "--read-paths", "--lines=0"],
        &["--review", "--read-paths", "--lines", "2001"],
        &[
            "--review",
            "--read-paths",
            "--lines",
            "18446744073709551616",
        ],
        &["--review", "--read-paths", "--lines", "-1"],
        &["--review", "--read-paths", "--lines", "10", "--lines=11"],
    ] {
        let mut args = vec!["find", "A", "--also", "B", "--path", "x"];
        args.extend_from_slice(flags);
        let error = check(&root, &args, 3);
        assert!(error["error"].is_string(), "{error}");
        assert!(error.get("id").is_none() && error.get("proposal").is_none());
    }
    assert!(!temp.path().join("state").exists());
}

#[test]
fn combined_read_keeps_file_coverage_even_when_git_is_unavailable() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("a"), "one\ntwo\n").unwrap();
    let data = check(
        root,
        &["--ascii-json", "read", "a", "--changes", "--lines", "1"],
        3,
    );
    assert_eq!(data["complete"], false);
    assert_eq!(data["changes"]["error"], "git_root_required");
    assert_eq!(data["read"]["items"][0]["next_line"], 2);
    assert_eq!(
        data["read"],
        check(root, &["read", "a", "--lines", "1", "--ascii-json"], 0)
    );
    let err = check(root, &["read", "--changes"], 3);
    assert!(err["error"].is_string());
    assert!(err.get("changes").is_none());
}
