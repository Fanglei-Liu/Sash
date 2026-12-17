use serde_json::{json, Value};
use std::{env, fs, io::Write, process::Command};

#[test]
fn search_saved_output() {
    if env::var_os("SASH_TEST_EMIT_OUTPUT").is_some() {
        fs::OpenOptions::new()
            .append(true)
            .open("calls")
            .unwrap()
            .write_all(b"1")
            .unwrap();
        println!("\nTS2322\nTS2322\nTS2322\nTS2322");
        // Only stderr has a fixed layout. Split the first UTF-8 character at byte 4096.
        eprint!(
            "{}\n缓存已过期\x1b[31m\u{202e} TS2322\r\nTAIL",
            ".".repeat(4094)
        );
        std::process::exit(7);
    }

    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let work = base.join("work");
    fs::create_dir(&work).unwrap();
    fs::write(work.join("calls"), b"").unwrap();
    let sash = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sash"));
        cmd.current_dir(&work)
            .env("SASH_STATE_DIR", base.join("state"));
        cmd
    };
    let launch = |options: &[&str]| {
        let out = sash()
            .env("SASH_TEST_EMIT_OUTPUT", "1")
            .args(["run", "--json"])
            .args(options)
            .arg("--")
            .arg(env::current_exe().unwrap())
            .args(["--exact", "search_saved_output", "--nocapture"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let run: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(run["code"], 7);
        run["id"].as_str().unwrap().to_owned()
    };
    let query = |id: &str, args: &[&str], exit: i32| {
        let out = sash().args(["output", id]).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(exit), "{out:?}");
        if args.contains(&"--ascii-json") {
            assert!(out.stdout.is_ascii());
        }
        let data: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(data["cli_exit"], exit);
        data
    };

    let id = launch(&[]);
    let args = ["--find", "缓存", "--ascii-json"];
    let d = query(&id, &args, 0);
    assert_eq!(d, query(&id, &["--find", "缓存", "--json"], 0));
    assert_eq!(d["code"], 7);
    assert_eq!(d["status"], "exited");
    assert_eq!(d["stdin_complete"], true);
    assert_eq!(d["counts"], json!({"stdout":0,"stderr":1}));
    assert_eq!(d["hits"][0]["offset"], 4095);
    assert_eq!(d["hits"][0]["length"], 6);
    let plain = sash()
        .args(["output", &id, "--find", "缓存", "--lang", "zh"])
        .output()
        .unwrap();
    assert!(plain.status.success());
    let text = String::from_utf8(plain.stdout).unwrap();
    assert!(text.contains("缓存已过期") && !text.contains(['\x1b', '\u{202e}']));

    let first = query(&id, &["--find", "TS2322", "--json"], 0);
    assert_eq!(first["counts"], json!({"stdout":4,"stderr":1}));
    assert_eq!(first["has_more"], true);
    assert_eq!(first["hits"][3]["stream"], "stderr");
    let page = query(&id, &["--find", "TS2322", "--page", "2", "--json"], 0);
    assert_eq!(page["total"], 5);
    assert_eq!(page["has_more"], false);
    assert_eq!(page["hits"].as_array().unwrap().len(), 1);
    let offset = page["hits"][0]["offset"].as_u64().unwrap();
    assert!(offset > first["hits"][2]["offset"].as_u64().unwrap());
    let raw = sash()
        .args([
            "output",
            &id,
            "--offset",
            &offset.to_string(),
            "--length",
            "6",
            "--raw",
        ])
        .output()
        .unwrap();
    assert!(raw.status.success());
    assert_eq!(raw.stdout, b"TS2322");
    let one = query(&id, &["--find", "缓存", "--stream", "stdout", "--json"], 0);
    assert_eq!(one["outcome"], "not_found");
    let flag = query(&id, &["--find=-Werror", "--json"], 0);
    assert_eq!(flag["outcome"], "not_found");
    let lines = query(
        &id,
        &[
            "--stream",
            "stderr",
            "--exclude-lines",
            r"\.+|TAIL",
            "--ascii-json",
        ],
        0,
    );
    assert_eq!(lines["kind"], "output_lines");
    assert_eq!(lines["counts"], json!({"stderr":1}));
    assert_eq!(lines["excluded"], json!({"stderr":2}));
    assert_eq!(lines["hits"][0]["offset"], 4095);
    assert_eq!(lines["hits"][0]["partial"], false);
    let human = sash()
        .args([
            "output",
            &id,
            "--stream",
            "stderr",
            "--exclude-lines",
            r"\.+|TAIL",
        ])
        .output()
        .unwrap();
    assert!(human.status.success());
    let view = String::from_utf8(human.stdout).unwrap();
    assert!(
        view.contains("excluded=2")
            && view.contains("缓存已过期")
            && !view.contains(['\x1b', '\u{202e}'])
    );
    let large = query(&id, &["--length", "65537", "--json"], 3);
    assert!(large["hint"].as_str().unwrap().contains("65536"));
    let other = base.join("other");
    fs::create_dir(&other).unwrap();
    let mismatch = sash()
        .current_dir(&other)
        .args(["output", &id, "--find", "TS2322", "--json"])
        .output()
        .unwrap();
    assert_eq!(mismatch.status.code(), Some(3));
    let error: Value = serde_json::from_slice(&mismatch.stdout).unwrap();
    assert_eq!(error["error"], "result_root_mismatch");
    assert_eq!(
        query(&id, &["--find", "TS2322", "--page", "3", "--json"], 3)["error"],
        "output_page_out_of_bounds"
    );
    let huge = "x".repeat(4097);
    assert_eq!(
        query(&id, &["--find", &huge, "--ascii-json"], 3)["error"],
        "invalid_output_literal"
    );

    for flags in [
        &["--find", ""][..],
        &["--find", "x", "--offset", "0"],
        &["--find", "x", "--length", "4096"],
        &["--find", "x", "--page", "0"],
        &["--exclude-lines", "ok", "--find", "x"],
        &["--exclude-lines", "ok", "--offset", "0"],
        &["--exclude-lines", "["],
        &["--page", "1"],
    ] {
        let out = sash()
            .arg("--ascii-json")
            .args(["output", &id])
            .args(flags)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(3), "{out:?}");
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap()["cli_exit"],
            3
        );
    }
    let bad = sash()
        .args(["output", &id, "--find", "TS2322", "--raw"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(3));
    assert!(bad.stdout.is_empty());
    assert_eq!(fs::read(work.join("calls")).unwrap(), b"1");

    let cut = launch(&["--keep-bytes", "4", "--tail-bytes", "4"]);
    for term in ["缓存", "....TAIL"] {
        let miss = query(&cut, &["--find", term, "--stream", "stderr", "--json"], 2);
        assert_eq!(miss["total"], 0);
        assert_eq!(miss["outcome"], "unknown");
    }
    let tail = query(&cut, &["--find", "TAIL", "--json"], 2);
    let fragments = query(
        &cut,
        &[
            "--exclude-lines",
            ".*",
            "--stream",
            "stderr",
            "--page",
            "1",
            "--json",
        ],
        2,
    );
    assert_eq!(fragments["total"], 2);
    assert_eq!(fragments["hits"][1]["partial"], true);
    assert_eq!(tail["outcome"], "found");
    assert_eq!(tail["complete"], false);
    assert_eq!(tail["hits"][0]["stream"], "stderr");
    assert_eq!(fs::read(work.join("calls")).unwrap(), b"11");
}
