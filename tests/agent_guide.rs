//! A project instruction is reviewed before use. Rendering must leave
//! existing files intact and avoid including workspace text or local paths.
use std::{fs, process::Command};

#[test]
fn first_search_follows_each_bom_and_reports_page_boundaries() {
    let bin = env!("CARGO_BIN_EXE_sash");
    let help = Command::new(bin).args(["find", "--help"]).output().unwrap();
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout).unwrap();
    assert!(text.contains("UTF-16 BOM") && text.contains("1 through 100"));
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("files");
    fs::create_dir(&root).unwrap();
    for (path, little) in [("a.ini", true), ("b.ini", false)] {
        let bytes: Vec<u8> = format!("\u{feff}{}", "旧 OLD\r\n".repeat(6))
            .encode_utf16()
            .flat_map(|unit| {
                if little {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                }
            })
            .collect();
        fs::write(root.join(path), bytes).unwrap();
    }
    for (args, expected) in [(vec![], 10), (vec!["--limit", "100"], 12)] {
        let result = Command::new(bin)
            .current_dir(&root)
            .env("SASH_STATE_DIR", base.join("state"))
            .args(["find", "OLD", "--scope", "directory", "--ascii-json"])
            .args(args)
            .output()
            .unwrap();
        let data: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert!(result.status.success(), "{data}");
        assert_eq!(data["complete"], true);
        assert_eq!(data["counts"], serde_json::json!([12]));
        assert_eq!(data["has_more"], expected < 12);
        let hits = data["hits"].as_array().unwrap();
        assert_eq!(hits.len(), expected);
        for (i, hit) in hits.iter().enumerate() {
            assert_eq!(hit["encoding"], if i < 6 { "utf-16le" } else { "utf-16be" });
            assert_eq!(hit["text"], "旧 OLD");
            assert_eq!(hit["byte_start"], 6 + 14 * (i % 6));
        }
    }
}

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
                assert!(guide.contains("UTF-16 BOM") && guide.contains("--limit 100"));
                assert!(guide.contains("--review") && guide.contains("review.files"));
                assert!(guide.contains("--receipt") && guide.contains("receipt.remaining"));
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
