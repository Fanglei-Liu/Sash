mod doctor;

use clap::{Parser, Subcommand, ValueEnum};
use std::process::ExitCode;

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
    /// Check native argument and stream handling in this environment
    Doctor,
    #[command(hide = true)]
    Probe { values: Vec<String> },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Action::Doctor => doctor::report(cli.json, cli.lang == Language::Zh),
        Action::Probe { values } => doctor::echo_probe(values),
    }
}
