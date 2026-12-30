//! Tasks for this repository, run as `cargo xtask <command>`.

use std::process::ExitCode;

mod assets;

type Command = fn(&[String]) -> anyhow::Result<()>;

const COMMANDS: &[(&str, &str, Command)] = &[
    ("assets", "Check that every font, icon and picture is credited in ATTRIBUTION.toml; --write renews ATTRIBUTION.md", assets::run),
    ("models", "Fetch the text-recognition models into assets/models/, or a given folder, checked by SHA-256", assets::models),
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((_, _, command)) = COMMANDS.iter().find(|(name, _, _)| args.first().is_some_and(|a| a == name)) else {
        eprintln!("Usage: cargo xtask <command>\n");
        for (name, about, _) in COMMANDS {
            eprintln!("  {name:<8} {about}");
        }
        return ExitCode::FAILURE;
    };
    match command(&args[1..]) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error:#}");
            ExitCode::FAILURE
        }
    }
}
