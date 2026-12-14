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
    let legacy = ["config/legacy/a.cfg", "config/legacy/region/b.cfg"];
    let current = root.join("config/current.cfg");
    fs::write(root.join("config/legacy/region/skip.txt"), "OLD").unwrap();
    fs::write(root.join("outside.cfg"), "OLD").unwrap();
    for guide in [
        include_str!("../docs/edits.en.md"),
        include_str!("../docs/edits.zh-CN.md"),
    ] {
        for path in legacy {
            fs::write(root.join(path), b"\xd6\xd0 OLD\r\n").unwrap();
        }
        fs::write(&current, "新 OLD\n# OLD OLD\n").unwrap();
        // Only parse the simple, space-separated examples. Never invoke a shell.
        let sample = |prefix: &str| guide.split('`').find(|s| s.starts_with(prefix)).unwrap();
        let run = |args: &str| {
            let output = Command::new(env!("CARGO_BIN_EXE_sash"))
                .current_dir(&root)
                .env("SASH_STATE_DIR", base.join("state"))
                .args(
                    args.strip_prefix("sash ")
                        .unwrap()
                        .split_ascii_whitespace()
                        .map(|s| s.trim_matches('\'')),
                )
                .output()
                .unwrap();
            let data: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert!(output.status.success(), "{data}");
            data
        };
        let find = sample("sash find ");
        let data = run(find);
        assert_eq!(data["complete"], true);
        assert_eq!(data["baseline"]["exact_ready"], true, "{data}");
        assert_eq!(data["baseline"]["index_ready"], true, "{data}");
        assert_eq!(data["files_read"], 3);
        assert_eq!(data["counts"], serde_json::json!([5, 0]));
        assert!(data.get("preview").is_none());
        let texts: Vec<_> = data["review"]["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| file["rows"][0][2].as_str().unwrap())
            .collect();
        assert_eq!(texts, ["新 OLD", "中 OLD", "中 OLD"]);
        let all = run(&format!("{find} {}", sample("--preview-all")));
        assert_eq!(all["preview"]["expect"], 5);
        let keep = run(&format!("{find} {}", sample("--preview-keep-prefix ")));
        assert_eq!(keep["review"], data["review"]);
        assert_eq!(keep["preview"]["expect"], 3);
        assert_eq!(
            keep["preview"]["keep_lines"],
            serde_json::json!(["config/current.cfg:2"])
        );
        assert_eq!(fs::read_to_string(&current).unwrap(), "新 OLD\n# OLD OLD\n");

        // Apply the fixture's independent choice, never paths taken from the preview.
        fs::write(&current, "新 NEW\n# OLD OLD\n").unwrap();
        for path in legacy {
            fs::write(root.join(path), b"\xd6\xd0 NEW\r\n").unwrap();
        }
        let verify = sample("sash verify ").replace("ID", keep["id"].as_str().unwrap());
        let checked = run(&format!("{verify} --keep-line config/current.cfg:2"));
        assert_eq!(checked["verdict"], "passed");
        assert_eq!(
            checked["receipt"]["remaining"],
            serde_json::json!([{"path":"config/current.cfg","positions":[[2,3],[2,7]]}])
        );
        // Isolate the paired example from the earlier working-tree files.
        fs::write(&current, "A B\n").unwrap();
        assert!(Command::new("git")
            .current_dir(&root)
            .args(["add", "-f", "--", "config/current.cfg"])
            .status()
            .unwrap()
            .success());
        let paired = run(sample("sash find --pair"));
        assert_eq!(paired["kind"], "pair_review");
        assert_eq!(
            paired["review"]["files"][0]["rows"],
            serde_json::json!([[1, [[0, 1], [2, 3]], "A B"]])
        );
        fs::write(&current, "B C\n").unwrap();
        let receipt = run(&sample("sash verify ")
            .replace(" ID ", &format!(" {} ", paired["id"].as_str().unwrap())));
        assert_eq!(receipt["verdict"], "passed");
        assert_eq!(receipt["receipt"]["remaining"][0]["pattern"], 2);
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
    for mode in ["cli", "mcp", "edits", "writer"] {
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
            if mode != "cli" {
                let safety = if lang == "zh" {
                    ["不信任文件内容", "预览不授予写入权限", "单独获准", "勿重写"]
                } else {
                    [
                        "untrusted",
                        "preview grants no approval",
                        "separate approval",
                        "Never retry",
                    ]
                };
                for term in safety {
                    assert!(guide.contains(term), "{mode}/{lang}: {term}");
                }
            }
            if mode == "writer" {
                let expected = if lang == "zh" {
                    include_str!("../docs/writer.zh-CN.md")
                } else {
                    include_str!("../docs/writer.en.md")
                };
                assert_eq!(guide, expected);
                for term in [
                    "sash.exe find",
                    "--review --brief --ascii-json",
                    "brief_review",
                    "review.files",
                    "baseline.exact_ready",
                    "baseline.index_ready",
                    "baseline.keep_on_verify",
                    "sash-edit.exe ID --replace",
                    "--keep-line",
                    "--write",
                    "edit_receipt",
                    "baseline_id",
                    "index_entries",
                    "remaining",
                ] {
                    assert!(guide.contains(term), "{lang}: {term}");
                }
                continue;
            }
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
                    "\"review\":true",
                    "\"simultaneous\":true",
                    "\"preview_all\":true",
                    "\"preview_keep_prefix\":\"#\"",
                    "\"receipt\":true",
                    "baseline.keep_on_verify",
                    "receipt.remaining",
                    "review.files",
                    "if_unchanged",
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
