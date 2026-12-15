//! Exercise the CLI boundary with bytes a native PowerShell pipe can deliver.
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const BOM: &[u8] = b"\xef\xbb\xbf";

fn find(root: &Path, args: &[&str], payload: &[u8], code: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.with_file_name("state"))
        .args(["find", "--scope", "directory", "--ascii-json"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(payload).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stdout.is_ascii());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn fixture() -> (tempfile::TempDir, std::path::PathBuf) {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    (base, root)
}

#[test]
fn quoted_terms_select_the_right_file_even_when_counts_agree() {
    let (_base, root) = fixture();
    let terms = [r#""旧\"字段""#, r#""新\"字段""#];
    fs::write(
        root.join("keys.json"),
        format!("  {} {}", terms[0], terms[1]),
    )
    .unwrap();
    fs::write(root.join("notes.txt"), "旧\"字段 新\"字段").unwrap();
    let bytes = serde_json::to_vec(&terms).unwrap();
    let data = find(
        &root,
        &["--terms-stdin"],
        &[BOM, BOM, &bytes, b"\r\n"].concat(),
        0,
    );
    assert_eq!(data["query"]["query"], terms[0]);
    assert_eq!(data["query"]["also"], json!([terms[1]]));
    assert_eq!(data["counts"], json!([1, 1]));
    assert_eq!(data["hits"][0]["path"], "keys.json");
    assert_eq!(data["hits"][0]["column"], 3);
    let ordinary = find(&root, &["旧\"字段", "--also", "新\"字段"], b"", 0);
    assert_eq!(ordinary["counts"], data["counts"]);
    assert_eq!(ordinary["hits"][0]["path"], "notes.txt");
}

#[test]
fn terms_are_data_and_require_one_source() {
    let (_base, root) = fixture();
    fs::write(root.join("app.txt"), "--regex --help").unwrap();
    let pipe = [BOM, br#"["--regex","--help"]"#].concat();
    let data = find(&root, &["--terms-stdin"], &pipe, 0);
    assert_eq!(data["counts"], json!([1, 1]));
    assert_eq!(data["query"]["regex"], false);
    for flags in [
        &["OLD"][..],
        &["--also", "NEW"],
        &["--regex"],
        &["--simultaneous"],
        &["--pair", "A", "B"],
    ] {
        let stdin = &["--terms-stdin"][..];
        for args in [[stdin, flags].concat(), [flags, stdin].concat()] {
            let result = find(&root, &args, &pipe, 3);
            let message = result["error"].as_str().unwrap();
            assert!(
                message.contains("--terms-stdin") && message.contains("cannot be used with"),
                "{message}"
            );
        }
    }
}

#[test]
fn bad_input_is_rejected_before_search_without_echoing_pipe_contents() {
    let (_base, root) = fixture();
    let check = |raw: &[u8]| {
        let data = find(&root, &["--terms-stdin"], raw, 3);
        assert!(data["error"].is_string());
        assert!(!data.to_string().contains("private"));
        assert!(data.get("counts").is_none());
    };
    for bad in [
        r#"["private"]"#,
        r#"["private",2]"#,
        r#"["private","private"]"#,
        r#"["private",""]"#,
        r#"["private","a\nb"]"#,
        r#"["private","a\u0000b"]"#,
        r#"["private","value"] {}"#,
        r#"["private","value","--scope"]"#,
    ] {
        check(&[BOM, bad.as_bytes()].concat());
    }
    check(&[BOM, b"\xff"].concat());
    check(&vec![b' '; 1024 * 1024 + 1]);
    if cfg!(windows) {
        check(br#"["private","value"]"#);
    }
}
