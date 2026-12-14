//! A protected line changes the expected bytes, never the search scope.
use serde_json::{json, Value};
use std::{env, fs, path::Path, process::Command};

fn invoke(root: &Path, args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|e| panic!("{args:?}: {e}: {output:?}"));
    assert_eq!(data["cli_exit"], output.status.code().unwrap(), "{args:?}");
    data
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
    let absent = call(&["verify", id, "--pattern", "0", "--expect", "absent"]);
    assert_eq!(absent["verdict"], "failed", "{absent}");
    assert_eq!(absent["confirmed"], 2);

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
    }
    write("Cargo.lock", &expected);
    git(&root, &["add", "--", "Cargo.toml"]);
    let staged = verify();
    assert_eq!(staged["cli_exit"], 1, "{staged}");
    assert_eq!(staged["replacement"]["verdict"], "passed");
    assert_eq!(staged["index_entries"]["verdict"], "failed");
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
    assert_eq!(verify()["verdict"], "passed");
    fs::write(root.join("a"), "OLD OLD\n").unwrap();
    assert_eq!(verify()["verdict"], "failed");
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
