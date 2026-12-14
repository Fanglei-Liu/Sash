//! Run the search and edit examples from the guides. The standalone binary
//! lives in a separate test process in guide_portability.rs.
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
