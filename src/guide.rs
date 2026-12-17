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

// The portable guide never looks up a path. A private preview starts from
// the running CLI, never PATH or a project file.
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

// Only the package build pins a writer. The CLI must already be trusted.
// Check the opened file itself, refuse concurrent writes during the read,
// and reject unrelated large files before hashing.
#[cfg(windows)]
fn check_writer(writer: &str, pin: &str) -> Option<()> {
    use sha2::{Digest, Sha256};
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
    };

    let (size, expected) = pin.split_once(':')?;
    let size = size.parse::<u64>().ok()?;
    let mut file = std::fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(writer)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || size == 0
        || meta.len() != size
    {
        return None;
    }
    let mut hash = Sha256::new();
    let read = std::io::copy(&mut file, &mut hash).ok()?;
    (read == size && format!("{:x}", hash.finalize()) == expected).then_some(())
}

#[cfg(all(test, windows))]
#[test]
fn only_exact_paired_bytes_pass() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sash-edit.exe");
    let name = path.to_str().unwrap();
    let pin = "3:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert!(check_writer(name, pin).is_none());
    std::fs::write(&path, b"abc").unwrap();
    assert!(check_writer(name, pin).is_some());
    for bad in ["", "3:", "abc", &pin.replace("3:", "4:")] {
        assert!(check_writer(name, bad).is_none());
    }
    for bytes in ["abb", "abc!", "ab", ""] {
        std::fs::write(&path, bytes).unwrap();
        assert!(check_writer(name, pin).is_none());
    }
}

fn render(
    agent: Option<AgentGuide>,
    local: bool,
    skill: bool,
    zh: bool,
) -> Result<std::borrow::Cow<'static, str>, &'static str> {
    if skill && !(local && matches!(agent, Some(AgentGuide::Writer))) {
        return Err("skill_requires_local_writer");
    }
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
        let note = match (option_env!("SASH_PACKAGE_WRITER"), zh) {
            (Some(pin), _) => {
                check_writer(&writer, pin).ok_or("local_writer_check_failed")?;
                let version = env!("CARGO_PKG_VERSION");
                if zh {
                    format!("仅供本机使用。预览时，编辑器的 SHA-256 与 Sash {version} 内置值一致。若安装已核验且未变，直接用以下路径，无需另查版本。")
                } else {
                    format!("Private preview. The writer's SHA-256 matched the value built into Sash {version}. For a trusted, unchanged installation use these paths without extra version calls.")
                }
            }
            (None, _) if skill => return Err("skill_requires_package"),
            (None, true) => "仅供本机使用。确认两份程序来自同一已核验的发行包，再用以下绝对路径。".into(),
            (None, false) => "For this machine only. Verify both programs came from the same trusted archive before using these paths.".into(),
        };
        let review = if zh {
            "首次审阅须同时传入旧词和 `--also NEW`，即使新词尚未出现。"
        } else {
            " Review with OLD and `--also NEW` even if NEW is absent."
        };
        // Never interpolate a machine-specific value into YAML. The skill is
        // an export of this preview, not a permanent check of the installation.
        let header = match (skill, zh) {
            (false, _) => "",
            (true, true) => concat!(include_str!("../docs/writer-skill.zh-CN.txt"), "\n"),
            (true, false) => concat!(include_str!("../docs/writer-skill.en.txt"), "\n"),
        };
        Ok(format!("{header}{note}{review}\n\n- `{cli}`\n- `{writer}`\n\n{text}").into())
    }
}

pub(crate) fn print(
    agent: Option<AgentGuide>,
    local: bool,
    skill: bool,
    zh: bool,
    format: Option<CliJson>,
) -> ExitCode {
    match render(agent, local, skill, zh) {
        Ok(text) => {
            if let Some(fmt) = format {
                fmt.print(json!({"schema_version":1,"guide":text}), 0);
            } else {
                print!("{text}");
            }
            ExitCode::SUCCESS
        }
        Err(reason) => {
            let hint = match (reason, zh) {
                ("skill_requires_local_writer", true) => "请指定 --agent writer --local-paths，或移除 --skill。",
                ("skill_requires_local_writer", false) => "Use --agent writer --local-paths or omit --skill.",
                ("skill_requires_package", true) => "请用已核验的完整 Windows 发行包生成技能。",
                ("skill_requires_package", false) => "Export the skill from a complete, verified Windows package.",
                ("local_writer_check_failed", true) => "无法核对配套编辑器。停止使用该编辑器，将已核验的完整发行包解压到新目录。",
                ("local_writer_check_failed", false) => "Could not verify the paired writer. Do not run it. Extract the complete verified archive into a new directory.",
                (_, true) if skill => "请将完整发行包放到 Windows 固定盘的普通目录。运行 sash guide --agent writer 可查看通用指引。",
                (_, false) if skill => "Use the complete package in a regular folder on a fixed Windows drive. For portable instructions run sash guide --agent writer.",
                (_, true) => "仅适用于 Windows 本地固定盘普通目录内配套的 sash.exe 和 sash-edit.exe。指定 --agent writer 或 rename，或移除 --local-paths 查看通用指引。",
                (_, false) => "Use --agent writer or rename with sash.exe and sash-edit.exe together on a fixed Windows drive. Omit --local-paths for the portable guide.",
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
