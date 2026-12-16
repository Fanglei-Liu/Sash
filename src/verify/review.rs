//! A complete, read-only projection of the original source hits. Saved pages
//! remain usable for show and verify. Numbers refer only to this review.
use super::{scope, search_result, Query, Selection, Snapshot};
use crate::{search, text::Hit};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// Display choices only. Never store a suggested rule in the search or plan.
#[derive(Debug, Default, clap::Args)]
pub struct PreviewOptions {
    /// With --review, suggest replacing every OLD. No selection or approval
    #[arg(long, requires = "review", conflicts_with = "preview_keep_prefix")]
    pub preview_all: bool,
    /// With --review, suggest retaining OLD on lines starting with this exact text
    #[arg(long, requires = "review", value_name = "TEXT")]
    pub preview_keep_prefix: Option<String>,
    /// With --review, suggest keeping all OLD in one exact root-relative file. Repeat per file
    #[arg(
        long = "preview-keep-file",
        requires = "review",
        conflicts_with = "preview_all",
        value_name = "PATH"
    )]
    pub preview_keep_files: Vec<String>,
    /// With --review, protect lines where every OLD is inside existing NEW. Refuse mixed lines
    #[arg(long, requires = "review", conflicts_with = "preview_all")]
    pub preview_keep_new: bool,
}

fn visible(v: &str) -> bool {
    !v.is_empty() && !v.chars().any(|c| c.is_control() ||
        matches!(c,'\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

impl PreviewOptions {
    pub fn requested(&self) -> bool {
        self.preview_all || self.has_exceptions()
    }

    fn has_exceptions(&self) -> bool {
        self.preview_keep_prefix.is_some()
            || self.preview_keep_new
            || !self.preview_keep_files.is_empty()
    }

    fn validate(&self) -> Result<BTreeSet<&str>, &'static str> {
        if self.preview_all && self.has_exceptions() {
            return Err("conflicting_preview_rules");
        }
        if let Some(prefix) = &self.preview_keep_prefix {
            if prefix.len() > 4096 || !visible(prefix) {
                return Err("invalid_preview_prefix");
            }
        }
        if self.preview_keep_files.len() > 128 {
            return Err("too_many_preview_files");
        }
        let mut files = BTreeSet::new();
        for path in &self.preview_keep_files {
            if path.len() > 4096 || !super::valid_edit_path(path) {
                return Err("invalid_preview_file");
            }
            if !files.insert(path.as_str()) {
                return Err("duplicate_preview_file");
            }
        }
        Ok(files)
    }

    fn attach(&self, s: &Snapshot, files: &BTreeSet<&str>, data: &mut Value) {
        let prefix = self.preview_keep_prefix.as_deref();
        let mut rule = json!({});
        if self.preview_all {
            rule["all"] = json!(true);
        }
        if let Some(p) = prefix {
            rule["keep_prefix"] = json!(p);
        }
        if !files.is_empty() {
            rule["keep_files"] = json!(self.preview_keep_files);
        }
        if self.preview_keep_new {
            rule["keep_new"] = json!(true);
        }
        data["preview"] = match suggestion(s, prefix, self.preview_keep_new, files) {
            Ok((expect, write, keep)) => {
                json!({"rule":rule,"expect":expect,"write":write,"keep_lines":keep})
            }
            Err(reason) => {
                data["verdict"] = json!("unknown");
                data["reason"] = json!(reason);
                if reason == "mixed_old_and_new_line"
                    && data["baseline"]["keep_hit_on_verify"] == true
                    && data["hint"].is_null()
                {
                    data["hint"] = json!("Stop. Review again without preview flags. If the task identifies the exact OLD matches to keep, use original PATH:LINE:COLUMN positions (--keep-hit or keep_hits).");
                }
                json!({"rule":rule,"unavailable":reason})
            }
        };
    }
}

// Match both terms independently, just as the literal scanner does. Compare
// byte ranges in the same decoded line, never raw-file offsets or columns.
// This preview exempts whole lines only. A partial overlap is ambiguous too.
fn existing_line(line: &str, old: &str, new: &str) -> Result<bool, &'static str> {
    let mut targets = line.match_indices(new).peekable();
    if targets.peek().is_none() {
        return Ok(false);
    }
    for (at, _) in line.match_indices(old) {
        while targets
            .peek()
            .is_some_and(|(start, _)| start + new.len() <= at)
        {
            targets.next();
        }
        if !targets
            .peek()
            .is_some_and(|&(start, _)| start <= at && at + old.len() <= start + new.len())
        {
            return Err("mixed_old_and_new_line");
        }
    }
    Ok(true)
}

// Only count complete, uncut OLD lines. The same line may contain many hits.
// Reuse the real verify-time selection rules, including the GBK round-trip guard.
fn suggestion<'a>(
    s: &'a Snapshot,
    prefix: Option<&str>,
    keep_new: bool,
    files: &BTreeSet<&str>,
) -> Result<(usize, Vec<&'a str>, Vec<String>), &'static str> {
    // A readable query can still produce an unusable edit, for example
    // a control character in NEW or a literal parsed as a writer option.
    if [&s.query.query, &s.query.also[0]]
        .iter()
        .any(|v| !visible(v) || v.starts_with('-'))
    {
        return Err("unsupported_preview_literal");
    }
    let mut keep = Vec::new();
    if prefix.is_some() || keep_new || !files.is_empty() {
        // Never expand the user's scope or resolve a file against the live tree.
        // A directory, case mismatch or selected file without OLD is not a match.
        for &path in files {
            if s.files.get(path).is_none_or(|file| file.counts[0] == 0) {
                return Err("keep_file_not_found");
            }
        }
        let (old, new) = (&s.query.query, &s.query.also[0]);
        if keep_new && !new.contains(old.as_str()) {
            return Err("new_does_not_contain_old");
        }
        if keep_new && s.counts[1] == 0 {
            return Err("new_not_found");
        }
        let mut seen = BTreeSet::new();
        let mut editable = false;
        let mut found_prefix = false;
        for e in &s.hits {
            if !seen.insert((&e.path, e.hit.line)) {
                continue;
            }
            let by_prefix = prefix.is_some_and(|p| e.hit.text.starts_with(p));
            found_prefix |= by_prefix;
            let protected = by_prefix || files.contains(e.path.as_str());
            if protected || (keep_new && existing_line(&e.hit.text, old, new)?) {
                if keep.len() == 128 {
                    return Err("too_many_exceptions");
                }
                keep.push(format!("{}:{}", e.path, e.hit.line));
            } else {
                editable = true;
            }
        }
        if prefix.is_some() && !found_prefix {
            return Err("prefix_not_found");
        }
        if !editable {
            return Err("no_edits");
        }
    }
    let selection = Selection::new(s, &keep).map_err(|reason| match reason {
        "no_planned_replacements" => "no_edits",
        "keep_on_verify_unavailable" => "exceptions_unavailable",
        other => other,
    })?;
    let expect = s.counts[0] - selection.protected;
    if expect == 0 {
        return Err("no_edits");
    }
    let mut write = Vec::new();
    for (path, file) in &s.files {
        if file.counts[0] == 0 {
            continue;
        }
        if !super::valid_edit_path(path) {
            return Err("unsupported_preview_path");
        }
        if selection.changed_count(path).unwrap_or(file.counts[0]) > 0 {
            if s.query.scope == scope::Scope::Working
                && path
                    .rsplit('/')
                    .next()
                    .is_some_and(|p| p.eq_ignore_ascii_case(".gitignore"))
            {
                return Err("working_ignore_rule");
            }
            if write.len() == 64 {
                return Err("too_many_targets");
            }
            write.push(path.as_str());
        }
    }
    Ok((expect, write, keep))
}

pub fn find_review(root: &Path, query: Query) -> Result<Value, String> {
    review_with_preview(root, query, PreviewOptions::default())
}

pub fn review_with_preview(
    root: &Path,
    query: Query,
    preview: PreviewOptions,
) -> Result<Value, String> {
    review(root, query, preview, false)
}

/// Only an explicit numbered review can supply file numbers to an editor.
/// A saved result is evidence of the mapping, never permission to edit.
pub fn numbered_review(root: &Path, query: Query) -> Result<Value, String> {
    review(root, query, PreviewOptions::default(), true)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Numbered<T> {
    pub numbered_v1: T,
}

impl Numbered<Snapshot> {
    pub(super) fn checked(self) -> Result<Snapshot, String> {
        let s = self.numbered_v1;
        s.query.check_saved_encoding()?;
        if s.query.simultaneous || s.query.source_hits_only || !can_number(&s) {
            return Err("incompatible_numbered_review".into());
        }
        Ok(s)
    }
}

// Keep the two number spaces distinct. An ordinary paired observation does
// not establish that its caller reviewed a numbered mapping.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NumberedPairs<T> {
    pub numbered_pairs_v1: T,
}

impl NumberedPairs<Snapshot> {
    pub(super) fn checked(self) -> Result<Snapshot, String> {
        let s = self.numbered_pairs_v1;
        super::check_pair_record(&s, true)?;
        s.query.check_saved_encoding()?;
        if !can_number(&s) {
            return Err("incompatible_numbered_review".into());
        }
        Ok(s)
    }
}

pub(super) fn can_number(s: &Snapshot) -> bool {
    let mode = if s.query.simultaneous {
        s.query.source_hits_only
            && s.counts.iter().step_by(2).all(|&n| n != 0)
            && s.hits.len() == super::originals(&s.counts)
    } else {
        s.query.replacement().is_some()
            && s.query.hit_pattern == Some(0)
            && s.counts.len() == 2
            && s.counts[0] != 0
            && s.counts[0] == s.hits.len()
            && s.hits.iter().all(|e| e.hit.pattern == 0)
    };
    mode && s.query.keep_lines.is_empty()
        && matches!(s.observation, Some(super::search::Observation::SinglePass))
        && s.boundary == Some(scope::Boundary::GitRoot)
        && s.index_sha256.is_some()
        && s.issues.is_empty()
        && s.hits.iter().all(|e| !e.hit.clipped)
        && s.files
            .values()
            .all(|f| f.counts.len() == s.counts.len() && super::expected_digest(f).is_ok())
}

// Number only files containing original sources, before any line is kept.
// Use this exact ordering both for display and for resolving a selection.
pub(super) fn groups(s: &Snapshot) -> BTreeMap<(&str, &str), Vec<&Hit>> {
    let mut groups = BTreeMap::new();
    for entry in &s.hits {
        groups
            .entry((entry.path.as_str(), entry.encoding.as_str()))
            .or_insert_with(Vec::new)
            .push(&entry.hit);
    }
    groups
}

fn review(
    root: &Path,
    mut query: Query,
    preview: PreviewOptions,
    numbered: bool,
) -> Result<Value, String> {
    let protected_files = preview.validate()?;
    let pairs = query.simultaneous;
    if pairs && preview.requested() {
        return Err("paired_review_requires_external_selection".into());
    }
    if !pairs && query.replacement().is_none() {
        return Err("replacement_requires_two_distinct_working_tree_literals".into());
    }
    if query.scope == scope::Scope::Directory {
        return Err("git_root_required".into());
    }
    if pairs {
        if numbered && !query.keep_lines.is_empty() {
            return Err("review_requires_old_hits_before_line_selection".into());
        }
        query.source_hits_only = true;
    } else if !query.keep_lines.is_empty() || query.hit_pattern.is_some_and(|p| p != 0) {
        return Err("review_requires_old_hits_before_line_selection".into());
    } else {
        query.hit_pattern = Some(0);
    }
    let mut decoders = BTreeMap::new();
    let s = search::scan_for_review(root, query, &mut decoders)?;
    let mut data = search_result(root, &s, false, numbered)?;
    data["kind"] = json!(if pairs {
        "pair_review"
    } else {
        "search_review"
    });
    if let Some(reason) = refusal(&s, &data) {
        // Keep counts, the diagnostic first page, and any saved ID. A
        // complete scan can still be insufficient to review every line.
        data["verdict"] = json!("unknown");
        data["reason"] = json!(reason);
        return Ok(data);
    }
    let object = data.as_object_mut().expect("search result object");
    for field in ["page", "has_more", "hits"] {
        object.remove(field);
    }
    let numbered = numbered && can_number(&s);
    if numbered {
        data["kind"] = json!(if pairs {
            "numbered_pair_review"
        } else {
            "numbered_review"
        });
    }
    // Only complete source rows can tell us which files have no OLD hits.
    // Each file has one decoder and one group even in a paired review.
    let mut hidden_utf16 = s.auto_utf16.len();
    let files: Vec<_> = groups(&s)
        .into_iter()
        .enumerate()
        .map(|(i, ((path, encoding), hits))| {
            if hidden_utf16 > 0 && encoding.starts_with("utf-16") && s.auto_utf16.contains(path) {
                hidden_utf16 -= 1;
            }
            let mut file = if pairs {
                file_review(path, encoding, &hits, |h| [h.pattern, h.column])
            } else {
                file_review(path, encoding, &hits, |h| h.column)
            };
            if numbered {
                file["file"] = json!(i + 1);
            }
            file
        })
        .collect();
    // Source rows already name their decoders. When some files have no
    // rows, account for the whole selection without exposing more paths.
    if s.files.len() > files.len() {
        data["text_check"] = json!({
            "strictly_decoded": decoders,
            "nul_free": true,
            "without_old": s.files.len() - files.len(),
        });
    }
    if hidden_utf16 > 0 {
        data["auto_utf16_without_hits"] = json!(hidden_utf16);
        if data.get("hint").is_none() {
            data["hint_code"] = json!("auto_utf16");
            data["hint"] = json!("UTF-16 detected outside the OLD hits. For UTF-8 only, stop and repeat with explicit UTF-8 rules.");
        }
    }
    data["review"] = json!({"files": files});
    if preview.requested() {
        preview.attach(&s, &protected_files, &mut data);
    }
    Ok(data)
}

fn refusal(s: &Snapshot, data: &Value) -> Option<&'static str> {
    if !s.issues.is_empty() {
        Some("review_incomplete_search")
    } else if !data["id"].is_string() {
        Some("review_not_saved")
    } else if data["baseline"]["index_ready"] != true {
        Some("review_index_unavailable")
    } else if data["hit_capture_complete"] != true {
        Some("review_incomplete_capture")
    } else if s.hits.iter().any(|e| e.hit.clipped) {
        Some("review_clipped_line")
    } else if (s.query.simultaneous || s.counts[0] != 0) && data["baseline"]["exact_ready"] != true
    {
        Some("review_baseline_unavailable")
    } else {
        None
    }
}

fn file_review<T: Serialize>(
    path: &str,
    encoding: &str,
    hits: &[&Hit],
    position: impl Fn(&Hit) -> T,
) -> Value {
    // A line may recur across pages or in overlapping context windows.
    // Only the matched rows carry selectable OLD columns.
    let mut rows = BTreeMap::new();
    let mut nearby = BTreeMap::new();
    for h in hits {
        let (columns, _) = rows.entry(h.line).or_insert_with(|| {
            for (index, text) in h.before.iter().enumerate() {
                nearby.insert(h.line - h.before.len() + index, text);
            }
            for (index, text) in h.after.iter().enumerate() {
                nearby.insert(h.line + 1 + index, text);
            }
            (Vec::new(), &h.text)
        });
        columns.push(position(h));
    }
    for line in rows.keys() {
        nearby.remove(line);
    }
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(line, (columns, text))| (line, columns, text))
        .collect();
    let mut file = json!({"path": path, "encoding": encoding, "count": hits.len(), "rows": rows});
    if !nearby.is_empty() {
        file["nearby"] = json!(nearby.into_iter().collect::<Vec<_>>());
    }
    file
}
