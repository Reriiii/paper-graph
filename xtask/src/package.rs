//! Keep the distribution independent of the developer's workspace.
use std::{fs, io, path::Path, process::ExitCode};

const FILES: &[(&str, &str)] = &[
    ("target/release/paper-graph.exe", "paper-graph.exe"),
    (
        "target/onnxruntime-win-x64-1.27.0/lib/onnxruntime.dll",
        "onnxruntime.dll",
    ),
    (
        "target/onnxruntime-win-x64-1.27.0/lib/onnxruntime_providers_shared.dll",
        "onnxruntime_providers_shared.dll",
    ),
    (
        "target/site/pkg/paper-graph.css",
        "site/pkg/paper-graph.css",
    ),
    ("target/site/pkg/paper-graph.js", "site/pkg/paper-graph.js"),
    (
        "target/site/pkg/paper-graph.wasm",
        "site/pkg/paper-graph.wasm",
    ),
    (
        "target/onnxruntime-win-x64-1.27.0/LICENSE",
        "ONNX-LICENSE.txt",
    ),
    (
        "target/onnxruntime-win-x64-1.27.0/ThirdPartyNotices.txt",
        "ONNX-ThirdPartyNotices.txt",
    ),
    ("docs/portable.txt", "START HERE.txt"),
    ("LICENSE", "LICENSE"),
];

pub fn run(root: &Path, dest: &Path) -> ExitCode {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        eprintln!("Packaging requires Windows x64.");
        return ExitCode::FAILURE;
    }
    if dest.exists() {
        eprintln!(
            "Choose a new destination. {} already exists.",
            dest.display()
        );
        return ExitCode::FAILURE;
    }
    if !super::run_cargo(root, &["leptos", "build", "--release"]) {
        return ExitCode::FAILURE;
    }
    match stage(root, dest) {
        Ok(()) => {
            println!(
                "Start {} from the package folder.",
                dest.join("paper-graph.exe").display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Could not package {}: {error}", dest.display());
            ExitCode::FAILURE
        }
    }
}

fn stage(root: &Path, dest: &Path) -> io::Result<()> {
    for &(source, _) in FILES {
        let path = root.join(source);
        if !path.is_file() || path.metadata()?.len() == 0 {
            return Err(io::Error::other(format!(
                "missing or empty build input {source}"
            )));
        }
    }
    fs::create_dir(dest)?;
    fs::create_dir_all(dest.join("site/pkg"))?;
    for &(from, to) in FILES {
        fs::copy(root.join(from), dest.join(to))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_requires_complete_build_and_never_copies_private_neighbors() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("pg-package-{}", std::process::id()));
        fs::create_dir(&root)?;
        let dest = root.join("new folder");
        assert!(stage(&root, &dest).is_err());
        assert!(!dest.exists());
        for &(from, _) in FILES {
            let path = root.join(from);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, from)?;
        }
        fs::write(root.join("target/site/pkg/.env"), "private")?;
        fs::write(root.join("target/release/paper-graph.db"), "private")?;
        stage(&root, &dest)?;
        for &(from, to) in FILES {
            assert_eq!(fs::read_to_string(dest.join(to))?, from);
        }
        assert!(!dest.join("site/pkg/.env").exists());
        assert!(!dest.join("paper-graph.db").exists());
        assert_eq!(
            stage(&root, &dest).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        fs::remove_dir_all(root)
    }
}
