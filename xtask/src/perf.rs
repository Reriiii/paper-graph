//! Runs offline performance checks for search and graph layout.

use std::{path::Path, process::ExitCode};

pub fn run(workspace_root: &Path) -> ExitCode {
    if super::run_cargo(
        workspace_root,
        &[
            "test",
            "-p",
            "search",
            "-p",
            "graph",
            "--test",
            "perf",
            "--",
            "--ignored",
            "--nocapture",
        ],
    ) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
