//! A protected line changes the expected bytes, never the search scope.
use serde_json::{json, Value};
use std::{env, fs, path::Path, process::Command};

fn invoke(root: &Path, args: &[&str]) -> Value {
    invoke_example(root, args.iter().copied().chain(["--json"]))
}

fn invoke_example<'a>(root: &Path, args: impl IntoIterator<Item = &'a str>) -> Value {
    let args: Vec<_> = args.into_iter().collect();
    let output = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(&args)
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|e| panic!("{args:?}: {e}: {output:?}"));
    assert_eq!(data["cli_exit"], output.status.code().unwrap(), "{args:?}");
    data
}

#[test]
fn cli_guide_reuses_the_first_review_for_exceptions_beyond_page_one() {
    for guide in [
        include_str!("../docs/agent-cli.txt"),
        include_str!("../docs/agent-cli.zh-CN.txt"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap().join("work");
        fs::create_dir(&root).unwrap();
        let settings = root.join("app.cfg");
        let notes = root.join("notes.txt");
        let active = "flag=OLD\n".repeat(11);
        fs::write(&settings, format!("{active}[legacy]\nflag=OLD\n")).unwrap();
        fs::write(&notes, "prior=OLD\n").unwrap();
        git(&root, &["init", "-q", "--template="]);
        git(&root, &["add", "--", "app.cfg", "notes.txt"]);
        fs::write(&notes, "prior=OLD\nlocal notes\n").unwrap();

        // Run the actual examples without a shell or an implicit --json flag.
        let sample = |prefix: &str| guide.split('`').find(|s| s.starts_with(prefix)).unwrap();
        let run = |cmd: &str| {
            invoke_example(
                &root,
                cmd.strip_prefix("sash ").unwrap().split_ascii_whitespace(),
            )
        };
        let first = run(sample("sash find "));
        assert_eq!(first["kind"], "brief_review", "{first}");
        assert_eq!(first["counts"], json!([13, 0]));
        assert_eq!(first["baseline"]["keep_on_verify"], true);
        let files = &first["review"]["files"];
        assert_eq!(files[0]["nearby"], json!([[12, "[legacy]"]]));
        assert_eq!(files[0]["rows"][11], json!([13, [6], "flag=OLD"]));
        assert_eq!(files[1]["rows"][0], json!([1, [7], "prior=OLD"]));
        let id = first["id"].as_str().unwrap();
        let verify = sample("sash verify ").replace(" ID ", &format!(" {id} "));
        let keep = |path: &str| sample("--keep-line ").replace("PATH:LINE", path);
        let approved = format!("{verify} {} {}", keep("app.cfg:13"), keep("notes.txt:1"));

        fs::write(
            &settings,
            format!("{}[legacy]\nflag=OLD\n", active.replace("OLD", "NEW")),
        )
        .unwrap();
        let result = run(&approved);
        assert_eq!(result["cli_exit"], 0, "{result}");
        assert_eq!(result["baseline_id"], id);
        assert_eq!(result["replacement"]["verified_replacements"], 11);
        assert_eq!(result["index_entries"]["verdict"], "passed");
        assert_eq!(result["receipt"]["changed"], json!(["app.cfg"]));
        assert_eq!(
            result["receipt"]["remaining"],
            json!([
                {"path":"app.cfg","positions":[[13,6]]},
                {"path":"notes.txt","positions":[[1,7]]}
            ])
        );

        // Neither a missing exception nor later staging can pass on the same ID.
        let missing = run(&format!("{verify} {}", keep("app.cfg:13")));
        assert_eq!(missing["replacement"]["verdict"], "failed");
        git(&root, &["add", "--", "notes.txt"]);
        let staged = run(&approved);
        assert_eq!(staged["cli_exit"], 1, "{staged}");
        assert_eq!(staged["replacement"]["verdict"], "passed");
        assert_eq!(staged["index_entries"]["verdict"], "failed");
    }
}

fn git(root: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            command.env_remove(key);
        }
    }
    let output = command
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

#[test]
fn release_edit_preserves_two_dependency_versions_and_the_index() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir_all(root.join("docs")).unwrap();
    let old = "0.11.1";
    let new = "0.12.0";
    let package = format!("name = \"sash-agent\"\nversion = \"{old}\"\n");
    let lock = format!(
        "[[package]]\n{package}\n[[package]]\nname = \"strsim\"\nversion = \"{old}\"\n\
         \n[[package]]\nname = \"wasi\"\nversion = \"{old}+wasi-snapshot-preview1\"\n"
    );
    let docs = format!("sash-{old}.zip\nSash-{old}\nSash-{old}\n");
    let write = |path: &str, content: &str| fs::write(root.join(path), content).unwrap();
    write("Cargo.toml", &package);
    write("Cargo.lock", &lock);
    write("docs/install.md", &docs);
    git(&root, &["init", "-q", "--template="]);
    git(
        &root,
        &["add", "--", "Cargo.toml", "Cargo.lock", "docs/install.md"],
    );
    let call = |args: &[&str]| invoke(&root, args);
    let first = call(&[
        "find",
        old,
        "--also",
        new,
        "--keep-line",
        "Cargo.lock:7",
        "--keep-line",
        "Cargo.lock:11",
        "--compact",
        "--limit",
        "1",
    ]);
    assert_eq!(first["cli_exit"], 0, "{first}");
    assert_eq!(first["counts"], json!([7, 0]));
    assert_eq!(first["baseline"]["exact_ready"], true);
    assert_eq!(first["baseline"]["index_ready"], true);
    assert_eq!(first["baseline"]["planned_replacements"], 5);
    let id = first["id"].as_str().unwrap();
    let verify = || {
        call(&[
            "verify",
            id,
            "--exact-replacement",
            "--same-index",
            "--compact",
        ])
    };

    write("Cargo.toml", &package.replace(old, new));
    write("docs/install.md", &docs.replace(old, new));
    let expected = lock.replacen(old, new, 1);
    write("Cargo.lock", &expected);
    let checked = verify();
    assert_eq!(checked["cli_exit"], 0, "{checked}");
    assert_eq!(checked["counts"], json!([2, 5]));
    assert_eq!(checked["index_entries"]["verdict"], "passed");
    let exact = &checked["replacement"];
    assert_eq!(exact["original_occurrences"], 7);
    assert_eq!(exact["planned_replacements"], 5);
    assert_eq!(exact["verified_replacements"], 5);
    assert_eq!(exact["checked_files"], 3);
    assert_eq!(checked["hits"], json!([]));
    // The first page was limited to one hit. Both retained OLD locations
    // must still be visible, without mistaking any NEW hit for an OLD one.
    assert_eq!(
        checked["edit_summary"],
        json!({
            "changed_path_count": 3,
            "changed_paths": ["Cargo.lock", "Cargo.toml", "docs/install.md"],
            "changed_paths_truncated": false,
            "protected_occurrences": 2,
            "old_count": 2,
            "old_locations": [
                {"path": "Cargo.lock", "line": 7, "column": 12},
                {"path": "Cargo.lock", "line": 11, "column": 12}
            ],
            "old_locations_truncated": false
        })
    );
    let absent = call(&["verify", id, "--pattern", "0", "--expect", "absent"]);
    assert_eq!(absent["verdict"], "failed", "{absent}");
    assert_eq!(absent["confirmed"], 2);
    assert!(absent.get("edit_summary").is_none());

    // Identical totals cannot justify edits at the wrong locations.
    for wrong in [
        lock.replace(old, new),
        expected.replace("strsim", "other"),
        expected.replace("sash-agent", "other"),
        lock.replace(&format!("{old}+wasi"), &format!("{new}+wasi")),
    ] {
        write("Cargo.lock", &wrong);
        let failed = verify();
        assert_eq!(failed["cli_exit"], 1, "{failed}");
        assert_eq!(failed["replacement"]["mismatches"][0]["path"], "Cargo.lock");
        assert!(failed.get("edit_summary").is_none());
    }
    write("Cargo.lock", &expected);
    git(&root, &["add", "--", "Cargo.toml"]);
    let staged = verify();
    assert_eq!(staged["cli_exit"], 1, "{staged}");
    assert_eq!(staged["replacement"]["verdict"], "passed");
    assert_eq!(staged["index_entries"]["verdict"], "failed");
    assert_eq!(staged["edit_summary"], checked["edit_summary"]);
}

#[test]
fn an_entirely_protected_file_still_requires_matching_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a"), "OLD OLD\r\n").unwrap();
    fs::write(root.join("b"), "OLD").unwrap();
    let plan = invoke(
        &root,
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "--keep-line",
            "a:1",
            "--hit-pattern",
            "1",
        ],
    );
    assert_eq!(plan["counts"], json!([3, 0]));
    assert_eq!(plan["retained"], 0);
    assert_eq!(plan["baseline"]["planned_replacements"], 1);
    let verify = || {
        invoke(
            &root,
            &[
                "verify",
                plan["id"].as_str().unwrap(),
                "--exact-replacement",
                "--no-store",
            ],
        )
    };
    fs::write(root.join("b"), "NEW").unwrap();
    let result = verify();
    assert_eq!(result["verdict"], "passed");
    assert_eq!(
        result["edit_summary"],
        json!({
            "changed_path_count": 1,
            "changed_paths": ["b"],
            "changed_paths_truncated": false,
            "protected_occurrences": 2,
            "old_count": 2,
            "old_locations": [],
            "old_locations_truncated": true
        })
    );
    fs::write(root.join("a"), "OLD OLD\n").unwrap();
    assert_eq!(verify()["verdict"], "failed");
}

#[test]
fn a_new_match_across_a_replacement_boundary_is_not_a_protected_occurrence() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    let file = root.join("配置.txt");
    fs::write(&file, "🙂 abb\r\nab\r\n").unwrap();
    let plan = invoke(
        &root,
        &[
            "find",
            "ab",
            "--also",
            "a",
            "--scope",
            "directory",
            "--keep-line",
            "配置.txt:2",
            "--hit-pattern",
            "0",
        ],
    );
    fs::write(file, "🙂 ab\r\nab\r\n").unwrap();
    let checked = invoke(
        &root,
        &[
            "verify",
            plan["id"].as_str().unwrap(),
            "--exact-replacement",
            "--compact",
            "--ascii-json",
        ],
    );
    assert_eq!(checked["cli_exit"], 0, "{checked}");
    assert_eq!(checked["replacement"]["verified_replacements"], 1);
    let summary = &checked["edit_summary"];
    assert_eq!(summary["protected_occurrences"], 1);
    assert_eq!(summary["old_count"], 2);
    assert_eq!(summary["old_locations_truncated"], false);
    assert_eq!(
        summary["old_locations"],
        json!([
            {"path": "配置.txt", "line": 1, "column": 3},
            {"path": "配置.txt", "line": 2, "column": 1}
        ])
    );
}

#[test]
fn edit_lists_are_bounded_by_items_and_utf8_bytes_without_losing_counts() {
    for suffix in [String::new(), "界".repeat(73)] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap().join("work");
        fs::create_dir(&root).unwrap();
        let names: Vec<_> = (0..21).map(|n| format!("{n:02}{suffix}")).collect();
        for name in names.iter().rev() {
            fs::write(root.join(name), "OLD").unwrap();
        }
        let plan = invoke(
            &root,
            &["find", "OLD", "--also", "OLD_NEW", "--scope", "directory"],
        );
        for name in &names {
            fs::write(root.join(name), "OLD_NEW").unwrap();
        }
        let checked = invoke(
            &root,
            &[
                "verify",
                plan["id"].as_str().unwrap(),
                "--exact-replacement",
                "--compact",
            ],
        );
        assert_eq!(checked["cli_exit"], 0, "{checked}");
        let summary = &checked["edit_summary"];
        assert_eq!(summary["changed_path_count"], 21);
        assert_eq!(summary["old_count"], 21);
        assert_eq!(summary["protected_occurrences"], 0);
        assert_eq!(summary["changed_paths_truncated"], true);
        assert_eq!(summary["old_locations_truncated"], true);
        for key in ["changed_paths", "old_locations"] {
            let rows = summary[key].as_array().unwrap();
            assert!(serde_json::to_vec(rows).unwrap().len() <= 4096);
            if suffix.is_empty() {
                assert_eq!(rows.len(), 20);
            } else {
                assert!((1..20).contains(&rows.len()));
            }
            for (row, name) in rows.iter().zip(&names) {
                if key == "changed_paths" {
                    assert_eq!(row.as_str(), Some(name.as_str()));
                } else {
                    assert_eq!(row, &json!({"path": name, "line": 1, "column": 1}));
                }
            }
        }
    }
}

#[test]
fn invalid_or_empty_plans_never_authorize_a_full_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    let file = root.join("app");
    let reject = |flags: &[&str]| {
        let mut args = vec!["find", "OLD", "--scope", "directory"];
        args.extend_from_slice(flags);
        let first = invoke(&root, &args);
        if first["cli_exit"] == 3 {
            assert!(first["error"].is_string(), "{first}");
            return;
        }
        assert_eq!(first["baseline"]["exact_ready"], false, "{first}");
        let id = first["id"].as_str().unwrap();
        let before = fs::read_to_string(&file).unwrap();
        for text in [before.clone(), before.replace("OLD", "NEW")] {
            fs::write(&file, text).unwrap();
            let result = invoke(&root, &["verify", id, "--exact-replacement"]);
            assert_ne!(result["cli_exit"], 0, "{args:?}: {result}");
            assert!(result.get("edit_summary").is_none());
        }
        fs::write(&file, before).unwrap();
    };
    fs::write(&file, "OLD OLD\nunrelated\nOLD").unwrap();
    for bad in ["app", "app:0", "app:2", "app:4", "missing:1", "../app:1"] {
        reject(&["--also", "NEW", "--keep-line", bad]);
    }
    for flags in [
        &["--keep-line", "app:1"][..],
        &["--also", "OLD", "--keep-line", "app:1"],
        &["--also", "NEW", "--regex", "--keep-line", "app:1"],
        &[
            "--also",
            "NEW",
            "--keep-line",
            "app:1",
            "--keep-line",
            "app:1",
        ],
        &[
            "--also",
            "NEW",
            "--keep-line",
            "app:1",
            "--keep-line",
            "app:3",
        ],
    ] {
        reject(flags);
    }

    fs::write(&file, "OLD\n".repeat(130)).unwrap();
    let lines: Vec<_> = (1..=129).map(|n| format!("app:{n}")).collect();
    let mut flags = vec!["--also", "NEW"];
    for line in &lines {
        flags.extend(["--keep-line", line.as_str()]);
    }
    reject(&flags);
}
