//! In-memory plan for the separate Windows writer. A review never grants
//! write access. Every target must still be opened and checked by the host.
use super::{
    baseline, check_selected, compare_index, expected_digest, originals, planned_count, scope,
    search, text, Selection,
};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

struct Target {
    before: String,
    after: String,
    encoding: String,
    edits: Vec<(usize, [usize; 2])>,
}

/// The expected receipt includes untouched protected files and any source
/// literals created by this single pass, including across replacement joins.
pub struct PairedPlan {
    pub files_checked: usize,
    pub protected: usize,
    pub edits: usize,
    files: BTreeMap<String, Target>,
    terms: Vec<String>,
    pattern: text::Pattern,
    context: usize,
    remaining: BTreeMap<(String, usize), Vec<[usize; 2]>>,
    slots: usize,
    budget: usize,
}

/// Replay only a complete original paired review. All rules and exceptions
/// are supplied explicitly by the host, never inferred from an edit count.
/// This writer operation may briefly prevent directory renames on Windows.
pub fn paired_plan(
    root: &Path,
    id: &str,
    terms: &[String],
    scope: scope::Scope,
    keep: &[String],
) -> Result<PairedPlan, String> {
    paired_plan_with_files(root, id, terms, scope, keep, &[]).map(|(plan, _)| plan)
}

/// Resolve whole-file exceptions against the same original paired review.
/// Use the expanded lines in the post-write check for all source patterns.
pub fn paired_plan_with_files(
    root: &Path,
    id: &str,
    terms: &[String],
    scope: scope::Scope,
    keep: &[String],
    keep_files: &[String],
) -> Result<(PairedPlan, Vec<String>), String> {
    let old = baseline(root, id, true)?;
    let lines = super::selection::expand_files(&old, keep, keep_files)?;
    let plan = replay(root, old, terms, scope, &lines)?;
    Ok((plan, lines))
}

/// Resolve numbers and replay the same saved snapshot. The caller must
/// compare the exact expanded write set and count with the returned plan.
/// Use the same quiet checkout as for paired_plan on Windows.
pub fn numbered_paired_plan(
    root: &Path,
    id: &str,
    terms: &[String],
    scope: scope::Scope,
    files: &[usize],
    keep: &[(usize, usize)],
) -> Result<super::NumberedPlan<PairedPlan>, String> {
    let record: super::review::NumberedPairs<search::Snapshot> = crate::store::load(root, id)?;
    let old = record.checked()?;
    let (write, keep_lines) = super::plan::resolve_numbers(&old, files, keep)?;
    let plan = replay(root, old, terms, scope, &keep_lines)?;
    Ok(super::NumberedPlan {
        write,
        keep_lines,
        plan,
    })
}

fn replay(
    root: &Path,
    old: search::Snapshot,
    terms: &[String],
    scope: scope::Scope,
    keep: &[String],
) -> Result<PairedPlan, String> {
    if !old.query.simultaneous
        || !old.query.source_hits_only
        || old.query.scope != scope
        || scope == scope::Scope::Directory
        || old.query.terms() != terms
        || !old.query.keep_lines.is_empty()
        || old.boundary != Some(scope::Boundary::GitRoot)
        || !matches!(old.observation, Some(search::Observation::SinglePass))
        || !old.issues.is_empty()
        || old.hits.len() != originals(&old.counts)
        || old.hits.iter().any(|e| e.hit.clipped)
    {
        return Err("paired_review_required".into());
    }
    let selection = Selection::new(&old, keep)?;
    let edits = planned_count(&old)
        .map_err(|(_, reason)| reason)?
        .checked_sub(selection.protected)
        .filter(|&n| n > 0)
        .ok_or("no_planned_replacements")?;
    let mut query = old.query.clone();
    query.keep_lines = keep.to_vec();
    // A saved-style pair scan computes independent projected hashes and
    // charges the full projected worktree against the verification budget.
    let mut now = search::scan_with_access(root, query, true, scope::Access::Writer)?;
    let confirmed = check_selected(root, &mut now, Some(&old), None, scope::Access::Writer);
    if !now.issues.is_empty()
        || confirmed.paths.len() != old.files.len()
        || compare_index(&old, &now).0 != "passed"
        || now.hits != old.hits
        || now.counts != old.counts
        || now.auto_utf16 != old.auto_utf16
        || now.files.len() != old.files.len()
    {
        return Err("paired_review_changed".into());
    }
    let mut plan = PairedPlan {
        files_checked: now.files.len(),
        protected: selection.protected,
        edits,
        files: BTreeMap::new(),
        terms: terms.to_vec(),
        pattern: text::Pattern::compile(terms, false)?.with_sources(),
        context: now.query.context,
        remaining: BTreeMap::new(),
        slots: search::MAX_HITS,
        budget: search::MAX_DETAIL,
    };
    let kept = now.query.kept()?;
    for (path, file) in &now.files {
        let before = old.files.get(path).ok_or("unexpected_file")?;
        let after = expected_digest(file)?;
        let prior = expected_digest(before)?;
        let selected = selection.changed_count(path);
        let n = file.planned.unwrap_or_else(|| originals(&file.counts));
        if file.sha256 != before.sha256
            || file.counts != before.counts
            || file.gbk_old_roundtrips != before.gbk_old_roundtrips
            || n != selected.unwrap_or_else(|| originals(&before.counts))
            || (selected.is_none() && prior != after)
        {
            return Err("incompatible_projection".into());
        }
        if n == 0 {
            continue;
        }
        if plan.files.len() >= 64 {
            return Err("too_many_targets".into());
        }
        plan.files.insert(
            path.clone(),
            Target {
                before: file.sha256.clone(),
                after: after.into(),
                encoding: String::new(),
                edits: Vec::with_capacity(n),
            },
        );
    }
    // Use fresh reviewed intervals, and compare the resulting image with
    // the separately computed projection before any write.
    for e in now.hits {
        let Some(target) = plan.files.get_mut(&e.path) else {
            plan.record(e)?;
            continue;
        };
        if kept
            .get(e.path.as_str())
            .is_some_and(|rows| rows.contains(&e.hit.line))
        {
            continue;
        }
        target.encoding = e.encoding;
        target
            .edits
            .push((e.hit.pattern, [e.hit.byte_start, e.hit.byte_end]));
    }
    if plan.files.values().map(|t| t.edits.len()).sum::<usize>() != edits {
        return Err("incompatible_projection".into());
    }
    Ok(plan)
}

impl PairedPlan {
    /// Sorted paths and original digests. Require an exact allowlist match.
    pub fn targets(&self) -> impl Iterator<Item = (&str, &str)> {
        self.files
            .iter()
            .map(|(path, t)| (path.as_str(), t.before.as_str()))
    }

    fn record(&mut self, e: search::Entry) -> Result<(), &'static str> {
        self.slots = self.slots.checked_sub(1).ok_or("receipt_budget")?;
        let bytes = serde_json::to_vec(&e).map_err(|_| "receipt_budget")?.len();
        self.budget = self.budget.checked_sub(bytes).ok_or("receipt_budget")?;
        self.remaining
            .entry((e.path, e.hit.pattern))
            .or_default()
            .push([e.hit.line, e.hit.column]);
        Ok(())
    }

    /// Call once per target on bytes from the writer's checked handle.
    /// Discard the entire plan on any error.
    pub fn project(&mut self, path: &str, source: &[u8]) -> Result<Vec<u8>, &'static str> {
        let target = self.files.get(path).ok_or("unexpected_file")?;
        if search::hash(source) != target.before {
            return Err("original_changed");
        }
        let mut out = Vec::with_capacity(source.len());
        let mut cursor = 0;
        for &(index, [start, end]) in &target.edits {
            let gap = source.get(cursor..start).ok_or("invalid_range")?;
            let original = source.get(start..end).ok_or("invalid_range")?;
            // A literal may have a noncanonical spelling in the original
            // code page. Do not re-encode any bytes outside this interval.
            let new = text::literal_bytes(&target.encoding, &self.terms[index + 1])
                .ok_or("replacement_unencodable")?;
            if original.is_empty() || out.len() + gap.len() + new.len() > search::MAX_FILE as usize
            {
                return Err("invalid_range");
            }
            out.extend_from_slice(gap);
            out.extend_from_slice(&new);
            cursor = end;
        }
        out.extend_from_slice(&source[cursor..]);
        if search::hash(&out) != target.after {
            return Err("projection_mismatch");
        }
        let found = self
            .pattern
            .scan(&out, &target.encoding, self.context, self.slots)
            .map_err(|_| "projection_encoding")?;
        if found.hits.len() != originals(&found.counts) {
            return Err("receipt_budget");
        }
        let encoding = target.encoding.clone();
        let after = target.after.clone();
        for hit in found.hits {
            self.record(search::Entry {
                path: path.into(),
                encoding: encoding.clone(),
                sha256: after.clone(),
                hit,
            })?;
        }
        self.files.remove(path);
        Ok(out)
    }

    /// Compare against the actual fresh receipt after all writes.
    pub fn expected_remaining(&self) -> Result<Value, &'static str> {
        if !self.files.is_empty() {
            return Err("incomplete_batch");
        }
        let groups = self.remaining.iter().map(|((path, pattern), positions)| {
            json!({"path": path, "pattern": pattern, "positions": positions})
        });
        Ok(Value::Array(groups.collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch() -> PairedPlan {
        let terms = ["aa", "bba", "X", "Y"].map(String::from).to_vec();
        let target = Target {
            before: search::hash(b"aaa X aa"),
            after: search::hash(b"bbaa Y bba"),
            encoding: "utf-8".into(),
            edits: vec![(0, [0, 2]), (2, [4, 5]), (0, [6, 8])],
        };
        PairedPlan {
            files_checked: 1,
            protected: 0,
            edits: 3,
            files: BTreeMap::from([("a".into(), target)]),
            pattern: text::Pattern::compile(&terms, false)
                .unwrap()
                .with_sources(),
            terms,
            context: 0,
            remaining: BTreeMap::new(),
            slots: search::MAX_HITS,
            budget: search::MAX_DETAIL,
        }
    }

    #[test]
    fn paired_images_verify_original_bytes_and_predict_new_joins() {
        let mut p = batch();
        assert_eq!(p.project("a", b"aaa Y aa"), Err("original_changed"));
        let mut p = batch();
        assert_eq!(p.expected_remaining(), Err("incomplete_batch"));
        assert_eq!(p.project("a", b"aaa X aa").unwrap(), b"bbaa Y bba");
        assert_eq!(
            p.expected_remaining().unwrap(),
            json!([
                {"path":"a","pattern":0,"positions":[[1,3]]}
            ])
        );
    }

    #[test]
    fn paired_image_errors_cannot_produce_a_partial_prediction() {
        for failure in ["receipt_budget", "projection_mismatch", "invalid_range"] {
            let mut p = batch();
            match failure {
                "receipt_budget" => p.budget = 0,
                "projection_mismatch" => p.files.get_mut("a").unwrap().after.clear(),
                _ => p.files.get_mut("a").unwrap().edits[1].1 = [1, 4],
            }
            assert_eq!(p.project("a", b"aaa X aa"), Err(failure));
            assert_eq!(p.expected_remaining(), Err("incomplete_batch"));
        }
    }
}
