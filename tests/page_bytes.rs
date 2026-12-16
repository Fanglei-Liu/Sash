//! Check the actual CLI wire size, including review rows and Git status.
use serde_json::{json, Value};
use std::{env, fs, path::Path, process::Command};

fn call(root: &Path, args: &[&str], code: i32) -> (Value, usize) {
    let out = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let wire = out.stdout.strip_suffix(b"\n").unwrap();
    if args.contains(&"--ascii-json") {
        assert!(wire.is_ascii());
    }
    let doc: Value = serde_json::from_slice(wire).unwrap();
    assert_eq!(doc["cli_exit"], code);
    (doc, wire.len())
}

fn page(root: &Path, args: &[&str], limit: usize, code: i32) -> Value {
    let flags = ["--page-bytes", &limit.to_string()];
    let (doc, size) = call(root, &[args, &flags].concat(), code);
    assert!(size <= limit, "{size} > {limit}: {doc}");
    doc
}

fn too_small(doc: &Value, limit: usize) {
    assert_eq!(doc["error"], "page_too_small");
    assert_eq!(doc["complete"], false);
    assert!(doc["required_bytes"].as_u64().unwrap() > limit as u64);
    assert!(doc.get("items").is_none() && doc.get("read").is_none());
}

#[test]
fn exact_wire_limit_counts_escaped_text_and_paths() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let name = "配置🦀.ini";
    let text = "文🙂".repeat(80) + "\t\"\\\r\n\nend\rx";
    fs::write(root.join(name), &text).unwrap();
    let args = ["read", name, "--ascii-json"];
    let (one, bytes) = call(root, &[&args[..], &["--lines", "1"]].concat(), 0);
    assert_eq!(one["items"][0]["next_line"], 2);
    assert_eq!(page(root, &args, bytes, 0), one);
    too_small(&page(root, &args, bytes - 1, 2), bytes - 1);
    // The same cap fits the entire UTF-8 response, including the unterminated line.
    let full = page(root, &["read", name], bytes, 0);
    assert_eq!(full["items"][0]["text"], text);
    assert_eq!(full["items"][0]["end"], 3);
    assert!(full["items"][0]["next_line"].is_null());
}

#[test]
fn byte_pages_share_the_text_budget_without_starving_a_later_path() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let row = "a".repeat(1022) + "\n";
    fs::write(root.join("a"), row.repeat(40)).unwrap();
    fs::write(root.join("b"), row.repeat(23)).unwrap();
    let doc = page(root, &["read", "a", "b"], 65536, 0);
    for item in doc["items"].as_array().unwrap() {
        assert_eq!(item["text"], row.repeat(16));
        assert_eq!(item["next_line"], 17);
        assert!(item["issue"].is_null());
    }
    // An arbitrarily large wire limit cannot lift the shared 32 KiB limit.
    for file in ["a", "b"] {
        fs::write(root.join(file), "z".repeat(17000) + "\nlast").unwrap();
    }
    let doc = page(root, &["read", "b", "a", "../outside"], 65536, 2);
    assert_eq!(doc["complete"], false);
    assert!(doc["hint"].as_str().unwrap().contains("32 KiB"));
    assert!(doc["items"][2]["issue"].is_string());
    for item in &doc["items"].as_array().unwrap()[..2] {
        assert_eq!(item["issue"], "output_limit");
        assert_eq!(item["text"], "");
        assert_eq!(item["end"], 0);
        assert_eq!(item["next_line"], 1);
    }
    let split = page(root, &["read", "a"], 65536, 0);
    assert!(split["items"][0]["next_line"].is_null());
}

#[test]
fn a_later_oversized_line_never_becomes_a_clean_page() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(
        temp.path().join("x"),
        "ok\n".repeat(200) + &"z".repeat(32769),
    )
    .unwrap();
    for cap in [512, 8192] {
        let doc = page(temp.path(), &["read", "x"], cap, 2);
        assert_eq!(doc["complete"], false);
        assert_eq!(doc["items"][0]["issue"], "line_too_long");
        assert!(doc["items"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("ok\n"));
    }
}

#[test]
fn a_generous_cap_still_obeys_the_line_limit() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("x"), "\n".repeat(2000) + "last").unwrap();
    let doc = page(root, &["read", "x"], 8192, 0);
    assert_eq!(doc["complete"], true);
    assert_eq!(doc["items"][0]["next_line"], 2001);
    assert_eq!(doc["items"][0]["text"], "\n".repeat(2000));
}

fn track(root: &Path) {
    for args in [["init", "-q", "--template="], ["add", "--", "."]] {
        let mut git = Command::new("git");
        for (key, _) in env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("GIT_")
            {
                git.env_remove(key);
            }
        }
        let out = git
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
}

#[test]
fn bounded_review_keeps_all_matches_and_guards_later_pages() {
    let temp = tempfile::tempdir().unwrap();
    let root = &temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(root).unwrap();
    let a = "a.ini";
    let b = "z.ini";
    let wide = "\u{feff}OLD=文\r\n\nOLD=🙂";
    let raw: Vec<_> = wide.encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs::write(root.join(b), raw).unwrap();
    fs::write(root.join(a), "OLD=1\n# comment\r\nOLD=2\n").unwrap();
    track(root);
    let query = ["find", "OLD", "--also", "NEW", "--path", b, "--path", a];
    let flags = [
        "--review",
        "--brief",
        "--read-paths",
        "--changes",
        "--ascii-json",
    ];
    let args = [&query[..], &flags].concat();
    let (mut expected, bytes) = call(root, &[&args[..], &["--lines", "2"]].concat(), 0);
    let doc = page(root, &args, bytes, 0);
    let id = doc["proposal"]["id"].as_str().unwrap();
    // The two searches have independent IDs. Keep everything else identical.
    expected["proposal"]["id"] = json!(id);
    expected["read"]["baseline_id"] = json!(id);
    assert_eq!(doc, expected);
    assert_eq!(doc["proposal"]["counts"], json!([4, 0]));
    assert_eq!(doc["changes"]["total"], 2);
    for item in doc["read"]["items"].as_array().unwrap() {
        assert_eq!(item["next_line"], 3);
    }
    let tail = ["read", b, a, "--start", "3", "--if-unchanged", id];
    let rest = page(root, &tail, 2048, 0);
    assert_eq!(rest["items"][0]["text"], "OLD=🙂");
    assert_eq!(rest["items"][1]["text"], "OLD=2\n");
    // Drift outside the requested lines invalidates only that path.
    fs::write(root.join(a), "NEW=1\n# comment\r\nOLD=2\n").unwrap();
    let stale = page(root, &tail, 2048, 2);
    assert_eq!(stale["complete"], false);
    assert_eq!(stale["items"][0], rest["items"][0]);
    assert_eq!(stale["items"][1]["issue"], "changed_since_search");
    assert_eq!(stale["items"][1]["text"], "");

    // No amount of paging the read can remove OLD rows from the review.
    fs::write(root.join(a), "OLD=original\n".repeat(96)).unwrap();
    let refused = page(root, &args, 1024, 2);
    too_small(&refused, 1024);
    assert!(!refused.to_string().contains("OLD=original"));
}

#[test]
fn optional_decoder_counts_never_displace_review_text_or_preview_errors() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("a"), "OLD.v2\n").unwrap();
    fs::write(root.join("b"), "other\n").unwrap();
    track(&root);
    let base = [
        "find",
        "OLD",
        "--also",
        "OLD.v2",
        "--review",
        "--brief",
        "--read-matches",
        "--ascii-json",
    ];
    for code in [0, 2] {
        let mut args = base.to_vec();
        if code == 2 {
            args.push("--preview-keep-new");
        }
        let (full, size) = call(&root, &args, code);
        let part = if code == 2 { &full } else { &full["proposal"] };
        assert_eq!(part["text_check"]["without_old"], 1);
        let cost = serde_json::to_vec(&json!({"text_check":part["text_check"]}))
            .unwrap()
            .len()
            - 1;
        let tight = page(&root, &args, size - cost, code);
        let review = if code == 2 {
            assert_eq!(tight["preview"]["unavailable"], "no_edits");
            &tight
        } else {
            assert_eq!(tight["read"]["items"][0]["text"], "OLD.v2\n");
            &tight["proposal"]
        };
        assert!(review.get("text_check").is_none());
        assert_eq!(review["review"], part["review"]);
        too_small(&page(&root, &args, size - cost - 1, 2), size - cost - 1);
    }
}

#[test]
fn insufficient_space_does_not_mask_a_git_failure() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("a"), "x".repeat(1000)).unwrap();
    let args = ["read", "a", "--changes"];
    let full = page(root, &args, 4096, 3);
    assert_eq!(full["changes"]["error"], "git_root_required");
    assert_eq!(full["read"]["cli_exit"], 0);
    too_small(&page(root, &args, 512, 3), 512);
}

#[test]
fn invalid_page_bytes_are_rejected_before_a_search() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("work");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("x"), "A").unwrap();
    let find = ["find", "A", "--also", "B", "--path", "x", "--review"];
    let missing = ["--page-bytes=512"];
    let conflict = ["--read-paths", "--lines=1", "--page-bytes=512"];
    for args in [
        &["read", "x", "--page-bytes=511"][..],
        &["read", "x", "--lines", "1", "--page-bytes", "512"],
        &["read", "--range", "x:1", "--page-bytes", "512"],
        &[&find[..], &missing].concat(),
        &[&find[..], &conflict].concat(),
    ] {
        let (error, _) = call(&root, args, 3);
        assert!(error["error"].is_string());
        assert!(error.get("id").is_none() && error.get("proposal").is_none());
    }
    assert!(!temp.path().join("state").exists());
}
