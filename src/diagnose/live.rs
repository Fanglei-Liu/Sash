//! Optional capture while draining a pipe. Keep exact, whole failure excerpts
//! even if the ordinary prefix and rolling tail will miss those lines.
use super::excerpts::{excerpt, KIND_BYTES, MAX_BYTES, PER_KIND};
use crate::run::Framework;

pub(crate) const RESERVE: usize = 2 * KIND_BYTES;

pub(crate) fn valid(rows: &[Fragment], mut start: u64, end: u64) -> bool {
    if rows.len() > 2 * PER_KIND {
        return false;
    }
    let mut budget = RESERVE;
    for q in rows {
        if q.text.is_empty()
            || q.text.len() > MAX_BYTES.min(budget)
            || q.offset < start
            || q.offset
                .checked_add(q.text.len() as u64)
                .is_none_or(|at| at > end)
            || !matches!(
                q.kind.as_str(),
                "rust_compiler" | "rust_panic" | "pytest_failure" | "pytest_message"
            )
        {
            return false;
        }
        start = q.end();
        budget -= q.text.len();
    }
    true
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Fragment {
    pub offset: u64,
    pub text: String,
    pub kind: String,
}

impl Fragment {
    pub fn end(&self) -> u64 {
        self.offset.saturating_add(self.text.len() as u64)
    }
}

pub(crate) struct Collector {
    pytest: bool,
    prefix: u64,
    prefix_lf: Option<u8>,
    start: u64,
    pending: String,
    line: Vec<u8>,
    discard: bool,
    saved: Vec<Fragment>,
}

impl Collector {
    pub fn new(framework: Framework) -> Self {
        Self {
            pytest: matches!(framework, Framework::Pytest),
            prefix: 0,
            prefix_lf: None,
            start: 0,
            pending: String::new(),
            line: Vec::new(),
            discard: false,
            saved: Vec::new(),
        }
    }

    // Start a little before the cut to recognize a quote straddling it.
    // A possible partial line at this earlier boundary is still discarded.
    pub fn record(&mut self, mut bytes: &[u8], mut at: u64, prefix: usize) {
        if bytes.is_empty() {
            return;
        }
        self.prefix = prefix as u64;
        let scan = prefix.saturating_sub(MAX_BYTES + 2);
        if at < scan as u64 {
            let skip = bytes.len().min(scan - at as usize);
            self.discard = bytes[skip - 1] != b'\n';
            bytes = &bytes[skip..];
            at += skip as u64;
        }
        for part in bytes.split_inclusive(|&b| b == b'\n') {
            if self.line.is_empty() && self.pending.is_empty() {
                self.start = at;
            }
            at += part.len() as u64;
            self.discard |= self.line.len() + part.len() > MAX_BYTES + 2;
            if !self.discard {
                self.line.extend_from_slice(part);
            }
            if part.last() != Some(&b'\n') {
                continue;
            }
            let valid = std::str::from_utf8(&self.line).ok().filter(|raw| {
                !self.discard
                    && !raw
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .any(|c| c.is_control() && c != '\t')
            });
            if let Some(row) = valid {
                self.pending.push_str(row);
                // A panic and its compared values span at most four lines.
                if self.pending.lines().take(4).count() == 4 {
                    self.consume();
                }
            } else {
                self.flush();
            }
            self.line.clear();
            self.discard = false;
        }
    }

    fn consume(&mut self) {
        if let Some((kind, text)) = excerpt(&self.pending, self.pytest) {
            // The excerpt itself may fit while the prefix ends between
            // CR and LF. Keep the observed LF so complete_lines sees it.
            if self.start + text.len() as u64 + 1 == self.prefix
                && self.pending[text.len()..].starts_with("\r\n")
            {
                self.prefix_lf = Some(self.pending.as_bytes()[text.len() + 1]);
            }
            let same = self.saved.iter().filter(|q| q.kind == kind);
            if self.start + text.len() as u64 >= self.prefix
                && self
                    .saved
                    .last()
                    .is_none_or(|prev| prev.end() <= self.start)
                && same.clone().count() < PER_KIND
                && same.map(|q| q.text.len()).sum::<usize>()
                    + text.len()
                    + usize::from(self.prefix_lf.is_some())
                    <= KIND_BYTES
            {
                self.saved.push(Fragment {
                    offset: self.start,
                    text: text.into(),
                    kind: kind.into(),
                });
            }
        }
        let end = self.pending.find('\n').expect("whole lines only") + 1;
        self.pending.drain(..end);
        self.start += end as u64;
    }

    fn flush(&mut self) {
        while !self.pending.is_empty() {
            self.consume();
        }
    }

    pub fn finish(mut self, tail_start: u64) -> (Vec<Fragment>, Option<u8>) {
        self.flush();
        // A heading exactly at the cut would be discarded by tail_lines.
        // A matching line starting later belongs to the ordinary tail.
        self.saved.retain(|q| q.offset <= tail_start);
        (self.saved, self.prefix_lf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(
        b: &[u8],
        framework: Framework,
        prefix: usize,
        tail: usize,
        chunk: usize,
    ) -> Vec<Fragment> {
        let mut scanner = Collector::new(framework);
        let mut at = 0;
        for data in b.chunks(chunk) {
            scanner.record(data, at, prefix);
            at += data.len() as u64;
        }
        let end = at - tail as u64;
        let (rows, _) = scanner.finish(end);
        assert!(valid(&rows, 0, at));
        for row in &rows {
            assert_eq!(
                &b[row.offset as usize..row.end() as usize],
                row.text.as_bytes()
            );
        }
        rows
    }

    #[test]
    fn exact_windows_across_every_chunk_size_and_incomplete_edges() {
        let first = "E   assert '甲' == '乙'\r\n\r\nsrc/测试.py:37: AssertionError";
        let last = "FAILED src/测试.py::test_a - assertion";
        let text = format!("xFAILED x.py::fake\n{first}\r\n{last}\r\nE   tail\nE   partial");
        let tail = "E   tail\nE   partial".len();
        for chunk in 1..=text.len() {
            let rows = collect(text.as_bytes(), Framework::Pytest, 1, tail, chunk);
            assert_eq!(
                rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(),
                [first, last, "E   tail"]
            );
        }
        let rows = collect(text.as_bytes(), Framework::Pytest, 1, 0, 1);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2].text, "E   tail");
    }

    #[test]
    fn pytest_short_and_line_survive_chunk_and_prefix_cuts() {
        let short = "测试.py:8: in test_invoice\r\n    assert x == y\r\nE   assert 1 == 2";
        let line = r"D:\project path\test_b.py:80: assert 3 == 5";
        let data = format!("noise\n{short}\r\n{line}\nend\n");
        for chunk in 1..=data.len() {
            let rows = collect(data.as_bytes(), Framework::Pytest, 20, 4, chunk);
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].text, short);
            assert_eq!(rows[1].text, line);
        }
    }

    #[test]
    fn pytest_does_not_join_short_frames_across_damaged_or_oversized_lines() {
        for gap in [vec![0xff], vec![0x1b], vec![b'x'; 1024]] {
            let mut data = b"a.py:10: in test_a\n    assert ok\n".to_vec();
            data.extend(gap);
            data.extend_from_slice(b"\nE   assert False\na.py:11: assert incomplete");
            let rows = collect(&data, Framework::Pytest, 0, 0, 1);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].text, "E   assert False");
        }
    }

    #[test]
    fn no_join_after_damage_or_unbounded_line() {
        let mut data = b"error[E0011]: one\r\n\xff\r\n --> wrong.rs:8:5\nerror: second\n".to_vec();
        data.extend(vec![b'z'; 64000]);
        data.extend_from_slice(b"thread 'fake' panicked at bad.rs:2:3:\n --> wrong.rs:9:2\n");
        let quote =
            "thread 'real' panicked at src/lib.rs:2:5:\nassertion failed\n  left: 12\n right: 16";
        data.extend_from_slice(quote.as_bytes());
        data.push(b'\n');
        for n in [1, 127, 769, 1024, 32768, data.len()] {
            let rows = collect(&data, Framework::Rust, 0, 0, n);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].text, quote);
        }
    }

    #[test]
    fn repeated_errors_cannot_consume_another_kinds_budget() {
        let input = format!(
            "{}{}",
            format!("E   {}\n", "a".repeat(520)).repeat(300),
            "FAILED x.py::test_x - assertion\n".repeat(300)
        );
        let rows = collect(input.as_bytes(), Framework::Pytest, 0, 0, 32768);
        assert_eq!(
            rows.iter().filter(|q| q.kind == "pytest_message").count(),
            1
        );
        assert_eq!(
            rows.iter().filter(|q| q.kind == "pytest_failure").count(),
            PER_KIND
        );
        assert!(rows.iter().map(|q| q.text.len()).sum::<usize>() <= RESERVE);
    }

    #[test]
    fn malformed_saved_ranges_are_rejected() {
        let sample = |offset| Fragment {
            offset,
            kind: "pytest_message".into(),
            text: "E   fail".into(),
        };
        assert!(valid(&[sample(12), sample(28)], 10, 36));
        assert!(!valid(&[sample(9)], 10, 36));
        assert!(!valid(&[sample(30)], 10, 36));
        assert!(!valid(&[sample(12), sample(15)], 10, 36));
        assert!(!valid(&[sample(u64::MAX - 1)], 0, u64::MAX));
    }
}
