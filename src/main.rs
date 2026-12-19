mod doctor;
mod guide;
mod mcp;
mod reply;
use clap::{Parser, Subcommand, ValueEnum};
use reply::CliJson;
use sash_agent::{
    read,
    search::Query,
    verify::{self, Expect},
};
use serde_json::{json, Value};
use std::{num::NonZeroUsize, path::Path, process::ExitCode};

fn parse_page_bytes(s: &str) -> Result<NonZeroUsize, &'static str> {
    s.parse::<NonZeroUsize>()
        .ok()
        .filter(|n| n.get() >= 512)
        .ok_or("expected a JSON page budget of at least 512 bytes")
}

#[derive(Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
enum Language {
    #[default]
    En,
    Zh,
}

#[derive(Clone, Copy, ValueEnum)]
enum AgentGuide {
    /// General command-line workflow
    Cli,
    /// Four read-only MCP tools
    Mcp,
    /// Cross-file literal edits with the CLI and unchanged Git staging
    Edits,
    /// Approve a separate Windows writer and inspect its verified receipt
    Writer,
    /// Review a literal rename and preserve lines with an exact prefix on Windows
    Rename,
}

#[derive(Parser)]
#[cfg_attr(windows, command(after_help = include_str!("windows-edit-quick.txt")))]
#[command(
    name = "sash",
    version,
    about = "Check the evidence behind a code change"
)]
struct Cli {
    #[command(subcommand)]
    command: Action,
    /// Emit one machine-readable object on stdout
    #[arg(long, global = true)]
    json: bool,
    /// Emit JSON with Unicode escapes for shells that decode pipes using a legacy code page
    #[arg(long, global = true)]
    ascii_json: bool,
    /// Select the language of human-readable results
    #[arg(long, global = true, value_enum, default_value_t)]
    lang: Language,
}

// An option conflicting with a required flag can waive that requirement
// in clap. Reject incompatible modes directly even if --review is absent.
const REVIEW_FORMATS: [&str; 5] = [
    "brief",
    "preview_all",
    "preview_keep_files",
    "preview_keep_prefix",
    "preview_keep_new",
];
const NON_REVIEW_MODES: [&str; 4] = ["plan", "compact", "no_store", "locations"];

fn numbered_conflicts() -> impl Iterator<Item = &'static str> {
    REVIEW_FORMATS.into_iter().chain(NON_REVIEW_MODES)
}

#[derive(Subcommand)]
enum Action {
    /// Separate staged, unstaged, conflicted and new paths at a Git root
    Changes,
    /// Inspect earlier pytest or Rust test output without starting a process
    Diagnose {
        id: String,
        #[arg(long, value_enum)]
        framework: sash_agent::run::Framework,
    },
    /// Execute one authorized native program and capture both streams
    Run(sash_agent::run::Launch),
    /// Read or search saved output without repeating the command
    Output(sash_agent::run::Page),
    /// Show examples and verdicts in English or Chinese
    Guide {
        /// Print project instructions without editing any files
        #[arg(long, value_enum)]
        agent: Option<AgentGuide>,
        /// Include private absolute paths for writer or rename on Windows. Verify both programs first
        #[arg(long)]
        local_paths: bool,
        /// Print a private SKILL.md for --agent writer --local-paths from a paired Windows package
        #[arg(long)]
        skill: bool,
    },
    /// Serve four read-only tools on standard input and output
    Mcp {
        /// Bind the server to one trusted workspace
        #[arg(long)]
        root: std::path::PathBuf,
    },
    /// Read lines from paths or ranges. Add --changes for Git status in the same reply
    Read {
        /// Also run sash changes at a trusted Git root and return both results as JSON
        #[arg(long)]
        changes: bool,
        /// One to sixteen workspace-relative paths with shared options
        #[arg(required_unless_present = "ranges")]
        paths: Vec<String>,
        /// Repeat for up to 16 ranges. Line numbers are one-based and inclusive.
        #[arg(long="range", value_name="PATH:START[-END][:ENCODING]", conflicts_with_all=["paths","start","lines","encoding"])]
        ranges: Vec<read::Range>,
        /// Require the same bytes and use the encoding from a working-tree search
        #[arg(long, value_name = "ID", conflicts_with = "encoding")]
        if_unchanged: Option<String>,
        /// First line for all paths (default 1)
        #[arg(long)]
        start: Option<usize>,
        /// Number of lines per path (default 100, maximum 2000)
        #[arg(long)]
        lines: Option<usize>,
        /// Fit a common page to N JSON bytes (min 512). Check next_line. Implies JSON
        #[arg(long, value_name = "N", requires = "paths", conflicts_with_all = ["lines","ranges"],
              value_parser = parse_page_bytes)]
        page_bytes: Option<NonZeroUsize>,
        /// Shared encoding for paths (default auto)
        #[arg(long)]
        encoding: Option<String>,
    },
    /// Check native argument and stream handling in this environment
    #[command(after_help = doctor::HANDOFF_HELP)]
    Doctor {
        /// Compare the caller's arguments with the fixed sample below
        #[arg(long)]
        handoff: bool,
        #[arg(last = true, requires = "handoff", value_name = "SAMPLE")]
        sample: Vec<std::ffi::OsString>,
    },
    /// Find text and coverage gaps. To read files with OLD hits use OLD --also NEW --review --read-matches
    #[cfg_attr(windows, command(after_help = include_str!("windows-edit-quick.txt")))]
    Find {
        #[command(flatten)]
        query: Query,
        /// Read two literals ["OLD","NEW"] from a trusted UTF-8 JSON pipe (BOM required on Windows)
        #[arg(long, conflicts_with_all = ["query", "also", "pair", "simultaneous", "regex"])]
        terms_stdin: bool,
        /// Save a baseline for 2 to 8 simultaneous literal changes. Repeat per pair. Conflicts with --no-store
        #[arg(long, value_names = ["OLD", "NEW"], num_args = 2,
            conflicts_with_all = ["query", "also", "simultaneous", "regex", "commit", "hit_pattern", "plan", "no_store"])]
        pair: Vec<String>,
        /// Match a literal suffix at any depth, e.g. .env includes app.env and .env. Repeat instead of --glob
        #[arg(long = "suffix", value_name = "SUFFIX")]
        suffixes: Vec<String>,
        /// For two literal terms, return a checked byte plan instead of a page of hits
        #[arg(long, conflicts_with_all = REVIEW_FORMATS)]
        plan: bool,
        /// Review every original source by file and line for --also NEW or simultaneous pairs (JSON)
        #[arg(long, conflicts_with_all = NON_REVIEW_MODES)]
        review: bool,
        /// With --review, read each --path against the saved ID (1 to 16 files only, no folders, default 100 lines each)
        #[arg(long, group = "review_read", requires_all = ["review", "paths"],
              conflicts_with_all = NON_REVIEW_MODES)]
        read_paths: bool,
        /// With --review, keep folder filters and read files with OLD hits, including kept lines (up to 16 files, default 100 lines each)
        #[arg(long, group = "review_read", requires = "review",
              conflicts_with_all = NON_REVIEW_MODES)]
        read_matches: bool,
        /// First N lines per file with --read-paths or --read-matches (1 to 2000). Check next_line and the shared 32 KiB text limit
        #[arg(long, value_name = "N", requires = "review_read",
              conflicts_with_all = NON_REVIEW_MODES,
              value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..=read::MAX_LINES as u64))]
        lines: Option<usize>,
        /// Fit the review and a page of each requested file to N JSON bytes (min 512). Check next_line
        #[arg(long, value_name = "N", requires = "review_read",
              conflicts_with_all = ["lines", "plan", "compact", "no_store", "locations"],
              value_parser = parse_page_bytes)]
        page_bytes: Option<NonZeroUsize>,
        /// After a successful --review, include Git changes for the whole checkout
        #[arg(long, requires = "review", conflicts_with_all = NON_REVIEW_MODES)]
        changes: bool,
        /// With --review, shorten the header on success. Keep every OLD row and diagnostic
        #[arg(long, requires = "review")]
        brief: bool,
        /// With --review, number files for the Windows writer. Conflicts with --brief and all preview options
        #[arg(long, requires = "review", conflicts_with_all = numbered_conflicts())]
        numbered: bool,
        /// With --review --numbered, share a directory prefix and show one row per file in JSON
        #[arg(long, requires_all = ["review", "numbered"], conflicts_with_all = numbered_conflicts())]
        file_table: bool,
        #[command(flatten)]
        preview: Box<verify::PreviewOptions>,
        /// Emit compact JSON with match lines. Use show for full saved coordinates
        #[arg(long, conflicts_with_all = REVIEW_FORMATS)]
        compact: bool,
        /// JSON positions without line text. Page with show ID --page 2 --locations. --no-store skips saving full hits and disables paging
        #[arg(long, conflicts_with_all = REVIEW_FORMATS.into_iter().chain(["compact", "context", "plan", "review"]))]
        locations: bool,
        /// Skip persistence of this result
        #[arg(long, conflicts_with_all = REVIEW_FORMATS)]
        no_store: bool,
    },
    /// Read a frozen result page and check its files for changes
    Show {
        id: String,
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// JSON hit positions without line text. Still check this page for stale files
        #[arg(long)]
        locations: bool,
    },
    /// Preview byte ranges for a saved OLD/NEW search at the Git root. Never write files
    Plan {
        id: String,
        /// Protect all OLD matches on this line. Repeat these options on verify
        #[arg(long = "keep-line", value_name = "PATH:LINE")]
        keep_lines: Vec<String>,
        /// Protect one OLD from a single-pair review. Use the original one-based line and Unicode scalar column. Repeat on verify
        #[arg(long = "keep-hit", value_name = "PATH:LINE:COLUMN")]
        keep_hits: Vec<String>,
    },
    /// Recheck a saved search or compare its staged entries
    Verify {
        id: String,
        /// Presence condition for a text check (default absent)
        #[arg(long, value_enum)]
        expect: Option<Expect>,
        /// Check every pattern together in order, e.g. absent,present
        #[arg(long, value_enum, value_delimiter = ',', conflicts_with_all = ["expect", "pattern"])]
        expect_all: Vec<Expect>,
        /// Select a zero-based pattern index from a multi-pattern search
        #[arg(long)]
        pattern: Option<usize>,
        /// Check that only literal OLD to NEW substitutions changed the selected file bytes
        #[arg(long, conflicts_with_all = ["expect", "pattern", "expect_all"])]
        exact_replacement: bool,
        /// Check only staged entries across the Git root, or combine with --exact-replacement
        #[arg(long)]
        same_index: bool,
        /// Check exact edits and staged entries. Return all changed paths and remaining OLD positions as JSON
        #[arg(long, conflicts_with_all = ["expect", "pattern", "expect_all", "no_store"])]
        receipt: bool,
        /// With --exact-replacement or --receipt and baseline.keep_on_verify, preserve all OLD on this
        /// original root-relative line (one-based) for this check only. Repeat for more lines
        #[arg(long = "keep-line", value_name = "PATH:LINE")]
        keep_lines: Vec<String>,
        /// With --exact-replacement or --receipt and baseline.keep_hit_on_verify, preserve one OLD
        /// for this check only. Use the original one-based line and Unicode scalar column. Repeat per hit
        #[arg(long = "keep-hit", value_name = "PATH:LINE:COLUMN")]
        keep_hits: Vec<String>,
        /// Emit compact JSON without repeating matches on a complete, saved pass
        #[arg(long)]
        compact: bool,
        /// Skip persistence of the new observation
        #[arg(long)]
        no_store: bool,
    },
    #[command(hide = true)]
    Probe { values: Vec<String> },
}

fn dispatch(root: &Path, command: Action) -> Result<Value, String> {
    match command {
        Action::Changes => sash_agent::changes::changes(root),
        Action::Diagnose { id, framework } => sash_agent::run::inspect(root, &id, framework),
        Action::Run(options) => sash_agent::run::launch(root, options),
        Action::Output(page) => sash_agent::run::output(root, page),
        Action::Read {
            paths,
            ranges,
            page_bytes,
            if_unchanged,
            start,
            lines,
            encoding,
            ..
        } => batch(
            root,
            mcp::Read {
                paths: (!paths.is_empty()).then_some(paths),
                ranges: (!ranges.is_empty()).then_some(ranges),
                start,
                lines,
                encoding,
                if_unchanged,
            },
            page_bytes.is_some(),
        ),
        Action::Find {
            mut query,
            terms_stdin,
            pair,
            suffixes,
            plan,
            review,
            numbered,
            preview,
            no_store,
            compact,
            ..
        } => {
            if terms_stdin {
                let [old, new] = sash_agent::run::piped_terms()?;
                query.query = old;
                query.also.push(new);
            } else if !pair.is_empty() {
                let mut terms = pair.into_iter();
                query.query = terms.next().ok_or("expected_two_to_eight_pairs")?;
                query.also = terms.collect();
                query.simultaneous = true;
            }
            let query = query.with_suffixes(suffixes)?;
            if numbered {
                return verify::numbered_review(root, query);
            }
            if review {
                return verify::review_with_preview(root, query, *preview);
            }
            if plan && (no_store || compact) {
                return Err("plan_requires_storage_and_full_output".into());
            }
            if plan {
                verify::find_plan(root, query)
            } else {
                verify::find(root, query, no_store)
            }
        }
        Action::Show { id, page, .. } => verify::show(root, &id, page, true),
        Action::Plan {
            id,
            keep_lines,
            keep_hits,
        } => verify::replacement_plan_with_hits(root, &id, &keep_lines, &keep_hits),
        Action::Verify {
            id,
            expect,
            expect_all,
            exact_replacement,
            same_index,
            receipt,
            keep_lines,
            keep_hits,
            pattern,
            no_store,
            ..
        } => {
            if receipt {
                return verify::edit_receipt_with_hits(root, &id, &keep_lines, &keep_hits);
            }
            // An explicit presence condition must never be silently dropped.
            if same_index && (expect.is_some() || !expect_all.is_empty() || pattern.is_some()) {
                return Err("same_index_requires_exact_replacement".into());
            }
            if !keep_lines.is_empty() && !exact_replacement {
                return Err("keep_line_requires_exact_replacement".into());
            }
            if !keep_hits.is_empty() && !exact_replacement {
                return Err("keep_hit_requires_exact_replacement".into());
            }
            if exact_replacement {
                verify::exact_with_hits(
                    root,
                    &id,
                    no_store,
                    true,
                    same_index,
                    &keep_lines,
                    &keep_hits,
                )
            } else if same_index {
                verify::index_only(root, &id, true)
            } else if expect_all.is_empty() {
                verify::verify(
                    root,
                    &id,
                    expect.unwrap_or(Expect::Absent),
                    no_store,
                    pattern,
                    true,
                )
            } else {
                verify::verify_all(root, &id, &expect_all, no_store, true)
            }
        }
        _ => unreachable!(),
    }
}

fn batch(root: &Path, args: mcp::Read, auto_page: bool) -> Result<Value, String> {
    let guard = args.if_unchanged.as_deref();
    let batch = match (args.paths, args.ranges) {
        (Some(paths), None) if auto_page => read::read_page(
            root,
            &paths,
            args.start.unwrap_or(1),
            args.encoding.as_deref(),
            guard,
        )?,
        (Some(paths), None) => read::read_paths(
            root,
            &paths,
            args.start.unwrap_or(1),
            args.lines.unwrap_or(100),
            args.encoding.as_deref(),
            guard,
        )?,
        (None, Some(ranges))
            if args.start.is_none() && args.lines.is_none() && args.encoding.is_none() =>
        {
            read::ranges(root, &ranges, guard)?
        }
        _ => return Err("choose_paths_with_shared_options_or_ranges".into()),
    };
    let mut data = json!({"schema_version":1,"items":batch.items,"complete":batch.complete,"verdict":"observed"});
    if auto_page
        && batch
            .items
            .iter()
            .any(|i| i.issue.as_deref() == Some("output_limit"))
    {
        data["hint"] =
            json!("First lines exceed the shared 32 KiB text limit. Read fewer paths together.");
    }
    if let Some(id) = guard {
        data["baseline_id"] = json!(id);
    }
    Ok(data)
}

fn error_json(error: &str) -> Value {
    let mut data = json!({"schema_version":1,"error":error});
    if let Some(hint) = error_hint(error, false) {
        data["hint"] = json!(hint);
    }
    data
}

// Keep the independent results even on a partial read or Git failure.
// Nothing here makes the observations atomic.
fn part(result: Result<Value, String>, exit: &mut u8) -> Value {
    let (mut data, code) = match result {
        Ok(data) => {
            let code = verify::exit(&data);
            (data, code)
        }
        Err(error) => (error_json(&error), 3),
    };
    data["cli_exit"] = json!(code);
    *exit = (*exit).max(code);
    data
}

enum ReviewSource {
    Paths(Vec<String>),
    Matches,
}

fn review_page(
    root: &Path,
    proposal: &Value,
    source: ReviewSource,
    lines: Option<usize>,
    auto_page: bool,
    zh: bool,
) -> Result<Value, String> {
    let id = proposal["id"].as_str().ok_or("review_not_saved")?;
    let explicit = matches!(&source, ReviewSource::Paths(_));
    let paths = match source {
        ReviewSource::Paths(paths) => paths,
        ReviewSource::Matches => {
            // Use this invocation's complete OLD rows before file-table projection.
            // A preview may omit files with protected hits. It never selects reads.
            let files = proposal["review"]["files"]
                .as_array()
                .ok_or("review_files_missing")?;
            if files.is_empty() {
                return Ok(
                    json!({"schema_version":1,"baseline_id":id,"verdict":"observed",
                    "complete":true,"items":[]}),
                );
            }
            if files.len() > read::MAX_FILES {
                return Ok(
                    json!({"schema_version":1,"baseline_id":id,"verdict":"unknown",
                    "complete":false,"reason":"too_many_matching_files","matched_files":files.len(),
                    "limit":read::MAX_FILES,
                    "hint":"Use read --if-unchanged ID with smaller groups of reviewed paths."}),
                );
            }
            files
                .iter()
                .map(|f| {
                    f["path"]
                        .as_str()
                        .map(str::to_owned)
                        .ok_or("review_path_missing")
                })
                .collect::<Result<_, _>>()?
        }
    };
    let mut page = batch(
        root,
        mcp::Read {
            paths: Some(paths),
            ranges: None,
            if_unchanged: Some(id.into()),
            start: None,
            lines,
            encoding: None,
        },
        auto_page,
    )?;
    // Keep byte-budgeted replies stable. A missing item need not be a directory.
    if explicit
        && !auto_page
        && page["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|i| i["issue"] == "not_in_search"))
    {
        page["hint"] = json!(if zh {
            "使用 --read-paths 时，每个 --path 都须指向搜索范围内的文件。保留原筛选条件。只看命中行可移除 --read-paths 和 --lines。仅在获准读取所有旧词命中文件时才改用 --read-matches。"
        } else {
            "--read-paths requires each --path to name a file in the saved search. Keep the filters. For matching rows alone omit --read-paths and --lines. Use --read-matches only if authorized to read all files with OLD hits."
        });
    }
    Ok(page)
}

fn review_checks(
    root: &Path,
    proposal: Value,
    page: Option<Result<Value, String>>,
    changes: bool,
) -> (Value, u8) {
    let mut exit = 0;
    let mut data = json!({"schema_version":1, "kind":"review_checks"});
    if let Some(read) = page {
        data["read"] = part(read, &mut exit);
    }
    data["proposal"] = part(Ok(proposal), &mut exit);
    if changes {
        data["changes"] = part(sash_agent::changes::changes(root), &mut exit);
    }
    data["complete"] = json!(exit == 0);
    (data, exit)
}

fn execute(root: &Path, command: Action, zh: bool) -> Result<(Value, u8), String> {
    match &command {
        Action::Read { changes: true, .. } => {
            let mut exit = 0;
            let mut data = json!({"schema_version":1, "kind":"read_changes"});
            data["read"] = part(dispatch(root, command), &mut exit);
            data["changes"] = part(sash_agent::changes::changes(root), &mut exit);
            data["complete"] = json!(exit == 0);
            return Ok((data, exit));
        }
        Action::Find {
            query,
            review: true,
            pair,
            terms_stdin,
            read_paths,
            read_matches,
            lines,
            page_bytes,
            changes,
            brief,
            numbered,
            file_table,
            ..
        } => {
            let source = if *read_matches {
                Some(ReviewSource::Matches)
            } else {
                read_paths.then(|| ReviewSource::Paths(query.paths.clone()))
            };
            let (lines, auto, changes) = (*lines, page_bytes.is_some(), *changes);
            let (brief, table) = (*brief || *numbered, *file_table);
            // A single search term is valid outside a replacement review.
            // Let dispatch validate filters and preview options first.
            let missing_target = query.also.is_empty()
                && !query.query.is_empty()
                && pair.is_empty()
                && !terms_stdin
                && !query.simultaneous
                && !query.regex
                && query.commit.is_none()
                && query.scope != sash_agent::scope::Scope::Directory
                && query.keep_lines.is_empty()
                && query.hit_pattern.unwrap_or(0) == 0;
            let mut proposal = match dispatch(root, command) {
                Err(error)
                    if missing_target
                        && error == "replacement_requires_two_distinct_working_tree_literals" =>
                {
                    let mut data = error_json(&error);
                    data["hint"] = json!(if zh {
                        "保留范围和筛选条件。审阅替换用 sash find OLD --also NEW --review，新旧词须不同。仅搜索用 sash find OLD --ascii-json，去掉审阅选项。"
                    } else {
                        "Keep the scope and filters. To review a replacement use sash find OLD --also NEW --review with different literals. For search only, use sash find OLD --ascii-json without review options."
                    });
                    return Ok((data, 3));
                }
                result => result?,
            };
            let code = verify::exit(&proposal);
            if code != 0 {
                // Preserve the original diagnostic. Never attach unchecked text.
                return Ok((proposal, code));
            }
            let page = source.map(|s| review_page(root, &proposal, s, lines, auto, zh));
            if brief {
                reply::brief_review(&mut proposal, table);
            }
            if page.is_none() && !changes {
                return Ok((proposal, code));
            }
            return Ok(review_checks(root, proposal, page, changes));
        }
        _ => {}
    }
    let data = dispatch(root, command)?;
    let exit = match data["kind"].as_str() {
        Some("output" | "diagnosis") => 0,
        Some("run") if data["status"] != "exited" => 2,
        Some("run") if data["code"] == 0 && data["stdin_complete"] == false => 2,
        Some("run") => u8::from(data["code"] != 0),
        _ => verify::exit(&data),
    };
    Ok((data, exit))
}

fn git_listing_failed(error: &str) -> bool {
    matches!(error, "git_not_found" | "git_root_unverified")
        || error.starts_with("git_start:")
        || error.starts_with("git_ls_files_failed:")
}

fn error_hint(reason: &str, zh: bool) -> Option<&'static str> {
    if matches!(
        reason,
        "expected_two_literal_terms" | "invalid_literal_terms"
    ) {
        Some(if zh {
            "向 --terms-stdin 传入仅含旧词和新词的 JSON 数组。两词须非空、不同、各不超过 4096 个 UTF-8 字节且不含控制字符。"
        } else {
            "Pipe a JSON array of two distinct nonempty strings to --terms-stdin. Use at most 4096 UTF-8 bytes per term and no control characters."
        })
    } else if reason == "length_out_of_bounds" {
        Some(if zh {
            "用 --length 指定 1 到 65536 字节，按 next_offset 继续。查关键词用 --find TEXT。"
        } else {
            "Read 1 to 65536 bytes with --length and continue at next_offset. For a literal use --find TEXT."
        })
    } else if reason == "invalid_line_filter" {
        Some(if zh {
            "请用 --exclude-lines 提供匹配整行的正则表达式，长度为 1 到 4096 个 UTF-8 字节。"
        } else {
            "Use --exclude-lines with a valid whole-line regex of 1 to 4096 UTF-8 bytes."
        })
    } else if reason == "invalid_output_literal" {
        Some(if zh {
            "请用 --find 指定 1 到 4096 个 UTF-8 字节的搜索文本。"
        } else {
            "Use --find with a literal of 1 to 4096 UTF-8 bytes."
        })
    } else if reason == "output_page_out_of_bounds" {
        Some(if zh {
            "从第 1 页开始。仅当 has_more 为 true 时才读取下一页。"
        } else {
            "Start at page 1 and advance only while has_more is true."
        })
    } else if reason == "source_run_unsuccessful" {
        Some(if zh {
            "来源命令未成功结束或输入写入不完整。先核对原运行记录。未启动接收程序。"
        } else {
            "The source did not finish successfully or its input was incomplete. Inspect the original run. The receiver was not launched."
        })
    } else if reason == "source_stdout_incomplete" {
        Some(if zh {
            "原运行记录没有完整保留标准输出。未启动接收程序。先核对保留范围，避免重复执行有副作用的命令。"
        } else {
            "The source record lacks complete stdout. The receiver was not launched. Check retained ranges before considering another run."
        })
    } else if reason == "same_index_requires_exact_replacement" {
        Some(if zh {
            "单独使用 --same-index 核对暂存条目，或加 --exact-replacement 同时核对替换。另行检查词是否存在。"
        } else {
            "Use --same-index alone for staging or add --exact-replacement to check edited bytes too. Run presence checks separately."
        })
    } else if reason == "keep_line_requires_exact_replacement" {
        Some(if zh {
            "仅当原查询的 baseline.keep_on_verify 为 true 时，才可用 verify ID --exact-replacement --keep-line 路径:行号。"
        } else {
            "Use verify ID --exact-replacement --keep-line PATH:LINE only when the original search reports baseline.keep_on_verify=true."
        })
    } else if reason == "keep_hit_requires_exact_replacement" {
        Some(if zh {
            "复查时将 --keep-hit 与 --exact-replacement 或 --receipt 一起使用。行号和列号取自原始审阅结果。"
        } else {
            "Use verify ID --keep-hit PATH:LINE:COLUMN with --exact-replacement or --receipt. Use the original review coordinates."
        })
    } else if reason == "keep_hit_on_verify_unavailable" {
        Some(if zh {
            "仅当编辑前单组字面量的 --review 结果中 baseline.keep_hit_on_verify 为 true 时，才可按原位置保留命中。"
        } else {
            "Use --keep-hit only when a single-pair --review before editing reports baseline.keep_hit_on_verify=true."
        })
    } else if matches!(reason, "invalid_keep_hit" | "keep_hit_without_match") {
        Some(if zh {
            "请从原始审阅结果中复制旧词的位置，格式为 路径:行号:列号。行号从 1 开始，列号按 Unicode 标量值从 1 计数。"
        } else {
            "Copy PATH:LINE:COLUMN from an OLD match in the original review. Lines and Unicode scalar columns start at 1."
        })
    } else if reason == "keep_lines_already_saved" {
        Some(if zh {
            "原查询已指定保留行。复查原方案时请沿用该 ID 并省略 --keep-line 和 --keep-hit。"
        } else {
            "The original search already specified lines to keep. Reuse its ID without --keep-line or --keep-hit to check that plan."
        })
    } else if reason == "keep_on_verify_unavailable" {
        Some(if zh {
            "此基线不支持复查时选择保留行。需在编辑前用 find --keep-line 指定。"
        } else {
            "This baseline cannot select lines at verification time. Specify --keep-line in find before editing."
        })
    } else if matches!(reason, "invalid_suffix" | "conflicting_file_filters") {
        Some(if zh {
            "使用带点的字面后缀，例如 --suffix .env 或 --suffix .d.ts。不要与 --glob 混用。"
        } else {
            "Use a dotted suffix like --suffix .env or --suffix .d.ts without wildcards or --glob."
        })
    } else if matches!(
        reason,
        "invalid_encoding_path" | "overlapping_encoding_paths" | "conflicting_encoding_rules"
    ) {
        Some(if zh {
            "使用互不重叠的相对文件或目录，例如 --encoding-path legacy=gbk。不要与 --encoding 混用。"
        } else {
            "Use disjoint relative files or directories, e.g. --encoding-path legacy=gbk without --encoding."
        })
    } else if reason == "expected GLOB=ENCODING" {
        Some(if zh {
            "要强制所选 CSV 使用 UTF-8，请用 --encoding '**/*.csv=utf-8'。按目录指定请改用 --encoding-path src=utf-8。"
        } else {
            "Use --encoding '**/*.csv=utf-8' to require UTF-8 for selected CSV files. For a literal directory, use --encoding-path src=utf-8 instead."
        })
    } else if reason == "invalid_encoding_glob" {
        Some(if zh {
            "编码规则使用相对文件模式，例如 src/**/*.ini=gbk。不要使用绝对路径、父目录、空路径段或尾斜线。"
        } else {
            "Use a relative file pattern such as src/**/*.ini=gbk. Avoid absolute paths, parent directories, empty components and trailing slashes."
        })
    } else if reason == "encoding_rule_requires_new_search" {
        Some(if zh {
            "旧记录中的编码规则可能漏掉文件。请核对规则后重新查询。不要重复写入。"
        } else {
            "An old encoding rule may have missed files. Check the encoding paths and start a new search. Do not repeat a write."
        })
    } else if reason == "invalid_glob" {
        Some(if zh {
            "请用相对路径和正斜杠，例如 -g 'src/*.rs'。不支持 ! 排除规则。"
        } else {
            "Use relative patterns with forward slashes, e.g. -g 'src/*.rs'. Negated globs are unsupported."
        })
    } else if reason == "git_context_override" {
        Some(if zh {
            "请核对宿主的 GIT_INDEX_FILE、GIT_DIR、GIT_WORK_TREE 和 GIT_COMMON_DIR。Sash 仅支持默认工作区及其索引。需要自定义设置时请用 Git 核对。"
        } else {
            "Check the host's GIT_INDEX_FILE, GIT_DIR, GIT_WORK_TREE and GIT_COMMON_DIR. Sash requires the checkout's default Git context. Use Git directly for custom settings."
        })
    } else if reason == "invalid_git_executable" {
        Some(if zh {
            "请在宿主中将 SASH_GIT_EXE 设为工作区外可信 Git 程序的绝对路径，或取消该变量以恢复 PATH 查找。"
        } else {
            "Set SASH_GIT_EXE in the host to an absolute path to trusted Git outside the workspace, or unset it to resume PATH lookup."
        })
    } else if git_listing_failed(reason) {
        Some(if zh {
            "请检查 PATH 中的 Git 和当前工作区。若要单独查目录，可在 find 时明确选择 --scope directory，范围可能包含被 Git 忽略的文件。"
        } else {
            "Check Git on PATH and the checkout. A separate search with sash find --scope directory can include ignored files."
        })
    } else {
        None
    }
}

fn mcp_query(root: &Path, action: mcp::Action) -> Result<(Value, String), String> {
    let compact = matches!(
        action,
        mcp::Action::Find { compact: true, .. }
            | mcp::Action::Verify { compact: true, .. }
            | mcp::Action::Verify { receipt: true, .. }
    );
    let mut data = match action {
        mcp::Action::Find {
            query,
            also,
            simultaneous,
            hit_pattern,
            keep_lines,
            regex,
            scope,
            paths,
            globs,
            suffixes,
            encoding,
            encoding_paths,
            context,
            limit,
            review,
            preview,
            compact,
        } => {
            if !review && preview.requested() {
                return Err("preview_requires_review".into());
            }
            if review && compact {
                return Err("review_conflicts_with_compact".into());
            }
            let scope = serde_json::from_value(json!(scope)).map_err(|_| "invalid_scope")?;
            let query = Query {
                commit: None,
                query,
                also,
                simultaneous,
                source_hits_only: false,
                hit_pattern,
                keep_lines,
                regex,
                scope,
                paths,
                globs,
                encoding,
                encoding_paths,
                context,
                limit,
            }
            .with_suffixes(suffixes)?;
            if review {
                verify::review_with_preview(root, query, preview)?
            } else {
                verify::find(root, query, false)?
            }
        }
        mcp::Action::Show { id, page } => verify::show(root, &id, page, false)?,
        mcp::Action::Verify {
            id,
            expect,
            expect_all,
            exact_replacement,
            same_index,
            keep_lines,
            keep_hits,
            pattern,
            receipt,
            ..
        } => {
            if (!keep_lines.is_empty() || !keep_hits.is_empty()) && !exact_replacement && !receipt {
                return Err("conflicting_expectations".into());
            }
            if (same_index || exact_replacement || receipt)
                && (expect.is_some() || expect_all.is_some() || pattern.is_some())
            {
                return Err("conflicting_expectations".into());
            }
            if receipt {
                verify::workspace_receipt_with_hits(root, &id, &keep_lines, &keep_hits)?
            } else if exact_replacement {
                verify::exact_with_hits(
                    root,
                    &id,
                    false,
                    false,
                    same_index,
                    &keep_lines,
                    &keep_hits,
                )?
            } else if same_index {
                verify::index_only(root, &id, false)?
            } else if let Some(all) = expect_all {
                if expect.is_some() || pattern.is_some() {
                    return Err("conflicting_expectations".into());
                }
                verify::verify_all(root, &id, &all, false, false)?
            } else {
                verify::verify(
                    root,
                    &id,
                    expect.unwrap_or(Expect::Absent),
                    false,
                    pattern,
                    false,
                )?
            }
        }
        mcp::Action::Read(args) => batch(root, args, false)?,
    };
    if compact {
        reply::compact(&mut data);
    }
    let text = limit_response(&mut data)?;
    Ok((data, text))
}

// Keep both the structured data and its separately escaped MCP text copy
// bounded. Reserve headroom for the JSON-RPC envelope and ordinary IDs.
fn limit_response(data: &mut Value) -> Result<String, String> {
    // Keep the accepted text for the transport. DecisionFirst only reorders
    // fields, so its length also measures the structured JSON.
    let encode = |d: &Value| -> Result<Option<String>, String> {
        let body = serde_json::to_string(&reply::DecisionFirst(d)).map_err(|e| e.to_string())?;
        if body.len() > 64 * 1024 {
            return Ok(None);
        }
        // Compact JSON has no raw control bytes. Its escaped copy adds
        // two quotes and one byte per quote or backslash in the body.
        if body.len() * 3 + 2 > 127 * 1024 {
            let extra = body.bytes().filter(|c| matches!(c, b'"' | b'\\')).count();
            if body.len() * 2 + extra + 2 > 127 * 1024 {
                return Ok(None);
            }
        }
        Ok(Some(body))
    };
    if let Some(text) = encode(data)? {
        return Ok(text);
    }
    if reply::omit_text_check(data) {
        if let Some(text) = encode(data)? {
            return Ok(text);
        }
    }
    data["display_limited"] = json!(true);
    // Whole reviews and receipts are indivisible. Keep the saved ID and
    // independent checks for recovery, but never offer a partial selection.
    let review = data.get("review").is_some();
    let receipt = data.get("receipt").is_some();
    if review {
        let obj = data.as_object_mut().unwrap();
        obj.remove("review");
        obj.remove("preview");
        // The size warning replaces the decoding advice. Keep the count.
        if obj.get("hint_code").is_some_and(|v| v == "auto_utf16") {
            obj.remove("hint_code");
        }
        data["verdict"] = json!("unknown");
        data["reason"] = json!("review_response_too_large");
        data["hint"] = json!("Do not edit from this response. Inspect saved pages with sash_show using id. If a page is too large, search again with a smaller limit.");
    } else if receipt {
        data.as_object_mut().unwrap().remove("receipt");
        data["verdict"] = json!("unknown");
        data["reason"] = json!("receipt_response_too_large");
        data["hint"] = json!("No receipt returned. Inspect edit_summary and saved pages with sash_show using the new id. Never retry the write.");
    }
    if data.get("hint").is_none() {
        data["hint"] = if data.get("baseline_id").is_some() {
            json!("Keep baseline_id for rechecks. Check truncation flags. Use sash_show with the new id for saved hit pages if available.")
        } else {
            json!("Narrow the paths, context or page size and repeat the query.")
        };
    }
    if review || receipt {
        if let Some(text) = encode(data)? {
            return Ok(text);
        }
    }
    data.as_object_mut().unwrap().remove("query");
    // Both edit_summary arrays are independently bounded to 4 KiB.
    // Preserve them even when the query or match excerpts do not fit.
    if let Some(changes) = data
        .pointer_mut("/delta/changes")
        .and_then(Value::as_array_mut)
    {
        if !changes.is_empty() {
            changes.clear();
            data["delta"]["changes_truncated"] = json!(true);
        }
    }
    if let Some(stale) = data["stale_paths"].as_array() {
        data["stale_count"] = json!(stale.len());
    }
    for keep in [1, 0] {
        for key in ["mismatches", "unavailable"] {
            if let Some(rows) = data
                .get_mut("replacement")
                .and_then(|r| r[key].as_array_mut())
            {
                rows.truncate(keep);
            }
        }
        for key in ["hits", "issues", "items"] {
            if let Some(a) = data.get_mut(key).and_then(Value::as_array_mut) {
                let extra = a.len().saturating_sub(keep);
                if extra > 0 {
                    a.truncate(keep);
                    let count = format!("omitted_{key}");
                    data[&count] = json!(data[&count].as_u64().unwrap_or(0) + extra as u64);
                    if key == "issues" {
                        data["issues_truncated"] = json!(true);
                    }
                }
            }
        }
        let visible = data["hits"].get(0).map(|h| h["path"].clone());
        if let Some(paths) = data.get_mut("stale_paths").and_then(Value::as_array_mut) {
            paths.retain(|p| Some(p) == visible.as_ref());
            if paths.len() as u64 != data["stale_count"].as_u64().unwrap_or(0) {
                data["stale_paths_truncated"] = json!(true);
            }
        }
        if let Some(text) = encode(data)? {
            return Ok(text);
        }
    }
    Err("response_too_large".into())
}

#[test]
fn mcp_text_fits_exactly_at_the_combined_limit() {
    let mut page = json!({"verdict":"observed","review":{"line":"\t\"\\中".repeat(5000)}});
    let bytes = |d: &Value| {
        let s = serde_json::to_string(d).unwrap();
        s.len() + serde_json::to_vec(&s).unwrap().len()
    };
    let pad = (127 * 1024 - bytes(&page)) / 2;
    page["review"]["line"] =
        json!(page["review"]["line"].as_str().unwrap().to_owned() + &"x".repeat(pad));
    assert_eq!(bytes(&page), 127 * 1024);
    let original = page.clone();
    page["text_check"] = json!({"strictly_decoded":{"utf-8":2},"nul_free":true,"without_old":1});
    let text = limit_response(&mut page).unwrap();
    assert_eq!(page, original);
    assert!(text.starts_with("{\"verdict\":\"observed\""));
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), page);
    page["review"]["line"] = json!(page["review"]["line"].as_str().unwrap().to_owned() + "x");
    let text = limit_response(&mut page).unwrap();
    assert_eq!(page["reason"], "review_response_too_large");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), page);
}

#[test]
fn escaped_text_copy_counts_against_the_response_limit() {
    let mut page = json!({"verdict":"observed","hits":[{"text":"\\".repeat(25000)}]});
    assert!(serde_json::to_vec(&page).unwrap().len() < 65536);
    limit_response(&mut page).unwrap();
    assert_eq!(page["display_limited"], true);
    assert_eq!(page["omitted_hits"], 1);
    assert_eq!(page["verdict"], "observed");
}

#[test]
fn edit_summary_survives_oversized_queries_and_hits() {
    let summary = json!({"changed_path_count":2,"changed_paths":["a", "b"],
        "changed_paths_truncated":false,"old_count":2,"old_locations":[{"path":"a","line":1,"column":2}],
        "old_locations_truncated":true,"protected_occurrences":1});
    let mut data = json!({"verdict":"passed","baseline_id":"R123","query":{"keep_lines":["x".repeat(66000)]},
        "hits":[{"text":"x".repeat(66000)}],"edit_summary":summary});
    limit_response(&mut data).unwrap();
    assert_eq!(data["display_limited"], true);
    assert_eq!(data["omitted_hits"], 1);
    assert_eq!(data["edit_summary"], summary);
    assert!(data["hint"].as_str().unwrap().contains("Keep baseline_id"));
}

#[test]
fn large_pages_keep_verdict_and_freshness() {
    let hit = json!({"path":"x","text":"a".repeat(1024)});
    let mut data = json!({"hits":vec![hit;100],"stale_paths":["x","y"],
        "issues":[{"path":"a","invalid_utf8_at":0},{"path":"b"}],
        "delta":{"removed":2,"remaining":1,"changes":[{"path":"x"}]},"verdict":"failed"});
    limit_response(&mut data).unwrap();
    assert_eq!(data["stale_paths"], json!(["x"]));
    assert_eq!(data["stale_count"], 2);
    assert_eq!(data["issues_truncated"], true);
    assert_eq!(data["issues"], json!([{"path":"a","invalid_utf8_at":0}]));
    assert_eq!(data["omitted_hits"], 99);
    assert_eq!(data["delta"]["remaining"], 1);
    assert_eq!(data["verdict"], "failed");
    assert!(serde_json::to_vec(&data).unwrap().len() <= 65536);
}

fn clean(value: &Value) -> String {
    let mut out = String::new();
    for c in value.as_str().unwrap_or("-").chars() {
        if c.is_control()
            || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn human_paths_cannot_insert_line_breaks_or_change_text_direction() {
    let path = json!("文\u{2028}档\u{202e}.ini\u{2069}");
    assert_eq!(clean(&path), r"文\u{2028}档\u{202e}.ini\u{2069}");
    assert_eq!(path, "文\u{2028}档\u{202e}.ini\u{2069}");
}

fn print_storage_warning(d: &Value, zh: bool) {
    if let Some(err) = d["storage_error"].as_str() {
        println!(
            "! {}  {err}",
            if zh {
                "结果未保存"
            } else {
                "Result was not saved"
            }
        );
        if zh {
            if matches!(
                err,
                "unsafe_state_dir"
                    | "state_in_workspace"
                    | "state_dir_not_private"
                    | "state_dir_unavailable"
            ) {
                println!(
                    "请将 SASH_STATE_DIR 设为工作区外的私有绝对路径，避免 ..、链接和目录联接。"
                );
            }
            if d["kind"] == "run" {
                println!("无法取回完整输出，请勿自动重跑命令。");
            } else if d["kind"] == "replacement_plan" || d["verdict"] == "observed" {
                println!("如需复查，请在编辑前取得已保存的查询 ID。");
            } else {
                println!("请保留原基线 ID。");
            }
        } else if let Some(hint) = d["storage_hint"].as_str() {
            println!("{hint}");
        }
    }
}

fn show_output_matches(d: &Value, zh: bool) {
    let lines = d["kind"] == "output_lines";
    let label = match (lines, zh) {
        (true, true) => "未排除的行或片段",
        (true, false) => "Remaining lines or fragments",
        (false, true) => "保留内容中的匹配数",
        (false, false) => "Matches in retained bytes",
    };
    println!(
        "{} · {} {} · stdin_complete={} · {} {}",
        clean(&d["id"]),
        clean(&d["status"]),
        d["code"],
        d["stdin_complete"],
        label,
        d["total"]
    );
    for pipe in ["stdout", "stderr"] {
        let s = &d["streams"][pipe];
        if s.is_object() {
            println!(
                "{pipe}  {}={}  {}/{} bytes  complete={}",
                match (lines, zh) {
                    (true, true) => "保留",
                    (true, false) => "remaining",
                    (false, true) => "命中",
                    (false, false) => "matches",
                },
                d["counts"][pipe],
                s["retained"],
                s["total"],
                s["complete"]
            );
            if lines {
                println!(
                    "  {}={}",
                    if zh { "排除整行" } else { "excluded" },
                    d["excluded"][pipe]
                );
            }
            show_gap(s, zh);
        }
    }
    if d["complete"] == false {
        println!(
            "! {}",
            if zh {
                "命令或记录不完整，可能还有其他结果。"
            } else {
                "Incomplete run or capture. Further results cannot be ruled out."
            }
        );
    }
    if d["has_more"] == true {
        println!(
            "{} --page {}",
            if zh {
                "下一页请沿用原查询并指定"
            } else {
                "Repeat the same search with"
            },
            d["page"].as_u64().unwrap_or(0) + 1
        );
    }
    for hit in d["hits"].as_array().into_iter().flatten() {
        println!(
            "{} @{} +{}{}{}{}{}  {}",
            clean(&hit["stream"]),
            hit["offset"],
            hit["length"],
            if hit["partial"] == true {
                " [partial]"
            } else {
                ""
            },
            if hit["invalid_utf8"] == true {
                " [invalid UTF-8]"
            } else {
                ""
            },
            if hit["clipped"] == true {
                " [clipped]"
            } else {
                ""
            },
            if hit["lossy"] == true { " [lossy]" } else { "" },
            clean(&hit["text"])
        );
    }
}

fn show_gap(stream: &Value, zh: bool) {
    if stream["missing_ranges"].is_array() {
        println!(
            "! {} {}",
            if zh {
                "未保留字节区间"
            } else {
                "Missing byte ranges"
            },
            stream["missing_ranges"]
        );
    } else if stream["missing_range"].is_array() {
        println!(
            "! {} {}",
            if zh {
                "未保留字节区间"
            } else {
                "Missing byte range"
            },
            stream["missing_range"]
        );
    }
}

fn show_resume(id: &Value, key: &str, offset: u64) {
    println!(
        "  sash output {} --stream {key} --offset {offset}",
        clean(id)
    );
}

// Show navigation for both streams before an untrusted excerpt can fill
// the host response. A preview can be short even if the capture was complete.
fn run_header(d: &Value, zh: bool) {
    println!(
        "{} · {} · {} ms · {} {}",
        clean(&d["status"]),
        d["code"],
        d["elapsed_ms"],
        if zh { "结果" } else { "result" },
        clean(&d["id"])
    );
    print_storage_warning(d, zh);
    if d["stdin_complete"] == false {
        println!(
            "! stdin {}",
            if zh {
                "写入未完成"
            } else {
                "write incomplete"
            }
        );
    }
    if let Some(hint) = d["search_hint"].as_str() {
        println!("  {hint}");
    }
    for key in ["stdout", "stderr"] {
        let stream = &d[key];
        let shown = stream["preview_bytes"].as_u64().unwrap_or(0)
            + stream["tail_preview_bytes"].as_u64().unwrap_or(0);
        println!(
            "{key}  {}/{} bytes  complete={}  preview={shown}",
            stream["retained"], stream["total"], stream["complete"]
        );
        show_gap(stream, zh);
        if let Some(next) = d["resume_offsets"][key].as_u64() {
            show_resume(&d["id"], key, next);
        } else if d["id"].is_null() && stream["retained"].as_u64().is_some_and(|n| n > shown) {
            println!(
                "! {}",
                if zh {
                    "仅显示预览，结果未保存"
                } else {
                    "Preview only, result not saved"
                }
            );
        }
    }
}

fn show_evidence(diag: &Value, zh: bool) {
    for row in ["evidence", "focus_evidence"]
        .into_iter()
        .flat_map(|key| diag[key].as_array().into_iter().flatten())
    {
        println!(
            "  {} {} @{} +{}  {}",
            if zh { "日志原文" } else { "Log" },
            clean(&row["stream"]),
            row["offset"],
            row["length"],
            clean(&row["text"])
        );
    }
}

fn show_invalid_utf8(item: &Value, zh: bool) {
    if let Some(offset) = item["invalid_utf8_at"].as_u64() {
        if zh {
            println!("  无效 UTF-8 序列的字节偏移为 {offset}（从 0 开始）");
        } else {
            println!("  Invalid UTF-8 at byte offset {offset} (zero-based)");
        }
    }
}

fn human(d: &Value, zh: bool) {
    if d["kind"] == "output_matches" || d["kind"] == "output_lines" {
        show_output_matches(d, zh);
        return;
    }
    if d["kind"] == "replacement_plan" {
        if d["complete"] != true {
            println!(
                "{}  {}  {}  {}",
                if zh {
                    "没有生成替换计划"
                } else {
                    "No replacement plan"
                },
                clean(&d["verdict"]),
                clean(&d["path"]),
                clean(&d["reason"])
            );
            print_storage_warning(d, zh);
            return;
        }
        println!(
            "baseline_id={}  {}={}",
            clean(&d["baseline_id"]),
            if zh { "目标文件" } else { "targets" },
            d["files"].as_array().map_or(0, Vec::len)
        );
        println!(
            "{}  {} -> {}  {}={}  {}={}  {}",
            if zh { "只读计划" } else { "Read-only plan" },
            clean(&d["old"]),
            clean(&d["new"]),
            if zh { "替换" } else { "replace" },
            d["planned_replacements"],
            if zh { "保留" } else { "keep" },
            d["protected_occurrences"],
            if zh {
                "未写入文件"
            } else {
                "No files written"
            }
        );
        for file in d["files"].as_array().into_iter().flatten() {
            println!(
                "{}  {}  {}",
                clean(&file["path"]),
                clean(&file["encoding"]),
                file["ranges"].as_array().map_or(0, Vec::len)
            );
        }
        if d["verify_keep_hits"].is_array() {
            if zh {
                println!("复查时沿用原始 ID，重复指定全部 --keep-hit 及本次使用的 --keep-line。");
            } else {
                println!("Reuse the original ID on verify. Repeat all --keep-hit and any --keep-line options from this plan.");
            }
        }
        return;
    }
    if let Some(changes) = d["changes"].as_array() {
        println!(
            "{} {}  {}  complete={}",
            if zh { "变动" } else { "Changes" },
            d["total"],
            d["counts"],
            d["complete"]
        );
        for issue in d["issues"].as_array().into_iter().flatten() {
            println!("! {}  {}", clean(&issue["path"]), clean(&issue["reason"]));
        }
        for change in changes {
            let source = if change["source"].is_string() {
                format!("{} -> ", clean(&change["source"]))
            } else {
                String::new()
            };
            println!(
                "{}  {source}{}",
                clean(&change["xy"]),
                clean(&change["path"])
            );
        }
        if d["changes_truncated"] == true {
            println!(
                "! {}",
                if zh {
                    "变动清单已截短"
                } else {
                    "Change list truncated"
                }
            );
        }
        return;
    }
    if d["kind"] == "run" {
        run_header(d, zh);
    }
    if let Some(diag) = d.get("diagnosis") {
        println!(
            "{} · {} · {} · {}",
            clean(&diag["framework"]),
            clean(&diag["stage"]),
            clean(&diag["outcome"]),
            clean(&diag["summary"])
        );
        show_evidence(diag, zh);
        for failure in diag["failures"].as_array().into_iter().flatten() {
            println!(
                "  {}  {}  {}",
                clean(&failure["name"]),
                clean(&failure["file"]),
                failure["line"]
            );
        }
        for gap in diag["unconfirmed"].as_array().into_iter().flatten() {
            println!("! {}", clean(gap));
        }
        if let Some(tail) = diag.get("tail_evidence") {
            println!(
                "{} · {}",
                if zh {
                    "末尾线索，日志不完整"
                } else {
                    "Tail evidence, incomplete log"
                },
                clean(&tail["summary"])
            );
            show_evidence(tail, zh);
            for failure in tail["failures"].as_array().into_iter().flatten() {
                println!(
                    "  {}  {}  {}",
                    clean(&failure["name"]),
                    clean(&failure["file"]),
                    failure["line"]
                );
            }
        }
        if d["kind"] == "diagnosis" {
            return;
        }
    }
    if d["kind"] == "output" {
        if d["complete"] == false {
            println!(
                "! {}",
                if zh {
                    "本次输出保留不完整"
                } else {
                    "Incomplete stream capture"
                }
            );
        }
        show_gap(d, zh);
        let tail = d["tail_offset"]
            .as_u64()
            .filter(|&tail| d["offset"].as_u64().is_some_and(|offset| offset < tail));
        if let Some(next) = d["next_offset"]
            .as_u64()
            .or(d["next_range"].as_u64())
            .or(tail)
        {
            show_resume(&d["id"], &clean(&d["stream"]), next);
        }
        if d["lossy"] == true {
            println!(
                "! {}",
                if zh {
                    "此页文本有损。用 --raw 将原始字节写入文件或二进制管道。"
                } else {
                    "Lossy text. Send --raw to a file or binary pipe to preserve bytes."
                }
            );
        }
        println!("{}", clean(&d["text"]));
        return;
    }
    if d["kind"] == "run" {
        if let Some(source) = d["stdin_source"].as_object() {
            println!(
                "stdin  {}  stdout  {} bytes  SHA-256 {}",
                clean(&source["id"]),
                source["bytes"],
                clean(&source["sha256"])
            );
        }
        for key in ["stdout", "stderr"] {
            let stream = &d[key];
            if stream["retained"] == 0 || d["previews_omitted"] == true {
                continue;
            }
            println!("{key}");
            for line in stream["preview"].as_str().unwrap_or("").lines() {
                println!("  {}", clean(&json!(line)));
            }
            if let Some(suffix) = stream["tail_preview"].as_str() {
                println!("  … {}", if zh { "末尾预览" } else { "Tail preview" });
                for line in suffix.lines() {
                    println!("  {}", clean(&json!(line)));
                }
            }
        }
        return;
    }
    if let Some(items) = d["items"].as_array() {
        for item in items {
            println!(
                "{}  {}–{}  {}",
                clean(&item["path"]),
                item["start"],
                item["end"],
                clean(&item["sha256"])
            );
            if let Some(s) = item["text"].as_str() {
                for line in s.lines() {
                    println!("{}", clean(&json!(line)));
                }
            }
            if let Some(reason) = item["issue"].as_str() {
                println!("! {reason}");
            }
            show_invalid_utf8(item, zh);
            if let Some(next) = item["next_line"].as_u64() {
                if zh {
                    println!("  下一行 {next}");
                } else {
                    println!("  Next line {next}");
                }
            }
        }
        return;
    }
    if let Some(hint) = d["hint"].as_str() {
        println!(
            "{}",
            if zh && d["hint_code"] == "encoding_rule_requires_new_search" {
                "仅供查阅历史结果。旧编码规则可能漏掉文件，请核对规则后重新查询。"
            } else if zh && d["hint_code"] == "encoding_path_unmatched" {
                "所选文件没有匹配某条编码路径。请核对大小写、路径及文件筛选条件后重新查询。"
            } else if zh && d["hint_code"] == "encoding_scope_ambiguous" {
                "编码规则从根目录匹配。递归使用 **/*.ini=gbk。仅根目录使用 GBK 时，依次指定 **/*.ini=auto 和 *.ini=gbk。按实际后缀和编码重新查询。"
            } else if zh && d["hint_code"] == "byte_glob" {
                "文件和编码模式中的 ? 与方括号字符组按 UTF-8 字节匹配。修改前请用 --path 和 --encoding-path 核对中文等多字节文件名。"
            } else if zh && d["hint_code"] == "literal_dotfile" {
                "当前模式按完整文件名筛选。要匹配后缀，请保留目录范围并在文件名前加 *。例如 **/.env 只选 .env，**/*.env 也选 app.env。"
            } else if zh {
                "--path 使用字面路径。要匹配文件名，请用 --glob 'src/*.rs'。"
            } else {
                hint
            }
        );
    }
    if d["boundary"] == "git_subdirectory" {
        println!(
            "{}",
            if zh {
                "仅检查当前 Git 子目录。若需检查整个工作区，请在已授权的仓库根目录重新查询。"
            } else {
                "Git subdirectory only. For a checkout-wide search, start at the authorized Git root."
            }
        );
    }
    if let Some(commit) = d["query"]["commit"].as_str() {
        println!("{} {commit}", if zh { "固定提交" } else { "Fixed commit" });
    }
    let verdict = clean(&d["verdict"]);
    let label = if zh {
        match verdict.as_str() {
            "observed" => "查询结果",
            "unknown" => "无法确认",
            "passed" => "通过",
            "failed" => "未通过",
            _ => &verdict,
        }
    } else {
        &verdict
    };
    if d["kind"] == "index_only" {
        let scope = if zh {
            "仅核对 Git 暂存条目，未检查工作区文件"
        } else {
            "Git index entries only. Worktree files were not checked."
        };
        println!("{label}  {scope}");
        if let Some(reason) = d["index_entries"]["reason"].as_str() {
            println!("! {reason}");
        }
        return;
    }
    let (total, files, issues, id) = (
        &d["total"],
        &d["files_read"],
        &d["issue_count"],
        clean(&d["id"]),
    );
    let mode = match (zh, d["observation"].as_str()) {
        (true, Some("single_pass")) => "单次扫描",
        (true, Some("rechecked")) => "工作区复查",
        (true, Some("fixed_commit")) => "固定提交",
        (_, Some(value)) => value,
        (true, None) => "旧记录",
        (false, None) => "legacy",
    };
    if zh {
        println!("{label} · {mode} · 命中 {total} 处 · 已读 {files} 个文件 · 缺口 {issues} 项 · 结果 {id}");
    } else {
        println!(
            "{label} · {mode} · {total} matches · {files} files read · {issues} gaps · result {id}"
        );
    }
    if let Some(lines) = d["keep_line_count"].as_u64() {
        if zh {
            println!("请求保留 {lines} 行的旧词，搜索仍统计所有命中");
        } else {
            println!("Requested preservation on {lines} lines. Counts include all matches.");
        }
    }
    if let Some(hits) = d["keep_hit_count"].as_u64() {
        if zh {
            println!("请求按原始位置保留 {hits} 处旧词，搜索仍统计所有命中");
        } else {
            println!("Requested preservation of {hits} original hits. Counts include all matches.");
        }
    }
    let lines_selected = d["replacement"]["keep_line_source"] == "verify";
    if d["replacement"]["keep_hit_source"] == "verify" {
        let original = clean(&d["baseline_id"]);
        if zh {
            let lines = if lines_selected {
                " 和 --keep-line"
            } else {
                ""
            };
            println!("所选位置仅用于本次复查。再次核对时请沿用原始 ID {original} 并重新指定 --keep-hit{lines}。");
        } else {
            let lines = if lines_selected {
                " and --keep-line"
            } else {
                ""
            };
            println!("Selection applies to this check only. Reuse the original ID {original} and repeat --keep-hit{lines} to recheck.");
        }
    } else if lines_selected {
        let original = clean(&d["baseline_id"]);
        if zh {
            println!(
                "所选行仅用于本次复查。再次核对时请沿用原始 ID {original} 并重新指定 --keep-line。"
            );
        } else {
            println!("Lines selected for this check only. Reuse the original ID {original} and repeat --keep-line to recheck.");
        }
    }
    if let Some(base) = d.get("baseline") {
        if base["keep_hit_on_verify"] == true {
            if zh {
                println!("如需单独保留一处旧词，复查时可用 --exact-replacement --keep-hit 路径:原行号:原列号。");
            } else {
                println!("To keep one OLD, verify with --exact-replacement --keep-hit PATH:LINE:COLUMN from the original rows.");
            }
        }
        if base["keep_on_verify"] == true {
            if zh {
                println!("如需保留原行上的全部旧词，复查时可用 --exact-replacement --keep-line 路径:行号。");
            } else {
                println!("To keep all OLD on an original line, verify with --exact-replacement --keep-line PATH:LINE.");
            }
        }
        if let Some(n) = base["planned_replacements"].as_u64() {
            println!(
                "{} {n}",
                if zh {
                    "计划替换"
                } else {
                    "Planned replacements"
                }
            );
        }
        if base["exact_ready"] == false && d["id"].is_string() {
            let reason = clean(&base["reason"]);
            let mut path = clean(&base["path"]);
            if let Some(conflict) = base.get("conflict") {
                path.push_str(&format!(":{}:{}", conflict["line"], conflict["column"]));
            }
            if zh {
                println!("! 编辑前请检查精确替换基线 · {reason} · {path}");
            } else {
                println!(
                    "! Check the exact replacement baseline before editing · {reason} · {path}"
                );
            }
        }
        if let Some(check) = base.get("index_recheck") {
            let label = if zh {
                "搜索期间暂存条目复核"
            } else {
                "Staged entries during search"
            };
            println!(
                "{label} · {} · {}",
                clean(&check["verdict"]),
                clean(&check["reason"])
            );
        }
        if base["index_reason"] == "baseline_index_unavailable" {
            println!("! --same-index · baseline_index_unavailable");
        }
    }
    if let Some(index) = d["index_entries"].as_object() {
        let stage = clean(&index["verdict"]);
        let edits = clean(&d["replacement"]["verdict"]);
        let reason = clean(&index["reason"]);
        if zh {
            println!("暂存条目 {stage} · 字节替换 {edits} · 暂存检查原因 {reason}");
        } else {
            println!("Staged entries {stage} · replacement {edits} · index reason {reason}");
        }
    }
    if let Some(replacement) = d["replacement"].as_object() {
        let verified = &replacement["verified_replacements"];
        let original = replacement
            .get("planned_replacements")
            .unwrap_or(&replacement["original_occurrences"]);
        let checked = &replacement["checked_files"];
        let mismatches = &replacement["mismatch_count"];
        let gaps = &replacement["unavailable_count"];
        if original.is_null() {
            if zh {
                println!("无法确定计划替换数 · 已核对 {checked} 个文件 · 不符 {mismatches} 项 · 基线缺口 {gaps} 项");
            } else {
                println!("Plan unavailable · {checked} files compared · {mismatches} mismatches · {gaps} baseline gaps");
            }
        } else if zh {
            println!("精确替换 · 已核对 {checked} 个文件 · 确认 {verified}/{original} 处 · 不符 {mismatches} 项 · 基线缺口 {gaps} 项");
        } else {
            println!("Exact replacement · {checked} files compared · {verified}/{original} replacements verified · {mismatches} mismatches · {gaps} baseline gaps");
        }
        for key in ["mismatches", "unavailable"] {
            for item in replacement[key].as_array().into_iter().flatten() {
                println!("! {}  {}", clean(&item["path"]), clean(&item["reason"]));
                if let Some(direction) = item["matches_after_eol_conversion"].as_str() {
                    let change = if direction == "crlf_to_lf" {
                        "CRLF -> LF"
                    } else {
                        "LF -> CRLF"
                    };
                    if zh {
                        println!(
                            "  仅转换当前文件的换行（{change}）即可匹配预期字节。未修改文件。"
                        );
                    } else {
                        println!("  Converting line endings ({change}) would match the expected bytes. No file written.");
                    }
                }
            }
        }
    }
    if let Some(summary) = d.get("edit_summary") {
        let changed = &summary["changed_path_count"];
        let protected = &summary["protected_occurrences"];
        let old = &summary["old_count"];
        if zh {
            println!("范围内改动 {changed} 个文件 · 保护 {protected} 处 · 当前旧词 {old} 处");
        } else {
            println!("Changed files in scope {changed} · protected {protected} · current OLD matches {old}");
        }
        for path in summary["changed_paths"].as_array().into_iter().flatten() {
            println!("  {}  {}", if zh { "改动" } else { "changed" }, clean(path));
        }
        if summary["changed_paths_truncated"] == true {
            println!(
                "! {}",
                if zh {
                    "改动路径未列全"
                } else {
                    "Changed path list incomplete"
                }
            );
        }
        for hit in summary["old_locations"].as_array().into_iter().flatten() {
            let pattern = hit
                .get("pattern")
                .map(|i| format!("[{i}]"))
                .unwrap_or_default();
            println!(
                "  {}{pattern}  {}:{}:{}",
                if zh { "旧词" } else { "OLD" },
                clean(&hit["path"]),
                hit["line"],
                hit["column"]
            );
        }
        if summary["old_locations_truncated"] == true {
            println!(
                "! {}",
                if zh {
                    "旧词位置未列全"
                } else {
                    "OLD location list incomplete"
                }
            );
        }
    }
    for check in d["checks"].as_array().into_iter().flatten() {
        let pattern = &check["pattern"];
        let confirmed = &check["confirmed"];
        let condition = clean(&check["expect"]);
        let verdict = clean(&check["verdict"]);
        if zh {
            let target = if condition == "present" {
                "应存在"
            } else {
                "应消失"
            };
            let state = match verdict.as_str() {
                "passed" => "通过",
                "failed" => "未通过",
                _ => "无法确认",
            };
            println!("[{pattern}] {target} · {state} · 已确认 {confirmed} 处");
        } else {
            println!("[{pattern}] {condition} · {verdict} · {confirmed} confirmed");
        }
    }
    for i in d["issues"].as_array().into_iter().flatten() {
        let detail = if i["code"] == "decoded_nul" {
            " (NUL U+0000)"
        } else {
            ""
        };
        println!("! {}  {}{detail}", clean(&i["path"]), clean(&i["reason"]));
        show_invalid_utf8(i, zh);
    }
    if d["issues_truncated"] == true {
        println!(
            "! {}",
            if zh {
                "仅列出前 100 项缺口"
            } else {
                "First 100 gaps shown"
            }
        );
    }
    print_storage_warning(d, zh);
    if let Some(delta) = d["delta"].as_object() {
        let (removed, remaining, added) = (&delta["removed"], &delta["remaining"], &delta["added"]);
        if zh {
            println!("按文件计数 · 消除 {removed} · 残留 {remaining} · 新增 {added}");
        } else {
            println!("Per-file counts · removed {removed} · remaining {remaining} · added {added}");
        }
    }
    for path in d["stale_paths"].as_array().into_iter().flatten() {
        println!(
            "! {}  {}",
            clean(path),
            if zh {
                "文件已变或无法读取，以下为原内容"
            } else {
                "Changed or unreadable. Showing saved text."
            }
        );
    }
    let multi = d["counts"].as_array().is_some_and(|v| v.len() > 1);
    if multi {
        println!(
            "{} {}",
            if zh {
                "各模式命中"
            } else {
                "Counts by pattern"
            },
            d["counts"]
        );
    }
    for h in d["hits"].as_array().into_iter().flatten() {
        if multi {
            print!("[{}] ", h["pattern"]);
        }
        for line in h["before"].as_array().into_iter().flatten() {
            println!("  | {}", clean(line));
        }
        println!(
            "{}:{}:{}  {}",
            clean(&h["path"]),
            h["line"],
            h["column"],
            clean(&h["text"])
        );
        for line in h["after"].as_array().into_iter().flatten() {
            println!("  | {}", clean(line));
        }
        if h["clipped"] == true {
            println!("  …");
        }
    }
    if let Some(n) = d["hit_pattern"].as_u64() {
        let selected = &d["counts"][n as usize];
        let retained = &d["retained"];
        if zh {
            println!("仅保留模式 [{n}] 的位置 · {retained}/{selected}");
        } else {
            println!("Locations for pattern [{n}] only · {retained}/{selected} retained");
        }
    } else if let Some(selected) = d["source_count"].as_u64() {
        let retained = &d["retained"];
        if zh {
            println!("仅保留各规则的旧词位置 · {retained}/{selected}");
        } else {
            println!("Source positions only · {retained}/{selected} retained");
        }
    } else if d["capture_complete"] == false {
        println!(
            "! {} {}/{}",
            if zh { "仅保留" } else { "Retained" },
            d["retained"],
            d["total"]
        );
    }
    if d["has_more"] == true && id != "-" {
        println!("sash show {id} --page {}", d["page"].as_u64().unwrap() + 1);
    } else if d["has_more"] == true {
        println!(
            "! {}",
            if zh {
                "仅显示第一页，请缩小范围"
            } else {
                "First page only. Narrow the scope."
            }
        );
    }
}

fn parse_hint(
    command: Option<&str>,
    args: &[std::ffi::OsString],
    error: &clap::Error,
    zh: bool,
) -> Option<&'static str> {
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    match (command, error.kind()) {
        (Some("cat"), ErrorKind::InvalidSubcommand) => Some(if zh {
            "用 sash read FILE... --ascii-json 读取解码文本，每份文件默认 100 行。请检查 issue 和 next_line。"
        } else {
            "Use sash read FILE... --ascii-json for decoded text (100 lines per file by default). Check issue and next_line."
        }),
        (Some("find"), ErrorKind::UnknownArgument) => {
            // Match the token clap rejected. A different typo can occur in the same review.
            let ContextValue::String(extra) = error.get(ContextKind::InvalidArg)? else {
                return None;
            };
            if extra.starts_with('-')
                || !args.windows(2).any(|pair| {
                    (pair[0] == "--read-paths" || pair[0] == "--read-matches")
                        && pair[1].to_str() == Some(extra.as_str())
                })
            {
                return None;
            }
            Some(if zh {
                "读取开关不接文件名。仅审阅指定文件时，每个文件用 --path FILE，再加 --read-paths。范围含目录时保留原范围，用 --read-matches 读取命中文件。"
            } else {
                "Read flags take no filename. For files only, use --path FILE per file and add --read-paths. For directories, keep the scope and use --read-matches to read files with hits."
            })
        }
        _ => None,
    }
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            if !e.use_stderr() {
                e.exit();
            }
            // A missing separator can put sample values in a parser error.
            let args: Vec<_> = std::env::args_os()
                .skip(1)
                .take_while(|s| s != "--")
                .collect();
            let mut flags = args.iter().peekable();
            loop {
                match flags.peek().and_then(|s| s.to_str()) {
                    Some("--json" | "--ascii-json" | "--lang=zh" | "--lang=en") => {
                        flags.next();
                    }
                    Some("--lang") => {
                        flags.next();
                        if matches!(flags.peek().and_then(|s| s.to_str()), Some("zh" | "en")) {
                            flags.next();
                        }
                    }
                    _ => break,
                }
            }
            let command = flags.next().and_then(|s| s.to_str());
            let format = CliJson::select(
                args.iter().any(|s| {
                    s == "--json"
                        || s == "--compact"
                        || (matches!(command, Some("find" | "show")) && s == "--locations")
                        || s == "--review"
                        || s == "--brief"
                        || s == "--numbered"
                        || s == "--file-table"
                        || s == "--receipt"
                        || (matches!(command, Some("read" | "find"))
                            && (s == "--page-bytes"
                                || s.as_encoded_bytes().starts_with(b"--page-bytes=")))
                        || (command == Some("read") && s == "--changes")
                        || (command == Some("find")
                            && (s == "--changes"
                                || s == "--read-paths"
                                || s == "--read-matches"
                                || s == "--lines"
                                || s.as_encoded_bytes().starts_with(b"--lines=")))
                }),
                args.iter().any(|s| s == "--ascii-json"),
            );
            let zh = args.iter().any(|s| s == "--lang=zh")
                || args.windows(2).any(|a| a[0] == "--lang" && a[1] == "zh");
            if command == Some("doctor")
                && flags
                    .any(|s| s == "--handoff" || s.as_encoded_bytes().starts_with(b"--handoff="))
            {
                return doctor::invalid_sample(format, zh);
            }
            let hint = parse_hint(command, &args, &e, zh);
            if let Some(format) = format {
                let mut data = json!({"schema_version":1,"error":e.to_string()});
                if let Some(hint) = hint {
                    data["hint"] = json!(hint);
                }
                format.print(data, 3);
            } else {
                let _ = e.print();
                if let Some(hint) = hint {
                    eprintln!("{hint}");
                }
            }
            return ExitCode::from(3);
        }
    };
    let zh = cli.lang == Language::Zh;
    let format = CliJson::select(cli.json, cli.ascii_json);
    // Global format flags before the subcommand can bypass clap's local
    // conflicts. Refuse before output() can write any retained bytes.
    if let (Some(format), Action::Output(page)) = (format, &cli.command) {
        if page.is_raw() {
            format.print(
                json!({"schema_version":1,"error":"--raw conflicts with --json and --ascii-json"}),
                3,
            );
            return ExitCode::from(3);
        }
    }
    match cli.command {
        Action::Guide {
            agent,
            local_paths,
            skill,
        } => {
            return guide::print(agent, local_paths, skill, zh, format);
        }
        Action::Mcp { root } => {
            return match mcp::serve(root) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::from(3)
                }
            }
        }
        Action::Doctor { handoff, sample } => {
            return doctor::report(format, zh, handoff.then_some(sample.as_slice()));
        }
        Action::Probe { values } => return doctor::echo_probe(values),
        _ => {}
    }
    let compact = matches!(
        cli.command,
        Action::Find { compact: true, .. }
            | Action::Verify { compact: true, .. }
            | Action::Verify { receipt: true, .. }
    );
    let page_bytes = match &cli.command {
        Action::Read { page_bytes, .. } | Action::Find { page_bytes, .. } => *page_bytes,
        _ => None,
    };
    let locations = matches!(
        cli.command,
        Action::Find {
            locations: true,
            ..
        } | Action::Show {
            locations: true,
            ..
        }
    );
    let structured = matches!(
        cli.command,
        Action::Find { review: true, .. } | Action::Read { changes: true, .. }
    );
    let root = Path::new(".").canonicalize();
    let format = format.or_else(|| (compact || structured || locations).then_some(CliJson::Utf8));
    let result = root
        .map_err(|e| e.to_string())
        .and_then(|root| execute(&root, cli.command, zh));
    if let Some(limit) = page_bytes {
        let (data, exit) = result.unwrap_or_else(|error| (error_json(&error), 3));
        let (wire, code) = format
            .unwrap_or(CliJson::Utf8)
            .page(data, exit, limit.get());
        println!("{wire}");
        return ExitCode::from(code);
    }
    match result {
        Ok((Value::Null, _)) => ExitCode::SUCCESS,
        Ok((mut data, exit)) => {
            if compact {
                reply::compact(&mut data);
            } else if locations {
                reply::locations(&mut data);
            }
            if let Some(format) = format {
                format.print(data, exit);
            } else {
                human(&data, zh);
            }
            ExitCode::from(exit)
        }
        Err(error) => {
            if let Some(format) = format {
                format.print(error_json(&error), 3);
            } else {
                eprintln!(
                    "{}  {}",
                    if zh {
                        "操作失败"
                    } else {
                        "Operation failed"
                    },
                    clean(&json!(error))
                );
                if let Some(hint) = error_hint(&error, zh) {
                    eprintln!("{hint}");
                }
            }
            ExitCode::from(3)
        }
    }
}
