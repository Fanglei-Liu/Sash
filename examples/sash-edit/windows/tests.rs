use super::*;
use clap::CommandFactory;
use std::fs;

const REQUEST: &[&str] = &[
    "sash-edit",
    "R123456789012345678901234",
    "--old",
    "A",
    "--new",
    "B",
    "--scope",
    "tracked",
    "--expect",
    "2",
    "--receipt",
    "--write",
    "a",
    "b",
];

#[test]
fn require_one_explicit_selection() {
    Args::command().debug_assert();
    let mut args = Args::try_parse_from(REQUEST).unwrap();
    validate(&args).unwrap();
    for flag in ["--receipt", "--write"] {
        let without = REQUEST.iter().copied().filter(|&s| s != flag);
        assert!(Args::try_parse_from(without).is_err());
    }
    assert!(Args::try_parse_from(REQUEST.iter().copied().chain(["--write", "c"])).is_err());
    args.write[0] = "b".to_owned();
    assert!(validate(&args).is_err());
    for name in [
        "../b",
        "/b",
        "a//b",
        ".Git/config",
        "x:y",
        "con.in",
        "a./b",
        "src/Lpt³.txt",
        "a\u{202e}b",
    ] {
        args.write[0] = name.to_string();
        assert_eq!(validate(&args), Err("invalid_path"), "{name}");
    }
    args.write[0] = "a".to_owned();
    args.new = "B\u{7}".to_owned();
    assert!(validate(&args).is_err());
}

#[test]
fn ascii_wire_keeps_paths_and_escapes() {
    let doc = json!({"path":"🚢/票.txt","escape":"\\u8d39"});
    let encoded = ascii(&doc);
    assert!(encoded.is_ascii());
    assert_eq!(serde_json::from_str::<Value>(&encoded).unwrap(), doc);
}

fn target(path: &str) -> Value {
    json!({"path":path,"encoding":"utf-8","ranges":[[0,1]],"replacement_hex":"42",
        "before_sha256":search::hash(b"A"),"after_sha256":search::hash(b"B")})
}

#[test]
fn reject_inconsistent_bytes_before_writing() {
    let mut doc = target("test");
    let project = |data: Value, bytes: &[u8]| {
        let item: image::Target = serde_json::from_value(data).unwrap();
        item.project(bytes, "A", "B")
    };
    assert_eq!(project(doc.clone(), b"A").unwrap(), b"B");
    assert_eq!(project(doc.clone(), b"X"), Err("old_literal_mismatch"));
    assert_eq!(project(doc.clone(), b"AA"), Err("projection_mismatch"));
    doc["ranges"] = json!([[0, 1], [0, 1]]);
    assert_eq!(project(doc.clone(), b"A"), Err("invalid_range"));
    doc["ranges"] = json!([[1, 2]]);
    doc["encoding"] = json!("gbk");
    // The second byte of this character looks like ASCII A.
    assert_eq!(project(doc.clone(), b"\x81A"), Err("invalid_gbk"));
    doc["encoding"] = json!("utf-16le");
    doc["replacement_hex"] = json!("4200");
    assert_eq!(project(doc, b"\xffA\0"), Err("invalid_encoding"));
}

#[test]
fn report_partial_write_on_sync_failure() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for name in ["a", "b"] {
        fs::write(root.join(name), b"A").unwrap();
    }
    let args = Args::try_parse_from(REQUEST).unwrap();
    let plan: Plan = serde_json::from_value(json!({
        "files":[target("a"),target("b")],"files_checked":2,"protected_occurrences":0,
        "planned_replacements":2,"counts":[2,0]
    }))
    .unwrap();
    let mut calls = 0;
    let mut report = json!({});
    let mut written = Vec::new();
    let result = apply(&root, &args, &plan, &mut report, &mut written, |file| {
        calls += 1;
        if calls == 1 {
            file.sync_all()
        } else {
            Err(std::io::Error::other("test failure"))
        }
    });
    assert_eq!(result, Err("sync_failed"));
    assert_eq!(calls, 2);
    assert_eq!(written, ["a"]);
    assert_eq!(report["phase"], "write");
    assert_eq!(report["partial_path"], "b");
    assert_eq!(fs::read(root.join("b")).unwrap(), b"B");
}
