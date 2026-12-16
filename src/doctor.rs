use crate::reply::CliJson;
use serde::Serialize;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::process::{Command, ExitCode, Stdio};
use std::{env, io};

const SAMPLE: &str = "中文 / café / 🦀";
const ARGS: &[&str] = &[
    "",
    "a b",
    r#"{"a":"b"}"#,
    r"folder with space\",
    "/api/v2",
    SAMPLE,
];

pub fn echo_probe(values: Vec<String>) -> ExitCode {
    let mut input = Vec::new();
    if io::stdin().take(128).read_to_end(&mut input).is_err() {
        return ExitCode::FAILURE;
    }
    if serde_json::to_writer(io::stdout(), &(values, input)).is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::from(23)
}

#[derive(Serialize)]
struct Probe {
    argv: bool,
    stdin: bool,
    stdout: bool,
    exit_code: Option<i32>,
}

fn check() -> io::Result<Probe> {
    let mut child = Command::new(env::current_exe()?)
        .arg("probe")
        .args(ARGS)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let sent = child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(SAMPLE.as_bytes());
    let output = child.wait_with_output()?;
    sent?;
    let (args, input): (Vec<String>, Vec<u8>) = serde_json::from_slice(&output.stdout)?;
    Ok(Probe {
        argv: args == ARGS,
        stdin: input == SAMPLE.as_bytes(),
        stdout: output
            .stdout
            .windows(SAMPLE.len())
            .any(|w| w == SAMPLE.as_bytes()),
        exit_code: output.status.code(),
    })
}

pub const HANDOFF_HELP: &str = r#"PowerShell sample (copy exactly, never include private data)
  sash doctor --json --handoff -- a '' b '{"x":"a b"}' c '中文' d 'path with space\'
Checks this invocation only. The caller's identity and future commands remain unverified."#;

#[derive(Serialize)]
struct Handoff {
    empty: bool,
    json: bool,
    unicode: bool,
    trailing_backslash: bool,
}

impl Handoff {
    fn intact(&self) -> bool {
        self.empty && self.json && self.unicode && self.trailing_backslash
    }
}

fn inspect(values: &[OsString]) -> Option<Handoff> {
    // A lost empty value or a split argument must not shift later checks.
    // The final backslash can absorb a following argument in older shells.
    let markers: Vec<_> = values
        .iter()
        .enumerate()
        .filter_map(|(i, value)| {
            let s = value.to_str()?;
            matches!(s, "a" | "b" | "c" | "d").then_some((i, s))
        })
        .collect();
    let &[(0, "a"), (b, "b"), (c, "c"), (d, "d")] = markers.as_slice() else {
        return None;
    };
    let exact =
        |args: &[OsString], expected: &str| matches!(args, [arg] if arg.to_str() == Some(expected));
    Some(Handoff {
        empty: exact(&values[1..b], ""),
        json: exact(&values[b + 1..c], r#"{"x":"a b"}"#),
        unicode: exact(&values[c + 1..d], "中文"),
        trailing_backslash: exact(&values[d + 1..], r"path with space\"),
    })
}

pub fn invalid_sample(format: Option<CliJson>, zh: bool) -> ExitCode {
    let hint = if zh {
        "请从 sash doctor --help 原样复制固定示例，勿传入私人数据。"
    } else {
        "Copy the fixed sample from sash doctor --help exactly. Never include private data."
    };
    if let Some(format) = format {
        format.print(
            serde_json::json!({"schema_version":1,"ok":false,"error":"invalid_handoff_sample",
                    "hint":hint,"native_probe":null,"parent_shell":null}),
            3,
        );
    } else {
        eprintln!("{hint}");
    }
    ExitCode::from(3)
}

pub fn report(format: Option<CliJson>, zh: bool, sample: Option<&[OsString]>) -> ExitCode {
    let handoff = sample.and_then(inspect);
    if sample.is_some() && handoff.is_none() {
        return invalid_sample(format, zh);
    }
    let tools = if cfg!(windows) {
        [
            "git.exe",
            "rg.exe",
            "pwsh.exe",
            "powershell.exe",
            "bash.exe",
        ]
    } else {
        ["git", "rg", "pwsh", "sh", "bash"]
    };
    let path = env::var_os("PATH").unwrap_or_default();
    let found = tools
        .into_iter()
        .filter(|tool| {
            env::split_paths(&path).any(|dir| dir.is_absolute() && dir.join(tool).is_file())
        })
        .collect::<Vec<_>>();
    let result = check();
    let native_ok = result
        .as_ref()
        .is_ok_and(|r| r.argv && r.stdin && r.stdout && r.exit_code == Some(23));
    let ok = native_ok && handoff.as_ref().is_none_or(Handoff::intact);
    let exit = if ok { 0 } else { 2 };
    let hint = match (zh, native_ok, ok) {
        (true, false, _) => "原生子进程自检失败。先检查 native_probe。",
        (false, false, _) => "Inspect the failed native_probe before using Sash to run commands.",
        (true, _, true) => "只有本次固定示例通过，其他程序的参数解析方式可能不同。",
        (false, _, true) => "Only this fixed sample passed. Other programs may parse arguments differently.",
        (true, _, false) if cfg!(windows) && handoff.as_ref().is_some_and(|h| !h.json) =>
            "请核对示例写法。JSON 参数已变化。含双引号的改名可用 find --terms-stdin 传入可信的带 BOM 的 UTF-8 JSON 词对。核对实际词对和位置。写入须另行批准。运行程序前核准整个命令与 --args-stdin 输入或 --args-file 文件。",
        (false, _, false) if cfg!(windows) && handoff.as_ref().is_some_and(|h| !h.json) =>
            "Check the sample spelling. The JSON argument changed. For quoted renames pipe a trusted UTF-8 BOM JSON pair to find --terms-stdin. Check both terms and locations. Approve writes separately. For sash run, review the command and --args-stdin input or --args-file contents.",
        (true, _, false) => "请核对固定示例的写法。复杂参数可用经审查的 UTF-8 JSON 数组文件和 sash run --args-file。执行前确认整个命令和文件内容。",
        (false, _, false) => "Check the sample spelling. For fragile values use sash run --args-file with a trusted UTF-8 JSON array. Review the entire command and file before execution.",
    };
    if let Some(format) = format {
        let mut data = serde_json::json!({
            "schema_version": 1, "ok":ok, "os":env::consts::OS, "arch":env::consts::ARCH,
            "found_on_path":found, "native_probe":result.as_ref().ok(),
            "error":result.as_ref().err().map(ToString::to_string), "parent_shell":null
        });
        if let Some(check) = handoff {
            data["handoff"] = serde_json::json!(check);
            data["handoff"]["ok"] = serde_json::json!(check.intact());
            data["hint"] = serde_json::json!(hint);
        }
        format.print(data, exit);
    } else {
        let mark = if native_ok { "OK" } else { "FAIL" };
        println!(
            "Sash {} · {} {}",
            env!("CARGO_PKG_VERSION"),
            env::consts::OS,
            env::consts::ARCH
        );
        if zh {
            println!("原生子进程参数、管道和退出码    {mark}\nPATH 中发现    {}\n父级 Shell 未验证，未执行 PATH 中的外部程序。",found.join(", "));
        } else {
            println!("Native child arguments, pipes and status    {mark}\nFound on PATH    {}\nParent shell unverified. External tools were not run.",found.join(", "));
        }
        if let Some(h) = handoff {
            let labels = if zh {
                ["本次传参", "空串", "JSON", "中文", "尾部反斜杠"]
            } else {
                [
                    "This invocation",
                    "empty",
                    "JSON",
                    "Unicode",
                    "trailing backslash",
                ]
            };
            let [title, empty, json, unicode, slash] = labels;
            println!(
                "{title}    {empty}={}  {json}={}  {unicode}={}  {slash}={}\n{hint}",
                h.empty, h.json, h.unicode, h.trailing_backslash
            );
        }
        if !native_ok {
            eprintln!(
                "{}",
                serde_json::to_string(&result.map_err(|e| e.to_string())).unwrap()
            );
        }
    }
    ExitCode::from(exit)
}
