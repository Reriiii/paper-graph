//! This test executable doubles as an isolated PDF worker.
#![forbid(unsafe_code)]
#![expect(
    clippy::unwrap_used,
    reason = "the harness-free test worker fails by exiting"
)]

use extract::{
    pdf::{ExtractError, Limits},
    subprocess::{ChildCommand, extract_isolated, extract_with_scan_recovery, run_extract_child},
};
use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    path::Path,
    process::{self, ExitCode},
    time::{Duration, Instant},
};

fn child(mode: &str, path: &Path) -> ExitCode {
    match mode {
        "ok" => return run_extract_child(path, &Limits::default(), &mut io::stdout().lock()),
        "sparse" => print!(
            r#"{{"Ok":{{"page_count":2,"pages":[{{"number":1,"blocks":[{{"kind":"Body","text":"The original report includes textual evidence on its first page."}}]}},{{"number":2,"blocks":[]}}],"reference_start":null}}}}"#
        ),
        "sleep" => {
            let lock = File::create(path).unwrap();
            lock.lock().unwrap();
            std::thread::sleep(Duration::from_secs(60));
        }
        "abort" => process::abort(),
        "flood" => {
            // The prefix alone would decode successfully. Excess whitespace must fail.
            print!(r#"{{"Err":"Encrypted"}}"#);
            let _ = io::stdout().write_all(&vec![b' '; 2 * 1024 * 1024]);
            std::thread::sleep(Duration::from_secs(60));
        }
        "garbage" => print!("invalid"),
        "empty" => (),
        "stderr" => {
            io::stderr().write_all(&vec![b'x'; 256 * 1024]).unwrap();
            print!(r#"{{"Err":"Encrypted"}}"#);
        }
        "env" => {
            let visible = env::var_os("OPENAI_API_KEY").is_some()
                || env::var_os("OPENALEX_API_KEY").is_some();
            let marker = if visible {
                ExtractError::Io
            } else {
                ExtractError::NoText
            };
            serde_json::to_writer(io::stdout(), &Result::<(), _>::Err(marker)).unwrap();
        }
        _ => return ExitCode::FAILURE,
    }
    ExitCode::SUCCESS
}

fn command(mode: &str) -> ChildCommand {
    ChildCommand {
        program: env::current_exe().unwrap(),
        leading_args: vec!["--child".into(), mode.into()],
    }
}

async fn run(mode: &str, path: &Path) -> Result<usize, ExtractError> {
    let mut limits = Limits::default();
    if mode == "flood" {
        limits.max_text_bytes = 1;
    }
    let timeout = Duration::from_secs(if mode == "sleep" { 1 } else { 10 });
    extract_isolated(command(mode), path, &limits, timeout)
        .await
        .map(|doc| doc.pages.len())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("--child") => {
            return child(
                args.next().unwrap().to_str().unwrap(),
                Path::new(&args.next().unwrap()),
            );
        }
        Some("--env-parent") => {
            assert_eq!(env::var("OPENAI_API_KEY").unwrap(), "test-not-a-secret");
            assert_eq!(
                run("env", Path::new("unused")).await,
                Err(ExtractError::NoText)
            );
            return ExitCode::SUCCESS;
        }
        _ => (),
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf");
    let valid = root.join("generated/valid-3pages.pdf");
    let mut success = true;
    let mut check = |case: &str, passed: bool| {
        println!("{case}: {}", if passed { "PASS" } else { "FAIL" });
        success &= passed;
    };
    check("valid", run("ok", &valid).await == Ok(3));
    let fallback = extract_with_scan_recovery(
        command("sparse"),
        Some(command("empty")),
        &valid,
        &Limits::default(),
        Duration::from_secs(10),
    )
    .await;
    check(
        "failed scan retains native text",
        fallback.is_ok_and(|doc| {
            doc.pages.len() == 2
                && doc.pages.first().is_some_and(|page| {
                    page.blocks
                        .first()
                        .is_some_and(|block| block.text.contains("original report"))
                })
        }),
    );
    check(
        "encrypted",
        run("ok", &root.join("encrypted.pdf")).await == Err(ExtractError::Encrypted),
    );
    let marker = env::current_exe().unwrap().with_extension("sleep-lock");
    let start = Instant::now();
    let result = run("sleep", &marker).await;
    // The OS releases this lock when the sleeping worker is gone.
    let released = File::options()
        .write(true)
        .open(&marker)
        .is_ok_and(|f| f.try_lock().is_ok());
    let _ = fs::remove_file(marker);
    check(
        "sleep",
        result == Err(ExtractError::Timeout { secs: 1 })
            && start.elapsed() < Duration::from_secs(3)
            && released,
    );
    for (mode, expected) in [
        ("abort", ExtractError::Crashed),
        ("empty", ExtractError::Crashed),
        ("flood", ExtractError::Malformed),
        ("garbage", ExtractError::Malformed),
        ("stderr", ExtractError::Encrypted),
    ] {
        check(mode, run(mode, &valid).await == Err(expected));
    }
    // Give only this case a fake key without mutating a running process's environment.
    check(
        "env",
        process::Command::new(env::current_exe().unwrap())
            .arg("--env-parent")
            .env("OPENAI_API_KEY", "test-not-a-secret")
            .env("OPENALEX_API_KEY", "test-not-a-secret")
            .status()
            .is_ok_and(|s| s.success()),
    );
    if success {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
