//! Inspect one retained run, without running commands or opening project files.
//! Only English, uncoloured, UTF-8 pytest and libtest formats are recognized.
//! The output is untrusted evidence. No branch asserts a suite-wide pass.

use serde::Serialize;
use serde_json::{json, Value};

mod excerpts;
pub(crate) mod live;

const MAX_DETAILS: usize = 24;
const MAX_FIELD: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Report {
    Failed,
    Error,
    NoneRan,
    Skipped,
    Positive,
    Mixed,
}

fn number(s: &str) -> Option<u32> {
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn duration(s: &str) -> bool {
    let Some((seconds, fraction)) = s.strip_suffix('s').and_then(|s| s.split_once('.')) else {
        return false;
    };
    number(seconds).is_some() && number(fraction).is_some()
}

// Accept only a complete summary, never a substring such as "xfailed".
fn pytest_summary(line: &str) -> Option<Report> {
    let body = line.trim_matches('=').trim();
    if body == "no tests ran" {
        return Some(Report::NoneRan);
    }
    let (counts, time) = body.rsplit_once(" in ")?;
    if !duration(time) {
        return None;
    }
    if counts == "no tests ran" {
        return Some(Report::NoneRan);
    }
    let mut result = None;
    for field in counts.split(", ") {
        let (count, label) = field.split_once(' ')?;
        if number(count)? == 0 {
            return None;
        }
        let item = match label {
            "failed" => Report::Failed,
            "error" | "errors" => Report::Error,
            "passed" => Report::Positive,
            "skipped" => Report::Skipped,
            "xfailed" | "xpassed" | "deselected" | "warning" | "warnings" => Report::Mixed,
            _ => return None,
        };
        result = Some(match (result, item) {
            (None, item) => item,
            (Some(Report::Failed), _) | (_, Report::Failed) => Report::Failed,
            (Some(Report::Error), _) | (_, Report::Error) => Report::Error,
            _ => Report::Mixed,
        });
    }
    result
}

fn rust_summary(line: &str) -> Option<Report> {
    let (status, counts) = line.strip_prefix("test result: ")?.split_once(". ")?;
    let mut fields = counts.split("; ");
    let mut count = |label: &str| number(fields.next()?.strip_suffix(label)?);
    let passed = count(" passed")?;
    let failed = count(" failed")?;
    let ignored = count(" ignored")?;
    let measured = count(" measured")?;
    let filtered = count(" filtered out")?;
    if !duration(fields.next()?.strip_prefix("finished in ")?)
        || fields.next().is_some()
        || !matches!((status, failed), ("ok", 0) | ("FAILED", 1..))
    {
        return None;
    }
    Some(match (failed, passed, ignored, measured, filtered) {
        (1.., _, _, _, _) => Report::Failed,
        (0, 0, 0, 0, _) => Report::NoneRan,
        (0, 0, 1.., 0, _) => Report::Skipped,
        (0, 1.., 0, 0, 0) => Report::Positive,
        _ => Report::Mixed,
    })
}

// pytest separates an explanation from a node ID with " - ". The same
// sequence may occur in a directory name or a parametrized test ID.
fn pytest_node(tail: &str, require_node: bool) -> Option<(&str, Option<&str>)> {
    let end = tail.match_indices(".py").map(|(i, _)| i + 3).find(|&i| {
        let rest = &tail[i..];
        rest.is_empty() || rest.starts_with("::") || rest.starts_with(" - ")
    })?;
    let file = &tail[..end];
    let Some(node) = tail[end..].strip_prefix("::") else {
        // A diagnostic can itself mention another test. Do not scan through it.
        return (!require_node).then_some((file, Some(file)));
    };
    let mut depth = 0usize;
    for (i, ch) in node.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' if depth == 0 => return Some((file, None)),
            ']' => depth -= 1,
            ' ' if depth == 0 && node[i..].starts_with(" - ") => {
                return Some((file, (i > 0).then_some(&tail[..end + 2 + i])));
            }
            _ => {}
        }
    }
    Some((file, (depth == 0 && !node.is_empty()).then_some(tail)))
}

fn pytest_heading(line: &str) -> Option<&'static str> {
    let heading = line.trim_matches('_').trim();
    [
        ("ERROR collecting ", "collection"),
        ("ERROR at setup of ", "setup"),
        ("ERROR at teardown of ", "teardown"),
    ]
    .into_iter()
    .find_map(|(prefix, stage)| heading.starts_with(prefix).then_some(stage))
}

fn terse_name(line: &str) -> Option<&str> {
    let name = line.strip_suffix(" --- FAILED")?;
    name.split("::")
        .all(|part| {
            let mut chars = part.strip_prefix("r#").unwrap_or(part).chars();
            chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
                && chars.all(|c| c == '_' || c.is_alphanumeric())
        })
        .then_some(name)
}

#[derive(Serialize)]
struct Failure<'a> {
    name: Option<&'a str>,
    file: Option<&'a str>,
    line: Option<u32>,
}

#[derive(Default)]
struct Evidence<'a> {
    stage: Option<&'static str>,
    failures: Vec<Failure<'a>>,
    summary: Option<(&'a str, Report)>,
    diagnostic: Option<&'a str>,
    reasons: Vec<&'static str>,
    negative: bool,
    excerpts: excerpts::Quotes<'a>,
}

impl<'a> Evidence<'a> {
    fn note(&mut self, reason: &'static str) {
        if !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
    }

    fn failed(&mut self, stage: &'static str) {
        self.negative = true;
        if stage != "unknown" {
            self.stage = Some(match self.stage {
                Some(other) if other != stage => "mixed",
                _ => stage,
            });
        }
    }

    fn detail(&mut self, name: Option<&'a str>, file: Option<&'a str>, line: Option<u32>) {
        if self.failures.len() >= MAX_DETAILS
            || [name, file]
                .into_iter()
                .flatten()
                .any(|s| s.len() > MAX_FIELD)
        {
            self.note("detail_limit");
        } else {
            self.failures.push(Failure { name, file, line });
        }
    }

    fn report(&mut self, line: &'a str, report: Report) {
        if report == Report::Failed {
            self.failed("test");
        } else if report == Report::Error {
            self.failed("unknown");
        }
        if self.summary.is_some() {
            // Cargo can print a separate result for each binary and doc tests.
            // Do not convert the last binary's counts to a run-wide verdict.
            self.note("multiple_summaries");
            if !matches!(report, Report::Failed | Report::Error) {
                return;
            }
        }
        self.summary = Some((line, report));
    }

    fn pytest(&mut self, line: &'a str) {
        // A wrapper can return the status of a later, successful invocation.
        // A generic stderr line alone is not evidence of pytest failure.
        if (line.starts_with("ERROR: usage: ") && line.contains("[options]"))
            || line.starts_with("ERROR: file or directory not found: ")
            || line.starts_with("ERROR: not found: ")
        {
            self.failed("invocation");
            if line.len() <= MAX_FIELD {
                self.diagnostic = Some(line);
            }
            return;
        }
        if let Some(stage) = pytest_heading(line) {
            self.failed(stage);
            return;
        }
        let (stage, tail) = if let Some(tail) = line.strip_prefix("FAILED ") {
            ("test", tail)
        } else if let Some(tail) = line.strip_prefix("ERROR ") {
            ("unknown", tail)
        } else {
            return;
        };
        let Some((file, name)) = pytest_node(tail, stage == "test") else {
            return;
        };
        self.failed(stage);
        if name.is_none() {
            self.note("ambiguous_node_id");
        }
        self.detail(name, Some(file), None);
    }

    fn rust(&mut self, line: &'a str, previous: &str, in_suite: bool) {
        if let Some(name) = line
            .strip_prefix("test ")
            .and_then(|s| s.strip_suffix(" ... FAILED"))
            .or_else(|| if in_suite { terse_name(line) } else { None })
        {
            if !name.is_empty() {
                self.failed("test");
                self.detail(Some(name), None, None);
            }
        } else if line.starts_with("error: could not compile ") {
            self.failed("build");
            self.diagnostic = (line.len() <= MAX_FIELD).then_some(line);
        } else if line.starts_with("error: test failed, to rerun pass ") {
            self.failed("test");
        } else if previous.starts_with("error[") || previous.starts_with("error: ") {
            if let Some((file, row)) = line.strip_prefix("--> ").and_then(rust_location) {
                self.failed("build");
                self.detail(None, Some(file), Some(row));
            }
        }
    }

    fn stream(&mut self, pytest: bool, bytes: &'a [u8], stdout: bool, offset: u64) {
        // Discard a damaged physical line in full. Keep the surrounding
        // evidence in separate blocks so neither a traceback nor a compiler
        // heading can be matched across missing text.
        let mut start = 0;
        let mut end = 0;
        for raw in bytes.split_inclusive(|&b| b == b'\n') {
            let reason = match std::str::from_utf8(raw) {
                Err(_) => "invalid_utf8",
                Ok(text) => {
                    let line = text.lines().next().unwrap_or_default();
                    if line.len() <= 8192 && !line.chars().any(|c| c.is_control() && c != '\t') {
                        end += raw.len();
                        continue;
                    }
                    "unsupported_output"
                }
            };
            self.note(reason);
            self.block(pytest, &bytes[start..end], stdout, offset + start as u64);
            end += raw.len();
            start = end;
        }
        self.block(pytest, &bytes[start..], stdout, offset + start as u64);
    }

    fn block(&mut self, pytest: bool, bytes: &'a [u8], stdout: bool, offset: u64) {
        if bytes.is_empty() {
            return;
        }
        let text = std::str::from_utf8(bytes).expect("each whole line was validated");
        self.excerpts.collect(text, pytest, stdout, offset);
        let start = self.failures.len();
        let mut previous = "";
        let mut empty = false;
        let mut in_suite = false;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            empty |= matches!(line, "running 0 tests" | "collected 0 items");
            let summary = if pytest {
                pytest_summary(line)
            } else {
                rust_summary(line)
            };
            if let Some(report) = summary {
                in_suite = false;
                if report == Report::Positive
                    && (empty || !stdout || !text.trim_end().ends_with(line))
                {
                    self.note("ambiguous_positive_summary");
                }
                if line.len() <= MAX_FIELD {
                    self.report(line, report);
                } else {
                    self.note("summary_too_long");
                }
            } else if pytest {
                self.pytest(line);
            } else {
                // libtest prints user-controlled captured output after this heading.
                if line == "failures:" {
                    in_suite = false;
                } else if let Some(count) = line
                    .strip_prefix("running ")
                    .and_then(|s| s.strip_suffix(" tests").or_else(|| s.strip_suffix(" test")))
                    .and_then(number)
                {
                    in_suite = count > 0;
                }
                self.rust(line, previous, in_suite);
            }
            previous = line;
        }
        // Match within one block only. Never assign the last traceback to
        // every failed test or infer an ordering between stdout and stderr.
        let details = &mut self.failures[start..];
        if !self.reasons.contains(&"detail_limit") {
            attach_locations(details, text, pytest);
        }
    }
}

fn rust_location(s: &str) -> Option<(&str, u32)> {
    // Split from the right to retain a drive prefix and spaces.
    let (prefix, column) = s.trim_end_matches(':').rsplit_once(':')?;
    let (file, row) = prefix.rsplit_once(':')?;
    let row = number(row)?;
    (file.ends_with(".rs") && file.len() <= MAX_FIELD && row > 0 && number(column)? > 0)
        .then_some((file, row))
}

fn attach_locations<'a>(details: &mut [Failure<'a>], text: &'a str, pytest: bool) {
    for i in 0..details.len() {
        let Some(name) = details[i].name else {
            continue;
        };
        let file = details[i].file;
        let same = details.iter().filter(|d| {
            if pytest {
                d.file == file
            } else {
                d.name == Some(name)
            }
        });
        if same.count() != 1 {
            continue;
        }
        let mut positions = text.lines().filter_map(|line| {
            if pytest {
                let rest = line.trim().strip_prefix(file?)?.strip_prefix(':')?;
                let row = number(rest.split_once(':')?.0)?;
                (row > 0).then_some((file?, row))
            } else {
                let rest = line
                    .trim()
                    .strip_prefix("thread '")?
                    .strip_prefix(name)?
                    .strip_prefix('\'')?;
                let (pid, source) = rest.split_once(" panicked at ")?;
                if !pid.is_empty() {
                    number(pid.strip_prefix(" (")?.strip_suffix(')')?)?;
                }
                rust_location(source)
            }
        });
        if let (Some((path, row)), None) = (positions.next(), positions.next()) {
            details[i].file = Some(path);
            details[i].line = Some(row);
        }
    }
}

#[cfg(test)]
fn diagnose(
    framework: &str,
    stdout: &[u8],
    stderr: &[u8],
    code: Option<i32>,
    complete: bool,
) -> Result<Value, String> {
    diagnose_at(framework, (stdout, 0), (stderr, 0), code, complete, true)
}

pub fn diagnose_at(
    framework: &str,
    stdout: (&[u8], u64),
    stderr: (&[u8], u64),
    code: Option<i32>,
    output_complete: bool,
    stdin_complete: bool,
) -> Result<Value, String> {
    let pytest = match framework {
        "pytest" => true,
        "rust" => false,
        _ => return Err("unsupported_framework".into()),
    };
    let mut evidence = Evidence::default();
    if !stdin_complete {
        evidence.note("incomplete_input");
    }
    if !output_complete {
        evidence.note("incomplete_output");
    }
    if code.is_none() {
        evidence.note("missing_exit_code");
    }
    evidence.stream(pytest, stdout.0, true, stdout.1);
    evidence.stream(pytest, stderr.0, false, stderr.1);
    let report = evidence.summary.map(|(_, kind)| kind);
    let outcome = if evidence.negative {
        if code == Some(0) || matches!(report, Some(Report::Positive | Report::NoneRan)) {
            evidence.note("conflicting_evidence");
        }
        "reported_failures"
    } else {
        match (report, code) {
            (Some(Report::NoneRan), Some(0)) => "no_tests",
            (Some(Report::NoneRan), Some(5)) if pytest => "no_tests",
            (Some(Report::Skipped), Some(0)) => "skipped",
            (Some(Report::Positive), Some(0)) => "reported_passes",
            (Some(Report::Mixed), _) => {
                evidence.note("mixed_or_filtered_summary");
                "unknown"
            }
            (None, _) => {
                evidence.note("no_recognized_summary");
                "unknown"
            }
            _ => {
                if code.is_some() {
                    evidence.note("conflicting_evidence");
                }
                "unknown"
            }
        }
    };
    let outcome = if evidence.reasons.is_empty() {
        outcome
    } else {
        "unknown"
    };
    let stage = evidence.stage.unwrap_or(match report {
        Some(Report::NoneRan) if pytest => "collection",
        Some(Report::Skipped | Report::Positive | Report::NoneRan) => "test",
        _ => "unknown",
    });
    let mut result = json!({
        "framework": framework,
        "code": code,
        "stdin_complete": stdin_complete,
        "complete": output_complete && stdin_complete && code.is_some(),
        "stage": stage,
        "outcome": outcome,
        "failures": evidence.failures,
        "summary": evidence.summary.map(|(line, _)| line).or(evidence.diagnostic),
        "unconfirmed": evidence.reasons,
        "limitations": ["untrusted_text_only", "test_set_not_verified", "failure_details_may_be_partial"]
    });
    if let (Some(_), Some(line)) = (evidence.summary, evidence.diagnostic) {
        result["diagnostic"] = json!(line);
    }
    // Quotes are navigation hints only. They never change the verdict, attach
    // to a particular test, or imply an ordering between different pipes.
    if evidence.negative || code != Some(0) {
        evidence.excerpts.write(&mut result);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s";
    const ZERO: &str = "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s";

    fn run(kind: &str, out: &str, code: i32) -> Value {
        diagnose(kind, out.as_bytes(), b"", Some(code), true).unwrap()
    }

    #[test]
    fn pytest_preserves_windows_paths_and_unicode() {
        let out = "C:\\my dir\\测试.py:19: AssertionError\r\n\
                   FAILED C:\\my dir\\测试.py::test_a[1] - assert 1 == 2\r\n\
                   ==== 1 failed, 2 passed in 0.14s ====\r\n";
        let result = run("pytest", out, 1);
        assert_eq!(result["stage"], "test");
        assert_eq!(result["outcome"], "reported_failures");
        assert_eq!(
            result["failures"],
            json!([{
                "name": "C:\\my dir\\测试.py::test_a[1]", "file": "C:\\my dir\\测试.py", "line": 19
            }])
        );
    }

    #[test]
    fn pytest_keeps_separators_in_paths_and_nested_ids() {
        let file = r"data - tests\test_many.py";
        let name = format!("{file}::TestFoo::test_demo[文[1 - 2] - x]");
        for reason in ["", " - AssertionError: [a - b]", " - other.py::foo"] {
            let out = format!("{file}:19: AssertionError\nFAILED {name}{reason}");
            let result = run("pytest", &out, 1);
            assert_eq!(
                result["failures"],
                json!([{"name":name,"file":file,"line":19}])
            );
        }
        let out = format!("ERROR {file} - cannot import other.py::foo");
        assert_eq!(run("pytest", &out, 1)["failures"][0]["name"], file);
        let out = "FAILED missing.py - see other.py::test_foo";
        assert_eq!(run("pytest", out, 1)["failures"], json!([]));
    }

    #[test]
    fn pytest_does_not_guess_a_partial_test_name() {
        for node in ["test_a[one - two", "test_a] - error", ""] {
            let out = format!("a.py:3: AssertionError\nFAILED a.py::{node}\n1 failed in 0.01s");
            let result = run("pytest", &out, 1);
            assert_eq!(
                result["failures"],
                json!([{"name":null,"file":"a.py","line":null}])
            );
            assert_eq!(result["outcome"], "unknown");
            assert_eq!(result["unconfirmed"], json!(["ambiguous_node_id"]));
        }
    }

    #[test]
    fn terse_rust_uses_only_the_current_suite_and_stream() {
        let out = "running 3 tests\n. 1/3\ntests::测试 --- FAILED\n.\nfailures:\n";
        let panic = "thread 'tests::测试' (19) panicked at lib.rs:5:8:\n";
        let captured = "---- tests::测试 stdout ----\nmock --- FAILED\n";
        let together = run("rust", &format!("{out}{captured}{panic}"), 101);
        assert_eq!(
            together["failures"],
            json!([{"name":"tests::测试","file":"lib.rs","line":5}])
        );
        let split = diagnose("rust", out.as_bytes(), panic.as_bytes(), Some(101), true).unwrap();
        assert_eq!(
            split["failures"],
            json!([{"name":"tests::测试","file":null,"line":null}])
        );
        for other in [
            "task --- FAILED",
            "running 0 tests\na --- FAILED",
            "running 1 test\nother message --- FAILED",
            &format!("running 1 test\n{OK}\ntask --- FAILED"),
        ] {
            assert_eq!(run("rust", other, 101)["failures"], json!([]));
        }
        let damaged = b"running 1 test\n\xff\na --- FAILED";
        let result = diagnose("rust", damaged, b"", Some(101), true).unwrap();
        assert_eq!(result["failures"], json!([]));
    }

    #[test]
    fn pytest_does_not_mix_fixture_and_test_failures() {
        for (heading, stage) in [
            ("ERROR collecting test_a.py", "collection"),
            ("ERROR at setup of test_a", "setup"),
            ("ERROR at teardown of test_a", "teardown"),
        ] {
            let out = format!("___ {heading} ___\nERROR test_a.py - error\n1 error in 0.01s");
            assert_eq!(run("pytest", &out, 1)["stage"], stage);
        }
        let out = "___ ERROR at teardown of test_b ___\nFAILED x.py::test_a\n\
                   ERROR x.py::test_b\n1 failed, 1 error in 0.14s";
        assert_eq!(run("pytest", out, 1)["stage"], "mixed");
    }

    #[test]
    fn never_assigns_an_ambiguous_traceback() {
        let out = "a.py:1: AssertionError\nFAILED a.py::a\nFAILED a.py::b\n2 failed in 0.01s";
        let result = run("pytest", out, 1);
        assert!(result["failures"][0]["line"].is_null());
        assert!(result["failures"][1]["line"].is_null());
        let out = b"FAILED a.py::a\n1 failed in 0.01s";
        let result = diagnose("pytest", out, b"a.py:42: AssertionError", Some(1), true).unwrap();
        assert!(result["failures"][0]["line"].is_null());
    }

    #[test]
    fn pytest_invocation_errors_survive_a_later_success() {
        let pass = b"1 passed in 0.01s\r\n";
        for message in [
            "ERROR: usage: __main__.py [options] [file_or_dir] [file_or_dir] [...]",
            "ERROR: file or directory not found: missing.py",
            "ERROR: not found: test_widget.py::missing",
        ] {
            let result = diagnose("pytest", pass, message.as_bytes(), Some(0), true).unwrap();
            assert_eq!(result["outcome"], "unknown");
            assert_eq!(result["stage"], "invocation");
            assert_eq!(result["diagnostic"], message);
            assert_eq!(result["summary"], "1 passed in 0.01s");
            assert_eq!(result["unconfirmed"], json!(["conflicting_evidence"]));
            let alone = diagnose("pytest", b"", message.as_bytes(), Some(4), true).unwrap();
            assert_eq!(alone["outcome"], "reported_failures");
            assert_eq!(alone["summary"], message);
        }
        let log = b"ERROR: simulated network error";
        let control = diagnose("pytest", pass, log, Some(0), true).unwrap();
        assert_eq!(control["outcome"], "reported_passes");
    }

    #[test]
    fn mixed_pytest_log_keeps_intact_lines_without_guessing_across_gaps() {
        let out = b"first.py:7: AssertionError\r\nFAILED first.py::test_one\r\n\
                    second.py:9: AssertionError\r\n\xd6\xd0\xce\xc4\r\n\
                    FAILED broken.py::test_\xff - bad name\r\n\
                    FAILED second.py::test_two\r\n2 failed in 0.12s\r\n";
        let result = diagnose("pytest", out, b"", Some(1), true).unwrap();
        assert_eq!(result["outcome"], "unknown");
        assert_eq!(result["stage"], "test");
        assert_eq!(result["summary"], "2 failed in 0.12s");
        assert_eq!(result["unconfirmed"], json!(["invalid_utf8"]));
        assert_eq!(
            result["failures"],
            json!([
                {"name":"first.py::test_one","file":"first.py","line":7},
                {"name":"second.py::test_two","file":"second.py","line":null}
            ])
        );
    }

    #[test]
    fn rust_build_and_panic_locations_cannot_cross_bad_lines() {
        let out = b"test a ... FAILED\n\xff\nthread 'a' panicked at a.rs:3:7:\n";
        let err = b"error[E0001]: broken\n\xff\n --> wrong.rs:8:2\n\
                    error[E0002]: other\n --> right.rs:15:4\n";
        let result = diagnose("rust", out, err, Some(101), false).unwrap();
        assert_eq!(result["outcome"], "unknown");
        assert_eq!(result["stage"], "mixed");
        assert_eq!(
            result["unconfirmed"],
            json!(["incomplete_output", "invalid_utf8"])
        );
        assert_eq!(
            result["failures"],
            json!([
                {"name":"a","file":null,"line":null},
                {"name":null,"file":"right.rs","line":15}
            ])
        );
    }

    #[test]
    fn partial_utf8_never_turns_a_summary_into_a_pass() {
        for out in [
            &b"\x80\n1 passed in 0.01s"[..],
            b"1 passed in 0.01s\n\xe4\xb8",
            b"\xe4\n\xb8\xad\n1 passed in 0.01s\n",
        ] {
            let result = diagnose("pytest", out, b"", Some(0), true).unwrap();
            assert_eq!(result["outcome"], "unknown");
            assert_eq!(result["summary"], "1 passed in 0.01s");
            assert_eq!(result["unconfirmed"], json!(["invalid_utf8"]));
        }
    }

    #[test]
    fn detail_budget_is_shared_by_disconnected_blocks_and_streams() {
        let out = b"FAILED x.py::a\n\xff\n".repeat(MAX_DETAILS);
        let err = b"FAILED y.py::b\n25 failed in 0.10s\n";
        let result = diagnose("pytest", &out, err, Some(1), true).unwrap();
        assert_eq!(result["failures"].as_array().unwrap().len(), MAX_DETAILS);
        assert_eq!(
            result["unconfirmed"],
            json!(["invalid_utf8", "detail_limit"])
        );
        assert_eq!(result["summary"], "25 failed in 0.10s");
    }

    #[test]
    fn rust_test_and_compiler_failures_are_distinct() {
        let out = b"test tests::a ... FAILED\n\
                    thread 'tests::a' (123) panicked at C:\\src\\lib.rs:28:9:\n\
                    test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s";
        let err = b"error: test failed, to rerun pass --lib";
        let result = diagnose("rust", out, err, Some(101), true).unwrap();
        assert_eq!(result["stage"], "test");
        assert_eq!(result["outcome"], "reported_failures");
        assert_eq!(
            result["failures"][0],
            json!({
                "name": "tests::a", "file": "C:\\src\\lib.rs", "line": 28
            })
        );
        let err =
            b"error[E0308]: mismatched types\n --> src/main.rs:3:4\nerror: could not compile demo";
        let result = diagnose("rust", b"", err, Some(101), true).unwrap();
        assert_eq!(result["stage"], "build");
        assert_eq!(
            result["failures"][0],
            json!({
                "name": null, "file": "src/main.rs", "line": 3
            })
        );
        assert_eq!(result["summary"], "error: could not compile demo");
    }

    #[test]
    fn zero_exit_and_empty_suites_do_not_prove_success() {
        for kind in ["pytest", "rust"] {
            assert_eq!(run(kind, "", 0)["outcome"], "unknown");
        }
        for code in [0, 5] {
            assert_eq!(
                run("pytest", "no tests ran in 0.01s", code)["outcome"],
                "no_tests"
            );
        }
        assert_eq!(run("pytest", "2 skipped in 0.15s", 0)["outcome"], "skipped");
        assert_eq!(run("rust", ZERO, 0)["outcome"], "no_tests");
        assert_eq!(
            run("rust", &ZERO.replace("0 ignored", "1 ignored"), 0)["outcome"],
            "skipped"
        );
        assert_eq!(
            run("rust", &format!("{OK}\n{ZERO}"), 0)["outcome"],
            "unknown"
        );
        assert_eq!(run("rust", OK, 0)["outcome"], "reported_passes");
        assert_eq!(
            run("pytest", "2 passed in 0.15s", 0)["outcome"],
            "reported_passes"
        );
    }

    #[test]
    fn incomplete_or_conflicting_evidence_is_not_positive() {
        for out in [
            "1 xfailed in 0.01s",
            "FAILED a.py::a\n1 passed in 0.01s",
            "collected 0 items\n1 passed in 0.01s",
            "1 passed, 1 skipped in 0.01s",
            "prefix: 1 passed in 0.01s",
            "1 passed in 0.01s\nlater output",
            "\x1b[31m1 passed in 0.01s\x1b[0m",
        ] {
            assert_eq!(run("pytest", out, 0)["outcome"], "unknown");
        }
        for (err, code, complete) in [
            (&b""[..], Some(0), false),
            (b"", None, true),
            (b"", Some(1), true),
            (b"\xff", Some(0), true),
            (b"error: could not compile demo", Some(0), true),
        ] {
            let result = diagnose("rust", OK.as_bytes(), err, code, complete).unwrap();
            assert_eq!(result["outcome"], "unknown");
            assert!(!result["unconfirmed"].as_array().unwrap().is_empty());
        }
        assert!(diagnose("cargo", b"", b"", Some(0), true).is_err());
    }
}
