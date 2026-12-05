//! `cargo xtask npm`: builds the npm package into `target/npm`, packs it
//! and runs its tests against the packed tarball.
//!
//! The package is the binding crate built for WebAssembly, the JavaScript
//! glue that wasm-bindgen writes for it, and the files of
//! `crates/mathconv-wasm/npm`: the public module, its Node.js entry, the
//! TypeScript declarations, the README and `package.json`, whose
//! `{{version}}` placeholders take the version of the tree.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::Compression;
use flate2::write::GzEncoder;

use crate::{Error, release, root};

/// Where the package is built, relative to the repository root.
const OUT: &str = "target/npm";
/// The directory of the package in `OUT`.
const PACKAGE: &str = "mathconv";
/// The sources of the package.
const SOURCES: &str = "crates/mathconv-wasm/npm";
/// The files of `SOURCES` that go into the package.
const SOURCE_FILES: [&str; 5] = [
    "package.json",
    "README.md",
    "index.js",
    "node.js",
    "index.d.ts",
];
/// The files of the package whose placeholders are filled.
const TEMPLATES: [&str; 2] = ["package.json", "index.js"];
/// The tests of the package, with their own `package.json`.
const TESTS: &str = "crates/mathconv-wasm/tests";
/// The name wasm-bindgen gives the glue, which writes
/// `mathconv_glue.js` and `mathconv_glue_bg.wasm`.
pub const GLUE: &str = "mathconv_glue";
const WASM_TARGET: &str = "wasm32-unknown-unknown";

const USAGE: &str = "usage: cargo xtask npm [--release <tag>]";

/// `cargo xtask npm [--release <tag>]`. With `--release`, prints the
/// version and the dist-tag of the release as `version=<version>` and
/// `dist-tag=<dist-tag>` lines, the form of a GitHub Actions step output.
pub fn run(arguments: &[String]) -> Result<(), Error> {
    match arguments {
        [] => check(),
        [flag, tag] if flag == "--release" => {
            let (version, dist_tag) = release::npm_release(tag)?;
            println!("version={version}\ndist-tag={dist_tag}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

/// Builds the package and its tarball, then installs the tarball for the
/// tests and runs them. This is the `npm package` step of `cargo xtask
/// check`.
pub fn check() -> Result<(), Error> {
    let package = build()?;
    let out = root().join(OUT);
    let tarball = pack(&package, &out)?;
    let tests = root().join(TESTS);
    let npm = |arguments: &[&str]| -> Result<(), Error> {
        let status = Command::new("npm")
            .args(arguments)
            .current_dir(&tests)
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`npm {}` failed", arguments.join(" ")).into())
        }
    };
    npm(&["ci", "--silent", "--no-audit", "--no-fund"])?;
    npm(&[
        "install",
        "--silent",
        "--no-save",
        "--no-audit",
        "--no-fund",
        &tarball.to_string_lossy(),
    ])?;
    npm(&["test", "--silent"])?;
    eprintln!("npm: tested {}", tarball.display());
    Ok(())
}

/// Builds the package of the working tree into `target/npm/mathconv` and
/// returns the directory.
pub fn build() -> Result<PathBuf, Error> {
    let package = root().join(OUT).join(PACKAGE);
    build_at(&root(), &target_dir(), &package)?;
    Ok(package)
}

/// Builds the package of the tree at `tree` into `package`, with build
/// output in `target_dir`. The website builds the package of the release
/// it runs this way.
pub fn build_at(tree: &Path, target_dir: &Path, package: &Path) -> Result<(), Error> {
    if package.exists() {
        fs::remove_dir_all(package)?;
    }
    fs::create_dir_all(package)?;
    webassembly(tree, target_dir, package, None)?;
    let version = release::npm_version(tree)?;
    for file in SOURCE_FILES {
        let text = fs::read_to_string(tree.join(SOURCES).join(file))?;
        let text = if TEMPLATES.contains(&file) {
            if !text.contains("{{version}}") {
                return Err(format!("{SOURCES}/{file} has no {{{{version}}}} placeholder").into());
            }
            text.replace("{{version}}", &version)
        } else {
            text
        };
        fs::write(package.join(file), text)?;
    }
    for file in ["LICENSE", "NOTICE"] {
        fs::copy(tree.join(file), package.join(file))?;
    }
    let bytes = fs::read(package.join(format!("{GLUE}_bg.wasm")))?;
    eprintln!(
        "npm: built mathconv {version} in {}; the WebAssembly module is {} bytes, {} gzipped",
        package.display(),
        bytes.len(),
        gzipped(&bytes)?
    );
    Ok(())
}

/// Packs the package into a tarball in `out` with `npm pack` and returns
/// its path.
fn pack(package: &Path, out: &Path) -> Result<PathBuf, Error> {
    for entry in fs::read_dir(out)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "tgz") {
            fs::remove_file(path)?;
        }
    }
    let output = Command::new("npm")
        .args(["pack", "--silent", "--pack-destination"])
        .arg(out)
        .arg(package)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "`npm pack` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let name = String::from_utf8(output.stdout)?.trim().to_owned();
    let tarball = out.join(&name);
    let size = fs::metadata(&tarball)?.len();
    eprintln!("npm: packed {name}, {size} bytes");
    Ok(tarball)
}

/// The directory of build output for a target and profile.
pub fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root().join("target"), PathBuf::from)
}

/// Builds the WebAssembly module of the tree at `tree` and its JavaScript
/// glue into `package`, and returns the path of the module. The module
/// has every format, or only those of the engine's `features` when they
/// are given.
pub fn webassembly(
    tree: &Path,
    target_dir: &Path,
    package: &Path,
    features: Option<&[&str]>,
) -> Result<PathBuf, Error> {
    let mut cargo = Command::new("cargo");
    cargo.args([
        "build",
        "--quiet",
        "--profile",
        "wasm",
        "--target",
        WASM_TARGET,
        "--package",
        "mathconv-wasm",
        "--manifest-path",
    ]);
    cargo.arg(tree.join("Cargo.toml"));
    if let Some(features) = features {
        let features: Vec<String> = features
            .iter()
            .map(|feature| format!("mathconv/{feature}"))
            .collect();
        cargo
            .args(["--no-default-features", "--features"])
            .arg(features.join(","));
    }
    let status = cargo.env("CARGO_TARGET_DIR", target_dir).status()?;
    if !status.success() {
        return Err(format!(
            "building the binding against the engine in {} failed; the package needs the \
             target: `rustup target add {WASM_TARGET}`",
            tree.display()
        )
        .into());
    }
    // The build has settled the lock file of the tree, whose wasm-bindgen
    // the command-line tool must match.
    let wanted = locked_version(tree, "wasm-bindgen")?;
    let installed = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    if installed.as_deref() != Some(&format!("wasm-bindgen {wanted}")) {
        return Err(format!(
            "the package needs wasm-bindgen {wanted}, found {}; install it with \
             `cargo install wasm-bindgen-cli --version {wanted} --locked`",
            installed.unwrap_or_else(|| "none".to_owned())
        )
        .into());
    }
    let module = target_dir.join(WASM_TARGET).join("wasm/mathconv_wasm.wasm");
    let status = Command::new("wasm-bindgen")
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--out-name",
            GLUE,
            "--out-dir",
        ])
        .arg(package)
        .arg(&module)
        .status()?;
    if !status.success() {
        return Err("wasm-bindgen failed".into());
    }
    let module = package.join(format!("{GLUE}_bg.wasm"));
    shrink(&module)?;
    Ok(module)
}

/// Optimises the module for size with `wasm-opt -Oz` from binaryen when
/// it is installed. Without it the module stays as the compiler wrote it,
/// which is larger but behaves the same.
fn shrink(module: &Path) -> Result<(), Error> {
    let Ok(version) = Command::new("wasm-opt").arg("--version").output() else {
        eprintln!(
            "npm: wasm-opt not found, so the module is not optimised for size; \
             install binaryen to optimise it"
        );
        return Ok(());
    };
    let status = Command::new("wasm-opt")
        .arg("-Oz")
        .arg(module)
        .arg("-o")
        .arg(module)
        .status()?;
    if !status.success() {
        return Err("wasm-opt failed".into());
    }
    eprintln!(
        "npm: optimised the module with {}",
        String::from_utf8_lossy(&version.stdout).trim()
    );
    Ok(())
}

/// The version of a package in the `Cargo.lock` of the tree at `tree`.
fn locked_version(tree: &Path, package: &str) -> Result<String, Error> {
    let lock = fs::read_to_string(tree.join("Cargo.lock"))?;
    let entry = format!("name = \"{package}\"\nversion = \"");
    let start = lock
        .find(&entry)
        .ok_or_else(|| format!("Cargo.lock has no package {package}"))?
        + entry.len();
    let rest = lock.get(start..).unwrap_or_default();
    Ok(rest.split('"').next().unwrap_or_default().to_owned())
}

/// The size of `bytes` compressed with gzip at its highest level.
pub fn gzipped(bytes: &[u8]) -> Result<usize, Error> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(bytes)?;
    Ok(encoder.finish()?.len())
}
