//! Strict, line-oriented search. Display excerpts never determine offsets.

pub(crate) mod endings;
mod pairs;
pub(crate) use pairs::project_pairs;

use std::{
    borrow::Cow,
    collections::{BTreeSet, BinaryHeap},
    iter::Peekable,
};

use encoding_rs::{GBK, UTF_16BE, UTF_16LE};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const EXCERPT_BYTES: usize = 1024;
const MAX_TERMS: usize = 16;
const MAX_TERM_BYTES: usize = 4096;
const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
const MAX_REGEX_LINE: usize = 256 * 1024;
const REGEX_WORK: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Hit {
    /// Zero-based index in the original list of terms, including duplicates.
    #[serde(default)]
    pub pattern: usize,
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
    pub counts: Vec<usize>,
    pub hits: Vec<Hit>,
}

#[derive(Debug)]
enum Term {
    Literal(String),
    Regex(Regex),
}

/// A query compiled once and shared across the files in a scan.
#[derive(Debug)]
pub struct Pattern {
    terms: Vec<Term>,
    retain: Retain,
}

#[derive(Debug)]
enum Retain {
    All,
    One(usize),
    Sources,
}

// Lexicographic order is start byte, input pattern index, then end byte.
// UTF-8 and original byte order agree for all supported encodings.
type Span = (usize, usize, usize);

/// Keep the globally earliest spans, even if the last pattern matches first.
/// Once a span is rejected, no later span from that pattern can enter.
fn retain(spans: &mut BinaryHeap<Span>, limit: usize, span: Span) -> bool {
    if spans.len() < limit {
        spans.push(span);
        return true;
    }
    if let Some(mut last) = spans.peek_mut() {
        if span < *last {
            *last = span;
            return true;
        }
    }
    false
}

impl Pattern {
    pub fn compile(terms: &[String], regex: bool) -> Result<Self, String> {
        if !(1..=MAX_TERMS).contains(&terms.len()) {
            return Err("expected 1 to 16 search patterns".into());
        }
        let mut compiled = Vec::with_capacity(terms.len());
        for (index, term) in terms.iter().enumerate() {
            if term.is_empty() || term.len() > MAX_TERM_BYTES || term.contains(['\n', '\r', '\0']) {
                return Err(format!("invalid single-line pattern at index {index}"));
            }
            if !regex || regex::escape(term) == *term {
                compiled.push(Term::Literal(term.clone()));
                continue;
            }
            let re = RegexBuilder::new(term)
                .size_limit(1024 * 1024)
                .dfa_size_limit(1024 * 1024)
                .nest_limit(128)
                .build()
                .map_err(|err| format!("invalid regex at index {index}: {err}"))?;
            if re.is_match("") {
                return Err(format!("zero-width regex at index {index}"));
            }
            compiled.push(Term::Regex(re));
        }
        Ok(Self {
            terms: compiled,
            retain: Retain::All,
        })
    }

    // Validate once, even if enumeration produces no files. Limit only
    // the spans eligible for retention, never the work required to count.
    pub(crate) fn with_hit_pattern(mut self, index: Option<usize>) -> Result<Self, String> {
        if index.is_some_and(|n| n >= self.terms.len()) {
            return Err("invalid_pattern_index".into());
        }
        self.retain = index.map_or(Retain::All, Retain::One);
        Ok(self)
    }

    /// Validated simultaneous pairs use even indices for the sources.
    pub(crate) fn with_sources(mut self) -> Self {
        self.retain = Retain::Sources;
        self
    }

    pub fn scan(
        &self,
        raw: &[u8],
        encoding: &str,
        context: usize,
        max_hits: usize,
    ) -> Result<Matches, String> {
        self.scan_with_source(raw, encoding, context, max_hits)
            .map(|(matches, _)| matches)
            .map_err(|issue| issue.reason)
    }

    /// A saved literal edit can project the expected bytes from this same
    /// validated input. Each independent read still decodes its own buffer.
    pub(crate) fn scan_with_source<'a>(
        &self,
        raw: &'a [u8],
        encoding: &str,
        context: usize,
        max_hits: usize,
    ) -> Result<(Matches, Decoded<'a>), TextIssue> {
        if raw.len() > MAX_FILE_BYTES || context > 5 {
            return Err("search input out of bounds".into());
        }
        let source = decode_source(raw, encoding)?;
        if let [Term::Literal(needle)] = &self.terms[..] {
            let matches = literal(&source, needle, context, max_hits);
            return Ok((matches, source));
        }
        let text = &source.text;
        let mut spans = BinaryHeap::new();
        let mut counts = vec![0; self.terms.len()];
        let mut work = REGEX_WORK;
        for (index, term) in self.terms.iter().enumerate() {
            let selected = match self.retain {
                Retain::All => true,
                Retain::One(n) => index == n,
                Retain::Sources => index.is_multiple_of(2),
            };
            match term {
                Term::Literal(needle) => {
                    // Newline-free literals cannot cross a physical line.
                    let mut found = text.match_indices(needle.as_str());
                    if !selected {
                        counts[index] = found.count();
                        continue;
                    }
                    while let Some((start, value)) = found.next() {
                        counts[index] += 1;
                        if !retain(&mut spans, max_hits, (start, index, start + value.len())) {
                            counts[index] += found.count();
                            break;
                        }
                    }
                }
                Term::Regex(re) => {
                    let mut base = 0;
                    let mut keep = selected && max_hits != 0;
                    for physical in text.split_inclusive('\n') {
                        let line = line_body(physical);
                        if line.len() > MAX_REGEX_LINE {
                            return Err("regex_line_too_long".into());
                        }
                        // Iterating a regex may rescan the remaining suffix
                        // after every match. Bound this even in count-only mode.
                        let mut suffix = line.len();
                        let mut found = re.find_iter(line);
                        loop {
                            work = work.checked_sub(suffix + 1).ok_or("regex_work_limit")?;
                            let Some(m) = found.next() else { break };
                            // Assertions such as \b may only be empty in context.
                            if m.is_empty() {
                                return Err(format!("zero-width regex at index {index}").into());
                            }
                            counts[index] += 1;
                            if keep {
                                keep = retain(
                                    &mut spans,
                                    max_hits,
                                    (base + m.start(), index, base + m.end()),
                                );
                            }
                            suffix = line.len() - m.end();
                        }
                        base += physical.len();
                    }
                }
            }
        }
        let mut found = spans.into_sorted_vec().into_iter().peekable();
        let hits = render(&source, context, max_hits, &mut found);
        let matches = Matches {
            encoding: source.codec.name().to_owned(),
            total: counts.iter().sum(),
            counts,
            hits,
        };
        Ok((matches, source))
    }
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

    fn decode(self, raw: &[u8], skip: usize) -> Result<Cow<'_, str>, TextIssue> {
        let body = &raw[skip..];
        let codec = match self {
            Self::Utf8 => {
                return std::str::from_utf8(body)
                    .map(Cow::Borrowed)
                    .map_err(|error| TextIssue {
                        reason: "invalid UTF-8; specify the file encoding".into(),
                        invalid_utf8_at: Some(skip + error.valid_up_to()),
                    });
            }
            Self::Utf16Le => UTF_16LE,
            Self::Utf16Be => UTF_16BE,
            Self::Gbk => GBK,
        };
        let decoded = codec
            .decode_without_bom_handling_and_without_replacement(body)
            .ok_or_else(|| TextIssue::from(format!("invalid {} byte sequence", self.name())))?;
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

    fn replacement_bytes(self, new: &str) -> Result<Cow<'_, [u8]>, &'static str> {
        Ok(match self {
            Self::Utf8 => Cow::Borrowed(new.as_bytes()),
            Self::Utf16Le => Cow::Owned(new.encode_utf16().flat_map(u16::to_le_bytes).collect()),
            Self::Utf16Be => Cow::Owned(new.encode_utf16().flat_map(u16::to_be_bytes).collect()),
            Self::Gbk => {
                let (bytes, _, errors) = GBK.encode(new);
                if errors || !self.decode(&bytes, 0).is_ok_and(|text| text == new) {
                    return Err("replacement_unencodable");
                }
                bytes
            }
        })
    }
}

/// Keep byte offsets, BOM and strict decoding tied to one file observation.
pub(crate) struct Decoded<'a> {
    raw: &'a [u8],
    codec: Encoding,
    skip: usize,
    text: Cow<'a, str>,
}

impl Decoded<'_> {
    pub(crate) fn encoding(&self) -> &'static str {
        self.codec.name()
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.text
    }

    /// Recover coordinates from this exact decoded buffer without rendering
    /// excerpts. The caller already counted these non-overlapping literals.
    pub(crate) fn literal_positions(&self, needle: &str, limit: usize) -> Vec<[usize; 2]> {
        let mut positions = Vec::new();
        let (mut previous, mut line, mut column) = (0, 1, 1);
        for (start, _) in self.text.match_indices(needle).take(limit) {
            let gap = &self.text[previous..start];
            if let Some((before, after)) = gap.rsplit_once('\n') {
                line += 1 + before.bytes().filter(|&b| b == b'\n').count();
                column = 1 + after.chars().count();
            } else {
                column += gap.chars().count();
            }
            positions.push([line, column]);
            previous = start;
        }
        positions
    }
}

pub(crate) fn literal_bytes<'a>(encoding: &str, literal: &'a str) -> Option<Cow<'a, [u8]>> {
    let (codec, _) = Encoding::detect(&[], encoding).ok()?;
    codec.replacement_bytes(literal).ok()
}

pub(crate) const CONTROL_REASON: &str =
    "binary data or ambiguous encoding (control byte in decoded text)";
pub(crate) const NUL_REASON: &str =
    "binary data or ambiguous encoding (NUL U+0000 control byte in decoded text)";

#[derive(Debug)]
pub(crate) struct TextIssue {
    pub reason: String,
    pub invalid_utf8_at: Option<usize>,
}

impl From<String> for TextIssue {
    fn from(reason: String) -> Self {
        Self {
            reason,
            invalid_utf8_at: None,
        }
    }
}

impl From<&str> for TextIssue {
    fn from(reason: &str) -> Self {
        Self::from(reason.to_owned())
    }
}

fn decode_source<'a>(raw: &'a [u8], encoding: &str) -> Result<Decoded<'a>, TextIssue> {
    let (codec, skip) = Encoding::detect(raw, encoding)?;
    let text = codec.decode(raw, skip)?;
    if text
        .bytes()
        .any(|b| matches!(b, 0..=8 | 11 | 14..=31 | 127))
    {
        // Check only rejected text. A NUL can follow another control, and raw
        // UTF-16 often contains zero bytes even without a decoded U+0000.
        if text.contains('\0') {
            return Err(NUL_REASON.into());
        }
        return Err(CONTROL_REASON.into());
    }
    Ok(Decoded {
        raw,
        codec,
        skip,
        text,
    })
}

pub(crate) fn decoded<'a>(raw: &'a [u8], encoding: &str) -> Result<Decoded<'a>, String> {
    decode_source(raw, encoding).map_err(|issue| issue.reason)
}

pub(crate) fn decode_text<'a>(
    raw: &'a [u8],
    encoding: &str,
) -> Result<(&'static str, Cow<'a, str>), TextIssue> {
    let source = decode_source(raw, encoding)?;
    Ok((source.codec.name(), source.text))
}

#[cfg(test)]
fn replacement_sha256(
    source: &Decoded<'_>,
    old: &str,
    new: &str,
    expected_count: usize,
) -> Result<String, &'static str> {
    project(source, old, new, expected_count, None, |_| Ok(())).map(|p| p.digest)
}

/// Keep every OLD on each specified one-based physical line. The search still
/// counts every occurrence. Return only the number projected to change.
#[cfg(test)]
pub(crate) fn selective_sha256(
    source: &Decoded<'_>,
    old: &str,
    new: &str,
    expected_count: usize,
    keep_lines: &BTreeSet<usize>,
) -> Result<(String, usize), &'static str> {
    project(source, old, new, expected_count, Some(keep_lines), |_| {
        Ok(())
    })
    .map(|p| (p.digest, p.changed))
}

#[derive(Debug)]
pub(crate) struct Projection {
    pub digest: String,
    pub changed: usize,
    pub bytes: usize,
}

#[derive(Debug)]
pub(crate) struct PairError {
    pub reason: &'static str,
    /// Physical line, scalar column, then the two zero-based pair indices.
    pub conflict: Option<[usize; 4]>,
}

#[cfg(test)]
fn project(
    source: &Decoded<'_>,
    old: &str,
    new: &str,
    expected_count: usize,
    keep_lines: Option<&BTreeSet<usize>>,
    emit: impl FnMut([usize; 2]) -> Result<(), &'static str>,
) -> Result<Projection, &'static str> {
    project_with_hits(source, old, new, expected_count, keep_lines, None, emit)
}

/// Derive explicit byte ranges and the expected digest in the same pass.
/// Copy unchanged bytes, including the BOM and noncanonical GBK spellings.
/// Positions refer to the original decoded text, even when an earlier
/// replacement changes the width of the line or contains OLD itself.
pub(crate) fn project_with_hits(
    source: &Decoded<'_>,
    old: &str,
    new: &str,
    expected_count: usize,
    keep_lines: Option<&BTreeSet<usize>>,
    keep_hits: Option<&BTreeSet<(usize, usize)>>,
    emit: impl FnMut([usize; 2]) -> Result<(), &'static str>,
) -> Result<Projection, &'static str> {
    validate_replacement(source, old, new)?;
    let text = &source.text;
    if keep_lines.is_none() && keep_hits.is_none() {
        return hash_matches(source, new, expected_count, text.match_indices(old), emit);
    }
    let ranges = kept_ranges(
        text,
        keep_lines,
        keep_hits.map(|positions| KeptPositions { old, positions }),
    )?;
    let mut planned = expected_count;
    for range in &ranges {
        let kept = text[range.clone()].matches(old).count();
        if kept == 0 {
            return Err("keep_line_without_match");
        }
        planned = planned
            .checked_sub(kept)
            .ok_or("replacement_count_mismatch")?;
    }
    let mut ranges = ranges.into_iter().peekable();
    let mut changes = text.match_indices(old).filter(|&(at, _)| {
        while ranges.next_if(|line| line.end <= at).is_some() {}
        ranges.peek().is_none_or(|line| at < line.start)
    });
    if planned == 0 {
        if changes.next().is_some() {
            return Err("replacement_count_mismatch");
        }
        // A protected file need not support the new text in its encoding.
        return Ok(Projection {
            digest: format!("{:x}", Sha256::digest(source.raw)),
            changed: 0,
            bytes: source.raw.len(),
        });
    }
    hash_matches(source, new, planned, changes, emit)
}

struct KeptPositions<'a> {
    old: &'a str,
    positions: &'a BTreeSet<(usize, usize)>,
}

fn kept_ranges(
    text: &str,
    keep_lines: Option<&BTreeSet<usize>>,
    keep_hits: Option<KeptPositions<'_>>,
) -> Result<Vec<std::ops::Range<usize>>, &'static str> {
    let mut ranges = Vec::new();
    let mut lines = keep_lines.into_iter().flatten().copied().peekable();
    let mut hits = keep_hits
        .as_ref()
        .into_iter()
        .flat_map(|k| k.positions)
        .copied()
        .peekable();
    let mut start = 0;
    for (i, physical) in text.split_inclusive('\n').enumerate() {
        if lines.peek().is_none() && hits.peek().is_none() {
            break;
        }
        let line = i + 1;
        let end = start + physical.len();
        let on_line = |&(row, _): &(usize, usize)| row == line;
        if lines.next_if_eq(&line).is_some() {
            if hits.peek().is_some_and(on_line) {
                return Err("overlapping_keep_hit");
            }
            ranges.push(start..end);
        } else if hits.peek().is_some_and(on_line) {
            // OLD cannot cross lines. Match from the beginning of this line
            // so an overlapping substring cannot masquerade as a source hit.
            let (mut previous, mut column) = (0, 1);
            let old = keep_hits.as_ref().ok_or("keep_hit_without_match")?.old;
            for (at, _) in physical.match_indices(old) {
                column += physical[previous..at].chars().count();
                previous = at;
                if hits.next_if_eq(&(line, column)).is_some() {
                    ranges.push(start + at..start + at + old.len());
                    if !hits.peek().is_some_and(on_line) {
                        break;
                    }
                }
            }
            if hits.peek().is_some_and(on_line) {
                return Err("keep_hit_without_match");
            }
        }
        start = end;
    }
    if lines.next().is_some() {
        return Err("keep_line_without_match");
    }
    if hits.next().is_some() {
        return Err("keep_hit_without_match");
    }
    Ok(ranges)
}

pub(crate) fn valid_replacement_literal(term: &str) -> bool {
    !term.is_empty()
        && term.len() <= MAX_TERM_BYTES
        && !term
            .bytes()
            .any(|b| matches!(b, 0..=8 | 10..=11 | 13..=31 | 127))
}

fn validate_replacement(source: &Decoded<'_>, old: &str, new: &str) -> Result<(), &'static str> {
    if source.raw.len() > MAX_FILE_BYTES {
        return Err("replacement_too_large");
    }
    if !valid_replacement_literal(old) || !valid_replacement_literal(new) {
        return Err("invalid_replacement");
    }
    Ok(())
}

fn hash_matches<'a>(
    source: &Decoded<'_>,
    new: &str,
    expected_count: usize,
    matches: impl Iterator<Item = (usize, &'a str)>,
    mut emit: impl FnMut([usize; 2]) -> Result<(), &'static str>,
) -> Result<Projection, &'static str> {
    let replacement = source.codec.replacement_bytes(new)?;
    // Reject large expansions before hashing even the first occurrence.
    if replacement.len().saturating_mul(expected_count) > MAX_FILE_BYTES {
        return Err("replacement_too_large");
    }
    let mut output = ProjectedFile::new(source);
    let mut count = 0;
    for (start, matched) in matches {
        count += 1;
        if count > expected_count {
            return Err("replacement_count_mismatch");
        }
        emit(output.replace(start, matched, &replacement)?)?;
    }
    if count != expected_count {
        return Err("replacement_count_mismatch");
    }
    output.finish(count)
}

// All edits use original decoded offsets, in increasing order. Hash unchanged
// spans straight from the source so even noncanonical bytes survive.
struct ProjectedFile<'a> {
    source: &'a Decoded<'a>,
    decoded_pos: usize,
    raw_pos: usize,
    hash: Sha256,
    bytes: usize,
    prefix: [u8; 4],
}

impl<'a> ProjectedFile<'a> {
    fn new(source: &'a Decoded<'a>) -> Self {
        let mut prefix = [0; 4];
        prefix[..source.skip].copy_from_slice(&source.raw[..source.skip]);
        Self {
            source,
            decoded_pos: 0,
            raw_pos: source.skip,
            hash: Sha256::new_with_prefix(&source.raw[..source.skip]),
            bytes: source.skip,
            prefix,
        }
    }

    fn append(&mut self, part: &[u8]) -> Result<(), &'static str> {
        if part.len() > MAX_FILE_BYTES - self.bytes {
            return Err("replacement_too_large");
        }
        if self.bytes < self.prefix.len() {
            let len = part.len().min(self.prefix.len() - self.bytes);
            self.prefix[self.bytes..self.bytes + len].copy_from_slice(&part[..len]);
        }
        self.hash.update(part);
        self.bytes += part.len();
        Ok(())
    }

    fn replace(
        &mut self,
        start: usize,
        matched: &str,
        replacement: &[u8],
    ) -> Result<[usize; 2], &'static str> {
        let source = self.source;
        let raw = source.raw;
        let before = source
            .codec
            .raw_len(&source.text[self.decoded_pos..start], &raw[self.raw_pos..]);
        let from = self.raw_pos + before;
        self.append(&raw[self.raw_pos..from])?;
        self.append(replacement)?;
        self.raw_pos = from + source.codec.raw_len(matched, &raw[from..]);
        self.decoded_pos = start + matched.len();
        Ok([from, self.raw_pos])
    }

    fn finish(mut self, changed: usize) -> Result<Projection, &'static str> {
        let source = self.source;
        self.append(&source.raw[self.raw_pos..])?;
        // A new leading character or the join of two GBK spans can form a
        // BOM. Verification must decode the same payload we are projecting.
        let prefix = &self.prefix[..self.bytes.min(self.prefix.len())];
        if Encoding::detect(prefix, source.codec.name()) != Ok((source.codec, source.skip)) {
            return Err("replacement_changes_bom");
        }
        Ok(Projection {
            digest: format!("{:x}", self.hash.finalize()),
            changed,
            bytes: self.bytes,
        })
    }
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
    let source = decoded(raw, encoding)?;
    Ok(literal(&source, needle, context, max_hits))
}

fn literal(source: &Decoded<'_>, needle: &str, context: usize, max_hits: usize) -> Matches {
    // The common case needs neither a compiled regex nor a heap of offsets.
    let mut found = source
        .text
        .match_indices(needle)
        .map(|(start, value)| (start, 0, start + value.len()))
        .peekable();
    let hits = render(source, context, max_hits, &mut found);
    let total = hits.len() + found.count();
    Matches {
        encoding: source.codec.name().to_owned(),
        total,
        counts: vec![total],
        hits,
    }
}

fn line_body(physical: &str) -> &str {
    physical
        .strip_suffix("\r\n")
        .or_else(|| physical.strip_suffix('\n'))
        .unwrap_or(physical)
}

fn render(
    source: &Decoded<'_>,
    context: usize,
    max_hits: usize,
    found: &mut Peekable<impl Iterator<Item = Span>>,
) -> Vec<Hit> {
    let (raw, codec, skip, text) = (source.raw, source.codec, source.skip, source.text.as_ref());
    // Starts are monotonic. Ends can move backwards for nested matches, so
    // measure each retained span from its own start without moving the cursor.
    let (mut utf8_pos, mut raw_pos) = (0, skip);
    let mut raw_at = |end: usize| {
        raw_pos += codec.raw_len(&text[utf8_pos..end], &raw[raw_pos..]);
        utf8_pos = end;
        raw_pos
    };
    let mut hits = Vec::new();
    let mut line_end = 0;
    for (index, physical) in text.split_inclusive('\n').enumerate() {
        if hits.len() == max_hits {
            break;
        }
        let Some(&(next, _, _)) = found.peek() else {
            break;
        };
        let line_start = line_end;
        line_end += physical.len();
        if next >= line_end {
            continue;
        }
        let line = line_body(physical);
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
            let Some((start, pattern, end)) = found.next_if(|&(pos, _, _)| pos < line_end) else {
                break;
            };
            column += text[previous..start].chars().count();
            previous = start;
            let (snippet, clipped) = excerpt(line, start - line_start, end - line_start);
            let byte_start = raw_at(start);
            hits.push(Hit {
                pattern,
                line: index + 1,
                column,
                byte_start,
                byte_end: byte_start + codec.raw_len(&text[start..end], &raw[byte_start..]),
                text: snippet,
                before: before.clone(),
                after: after.clone(),
                clipped: clipped || context_clipped,
            });
        }
    }
    hits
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

    #[test]
    fn projected_length_counts_raw_spans_and_only_unprotected_edits() {
        let raw = utf16("\u{feff}X\nXX", true);
        let source = decoded(&raw, "auto").unwrap();
        for (keep, expected, changed) in [
            (vec![], "\u{feff}🚲\n🚲🚲", 3),
            (vec![1], "\u{feff}X\n🚲🚲", 2),
            (vec![1, 2], "\u{feff}X\nXX", 0),
        ] {
            let lines: BTreeSet<_> = keep.into_iter().collect();
            let selection = (!lines.is_empty()).then_some(&lines);
            let result = project(&source, "X", "🚲", 3, selection, |_| Ok(())).unwrap();
            assert_eq!(result.bytes, utf16(expected, true).len());
            assert_eq!(result.changed, changed);
        }
    }

    #[test]
    fn protected_hits_use_original_scalar_columns_and_emit_only_changed_bytes() {
        let original = "\u{feff}🙂aaaaaa\r\ne\u{301}aa😀aa\naaaa";
        let expected = "\u{feff}🙂aa🚲aaaa\r\ne\u{301}aa😀aa🚲\naaaa";
        let lines = BTreeSet::from([3]);
        let hits = BTreeSet::from([(1, 4), (1, 6), (2, 3)]);
        let check = |raw: &[u8], after: &[u8], offsets: [[usize; 2]; 2]| {
            let source = decoded(raw, "auto").unwrap();
            let mut ranges = Vec::new();
            let result =
                project_with_hits(&source, "aa", "aa🚲", 7, Some(&lines), Some(&hits), |r| {
                    ranges.push(r);
                    Ok(())
                })
                .unwrap();
            assert_eq!(ranges, offsets);
            assert_eq!(result.changed, 2);
            assert_eq!(result.bytes, after.len());
            assert_eq!(result.digest, crate::search::hash(after));
        };
        check(original.as_bytes(), expected.as_bytes(), [[7, 9], [24, 26]]);
        for le in [true, false] {
            check(
                &utf16(original, le),
                &utf16(expected, le),
                [[6, 10], [34, 38]],
            );
        }
    }

    #[test]
    fn protected_hits_require_a_distinct_nonoverlapping_match() {
        let source = decoded(b"aaaaa\nx", "auto").unwrap();
        let check = |lines: Option<&BTreeSet<usize>>, position| {
            let hits = BTreeSet::from([position]);
            project_with_hits(&source, "aa", "b", 2, lines, Some(&hits), |_| {
                panic!("invalid selection emitted an edit")
            })
            .unwrap_err()
        };
        for position in [(0, 1), (1, 0), (1, 2), (1, 4), (1, 5), (2, 1), (3, 1)] {
            assert_eq!(check(None, position), "keep_hit_without_match");
        }
        assert_eq!(
            check(Some(&BTreeSet::from([1])), (1, 3)),
            "overlapping_keep_hit"
        );
    }

    #[test]
    fn protected_gbk_hits_ignore_trail_bytes_and_preserve_aliases() {
        let raw = b"\xa2\xe3\x80\x81AAA\r\n";
        let source = decoded(raw, "gbk").unwrap();
        let mut hits = BTreeSet::from([(1, 4)]);
        let result = project_with_hits(&source, "A", "中", 2, None, Some(&hits), |range| {
            assert_eq!(range, [6, 7]);
            Ok(())
        })
        .unwrap();
        assert_eq!(result.changed, 1);
        assert_eq!(
            result.digest,
            crate::search::hash(b"\xa2\xe3\x80\x81AA\xd6\xd0\r\n")
        );
        hits.insert((1, 5));
        let unchanged = project_with_hits(&source, "A", "🙂", 2, None, Some(&hits), |_| {
            panic!("fully protected file emitted an edit")
        })
        .unwrap();
        assert_eq!(unchanged.changed, 0);
        assert_eq!(unchanged.digest, crate::search::hash(raw));
    }

    #[test]
    fn replacement_preserves_bom_line_endings_and_surrogate_pairs() {
        let original = "\u{feff}🙂aaaaa\r\n中aa\n尾";
        let expected = "\u{feff}🙂🚲🚲a\r\n中🚲\n尾";
        assert_eq!(
            replacement_sha256(
                &decoded(original.as_bytes(), "auto").unwrap(),
                "aa",
                "🚲",
                3
            )
            .unwrap(),
            crate::search::hash(expected.as_bytes())
        );
        for (le, label) in [(true, "utf-16le"), (false, "utf-16be")] {
            let raw = utf16(original, le);
            let output = utf16(expected, le);
            for (skip, encoding) in [(0, "auto"), (2, label)] {
                assert_eq!(
                    replacement_sha256(&decoded(&raw[skip..], encoding).unwrap(), "aa", "🚲", 3)
                        .unwrap(),
                    crate::search::hash(&output[skip..])
                );
            }
        }
    }

    #[test]
    fn replacement_preserves_gbk_aliases_and_ignores_trail_bytes() {
        // Both euro spellings must survive. The first A belongs to a GBK pair.
        let raw = b"\xa2\xe3\x80\x81AA\r\n";
        assert_eq!(
            replacement_sha256(&decoded(raw, "gbk").unwrap(), "A", "中", 1).unwrap(),
            crate::search::hash(b"\xa2\xe3\x80\x81A\xd6\xd0\r\n")
        );
        assert_eq!(
            replacement_sha256(&decoded(raw, "gbk").unwrap(), "€", "x", 2).unwrap(),
            crate::search::hash(b"xx\x81AA\r\n")
        );
        assert_eq!(
            replacement_sha256(&decoded(raw, "gbk").unwrap(), "A", "🙂", 1),
            Err("replacement_unencodable")
        );
    }

    #[test]
    fn protected_lines_preserve_every_original_byte() {
        let original = "\u{feff}🙂aaaaa\r\naa\n\r\n中aaaa\naaaa";
        let expected = "\u{feff}🙂aaaaa\r\n🚲\n\r\n中🚲🚲\naaaa";
        let keep = BTreeSet::from([1, 5]);
        let check = |raw: &[u8], after: &[u8]| {
            let found = scan(raw, "auto", "aa", 0, 1).unwrap();
            assert_eq!(found.total, 7);
            assert_eq!(
                selective_sha256(
                    &decoded(raw, "auto").unwrap(),
                    "aa",
                    "🚲",
                    found.total,
                    &keep
                ),
                Ok((crate::search::hash(after), 3))
            );
        };
        check(original.as_bytes(), expected.as_bytes());
        for le in [true, false] {
            check(&utf16(original, le), &utf16(expected, le));
        }
        // The apparent A on line two is a GBK trail byte.
        let raw = b"\xa2\xe3\x80AA\r\n\x81A\nA";
        assert_eq!(
            selective_sha256(
                &decoded(raw, "gbk").unwrap(),
                "A",
                "中",
                3,
                &BTreeSet::from([1])
            ),
            Ok((crate::search::hash(b"\xa2\xe3\x80AA\r\n\x81A\n\xd6\xd0"), 1))
        );
        assert_eq!(
            selective_sha256(
                &decoded(raw, "gbk").unwrap(),
                "A",
                "🙂",
                3,
                &BTreeSet::from([1, 3])
            ),
            Ok((crate::search::hash(raw), 0))
        );
        assert_eq!(
            selective_sha256(
                &decoded(raw, "gbk").unwrap(),
                "A",
                "🙂",
                3,
                &BTreeSet::from([1])
            ),
            Err("replacement_unencodable")
        );
        for bad in [0, 2, 4, usize::MAX] {
            assert_eq!(
                selective_sha256(
                    &decoded(raw, "gbk").unwrap(),
                    "A",
                    "中",
                    3,
                    &BTreeSet::from([1, bad])
                ),
                Err("keep_line_without_match")
            );
        }
    }

    #[test]
    fn protected_lines_require_exact_counts_and_bounded_output() {
        let keep = BTreeSet::from([1]);
        for count in [0, 1, 2, 4] {
            assert_eq!(
                selective_sha256(&decoded(b"xx\nx", "auto").unwrap(), "x", "y", count, &keep),
                Err("replacement_count_mismatch")
            );
        }
        let long = "a".repeat(MAX_TERM_BYTES);
        let mut raw = b"x".repeat(3000);
        raw.extend_from_slice(b"\nx");
        let mut expected = raw[..3001].to_vec();
        expected.extend_from_slice(long.as_bytes());
        assert_eq!(
            selective_sha256(&decoded(&raw, "auto").unwrap(), "x", &long, 3001, &keep),
            Ok((crate::search::hash(&expected), 1))
        );
        assert_eq!(
            selective_sha256(
                &decoded(&raw, "auto").unwrap(),
                "x",
                &long,
                3001,
                &BTreeSet::from([2])
            ),
            Err("replacement_too_large")
        );
    }

    #[test]
    fn replacement_checks_counts_and_size_independently_of_retained_hits() {
        let raw = vec![b'x'; 3000];
        let found = scan(&raw, "auto", "x", 0, 0).unwrap();
        assert!(found.hits.is_empty());
        assert_eq!(
            replacement_sha256(&decoded(&raw, "auto").unwrap(), "x", "y", found.total).unwrap(),
            crate::search::hash(&vec![b'y'; 3000])
        );
        for count in [2999, 3001] {
            assert_eq!(
                replacement_sha256(&decoded(&raw, "auto").unwrap(), "x", "y", count),
                Err("replacement_count_mismatch")
            );
        }
        let long = "a".repeat(MAX_TERM_BYTES);
        assert_eq!(
            replacement_sha256(&decoded(&raw, "auto").unwrap(), "x", &long, 3000),
            Err("replacement_too_large")
        );
        let count = MAX_FILE_BYTES / MAX_TERM_BYTES;
        let mut exact = vec![b'x'; count];
        assert!(replacement_sha256(&decoded(&exact, "auto").unwrap(), "x", &long, count).is_ok());
        exact.push(b'!');
        assert_eq!(
            replacement_sha256(&decoded(&exact, "auto").unwrap(), "x", &long, count),
            Err("replacement_too_large")
        );
        for bad in ["", "a\0b", "a\nb"] {
            assert_eq!(
                replacement_sha256(&decoded(b"x", "auto").unwrap(), "x", bad, 1),
                Err("invalid_replacement")
            );
        }
    }

    #[test]
    fn projection_reuses_only_the_current_validated_input() {
        let pattern = compile(&["x", "y"], false);
        let (matches, first) = pattern.scan_with_source(b"\x80x", "gbk", 0, 0).unwrap();
        assert!(matches.hits.is_empty());
        assert_eq!(
            replacement_sha256(&first, "x", "y", matches.counts[0]).unwrap(),
            crate::search::hash(b"\x80y")
        );
        // The same decoded euro sign has another spelling. It must retain
        // its own bytes on a later read, even with the same query and counts.
        let (_, second) = pattern.scan_with_source(b"\xa2\xe3x", "gbk", 0, 0).unwrap();
        assert_eq!(second.text, first.text);
        assert_eq!(
            replacement_sha256(&second, "x", "y", 1).unwrap(),
            crate::search::hash(b"\xa2\xe3y")
        );
        assert!(pattern.scan_with_source(b"x\x81", "gbk", 0, 0).is_err());
        assert!(pattern.scan_with_source(b"x\0", "auto", 0, 0).is_err());
    }

    fn positions(result: &Matches) -> Vec<(usize, usize, usize, usize)> {
        result
            .hits
            .iter()
            .map(|h| (h.line, h.column, h.byte_start, h.byte_end))
            .collect()
    }

    fn compile(terms: &[&str], regex: bool) -> Pattern {
        let owned = terms.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Pattern::compile(&owned, regex).unwrap()
    }

    fn spans(result: &Matches) -> Vec<(usize, usize, usize)> {
        result
            .hits
            .iter()
            .map(|h| (h.pattern, h.byte_start, h.byte_end))
            .collect()
    }

    #[test]
    fn selecting_locations_preserves_all_counts_and_validation() {
        for regex in [false, true] {
            let terms = if regex {
                ["N.W", "O.D", "N.W"]
            } else {
                ["NEW", "OLD", "NEW"]
            };
            let bytes = "中 NEW OLD NEW OLD".as_bytes();
            let all = compile(&terms, regex).scan(bytes, "auto", 0, 20).unwrap();
            assert_eq!(all.counts, [2, 2, 2]);
            for n in 0..3 {
                let selected = compile(&terms, regex).with_hit_pattern(Some(n)).unwrap();
                let expected: Vec<_> = all
                    .hits
                    .iter()
                    .filter(|h| h.pattern == n)
                    .cloned()
                    .collect();
                for limit in 0..4 {
                    let result = selected.scan(bytes, "auto", 0, limit).unwrap();
                    assert_eq!(result.counts, all.counts);
                    assert_eq!(result.total, all.total);
                    assert_eq!(result.hits, expected[..limit.min(2)]);
                }
            }
        }
        let zero = compile(&["x", r"\b"], true)
            .with_hit_pattern(Some(0))
            .unwrap();
        assert!(zero
            .scan(b"x", "auto", 0, 1)
            .unwrap_err()
            .contains("zero-width"));
        let large = compile(&["x", "x+"], true)
            .with_hit_pattern(Some(0))
            .unwrap();
        assert_eq!(
            large
                .scan(&vec![b'x'; MAX_REGEX_LINE + 1], "auto", 0, 1)
                .unwrap_err(),
            "regex_line_too_long"
        );
    }

    #[test]
    fn independent_occurrences_overlap_and_ties_follow_input_order() {
        let pattern = compile(&["aba", "ba", "ab", "aba"], false);
        let all = pattern.scan(b"ababa", "auto", 0, 10).unwrap();
        assert_eq!(all.counts, [1, 2, 2, 1]);
        assert_eq!(
            spans(&all),
            [
                (0, 0, 3),
                (2, 0, 2),
                (3, 0, 3),
                (1, 1, 3),
                (2, 2, 4),
                (1, 3, 5)
            ]
        );
        for limit in 0..=7 {
            let page = pattern.scan(b"ababa", "auto", 0, limit).unwrap();
            assert_eq!(page.total, 6);
            assert_eq!(page.counts, all.counts);
            assert_eq!(page.hits, all.hits[..limit.min(6)]);
        }
        let late = compile(&["z", "a"], false)
            .scan(b"aazz", "auto", 0, 1)
            .unwrap();
        assert_eq!(spans(&late), [(1, 0, 1)]);
        assert_eq!(late.counts, [2, 2]);
    }

    #[test]
    fn nested_regex_ranges_keep_original_utf16_offsets() {
        let pattern = compile(&["^🙂目标!", "目.", "标!目", "^🙂", "目标$"], true);
        for le in [true, false] {
            let raw = utf16("\u{feff}头\r\n🙂目标!目标\r\n尾", le);
            let m = pattern.scan(&raw, "auto", 1, 6).unwrap();
            assert_eq!(m.counts, [1, 2, 1, 1, 1]);
            assert_eq!(
                spans(&m),
                [
                    (0, 8, 18),
                    (3, 8, 12),
                    (1, 12, 16),
                    (2, 14, 20),
                    (1, 18, 22),
                    (4, 18, 22)
                ]
            );
            for (hit, col) in m.hits.iter().zip([1, 1, 2, 3, 5, 5]) {
                assert_eq!((hit.line, hit.column), (2, col));
                assert_eq!(hit.text, "🙂目标!目标");
                assert_eq!(hit.before, ["头"]);
                assert_eq!(hit.after, ["尾"]);
            }
        }
    }

    #[test]
    fn gbk_offsets_can_end_before_a_preceding_match() {
        let pattern = compile(&["€中!", "中", "中!", "€"], false);
        let m = pattern.scan(b"\x80\xd6\xd0!\xd6\xd0", "gbk", 0, 5).unwrap();
        assert_eq!(m.counts, [1, 2, 1, 1]);
        assert_eq!(
            spans(&m),
            [(0, 0, 4), (3, 0, 1), (1, 1, 3), (2, 1, 4), (1, 4, 6)]
        );
    }

    #[test]
    fn compiled_regex_is_line_local_and_reusable() {
        let pattern = compile(&["^foo$", "foo(?s:.)+bar", r"\r|\n"], true);
        let m = pattern.scan(b"foo\r\nbar\nfoo\n", "auto", 0, 3).unwrap();
        assert_eq!(m.counts, [2, 0, 0]);
        assert_eq!(positions(&m), [(1, 1, 0, 3), (3, 1, 9, 12)]);
        let m = pattern.scan(b"fooxbar", "auto", 0, 1).unwrap();
        assert_eq!(m.counts, [0, 1, 0]);
        assert_eq!(spans(&m), [(1, 0, 7)]);
        assert!(pattern.scan(b"foo\n\xff", "auto", 0, 0).is_err());
    }

    #[test]
    fn dense_counts_are_independent_of_retention() {
        let raw = vec![b'x'; 250_000];
        let pattern = compile(&["xx", "x", "xxxx", "x"], false);
        let m = pattern.scan(&raw, "auto", 0, 2).unwrap();
        assert_eq!(m.total, 687_500);
        assert_eq!(m.counts, [125_000, 250_000, 62_500, 250_000]);
        assert_eq!(spans(&m), [(0, 0, 2), (1, 0, 1)]);
        let single = compile(&["x"], false).scan(&raw, "auto", 0, 1).unwrap();
        assert_eq!(single, scan(&raw, "auto", "x", 0, 1).unwrap());
        assert_eq!(single.counts, [250_000]);
    }

    #[test]
    fn zero_width_and_resource_limits_never_become_false_absence() {
        assert!(Pattern::compile(&[], false).is_err());
        assert!(Pattern::compile(&vec!["x".into(); 16], false).is_ok());
        assert!(Pattern::compile(&vec!["x".into(); 17], false).is_err());
        assert!(Pattern::compile(&["x".repeat(MAX_TERM_BYTES + 1)], true).is_err());
        for bad in [
            "",
            "\0",
            "a\nb",
            "a\rb",
            "(",
            "^",
            "a*",
            "(?=x)",
            "x{10000000}",
        ] {
            assert!(Pattern::compile(&[bad.to_string()], true).is_err(), "{bad}");
        }
        let boundary = compile(&["x", r"\b"], true);
        for limit in [0, 1] {
            let error = boundary.scan(b"x", "auto", 0, limit).unwrap_err();
            assert!(error.contains("zero-width"));
        }
        let greedy = compile(&["x+"], true);
        assert_eq!(
            greedy
                .scan(&vec![b'x'; MAX_REGEX_LINE + 1], "auto", 0, 0)
                .unwrap_err(),
            "regex_line_too_long"
        );
        let dense = compile(&["."], true);
        assert_eq!(
            dense.scan(&vec![b'x'; 32_768], "auto", 0, 0).unwrap_err(),
            "regex_work_limit"
        );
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
    fn nul_diagnostic_requires_a_decoded_null_character() {
        let reason = scan(b"x\0", "auto", "x", 0, 0).unwrap_err();
        assert!(reason.contains("NUL U+0000"));
        assert_eq!(decode_text(b"x\x01\0", "gbk").unwrap_err().reason, reason);
        assert!(!decode_text(b"x\x01", "auto")
            .unwrap_err()
            .reason
            .contains("NUL"));
        for le in [true, false] {
            let raw = utf16("\u{feff}x", le);
            assert_eq!(decode_text(&raw, "auto").unwrap().1, "x");
            let raw = utf16("\u{feff}x\0", le);
            assert_eq!(decode_text(&raw, "auto").unwrap_err().reason, reason);
        }
        assert!(decode_text(b"x\0\xff", "auto")
            .unwrap_err()
            .reason
            .contains("invalid UTF-8"));
        assert_eq!(
            decode_text(b"\xff\xfex\0", "utf-8").unwrap_err().reason,
            "encoding conflicts with BOM"
        );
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
