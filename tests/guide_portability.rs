//! Exercise a standalone copy of Sash in its own integration test process.
//! A concurrent fork during fs::copy can inherit the open write descriptor
//! and block exec on Linux (ETXTBSY). Keep other subprocess tests separate.
//! See https://github.com/rust-lang/rust/issues/114554.
use std::{fs, process::Command};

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
    for mode in ["cli", "mcp", "edits", "writer", "rename"] {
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
            if mode == "rename" {
                let expected = if lang == "zh" {
                    include_str!("../docs/rename.zh-CN.md")
                } else {
                    include_str!("../docs/rename.en.md")
                };
                assert_eq!(guide, expected);
                for term in [
                    "--preview-keep-prefix '# keep '",
                    "--preview-all",
                    "preview.unavailable",
                    "review.files",
                    "baseline.exact_ready",
                    "baseline.index_ready",
                    "baseline.keep_on_verify",
                    "sash-edit.exe ID --replace",
                    "edit_receipt",
                    "baseline_id",
                    "index_entries",
                    "remaining",
                ] {
                    assert!(guide.contains(term), "{lang}: {term}");
                }
                continue;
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
                    "--encoding-path config=utf-8",
                    "--path FILE --read-paths",
                    if lang == "zh" {
                        "需上下文"
                    } else {
                        "Default to rows"
                    },
                    "--read-matches",
                    "--changes",
                    "review_checks",
                    "proposal.id",
                    "next_line",
                    "sash.exe read --if-unchanged ID --start N FILE --ascii-json",
                    "brief_review",
                    "review.files",
                    "baseline.exact_ready",
                    "baseline.index_ready",
                    "baseline.keep_on_verify",
                    "sash-edit.exe ID --replace",
                    "--keep-line",
                    "--keep-file PATH",
                    "baseline.keep_hit_on_verify",
                    if lang == "zh" {
                        "--keep-hit 路径:原行:原列"
                    } else {
                        "--keep-hit PATH:LINE:COLUMN"
                    },
                    "--write",
                    "edit_receipt",
                    "baseline_id",
                    "index_entries",
                    "verdict",
                    "passed",
                    "changed, remaining",
                    if lang == "zh" {
                        "核对 scope, edits"
                    } else {
                        "Match scope, edits"
                    },
                    if lang == "zh" {
                        "审阅与复查时暂存条目一致"
                    } else {
                        "Staging matched at review and verification"
                    },
                    "--read-written",
                    "readback.complete",
                    "readback.id",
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
                    "sash guide --agent writer",
                    "edit_receipt",
                    "--review --brief",
                    "baseline.keep_on_verify",
                    "sash verify ID --receipt",
                    "receipt.remaining",
                    "--path src -g '*.env'",
                    "--args-stdin",
                    "sash output ID --find TEXT",
                    "--changes",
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
