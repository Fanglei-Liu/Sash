//! Optional line exceptions chosen from a saved, complete list of OLD hits.
//! The selection belongs to this assertion only, never to the saved query.
use super::{expected_digest, search, Snapshot};
use crate::text::{self, Hit};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn eligible(old: &Snapshot) -> bool {
    if old.query.simultaneous || !old.query.keep_lines.is_empty() || !old.issues.is_empty() {
        return false;
    }
    let mut count = 0;
    let mut first = None;
    let mut multiple_lines = false;
    for entry in old.hits.iter().filter(|e| e.hit.pattern == 0) {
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
        count += 1;
    }
    multiple_lines && old.counts.first() == Some(&count)
}

struct FilePlan<'a> {
    encoding: &'a str,
    lines: BTreeSet<usize>,
    hits: Vec<&'a Hit>,
    protected: usize,
}

#[derive(Default)]
pub(super) struct Selection<'a> {
    files: BTreeMap<String, FilePlan<'a>>,
    pub protected: usize,
}

impl<'a> Selection<'a> {
    pub fn new(old: &'a Snapshot, lines: &[String]) -> Result<Self, &'static str> {
        let mut result = Self::default();
        if lines.is_empty() {
            return Ok(result);
        }
        if !old.query.keep_lines.is_empty() {
            return Err("keep_lines_already_saved");
        }
        if !eligible(old) || old.files.values().any(|f| expected_digest(f).is_err()) {
            return Err("keep_on_verify_unavailable");
        }
        let mut query = old.query.clone();
        query.keep_lines = lines.to_vec();
        for (path, lines) in query.kept()? {
            let file = old.files.get(path).ok_or("keep_line_file_unavailable")?;
            let mut plan = FilePlan {
                encoding: "",
                lines,
                hits: Vec::new(),
                protected: 0,
            };
            let mut missing = plan.lines.clone();
            for e in old
                .hits
                .iter()
                .filter(|e| e.path == path && e.hit.pattern == 0)
            {
                if file.sha256 != e.sha256
                    || (!plan.encoding.is_empty() && plan.encoding != e.encoding)
                {
                    return Err("incompatible_result");
                }
                plan.encoding = &e.encoding;
                plan.hits.push(&e.hit);
                if plan.lines.contains(&e.hit.line) {
                    missing.remove(&e.hit.line);
                    plan.protected += 1;
                }
            }
            if !missing.is_empty() {
                return Err("keep_line_without_match");
            }
            if plan.hits.len() != file.counts[0] {
                return Err("incompatible_result");
            }
            result.protected += plan.protected;
            result.files.insert(path.into(), plan);
        }
        if result.protected >= old.counts[0] {
            return Err("no_planned_replacements");
        }
        Ok(result)
    }

    pub fn changed_count(&self, path: &str) -> Option<usize> {
        self.files.get(path).map(|p| p.hits.len() - p.protected)
    }

    /// Called only on the stable second read. Never open a path from an option.
    pub fn confirmed(&self, old: &Snapshot, path: &str, bytes: &[u8], hash: &str) -> bool {
        let Some(plan) = self.files.get(path) else {
            return false;
        };
        let original = &old.files[path].sha256;
        // Check the selected line numbers even when the entire file stays
        // unchanged. Its digest alone cannot confirm the saved hit metadata.
        let Some(new) = old.query.replacement() else {
            return false;
        };
        let needle = &old.query.query;
        let Some(before) = plan.reconstruct(bytes, needle, new) else {
            return false;
        };
        if search::hash(&before) != *original {
            return false;
        }
        // Reapply the ordinary rule to the authenticated original. This
        // independently checks overlap, line numbers and the planned count.
        let Ok(source) = text::decoded(&before, plan.encoding) else {
            return false;
        };
        text::selective_sha256(&source, needle, new, plan.hits.len(), &plan.lines)
            .is_ok_and(|(expected, n)| expected == hash && n == plan.hits.len() - plan.protected)
    }
}

impl FilePlan<'_> {
    /// Invert only the specific original intervals. Replacing NEW globally
    /// would also alter pre-existing NEW text and matches at edit boundaries.
    fn reconstruct(&self, bytes: &[u8], old: &str, new: &str) -> Option<Vec<u8>> {
        let old = text::literal_bytes(self.encoding, old)?;
        let new = text::literal_bytes(self.encoding, new)?;
        let changes = self.hits.len().checked_sub(self.protected)?;
        let size = bytes
            .len()
            .checked_sub(changes.checked_mul(new.len())?)?
            .checked_add(changes.checked_mul(old.len())?)?;
        if size > search::MAX_FILE as usize {
            return None;
        }
        let mut before = Vec::with_capacity(size);
        let mut pos: usize = 0;
        for hit in &self.hits {
            if hit.byte_end > size || hit.byte_end.checked_sub(hit.byte_start)? != old.len() {
                return None;
            }
            let gap = hit.byte_start.checked_sub(before.len())?;
            let start = pos.checked_add(gap)?;
            before.extend_from_slice(bytes.get(pos..start)?);
            let expected = if self.lines.contains(&hit.line) {
                &old
            } else {
                &new
            };
            pos = start.checked_add(expected.len())?;
            if bytes.get(start..pos)? != expected.as_ref() {
                return None;
            }
            before.extend_from_slice(&old);
        }
        let tail = bytes.get(pos..)?;
        if before.len().checked_add(tail.len())? != size {
            return None;
        }
        before.extend_from_slice(tail);
        Some(before)
    }
}
