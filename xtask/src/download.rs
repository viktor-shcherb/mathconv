//! Pinned downloads: a file at a fixed address whose SHA-256 checksum is
//! recorded in the repository. Files are cached in the build directory
//! and never committed.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::{Error, root};

/// Returns the path of the file at `url` in the build directory under
/// `name`, downloading it unless a copy with the checksum `sha256` is
/// already there.
pub fn pinned(url: &str, name: &str, sha256: &str) -> Result<PathBuf, Error> {
    let directory = root().join("target/xtask");
    std::fs::create_dir_all(&directory)?;
    let path = directory.join(name);
    if checksum(&path).as_deref() != Some(sha256) {
        let status = Command::new("curl")
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--output",
            ])
            .arg(&path)
            .arg(url)
            .status()?;
        if !status.success() {
            return Err(format!("downloading {url} failed").into());
        }
        if checksum(&path).as_deref() != Some(sha256) {
            return Err(format!("{} does not have the pinned checksum", path.display()).into());
        }
    }
    Ok(path)
}

/// The SHA-256 checksum of a file as lowercase hexadecimal, read in
/// blocks; `None` if the file cannot be read.
fn checksum(path: &Path) -> Option<String> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut block = vec![0; 1 << 16];
    loop {
        let read = file.read(&mut block).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(block.get(..read)?);
    }
    Some(hex(&hasher.finalize()))
}

/// Bytes as lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}
