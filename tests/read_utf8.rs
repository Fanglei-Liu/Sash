//! Report the first malformed sequence in the observed bytes, per file and codec.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn workspace() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    // Resolve the temporary directory before deriving the private state path.
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    (temp, root)
}

fn run(root: &Path, args: &[&str], code: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn json(root: &Path, args: &[&str], code: i32) -> Value {
    let wire = run(root, &[args, &["--ascii-json"]].concat(), code);
    let doc: Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(doc["cli_exit"], code);
    doc
}

#[test]
fn range_checks_the_whole_file_and_keeps_codecs_independent() {
    let (_temp, root) = workspace();
    fs::write(root.join("a"), b"ok\r\n\xd6\xd0").unwrap(); // GBK 中
    let args = [
        "read",
        "--range",
        "a:1",
        "--range",
        "a:2:gbk",
        "--range",
        "a:2:utf-8",
    ];
    let doc = json(&root, &args, 2);
    assert_eq!(doc["complete"], false);
    let items = &doc["items"];
    for i in [0, 2] {
        assert_eq!(
            items[i]["issue"],
            "invalid UTF-8; specify the file encoding"
        );
        assert_eq!(items[i]["invalid_utf8_at"], 4);
        assert_eq!(items[i]["text"], "");
    }
    assert_eq!(items[1]["text"], "中");
    assert!(items[1].get("invalid_utf8_at").is_none());
}

#[test]
fn truncated_sequence_counts_bom_multibyte_text_and_crlf() {
    let (_temp, root) = workspace();
    let mut raw = "\u{feff}中\r\n".as_bytes().to_vec();
    raw.extend([0xe2, 0x82]);
    fs::write(root.join("a"), raw).unwrap();
    let doc = json(&root, &["read", "a"], 2);
    assert_eq!(doc["items"][0]["invalid_utf8_at"], 8);
    for (lang, hint) in [
        ("en", "Invalid UTF-8 at byte offset 8"),
        ("zh", "无效 UTF-8 序列的字节偏移为 8"),
    ] {
        let text = run(&root, &["read", "a", "--lang", lang], 2);
        assert!(text.contains(hint), "{text}");
        assert!(!text.contains('�'));
    }
}

#[test]
fn zero_offset_is_distinct_from_bom_nul_and_stale_errors() {
    let (_temp, root) = workspace();
    fs::write(root.join("a.txt"), "OLD").unwrap();
    let found = json(&root, &["find", "OLD", "--scope", "directory"], 0);
    let id = found["id"]
        .as_str()
        .unwrap_or_else(|| panic!("no saved search: {found}"));
    fs::write(root.join("a.txt"), [0xff]).unwrap();
    let stale = json(&root, &["read", "a.txt", "--if-unchanged", id], 2);
    assert_eq!(stale["items"][0]["issue"], "changed_since_search");
    assert!(stale["items"][0].get("invalid_utf8_at").is_none());

    fs::write(root.join("wide"), b"\xff\xfeA\0").unwrap();
    fs::write(root.join("binary"), b"ok\0").unwrap();
    let args = ["read", "a.txt", "wide", "binary", "--encoding", "utf-8"];
    let doc = json(&root, &args, 2);
    let items = &doc["items"];
    assert_eq!(items[0]["invalid_utf8_at"], 0);
    assert_eq!(items[1]["issue"], "encoding conflicts with BOM");
    assert!(items[2]["issue"].as_str().unwrap().contains("NUL U+0000"));
    for i in [1, 2] {
        assert!(items[i].get("invalid_utf8_at").is_none());
    }
}

#[test]
fn search_saves_the_original_offset_and_verification_observes_new_bytes() {
    let (_temp, root) = workspace();
    let file = root.join("sample.txt");
    fs::write(&file, b"\xef\xbb\xbfOLD\r\nnext=\xe4\xb8").unwrap();
    let args = ["find", "OLD", "--scope", "directory"];
    let saved = json(&root, &[&args[..], &["--compact"]].concat(), 2);
    let id = saved["id"].as_str().unwrap();
    assert_eq!(saved["complete"], false);
    assert_eq!(saved["files_read"], 0);
    assert_eq!(saved["total"], 0);
    assert_eq!(
        saved["issues"],
        serde_json::json!([{
            "path": "sample.txt",
            "reason": "invalid UTF-8; specify the file encoding",
            "code": "invalid_utf8",
            "invalid_utf8_at": 13
        }])
    );
    for (lang, hint) in [
        ("en", "Invalid UTF-8 at byte offset 13"),
        ("zh", "无效 UTF-8 序列的字节偏移为 13"),
    ] {
        let text = run(
            &root,
            &[&args[..], &["--no-store", "--lang", lang]].concat(),
            2,
        );
        assert!(text.contains(hint), "{text}");
    }

    fs::write(&file, b"\xff").unwrap();
    let page = json(&root, &["show", id], 2);
    assert_eq!(page["issues"], saved["issues"]);
    let now = json(&root, &["verify", id, "--expect", "absent", "--compact"], 2);
    assert_eq!(now["verdict"], "unknown");
    assert_eq!(now["issues"][0]["invalid_utf8_at"], 0);
    fs::write(&file, "clean\n").unwrap();
    let clean = json(&root, &["verify", id, "--expect", "absent"], 0);
    assert_eq!(clean["issues"], serde_json::json!([]));
}

#[test]
fn old_search_issues_do_not_invent_an_offset() {
    let wire = serde_json::json!({"path":"a", "reason":"invalid UTF-8; specify the file encoding"});
    let old: sash_agent::scope::Issue = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(old.invalid_utf8_at, None);
    assert_eq!(serde_json::to_value(old).unwrap(), wire);
}
