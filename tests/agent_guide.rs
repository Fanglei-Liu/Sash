//! A project instruction is reviewed before use. Rendering must leave
//! existing files intact and avoid including workspace text or local paths.
use std::{fs, process::Command};

#[test]
fn edit_examples_cover_direct_and_nested_gbk_in_the_first_search() {
    let temp = tempfile::tempdir().unwrap();
    // macOS can reach the temporary directory through a symlink. Keep
    // the state store on its physical path as required by the CLI.
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("repo");
    fs::create_dir_all(root.join("config/legacy/region")).unwrap();
    assert!(Command::new("git")
        .current_dir(&root)
        .args(["init", "--quiet", "--template="])
        .status()
        .unwrap()
        .success());
    for path in ["config/legacy/a.cfg", "config/legacy/region/b.cfg"] {
        fs::write(root.join(path), b"\xd6\xd0 OLD\r\n").unwrap();
    }
    fs::write(root.join("config/current.cfg"), "新 OLD\n").unwrap();
    fs::write(root.join("config/legacy/region/skip.txt"), "OLD").unwrap();
    fs::write(root.join("outside.cfg"), "OLD").unwrap();
    for guide in [
        include_str!("../docs/edits.en.md"),
        include_str!("../docs/edits.zh-CN.md"),
    ] {
        // Only parse the simple, space-separated sample. Never invoke a shell.
        let sample = guide
            .split('`')
            .find_map(|s| s.strip_prefix("sash find "))
            .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_sash"))
            .current_dir(&root)
            .env("SASH_STATE_DIR", base.join("state"))
            .arg("find")
            .args(
                sample
                    .split_ascii_whitespace()
                    .map(|s| s.trim_matches('\'')),
            )
            .output()
            .unwrap();
        let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(output.status.success(), "{data}");
        assert_eq!(data["complete"], true);
        assert_eq!(data["baseline"]["exact_ready"], true, "{data}");
        assert_eq!(data["baseline"]["index_ready"], true, "{data}");
        assert_eq!(data["files_read"], 3);
        assert_eq!(data["counts"], serde_json::json!([3, 0]));
        let texts: Vec<_> = data["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["text"].as_str().unwrap())
            .collect();
        assert_eq!(texts, ["新 OLD", "中 OLD", "中 OLD"]);
    }
}

#[test]
fn plain_and_json_guides_are_portable_and_do_not_install_themselves() {
    let bin = tempfile::tempdir().unwrap();
    let suffix = std::env::consts::EXE_SUFFIX;
    let exe = bin.path().join(format!("sash{suffix}"));
    fs::copy(env!("CARGO_BIN_EXE_sash"), &exe).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let existing = "untrusted project text 048fg";
    for name in ["AGENTS.md", "CLAUDE.md"] {
        fs::write(root.join(name), existing).unwrap();
    }
    for mode in ["cli", "mcp", "edits"] {
        for lang in ["en", "zh"] {
            let mut command = Command::new(&exe);
            command
                .current_dir(root)
                .args(["guide", "--agent", mode, "--lang", lang]);
            let text = command.output().unwrap();
            assert!(text.status.success());
            let guide = String::from_utf8(text.stdout).unwrap();
            let raw = command.arg("--json").output().unwrap();
            assert!(raw.status.success());
            let doc: serde_json::Value = serde_json::from_slice(&raw.stdout).unwrap();
            assert_eq!(doc["guide"], guide);
            assert_eq!(doc["cli_exit"], 0);
            assert!(!guide.contains(existing));
            assert!(!guide.contains(root.file_name().unwrap().to_str().unwrap()));
            assert!(guide.len() <= 1400);
            if mode == "edits" {
                let expected = if lang == "zh" {
                    include_str!("../docs/edits.zh-CN.md")
                } else {
                    include_str!("../docs/edits.en.md")
                };
                assert_eq!(guide, expected);
                assert!(guide.contains("--exact-replacement --same-index"));
                assert!(
                    guide.contains("edit_summary") && guide.contains("baseline.keep_on_verify")
                );
                continue;
            }
            for term in [
                "working",
                "directory",
                "unknown",
                "boundary",
                "git_subdirectory",
                "compact",
                "*.env",
                "counts",
                "edit_summary",
                "context",
                "id",
                "baseline.exact_ready",
                "baseline.index_ready",
            ] {
                assert!(guide.contains(term));
            }
            if mode == "cli" {
                for term in [
                    "Get-Command",
                    "Application)[0].Source",
                    "Legacy",
                    "cli_exit",
                    "--path src -g '*.env'",
                    "--args-stdin",
                    "--ascii-json",
                    "UTF8Encoding",
                    "absent,present",
                    "--exact-replacement",
                    "--same-index",
                    "--hit-pattern 0",
                    "--keep-line",
                    "--encoding '**/*.ini=gbk'",
                ] {
                    assert!(guide.contains(term));
                }
            } else {
                for term in [
                    "sash_read",
                    "sash_find",
                    "globs",
                    "sash_show",
                    "sash_verify",
                    "expect_all",
                    "exact_replacement",
                    "same_index",
                    "\"hit_pattern\":0",
                    "\"keep_lines\"",
                ] {
                    assert!(guide.contains(term));
                }
                assert!(!guide.contains("sash run"));
            }
        }
    }
    for name in ["AGENTS.md", "CLAUDE.md"] {
        assert_eq!(fs::read_to_string(root.join(name)).unwrap(), existing);
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    assert_eq!(fs::read_dir(bin.path()).unwrap().count(), 1);
}
