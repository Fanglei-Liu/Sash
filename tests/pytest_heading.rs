use serde_json::Value;
use std::{env, fs, process::Command};

#[test]
fn focused_pytest_headings() {
    // Keep the fixture separate from libtest's stdout so its byte offsets are known.
    let padding = "routine output\n".repeat(700);
    if let Ok(log) = env::var("SASH_TEST_PYTEST_LOG") {
        eprint!("{padding}{log}\r\n{padding}");
        std::process::exit(1);
    }

    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    fs::create_dir(base.join("work")).unwrap();
    let sash = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sash"));
        cmd.current_dir(base.join("work"))
            .env("SASH_STATE_DIR", base.join("state"));
        cmd
    };
    let error = "ERROR test_费用.py::test_total - RuntimeError: 失败";
    let cases: &[&[&str]] = &[
        &["________ ERROR at setup of test_total ________", error],
        &[
            "________ ERROR at teardown of test_total ________",
            "E   assert 1 == 2",
            "FAILED test_费用.py::test_total - assert 1 == 2",
            error,
        ],
        &[
            "________ ERROR collecting test_费用.py ________",
            "ERROR test_费用.py",
        ],
    ];
    for &lines in cases {
        let out = sash()
            .env("SASH_TEST_PYTEST_LOG", lines.join("\r\n"))
            .args([
                "run",
                "--json",
                "--framework",
                "pytest",
                "--focus",
                "--keep-bytes",
                "2048",
                "--tail-bytes",
                "2048",
                "--",
            ])
            .arg(env::current_exe().unwrap())
            .args(["--exact", "focused_pytest_headings", "--nocapture"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let run: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(run["code"], 1);
        let diag = &run["diagnosis"];
        assert_eq!(diag["complete"], false);
        assert_eq!(diag["outcome"], "unknown");
        assert_eq!(diag["stage"], "unknown");
        let quotes = diag["focus_evidence"].as_array().unwrap();
        assert_eq!(quotes.len(), lines.len());
        let mut offset = padding.len();
        for (quote, &line) in quotes.iter().zip(lines) {
            let kind = if line.starts_with("E   ") {
                "pytest_message"
            } else {
                "pytest_failure"
            };
            assert_eq!(quote["kind"], kind);
            assert_eq!(quote["text"], line);
            assert_eq!(quote["stream"], "stderr");
            assert_eq!(quote["offset"], offset);
            assert_eq!(quote["length"], line.len());
            let raw = sash()
                .args([
                    "output",
                    run["id"].as_str().unwrap(),
                    "--raw",
                    "--stream",
                    "stderr",
                    "--offset",
                    &offset.to_string(),
                    "--length",
                    &line.len().to_string(),
                ])
                .output()
                .unwrap();
            assert!(raw.status.success());
            assert_eq!(raw.stdout, line.as_bytes());
            offset += line.len() + 2; // CRLF
        }
    }
}
