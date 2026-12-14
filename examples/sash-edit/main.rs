//! Independent Windows writer for one reviewed Sash selection.
//! This executable has write access. The CLI and MCP server do not invoke it.
#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("This example requires Windows.");
    std::process::ExitCode::FAILURE
}

#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    windows::run_command()
}
