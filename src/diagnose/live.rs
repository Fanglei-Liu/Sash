//! Optional capture while draining a pipe. Keep exact, whole failure excerpts
//! even if the ordinary prefix and rolling tail will miss those lines.
use super::excerpts::{excerpt, supplement, Excerpt, KIND_BYTES, MAX_BYTES, PER_KIND};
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
    deferred_lf: bool,
    start: u64,
    pending: String,
    line: Vec<u8>,
    discard: bool,
    saved: Vec<Fragment>,
    extra: Vec<Fragment>,
    headings: Vec<Fragment>,
    heading_lf: bool,
}

impl Collector {
    pub fn new(framework: Framework) -> Self {
        Self {
            pytest: matches!(framework, Framework::Pytest),
            prefix: 0,
            prefix_lf: None,
            deferred_lf: false,
            start: 0,
            pending: String::new(),
            line: Vec::new(),
            discard: false,
            saved: Vec::new(),
            extra: Vec::new(),
            headings: Vec::new(),
            heading_lf: false,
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
        if let Some(Excerpt {
            kind,
            text,
            supplement,
        }) = excerpt(&self.pending, self.pytest)
        {
            // The excerpt itself may fit while the prefix ends between
            // CR and LF. Keep the observed LF so complete_lines sees it.
            if self.start + text.len() as u64 + 1 == self.prefix
                && self.pending[text.len()..].starts_with("\r\n")
            {
                if supplement {
                    self.deferred_lf = true;
                } else {
                    self.prefix_lf = Some(b'\n');
                }
            }
            if self.start + text.len() as u64 >= self.prefix
                && self
                    .saved
                    .last()
                    .is_none_or(|prev| prev.end() <= self.start)
            {
                let target = if supplement {
                    &mut self.extra
                } else {
                    &mut self.saved
                };
                let same = target.iter().filter(|q| q.kind == kind);
                if same.clone().count() < PER_KIND
                    && (supplement
                        || same.map(|q| q.text.len()).sum::<usize>()
                            + text.len()
                            + usize::from(self.prefix_lf.is_some())
                            <= KIND_BYTES)
                {
                    target.push(Fragment {
                        offset: self.start,
                        text: text.into(),
                        kind: kind.into(),
                    });
                }
            }
        } else if self.pytest && self.pending.starts_with("__") {
            // Keep the original banner. The later ERROR node alone cannot
            // distinguish fixture setup from teardown.
            let text = self.pending.lines().next().expect("whole lines only");
            if text.len() <= MAX_BYTES
                && text.ends_with("__")
                && super::pytest_heading(text).is_some()
            {
                let end = self.start + text.len() as u64;
                if end + 1 == self.prefix && self.pending[text.len()..].starts_with("\r\n") {
                    self.heading_lf = true;
                } else if end >= self.prefix && self.headings.len() < PER_KIND {
                    self.headings.push(Fragment {
                        offset: self.start,
                        text: text.into(),
                        kind: "pytest_failure".into(),
                    });
                }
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
        self.extra.retain(|q| q.offset <= tail_start);
        // A new one-line exception can end on the CR at the prefix cut.
        // Its LF must not displace an assertion from either existing budget.
        if self.deferred_lf && self.saved.iter().map(|q| q.text.len()).sum::<usize>() < RESERVE {
            self.prefix_lf = Some(b'\n');
        }
        supplement(
            &mut self.saved,
            self.extra,
            KIND_BYTES - usize::from(self.prefix_lf.is_some()),
            |q| ("pipe", q.kind.as_str(), q.offset, q.text.as_str()),
            |q, n| {
                q.text.drain(..n);
                q.offset += n as u64;
            },
        );
        // Splitting an adjacent one-line failure can move it into the tail.
        self.saved.retain(|q| q.offset <= tail_start);
        // Give existing failures and exception locations first choice of
        // the budget, even if the banner appeared earlier in the stream.
        if self.heading_lf && self.saved.iter().map(|q| q.text.len()).sum::<usize>() < RESERVE {
            self.prefix_lf = Some(b'\n');
        }
        for heading in self.headings {
            let failures = self.saved.iter().filter(|q| q.kind == "pytest_failure");
            if heading.offset <= tail_start
                && failures.clone().count() < PER_KIND
                && failures.map(|q| q.text.len()).sum::<usize>()
                    + heading.text.len()
                    + usize::from(self.prefix_lf.is_some())
                    <= KIND_BYTES
                && self
                    .saved
                    .iter()
                    .all(|q| q.end() <= heading.offset || heading.end() <= q.offset)
            {
                let i = self.saved.partition_point(|q| q.offset < heading.offset);
                self.saved.insert(i, heading);
            }
        }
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
    fn pytest_error_positions_survive_chunk_boundaries_without_crossing_damage() {
        let short = "src/数据.py:9: in test_value\r\n    row['price']\r\nE   KeyError: 'price'";
        let line = "src/read.py:7: RuntimeError: offline";
        let data = format!("{short}\r\n{line}\npartial.py:1: ValueError: unfinished");
        for chunk in 1..=data.len() {
            let rows = collect(data.as_bytes(), Framework::Pytest, 13, 3, chunk);
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].text, short);
            assert_eq!(rows[1].text, line);
        }
        for gap in [vec![0xff], vec![0x1b], vec![b'x'; 1024]] {
            let mut data = b"f.py:2: in test_price\n    row['price']\n".to_vec();
            data.extend(gap);
            data.extend_from_slice(b"\nE   KeyError: 'price'\n");
            let rows = collect(&data, Framework::Pytest, 0, 0, 1);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].text, "E   KeyError: 'price'");
        }
    }

    #[test]
    fn live_error_locations_use_only_spare_slots_and_bytes() {
        let assertion = format!("s.py:12: assert {}", "x".repeat(600));
        let code = "lookup".repeat(100);
        let error = "E   RuntimeError: missing";
        let mixed = format!("s.py:4: in f\n    {code}\n{error}\n{assertion}\n");
        let rows = collect(mixed.as_bytes(), Framework::Pytest, 0, 0, 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text, error);
        assert_eq!(rows[1].text, assertion);
        let line = "s.py:6: KeyError: missing\n";
        let repeated = format!("{}{assertion}\n", line.repeat(20));
        let rows = collect(repeated.as_bytes(), Framework::Pytest, 0, 0, 3);
        assert_eq!(rows.len(), PER_KIND);
        assert_eq!(rows[2].text, assertion);
        assert!(rows.iter().map(|q| q.text.len()).sum::<usize>() <= KIND_BYTES);
    }

    #[test]
    fn supplement_at_crlf_cut_never_reserves_space_ahead_of_existing_messages() {
        let extra = "a.py:1: RuntimeError: first\r\n";
        let row = "a.py:2: assert ";
        let assertion = format!("{row}{}", "x".repeat(KIND_BYTES / 2 - row.len()));
        let input = format!("{extra}{assertion}\n{assertion}\nnoise\n");
        for chunk in [1, 17, 900, input.len()] {
            let mut collector = Collector::new(Framework::Pytest);
            for (i, bytes) in input.as_bytes().chunks(chunk).enumerate() {
                collector.record(bytes, (i * chunk) as u64, extra.len() - 1);
            }
            let (rows, lf) = collector.finish(input.len() as u64);
            assert_eq!(rows.len(), 2);
            assert!(rows.iter().all(|q| q.text == assertion));
            assert_eq!(lf, Some(b'\n'));
        }
        let name = "FAILED a.py::test_error - ";
        let failure = format!("{name}{}", "y".repeat(KIND_BYTES / 2 - name.len()));
        let both = format!("{input}{failure}\n{failure}\n");
        let mut collector = Collector::new(Framework::Pytest);
        collector.record(both.as_bytes(), 0, extra.len() - 1);
        let (rows, lf) = collector.finish(both.len() as u64);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows.iter().map(|q| q.text.len()).sum::<usize>(), RESERVE);
        assert_eq!(lf, None);
    }

    #[test]
    fn adjacent_e_and_location_keep_the_original_assertion_budget() {
        let first = format!("E   first\na.py:1: ValueError: {}", "a".repeat(640));
        let data = format!(
            "{first}\nE   {}\na.py:2: assert x\na.py:3: assert y\n",
            "b".repeat(400)
        );
        let rows = collect(data.as_bytes(), Framework::Pytest, 0, 0, 23);
        assert_eq!(
            rows.iter().map(|q| q.text.as_str()).collect::<Vec<_>>(),
            [first.as_str(), "a.py:2: assert x", "a.py:3: assert y"]
        );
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
    fn pytest_headings_use_only_unclaimed_failure_slots_and_bytes() {
        let heading = "___ ERROR at teardown of test_清理 ___";
        let failed = "FAILED t.py::test_one";
        let error = "ERROR t.py::test_two";
        let repeated = format!("{heading}\r\n").repeat(20);
        let input = format!("{repeated}{failed}\n{error}\n");
        for chunk in [1, 13, input.len()] {
            let rows = collect(input.as_bytes(), Framework::Pytest, 0, 0, chunk);
            assert_eq!(
                rows.iter().map(|q| q.text.as_str()).collect::<Vec<_>>(),
                [heading, failed, error]
            );
        }
        let full = format!("{input}FAILED t.py::test_three\n");
        let rows = collect(full.as_bytes(), Framework::Pytest, 0, 0, 1);
        assert_eq!(rows.len(), PER_KIND);
        assert!(rows.iter().all(|q| q.text != heading));

        let row = format!("{failed} - ");
        let wide = format!("{row}{}", "x".repeat(KIND_BYTES / 2 - row.len()));
        let input = format!("{heading}\n{wide}\n{wide}\n");
        let rows = collect(input.as_bytes(), Framework::Pytest, 0, 0, 17);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|q| q.text == wide));
    }

    #[test]
    fn pytest_headings_require_complete_plain_banners_on_the_right_framework() {
        let invalid = format!(
            "__ ERROR at setup of {} __\n__ ERROR at setup of x\n__ ERROR test_a __\n\
             __ ERROR at setup of y\u{1b} __\n__ ERROR at teardown of z __",
            "x".repeat(MAX_BYTES)
        );
        assert!(collect(invalid.as_bytes(), Framework::Pytest, 0, 0, 7).is_empty());
        let raw = b"__ ERROR collecting x.py __\n";
        assert!(collect(raw, Framework::Rust, 0, 0, 1).is_empty());
        let mut bad = raw.to_vec();
        bad[20] = 0xff;
        assert!(collect(&bad, Framework::Pytest, 0, 0, 1).is_empty());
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
