//! Compact output is a presentation choice for one request.
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn call(root: &Path, args: &[&str], expected: i32) -> Value {
    // A macOS temporary path can begin at a symlink such as /var.
    // Pass the actual parent while leaving the final state path untouched.
    let parent = root.parent().unwrap().canonicalize().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sash"))
        .args(args)
        .current_dir(root)
        .env("SASH_STATE_DIR", parent.join("state"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(expected), "{output:?}");
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data["cli_exit"], expected);
    data
}

#[test]
fn compact_is_json_and_never_changes_a_saved_result() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    fs::create_dir(&root).unwrap();
    let file = root.join("设置.txt");
    fs::write(&file, "a\nOLD\nb\nOLD").unwrap();
    let result = call(
        &root,
        &[
            "find",
            "OLD",
            "--also",
            "NEW",
            "--scope",
            "directory",
            "--compact",
            "--limit",
            "1",
            "--context",
            "1",
        ],
        0,
    );
    assert_eq!(result["compact"], true);
    let id = result["id"].as_str().unwrap();
    let hit = &result["hits"][0];
    assert_eq!(hit["before"], json!(["a"]));
    assert_eq!(hit["after"], json!(["b"]));
    assert_eq!(hit["text"], "OLD");
    assert!(hit.get("sha256").is_none());
    let full = call(&root, &["show", id, "--json"], 0);
    assert!(full.get("compact").is_none());
    assert!(full["hits"][0]["sha256"].is_string());
    assert_eq!(full["hits"][0]["byte_start"], 2);

    fs::write(&file, "a\nNEW\nb\nNEW").unwrap();
    let check = call(
        &root,
        &["verify", id, "--exact-replacement", "--compact"],
        0,
    );
    assert_eq!(check["hits"], json!([]));
    assert_eq!(check["omitted_hits"], 1);
    assert_eq!(check["has_more"], true);
    assert_eq!(check["replacement"]["verified_replacements"], 2);
    let after = check["id"].as_str().unwrap();
    for page in ["1", "2"] {
        let saved = call(&root, &["show", after, "--page", page, "--json"], 0);
        assert_eq!(saved["hits"][0]["text"], "NEW");
        assert!(saved["hits"][0]["sha256"].is_string());
    }
    let full = call(&root, &["verify", id, "--exact-replacement", "--json"], 0);
    assert!(full.get("compact").is_none());
    assert!(full["hits"][0]["sha256"].is_string());
    assert!(call(&root, &["verify", id, "--bad", "--compact"], 3)["error"].is_string());
}

#[test]
fn keep_evidence_for_gaps_failures_and_unsaved_replies() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("source"), "OLD").unwrap();
    let find = ["find", "OLD", "--scope", "directory", "--compact"];
    let base = call(&root, &find, 0);
    let id = base["id"].as_str().unwrap();
    let present = ["verify", id, "--compact", "--expect", "present"];
    let no_store = call(&root, &[&present[..], &["--no-store"]].concat(), 0);
    let failed = call(&root, &["verify", id, "--compact"], 1);
    fs::write(root.join("invalid"), [0xff]).unwrap();
    let partial = call(&root, &find, 2);
    let found = call(&root, &present, 0);
    assert_eq!(found["complete"], false);
    assert_eq!(found["verdict"], "passed");
    for reply in [no_store, failed, partial, found] {
        assert_eq!(reply["compact"], false);
        assert!(reply["hits"][0]["sha256"].is_string());
        assert!(reply.get("omitted_hits").is_none());
    }
    let other = dir.path().join("other");
    let workspace = other.join("repo");
    fs::create_dir_all(&workspace).unwrap();
    fs::write(workspace.join("source"), "OLD").unwrap();
    fs::write(other.join("state"), "blocked").unwrap();
    let unsaved = call(&workspace, &find, 0);
    assert!(unsaved["storage_error"].is_string());
    assert_eq!(unsaved["compact"], false);
    assert!(unsaved["hits"][0]["sha256"].is_string());
}
