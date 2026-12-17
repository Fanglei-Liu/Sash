//! Literal search in immutable run records. No process is started here.
use super::{read_range, stats, Channel};
use crate::{
    process::{Run, Stream},
    store,
};
use serde_json::{json, Value};
use std::{borrow::Cow, path::Path};

const PER_PIPE: usize = 3;
const BEFORE: usize = 96;
const AFTER: usize = 144;

// A preview boundary can land inside a valid multibyte character. Only
// move it inwards for a real UTF-8 sequence, keeping malformed bytes visible.
fn preview_edge(bytes: &[u8], cut: usize, left: bool) -> usize {
    let mut start = cut.saturating_sub(3);
    for part in bytes[start..(cut + 3).min(bytes.len())].utf8_chunks() {
        let s = part.valid();
        if (start..start + s.len()).contains(&cut) {
            let i = cut - start;
            return start
                + if left {
                    s.ceil_char_boundary(i)
                } else {
                    s.floor_char_boundary(i)
                };
        }
        start += s.len() + part.invalid().len();
    }
    cut
}

// Show the literal's line, bounded on each side of the match start. Both
// offsets refer to raw bytes. A replacement character may change text.len().
fn hit(pipe: &str, base: u64, bytes: &[u8], at: usize, len: usize, eof: bool) -> Value {
    let left = preview_edge(bytes, at.saturating_sub(BEFORE), true);
    let begin = bytes[left..at]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(left, |i| left + i + 1);
    let limit = preview_edge(bytes, (at + AFTER).min(bytes.len()), false);
    let after = (at + len).min(limit);
    let end = bytes[after..limit]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(limit, |i| after + i);
    let clipped_start = if begin == 0 {
        base != 0
    } else {
        bytes[begin - 1] != b'\n'
    };
    let clipped_end = if end == bytes.len() {
        !eof
    } else {
        bytes[end] != b'\n'
    };
    // Keep any CR that actually belongs to the search literal.
    let trim_cr = end > after && bytes.get(end) == Some(&b'\n') && bytes[end - 1] == b'\r';
    let excerpt = &bytes[begin..end - usize::from(trim_cr)];
    let text = String::from_utf8_lossy(excerpt);
    let lossy = matches!(text, Cow::Owned(_));
    json!({
        "stream":pipe, "offset":base + at as u64, "length":len,
        "context_offset":base + begin as u64, "context_length":excerpt.len(),
        "clipped":clipped_start || clipped_end || after < at + len,
        "lossy":lossy, "text":text
    })
}

// A stream retains at most 1 MiB. Read once per contiguous region (including
// adjoining focus quotes), never once per hit. No allocation follows total,
// which may be much larger than the bytes we have.
fn scan(
    stream: &Stream,
    pipe: &str,
    term: &str,
    skip: usize,
    hits: &mut Vec<Value>,
) -> Result<usize, String> {
    const CAP: usize = 1 << 20;
    stream.validate_focus()?;
    let retained = stream.data.len()
        + stream.tail.len()
        + stream.focus.iter().map(|q| q.text.len()).sum::<usize>();
    if retained > CAP
        || retained as u64 > stream.total
        || (stream.complete && retained as u64 != stream.total)
        // Capture folds adjoining ranges into the prefix when no gap remains.
        || (retained as u64 == stream.total && (!stream.tail.is_empty() || !stream.focus.is_empty()))
    {
        return Err("invalid_stream".into());
    }
    let mut next = stream.first_retained();
    let mut count = 0;
    while let Some(base) = next {
        let range = read_range(stream, base, CAP)?;
        next = range.after_gap;
        let bytes = range.page.as_slice();
        let eof = stream.complete && base + bytes.len() as u64 == stream.total;
        // A valid UTF-8 literal cannot span invalid bytes. Match before
        // display decoding so U+FFFD never matches a decoder substitution.
        let mut start = 0;
        for part in bytes.utf8_chunks() {
            let valid = part.valid();
            if valid.len() >= term.len() {
                for (i, _) in valid.match_indices(term) {
                    if count >= skip && count - skip < PER_PIPE {
                        hits.push(hit(pipe, base, bytes, start + i, term.len(), eof));
                    }
                    count += 1;
                }
            }
            start += valid.len() + part.invalid().len();
        }
    }
    Ok(count)
}

pub(super) fn output(
    root: &Path,
    id: &str,
    term: &str,
    selected: Option<Channel>,
    page: usize,
) -> Result<Value, String> {
    if term.is_empty() || term.len() > 4096 {
        return Err("invalid_output_literal".into());
    }
    let run: Run = store::load(root, id)?;
    report(&run, id, term, selected, page)
}

fn report(
    run: &Run,
    id: &str,
    term: &str,
    selected: Option<Channel>,
    page: usize,
) -> Result<Value, String> {
    let skip = page
        .checked_sub(1)
        .and_then(|n| n.checked_mul(PER_PIPE))
        .ok_or("output_page_out_of_bounds")?;
    let mut counts = json!({});
    let mut streams = json!({});
    let mut hits = Vec::new();
    let mut total = 0;
    let mut has_more = false;
    let mut capture_complete = true;
    for (channel, key, stream) in [
        (Channel::Stdout, "stdout", &run.stdout),
        (Channel::Stderr, "stderr", &run.stderr),
    ] {
        if selected.is_some_and(|which| which != channel) {
            continue;
        }
        let count = scan(stream, key, term, skip, &mut hits)?;
        counts[key] = json!(count);
        streams[key] = stats(stream);
        total += count;
        has_more |= count.saturating_sub(skip) > PER_PIPE;
        capture_complete &= stream.complete;
    }
    if page > 1 && hits.is_empty() {
        return Err("output_page_out_of_bounds".into());
    }
    let status = super::status(run);
    let complete = capture_complete && status == "exited" && run.stdin_complete;
    let outcome = if total != 0 {
        "found"
    } else if complete {
        "not_found"
    } else {
        "unknown"
    };
    Ok(json!({
        "schema_version":1, "kind":"output_matches", "verdict":"observed", "id":id,
        "status":status, "code":run.code, "timed_out":run.timed_out, "stdin_complete":run.stdin_complete,
        "capture_complete":capture_complete, "complete":complete, "outcome":outcome,
        "total":total, "counts":counts, "streams":streams,
        "page":page, "has_more":has_more, "hits":hits
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Fragment;

    fn saved(stdout: &[u8], stderr: &[u8]) -> Run {
        let pipe = |b: &[u8]| Stream {
            data: b.to_vec(),
            total: b.len() as u64,
            complete: true,
            ..Stream::default()
        };
        Run {
            code: Some(7),
            timed_out: false,
            stdin_complete: true,
            elapsed_ms: 1,
            stdout: pipe(stdout),
            stderr: pipe(stderr),
        }
    }

    #[test]
    fn only_real_contiguous_bytes_match_and_offsets_are_absolute() {
        let mut r = saved(b"abc", b"7");
        r.stdout = Stream {
            data: b"abc".to_vec(),
            tail: b"56".to_vec(),
            focus: vec![
                Fragment {
                    offset: 3,
                    text: "de".into(),
                    kind: "pytest_message".into(),
                },
                Fragment {
                    offset: 8,
                    text: "34".into(),
                    kind: "pytest_failure".into(),
                },
            ],
            total: 12,
            complete: false,
        };
        for (term, at) in [("bcde", 1), ("3456", 8)] {
            let d = report(&r, "R", term, None, 1).unwrap();
            assert_eq!(d["hits"][0]["offset"], at);
            assert_eq!(d["streams"]["stdout"]["missing_ranges"], json!([[5, 8]]));
            assert_eq!(d["outcome"], "found");
            assert_eq!(crate::verify::exit(&d), 2);
        }
        for term in ["de3", "67"] {
            let d = report(&r, "R", term, None, 1).unwrap();
            assert_eq!(d["total"], 0);
            assert_eq!(d["outcome"], "unknown");
        }
        let only = report(&r, "R", "67", Some(Channel::Stderr), 1).unwrap();
        assert_eq!(only["outcome"], "not_found");
        assert_eq!(only["counts"], json!({"stderr":0}));
        assert_eq!(crate::verify::exit(&only), 0);
    }

    #[test]
    fn invalid_bytes_never_turn_into_matches() {
        let mut bytes = vec![b' '; 4095];
        bytes.extend_from_slice("缓存".as_bytes());
        bytes.extend_from_slice(b"\xff\xe2\x1b\r\n");
        let r = saved(&bytes, "\u{fffd}".as_bytes());
        let d = report(&r, "R", "缓存", None, 1).unwrap();
        assert_eq!(d["hits"][0]["offset"], 4095);
        assert_eq!(d["hits"][0]["length"], 6);
        assert_eq!(d["hits"][0]["lossy"], true);
        assert_eq!(d["hits"][0]["clipped"], true);
        assert_eq!(d["code"], 7);
        assert_eq!(crate::verify::exit(&d), 0);
        let replacement = report(&r, "R", "\u{fffd}", None, 1).unwrap();
        assert_eq!(replacement["counts"], json!({"stdout":0,"stderr":1}));
    }

    #[test]
    fn both_pipes_get_a_turn_even_with_many_repeated_hits() {
        let r = saved(b"aaaaaaaaa", b"aa");
        let d = report(&r, "R", "aa", None, 1).unwrap();
        assert_eq!(d["total"], 5);
        assert_eq!(d["hits"].as_array().unwrap().len(), 4);
        assert_eq!(d["hits"][3]["stream"], "stderr");
        assert_eq!(d["has_more"], true);
        let next = report(&r, "R", "aa", None, 2).unwrap();
        assert_eq!(next["has_more"], false);
        assert_eq!(next["hits"].as_array().unwrap().len(), 1);
        assert_eq!(next["hits"][0]["offset"], 6);
        assert!(report(&r, "R", "aa", None, 3).is_err());
        assert!(report(&r, "R", "aa", None, usize::MAX).is_err());
    }

    #[test]
    fn unsuccessful_delivery_and_invalid_records_never_confirm_absence() {
        let mut r = saved(b"", b"");
        r.stdin_complete = false;
        assert_eq!(report(&r, "R", "x", None, 1).unwrap()["outcome"], "unknown");
        r.stdin_complete = true;
        r.timed_out = true;
        assert_eq!(report(&r, "R", "x", None, 1).unwrap()["outcome"], "unknown");
        r.stdout.tail.push(0);
        assert_eq!(report(&r, "R", "x", None, 1).unwrap_err(), "invalid_stream");
    }

    #[test]
    fn clipped_edges_keep_whole_characters_and_real_invalid_bytes() {
        let line = format!("{}aX{}", "中".repeat(40), "文".repeat(60));
        let row = hit("stdout", 0, line.as_bytes(), 121, 1, true);
        assert_eq!(row["context_offset"], 27);
        assert_eq!(
            row["text"],
            format!("{}aX{}", "中".repeat(31), "文".repeat(47))
        );
        assert_eq!(row["clipped"], true);
        assert_eq!(row["lossy"], false);
        let mut bad = line.into_bytes();
        bad[25] = 0xff;
        assert_eq!(hit("stdout", 0, &bad, 121, 1, true)["lossy"], true);
    }

    #[test]
    fn tail_only_capture_is_searchable_but_cannot_certify_absence() {
        let mut run = saved(b"", b"");
        run.stdout = Stream {
            total: u64::MAX,
            tail: b"abc".to_vec(),
            ..Stream::default()
        };
        let d = report(&run, "R", "bc", None, 1).unwrap();
        assert_eq!(d["hits"][0]["offset"], u64::MAX - 2);
        assert_eq!(d["complete"], false);
        run.stdout.total = 3;
        run.stdout.complete = true;
        assert_eq!(
            report(&run, "R", "bc", None, 1).unwrap_err(),
            "invalid_stream"
        );
        run.stdout = Stream {
            complete: true,
            ..Stream::default()
        };
        run.code = None;
        let interrupted = report(&run, "R", "bc", None, 1).unwrap();
        assert_eq!(interrupted["status"], "interrupted");
        assert_eq!(interrupted["outcome"], "unknown");
    }

    #[test]
    fn long_literal_has_a_bounded_preview_and_the_full_byte_length() {
        let term = "z".repeat(4096);
        let r = saved(term.as_bytes(), b"");
        let value = report(&r, "R", &term, None, 1).unwrap();
        let first = &value["hits"][0];
        assert_eq!(first["context_length"], AFTER);
        assert_eq!(first["length"], 4096);
        assert_eq!(first["clipped"], true);
    }
}
