//! Development automation for the paper-graph workspace.

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::{self, ExitCode};

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Check,
    Usage,
}

fn parse_args(mut args: impl Iterator<Item = OsString>) -> Command {
    match args.next() {
        Some(subcommand) if subcommand == "check" && args.next().is_none() => Command::Check,
        _ => Command::Usage,
    }
}

fn main() -> ExitCode {
    match parse_args(env::args_os().skip(1)) {
        Command::Check => check(),
        Command::Usage => {
            eprintln!("Usage: cargo xtask check");
            ExitCode::from(2)
        }
    }
}

fn check() -> ExitCode {
    let Some(workspace_root) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() else {
        eprintln!("could not determine the workspace root");
        return ExitCode::FAILURE;
    };
    let cargo = match env::var_os("CARGO") {
        Some(cargo) => cargo,
        None => OsString::from("cargo"),
    };
    let steps: &[&[&str]] = &[
        &["fmt", "--all", "--", "--check"],
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
        &["test", "--workspace"],
        // The web crate's server code sits behind its `ssr` feature and its client code behind
        // `hydrate`. The two are mutually exclusive, so `--workspace` with default features
        // compiles neither: check each one explicitly.
        &[
            "clippy",
            "-p",
            "paper-graph",
            "--features",
            "ssr",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
        &["test", "-p", "paper-graph", "--features", "ssr"],
        &[
            "clippy",
            "-p",
            "paper-graph",
            "--lib",
            "--target",
            "wasm32-unknown-unknown",
            "--features",
            "hydrate",
            "--",
            "-D",
            "warnings",
        ],
    ];

    for &args in steps {
        let step = args.join(" ");
        println!("==> cargo {step}");
        match process::Command::new(&cargo)
            .current_dir(workspace_root)
            .args(args)
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => {
                eprintln!("check failed at cargo {step} ({status})");
                return ExitCode::FAILURE;
            }
            Err(error) => {
                eprintln!("check could not run cargo {step} ({error})");
                return ExitCode::FAILURE;
            }
        }
    }

    println!("All workspace checks passed.");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_check_subcommand() {
        assert_eq!(parse_args(std::iter::once("check".into())), Command::Check);
    }

    #[test]
    fn prints_usage_for_missing_help_unknown_or_extra_arguments() {
        let cases: &[&[&str]] = &[&[], &["--help"], &["unknown"], &["check", "--extra"]];
        for &args in cases {
            let command = parse_args(args.iter().copied().map(OsString::from));
            assert_eq!(command, Command::Usage, "arguments {args:?}");
        }
    }
}
