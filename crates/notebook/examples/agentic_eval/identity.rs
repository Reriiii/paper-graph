//! The executable includes the prompt strings, client defaults and routing policy.
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};

pub(super) fn split(
    args: &mut std::iter::Peekable<impl Iterator<Item = String>>,
) -> Result<Option<&'static str>, &'static str> {
    if args.next_if(|a| a == "--split").is_none() {
        return Ok(None);
    }
    match args.next().as_deref() {
        Some("dev") => Ok(Some("dev")),
        Some("train") => Ok(Some("train")),
        Some("test") => Ok(Some("test")),
        _ => Err("expected --split dev|train|test"),
    }
}

pub(super) fn corpus(split: &str) -> std::path::PathBuf {
    Path::new("data/benchmarks/qasper").join(format!("qasper-{split}-v0.3.json"))
}

pub(super) fn fingerprint(path: &Path) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    let mut file = File::open(path)?;
    let mut chunk = [0; 8192];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            use std::fmt::Write;
            let mut hex = String::with_capacity(64);
            for byte in hash.finalize() {
                write!(&mut hex, "{byte:02x}").map_err(std::io::Error::other)?;
            }
            return Ok(hex);
        }
        hash.update(&chunk[..n]);
    }
}
