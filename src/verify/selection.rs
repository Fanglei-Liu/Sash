//! Optional exceptions chosen from a saved, complete list of OLD hits.
//! The selection belongs to this assertion only, never to the saved query.
use super::{expected_digest, originals, scope, search, Snapshot};
use crate::text::{self, Hit};
use std::collections::{BTreeMap, BTreeSet};

/// Git spelling shared by the Windows writer and its read-only preview on any OS.
/// This is a syntax check only. Never use it as permission to open a path.
pub fn valid_edit_path(name: &str) -> bool {
    !name.starts_with('-')
        && !name.chars().any(|c| c.is_control()
            || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            || "\\:*?\"<>|".contains(c))
        && name.split('/').all(|part| {
            !part.is_empty() && !part.eq_ignore_ascii_case(".git") && scope::valid_name(part)
        })
}

/// Resolve explicit whole-file exceptions from complete original source rows.
/// Replay checks every selected row against fresh hits before any write.
pub(super) fn expand_files(
    old: &Snapshot,
    lines: &[String],
    files: &[String],
) -> Result<Vec<String>, &'static str> {
    if files.is_empty() {
        return Ok(lines.to_vec());
    }
    if lines.len().saturating_add(files.len()) > 128 || !super::review::can_number(old) {
        return Err("keep_files_unavailable");
    }
    let mut selected = BTreeMap::new();
    for file in files {
        if file.len() > 4096
            || !valid_edit_path(file)
            || selected.insert(file.as_str(), BTreeSet::new()).is_some()
        {
            return Err("invalid_keep_file");
        }
    }
    let mut result = lines.to_vec();
    for entry in &old.hits {
        if let Some(rows) = selected.get_mut(entry.path.as_str()) {
            if rows.insert(entry.hit.line) {
                if result.len() == 128 {
                    return Err("too_many_keep_lines");
                }
                result.push(format!("{}:{}", entry.path, entry.hit.line));
            }
        }
    }
    if selected.values().any(BTreeSet::is_empty) {
        return Err("keep_file_without_match");
    }
    // Selection::new also rejects any explicit line repeated by the expansion.
    Ok(result)
}

pub(super) fn eligible(old: &Snapshot) -> bool {
    eligible_sources(old, true)
}

pub(super) fn eligible_hits(old: &Snapshot) -> bool {
    !old.query.simultaneous
        && old.hits.len() > 1
        && super::review::can_number(old)
        && old
            .hits
            .iter()
            .any(|e| e.path.len() <= 4096 && valid_edit_path(&e.path))
        && eligible_sources(old, false)
}

fn eligible_sources(old: &Snapshot, require_multiple_lines: bool) -> bool {
    if !old.query.keep_lines.is_empty() || !old.issues.is_empty() {
        return false;
    }
    // Only a successful paired review can defer its line decisions. A
    // partially retained list must never qualify by its total hit count.
    if old.query.simultaneous
        && (!old.query.source_hits_only
            || !matches!(old.observation, Some(search::Observation::SinglePass))
            || old.boundary != Some(scope::Boundary::GitRoot)
            || old.index_sha256.is_none()
            || old.counts.iter().step_by(2).any(|&n| n == 0)
            || old.hits.iter().any(|e| e.hit.clipped))
    {
        return false;
    }
    let mut counts = vec![0; old.counts.len()];
    let mut first = None;
    let mut multiple_lines = false;
    for entry in old.hits.iter().filter(|e| e.hit.pattern.is_multiple_of(2)) {
        match entry.encoding.as_str() {
            "utf-8" | "utf-16le" | "utf-16be" => {}
            "gbk"
                if old
                    .files
                    .get(&entry.path)
                    .is_some_and(|file| file.gbk_old_roundtrips) => {}
            _ => return false,
        }
        let location = (entry.path.as_str(), entry.hit.line);
        multiple_lines |= *first.get_or_insert(location) != location;
        let Some(n) = counts.get_mut(entry.hit.pattern) else {
            return false;
        };
        *n += 1;
    }
    (!require_multiple_lines || multiple_lines)
        && counts.iter().step_by(2).eq(old.counts.iter().step_by(2))
}

#[derive(Clone, Copy, Default)]
pub(super) struct Exceptions<'a> {
    pub lines: &'a [String],
    pub hits: &'a [String],
}

fn hit_positions(specs: &[String]) -> Result<search::KeptHits, &'static str> {
    let mut kept = search::KeptHits::new();
    let positive = |s: &str| {
        if s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err("invalid_keep_hit");
        }
        s.parse::<usize>().map_err(|_| "invalid_keep_hit")
    };
    for spec in specs {
        let (row, column) = spec.rsplit_once(':').ok_or("invalid_keep_hit")?;
        let (path, line) = row.rsplit_once(':').ok_or("invalid_keep_hit")?;
        if path.len() > 4096 || !valid_edit_path(path) {
            return Err("invalid_keep_hit");
        }
        let position = (positive(line)?, positive(column)?);
        if !kept.entry(path.to_owned()).or_default().insert(position) {
            return Err("duplicate_keep_hit");
        }
    }
    Ok(kept)
}

struct FilePlan<'a> {
    encoding: &'a str,
    lines: BTreeSet<usize>,
    positions: BTreeSet<(usize, usize)>,
    hits: Vec<&'a Hit>,
    protected: usize,
}

#[derive(Default)]
pub(super) struct Selection<'a> {
    files: BTreeMap<String, FilePlan<'a>>,
    terms: Vec<String>,
    pub kept_hits: search::KeptHits,
    pub protected: usize,
}

impl<'a> Selection<'a> {
    pub fn new(old: &'a Snapshot, lines: &[String]) -> Result<Self, &'static str> {
        Self::select(old, Exceptions { lines, hits: &[] })
    }

    pub fn select(
        old: &'a Snapshot,
        Exceptions { lines, hits }: Exceptions<'_>,
    ) -> Result<Self, &'static str> {
        let mut result = Self::default();
        if lines.is_empty() && hits.is_empty() {
            return Ok(result);
        }
        if !old.query.keep_lines.is_empty() {
            return Err("keep_lines_already_saved");
        }
        if !hits.is_empty() {
            if lines.len().saturating_add(hits.len()) > 128 {
                return Err("too_many_keep_exceptions");
            }
            if !eligible_hits(old) {
                return Err("keep_hit_on_verify_unavailable");
            }
            result.kept_hits = hit_positions(hits)?;
        }
        if !lines.is_empty()
            && (!eligible(old) || old.files.values().any(|f| expected_digest(f).is_err()))
        {
            return Err("keep_on_verify_unavailable");
        }
        let mut query = old.query.clone();
        query.keep_lines = lines.to_vec();
        result.terms = query.terms();
        let mut selected = query.kept()?;
        for path in result.kept_hits.keys() {
            selected.entry(path).or_default();
        }
        for (path, lines) in selected {
            let positions = result.kept_hits.get(path).cloned().unwrap_or_default();
            if positions.iter().any(|(line, _)| lines.contains(line)) {
                return Err("overlapping_keep_hit");
            }
            let file = old.files.get(path).ok_or(if positions.is_empty() {
                "keep_line_file_unavailable"
            } else {
                "keep_hit_without_match"
            })?;
            let mut plan = FilePlan {
                encoding: "",
                lines,
                positions,
                hits: Vec::new(),
                protected: 0,
            };
            let mut missing = plan.lines.clone();
            let mut missing_hits = plan.positions.clone();
            let mut counts = vec![0; file.counts.len()];
            for e in old
                .hits
                .iter()
                .filter(|e| e.path == path && e.hit.pattern.is_multiple_of(2))
            {
                if file.sha256 != e.sha256
                    || (!plan.encoding.is_empty() && plan.encoding != e.encoding)
                {
                    return Err("incompatible_result");
                }
                plan.encoding = &e.encoding;
                counts[e.hit.pattern] += 1;
                plan.hits.push(&e.hit);
                if plan.keeps(&e.hit) {
                    missing.remove(&e.hit.line);
                    missing_hits.remove(&(e.hit.line, e.hit.column));
                    plan.protected += 1;
                }
            }
            if !missing.is_empty() {
                return Err("keep_line_without_match");
            }
            if !missing_hits.is_empty() {
                return Err("keep_hit_without_match");
            }
            if !counts.iter().step_by(2).eq(file.counts.iter().step_by(2)) {
                return Err("incompatible_result");
            }
            result.protected += plan.protected;
            result.files.insert(path.into(), plan);
        }
        if result.protected >= originals(&old.counts) {
            return Err("no_planned_replacements");
        }
        Ok(result)
    }

    pub fn changed_count(&self, path: &str) -> Option<usize> {
        self.files.get(path).map(|p| p.hits.len() - p.protected)
    }

    /// Called only on the stable second read. Never open a path from an option.
    pub fn confirmed<'b>(
        &self,
        old: &Snapshot,
        path: &str,
        bytes: &[u8],
        hash: &str,
        codec: impl FnOnce() -> Option<&'b str>,
    ) -> bool {
        let Some(plan) = self.files.get(path) else {
            return false;
        };
        let file = &old.files[path];
        let changes = plan.hits.len() - plan.protected;
        // Keeping a line can leave only a set of cancelling edits in
        // this file. Apply the same refusal as a find-time exception.
        if old.query.simultaneous && changes != 0 && hash == file.sha256 {
            return false;
        }
        // Check the selected line numbers even when the entire file stays
        // unchanged. Its digest alone cannot confirm the saved hit metadata.
        let Some(before) = plan.reconstruct(bytes, &self.terms) else {
            return false;
        };
        if search::hash(&before) != file.sha256 {
            return false;
        }
        // Reapply the ordinary rule to the authenticated original. This
        // independently checks overlap, line numbers and the planned count.
        let Some(source) = codec().and_then(|name| text::decoded(&before, name).ok()) else {
            return false;
        };
        if source.encoding() != plan.encoding {
            return false;
        }
        // A digest authenticates bytes, not the stored coordinates. Check
        // every original column, even when two choices yield equal bytes.
        if !plan.positions.is_empty()
            && !source
                .literal_positions(&self.terms[0], plan.hits.len() + 1)
                .into_iter()
                .eq(plan.hits.iter().map(|hit| [hit.line, hit.column]))
        {
            return false;
        }
        if old.query.simultaneous {
            text::project_pairs(
                &source,
                &self.terms,
                &file.counts,
                Some(&plan.lines),
                |_, _| Ok(()),
            )
            .is_ok_and(|p| p.digest == hash && p.changed == changes)
        } else {
            text::project_with_hits(
                &source,
                &self.terms[0],
                &self.terms[1],
                plan.hits.len(),
                Some(&plan.lines),
                self.kept_hits.get(path),
                |_| Ok(()),
            )
            .is_ok_and(|p| p.digest == hash && p.changed == changes)
        }
    }
}

impl FilePlan<'_> {
    fn keeps(&self, hit: &Hit) -> bool {
        self.lines.contains(&hit.line) || self.positions.contains(&(hit.line, hit.column))
    }

    /// Invert only the specific original intervals. Replacing NEW globally
    /// would also alter pre-existing NEW text and matches at edit boundaries.
    fn reconstruct(&self, bytes: &[u8], terms: &[String]) -> Option<Vec<u8>> {
        // Unused terms need not be representable in this file's encoding.
        // Each source index is even. Each corresponding target follows it.
        let encoded = terms
            .iter()
            .map(|s| text::literal_bytes(self.encoding, s))
            .collect::<Vec<_>>();
        let literal = |i: usize| encoded.get(i)?.as_deref();
        let mut size = bytes.len();
        for hit in &self.hits {
            if !self.keeps(hit) {
                size = size
                    .checked_sub(literal(hit.pattern + 1)?.len())?
                    .checked_add(literal(hit.pattern)?.len())?;
            }
        }
        if size > search::MAX_FILE as usize {
            return None;
        }
        let mut before = Vec::with_capacity(size);
        let mut pos: usize = 0;
        for hit in &self.hits {
            let old = literal(hit.pattern)?;
            if hit.byte_end > size || hit.byte_end.checked_sub(hit.byte_start)? != old.len() {
                return None;
            }
            let gap = hit.byte_start.checked_sub(before.len())?;
            let start = pos.checked_add(gap)?;
            before.extend_from_slice(bytes.get(pos..start)?);
            let expected = if self.keeps(hit) {
                old
            } else {
                literal(hit.pattern + 1)?
            };
            pos = start.checked_add(expected.len())?;
            if bytes.get(start..pos)? != expected {
                return None;
            }
            before.extend_from_slice(old);
        }
        let tail = bytes.get(pos..)?;
        if before.len().checked_add(tail.len())? != size {
            return None;
        }
        before.extend_from_slice(tail);
        Some(before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_inverse_uses_original_byte_ranges_even_when_targets_repeat() {
        let encode = |s: &str| {
            s.encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect::<Vec<_>>()
        };
        let original = encode("\u{feff}🍐 dog+a\r\ndog a\r\n");
        let edited = encode("\u{feff}🍐 a+🍐\r\ndog a\r\n");
        let terms = ["a", "🍐", "dog", "a"].map(String::from);
        let matches = text::Pattern::compile(&terms, false)
            .unwrap()
            .with_sources()
            .scan(&original, "auto", 0, 10)
            .unwrap();
        let mut plan = FilePlan {
            encoding: &matches.encoding,
            lines: BTreeSet::from([2]),
            positions: BTreeSet::new(),
            hits: matches.hits.iter().collect(),
            protected: 2,
        };
        assert_eq!(plan.reconstruct(&edited, &terms), Some(original));
        assert!(plan
            .reconstruct(&encode("\u{feff}🍐 🍐+🍐\r\ndog a\r\n"), &terms)
            .is_none());
        // A duplicate original offset must not be applied twice.
        plan.hits.insert(1, plan.hits[0]);
        assert!(plan.reconstruct(&edited, &terms).is_none());
    }
}
