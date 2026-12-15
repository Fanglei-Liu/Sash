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
pub(super) struct Quotes<'a> {
    selected: Vec<Quote<'a>>,
    extra: Vec<Quote<'a>>,
}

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

fn pytest_error(text: &str) -> bool {
    let Some((name, message)) = text.split_once(": ") else {
        return false;
    };
    name.ends_with("Error")
        && name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !message.trim().is_empty()
}

fn pytest_trailer(line: &str) -> bool {
    // Keep an adjacent error location in the original E excerpt. Splitting
    // it would change which later assertions fit the original budget.
    pytest_location(line).is_some_and(|s| !s.starts_with(" in ") && !s.starts_with(" assert "))
}

pub(super) struct Excerpt<'a> {
    pub kind: &'static str,
    pub text: &'a str,
    pub supplement: bool,
}

// --tb=line prints the failure at the location. --tb=short prints
// the source and message immediately below it. Never join separate blocks.
fn pytest_frame(text: &str) -> Option<Excerpt<'_>> {
    let assertion = |s: &str| {
        s.strip_prefix("assert ")
            .is_some_and(|expr| !expr.trim().is_empty())
    };
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    let detail = pytest_location(first)?.strip_prefix(' ')?;
    let (quote, supplement) = if let Some(name) = detail.strip_prefix("in ") {
        let source = lines.next()?;
        let message = lines.next()?;
        let code = source.strip_prefix("    ")?.trim();
        let error = message.strip_prefix("E   ")?;
        let exception = pytest_error(error);
        if name.trim().is_empty()
            || code.is_empty()
            || !(exception || (assertion(code) && assertion(error)))
        {
            return None;
        }
        (
            &text[..first.len() + source.len() + message.len()],
            exception,
        )
    } else if assertion(detail) {
        (first, false)
    } else if pytest_error(detail) {
        (first, true)
    } else {
        return None;
    };
    let quote = quote.trim_end_matches(['\r', '\n']);
    (quote.len() <= MAX_BYTES).then_some(Excerpt {
        kind: "pytest_message",
        text: quote,
        supplement,
    })
}

// Only accept immediate neighbours within an already validated block. Include
// the original line separators between rows, but not the final line ending.
pub(super) fn excerpt(text: &str, pytest: bool) -> Option<Excerpt<'_>> {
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
            return pytest_frame(text);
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
    (length <= MAX_BYTES).then(|| Excerpt {
        kind,
        text: &text[..length],
        supplement: false,
    })
}

// Live fragments own their bytes, while ordinary excerpts borrow a saved
// block. Give both the same second pass over at most three candidates per
// stream. Preserve the original selection, including any later assertions.
// An exception can extend its own E line backward, or use a free slot.
pub(super) fn supplement<T>(
    selected: &mut Vec<T>,
    candidates: Vec<T>,
    budget: usize,
    view: impl Fn(&T) -> (&'static str, &str, u64, &str),
    trim_head: impl Fn(&mut T, usize),
) {
    'candidate: for extra in candidates {
        let (pipe, _, start, text) = view(&extra);
        let end = start + text.len() as u64;
        let mut used = text.len();
        let mut count = 1;
        let mut extend = None;
        for (i, row) in selected.iter().enumerate() {
            let (stream, kind, at, old) = view(row);
            if pipe != stream {
                continue;
            }
            let last = at + old.len() as u64;
            if start < last && at < end {
                if at <= start || !old.starts_with("E   ") {
                    continue 'candidate;
                }
                if last == end {
                    extend = Some((i, 0));
                    continue;
                }
                // An E excerpt may also contain the next one-line error.
                // Split it only if both independent locations will fit.
                let Some((first, next)) = old.split_once('\n') else {
                    continue 'candidate;
                };
                let next = next.trim_start_matches(['\r', '\n']);
                if at + first.trim_end_matches('\r').len() as u64 != end
                    || !pytest_location(next)
                        .and_then(|s| s.strip_prefix(' '))
                        .is_some_and(pytest_error)
                {
                    continue 'candidate;
                }
                used += next.len();
                count += 1;
                extend = Some((i, old.len() - next.len()));
                continue;
            }
            if kind == "pytest_message" {
                count += 1;
                used += old.len();
            }
        }
        if count <= PER_KIND && used <= budget {
            if let Some((i, skip)) = extend {
                if skip == 0 {
                    selected[i] = extra;
                } else {
                    trim_head(&mut selected[i], skip);
                    selected.insert(i, extra);
                }
            } else {
                let i = selected.partition_point(|row| {
                    let (stream, _, at, _) = view(row);
                    (stream == "stderr", at) < (pipe == "stderr", start)
                });
                selected.insert(i, extra);
            }
        }
    }
}

impl<'a> Quotes<'a> {
    // Reserve space for both kinds on each pipe, even in a noisy traceback.
    pub(super) fn collect(&mut self, text: &'a str, pytest: bool, stdout: bool, base: u64) {
        let stream = if stdout { "stdout" } else { "stderr" };
        let mut at = 0;
        let mut covered = 0;
        for raw in text.split_inclusive('\n') {
            let current = at;
            at += raw.len();
            if current < covered {
                continue;
            }
            let Some(Excerpt {
                kind,
                text,
                supplement,
            }) = excerpt(&text[current..], pytest)
            else {
                continue;
            };
            let row = Quote {
                stream,
                kind,
                text,
                offset: base + current as u64,
                length: text.len(),
            };
            if supplement {
                if self.extra.iter().filter(|q| q.stream == stream).count() < PER_KIND {
                    self.extra.push(row);
                }
                // Still let the original message compete for a slot on its own.
                continue;
            }
            let same = self
                .selected
                .iter()
                .filter(|q| q.stream == stream && q.kind == kind);
            if same.clone().count() < PER_KIND
                && same.map(|q| q.length).sum::<usize>() + text.len() <= KIND_BYTES
            {
                if pytest {
                    covered = current + text.len();
                }
                self.selected.push(row);
            }
        }
    }

    pub(super) fn write(mut self, dest: &mut Value) {
        supplement(
            &mut self.selected,
            self.extra,
            KIND_BYTES,
            |q| (q.stream, q.kind, q.offset, q.text),
            |q, n| {
                q.text = &q.text[n..];
                q.offset += n as u64;
                q.length -= n;
            },
        );
        if !self.selected.is_empty() {
            dest["evidence"] = json!(self.selected);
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
        assert_eq!(super::excerpt(&exact, true).unwrap().text, exact);
        assert!(super::excerpt(&(exact + "b"), true).is_none());
    }

    #[test]
    fn short_and_single_line_exceptions_keep_their_original_positions() {
        let short = "计算.py:12: in test_config\r\n    data['id']\r\nE   KeyError: 'id'";
        let line = r"C:\a b\test_b.py:20: RuntimeError: cleanup";
        let prior = "E   other failure";
        let first = format!("{prior}\n---\n{line}\n{short}\n");
        let second = format!("{short}\r\n{line}\n");
        let d = diagnose(
            "pytest",
            first.as_bytes(),
            second.as_bytes(),
            Some(1),
            false,
        )
        .unwrap();
        assert_eq!(d["outcome"], "unknown");
        let rows = d["evidence"].as_array().unwrap();
        assert_eq!(rows.len(), 5);
        for (q, (pipe, raw, want)) in rows.iter().zip([
            ("stdout", &first, prior),
            ("stdout", &first, line),
            ("stdout", &first, short),
            ("stderr", &second, short),
            ("stderr", &second, line),
        ]) {
            assert_eq!(q["text"], want);
            assert_eq!(q["stream"], pipe);
            assert_eq!(q["kind"], "pytest_message");
            assert_eq!(q["offset"], raw.find(want).unwrap());
            assert_eq!(q["length"], want.len());
        }
        let ok = format!("{short}\n{line}\n1 passed in 0.12s\n");
        let d = diagnose("pytest", ok.as_bytes(), b"", Some(0), true).unwrap();
        assert_eq!(d["outcome"], "reported_passes");
        assert!(d.get("evidence").is_none());
    }

    #[test]
    fn exceptions_require_a_location_and_nonempty_error_message() {
        for s in [
            "a.py:1: in f\n    \nE   KeyError: nope",
            "a.py:1: in f\n    lookup()\n\nE   KeyError: nope",
            "a.py:1: in f\nlookup()\nE   KeyError: nope",
            "a.py:0: ValueError: wrong",
            "a.py:2: RuntimeError: ",
            "a.py:2: x Error: nope",
            "a.py:2: NameError",
            "a.py:2: notAnError: log",
            "a.py:2: NotError!: log",
            "a.py:2: in f\n    call()\nE   assert False",
        ] {
            assert!(super::excerpt(s, true).is_none(), "{s:?}");
        }
        let title = "a.py:1: in f\n    call()\nE   ValueError: ";
        let exact = format!("{title}{}", "z".repeat(super::MAX_BYTES - title.len()));
        assert_eq!(super::excerpt(&exact, true).unwrap().text, exact);
        assert!(super::excerpt(&(exact + "!"), true).is_none());
    }

    #[test]
    fn added_error_locations_cannot_displace_assertions_or_e_lines() {
        let assertion = format!("s.py:17: assert {}", "x".repeat(600));
        let error = "E   ValueError: unsupported";
        let long = format!(
            "s.py:4: in test_f\n    {}\n{error}\n{assertion}\n",
            "f".repeat(600)
        );
        let d = diagnose("pytest", long.as_bytes(), b"", Some(1), true).unwrap();
        assert_eq!(d["evidence"].as_array().unwrap().len(), 2);
        assert_eq!(d["evidence"][0]["text"], error);
        assert_eq!(d["evidence"][1]["text"], assertion);
        let mut data = b"s.py:6: KeyError: missing\n".repeat(12);
        data.extend_from_slice(b"\xff\n");
        data.extend_from_slice(assertion.as_bytes());
        let d = diagnose("pytest", &data, b"", Some(1), true).unwrap();
        assert_eq!(d["evidence"].as_array().unwrap().len(), 3);
        assert_eq!(d["evidence"][2]["text"], assertion);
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
