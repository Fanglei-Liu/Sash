//! Strict, single-line literal search. Display excerpts never determine offsets.

use std::borrow::Cow;

use encoding_rs::{GBK, UTF_16BE, UTF_16LE};
use serde::{Deserialize, Serialize};

const EXCERPT_BYTES: usize = 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Hit {
    pub line: usize,
    pub column: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub text: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub clipped: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Matches {
    pub encoding: String,
    pub total: usize,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Gbk,
}

impl Encoding {
    fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Gbk => "gbk",
        }
    }

    fn detect(raw: &[u8], requested: &str) -> Result<(Self, usize), String> {
        let explicit = match requested.to_ascii_lowercase().as_str() {
            "auto" => None,
            "utf-8" | "utf8" => Some(Self::Utf8),
            "utf-16le" | "utf16le" => Some(Self::Utf16Le),
            "utf-16be" | "utf16be" => Some(Self::Utf16Be),
            "gbk" => Some(Self::Gbk),
            _ => return Err("unsupported encoding".into()),
        };
        let (bom, skip) = match raw {
            [0xff, 0xfe, 0, 0, ..] | [0, 0, 0xfe, 0xff, ..] => {
                return Err("unsupported UTF-32 BOM".into());
            }
            [0xef, 0xbb, 0xbf, ..] => (Some(Self::Utf8), 3),
            [0xff, 0xfe, ..] => (Some(Self::Utf16Le), 2),
            [0xfe, 0xff, ..] => (Some(Self::Utf16Be), 2),
            _ => (None, 0),
        };
        if explicit.is_some() && bom.is_some() && explicit != bom {
            return Err("encoding conflicts with BOM".into());
        }
        Ok((explicit.or(bom).unwrap_or(Self::Utf8), skip))
    }

    fn decode(self, body: &[u8]) -> Result<Cow<'_, str>, String> {
        let codec = match self {
            Self::Utf8 => {
                return std::str::from_utf8(body)
                    .map(Cow::Borrowed)
                    .map_err(|_| "invalid UTF-8; specify the file encoding".into());
            }
            Self::Utf16Le => UTF_16LE,
            Self::Utf16Be => UTF_16BE,
            Self::Gbk => GBK,
        };
        let decoded = codec
            .decode_without_bom_handling_and_without_replacement(body)
            .ok_or_else(|| format!("invalid {} byte sequence", self.name()))?;
        if self == Self::Gbk {
            // encoding_rs shares GBK's decoder with GB18030. A GB18030 four-byte
            // character cannot be counted as a GBK pair. Verify the whole file
            // even when no hits will be returned.
            let mut remaining = body;
            for _ in decoded.chars() {
                remaining = match remaining {
                    [0..=0x80, rest @ ..] => rest,
                    [0x81..=0xfe, 0x40..=0x7e | 0x80..=0xfe, rest @ ..] => rest,
                    _ => return Err("invalid GBK sequence or unsupported GB18030".into()),
                };
            }
            if !remaining.is_empty() {
                return Err("ambiguous GBK byte offsets".into());
            }
        }
        Ok(decoded)
    }

    // Count from the original bytes. In particular, a GBK character need not
    // re-encode to its original representation (e.g. the euro sign).
    fn raw_len(self, text: &str, raw: &[u8]) -> usize {
        match self {
            Self::Utf8 => text.len(),
            Self::Utf16Le | Self::Utf16Be => text.encode_utf16().count() * 2,
            Self::Gbk => text
                .chars()
                .fold(0, |i, _| i + if raw[i] <= 0x80 { 1 } else { 2 }),
        }
    }
}

fn decoded<'a>(raw: &'a [u8], encoding: &str) -> Result<(Encoding, usize, Cow<'a, str>), String> {
    let (codec, skip) = Encoding::detect(raw, encoding)?;
    let text = codec.decode(&raw[skip..])?;
    if text
        .bytes()
        .any(|b| matches!(b, 0..=8 | 11 | 14..=31 | 127))
    {
        return Err("binary data or ambiguous encoding (control byte in decoded text)".into());
    }
    Ok((codec, skip, text))
}

pub(crate) fn decode_text<'a>(
    raw: &'a [u8],
    encoding: &str,
) -> Result<(&'static str, Cow<'a, str>), String> {
    let (codec, _, text) = decoded(raw, encoding)?;
    Ok((codec.name(), text))
}

/// Lines and Unicode scalar columns start at one. Byte ranges are zero-based,
/// half-open and include any BOM in the offset. Only retained hits have excerpts.
pub fn scan(
    raw: &[u8],
    encoding: &str,
    needle: &str,
    context: usize,
    max_hits: usize,
) -> Result<Matches, String> {
    if needle.is_empty() || needle.contains(['\n', '\r', '\0']) {
        return Err("expected a nonempty single-line literal".into());
    }
    let (codec, skip, text) = decoded(raw, encoding)?;

    // Advance monotonically through both coordinate systems. No per-character
    // index, repeated prefix transcodes or copies of every line in the file.
    let (mut utf8_pos, mut raw_pos) = (0, skip);
    let mut raw_at = |end: usize| {
        raw_pos += codec.raw_len(&text[utf8_pos..end], &raw[raw_pos..]);
        utf8_pos = end;
        raw_pos
    };
    let mut found = text.match_indices(needle).peekable();
    let mut hits = Vec::new();
    let mut line_end = 0;
    for (index, physical) in text.split_inclusive('\n').enumerate() {
        if hits.len() == max_hits {
            break;
        }
        let Some(&(next, _)) = found.peek() else {
            break;
        };
        let line_start = line_end;
        line_end += physical.len();
        if next >= line_end {
            continue;
        }
        let line = physical
            .strip_suffix("\r\n")
            .or_else(|| physical.strip_suffix('\n'))
            .unwrap_or(physical);
        let mut context_clipped = false;
        let mut nearby = |s: &str| {
            let (snippet, clipped) = excerpt(s, 0, 0);
            context_clipped |= clipped;
            snippet
        };
        let mut before: Vec<_> = text[..line_start]
            .lines()
            .rev()
            .take(context)
            .map(&mut nearby)
            .collect();
        before.reverse();
        let after: Vec<_> = text[line_end..].lines().take(context).map(nearby).collect();

        let (mut previous, mut column) = (line_start, 1);
        while hits.len() < max_hits {
            let Some((start, _)) = found.next_if(|&(pos, _)| pos < line_end) else {
                break;
            };
            let end = start + needle.len();
            column += text[previous..start].chars().count();
            previous = start;
            let (snippet, clipped) = excerpt(line, start - line_start, end - line_start);
            hits.push(Hit {
                line: index + 1,
                column,
                byte_start: raw_at(start),
                byte_end: raw_at(end),
                text: snippet,
                before: before.clone(),
                after: after.clone(),
                clipped: clipped || context_clipped,
            });
        }
    }
    Ok(Matches {
        encoding: codec.name().to_owned(),
        total: hits.len() + found.count(),
        hits,
    })
}

fn excerpt(line: &str, start: usize, end: usize) -> (String, bool) {
    if line.len() <= EXCERPT_BYTES {
        return (line.to_owned(), false);
    }
    let budget = EXCERPT_BYTES - 2 * '…'.len_utf8();
    let width = end - start;
    if width > budget {
        if width <= EXCERPT_BYTES {
            return (line[start..end].to_owned(), true);
        }
        let mut left = start + budget / 2;
        let mut right = end - budget / 2;
        while !line.is_char_boundary(left) {
            left -= 1;
        }
        while !line.is_char_boundary(right) {
            right += 1;
        }
        return (
            format!("{}…{}", &line[start..left], &line[right..end]),
            true,
        );
    }
    let mut left = start
        .saturating_sub((budget - width) / 2)
        .min(line.len() - budget);
    let mut right = left + budget;
    while !line.is_char_boundary(left) {
        left += 1;
    }
    while !line.is_char_boundary(right) {
        right -= 1;
    }
    let prefix = if left == 0 { "" } else { "…" };
    let suffix = if right == line.len() { "" } else { "…" };
    (format!("{prefix}{}{suffix}", &line[left..right]), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str, le: bool) -> Vec<u8> {
        text.encode_utf16()
            .flat_map(|c| if le { c.to_le_bytes() } else { c.to_be_bytes() })
            .collect()
    }

    fn positions(result: &Matches) -> Vec<(usize, usize, usize, usize)> {
        result
            .hits
            .iter()
            .map(|h| (h.line, h.column, h.byte_start, h.byte_end))
            .collect()
    }

    #[test]
    fn scalar_columns_and_original_offsets_are_independent() {
        let raw = "\u{feff}前\r\n🙂e\u{301}中a中\r\n后".as_bytes();
        for label in ["auto", "utf-8"] {
            let m = scan(raw, label, "中", 2, 5).unwrap();
            assert_eq!(m.encoding, "utf-8");
            assert_eq!(positions(&m), [(2, 4, 15, 18), (2, 6, 19, 22)]);
            for hit in m.hits {
                assert_eq!(&raw[hit.byte_start..hit.byte_end], "中".as_bytes());
                assert_eq!(hit.before, ["前"]);
                assert_eq!(hit.text, "🙂e\u{301}中a中");
                assert_eq!(hit.after, ["后"]);
                assert!(!hit.clipped);
            }
        }
    }

    #[test]
    fn utf16_endianness_bom_and_surrogate_pairs() {
        for (le, label) in [(true, "utf-16le"), (false, "utf-16be")] {
            let raw = utf16("\u{feff}甲\r\n🙂目标目标\n乙", le);
            let m = scan(&raw, "auto", "目标", 1, 2).unwrap();
            assert_eq!(m.encoding, label);
            assert_eq!(m, scan(&raw, label, "目标", 1, 2).unwrap());
            assert_eq!(positions(&m), [(2, 2, 12, 16), (2, 4, 16, 20)]);
            for h in m.hits {
                assert_eq!(&raw[h.byte_start..h.byte_end], utf16("目标", le));
                assert_eq!(h.before, ["甲"]);
                assert_eq!(h.after, ["乙"]);
            }
            let plain = scan(&raw[2..], label, "🙂", 0, 1).unwrap();
            assert_eq!(positions(&plain), [(2, 1, 6, 10)]);
            assert!(scan(&utf16("ABC", le), "auto", "A", 0, 1).is_err());
        }
    }

    #[test]
    fn explicit_gbk_maps_ascii_euro_pairs_and_crlf() {
        let raw = b"\xd6\xd0#\r\n\x80\xd6\xd0 1\xd6\xd0";
        assert!(scan(raw, "auto", "中", 1, 4).is_err());
        let m = scan(raw, "GBK", "中", 1, 4).unwrap();
        assert_eq!(m.encoding, "gbk");
        assert_eq!(m.hits[1].text, "€中 1中");
        assert_eq!(positions(&m), [(1, 1, 0, 2), (2, 2, 6, 8), (2, 5, 10, 12)]);
        for h in m.hits {
            assert_eq!(&raw[h.byte_start..h.byte_end], b"\xd6\xd0");
        }
    }

    #[test]
    fn invalid_bytes_after_a_hit_are_never_ignored() {
        for (raw, label) in [
            (&b"x\xff"[..], "utf-8"),
            (b"x\x81", "gbk"),
            (b"x\x81\x30\x81\x30", "gbk"),
            (b"x\0a", "utf-16le"),
            (b"\xff\xfex\0\0\xd8", "auto"),
            (b"\xfe\xff\0x\xdc\0", "auto"),
            (b"x\0y", "auto"),
            (b"x\x01\x02", "auto"),
        ] {
            for limit in [0, 1] {
                assert!(scan(raw, label, "x", 0, limit).is_err(), "{raw:?}");
            }
        }
    }

    #[test]
    fn unsupported_and_conflicting_encodings_fail() {
        for (raw, label) in [
            (&b"abc"[..], "utf-16"),
            (b"\xff\xfeA\0", "utf-16be"),
            (b"\xfe\xff\0A", "utf-8"),
            (b"\xef\xbb\xbfA", "gbk"),
            (b"\xff\xfe\0\0A\0\0\0", "auto"),
            (b"\0\0\xfe\xff\0\0\0A", "auto"),
        ] {
            assert!(scan(raw, label, "A", 0, 1).is_err());
        }
    }

    #[test]
    fn exact_literal_non_overlapping_and_unlimited_count() {
        let raw = b"aaaaa\r\naa\nAA\n.*";
        let all = scan(raw, "auto", "aa", 0, usize::MAX).unwrap();
        assert_eq!(positions(&all), [(1, 1, 0, 2), (1, 3, 2, 4), (2, 1, 7, 9)]);
        for limit in 0..=4 {
            let m = scan(raw, "auto", "aa", 0, limit).unwrap();
            assert_eq!(m.total, 3);
            assert_eq!(m.hits, all.hits[..limit.min(3)]);
        }
        assert_eq!(scan(raw, "auto", ".*", 0, 2).unwrap().total, 1);
        assert_eq!(scan(raw, "auto", "aA", 0, 2).unwrap().total, 0);
    }

    #[test]
    fn empty_and_bom_only_files_have_no_ghost_hits() {
        for raw in [&b""[..], b"\xef\xbb\xbf", b"\xff\xfe", b"\xfe\xff"] {
            let m = scan(raw, "auto", "\u{feff}", 0, 1).unwrap();
            assert_eq!(m.total, 0);
            assert!(m.hits.is_empty());
        }
        for invalid in ["", "\n", "a\rb", "a\r\nb", "\0"] {
            assert!(scan(b"", "auto", invalid, 0, 1).is_err());
        }
    }

    #[test]
    fn context_preserves_order_and_real_blank_lines() {
        let m = scan(b"1\r\n2\n\nhit\r\n\r\n5\n", "auto", "hit", 3, 1).unwrap();
        let h = &m.hits[0];
        assert_eq!(h.line, 4);
        assert_eq!(h.before, ["1", "2", ""]);
        assert_eq!(h.after, ["", "5"]);
        assert!(!h.clipped);
    }

    #[test]
    fn clipped_snippets_preserve_matches_near_both_edges_and_middle() {
        let side = "🙂".repeat(8192);
        let raw = format!("中{side}中{side}中");
        let m = scan(raw.as_bytes(), "auto", "中", 0, 3).unwrap();
        assert_eq!(m.total, 3);
        for h in m.hits {
            assert!(h.clipped && h.text.len() <= EXCERPT_BYTES);
            assert!(h.text.contains('中'));
            assert_eq!(&raw[h.byte_start..h.byte_end], "中");
        }
    }

    #[test]
    fn long_literal_and_context_stay_bounded() {
        let long = "界".repeat(4097);
        let literal = format!("a{long}b");
        let raw = format!("{long}\nhit\n{literal}");
        let ctx = scan(raw.as_bytes(), "auto", "hit", 1, 1).unwrap();
        let h = &ctx.hits[0];
        assert!(h.clipped);
        assert!(h.before[0].len() <= EXCERPT_BYTES);
        assert!(h.after[0].len() <= EXCERPT_BYTES);
        let m = scan(raw.as_bytes(), "auto", &literal, 0, 1).unwrap();
        let h = &m.hits[0];
        assert!(h.clipped && h.text.len() <= EXCERPT_BYTES);
        assert!(h.text.starts_with('a') && h.text.ends_with('b'));
        assert_eq!(&raw[h.byte_start..h.byte_end], literal);
    }
}
