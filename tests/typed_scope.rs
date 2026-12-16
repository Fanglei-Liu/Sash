//! File suffixes select candidates. Literal encoding paths only choose a decoder.
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const DUAL: [u8; 2] = [0xc2, 0xa9]; // GBK 漏, UTF-8 ©

fn git(root: &Path, args: &[&str]) -> String {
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
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn repo(paths: &[&str]) -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    for path in paths {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, DUAL).unwrap();
    }
    git(&root, &["init", "-q", "--template="]);
    git(&root, &["add", "--", "."]);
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

fn id(data: &Value) -> &str {
    data["id"].as_str().expect("saved observation")
}

#[test]
fn suffix_union_keeps_encoding_paths_literal_and_segment_bounded() {
    let (_temp, root) = repo(&[
        ".env",
        "legacy/deep/app.env",
        "legacy2/app.env",
        "other/[a]=b.cfg",
        "other/a=b.cfg",
        "skip.env.bak",
        "skip.ENV",
    ]);
    let base = call(
        &root,
        &[
            "find",
            "漏",
            "--also",
            "©",
            "--suffix",
            ".env",
            "--suffix",
            ".cfg",
            "--encoding-path",
            "legacy=gbk",
            "--encoding-path",
            "other/[a]=b.cfg=gbk",
        ],
        0,
    );
    assert_eq!(base["query"]["globs"], json!(["*.env", "*.cfg"]));
    assert_eq!(base["files_read"], 5);
    assert_eq!(base["counts"], json!([2, 3]));
    let read = call(
        &root,
        &[
            "read",
            "legacy/deep/app.env",
            "legacy2/app.env",
            "other/[a]=b.cfg",
            "other/a=b.cfg",
            "--if-unchanged",
            id(&base),
        ],
        0,
    );
    for (item, text) in read["items"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["漏", "©", "漏", "©"])
    {
        assert_eq!(item["text"], text, "{item}");
    }
    assert_eq!(read["items"].as_array().unwrap().len(), 4);
}

#[test]
fn unmatched_directory_recovers_when_a_selected_file_appears() {
    let (_temp, root) = repo(&["legacy2/app.env"]);
    fs::create_dir(root.join("legacy")).unwrap();
    let gap = call(
        &root,
        &[
            "find",
            "漏",
            "--scope",
            "working",
            "--suffix",
            ".env",
            "--encoding-path",
            "legacy=gbk",
        ],
        2,
    );
    assert_eq!(gap["complete"], false);
    assert_eq!(
        gap["issues"],
        json!([{"path":"legacy","reason":"encoding_path_unmatched"}])
    );
    fs::write(root.join("legacy/other.txt"), DUAL).unwrap();
    let verify = ["verify", id(&gap), "--expect", "absent"];
    assert_eq!(call(&root, &verify, 2)["verdict"], "unknown");
    fs::write(root.join("legacy/new.env"), DUAL).unwrap();
    let found = call(&root, &verify, 1);
    assert_eq!(found["complete"], true);
    assert_eq!(found["confirmed"], 1);
    assert_eq!(found["hits"][0]["path"], "legacy/new.env");
    fs::write(root.join("legacy/new.env"), "clear").unwrap();
    assert_eq!(call(&root, &verify, 0)["verdict"], "passed");
}

#[test]
fn fixed_commit_uses_only_committed_paths_for_encoding() {
    let (_temp, root) = repo(&["legacy/app.env"]);
    git(&root, &["commit", "-qm", "fixture"]);
    let commit = git(&root, &["rev-parse", "HEAD"]);
    fs::rename(root.join("legacy"), root.join("current")).unwrap();
    let search = |rule, code| {
        call(
            &root,
            &[
                "find",
                "漏",
                "--commit",
                &commit,
                "--suffix",
                ".env",
                "--encoding-path",
                rule,
            ],
            code,
        )
    };
    let base = search("legacy=gbk", 0);
    assert_eq!(base["boundary"], "fixed_commit");
    assert_eq!(base["total"], 1);
    let fixed = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(&root)
        .env("GIT_INDEX_FILE", "unused-index")
        .args([
            "find",
            "漏",
            "--commit",
            &commit,
            "--encoding-path",
            "legacy=gbk",
            "--no-store",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(fixed.status.success(), "{fixed:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&fixed.stdout).unwrap()["total"],
        1
    );
    let checked = call(&root, &["verify", id(&base), "--expect", "present"], 0);
    assert_eq!(checked["confirmed"], 1);
    let gap = search("current=gbk", 2);
    assert_eq!(gap["issues"][0]["reason"], "encoding_path_unmatched");
    assert_eq!(gap["complete"], false);
}

#[test]
fn unmatched_decoder_never_confirms_an_auto_decoded_hit() {
    let (_temp, root) = repo(&["src/app.cfg"]);
    git(&root, &["commit", "-qm", "fixture"]);
    let commit = git(&root, &["rev-parse", "HEAD"]);
    for revision in [vec![], vec!["--commit", &commit]] {
        let mut args = vec![
            "find",
            "©",
            "--suffix",
            ".cfg",
            "--encoding-path",
            "SRC=gbk",
        ];
        args.extend(revision);
        let base = call(&root, &args, 2);
        assert_eq!(base["total"], 1);
        for expect in ["present", "absent"] {
            let v = call(&root, &["verify", id(&base), "--expect", expect], 2);
            assert_eq!(v["confirmed"], 0);
            assert_eq!(v["verdict"], "unknown");
        }
        args.extend(["--also", "漏"]);
        let pair = call(&root, &args, 2);
        let v = call(
            &root,
            &["verify", id(&pair), "--expect-all", "absent,present"],
            2,
        );
        for n in 0..2 {
            assert_eq!(v["checks"][n]["verdict"], "unknown");
            assert_eq!(v["checks"][n]["confirmed"], 0);
        }
    }
}

#[test]
fn literal_codec_is_preserved_in_plans_and_exact_verification() {
    let (_temp, root) = repo(&["配置/[1].ini"]);
    let file = root.join("配置/[1].ini");
    fs::write(&file, [b'A', 0]).unwrap();
    let plan = call(
        &root,
        &[
            "find",
            "A",
            "--also",
            "B",
            "--plan",
            "--encoding-path",
            "配置/[1].ini=utf-16le",
        ],
        0,
    );
    assert_eq!(plan["files"][0]["ranges"], json!([[0, 2]]));
    assert_eq!(plan["files"][0]["replacement_hex"], "4200");
    fs::write(file, [b'B', 0]).unwrap();
    let checked = call(
        &root,
        &[
            "verify",
            plan["baseline_id"].as_str().unwrap(),
            "--exact-replacement",
            "--same-index",
        ],
        0,
    );
    assert_eq!(checked["replacement"]["verified_replacements"], 1);
}

#[test]
fn mixed_selectors_and_overlapping_encoding_paths_are_rejected() {
    let (_temp, root) = repo(&["legacy/app.env"]);
    for options in [
        ["--suffix", ".env", "-g", "*.cfg"],
        [
            "--encoding",
            "**/*.env=gbk",
            "--encoding-path",
            "legacy=utf-8",
        ],
        [
            "--encoding-path",
            "legacy=gbk",
            "--encoding-path",
            "legacy/app.env=utf-8",
        ],
        [
            "--encoding-path",
            "legacy/app.env=gbk",
            "--encoding-path",
            "legacy=utf-8",
        ],
        [
            "--encoding-path",
            "legacy=gbk",
            "--encoding-path",
            "legacy=utf-8",
        ],
    ] {
        let rejected = call(&root, &[&["find", "漏"][..], &options].concat(), 3);
        assert!(rejected["error"].is_string(), "{options:?}: {rejected}");
        assert!(rejected["id"].is_null());
    }
}

#[test]
fn invalid_or_excess_filters_fail_before_search() {
    let (_temp, root) = repo(&["app.env"]);
    for suffix in [
        "env",
        ".",
        "..",
        ".*",
        ".a?",
        ".[ab]",
        ".{env,cfg}",
        ".a/b",
        r".a\b",
        ". a",
        ".ini.",
    ] {
        let rejected = call(&root, &["find", "a", "--suffix", suffix], 3);
        assert_eq!(rejected["error"], "invalid_suffix", "{suffix}");
    }
    for rule in [
        "=gbk",
        ".=gbk",
        "../app.env=gbk",
        "/app.env=gbk",
        "C:/dir=gbk",
        "*.env=gbk",
        "app.env=",
    ] {
        let rejected = call(&root, &["find", "a", "--encoding-path", rule], 3);
        assert_eq!(rejected["error"], "invalid_encoding_path", "{rule}");
    }
    for pair in [["--suffix", ".env"], ["--encoding-path", "app.env=gbk"]] {
        let args = [&["find", "a"][..], &pair.repeat(65)].concat();
        assert_eq!(call(&root, &args, 3)["error"], "query_out_of_bounds");
    }
}

#[test]
fn path_filter_contains_suffix_and_codec_rules() {
    let (_temp, root) = repo(&["lib/a.d.ts", "lib/a.ts", "else/b.d.ts"]);
    let base = call(
        &root,
        &[
            "find",
            "漏",
            "--path",
            "lib",
            "--suffix",
            ".d.ts",
            "--encoding-path",
            "./lib/./=gbk",
        ],
        0,
    );
    assert_eq!(base["files_read"], 1);
    assert_eq!(base["query"]["encoding_paths"], json!(["lib=gbk"]));
    assert_eq!(base["hits"][0]["path"], "lib/a.d.ts");
    let gap = call(
        &root,
        &[
            "find",
            "漏",
            "--path",
            "lib",
            "--suffix",
            ".d.ts",
            "--encoding-path",
            "else=gbk",
        ],
        2,
    );
    assert_eq!(gap["files_read"], 1);
    assert_eq!(gap["hint_code"], "encoding_path_unmatched");
    assert_eq!(call(&root, &["verify", id(&gap)], 2)["verdict"], "unknown");
}
