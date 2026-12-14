//! Merge independent literal matches on the original text. At most one pending
//! span per pair is held, regardless of how many matches are in the file.
use super::{
    kept_ranges, validate_replacement, Decoded, PairError, ProjectedFile, Projection,
    MAX_FILE_BYTES, MAX_TERMS,
};
use std::{
    borrow::Cow,
    cmp::Reverse,
    collections::{BTreeSet, BinaryHeap},
};

impl From<&'static str> for PairError {
    fn from(reason: &'static str) -> Self {
        Self {
            reason,
            conflict: None,
        }
    }
}

/// Like project(), the caller must discard all emitted spans on any error.
pub(crate) fn project_pairs(
    source: &Decoded<'_>,
    terms: &[String],
    counts: &[usize],
    keep_lines: Option<&BTreeSet<usize>>,
    mut emit: impl FnMut(usize, [usize; 2]) -> Result<(), &'static str>,
) -> Result<Projection, PairError> {
    let (pairs, leftover) = terms.as_chunks::<2>();
    if !(4..=MAX_TERMS).contains(&terms.len()) || !leftover.is_empty() {
        return Err("invalid_replacement".into());
    }
    if counts.len() != terms.len() {
        return Err("replacement_count_mismatch".into());
    }
    for [old, new] in pairs {
        validate_replacement(source, old, new)?;
    }
    let text = source.text.as_ref();
    let mut pending: Vec<_> = counts.iter().step_by(2).copied().collect();
    let kept = keep_lines
        .map(|lines| kept_ranges(text, lines))
        .transpose()?
        .unwrap_or_default();
    // Each protected row must have some OLD. Intersections there are harmless,
    // and a target occurring only on protected rows need not be encodable.
    for row in &kept {
        let mut found = false;
        for (n, old) in pending.iter_mut().zip(terms.iter().step_by(2)) {
            let count = text[row.clone()].matches(old.as_str()).count();
            found |= count != 0;
            *n = n.checked_sub(count).ok_or("replacement_count_mismatch")?;
        }
        if !found {
            return Err("keep_line_without_match".into());
        }
    }

    let mut budget = MAX_FILE_BYTES;
    let mut inputs = Vec::with_capacity(pending.len());
    let mut queue = BinaryHeap::with_capacity(pending.len());
    for (i, [old, new]) in pairs.iter().enumerate() {
        let replacement = if pending[i] == 0 {
            Cow::Borrowed(&[][..])
        } else {
            source.codec.replacement_bytes(new)?
        };
        budget = budget
            .checked_sub(replacement.len().saturating_mul(pending[i]))
            .ok_or("replacement_too_large")?;
        let mut matches = text.match_indices(old.as_str());
        if let Some((start, _)) = matches.next() {
            queue.push(Reverse((start, i)));
        }
        inputs.push((matches, replacement));
    }

    let mut protected = kept.into_iter().peekable();
    let mut output = ProjectedFile::new(source);
    let mut previous = 0;
    let mut changed = 0;
    while let Some(Reverse((start, i))) = queue.pop() {
        let (matches, replacement) = &mut inputs[i];
        if let Some((next, _)) = matches.next() {
            queue.push(Reverse((next, i)));
        }
        while protected.next_if(|row| row.end <= start).is_some() {}
        if protected.peek().is_some_and(|row| row.start <= start) {
            continue;
        }
        if start < output.decoded_pos {
            let before = &text[..start];
            let line = 1 + before.bytes().filter(|&b| b == b'\n').count();
            let column = 1 + before.rsplit('\n').next().unwrap().chars().count();
            return Err(PairError {
                reason: "overlapping_replacements",
                conflict: Some([line, column, previous, i]),
            });
        }
        pending[i] = pending[i]
            .checked_sub(1)
            .ok_or("replacement_count_mismatch")?;
        emit(i, output.replace(start, &pairs[i][0], replacement)?)?;
        previous = i;
        changed += 1;
    }
    if pending.iter().any(|&n| n != 0) {
        return Err("replacement_count_mismatch".into());
    }
    Ok(output.finish(changed)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        search::hash,
        text::{decoded, Pattern, MAX_TERM_BYTES},
    };

    #[test]
    fn swaps_preserve_original_offsets_and_protected_rows_in_all_unicode_encodings() {
        for format in ["utf8", "utf16le", "utf16be"] {
            let encode = |s: &str| -> Vec<u8> {
                match format {
                    "utf8" => s.as_bytes().to_vec(),
                    "utf16le" => s.encode_utf16().flat_map(u16::to_le_bytes).collect(),
                    _ => s.encode_utf16().flat_map(u16::to_be_bytes).collect(),
                }
            };
            let raw = encode("\u{feff}🙂abx xxbbb\r\nxx\nab");
            let expected = encode("\u{feff}🙂bax 中aaa\r\nxx\nba");
            let terms = ["a", "b", "b", "a", "xx", "中"].map(String::from);
            let (observed, source) = Pattern::compile(&terms, false)
                .unwrap()
                .scan_with_source(&raw, "auto", 0, 0)
                .unwrap();
            assert!(observed.hits.is_empty());
            let mut patched = raw.clone();
            let mut edits = Vec::new();
            let result = project_pairs(
                &source,
                &terms,
                &observed.counts,
                Some(&BTreeSet::from([2])),
                |i, [from, to]| {
                    assert_eq!(&raw[from..to], encode(&terms[i * 2]));
                    edits.push((from..to, encode(&terms[i * 2 + 1])));
                    Ok(())
                },
            )
            .unwrap();
            for (range, new) in edits.into_iter().rev() {
                patched.splice(range, new);
            }
            assert_eq!(patched, expected);
            assert_eq!(result.digest, hash(&expected));
            assert_eq!(result.bytes, expected.len());
            assert_eq!(result.changed, 8);
        }
    }

    #[test]
    fn original_literals_can_chain_or_cycle_in_either_order() {
        // Build an independent expected result character by character. The
        // replacement of each letter is itself another pair's source.
        let alphabet = b"abcdefgh";
        let input = b"abcdefgh!acf?".repeat(600);
        let expected = input
            .iter()
            .map(|&b| match b {
                b'a'..=b'g' => b + 1,
                b'h' => b'a',
                _ => b,
            })
            .collect::<Vec<_>>();
        let source = decoded(&input, "auto").unwrap();
        for offset in 0..8 {
            let mut terms = Vec::new();
            let mut counts = Vec::new();
            for i in offset..offset + 8 {
                for k in [i, i + 1] {
                    let b = alphabet[k % 8];
                    terms.push(char::from(b).to_string());
                    counts.push(input.iter().filter(|&&v| v == b).count());
                }
            }
            let out = project_pairs(&source, &terms, &counts, None, |_, _| Ok(())).unwrap();
            assert_eq!(out.digest, hash(&expected));
            assert_eq!(out.changed, 6600);
        }
        let pairs = ["aa", "bb", "bb", "c"].map(String::from);
        let source = decoded(b"aaabb", "auto").unwrap();
        let projected = project_pairs(&source, &pairs, &[1, 1, 1, 0], None, |_, _| Ok(())).unwrap();
        assert_eq!(projected.digest, hash(b"bbac"));
    }

    #[test]
    fn first_conflict_uses_original_scalar_column_and_both_indices() {
        let raw = "\u{feff}xx\r\n🙂中abcdef\n".as_bytes();
        let source = decoded(raw, "auto").unwrap();
        for (pair, conflict) in [
            (["abc", "y", "bcde", "x"], [2, 4, 0, 1]),
            (["bcde", "x", "abc", "y"], [2, 4, 1, 0]),
            (["a", "y", "abc", "x"], [2, 3, 0, 1]),
        ] {
            let terms = pair.map(String::from);
            let check = |kept: Option<&BTreeSet<usize>>| {
                project_pairs(&source, &terms, &[1, 0, 1, 0], kept, |_, _| Ok(()))
            };
            let issue = check(None).unwrap_err();
            assert_eq!(issue.conflict, Some(conflict));
            assert_eq!(issue.reason, "overlapping_replacements");
            let kept = check(Some(&BTreeSet::from([2]))).unwrap();
            assert_eq!(kept.digest, hash(raw));
            assert_eq!(kept.changed, 0);
            for bad in [0, 1, 3] {
                let issue = check(Some(&BTreeSet::from([bad]))).unwrap_err();
                assert_eq!(issue.reason, "keep_line_without_match");
            }
        }
    }

    #[test]
    fn gbk_preserves_both_euro_spellings_and_ignores_protected_targets() {
        let raw = b"\xa2\xe3\x80\x81AA\r\nX\nAB";
        let source = decoded(raw, "gbk").unwrap();
        let terms = ["A", "中", "X", "🙂", "B", "A"].map(String::from);
        let counts = [2, 0, 1, 0, 1, 2];
        let unprotected = project_pairs(&source, &terms, &counts, None, |_, _| Ok(()));
        assert_eq!(unprotected.unwrap_err().reason, "replacement_unencodable");
        let mut ranges = Vec::new();
        let result = project_pairs(
            &source,
            &terms,
            &counts,
            Some(&BTreeSet::from([2])),
            |i, range| {
                ranges.push((i, range));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(ranges, [(0, [5, 6]), (0, [10, 11]), (2, [11, 12])]);
        assert_eq!(
            result.digest,
            hash(b"\xa2\xe3\x80\x81A\xd6\xd0\r\nX\n\xd6\xd0A")
        );
    }

    #[test]
    fn bounds_and_per_rule_counts_are_checked_independently() {
        let terms = ["a", "A", "b", "B"].map(String::from);
        let source = decoded(b"aab", "auto").unwrap();
        for counts in [&[1, 0, 2, 0][..], &[2, 0], &[2, 0, 0, 0], &[2, 0, 2, 0]] {
            let result = project_pairs(&source, &terms, counts, None, |_, _| Ok(()));
            assert_eq!(result.unwrap_err().reason, "replacement_count_mismatch");
        }
        let counts = [2, 0, 1, 0];
        let stopped = project_pairs(&source, &terms, &counts, None, |_, _| Err("limit"));
        assert_eq!(stopped.unwrap_err().reason, "limit");
        let bom = ["a", "\u{feff}", "b", "x"].map(String::from);
        let changed = project_pairs(&source, &bom, &counts, None, |_, _| Ok(()));
        assert_eq!(changed.unwrap_err().reason, "replacement_changes_bom");
        let long = "Q".repeat(MAX_TERM_BYTES);
        let terms = ["a".into(), long.clone(), "b".into(), long];
        let raw = format!("{}{}", "a".repeat(1024), "b".repeat(1025));
        let source = decoded(raw.as_bytes(), "auto").unwrap();
        let result = project_pairs(&source, &terms, &[1024, 0, 1025, 0], None, |_, _| panic!());
        assert_eq!(result.unwrap_err().reason, "replacement_too_large");
    }
}
