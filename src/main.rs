mod doctor;
mod mcp;
use clap::{Parser, Subcommand, ValueEnum};
use sash_agent::{
    search::Query,
    verify::{self, Expect},
};
use serde_json::{json, Value};
use std::{path::Path, process::ExitCode};

#[derive(Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
enum Language {
    #[default]
    En,
    Zh,
}

#[derive(Parser)]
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
    /// Select the language of human-readable results
    #[arg(long, global = true, value_enum, default_value_t)]
    lang: Language,
}

#[derive(Subcommand)]
enum Action {
    /// Show examples and verdicts in English or Chinese
    Guide,
    /// Serve four read-only tools on standard input and output
    Mcp {
        /// Bind the server to one trusted workspace
        #[arg(long)]
        root: std::path::PathBuf,
    },
    /// Read a range from one or more files in the working tree
    Read {
        #[arg(required = true)]
        paths: Vec<String>,
        #[arg(long, default_value_t = 1)]
        start: usize,
        #[arg(long, default_value_t = 100)]
        lines: usize,
        #[arg(long, default_value = "auto")]
        encoding: String,
    },
    /// Check native argument and stream handling in this environment
    Doctor,
    /// Find literal occurrences and record any gaps in coverage
    Find {
        #[command(flatten)]
        query: Query,
        /// Skip persistence of this result
        #[arg(long)]
        no_store: bool,
    },
    /// Read a frozen result page and check its files for changes
    Show {
        id: String,
        #[arg(long, default_value_t = 1)]
        page: usize,
    },
    /// Repeat a saved query, checking content and membership again
    Verify {
        id: String,
        #[arg(long, value_enum, default_value = "absent")]
        expect: Expect,
        /// Skip persistence of the new observation
        #[arg(long)]
        no_store: bool,
    },
    #[command(hide = true)]
    Probe { values: Vec<String> },
}

fn dispatch(root: &Path, command: Action) -> Result<Value, String> {
    match command {
        Action::Read {
            paths,
            start,
            lines,
            encoding,
        } => batch(root, &paths, start, lines, &encoding),
        Action::Find { query, no_store } => verify::find(root, query, no_store),
        Action::Show { id, page } => verify::show(root, &id, page),
        Action::Verify {
            id,
            expect,
            no_store,
        } => verify::verify(root, &id, expect, no_store),
        _ => unreachable!(),
    }
}

fn batch(
    root: &Path,
    paths: &[String],
    start: usize,
    lines: usize,
    encoding: &str,
) -> Result<Value, String> {
    let batch = sash_agent::read::batch(root, paths, start, lines, encoding)?;
    Ok(
        json!({"schema_version":1,"items":batch.items,"complete":batch.complete,"verdict":"observed"}),
    )
}

fn mcp_query(root: &Path, action: mcp::Action) -> Result<Value, String> {
    let mut data = match action {
        mcp::Action::Find {
            query,
            scope,
            paths,
            encoding,
            context,
            limit,
        } => {
            let scope = serde_json::from_value(json!(scope)).map_err(|_| "invalid_scope")?;
            verify::find(
                root,
                Query {
                    query,
                    scope,
                    paths,
                    encoding,
                    context,
                    limit,
                },
                false,
            )?
        }
        mcp::Action::Show { id, page } => verify::show(root, &id, page)?,
        mcp::Action::Verify { id, expect } => {
            let expect =
                serde_json::from_value(json!(expect)).map_err(|_| "invalid_expectation")?;
            verify::verify(root, &id, expect, false)?
        }
        mcp::Action::Read {
            paths,
            start,
            lines,
            encoding,
        } => batch(root, &paths, start, lines, &encoding)?,
    };
    // The SDK serializes structured content twice. Preserve the verdict and a
    // bounded summary when a page would overflow the transport budget.
    if serde_json::to_vec(&data).map_err(|e| e.to_string())?.len() > 65536 {
        data["display_limited"] = json!(true);
        data["hint"] = json!("Narrow the paths, context or page size and repeat the query.");
        for key in ["query", "delta", "stale_paths"] {
            data.as_object_mut().unwrap().remove(key);
        }
        for key in ["hits", "issues", "items"] {
            if let Some(a) = data[key].as_array_mut() {
                a.truncate(1);
            }
        }
        if serde_json::to_vec(&data).map_err(|e| e.to_string())?.len() > 65536 {
            return Err("response_too_large".into());
        }
    }
    Ok(data)
}

fn clean(value: &Value) -> String {
    let mut out = String::new();
    for c in value.as_str().unwrap_or("-").chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

fn human(d: &Value, zh: bool) {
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
            if let Some(next) = item["next_line"].as_u64() {
                println!("  --start {next}");
            }
        }
        return;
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
    let (total, files, issues, id) = (
        &d["total"],
        &d["files_read"],
        &d["issue_count"],
        clean(&d["id"]),
    );
    if zh {
        println!("{label} · 命中 {total} 处 · 已读 {files} 个文件 · 缺口 {issues} 项 · 结果 {id}");
    } else {
        println!("{label} · {total} matches · {files} files read · {issues} gaps · result {id}");
    }
    for i in d["issues"].as_array().into_iter().flatten() {
        println!("! {}  {}", clean(&i["path"]), clean(&i["reason"]));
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
    if let Some(err) = d["storage_error"].as_str() {
        println!(
            "! {}  {err}",
            if zh {
                "结果未保存"
            } else {
                "Result was not saved"
            }
        );
    }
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
    for h in d["hits"].as_array().into_iter().flatten() {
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
    if d["capture_complete"] == false {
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

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            if !e.use_stderr() {
                e.exit();
            }
            if std::env::args_os().any(|s| s == "--json") {
                println!("{}", json!({"schema_version":1,"error":e.to_string()}));
            } else {
                let _ = e.print();
            }
            return ExitCode::from(3);
        }
    };
    let zh = cli.lang == Language::Zh;
    match cli.command {
        Action::Guide => {
            let text = if zh {
                include_str!("../docs/guide.zh-CN.txt")
            } else {
                include_str!("../docs/guide.txt")
            };
            if cli.json {
                println!("{}", json!({"schema_version":1,"guide":text}));
            } else {
                print!("{text}");
            }
            return ExitCode::SUCCESS;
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
        Action::Doctor => return doctor::report(cli.json, zh),
        Action::Probe { values } => return doctor::echo_probe(values),
        _ => {}
    }
    let result = Path::new(".")
        .canonicalize()
        .map_err(|e| e.to_string())
        .and_then(|root| dispatch(&root, cli.command));
    match result {
        Ok(data) => {
            if cli.json {
                println!("{data}");
            } else {
                human(&data, zh);
            }
            ExitCode::from(verify::exit(&data))
        }
        Err(error) => {
            if cli.json {
                println!("{}", json!({"schema_version":1,"error":error}));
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
            }
            ExitCode::from(3)
        }
    }
}
