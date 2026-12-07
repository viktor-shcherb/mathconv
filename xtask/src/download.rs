//! Pinned downloads: a file at a fixed address whose SHA-256 checksum is
//! recorded in the repository. Files are cached in the build directory
//! and never committed.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::{Error, root};

/// Returns the path of the file with the checksum `sha256` in the build
/// directory under `name`, downloading it unless a copy is already
/// there. The addresses are tried in order until one gives the file
/// with that checksum, so that a host that is down, or a mirror that
/// serves other content, leaves the others to supply it.
pub fn pinned(addresses: &[&str], name: &str, sha256: &str) -> Result<PathBuf, Error> {
    let directory = root().join("target/xtask");
    std::fs::create_dir_all(&directory)?;
    let path = directory.join(name);
    if checksum(&path).as_deref() == Some(sha256) {
        return Ok(path);
    }
    let partial = directory.join(format!("{name}.part"));
    let mut failures = Vec::new();
    for address in addresses {
        match fetch(address, &partial)? {
            Err(failure) => failures.push(format!("{address}: {failure}")),
            Ok(()) if checksum(&partial).as_deref() != Some(sha256) => {
                failures.push(format!("{address}: not the pinned checksum"));
            }
            Ok(()) => {
                std::fs::rename(&partial, &path)?;
                return Ok(path);
            }
        }
    }
    let _ = std::fs::remove_file(&partial);
    Err(format!("could not download {name}:\n  {}", failures.join("\n  ")).into())
}

/// Downloads one address into `path`, following redirects. A host that
/// does not answer within 15 seconds, or a transfer that stalls below
/// 1 KB a second for 30 seconds, fails, and transient failures are tried
/// twice more; the inner result says why the address gave nothing.
fn fetch(address: &str, path: &Path) -> Result<Result<(), String>, Error> {
    let output = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--connect-timeout",
            "15",
            "--speed-limit",
            "1024",
            "--speed-time",
            "30",
            "--retry",
            "2",
            "--output",
        ])
        .arg(path)
        .arg(address)
        .output()?;
    if output.status.success() {
        Ok(Ok(()))
    } else {
        Ok(Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()))
    }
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
