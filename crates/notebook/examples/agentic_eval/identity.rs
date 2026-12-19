//! The executable includes the prompt strings, client defaults and routing policy.
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};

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
