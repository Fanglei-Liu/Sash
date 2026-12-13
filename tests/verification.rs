use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn call(root: &Path, args: &[&str], code: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn changed_page_is_frozen_and_shrinking_scope_is_inconclusive() {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().canonicalize().unwrap().join("tree");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a"), "old\nold\n").unwrap();
    fs::write(root.join("b"), "stable").unwrap();
    let first = call(
        &root,
        &["find", "old", "--scope", "directory", "--limit", "1"],
        0,
    );
    let id = first["id"].as_str().unwrap();
    fs::write(root.join("a"), "new\nnew\n").unwrap();
    let page = call(&root, &["show", id, "--page", "2"], 0);
    assert_eq!(page["hits"][0]["text"], "old");
    assert_eq!(page["stale_paths"][0], "a");
    let verified = call(&root, &["verify", id], 0);
    assert_eq!(verified["delta"]["removed"], 2);
    fs::remove_file(root.join("a")).unwrap();
    let lost = call(&root, &["verify", id], 2);
    assert_eq!(lost["issues"][0]["reason"], "scope_shrank");
    assert_eq!(lost["delta"]["removed"], 0);
    fs::write(root.join("c"), "old").unwrap();
    let present = call(&root, &["verify", id, "--expect", "present"], 0);
    assert_eq!(present["verdict"], "passed");
    assert_eq!(present["complete"], false);
    assert_eq!(present["delta"]["added"], 1);
    let absent = call(&root, &["verify", id], 1);
    assert_eq!(absent["verdict"], "failed");
}

#[test]
fn no_store_and_invalid_input_never_create_state() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a"), "new").unwrap();
    let first = call(
        &root,
        &["find", "old", "--scope", "directory", "--no-store"],
        0,
    );
    assert!(first["id"].is_null());
    call(&root, &["find", "old", "--context", "6"], 3);
    call(&root, &["show", "../other"], 3);
    call(&root, &["show", "--no-such-option"], 3);
    assert!(!temp.path().join("state").exists());
}
