//! A review may discover the files to read without narrowing the saved search.
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn repo() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    let mut git = Command::new("git");
    for (key, _) in env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("GIT_") {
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
        .args(["init", "-q", "--template="])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    (dir, root)
}

fn cli(root: &Path) -> Command {
    // Ignore personal Git exclusions when discovering untracked fixtures.
    let home = root.parent().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sash"));
    cmd.current_dir(root)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("SASH_STATE_DIR", home.join("state"));
    cmd
}

fn call(root: &Path, args: &[&str], code: i32) -> Value {
    let out = cli(root).args(args).arg("--ascii-json").output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    assert!(out.stderr.is_empty() && out.stdout.is_ascii());
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["cli_exit"], code);
    data
}

fn review(root: &Path, extra: &[&str], code: i32) -> Value {
    let mut args = vec!["find", "OLD", "--also", "NEW"];
    args.extend(["--scope", "working", "--review", "--read-matches"]);
    args.extend_from_slice(extra);
    call(root, &args, code)
}

#[test]
fn read_every_source_once_including_a_kept_file_and_guard_the_continuation() {
    let (_dir, root) = repo();
    fs::write(root.join("a.cfg"), "live\nOLD OLD\n").unwrap();
    let wide = "\u{feff}蓝\r\n# OLD\n";
    let raw: Vec<_> = wide.encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs::write(root.join("b.cfg"), raw).unwrap();
    fs::write(root.join("c.cfg"), "NEW\nprivate").unwrap();
    fs::write(root.join("d.txt"), "OLD\nprivate").unwrap();
    let mut flags = vec!["--brief", "--suffix", ".cfg", "--changes", "--lines=1"];
    flags.extend(["--preview-keep-prefix", "#"]);
    let doc = review(&root, &flags, 0);
    let proposal = &doc["proposal"];
    let id = proposal["id"].as_str().unwrap();
    assert_eq!(doc["kind"], "review_checks");
    assert_eq!(proposal["kind"], "brief_review");
    assert_eq!(doc["changes"]["cli_exit"], 0);
    assert_eq!(proposal["counts"], json!([3, 1]));
    assert_eq!(proposal["preview"]["write"], json!(["a.cfg"]));
    assert_eq!(proposal["preview"]["keep_lines"], json!(["b.cfg:2"]));
    let read = |flag, n, code| {
        let args = ["read", "a.cfg", "b.cfg", "--if-unchanged", id, flag, n];
        call(&root, &args, code)
    };
    let expected = read("--lines", "1", 0);
    assert_eq!(doc["read"], expected);
    assert_eq!(expected["items"][1]["text"], "蓝\r\n");
    assert_eq!(expected["items"][1]["next_line"], 2);
    // A narrower read must not narrow the saved search or its hash guard.
    let other = ["read", "c.cfg", "--if-unchanged", id];
    assert_eq!(call(&root, &other, 0)["items"][0]["text"], "NEW\nprivate");
    fs::write(root.join("c.cfg"), "NEW\nchanged").unwrap();
    assert_eq!(
        call(&root, &other, 2)["items"][0]["issue"],
        "changed_since_search"
    );
    fs::write(root.join("a.cfg"), "test\nOLD OLD\n").unwrap();
    let tail = read("--start", "2", 2);
    assert_eq!(tail["items"][0]["issue"], "changed_since_search");
    assert_eq!(tail["items"][0]["text"], "");
    assert_eq!(tail["items"][1]["text"], "# OLD\n");
}

#[test]
fn numbered_pair_pages_use_full_paths_and_only_original_sources() {
    let (_dir, root) = repo();
    fs::create_dir(root.join("cfg")).unwrap();
    fs::write(root.join("cfg/a"), "A\n".to_owned() + &"x".repeat(5000)).unwrap();
    fs::write(root.join("cfg/b"), "B\nextra").unwrap();
    fs::write(root.join("cfg/c"), "C\nprivate").unwrap();
    let mut args = vec!["find", "--pair", "A", "B", "--pair", "B", "C"];
    args.extend(["--scope", "working", "--path", "cfg", "--review"]);
    args.extend([
        "--numbered",
        "--file-table",
        "--read-matches",
        "--page-bytes=4096",
    ]);
    let doc = call(&root, &args, 0);
    assert_eq!(doc["proposal"]["kind"], "numbered_pair_table");
    assert_eq!(doc["proposal"]["review"]["path_prefix"], "cfg/");
    let items = doc["read"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for (item, path) in items.iter().zip(["cfg/a", "cfg/b"]) {
        assert_eq!(item["path"], path);
        assert_eq!(item["next_line"], 2);
    }
}

#[test]
fn zero_sixteen_and_seventeen_matching_files_never_silently_sample() {
    let (_dir, root) = repo();
    fs::write(root.join("other"), "NEW\nprivate").unwrap();
    let empty = review(&root, &[], 0);
    assert_eq!(empty["complete"], true);
    assert_eq!(empty["proposal"]["baseline"]["exact_ready"], false);
    assert!(empty["proposal"]["id"].is_string());
    assert_eq!(empty["read"]["items"], json!([]));
    assert_eq!(empty["read"]["complete"], true);
    assert_eq!(empty["read"]["baseline_id"], empty["proposal"]["id"]);
    for i in 0..16 {
        fs::write(root.join(i.to_string()), "OLD\nprivate").unwrap();
    }
    let full = review(&root, &[], 0);
    assert_eq!(full["read"]["items"].as_array().unwrap().len(), 16);
    fs::write(root.join("last"), "OLD\nprivate").unwrap();
    let refused = review(&root, &[], 2);
    let proposal = &refused["proposal"];
    assert_eq!(proposal["review"]["files"].as_array().unwrap().len(), 17);
    assert_eq!(proposal["cli_exit"], 0);
    assert!(proposal["id"].is_string());
    assert_eq!(refused["complete"], false);
    let read = &refused["read"];
    assert_eq!(read["reason"], "too_many_matching_files");
    assert_eq!(read["complete"], false);
    assert_eq!(read["cli_exit"], 2);
    assert_eq!(read["baseline_id"], proposal["id"]);
    assert!(read["hint"].is_string());
    assert!(!refused.to_string().contains("private"));
}

#[test]
fn invalid_flags_do_not_save_and_failed_review_skips_the_read() {
    let (dir, root) = repo();
    let args = ["find", "OLD", "--also", "NEW", "--read-matches"];
    // A missing --review must still produce a structured usage error, even
    // when the caller did not ask for a specific JSON encoding.
    let out = cli(&root).args(args).output().unwrap();
    assert_eq!(out.status.code(), Some(3));
    let usage: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(usage["cli_exit"], 3);
    assert!(usage["error"].as_str().unwrap().contains("--review"));
    for option in ["--plan", "--compact", "--no-store"] {
        let mut invalid = args.to_vec();
        invalid.push(option);
        assert!(call(&root, &invalid, 3)["error"].is_string());
    }
    for extra in [
        &["--path", "a", "--read-paths"][..],
        &["--lines=1", "--page-bytes=512"],
    ] {
        assert!(review(&root, extra, 3)["error"].is_string());
    }
    assert!(!dir.path().join("state").exists());
    fs::write(root.join("a"), "OLD\nprivate").unwrap();
    fs::write(root.join("broken"), [0xff]).unwrap();
    let failed = review(&root, &["--changes"], 2);
    assert_eq!(failed["reason"], "review_incomplete_search");
    assert!(failed.get("read").is_none() && failed.get("changes").is_none());
    assert!(!failed.to_string().contains("private"));
}
