//! Quote a few source lines, retaining their original byte positions.
//! Unlike a Failure, a quote makes no association between two observations.
use super::{number, pytest_node, rust_location};
use serde::Serialize;
use serde_json::{json, Value};

pub(super) const MAX_BYTES: usize = 768;
pub(super) const PER_KIND: usize = 3;
pub(super) const KIND_BYTES: usize = 1024;

#[derive(Serialize)]
struct Quote<'a> {
    stream: &'static str,
    offset: u64,
    length: usize,
    kind: &'static str,
    text: &'a str,
}

#[derive(Default)]
pub(super) struct Quotes<'a>(Vec<Quote<'a>>);

fn compiler_error(line: &str) -> bool {
    line.starts_with("error: ") || line.starts_with("error[")
}

fn pytest_detail(line: &str) -> bool {
    if let Some(tail) = line.strip_prefix("FAILED ") {
        return pytest_node(tail, true).is_some();
    }
    if let Some(tail) = line.strip_prefix("ERROR ") {
        return pytest_node(tail, false).is_some();
    }
    line.starts_with("ERROR: usage: ")
        || line.starts_with("ERROR: file or directory not found: ")
        || line.starts_with("ERROR: not found: ")
}

fn pytest_location(line: &str) -> Option<&str> {
    let (file, suffix) = line.split_once(".py:")?;
    let (row, detail) = suffix.split_once(':')?;
    (!file.trim().is_empty() && number(row)? > 0).then_some(detail)
}

fn pytest_trailer(line: &str) -> bool {
    // A short frame or a one-line assertion begins a new excerpt.
    pytest_location(line).is_some_and(|s| !s.starts_with(" in ") && !s.starts_with(" assert "))
}

// --tb=line prints the assertion at the location. --tb=short prints
// the source and assertion message immediately below it. Keep all three
// rows together or let the ordinary E-line rule handle the message alone.
fn pytest_assertion(text: &str) -> Option<&str> {
    let assertion = |s: &str| {
        s.strip_prefix("assert ")
            .is_some_and(|expr| !expr.trim().is_empty())
    };
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    let detail = pytest_location(first)?.strip_prefix(' ')?;
    let quote = if assertion(detail) {
        first
    } else {
        let name = detail.strip_prefix("in ")?;
        let source = lines.next()?;
        let message = lines.next()?;
        if name.trim().is_empty()
            || !assertion(source.strip_prefix("    ")?.trim_start())
            || !assertion(message.strip_prefix("E   ")?)
        {
            return None;
        }
        &text[..first.len() + source.len() + message.len()]
    };
    let quote = quote.trim_end_matches(['\r', '\n']);
    (quote.len() <= MAX_BYTES).then_some(quote)
}

// Only accept immediate neighbours within an already validated block. Include
// the original line separators between rows, but not the final line ending.
pub(super) fn excerpt(text: &str, pytest: bool) -> Option<(&'static str, &str)> {
    let mut rows = text.lines();
    let first = rows.next()?;
    let line = first.trim();
    let (kind, extra) = if pytest {
        if pytest_detail(line) {
            ("pytest_failure", 0)
        } else if first.starts_with("E   ") {
            let extra = match rows.next() {
                Some(row) if pytest_trailer(row) => 1,
                Some("") if rows.next().is_some_and(pytest_trailer) => 2,
                _ => 0,
            };
            ("pytest_message", extra)
        } else {
            return Some(("pytest_message", pytest_assertion(text)?));
        }
    } else if compiler_error(line) {
        let next = rows.next()?.trim().strip_prefix("--> ")?;
        rust_location(next)?;
        ("rust_compiler", 1)
    } else if line.starts_with("thread '") {
        rust_location(line.rsplit_once(" panicked at ")?.1)?;
        let count = match rows.next() {
            Some(message) if message.starts_with("assertion ") => {
                if rows
                    .next()
                    .is_some_and(|v| v.trim_start().starts_with("left: "))
                    && rows
                        .next()
                        .is_some_and(|v| v.trim_start().starts_with("right: "))
                {
                    3
                } else {
                    1
                }
            }
            Some(message) if !message.trim().is_empty() => 1,
            _ => 0,
        };
        ("rust_panic", count)
    } else {
        return None;
    };
    let mut length = first.len();
    let mut used = 0;
    for raw in text.split_inclusive('\n').take(1 + extra) {
        let end = used + raw.trim_end_matches(['\r', '\n']).len();
        used += raw.len();
        if end > MAX_BYTES {
            break;
        }
        length = end;
    }
    (length <= MAX_BYTES).then(|| (kind, &text[..length]))
}

impl<'a> Quotes<'a> {
    // Reserve space for both kinds on each pipe, even in a noisy traceback.
    pub(super) fn collect(&mut self, text: &'a str, pytest: bool, stdout: bool, base: u64) {
        let stream = if stdout { "stdout" } else { "stderr" };
        let mut at = 0;
        let mut covered = 0;
        for raw in text.split_inclusive('\n') {
            // Do not spend another quote on a short traceback's E line.
            if at < covered {
                at += raw.len();
                continue;
            }
            if let Some((kind, text)) = excerpt(&text[at..], pytest) {
                let same = self
                    .0
                    .iter()
                    .filter(|q| q.stream == stream && q.kind == kind);
                if same.clone().count() < PER_KIND
                    && same.map(|q| q.length).sum::<usize>() + text.len() <= KIND_BYTES
                {
                    if pytest {
                        covered = at + text.len();
                    }
                    self.0.push(Quote {
                        stream,
                        kind,
                        text,
                        offset: base + at as u64,
                        length: text.len(),
                    });
                }
            }
            at += raw.len();
        }
    }

    pub(super) fn write(self, dest: &mut Value) {
        if !self.0.is_empty() {
            dest["evidence"] = json!(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::diagnose;
    use serde_json::json;

    #[test]
    fn compiler_and_panic_keep_distinct_pipe_offsets_and_crlf() {
        let stdout = "x\nthread 'p' (21) panicked at src/文.rs:2:4:\r\nassertion `left == right` failed\r\n  left: 8\r\n right: 7\r\nnext\n";
        let stderr = "文\nerror[E0308]: type mismatch\r\n  --> C:\\工作 目录\\a.rs:7:3\r\n";
        let d = diagnose(
            "rust",
            stdout.as_bytes(),
            stderr.as_bytes(),
            Some(101),
            true,
        )
        .unwrap();
        let e = d["evidence"].as_array().unwrap();
        assert_eq!(e.len(), 2);
        for (row, pipe, raw, start, expected) in [
            (&e[0], "stdout", stdout, 2, " right: 7"),
            (&e[1], "stderr", stderr, 4, "a.rs:7:3"),
        ] {
            assert_eq!(row["stream"], pipe);
            assert_eq!(row["offset"], start);
            let end = start + row["length"].as_u64().unwrap() as usize;
            assert_eq!(row["text"], &raw[start..end]);
            assert!(raw[start..end].ends_with(expected));
        }
    }

    #[test]
    fn excerpts_are_bounded_and_do_not_connect_broken_rows() {
        let raw = b"error[E0111]: test\n\xff\n  --> x.rs:5:4\nthread 'p' panicked at x.rs:3:5:\n\x1b[0m\nassertion failed";
        let d = diagnose("rust", raw, b"", Some(1), true).unwrap();
        let e = &d["evidence"][0];
        assert_eq!(e["text"], "thread 'p' panicked at x.rs:3:5:");
        assert_eq!(
            e["offset"],
            raw.windows(7).position(|s| s == b"thread ").unwrap()
        );
        assert!(d["evidence"][1].is_null());
        let raw = format!(
            "E   {}\n{}",
            "x".repeat(800),
            "E   失败\nFAILED a.py::test_a - assertion\n".repeat(80)
        );
        let d = diagnose("pytest", raw.as_bytes(), b"", Some(1), true).unwrap();
        assert_eq!(d["evidence"].as_array().unwrap().len(), 6);
        assert_eq!(
            d["evidence"][0],
            json!({"kind":"pytest_message","text":"E   失败","length":10,"offset":805,"stream":"stdout"})
        );
        assert_eq!(d["outcome"], "unknown");
    }

    #[test]
    fn pytest_short_and_line_quotes_retain_offsets_without_promoting_failures() {
        let short = "test_invoice.py:8: in test_invoice\r\n    assert actual == wanted\r\nE   assert 40091 == 40062";
        let line = r"D:\项目 folder\test_invoice.py:8: assert 40091 == 40062";
        let raw = format!("文\nE   previous\n{short}\r\n{line}");
        let d = diagnose("pytest", raw.as_bytes(), b"", Some(1), true).unwrap();
        assert_eq!(d["outcome"], "unknown");
        assert_eq!(d["failures"], json!([]));
        let quotes = d["evidence"].as_array().unwrap();
        assert_eq!(quotes.len(), 3);
        for (quote, text) in quotes.iter().zip(["E   previous", short, line]) {
            assert_eq!(quote["kind"], "pytest_message");
            assert_eq!(quote["offset"], raw.find(text).unwrap());
            assert_eq!(quote["length"], text.len());
            assert_eq!(quote["text"], text);
        }
        let ok = format!("{short}\n{line}\n1 passed in 0.12s\n");
        let d = diagnose("pytest", ok.as_bytes(), b"", Some(0), true).unwrap();
        assert_eq!(d["outcome"], "reported_passes");
        assert!(d.get("evidence").is_none());
    }

    #[test]
    fn pytest_requires_positive_locations_and_complete_assertions() {
        for text in [
            ".py:9: assert x",
            "a.py:0: assert x",
            "a.py:-1: assert x",
            "a.py:4294967296: assert x",
            "a.py:3: assert ",
            "a.py:3: assertion text",
            "a.py:3: in \n    assert x\nE   assert False",
            "a.py:3: in f\n    raise RuntimeError()\nE   assert False",
            "a.py:3: in f\n    assert x\nE   RuntimeError",
            "a.py:3: in f\n    assert x\n\nE   assert False",
            "a.py:3: in f\n    assert x",
        ] {
            assert!(super::excerpt(text, true).is_none(), "{text:?}");
        }
        let short = "x.py:1: in f\n    assert x\nE   assert ";
        let exact = format!("{short}{}", "a".repeat(super::MAX_BYTES - short.len()));
        assert_eq!(super::excerpt(&exact, true).unwrap().1, exact);
        assert!(super::excerpt(&(exact + "b"), true).is_none());
    }

    #[test]
    fn a_quote_cannot_create_a_verdict() {
        let raw = b"E   a log message\n1 passed in 0.12s\n";
        let d = diagnose("pytest", raw, b"", Some(0), true).unwrap();
        assert!(d.get("evidence").is_none());
        assert_eq!(d["outcome"], "reported_passes");
        let d = diagnose("pytest", raw, b"", Some(1), true).unwrap();
        assert_eq!(d["outcome"], "unknown");
        assert_eq!(d["evidence"][0]["text"], "E   a log message");
    }
}
