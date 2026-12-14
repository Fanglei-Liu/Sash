//! The host selects Git. Repository data and CLI/MCP inputs cannot set it.
use serde_json::Value;
use std::{env, fs, path::Path, process::Command};

const GIT: &str = if cfg!(windows) { "git.exe" } else { "git" };

fn query(root: &Path, executable: &Path, scope: &str, exit: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_GIT_EXE", executable)
        .args(["find", "needle", "--scope", scope, "--no-store", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["cli_exit"], exit);
    doc
}

#[test]
fn a_bad_override_never_falls_back_or_echoes_the_location() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("checkout");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("file.txt"), "needle").unwrap();
    let local = root.join(GIT);
    fs::write(&local, []).unwrap();
    let directory = base.join(GIT);
    fs::create_dir(&directory).unwrap();
    let wrong = base.join("other.exe");
    fs::write(&wrong, []).unwrap();
    let missing = base.join("private-marker").join(GIT);
    for path in [
        Path::new(""),
        Path::new(GIT),
        Path::new("../git"),
        &wrong,
        &directory,
        &missing,
        &local,
    ] {
        let result = query(&root, path, "working", 3);
        assert_eq!(result["error"], "invalid_git_executable");
        assert!(result["hint"].as_str().unwrap().contains("SASH_GIT_EXE"));
        assert!(!result.to_string().contains("private-marker"));
    }
    // Directory scope needs no Git command.
    assert_eq!(query(&root, &missing, "directory", 0)["total"], 1);
}

#[test]
fn a_trusted_absolute_executable_supplies_git_inventory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let git = env::split_paths(&env::var_os("PATH").unwrap())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(GIT))
        .find(|p| p.is_file())
        .unwrap();
    let mut init = Command::new(&git);
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            init.env_remove(key);
        }
    }
    let status = init
        .current_dir(&root)
        .args(["init", "-q", "--template="])
        .status()
        .unwrap();
    assert!(status.success());
    fs::write(root.join("x.txt"), "needle").unwrap();
    fs::write(root.join(".gitignore"), "skip.txt\n").unwrap();
    fs::write(root.join("skip.txt"), "needle").unwrap();
    let result = query(&root, &git, "working", 0);
    assert_eq!(result["boundary"], "git_root");
    assert_eq!(result["total"], 1);
    assert_eq!(result["hits"][0]["path"], "x.txt");
    assert_eq!(result["files_read"], 2);
}
