mod files;
mod image;
mod receipt;

use clap::{CommandFactory, Parser};
use sash_agent::{read::Written, scope::Scope, search, verify};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    env,
    fs::File,
    io::{Read, Seek, Write},
    path::Path,
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    name = "sash-edit",
    version,
    after_help = include_str!("../../../src/windows-edit-help.txt"),
    override_usage = concat!(
        "sash-edit <ID> --replace <OLD> <NEW> <SCOPE> <COUNT> [--keep-file <PATH>]... [--keep-line <PATH:LINE>]... [--keep-hit <PATH:LINE:COLUMN>]... [--read-written] --write <PATH>...\n",
        "       sash-edit <ID> --replace <OLD> <NEW> <SCOPE> <COUNT> [--keep-row <FILE:LINE>]... --write-files <FILE>...\n",
        "       sash-edit <ID> --pair <OLD> <NEW> --pair <OLD> <NEW>... --scope <SCOPE> --expect <COUNT> [--keep-file <PATH>]... [--keep-line <PATH:LINE>]... --receipt [--read-written] --write <PATH>...\n",
        "       sash-edit <ID> --pair <OLD> <NEW> --pair <OLD> <NEW>... --scope <SCOPE> --expect <COUNT> [--keep-row <FILE:LINE>]... --receipt [--numbered] --write-files <FILE>...\n",
        "       sash-edit <ID> (--old <OLD> --new <NEW> | --terms-stdin) --scope <SCOPE> --expect <COUNT> ",
        "[--keep-file <PATH>]... [--keep-line <PATH:LINE>]... [--keep-hit <PATH:LINE:COLUMN>]... --receipt [--brief] [--read-written] --write <PATH>..."
    ),
    about = "Write and verify an explicitly approved literal edit in a quiet, backed-up Git root. A failure may leave partial changes. Never retry a write automatically."
)]
struct Cli {
    /// Original search or paired review in the current Git root
    id: String,
    /// Approve 2 to 8 simultaneous replacements, in the original review order
    #[arg(long, num_args = 2, value_names = ["OLD", "NEW"], conflicts_with_all = ["old", "new", "replace"])]
    pair: Vec<String>,
    /// Approve a tracked or working edit and return a short verified receipt on success
    #[arg(long, num_args = 4, value_names = ["OLD", "NEW", "SCOPE", "COUNT"], action = clap::ArgAction::Set)]
    replace: Vec<String>,
    #[arg(long)]
    old: Option<String>,
    #[arg(long)]
    new: Option<String>,
    /// Approve both literals from a separately reviewed UTF-8 BOM JSON pipe ["OLD","NEW"]
    #[arg(long, requires_all = ["scope", "expect", "receipt", "write"],
        conflicts_with_all = ["old", "new", "pair", "replace", "write_files", "keep_row", "numbered"])]
    terms_stdin: bool,
    #[arg(long, value_parser = ["working", "tracked"])]
    scope: Option<String>,
    /// Number of occurrences to replace, excluding protected lines
    #[arg(long)]
    expect: Option<usize>,
    /// Additional PATH:LINE from this review (repeatable)
    #[arg(long, value_name = "PATH:LINE")]
    keep_line: Vec<String>,
    /// Keep one original OLD match at its reviewed line and Unicode scalar column (both 1-based)
    #[arg(long, requires = "write", conflicts_with_all = ["pair", "write_files", "keep_row", "numbered"], value_name = "PATH:LINE:COLUMN")]
    keep_hit: Vec<String>,
    /// Keep every source hit in this exact file from a complete review. Repeat per file
    #[arg(
        long,
        requires = "write",
        conflicts_with = "write_files",
        value_name = "PATH"
    )]
    keep_file: Vec<String>,
    /// Require verification with separate approval flags. Return the full report by default
    #[arg(long)]
    receipt: bool,
    /// Return the short edit_receipt on success with --terms-stdin or --old and --new
    #[arg(long, requires_all = ["receipt", "write"],
        conflicts_with_all = ["pair", "replace", "write_files", "keep_row", "numbered"])]
    brief: bool,
    /// With --pair and --write-files, report all verified positions by original file number
    #[arg(long, requires_all = ["pair", "receipt", "write_files"], conflicts_with = "write")]
    numbered: bool,
    /// Include full text of up to 16 named targets if the verified reply fits 16 KiB
    #[arg(long, requires = "write", conflicts_with = "write_files")]
    read_written: bool,
    /// Exact allowlist of Git paths with forward slashes
    #[arg(long, required_unless_present = "write_files", num_args = 1.., value_name = "PATH", action = clap::ArgAction::Set)]
    write: Vec<String>,
    /// Keep OLD on one original line of a numbered review (repeatable)
    #[arg(long, requires = "write_files", conflicts_with = "write", value_name = "FILE:LINE", value_parser = row)]
    keep_row: Vec<(usize, usize)>,
    /// Explicit file numbers from this ID's complete --review --numbered output
    #[arg(long, conflicts_with_all = ["write", "keep_line", "old", "new"],
        num_args = 1.., value_name = "FILE", value_parser = positive, action = clap::ArgAction::Set)]
    write_files: Vec<usize>,
}

fn positive(s: &str) -> Result<usize, &'static str> {
    if s.starts_with('0') || !s.bytes().all(|c| c.is_ascii_digit()) {
        return Err("expected a positive decimal number");
    }
    s.parse().map_err(|_| "invalid number")
}

fn row(s: &str) -> Result<(usize, usize), &'static str> {
    let (file, line) = s.split_once(':').ok_or("expected FILE:LINE")?;
    Ok((positive(file)?, positive(line)?))
}

struct Args {
    id: String,
    terms: Vec<String>,
    scope: String,
    expect: usize,
    keep_line: Vec<String>,
    keep_hit: Vec<String>,
    keep_file: Vec<String>,
    brief: bool,
    numbered: bool,
    read_written: bool,
    write: Vec<String>,
    keep_row: Vec<(usize, usize)>,
    write_files: Vec<usize>,
}

impl Cli {
    // All spellings authorize the same plan, writes and complete receipt.
    // Never fill a partial selection from the saved query or another spelling.
    fn selection(self) -> Result<Args, clap::Error> {
        let usage =
            |message: &str| Self::command().error(clap::error::ErrorKind::InvalidValue, message);
        let fields = (
            self.replace.as_slice(),
            self.old,
            self.new,
            self.scope,
            self.expect,
            self.receipt,
        );
        let (terms, scope, expect, brief) = match fields {
            ([], None, None, Some(scope), Some(expect), true)
                if self.terms_stdin && self.pair.is_empty() =>
            {
                let terms = sash_agent::run::piped_terms().map_err(|message| usage(&message))?;
                (terms.into(), scope, expect, self.brief)
            }
            ([], None, None, Some(scope), Some(expect), true)
                if (4..=16).contains(&self.pair.len()) && self.pair.len().is_multiple_of(2) =>
            {
                (self.pair, scope, expect, false)
            }
            ([], Some(old), Some(new), Some(scope), Some(expect), true) if self.pair.is_empty() => {
                (vec![old, new], scope, expect, self.brief)
            }
            ([old, new, scope, count], None, None, None, None, false) if self.pair.is_empty() => {
                let invalid = || usage("expected --replace OLD NEW <tracked|working> <1..65536>");
                if !matches!(scope.as_str(), "working" | "tracked")
                    || count.len() > 5
                    || count.starts_with('0')
                    || !count.bytes().all(|c| c.is_ascii_digit())
                {
                    return Err(invalid());
                }
                let expect = count.parse().map_err(|_| invalid())?;
                (vec![old.clone(), new.clone()], scope.clone(), expect, true)
            }
            _ => {
                return Err(usage(
                    "use --replace, or supply --scope, --expect and --receipt with --terms-stdin, --old and --new, or 2 to 8 --pair rules",
                ));
            }
        };
        // A path selection must never silently drop a numbered exception.
        // Check the complete selection even if a parser conflict has relaxed
        // the requirement for a mutually exclusive flag.
        if self.numbered && (terms.len() == 2 || self.write_files.is_empty()) {
            return Err(usage(
                "use --numbered only with --pair, --receipt and --write-files",
            ));
        }
        if self.write_files.is_empty() {
            if !self.keep_row.is_empty() || self.write.is_empty() {
                return Err(usage("supply --write paths or --write-files numbers"));
            }
        } else if (self.replace.is_empty() && terms.len() == 2)
            || !self.write.is_empty()
            || !self.keep_line.is_empty()
            || !self.keep_hit.is_empty()
            || !self.keep_file.is_empty()
        {
            return Err(usage(
                "use --write-files only with --replace or --pair and numbered rows",
            ));
        }
        Ok(Args {
            id: self.id,
            terms,
            scope,
            expect,
            brief,
            numbered: self.numbered,
            read_written: self.read_written,
            keep_line: self.keep_line,
            keep_hit: self.keep_hit,
            keep_file: self.keep_file,
            write: self.write,
            keep_row: self.keep_row,
            write_files: self.write_files,
        })
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 25 && id.starts_with('R') && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn visible(value: &str) -> bool {
    !value.is_empty() && !value.starts_with('-') && !value.chars().any(|c| c.is_control() ||
        matches!(c,'\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

fn validate(args: &Args) -> Result<(), &'static str> {
    let mut sources = BTreeSet::new();
    if !valid_id(&args.id)
        || args.terms.iter().any(|s| !visible(s))
        || args
            .terms
            .as_chunks::<2>()
            .0
            .iter()
            .any(|p| p[0] == p[1] || !sources.insert(&p[0]))
        || args.keep_line.iter().any(|v| !visible(v))
        || (!args.keep_hit.is_empty() && args.terms.len() != 2)
        || args.keep_hit.iter().any(|v| !visible(v))
        || !(1..=65_536).contains(&args.expect)
        || !(1..=64).contains(&args.write.len())
        || args
            .keep_line
            .len()
            .saturating_add(args.keep_file.len())
            .saturating_add(args.keep_hit.len())
            > 128
        || args.keep_file.iter().collect::<BTreeSet<_>>().len() != args.keep_file.len()
        || args.write.iter().collect::<BTreeSet<_>>().len() != args.write.len()
    {
        return Err("invalid_selection");
    }
    for path in &args.keep_file {
        if !verify::valid_edit_path(path) || path.len() > 4096 || args.write.contains(path) {
            return Err("invalid_keep_file");
        }
    }
    for path in &args.write {
        if !verify::valid_edit_path(path)
            || (args.scope == "working"
                && path
                    .rsplit('/')
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case(".gitignore")))
        {
            return Err("invalid_path");
        }
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct Plan {
    files: Vec<image::Target>,
    files_checked: usize,
    protected_occurrences: usize,
    planned_replacements: usize,
    counts: [usize; 2],
}

fn refusal(doc: &Value) -> Value {
    let mut info = json!({"cli_exit":verify::exit(doc)});
    for key in ["reason", "path", "issue_count"] {
        if let Some(value) = doc.get(key) {
            info[key] = value.clone();
        }
    }
    info
}

enum Batch {
    Single(Plan),
    Paired(verify::PairedPlan),
}

fn plan(root: &Path, args: &mut Args, report: &mut Value) -> Result<Batch, &'static str> {
    if args.terms.len() > 2 {
        let scope = match args.scope.as_str() {
            "working" => Scope::Working,
            "tracked" => Scope::Tracked,
            _ => return Err("invalid_scope"),
        };
        let pairs = if args.write_files.is_empty() {
            let (plan, lines) = verify::paired_plan_with_files(
                root,
                &args.id,
                &args.terms,
                scope,
                &args.keep_line,
                &args.keep_file,
            )
            .map_err(|_| "paired_plan_refused")?;
            args.keep_line = lines;
            plan
        } else {
            let selection = verify::numbered_paired_plan(
                root,
                &args.id,
                &args.terms,
                scope,
                &args.write_files,
                &args.keep_row,
            )
            .map_err(|_| "numbered_selection_refused")?;
            expand_selection(args, selection)?
        };
        if pairs.edits != args.expect {
            return Err("count_mismatch");
        }
        let approved = args
            .write
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        if !pairs.targets().map(|(p, _)| p).eq(approved) {
            return Err("targets_mismatch");
        }
        return Ok(Batch::Paired(pairs));
    }
    let doc = if args.write_files.is_empty() {
        let (plan, lines) = verify::writer_plan_with_hits(
            root,
            &args.id,
            &args.keep_line,
            &args.keep_file,
            &args.keep_hit,
        )
        .map_err(|_| "plan_refused")?;
        args.keep_line = lines;
        plan
    } else {
        let selection = verify::numbered_plan(root, &args.id, &args.write_files, &args.keep_row)
            .map_err(|_| "numbered_selection_refused")?;
        expand_selection(args, selection)?
    };
    if verify::exit(&doc) != 0 {
        report["sash"] = refusal(&doc);
        return Err("plan_refused");
    }
    if doc["kind"] != "replacement_plan"
        || doc["verdict"] != "observed"
        || doc["complete"] != true
        || doc["schema_version"] != 1
        || doc["boundary"] != "git_root"
        || doc["index_entries"]["verdict"] != "passed"
        || doc["baseline_id"] != args.id
        || doc["scope"] != args.scope
        || doc["old"] != args.terms[0]
        || doc["new"] != args.terms[1]
        || doc["verify_keep_lines"] != json!(args.keep_line)
        || doc.get("verify_keep_hits")
            != (!args.keep_hit.is_empty())
                .then(|| json!(args.keep_hit))
                .as_ref()
        || doc["supports_receipt"] != true
    {
        return Err("rule_mismatch");
    }
    let plan: Plan = serde_json::from_value(doc).map_err(|_| "invalid_plan")?;
    let targets: BTreeSet<_> = plan.files.iter().map(|item| &item.path).collect();
    if plan.files.len() != args.write.len() || targets != args.write.iter().collect() {
        return Err("targets_mismatch");
    }
    if plan.planned_replacements != args.expect
        || plan.counts[0] != args.expect + plan.protected_occurrences
        || plan
            .files
            .iter()
            .map(|item| item.ranges.len())
            .sum::<usize>()
            != args.expect
    {
        return Err("count_mismatch");
    }
    Ok(Batch::Single(plan))
}

fn expand_selection<T>(
    args: &mut Args,
    selection: verify::NumberedPlan<T>,
) -> Result<T, &'static str> {
    args.write = selection.write;
    args.keep_line = selection.keep_lines;
    validate(args)?;
    Ok(selection.plan)
}

fn original(file: &mut File, before_sha256: &str) -> Result<Vec<u8>, &'static str> {
    let len = file.metadata().map_err(|_| "read_failed")?.len();
    if len > search::MAX_FILE {
        return Err("source_too_large");
    }
    let mut data = Vec::with_capacity(len as usize + 1);
    file.rewind().map_err(|_| "read_failed")?;
    file.take(len + 1)
        .read_to_end(&mut data)
        .map_err(|_| "read_failed")?;
    if data.len() as u64 != len || search::hash(&data) != before_sha256 {
        return Err("original_changed");
    }
    Ok(data)
}

fn apply(
    root: &Path,
    args: &Args,
    mut plan: Batch,
    report: &mut Value,
    written: &mut Vec<String>,
    mut sync: impl FnMut(&File) -> std::io::Result<()>,
) -> Result<receipt::Expected, &'static str> {
    let mut batch = Vec::new();
    let mut identities = BTreeSet::new();
    let mut total = 0;
    report["phase"] = json!("preflight");
    let targets: Vec<_> = match &plan {
        Batch::Single(one) => one
            .files
            .iter()
            .map(|f| (f.path.clone(), f.before_sha256.clone()))
            .collect(),
        Batch::Paired(pairs) => pairs
            .targets()
            .map(|(p, hash)| (p.to_owned(), hash.to_owned()))
            .collect(),
    };
    for (i, (path, digest)) in targets.into_iter().enumerate() {
        report["path"] = json!(path);
        let (mut handle, id) = files::open(root, &path)?;
        if !identities.insert(id) {
            return Err("duplicate_identity");
        }
        let bytes = original(&mut handle, &digest)?;
        let image = match &mut plan {
            Batch::Single(one) => one.files[i].project(&bytes, &args.terms[0], &args.terms[1])?,
            Batch::Paired(pairs) => pairs.project(&path, &bytes)?,
        };
        total += image.len();
        if total > 64 * 1024 * 1024 {
            return Err("batch_limit");
        }
        batch.push((path, digest, handle, id, image));
    }

    let expected = match plan {
        Batch::Single(one) => receipt::Expected {
            files: one.files_checked,
            protected: one.protected_occurrences,
            remaining: None,
        },
        Batch::Paired(pairs) => receipt::Expected {
            files: pairs.files_checked,
            protected: pairs.protected,
            remaining: Some(pairs.expected_remaining()?),
        },
    };
    report["phase"] = json!("write");
    for (path, digest, handle, id, image) in &mut batch {
        report["path"] = json!(path);
        files::recheck(root, path, handle, id)?;
        original(handle, digest)?;
        handle.rewind().map_err(|_| "seek_failed")?;
        report["partial_path"] = json!(path);
        handle.write_all(image).map_err(|_| "write_failed")?;
        handle
            .set_len(image.len() as u64)
            .map_err(|_| "truncate_failed")?;
        sync(handle).map_err(|_| "sync_failed")?;
        written.push(path.clone());
        report["partial_path"] = Value::Null;
    }
    report.as_object_mut().unwrap().remove("path");
    Ok(expected)
}

fn run(
    args: &mut Args,
    report: &mut Value,
    written: &mut Vec<String>,
) -> Result<Option<Value>, &'static str> {
    if args.write_files.is_empty() {
        validate(args)?;
    } else if !valid_id(&args.id)
        || !args.write.is_empty()
        || !args.keep_line.is_empty()
        || !args.keep_hit.is_empty()
        || !args.keep_file.is_empty()
    {
        return Err("invalid_selection");
    }
    // Validate literal names before replaying a plan or expanding any numbers.
    let readback = args
        .read_written
        .then(|| Written::new(&args.write))
        .transpose()?;
    let root = Path::new(".").canonicalize().map_err(|_| "invalid_root")?;
    let exe = env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|_| "invalid_executable")?;
    if exe.starts_with(&root) {
        return Err("use_external_tools");
    }
    report["phase"] = json!("plan");
    let plan = plan(&root, args, report)?;
    let numbers = args
        .numbered
        .then(|| receipt::file_numbers(args))
        .transpose()?;
    let expected = apply(&root, args, plan, report, written, File::sync_all)?;
    report["phase"] = json!("verify");
    let mut doc = verify::writer_receipt_with_hits(
        &root,
        &args.id,
        &args.keep_line,
        &args.keep_hit,
        readback,
    )
    .map_err(|_| "verify_refused")?;
    report["verification"] = receipt::summary(&doc);
    if verify::exit(&doc) != 0 {
        report["sash"] = refusal(&doc);
    }
    receipt::check(&doc, args, written, expected)?;
    if let Some(numbers) = numbers {
        return receipt::numbered(&doc, &args.scope, &numbers).map(Some);
    }
    report["verification"]["receipt"] = doc["receipt"].take();
    let mut brief = args
        .brief
        .then(|| receipt::brief(&mut report["verification"], &args.scope));
    if let Some(text) = doc.get_mut("readback") {
        brief.as_mut().unwrap_or(report)["readback"] = text.take();
    }
    Ok(brief)
}

// Keep the report intact through legacy Windows PowerShell pipes.
fn ascii(data: &impl serde::Serialize) -> String {
    use std::fmt::Write;
    let text = serde_json::to_string(data).expect("JSON report");
    if text.is_ascii() {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for unit in text.encode_utf16() {
        if unit < 128 {
            out.push(unit as u8 as char);
        } else {
            write!(out, r"\u{unit:04x}").unwrap();
        }
    }
    out
}

// Put the verified receipt, including its recovery ID, ahead of untrusted text.
// Drop all text on overflow, never any part of the receipt.
fn wire(mut report: Value) -> String {
    #[derive(serde::Serialize)]
    struct Reply {
        #[serde(flatten)]
        receipt: Value,
        readback: Value,
    }
    let Some(readback) = report.as_object_mut().and_then(|o| o.remove("readback")) else {
        return ascii(&report);
    };
    let mut reply = Reply {
        receipt: report,
        readback,
    };
    let full = ascii(&reply);
    if full.len() <= Written::MAX_REPLY || reply.readback["complete"] != true {
        return full;
    }
    reply.readback = json!({"id":reply.readback["id"],"complete":false,"reason":"output_limit"});
    ascii(&reply)
}

pub(super) fn run_command() -> ExitCode {
    let mut args = Cli::parse().selection().unwrap_or_else(|err| err.exit());
    let mut report = json!({"verdict":"stopped","phase":"arguments","reason":null,"partial_path":null,"baseline_id":args.id});
    let mut written = Vec::new();
    let status = match run(&mut args, &mut report, &mut written) {
        Ok(Some(brief)) => {
            println!("{}", wire(brief));
            return ExitCode::SUCCESS;
        }
        Ok(None) => {
            report["phase"] = json!("done");
            report["verdict"] = json!("passed");
            ExitCode::SUCCESS
        }
        Err(reason) => {
            report["reason"] = json!(reason);
            ExitCode::FAILURE
        }
    };
    report["written"] = json!(written);
    println!("{}", wire(report));
    status
}

#[cfg(test)]
mod tests;
