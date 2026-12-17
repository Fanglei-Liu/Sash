use super::{AgentGuide, CliJson};
use serde_json::json;
use std::process::ExitCode;

fn excerpt(agent: Option<AgentGuide>, zh: bool) -> &'static str {
    match (agent, zh) {
        (None, true) => include_str!("../docs/guide.zh-CN.txt"),
        (None, false) => include_str!("../docs/guide.txt"),
        (Some(AgentGuide::Cli), false) => include_str!("../docs/agent-cli.txt"),
        (Some(AgentGuide::Cli), true) => include_str!("../docs/agent-cli.zh-CN.txt"),
        (Some(AgentGuide::Mcp), false) => include_str!("../docs/agent-mcp.txt"),
        (Some(AgentGuide::Mcp), true) => include_str!("../docs/agent-mcp.zh-CN.txt"),
        (Some(AgentGuide::Edits), false) => include_str!("../docs/edits.en.md"),
        (Some(AgentGuide::Edits), true) => include_str!("../docs/edits.zh-CN.md"),
        (Some(AgentGuide::Writer), false) => include_str!("../docs/writer.en.md"),
        (Some(AgentGuide::Writer), true) => include_str!("../docs/writer.zh-CN.md"),
        (Some(AgentGuide::Rename), false) => include_str!("../docs/rename.en.md"),
        (Some(AgentGuide::Rename), true) => include_str!("../docs/rename.zh-CN.md"),
    }
}

// The portable guide never looks up a path. The private preview only inspects
// names in the installation. It cannot establish that the two builds match.
#[cfg(windows)]
fn installed_pair() -> Option<(String, String)> {
    use std::os::windows::fs::MetadataExt;
    use std::path::{Component, Path, Prefix};
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, FILE_ATTRIBUTE_REPARSE_POINT};

    let exe = std::env::current_exe().ok()?;
    let name = exe.to_str()?;
    let cli = Path::new(name.strip_prefix(r"\\?\").unwrap_or(name));
    if !cli.is_absolute() || !cli.file_name()?.to_str()?.eq_ignore_ascii_case("sash.exe") {
        return None;
    }
    let Component::Prefix(prefix) = cli.components().next()? else {
        return None;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return None;
    };
    const DRIVE_FIXED: u32 = 3;
    let drive = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: drive contains the complete NUL-terminated drive root.
    if unsafe { GetDriveTypeW(drive.as_ptr()) } != DRIVE_FIXED {
        return None;
    }

    // Refuse ambiguous components and Markdown delimiters rather than
    // changing a path to make it printable. Never follow a directory link.
    let mut path = std::path::PathBuf::new();
    let parent = cli.parent()?;
    for part in parent.components() {
        path.push(part);
        if let Component::Normal(s) = part {
            let s = s.to_str()?;
            if s.ends_with([' ', '.'])
                || !s
                    .chars()
                    .all(|c| c.is_alphanumeric() || " ._-()+#!{}@~[]".contains(c))
            {
                return None;
            }
            let meta = path.symlink_metadata().ok()?;
            if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return None;
            }
        }
    }
    if path.as_os_str() != parent.as_os_str() {
        return None;
    }
    let writer = path.join("sash-edit.exe");
    for file in [cli, writer.as_path()] {
        let meta = file.symlink_metadata().ok()?;
        if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return None;
        }
    }
    Some((cli.to_str()?.into(), writer.to_str()?.into()))
}

fn render(
    agent: Option<AgentGuide>,
    local: bool,
    zh: bool,
) -> Result<std::borrow::Cow<'static, str>, &'static str> {
    let text = excerpt(agent, zh);
    if !local {
        return Ok(text.into());
    }
    if !matches!(agent, Some(AgentGuide::Writer | AgentGuide::Rename)) {
        return Err("local_paths_require_writer_or_rename");
    }
    #[cfg(not(windows))]
    {
        Err("local_paths_require_windows")
    }

    #[cfg(windows)]
    {
        let (cli, writer) = installed_pair().ok_or("local_guide_paths_unavailable")?;
        let note = if zh {
            "仅供本机使用。确认两份程序来自同一已核验的发行包，再用以下绝对路径。首次审阅须同时传入旧词和 `--also NEW`，即使新词尚未出现。"
        } else {
            "For this machine only. Verify both programs came from the same trusted archive before using these paths. Review with OLD and `--also NEW` even if NEW is absent."
        };
        Ok(format!("{note}\n\n- `{cli}`\n- `{writer}`\n\n{text}").into())
    }
}

pub(crate) fn print(
    agent: Option<AgentGuide>,
    local: bool,
    zh: bool,
    format: Option<CliJson>,
) -> ExitCode {
    match render(agent, local, zh) {
        Ok(text) => {
            if let Some(fmt) = format {
                fmt.print(json!({"schema_version":1,"guide":text}), 0);
            } else {
                print!("{text}");
            }
            ExitCode::SUCCESS
        }
        Err(reason) => {
            let hint = if zh {
                "仅适用于 Windows 本地固定盘普通目录内配套的 sash.exe 和 sash-edit.exe。指定 --agent writer 或 rename，或移除 --local-paths 查看通用指引。"
            } else {
                "Use --agent writer or rename with sash.exe and sash-edit.exe together on a fixed Windows drive. Omit --local-paths for the portable guide."
            };
            if let Some(fmt) = format {
                fmt.print(json!({"schema_version":1,"error":reason,"hint":hint}), 3);
            } else {
                eprintln!("{reason}  {hint}");
            }
            ExitCode::from(3)
        }
    }
}
