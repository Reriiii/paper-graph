//! Development automation for the paper-graph workspace.

mod fixtures;
mod package;
mod perf;

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::{self, ExitCode};

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Check,
    Package(OsString),
    Fixtures { encrypted_sample: bool },
    Perf,
    Usage,
}

fn parse_args(mut args: impl Iterator<Item = OsString>) -> Command {
    match args.next() {
        Some(subcommand) if subcommand == "check" && args.next().is_none() => Command::Check,
        Some(subcommand) if subcommand == "package" => match (args.next(), args.next()) {
            (Some(dir), None) if !dir.is_empty() => Command::Package(dir),
            _ => Command::Usage,
        },
        Some(subcommand) if subcommand == "perf" && args.next().is_none() => Command::Perf,
        Some(subcommand) if subcommand == "fixtures" => match args.next() {
            None => Command::Fixtures {
                encrypted_sample: false,
            },
            Some(flag) if flag == "--encrypted-sample" && args.next().is_none() => {
                Command::Fixtures {
                    encrypted_sample: true,
                }
            }
            _ => Command::Usage,
        },
        _ => Command::Usage,
    }
}

fn main() -> ExitCode {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    match parse_args(env::args_os().skip(1)) {
        Command::Check => check(&workspace_root),
        Command::Package(dir) => package::run(&workspace_root, Path::new(&dir)),
        Command::Perf => perf::run(&workspace_root),
        Command::Fixtures { encrypted_sample } => {
            match fixtures::generate(&workspace_root, encrypted_sample) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("could not generate PDF fixtures: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Usage => {
            eprintln!(
                "Usage: cargo xtask check\n       cargo xtask package <new-folder>\n       cargo xtask fixtures [--encrypted-sample]\n       cargo xtask perf"
            );
            ExitCode::from(2)
        }
    }
}

fn check(workspace_root: &Path) -> ExitCode {
    // Extraction tests read the git-ignored generated PDFs; regenerate them (deterministic).
    println!("==> cargo xtask fixtures");
    if let Err(error) = fixtures::generate(workspace_root, false) {
        eprintln!("check could not generate PDF fixtures ({error})");
        return ExitCode::FAILURE;
    }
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
        // Concurrent page renders in separate test runtimes can stall the SSR suite.
        &[
            "test",
            "-p",
            "paper-graph",
            "--features",
            "ssr",
            "--",
            "--test-threads=1",
        ],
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

    if !steps.iter().all(|args| run_cargo(workspace_root, args)) {
        return ExitCode::FAILURE;
    }

    println!("All workspace checks passed.");
    ExitCode::SUCCESS
}

fn run_cargo(workspace_root: &Path, args: &[&str]) -> bool {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let step = args.join(" ");
    println!("==> cargo {step}");
    match process::Command::new(cargo)
        .current_dir(workspace_root)
        .args(args)
        .status()
    {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("cargo {step} failed ({status})");
            false
        }
        Err(error) => {
            eprintln!("could not run cargo {step} ({error})");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_check_subcommand() {
        assert_eq!(parse_args(std::iter::once("check".into())), Command::Check);
    }

    #[test]
    fn parses_perf_subcommand() {
        assert_eq!(parse_args(std::iter::once("perf".into())), Command::Perf);
    }

    #[test]
    fn parses_fixtures_subcommand_and_encrypted_sample_flag() {
        for (args, encrypted_sample) in [
            (&["fixtures"][..], false),
            (&["fixtures", "--encrypted-sample"][..], true),
        ] {
            assert_eq!(
                parse_args(args.iter().copied().map(OsString::from)),
                Command::Fixtures { encrypted_sample }
            );
        }
    }

    #[test]
    fn prints_usage_for_missing_help_unknown_or_extra_arguments() {
        let cases: &[&[&str]] = &[
            &[],
            &["--help"],
            &["unknown"],
            &["check", "--extra"],
            &["perf", "--extra"],
            &["package"],
            &["package", "one", "two"],
            &["fixtures", "--extra"],
            &["fixtures", "--encrypted-sample", "--extra"],
        ];
        for &args in cases {
            let command = parse_args(args.iter().copied().map(OsString::from));
            assert_eq!(command, Command::Usage, "arguments {args:?}");
        }
    }
}
