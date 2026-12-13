use serde::Serialize;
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

pub fn report(json: bool, zh: bool) -> ExitCode {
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
    let ok = result
        .as_ref()
        .is_ok_and(|r| r.argv && r.stdin && r.stdout && r.exit_code == Some(23));
    let exit = if ok { 0 } else { 2 };
    if json {
        crate::reply::print_cli(
            serde_json::json!({
                "schema_version": 1, "ok":ok, "os":env::consts::OS, "arch":env::consts::ARCH,
                "found_on_path":found, "native_probe":result.as_ref().ok(),
                "error":result.as_ref().err().map(ToString::to_string), "parent_shell":null
            }),
            exit,
        );
    } else {
        let mark = if ok { "OK" } else { "FAIL" };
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
        if !ok {
            eprintln!(
                "{}",
                serde_json::to_string(&result.map_err(|e| e.to_string())).unwrap()
            );
        }
    }
    ExitCode::from(exit)
}
