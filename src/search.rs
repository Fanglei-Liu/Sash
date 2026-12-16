//! Gather observations independently of pagination and assertion semantics.
use crate::{
    filters::Globs,
    scope::{self, Issue, Scope},
    text::{self, Hit},
};
use globset::{GlobBuilder, GlobMatcher};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_FILE: u64 = 8 * 1024 * 1024;
pub(crate) const MAX_HITS: usize = 2048;
pub(crate) const MAX_DETAIL: usize = 6 * 1024 * 1024;
const MAX_SCAN: usize = 512 * 1024 * 1024;
const MAX_FILES: usize = 40_000;

#[derive(Clone, Debug, Serialize, Deserialize, clap::Args)]
pub struct Query {
    /// First literal or line-oriented regex
    #[arg(
        required = false,
        required_unless_present_any = ["pair", "terms_stdin"],
        default_value_if("pair", clap::builder::ArgPredicate::IsPresent, ""),
        default_value_if("terms_stdin", clap::builder::ArgPredicate::IsPresent, "")
    )]
    pub query: String,
    /// Include another pattern in the same scan, repeatable
    #[serde(default)]
    #[arg(long)]
    pub also: Vec<String>,
    /// Pair QUERY and --also in order. For leading dashes use --also=VALUE and put -- QUERY last
    #[arg(long, conflicts_with_all = ["regex", "commit", "hit_pattern", "plan", "no_store"])]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub simultaneous: bool,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub source_hits_only: bool,
    /// Only retain locations for this zero-based pattern. Count all patterns
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[arg(long)]
    pub hit_pattern: Option<usize>,
    /// Preserve all OLD matches on this exact path and line during byte verification
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[arg(long = "keep-line", value_name = "PATH:LINE")]
    pub keep_lines: Vec<String>,
    /// Treat each term as a Rust regular expression
    #[serde(default)]
    #[arg(long)]
    pub regex: bool,
    /// Search exact Git commit bytes by full local object ID
    #[serde(default)]
    #[arg(long)]
    pub commit: Option<String>,
    /// Git-tracked, tracked plus non-ignored files, or a directory walk
    #[arg(long, value_enum, default_value = "tracked")]
    pub scope: Scope,
    /// Restrict to a root-relative file or directory, repeatable
    #[arg(long = "path")]
    pub paths: Vec<String>,
    /// Include matching files. Use --path src -g '*.rs' recursively. '.env' selects only that name
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[arg(short = 'g', long = "glob")]
    pub globs: Vec<String>,
    /// Default UTF-8. Detect UTF-8 and UTF-16 BOMs. Root-relative rules include '**/*.csv=utf-8' to require UTF-8 or '**/*.ini=gbk'. Last match wins
    #[arg(long = "encoding", value_name = "GLOB=ENCODING")]
    pub encoding: Vec<String>,
    /// Decode a literal file or directory within the selection, e.g. legacy=gbk. Repeat for disjoint paths
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[arg(long = "encoding-path", value_name = "PATH=ENCODING")]
    pub encoding_paths: Vec<String>,
    /// Adjacent lines to retain, from 0 through 5
    #[arg(long, default_value_t = 0)]
    pub context: usize,
    /// Results per page, from 1 through 100
    #[arg(long, default_value_t = 10)]
    pub limit: usize,
}

impl Query {
    /// Resolve suffixes before saving so readers can replay the exact file filter.
    pub fn with_suffixes(mut self, suffixes: Vec<String>) -> Result<Self, String> {
        if suffixes.is_empty() {
            return Ok(self);
        }
        if !self.globs.is_empty() {
            return Err("conflicting_file_filters".into());
        }
        if suffixes.len() > 64 {
            return Err("query_out_of_bounds".into());
        }
        for suffix in suffixes {
            if suffix.len() > 4095
                || !suffix.starts_with('.')
                || suffix.starts_with("..")
                || suffix.ends_with('.')
                || suffix.contains(['/', '\\', ':', '*', '?', '[', ']', '{', '}'])
                || suffix.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                return Err("invalid_suffix".into());
            }
            self.globs.push(format!("*{suffix}"));
        }
        Ok(self)
    }

    // Only a new search can adopt normalized rules. Reinterpreting an older
    // observation could change both its counts and its replacement bytes.
    pub(crate) fn check_saved_encoding(&self) -> Result<(), &'static str> {
        for rule in &self.encoding {
            if !canonical_encoding(rule).is_ok_and(|normalized| normalized == *rule) {
                return Err("encoding_rule_requires_new_search");
            }
        }
        for rule in &self.encoding_paths {
            if !canonical_path_rule(rule).is_ok_and(|normalized| normalized == *rule) {
                return Err("encoding_rule_requires_new_search");
            }
        }
        Ok(())
    }

    // These names are only looked up in the selected file map. They never
    // expand the scan or cause a path supplied here to be opened.
    pub(crate) fn kept(&self) -> Result<BTreeMap<&str, BTreeSet<usize>>, &'static str> {
        if self.keep_lines.len() > 128 {
            return Err("too_many_keep_lines");
        }
        if !self.keep_lines.is_empty() && !self.simultaneous && self.replacement().is_none() {
            return Err("keep_line_requires_two_distinct_working_tree_literals");
        }
        let mut rows = BTreeMap::<&str, BTreeSet<usize>>::new();
        for spec in &self.keep_lines {
            let (path, n) = spec.rsplit_once(':').ok_or("invalid_keep_line")?;
            if path.len() > 4096
                || path.split('/').any(|p| matches!(p, "" | "." | ".."))
                || path.contains(['\\', ':'])
                || path.chars().any(char::is_control)
                || !n.bytes().all(|c| c.is_ascii_digit())
            {
                return Err("invalid_keep_line");
            }
            let line = n
                .parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("invalid_keep_line")?;
            if !rows.entry(path).or_default().insert(line) {
                return Err("duplicate_keep_line");
            }
        }
        Ok(rows)
    }

    pub(crate) fn guarded_encoding(&self) -> bool {
        self.encoding.iter().any(|rule| {
            rule.rsplit_once('=')
                .is_some_and(|(pat, codec)| bare_override(pat, codec))
        })
    }

    pub(crate) fn terms(&self) -> Vec<String> {
        std::iter::once(&self.query)
            .chain(&self.also)
            .cloned()
            .collect()
    }

    pub(crate) fn replacement(&self) -> Option<&str> {
        match self.also.as_slice() {
            [new]
                if !self.simultaneous
                    && self.commit.is_none()
                    && !self.regex
                    && *new != self.query =>
            {
                Some(new)
            }
            _ => None,
        }
    }

    pub(crate) fn check_pairs(&self) -> Result<(), &'static str> {
        if self.regex || self.commit.is_some() || self.hit_pattern.is_some() {
            return Err("pairs_require_working_tree_literals");
        }
        if !(3..=15).contains(&self.also.len()) || self.also.len().is_multiple_of(2) {
            return Err("expected_two_to_eight_pairs");
        }
        let terms: Vec<_> = std::iter::once(&self.query).chain(&self.also).collect();
        let mut seen = BTreeSet::new();
        for pair in terms.as_chunks::<2>().0 {
            if pair[0] == pair[1] || !seen.insert(pair[0]) {
                return Err("pairs_require_distinct_sources_and_nonidentity_edits");
            }
            if pair
                .iter()
                .any(|term| !text::valid_replacement_literal(term))
            {
                return Err("invalid_replacement");
            }
        }
        Ok(())
    }

    pub(crate) fn rules(&self) -> Result<Rules, String> {
        if self.simultaneous {
            self.check_pairs()?;
        } else if self.source_hits_only {
            return Err("source_hits_require_pairs".into());
        }
        if !(1..=100).contains(&self.limit)
            || self.context > 5
            || self.query.len() > 4096
            || self.encoding.len() > 64
            || self.encoding_paths.len() > 64
            || self.paths.len() > 128
            || self.paths.iter().any(|p| p.len() > 4096)
        {
            return Err("query_out_of_bounds".into());
        }
        text::scan(&[], "auto", &self.query, 0, 0)?;
        if !self.encoding.is_empty() && !self.encoding_paths.is_empty() {
            return Err("conflicting_encoding_rules".into());
        }
        let mut paths: Vec<(String, String)> = Vec::new();
        for rule in &self.encoding_paths {
            let (prefix, codec) = rule.rsplit_once('=').ok_or("invalid_encoding_path")?;
            text::scan(&[], codec, "x", 0, 0)?;
            if paths
                .iter()
                .any(|(other, _)| under(other, prefix) || under(prefix, other))
            {
                return Err("overlapping_encoding_paths".into());
            }
            paths.push((prefix.to_owned(), codec.to_owned()));
        }
        let globs = self
            .encoding
            .iter()
            .map(|rule| {
                let (pat, codec) = rule
                    .rsplit_once('=')
                    .filter(|(p, _)| !p.is_empty() && p.len() <= 1024)
                    .ok_or("expected GLOB=ENCODING")?;
                text::scan(&[], codec, "x", 0, 0)?;
                let glob = GlobBuilder::new(pat)
                    .literal_separator(true)
                    .build()
                    .map_err(|e| e.to_string())?;
                Ok((glob.compile_matcher(), codec.to_owned()))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Rules { globs, paths })
    }
}

pub(crate) struct Rules {
    globs: Vec<(GlobMatcher, String)>,
    paths: Vec<(String, String)>,
}

fn under(path: &str, prefix: &str) -> bool {
    path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|tail| tail.starts_with('/'))
}

fn canonical_path_rule(rule: &str) -> Result<String, &'static str> {
    let (path, codec) = rule
        .rsplit_once('=')
        .filter(|(p, c)| p.len() <= 4096 && !c.is_empty())
        .ok_or("invalid_encoding_path")?;
    let prefix = scope::relative(path).map_err(|_| "invalid_encoding_path")?;
    if prefix.is_empty()
        || prefix.contains(['\\', ':', '*', '?'])
        || prefix.chars().any(char::is_control)
    {
        return Err("invalid_encoding_path");
    }
    Ok(format!("{prefix}={codec}"))
}

// Paths in the inventory have no "." components. Compiling "./src/*"
// verbatim silently falls back to auto, which can decode GBK bytes as valid
// but entirely different UTF-8. Save exactly the pattern used by the scan.
fn canonical_encoding(rule: &str) -> Result<String, &'static str> {
    let (pat, codec) = rule
        .rsplit_once('=')
        .filter(|(p, _)| !p.is_empty() && p.len() <= 1024)
        .ok_or("expected GLOB=ENCODING")?;
    #[cfg(windows)]
    let pat = pat.replace('\\', "/");
    if pat.contains([':', '\0', '\\']) || pat.ends_with("/.") {
        return Err("invalid_encoding_glob");
    }
    let mut parts = Vec::new();
    for part in pat.split('/') {
        match part {
            "" | ".." => return Err("invalid_encoding_glob"),
            "." => continue,
            _ => parts.push(part),
        }
    }
    if parts.is_empty() {
        return Err("invalid_encoding_glob");
    }
    Ok(format!("{}={codec}", parts.join("/")))
}

fn bare_override(pattern: &str, codec: &str) -> bool {
    !pattern.contains('/')
        && pattern.contains(['*', '?', '[', '{'])
        && !codec.eq_ignore_ascii_case("auto")
}

impl Rules {
    // Only inspected candidates may satisfy a literal rule. A separate
    // filesystem lookup would see excluded files or the wrong Git revision.
    fn resolve(&self, path: &str, seen: Option<&mut [bool]>) -> Result<&str, String> {
        for (index, (prefix, codec)) in self.paths.iter().enumerate() {
            if under(path, prefix) {
                if let Some(flags) = seen {
                    flags[index] = true;
                }
                return Ok(codec);
            }
        }
        let rules = &self.globs;
        if let Some((_, codec)) = rules.iter().rev().find(|(glob, _)| glob.is_match(path)) {
            return Ok(codec);
        }
        // A bare file glob is recursive, but decoding overrides are rooted.
        // An implicit auto fallback can silently reinterpret valid GBK as UTF-8.
        // Require an explicit choice rather than guessing either interpretation.
        if let Some((_, name)) = path.rsplit_once('/') {
            if rules.iter().any(|(glob, codec)| {
                bare_override(glob.glob().glob(), codec) && glob.is_match(name)
            }) {
                return Err("encoding_scope_ambiguous".into());
            }
        }
        Ok("auto")
    }
}

pub(crate) fn codec_for<'a>(rules: &'a Rules, path: &str) -> Result<&'a str, String> {
    rules.resolve(path, None)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub encoding: String,
    pub sha256: String,
    #[serde(flatten)]
    pub hit: Hit,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct File {
    pub sha256: String,
    pub count: usize,
    #[serde(default)]
    pub counts: Vec<usize>,
    // For a file with no OLD matches, the original hash already suffices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<Result<String, String>>,
    // Original line, scalar column, and the two zero-based rule numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<[usize; 4]>,
    // Present only for a file with validated kept rows. Zero is meaningful.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned: Option<usize>,
    // Evidence for reversing OLD intervals only. Missing on legacy records.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gbk_old_roundtrips: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Observation {
    SinglePass,
    Rechecked,
    FixedCommit,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub query: Query,
    #[serde(default)]
    pub observation: Option<Observation>,
    #[serde(default)]
    pub boundary: Option<scope::Boundary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_sha256: Option<String>,
    pub started_ms: u64,
    pub ended_ms: u64,
    pub files: BTreeMap<String, File>,
    // Preserve implicit UTF-16 even for files with zero or unretained matches.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub auto_utf16: BTreeSet<String>,
    pub issues: Vec<Issue>,
    pub hits: Vec<Entry>,
    pub total: usize,
    #[serde(default)]
    pub counts: Vec<usize>,
}

pub fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
impl Snapshot {
    // A misspelled decoder path can make an auto-decoded hit unreliable
    // even when its bytes are valid UTF-8. Keep observations for diagnosis.
    pub(crate) fn unmatched_encoding(&self) -> bool {
        self.issues
            .iter()
            .any(|i| i.reason == "encoding_path_unmatched")
    }
}

pub fn hash(raw: &[u8]) -> String {
    format!("{:x}", Sha256::digest(raw))
}

pub fn scan(root: &Path, query: Query) -> Result<Snapshot, String> {
    scan_for_storage(root, query, false)
}

pub(crate) fn scan_for_storage(root: &Path, query: Query, save: bool) -> Result<Snapshot, String> {
    scan_with_access(root, query, save, scope::Access::Shared)
}

pub(crate) fn scan_with_access(
    root: &Path,
    query: Query,
    save: bool,
    access: scope::Access,
) -> Result<Snapshot, String> {
    scan_with(
        root,
        query,
        save,
        MAX_DETAIL,
        None,
        ScanCapture::default(),
        access,
    )
}

/// Only unfiltered receipts can need extra source positions when target
/// hits fill the saved pages. Keep these groups separate from the snapshot.
pub(crate) type ReceiptGroups = BTreeMap<(String, usize), Vec<[usize; 2]>>;

// Gather these only for the current response. None belongs in stored pages.
#[derive(Default)]
struct ScanCapture<'a> {
    decoders: Option<&'a mut BTreeMap<&'static str, usize>>,
    positions: Option<&'a mut ReceiptGroups>,
    written: Option<&'a mut crate::read::Written>,
}

pub(crate) fn scan_for_review(
    root: &Path,
    query: Query,
    decoders: &mut BTreeMap<&'static str, usize>,
) -> Result<Snapshot, String> {
    scan_with(
        root,
        query,
        true,
        MAX_DETAIL,
        None,
        ScanCapture {
            decoders: Some(decoders),
            ..ScanCapture::default()
        },
        scope::Access::Shared,
    )
}

pub(crate) fn scan_for_receipt(
    root: &Path,
    query: Query,
    extra: &mut ReceiptGroups,
    written: Option<&mut crate::read::Written>,
    access: scope::Access,
) -> Result<Snapshot, String> {
    let unfiltered = query.hit_pattern.is_none() && !query.source_hits_only;
    scan_with(
        root,
        query,
        true,
        MAX_DETAIL,
        None,
        ScanCapture {
            decoders: None,
            positions: unfiltered.then_some(extra),
            written,
        },
        access,
    )
}

type RecordEdit<'a> = dyn FnMut(&str, &str, [usize; 2]) -> Result<(), &'static str> + 'a;
pub(crate) type KeptHits = BTreeMap<String, BTreeSet<(usize, usize)>>;

// Hit choices belong to one replay only. Never persist them in a Query.
struct Recorder<'a, 'b> {
    kept_hits: &'a KeptHits,
    emit: &'a mut RecordEdit<'b>,
}

/// A recorder only sees candidate edits. The caller must discard them on
/// a projection failure, a coverage gap, or a mismatch against the baseline.
pub(crate) fn scan_projected(
    root: &Path,
    query: Query,
    retain_hits: bool,
    access: scope::Access,
    kept_hits: &KeptHits,
    record: &mut RecordEdit<'_>,
) -> Result<Snapshot, String> {
    // Replaying a baseline needs excerpts for numbered files or new line exceptions.
    let detail = if retain_hits { MAX_DETAIL } else { 0 };
    scan_with(
        root,
        query,
        true,
        detail,
        Some(Recorder {
            kept_hits,
            emit: record,
        }),
        ScanCapture::default(),
        access,
    )
}

fn scan_with(
    root: &Path,
    mut query: Query,
    save: bool,
    mut remaining: usize,
    mut record: Option<Recorder<'_, '_>>,
    mut capture: ScanCapture<'_>,
    access: scope::Access,
) -> Result<Snapshot, String> {
    if query.encoding.len() > 64 || query.encoding_paths.len() > 64 {
        return Err("query_out_of_bounds".into());
    }
    for rule in &mut query.encoding {
        *rule = canonical_encoding(rule)?;
    }
    for rule in &mut query.encoding_paths {
        *rule = canonical_path_rule(rule)?;
    }
    let rules = query.rules()?;
    let mut seen = vec![false; rules.paths.len()];
    let kept = query.kept()?;
    let globs = Globs::compile(&query.globs)?;
    let terms = query.terms();
    let pattern = text::Pattern::compile(&terms, query.regex)?;
    let pattern = if query.source_hits_only {
        pattern.with_sources()
    } else {
        pattern.with_hit_pattern(query.hit_pattern)?
    };
    let mut counts = vec![0; terms.len()];
    let started_ms = timestamp();
    let fixed = query
        .commit
        .as_ref()
        .map(|rev| {
            if query.scope != Scope::Tracked {
                return Err("commit_requires_tracked_scope".into());
            }
            crate::tree::list_filtered(root, rev, &query.paths, &globs)
        })
        .transpose()?;
    // Enumeration errors are sorted before read/decode issues, even when
    // validating a Git path and reading its bytes in the same worker.
    let mut read_issues = Vec::new();
    let mut files = BTreeMap::new();
    let mut auto_utf16 = BTreeSet::new();
    let mut hits = Vec::new();
    let mut total = 0;
    // Bound additional work independently of search coverage. The original
    // bytes plus twice the UTF-8 replacement size bound all supported codecs.
    let kept_hits = record.as_ref().map(|r| r.kept_hits);
    let mut projection_bytes = MAX_SCAN;
    let mut projection_count = 4_000_000usize;
    let mut receipt_bytes = MAX_DETAIL;
    let mut after_budget = MAX_SCAN;
    let project = save && (query.simultaneous || query.replacement().is_some());
    let gbk_old = std::cell::LazyCell::new(|| {
        terms
            .iter()
            .step_by(2)
            .map(|old| text::literal_bytes("gbk", old))
            .collect::<Vec<_>>()
    });
    let mut consume = |path: &str, raw: Result<&[u8], String>| {
        let codec = rules.resolve(path, Some(&mut seen));
        let raw = raw.map_err(text::TextIssue::from);
        let result = raw.and_then(|raw| {
            let codec = codec?;
            let capacity = if remaining == 0 {
                0
            } else {
                MAX_HITS - hits.len()
            };
            let (result, source) = pattern.scan_with_source(raw, codec, query.context, capacity)?;
            if codec.eq_ignore_ascii_case("auto") && result.encoding.starts_with("utf-16") {
                auto_utf16.insert(path.to_owned());
            }
            for (total, n) in counts.iter_mut().zip(&result.counts) {
                *total += n;
            }
            let sha256 = hash(raw);
            if let Some(written) = capture.written.as_deref_mut() {
                written.observe(path, &result.encoding, &sha256, source.as_str());
            }
            total += result.total;
            let first = hits.len();
            for hit in result.hits {
                let entry = Entry {
                    path: path.into(),
                    encoding: result.encoding.clone(),
                    sha256: sha256.clone(),
                    hit,
                };
                let bytes = serde_json::to_vec(&entry).map_err(|e| e.to_string())?.len();
                if bytes > remaining {
                    remaining = 0;
                    break;
                }
                remaining -= bytes;
                hits.push(entry);
            }
            if let Some(extra) = capture.positions.as_deref_mut() {
                let saved = &hits[first..];
                if saved.len() < result.total
                    && receipt_bytes != 0
                    && counts.iter().step_by(2).sum::<usize>() <= MAX_HITS
                {
                    for (i, &n) in result.counts.iter().enumerate().step_by(2) {
                        if n == 0 || n == saved.iter().filter(|e| e.hit.pattern == i).count() {
                            continue;
                        }
                        // Only replace an incomplete group. Use the same buffer
                        // as the observed digest, without opening the file again.
                        let positions = source.literal_positions(&terms[i], n);
                        let bytes = serde_json::to_vec(&(path, i, &positions))
                            .map_err(|e| e.to_string())?
                            .len();
                        if bytes > receipt_bytes {
                            receipt_bytes = 0;
                            break;
                        }
                        receipt_bytes -= bytes;
                        extra.insert((path.to_owned(), i), positions);
                    }
                }
            }
            let mut planned = None;
            let mut gbk_old_roundtrips = false;
            let mut after_bytes = raw.len();
            let mut conflict = None;
            let n = if project {
                result.counts.iter().step_by(2).sum::<usize>()
            } else {
                0
            };
            let mut replacement = (n != 0).then(|| {
                let bytes = terms
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .zip(result.counts.iter().step_by(2))
                    .fold(raw.len(), |size, (pair, count)| {
                        size.saturating_add(count.saturating_mul(2 * pair[1].len()))
                    });
                if bytes > projection_bytes || n > projection_count {
                    return Err("replacement_budget".to_owned());
                }
                projection_bytes -= bytes;
                projection_count -= n;
                let lines = kept.get(path);
                let positions = kept_hits.and_then(|hits| hits.get(path));
                // Reversing an edited interval requires its original bytes.
                // Distinct GBK spellings can decode to the same literal.
                let mut reversible = result.encoding == "gbk"
                    && kept.is_empty()
                    && positions.is_none()
                    && (!query.simultaneous || query.source_hits_only);
                let mut check_old = |pair: usize, [from, to]: [usize; 2]| {
                    if reversible && gbk_old[pair].as_deref() != raw.get(from..to) {
                        reversible = false;
                    }
                };
                let projection = if query.simultaneous {
                    text::project_pairs(&source, &terms, &result.counts, lines, |pair, range| {
                        check_old(pair, range);
                        Ok(())
                    })
                    .map_err(|error| {
                        conflict = error.conflict;
                        error.reason.to_owned()
                    })?
                } else {
                    text::project_with_hits(
                        &source,
                        &query.query,
                        &terms[1],
                        n,
                        lines,
                        positions,
                        |range| {
                            check_old(0, range);
                            if let Some(recorder) = record.as_mut() {
                                (recorder.emit)(path, &result.encoding, range)?;
                            }
                            Ok(())
                        },
                    )?
                };
                // Replay with exceptions must recheck the original GBK
                // spelling even on protected rows, which emit no edits.
                gbk_old_roundtrips = if (query.source_hits_only && !kept.is_empty()
                    || query.hit_pattern == Some(0) && lines.is_some()
                    || positions.is_some())
                    && result.encoding == "gbk"
                {
                    let saved = &hits[first..];
                    saved.len() == n
                        && saved.iter().all(|e| {
                            let h = &e.hit;
                            gbk_old[h.pattern / 2].as_deref().is_some_and(|literal| {
                                Some(literal) == raw.get(h.byte_start..h.byte_end)
                            })
                        })
                } else {
                    reversible
                };
                planned = (lines.is_some() || positions.is_some()).then_some(projection.changed);
                after_bytes = projection.bytes;
                if query.simultaneous && projection.changed > 0 && projection.digest == sha256 {
                    return Err("pairs_cancel_out".to_owned());
                }
                Ok(projection.digest)
            });
            // Verification scans the unchanged files too. Do not issue a plan
            // that would push the projected scope over the scan budget.
            if record.is_some() {
                // Once the budget is exhausted the next scan stops before
                // opening another file, even when that file is empty.
                if after_budget == 0 {
                    return Err("plan_scan_budget".into());
                }
                after_budget = after_budget
                    .checked_sub(after_bytes)
                    .ok_or("plan_scan_budget")?;
            } else if query.simultaneous && save {
                // An unchanged file can be the one crossing the limit.
                // Keep search coverage independent of this projection gap.
                if (after_budget == 0 || after_bytes > after_budget) && conflict.is_none() {
                    replacement = Some(Err("plan_scan_budget".into()));
                }
                after_budget = after_budget.saturating_sub(after_bytes);
            }
            if let Some(decoders) = capture.decoders.as_deref_mut() {
                *decoders.entry(source.encoding()).or_default() += 1;
            }
            Ok(File {
                planned,
                conflict,
                gbk_old_roundtrips,
                replacement,
                sha256,
                count: result.total,
                counts: result.counts,
            })
        });
        match result {
            Ok(file) => {
                files.insert(path.to_owned(), file);
            }
            Err(error) => read_issues.push(Issue {
                path: path.to_owned(),
                reason: error.reason,
                invalid_utf8_at: error.invalid_utf8_at,
            }),
        }
    };
    let mut listing = if let Some(tree) = fixed {
        crate::tree::visit(root, &tree, consume)?;
        scope::Listing {
            boundary: Some(scope::Boundary::FixedCommit),
            issues: tree.issues,
            ..scope::Listing::default()
        }
    } else {
        // The sequential limit is checked before opening each file. Reserve
        // MAX_FILE for pending reads so even the last read starts in budget.
        let allowance = |bytes| MAX_SCAN.saturating_sub(bytes).div_ceil(MAX_FILE as usize);
        let mut scanned = 0;
        let mut visited = 0;
        let scan = scope::FirstRead {
            max_files: MAX_FILES,
            max_file: MAX_FILE,
            allowance: allowance(scanned),
            accept: &mut |path, result| {
                visited += 1;
                match result {
                    Ok(raw) => {
                        scanned += raw.len();
                        consume(path, Ok(&raw));
                    }
                    Err(reason) => consume(path, Err(reason)),
                }
                allowance(scanned)
            },
        };
        let mut listing =
            scope::enumerate_with(root, query.scope, &query.paths, &globs, Some(scan), access)?;
        if listing.files.is_empty() && listing.issues.is_empty() {
            listing.issues.push(Issue::new(".", "empty_scope"));
        }
        if visited < listing.files.len() {
            read_issues.push(Issue::new(".", "scan_budget"));
        }
        listing
    };
    listing.issues.append(&mut read_issues);
    for ((prefix, _), found) in rules.paths.into_iter().zip(seen) {
        if !found {
            listing
                .issues
                .push(Issue::new(prefix, "encoding_path_unmatched"));
        }
    }
    Ok(Snapshot {
        boundary: listing.boundary,
        index_sha256: listing.index_sha256,
        observation: Some(if query.commit.is_some() {
            Observation::FixedCommit
        } else {
            Observation::SinglePass
        }),
        query,
        started_ms,
        ended_ms: timestamp(),
        files,
        auto_utf16,
        issues: listing.issues,
        hits,
        total,
        counts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn query() -> Query {
        Query {
            query: "Y".into(),
            simultaneous: false,
            source_hits_only: false,
            hit_pattern: None,
            keep_lines: Vec::new(),
            commit: None,
            also: vec![],
            regex: false,
            scope: Scope::Directory,
            paths: vec![],
            globs: vec![],
            encoding: vec![],
            encoding_paths: vec![],
            context: 1,
            limit: 1,
        }
    }
    #[test]
    fn limits_do_not_hide_total_or_gaps() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a"), "Y".repeat(2500)).unwrap();
        fs::write(dir.path().join("b"), [0xff]).unwrap();
        let s = scan(dir.path(), query()).unwrap();
        assert_eq!((s.total, s.hits.len(), s.issues.len()), (2500, MAX_HITS, 1));
        assert_eq!(s.issues[0].path, "b");
    }
    #[test]
    fn encoding_rules_apply_in_order() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".ini"), [0xd6, 0xd0, b'Y']).unwrap();
        let mut q = query();
        q.encoding = vec!["*=utf-8".into(), "*.ini=gbk".into()];
        let s = scan(dir.path(), q).unwrap();
        assert_eq!(s.hits[0].hit.byte_start, 2);
        assert_eq!(s.hits[0].hit.column, 2);
        assert!(s.issues.is_empty());
    }
    #[test]
    fn empty_scopes_and_bad_queries_are_explicit() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            scan(dir.path(), query()).unwrap().issues[0].reason,
            "empty_scope"
        );
        let mut q = query();
        q.limit = 0;
        assert!(scan(dir.path(), q).is_err());
    }
}
