//! Keep the standalone copy and its subprocesses in one integration test.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

#[test]
fn local_paths_require_an_explicit_windows_writer_guide_and_its_sibling() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    let bin = temp.path().join("本机 tools");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&bin).unwrap();
    let exe = bin.join(format!("sash{}", std::env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_sash"), &exe).unwrap();
    let rules = "existing project rule 864";
    for name in ["AGENTS.md", "CLAUDE.md"] {
        fs::write(root.join(name), rules).unwrap();
    }
    // An inert decoy in both the checkout and PATH must never satisfy the check.
    let decoy = root.join("sash-edit.exe");
    fs::write(&decoy, "decoy").unwrap();
    let run = |program: &Path, args: &[&str], code| {
        let out = Command::new(program)
            .current_dir(&root)
            .env("PATH", &root)
            // A runtime override cannot establish (or break) a build-time pairing.
            .env("SASH_PACKAGE_WRITER", "1:invalid")
            .arg("guide")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
        assert!(out.stderr.is_empty());
        if args.contains(&"--ascii-json") {
            assert!(out.stdout.is_ascii());
        }
        out.stdout
    };
    let reject_args = |program: &Path, args: &[&str], error: &str| {
        let doc: Value = serde_json::from_slice(&run(program, args, 3)).unwrap();
        assert_eq!(doc["cli_exit"], 3);
        assert_eq!(doc["error"], error);
        assert!(doc.get("guide").is_none());
        let text = doc.to_string();
        if args.contains(&"--skill")
            && matches!(
                error,
                "local_guide_paths_unavailable" | "local_paths_require_windows"
            )
        {
            assert!(doc["hint"]
                .as_str()
                .unwrap()
                .ends_with("sash guide --agent writer."));
        }
        assert!(!text.contains(temp.path().file_name().unwrap().to_str().unwrap()));
        assert!(!text.contains(rules));
    };
    let reject = |program: &Path, agent: Option<&str>, error: &str| {
        let mut args = vec!["--local-paths", "--ascii-json"];
        if let Some(mode) = agent {
            args.extend(["--agent", mode]);
        }
        reject_args(program, &args, error);
    };
    let skill = [
        "--skill",
        "--agent",
        "writer",
        "--local-paths",
        "--ascii-json",
    ];
    for args in [
        &["--skill", "--ascii-json"][..],
        &["--skill", "--agent", "writer", "--ascii-json"],
        &[
            "--skill",
            "--agent",
            "rename",
            "--local-paths",
            "--ascii-json",
        ],
        &["--skill", "--local-paths", "--lang", "zh", "--ascii-json"],
    ] {
        reject_args(&exe, args, "skill_requires_local_writer");
    }
    for mode in [None, Some("cli"), Some("mcp"), Some("edits")] {
        reject(&exe, mode, "local_paths_require_writer_or_rename");
    }
    #[cfg(not(windows))]
    reject_args(&exe, &skill, "local_paths_require_windows");
    #[cfg(not(windows))]
    for mode in ["writer", "rename"] {
        reject(&exe, Some(mode), "local_paths_require_windows");
    }
    #[cfg(windows)]
    {
        let unavailable = |program: &Path| {
            reject(program, Some("writer"), "local_guide_paths_unavailable");
            reject_args(program, &skill, "local_guide_paths_unavailable");
        };
        let writer = bin.join("sash-edit.exe");
        unavailable(&exe);
        fs::create_dir(&writer).unwrap();
        unavailable(&exe);
        fs::remove_dir(&writer).unwrap();
        match std::os::windows::fs::symlink_file(&decoy, &writer) {
            Ok(()) => {
                unavailable(&exe);
                fs::remove_file(&writer).unwrap();
            }
            Err(e) => assert_eq!(e.raw_os_error(), Some(1314)),
        }
        // Printing a guide requires no runnable writer.
        fs::write(&writer, "inert placeholder").unwrap();
        reject_args(&exe, &skill, "skill_requires_package");
        for mode in ["writer", "rename"] {
            for lang in ["en", "zh"] {
                let mut args = vec!["--agent", mode, "--lang", lang];
                let original = String::from_utf8(run(&exe, &args, 0)).unwrap();
                args.push("--local-paths");
                let guide = String::from_utf8(run(&exe, &args, 0)).unwrap();
                let prefix = guide.strip_suffix(&original).unwrap();
                assert!(prefix.contains("`--also NEW`"));
                assert!(!prefix.contains("SHA-256"));
                for file in [&exe, &writer] {
                    let path = file.to_str().unwrap();
                    assert_eq!(guide.matches(path).count(), 1);
                    assert!(prefix.contains(&format!("`{path}`")));
                }
                assert!(!guide.contains(rules));
                args.push(if lang == "zh" {
                    "--ascii-json"
                } else {
                    "--json"
                });
                let doc: Value = serde_json::from_slice(&run(&exe, &args, 0)).unwrap();
                assert_eq!(doc["cli_exit"], 0);
                assert_eq!(doc["guide"], guide);
            }
        }
        let unsafe_dir = temp.path().join("bad`path");
        fs::rename(&bin, &unsafe_dir).unwrap();
        unavailable(&unsafe_dir.join("sash.exe"));
    }
    for name in ["AGENTS.md", "CLAUDE.md"] {
        assert_eq!(fs::read_to_string(root.join(name)).unwrap(), rules);
    }
    assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
}
