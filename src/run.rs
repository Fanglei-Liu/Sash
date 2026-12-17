//! Native execution is local to the CLI. No MCP handler accepts these types.
mod find;

use crate::{
    process::{self, Run, Stream},
    store,
};
use clap::{Args, ValueEnum};
use serde_json::{json, Value};
use std::{
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Args)]
pub struct Launch {
    /// Summarize the current command's own test output
    #[arg(long, value_enum)]
    framework: Option<Framework>,
    /// Reserve 2048 extra bytes per pipe for failure lines and hide saved previews when found
    #[arg(long, requires = "framework")]
    focus: bool,
    /// Time limit in milliseconds, including child execution
    #[arg(long, default_value_t = 120_000)]
    timeout_ms: u64,
    /// Prefix budget per stream. Prefix plus tail may not exceed 1048576
    #[arg(long, default_value_t = 262_144)]
    keep_bytes: usize,
    /// Extra bytes to retain at the end of each long stream
    #[arg(long, default_value_t = 0)]
    tail_bytes: usize,
    /// Read up to 8 MiB of binary input from stdin before launching
    #[arg(long)]
    stdin: bool,
    /// Use complete stdout from a successful saved run in this workspace as binary stdin
    #[arg(long, value_name = "ID", conflicts_with = "stdin")]
    stdin_from: Option<String>,
    /// Optional child working directory
    #[arg(long)]
    cwd: Option<PathBuf>,
    /// Set a child variable with NAME=VALUE, repeatable
    #[arg(long = "env")]
    vars: Vec<String>,
    /// Do not save a record of this run
    #[arg(long)]
    no_store: bool,
    /// Read only the child argument array from UTF-8 JSON to avoid shell quoting
    #[arg(long)]
    args_file: Option<PathBuf>,
    /// Pipe a JSON string array instead of positional arguments. Windows requires a UTF-8 BOM.
    #[arg(long, conflicts_with_all = ["stdin", "args_file"])]
    args_stdin: bool,
    /// Absolute program path followed by literal arguments after --
    #[arg(last=true,required=true,num_args=1..)]
    command: Vec<String>,
}

#[derive(Clone, Copy, Eq, PartialEq, ValueEnum, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Channel {
    Stdout,
    Stderr,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Framework {
    Pytest,
    Rust,
}

// Do not join noncontiguous data into a synthetic traceback. A split may
// bisect both a UTF-8 character and a test name. Parse intact lines only.
fn complete_lines(bytes: &[u8]) -> &[u8] {
    bytes
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(&[], |end| &bytes[..=end])
}

fn tail_lines(stream: &Stream) -> Result<(&[u8], u64), String> {
    let Some(first) = stream.tail.iter().position(|&b| b == b'\n') else {
        return Ok((&[], 0));
    };
    let start = stream
        .total
        .checked_sub(stream.tail.len() as u64)
        .ok_or("invalid_stream")?;
    Ok((
        complete_lines(&stream.tail[first + 1..]),
        start + first as u64 + 1,
    ))
}

fn diagnosis(run: &Run, framework: Framework) -> Result<Value, String> {
    let name = match framework {
        Framework::Pytest => "pytest",
        Framework::Rust => "rust",
    };
    fn prefix(stream: &Stream) -> &[u8] {
        if stream.complete {
            &stream.data
        } else {
            complete_lines(&stream.data)
        }
    }
    let mut info = crate::diagnose::diagnose_at(
        name,
        (prefix(&run.stdout), 0),
        (prefix(&run.stderr), 0),
        run.code,
        !run.timed_out && run.stdout.complete && run.stderr.complete,
        run.stdin_complete,
    )?;
    if !run.stdout.tail.is_empty() || !run.stderr.tail.is_empty() {
        info["tail_evidence"] = crate::diagnose::diagnose_at(
            name,
            tail_lines(&run.stdout)?,
            tail_lines(&run.stderr)?,
            run.code,
            false,
            run.stdin_complete,
        )?;
    }
    info["timed_out"] = json!(run.timed_out);
    let mut found = Vec::new();
    for (pipe, stream) in [("stdout", &run.stdout), ("stderr", &run.stderr)] {
        stream.validate_focus()?;
        for row in &stream.focus {
            if row.kind.starts_with(name) {
                found.push(
                    json!({"stream":pipe, "offset":row.offset, "length":row.text.len(),
                    "kind":row.kind, "text":row.text}),
                );
            }
        }
    }
    if !found.is_empty() {
        info["focus_evidence"] = Value::Array(found);
    }
    Ok(info)
}

pub fn inspect(root: &Path, id: &str, framework: Framework) -> Result<Value, String> {
    let run: Run = store::load(root, id)?;
    Ok(
        json!({"schema_version":1,"kind":"diagnosis","id":id,"diagnosis":diagnosis(&run,framework)?}),
    )
}

// No replay of the producer. Only the complete byte stream can become input.
// Capture merges a contiguous tail into data, so any remaining tail is a gap.
fn saved_stdout(run: Run) -> Result<Vec<u8>, String> {
    if run.timed_out || run.code != Some(0) || !run.stdin_complete {
        return Err("source_run_unsuccessful".into());
    }
    let s = run.stdout;
    if !s.complete
        || !s.tail.is_empty()
        || !s.focus.is_empty()
        || s.total != s.data.len() as u64
        || s.total > 1024 * 1024
    {
        return Err("source_stdout_incomplete".into());
    }
    Ok(s.data)
}

#[test]
fn forwarding_requires_success_and_a_complete_contiguous_stream() {
    let source = || Run {
        code: Some(0),
        timed_out: false,
        elapsed_ms: 0,
        stdin_complete: true,
        stdout: Stream {
            complete: true,
            ..Stream::default()
        },
        stderr: Stream::default(),
    };
    assert_eq!(saved_stdout(source()).unwrap(), Vec::<u8>::new());
    for run in [
        Run {
            timed_out: true,
            ..source()
        },
        Run {
            code: None,
            ..source()
        },
        Run {
            code: Some(1),
            ..source()
        },
        Run {
            stdin_complete: false,
            ..source()
        },
    ] {
        assert_eq!(saved_stdout(run).unwrap_err(), "source_run_unsuccessful");
    }
    for stdout in [
        Stream::default(),
        Stream {
            total: 3,
            complete: true,
            ..Stream::default()
        },
        Stream {
            tail: vec![1],
            complete: true,
            ..Stream::default()
        },
        Stream {
            data: vec![0; 1_048_577],
            total: 1_048_577,
            complete: true,
            ..Stream::default()
        },
    ] {
        assert_eq!(
            saved_stdout(Run { stdout, ..source() }).unwrap_err(),
            "source_stdout_incomplete"
        );
    }
}

#[derive(Args)]
pub struct Page {
    id: String,
    /// Select one pipe. Byte reads default to stdout. Searches default to both.
    #[arg(long, value_enum)]
    stream: Option<Channel>,
    /// Search retained UTF-8 bytes for a case-sensitive literal
    #[arg(long, value_name = "TEXT", group = "query", conflicts_with_all = ["raw", "length", "offset"])]
    find: Option<String>,
    /// Show lines except those matching this whole-line regex. Keep partial and invalid lines
    #[arg(long, value_name = "REGEX", group = "query", conflicts_with_all = ["raw", "length", "offset"])]
    exclude_lines: Option<String>,
    /// Select the 1-based search page, with up to three results per pipe
    #[arg(long, requires = "query")]
    page: Option<std::num::NonZeroUsize>,
    /// Start a byte read at this zero-based offset
    #[arg(long, default_value_t = 0)]
    offset: usize,
    /// Read 1 to 65536 bytes. Continue at next_offset in JSON
    #[arg(long, default_value_t = 4096)]
    length: usize,
    /// Write the exact bytes to a pipe or file
    #[arg(long, conflicts_with_all = ["json", "ascii_json"])]
    raw: bool,
}

impl Page {
    pub fn is_raw(&self) -> bool {
        self.raw
    }
}

fn stats(s: &Stream) -> Value {
    let tail_offset = (!s.tail.is_empty()).then(|| s.total.saturating_sub(s.tail.len() as u64));
    let gap_end = tail_offset.unwrap_or(s.total);
    let mut data = json!({"total":s.total,"retained":s.data.len()+s.tail.len(),"complete":s.complete,
        "prefix_bytes":s.data.len(),"tail_bytes":s.tail.len(),"tail_offset":tail_offset,
        "missing_range": (gap_end > s.data.len() as u64).then_some([s.data.len() as u64,gap_end])});
    if !s.focus.is_empty() {
        let mut at = s.data.len() as u64;
        let mut missing = Vec::new();
        let mut ranges = Vec::new();
        for row in &s.focus {
            if at < row.offset {
                missing.push([at, row.offset]);
            }
            at = row.end();
            ranges.push([row.offset, at]);
        }
        if at < gap_end {
            missing.push([at, gap_end]);
        }
        data["retained"] = json!(s.total - missing.iter().map(|[a, b]| b - a).sum::<u64>());
        data["missing_range"] = json!(missing.first());
        data["missing_ranges"] = json!(missing);
        data["focus_ranges"] = json!(ranges);
    }
    data
}

const PREVIEW: usize = 2048;

// Start with the first retained byte omitted from the displayed prefix.
// If only the beginning of the tail was omitted, jump over the gap explicitly.
fn resume_offset(s: &Stream) -> Option<u64> {
    if s.data.len() > PREVIEW {
        Some(PREVIEW as u64)
    } else if s.tail.len() > PREVIEW {
        s.total.checked_sub(s.tail.len() as u64)
    } else {
        None
    }
}

#[test]
fn resume_only_at_unshown_retained_bytes() {
    let offset = |prefix: usize, gap: usize, tail: usize| {
        resume_offset(&Stream {
            data: vec![0; prefix],
            tail: vec![0; tail],
            total: (prefix + gap + tail) as u64,
            complete: gap == 0,
            focus: vec![],
        })
    };
    assert_eq!(offset(PREVIEW, 0, 0), None);
    assert_eq!(offset(PREVIEW + 1, 0, 0), Some(PREVIEW as u64));
    assert_eq!(offset(PREVIEW, 47, PREVIEW), None);
    assert_eq!(offset(10, 47, PREVIEW + 1), Some(57));
    assert_eq!(offset(PREVIEW + 1, 47, PREVIEW + 1), Some(PREVIEW as u64));
}

fn preview(s: &Stream) -> Value {
    let bytes = &s.data[..s.data.len().min(PREVIEW)];
    let mut result = stats(s);
    result["preview"] = json!(String::from_utf8_lossy(bytes));
    result["preview_bytes"] = json!(bytes.len());
    result["preview_lossy"] = json!(std::str::from_utf8(bytes).is_err());
    if !s.tail.is_empty() {
        let suffix = &s.tail[s.tail.len().saturating_sub(PREVIEW)..];
        result["tail_preview"] = json!(String::from_utf8_lossy(suffix));
        result["tail_preview_bytes"] = json!(suffix.len());
        result["tail_preview_lossy"] = json!(std::str::from_utf8(suffix).is_err());
    }
    result
}

const ARGS_LIMIT: u64 = 1024 * 1024;
const UTF8_BOM: &[u8] = &[0xef, 0xbb, 0xbf];

fn argument_array(source: impl Read, piped: bool) -> Result<Vec<String>, String> {
    let mut bytes = Vec::new();
    source
        .take(ARGS_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > ARGS_LIMIT {
        return Err(if piped {
            "argument_pipe_too_large"
        } else {
            "argument_file_too_large"
        }
        .into());
    }
    // Windows PowerShell 5.1's ASCII pipe can replace a character with
    // '?' while leaving perfectly valid JSON. Require the UTF-8 preamble
    // produced by the scoped OutputEncoding setting before using the values.
    let mut payload = match bytes.strip_prefix(UTF8_BOM) {
        Some(raw) => raw,
        None if cfg!(windows) && piped => {
            return Err("argument_pipe_requires_utf8_bom: use $OutputEncoding = [Text.UTF8Encoding]::new($true) in a local PowerShell block".into());
        }
        None => &bytes,
    };
    // Windows PowerShell 5.1 on hosted runners can write more than one
    // preamble. Only unquote the contiguous transport prefix. Never touch
    // bytes inside a JSON value or change the argument-file format.
    if piped {
        while let Some(rest) = payload.strip_prefix(UTF8_BOM) {
            payload = rest;
        }
    }
    serde_json::from_slice(payload).map_err(|e| {
        format!(
            "expected a JSON array of strings at line {} column {}",
            e.line(),
            e.column()
        )
    })
}

fn piped_arguments() -> Result<Vec<String>, String> {
    let input = io::stdin();
    if input.is_terminal() {
        return Err("pipe_a_json_argument_array".into());
    }
    argument_array(input.lock(), true)
}

/// Accept only the two literal terms. Parse scope, count, paths and all
/// other options independently on the command line, never from this pipe.
pub fn piped_terms() -> Result<[String; 2], String> {
    let [old, new]: [String; 2] = piped_arguments()?
        .try_into()
        .map_err(|_| "expected_two_literal_terms")?;
    if old == new
        || [&old, &new]
            .iter()
            .any(|s| !crate::text::valid_replacement_literal(s) || s.chars().any(char::is_control))
    {
        return Err("invalid_literal_terms".into());
    }
    Ok([old, new])
}

fn status(run: &Run) -> &'static str {
    if run.timed_out {
        "timed_out"
    } else if run.code.is_none() {
        "interrupted"
    } else {
        "exited"
    }
}

pub fn launch(root: &Path, options: Launch) -> Result<Value, String> {
    let reserve = if options.focus {
        crate::diagnose::live::RESERVE
    } else {
        0
    };
    if options.keep_bytes.saturating_add(options.tail_bytes) > 1024 * 1024 - reserve
        || !(1..=86_400_000).contains(&options.timeout_ms)
    {
        return Err("invalid_run_limits".into());
    }
    let Some((program, args)) = options.command.split_first() else {
        return Err("missing_program".into());
    };
    if !args.is_empty() && (options.args_file.is_some() || options.args_stdin) {
        return Err("ambiguous_argument_sources".into());
    }
    let array = if let Some(path) = &options.args_file {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("invalid_arguments_file".into());
        }
        Some(argument_array(file, false)?)
    } else if options.args_stdin {
        Some(piped_arguments()?)
    } else {
        None
    };
    let args = array.as_deref().unwrap_or(args);
    let cwd = options
        .cwd
        .as_deref()
        .unwrap_or(root)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let vars = options
        .vars
        .iter()
        .map(|v| {
            v.split_once('=')
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .ok_or("expected NAME=VALUE")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut input = Vec::new();
    let mut source = None;
    if let Some(id) = options.stdin_from.as_deref() {
        input = saved_stdout(store::load(root, id)?)?;
        source = Some(json!({
            "id":id, "stream":"stdout", "bytes":input.len(),
            "sha256":crate::search::hash(&input)
        }));
    } else if options.stdin {
        const MAX: usize = 8 * 1024 * 1024;
        io::stdin()
            .lock()
            .take((MAX + 1) as u64)
            .read_to_end(&mut input)
            .map_err(|e| e.to_string())?;
        if input.len() > MAX {
            return Err("stdin_too_large".into());
        }
    }
    let run = process::execute_capture(
        Path::new(program),
        args,
        &cwd,
        &vars,
        input,
        Duration::from_millis(options.timeout_ms),
        (
            (options.keep_bytes, options.tail_bytes),
            options.framework.filter(|_| options.focus),
        ),
    )?;
    let status = status(&run);
    let mut report = json!({
        "schema_version":1,"kind":"run","id":null,"code":run.code,"timed_out":run.timed_out,
        "elapsed_ms":run.elapsed_ms,"stdin_complete":run.stdin_complete,
        "status":status,"stdout":preview(&run.stdout),"stderr":preview(&run.stderr)
    });
    if let Some(source) = source {
        report["stdin_source"] = source;
    }
    if let Some(framework) = options.framework {
        report["diagnosis"] = diagnosis(&run, framework)?;
    }
    #[cfg(windows)]
    {
        report["windows_exit_code"] = json!(run.code.map(|code| code as u32));
    }
    if !options.no_store {
        match store::save(root, &run) {
            Ok(id) => {
                report["id"] = json!(id);
                let diag = &report["diagnosis"];
                let brief = options.focus
                    && (diag["evidence"].is_array()
                        || diag["tail_evidence"]["evidence"].is_array()
                        || diag["focus_evidence"].is_array());
                let resume = |s: &Stream| {
                    if brief {
                        s.first_retained()
                    } else {
                        resume_offset(s)
                    }
                };
                if brief {
                    report["previews_omitted"] = json!(true);
                    report["stdout"] = stats(&run.stdout);
                    report["stderr"] = stats(&run.stderr);
                }
                let stdout = resume(&run.stdout);
                let stderr = resume(&run.stderr);
                if stdout.is_some() || stderr.is_some() {
                    report["resume_offsets"] = json!({"stdout":stdout,"stderr":stderr});
                    report["search_hint"] = json!(format!("sash output {id} --find TEXT"));
                }
            }
            Err(error) => store::unsaved(&mut report, error),
        }
    }
    Ok(report)
}

struct Bytes {
    page: Vec<u8>,
    next: Option<u64>,
    after_gap: Option<u64>,
}

// At most one page of contiguous bytes. A quote can adjoin either regular
// range, but a physical gap, even one byte wide, always ends the read.
fn read_range(stream: &Stream, offset: u64, length: usize) -> Result<Bytes, String> {
    stream.validate_focus()?;
    let tail_at = stream
        .total
        .checked_sub(stream.tail.len() as u64)
        .ok_or("invalid_stream")?;
    let segments = std::iter::once((0, stream.data.as_slice()))
        .chain(stream.focus.iter().map(|q| (q.offset, q.text.as_bytes())))
        .chain((!stream.tail.is_empty()).then_some((tail_at, stream.tail.as_slice())));
    let mut bytes = Bytes {
        page: Vec::new(),
        next: None,
        after_gap: None,
    };
    let mut cursor = offset;
    for (start, raw) in segments {
        if cursor < start {
            bytes.after_gap = Some(start);
            break;
        }
        let end = start + raw.len() as u64;
        if cursor >= end {
            continue;
        }
        let from = (cursor - start) as usize;
        let n = (raw.len() - from).min(length - bytes.page.len());
        bytes.page.extend_from_slice(&raw[from..from + n]);
        cursor += n as u64;
        if cursor < end {
            bytes.next = Some(cursor);
            break;
        }
    }
    if bytes.page.is_empty()
        && !(offset == stream.total
            && (!stream.tail.is_empty() || offset == stream.data.len() as u64))
    {
        return Err("offset_not_retained".into());
    }
    Ok(bytes)
}

#[test]
fn reading_contiguous_bytes_stops_only_at_real_gaps() {
    let row = |offset| process::Fragment {
        offset,
        text: "E   error".into(),
        kind: "pytest_message".into(),
    };
    let stream = Stream {
        data: b"abc\n".to_vec(),
        focus: vec![row(4), row(14)],
        tail: b"\nend".to_vec(),
        total: 27,
        complete: false,
    };
    let first = read_range(&stream, 0, 65536).unwrap();
    assert_eq!(first.page, b"abc\nE   error");
    assert_eq!((first.next, first.after_gap), (None, Some(14)));
    assert_eq!(read_range(&stream, 0, 4).unwrap().next, Some(4));
    assert!(read_range(&stream, 13, 1).is_err());
    assert_eq!(
        read_range(&stream, 14, 65536).unwrap().page,
        b"E   error\nend"
    );
    assert_eq!(read_range(&stream, 20, 4).unwrap().next, Some(24));
    assert_eq!(stats(&stream)["missing_ranges"], json!([[13, 14]]));
    assert_eq!(stats(&stream)["retained"], 26);
}

pub fn output(root: &Path, page: Page) -> Result<Value, String> {
    if page.find.is_some() || page.exclude_lines.is_some() {
        return find::output(root, &page);
    }
    let channel = page.stream.unwrap_or(Channel::Stdout);
    if !(1..=65536).contains(&page.length) {
        return Err("length_out_of_bounds".into());
    }
    let run: Run = store::load(root, &page.id)?;
    let stream = match channel {
        Channel::Stdout => run.stdout,
        Channel::Stderr => run.stderr,
    };
    let offset = page.offset as u64;
    let read = read_range(&stream, offset, page.length)?;
    let bytes = read.page.as_slice();
    if page.raw {
        let mut out = io::stdout().lock();
        out.write_all(bytes)
            .and_then(|_| out.flush())
            .map_err(|e| e.to_string())?;
        return Ok(Value::Null);
    }
    let mut data = stats(&stream);
    data["schema_version"] = json!(1);
    data["id"] = json!(page.id);
    data["kind"] = json!("output");
    data["stream"] = json!(channel);
    data["offset"] = json!(page.offset);
    data["next_offset"] = json!(read.next);
    if !stream.focus.is_empty() {
        data["next_range"] = json!(read.after_gap);
    }
    data["text"] = json!(String::from_utf8_lossy(bytes));
    data["lossy"] = json!(std::str::from_utf8(bytes).is_err());
    let mut hex = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        write!(hex, "{b:02x}").unwrap();
    }
    data["hex"] = json!(hex);
    Ok(data)
}
