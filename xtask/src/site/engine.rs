//! The engine that the site runs and describes.
//!
//! The site runs a released version of mathconv, so that what the
//! playground shows is what `pip install mathconv` and the npm package of
//! that release give. The release is named by its tag in
//! `site/engine-release`. The build extracts the tree of that tag into
//! `target/site-engine/<tag>`, puts the working tree's binding crate in
//! place of the tag's, and builds the npm package there against the
//! engine of the release: a binding that does not fit that engine fails to
//! build. The figures of the site, the coverage table of the README and
//! `bench/throughput.json`, are read from the same tree. With
//! `--working-tree`, the build uses the working tree instead, for
//! development.
//!
//! The build also converts the formulas that the pages show, through the
//! same package under Node.js, and renders their LaTeX with KaTeX, so
//! that every output on the site comes from that engine.

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Error, npm, release, root};

use super::{MODULES, PIN};

const BINDING: &str = "crates/mathconv-wasm";
/// The parts of the binding crate that the package is built from.
const BINDING_PARTS: [&str; 3] = ["Cargo.toml", "src", "npm"];
/// The script that converts and renders the formulas of the pages.
const CONVERT: &str = "xtask/src/site/convert.mjs";

/// Which engine the site is built with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The release that `site/engine-release` names.
    Pinned,
    /// The engine of the working tree.
    WorkingTree,
}

/// The engine of the site, built into `pkg/` of the output.
pub struct Engine {
    /// The version, as Python writes it.
    pub version: String,
    /// The commit of the engine, shortened to twelve digits.
    pub commit: String,
    /// The tree of the engine, whose README and throughput measurement
    /// the site states.
    pub tree: PathBuf,
    /// The built npm package.
    pub pkg: PathBuf,
    /// The size of the WebAssembly module, gzipped.
    pub gzipped: usize,
    /// The name of the npm package when the release ships one, which the
    /// site then offers next to the Python package.
    pub npm: Option<String>,
    /// Whether this is the release the site is pinned to or the working
    /// tree.
    pub choice: Choice,
}

/// A conversion or a rendering for the pages.
#[derive(Serialize)]
#[serde(untagged)]
pub enum Request {
    Convert {
        input: String,
        source: String,
        target: String,
        options: serde_json::Value,
    },
    Katex {
        tex: String,
        display: bool,
    },
}

/// The answer to a [`Request`].
#[derive(Deserialize, Debug)]
#[serde(untagged)]
pub enum Answer {
    Converted(Converted),
    Rendered { html: String },
}

#[derive(Deserialize, Debug)]
pub struct Converted {
    pub output: String,
    pub display: bool,
    /// The fallbacks, which the pages count.
    pub fallbacks: Vec<IgnoredAny>,
}

impl Engine {
    /// Prepares the tree of the chosen engine and builds its npm package
    /// into `pkg`.
    pub fn build(choice: Choice, pkg: &Path) -> Result<Engine, Error> {
        let (tree, target_dir, commit, manifest) = match choice {
            Choice::Pinned => {
                let tag = pinned_tag()?;
                let commit = commit_of(&tag)?;
                let tree = extract(&tag)?;
                let version = release::published_version(&tree)?;
                if tag != format!("v{version}") {
                    return Err(format!(
                        "{PIN} names {tag}, but the tree of that tag is at version {version}"
                    )
                    .into());
                }
                // The tree now holds the working tree's binding, so the
                // tag itself tells whether the release has a package.
                let manifest = tag_file(&tag, NPM_MANIFEST)?;
                (
                    tree,
                    npm::target_dir().join("site-engine/target"),
                    commit,
                    manifest,
                )
            }
            Choice::WorkingTree => (
                root(),
                npm::target_dir(),
                commit_of("HEAD")?,
                fs::read_to_string(root().join(NPM_MANIFEST)).ok(),
            ),
        };
        npm::build_at(&tree, &target_dir, pkg)?;
        let bytes = fs::read(pkg.join(format!("{}_bg.wasm", npm::GLUE)))?;
        let engine = Engine {
            version: release::published_version(&tree)?,
            commit,
            tree,
            pkg: pkg.to_owned(),
            gzipped: npm::gzipped(&bytes)?,
            npm: manifest.map(|text| package_name(&text)).transpose()?,
            choice,
        };
        eprintln!(
            "site: the site runs mathconv {} ({})",
            engine.version, engine.commit
        );
        Ok(engine)
    }

    /// Answers requests through the module under Node.js, in their order.
    pub fn answer(&self, requests: &[Request]) -> Result<Vec<Answer>, Error> {
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let mut child = Command::new("node")
            .arg(root().join(CONVERT))
            .arg(&self.pkg)
            .arg(root().join(MODULES))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = serde_json::to_vec(requests)?;
        child
            .stdin
            .take()
            .ok_or("no standard input for node")?
            .write_all(&input)?;
        let output = child.wait_with_output()?;
        if !output.status.success() {
            return Err("converting the formulas of the pages failed".into());
        }
        let answers: Vec<Answer> = serde_json::from_slice(&output.stdout)?;
        if answers.len() != requests.len() {
            return Err("the conversion script answered a different number of requests".into());
        }
        Ok(answers)
    }

    /// Converts each input, failing on a rendering answer.
    pub fn convert(&self, requests: &[Request]) -> Result<Vec<Converted>, Error> {
        self.answer(requests)?
            .into_iter()
            .map(|answer| match answer {
                Answer::Converted(converted) => Ok(converted),
                Answer::Rendered { .. } => Err("expected a conversion".into()),
            })
            .collect()
    }

    /// The KaTeX HTML of each formula.
    pub fn katex(&self, formulas: &[(String, bool)]) -> Result<Vec<String>, Error> {
        let requests: Vec<Request> = formulas
            .iter()
            .map(|(tex, display)| Request::Katex {
                tex: tex.clone(),
                display: *display,
            })
            .collect();
        self.answer(&requests)?
            .into_iter()
            .map(|answer| match answer {
                Answer::Rendered { html } => Ok(html),
                Answer::Converted(_) => Err("expected a rendering".into()),
            })
            .collect()
    }
}

/// The manifest of the npm package, whose presence in a release means
/// that the release ships the package.
const NPM_MANIFEST: &str = "crates/mathconv-wasm/npm/package.json";

/// The text of a file in the tree of `tag`, or `None` when it has none.
fn tag_file(tag: &str, path: &str) -> Result<Option<String>, Error> {
    let output = Command::new("git")
        .args(["show", &format!("{tag}:{path}")])
        .current_dir(root())
        .output()?;
    Ok(output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned()))
}

/// The `name` of a package manifest.
fn package_name(manifest: &str) -> Result<String, Error> {
    let value: serde_json::Value = serde_json::from_str(manifest)?;
    value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{NPM_MANIFEST} has no name").into())
}

/// The tag that `site/engine-release` names.
pub fn pinned_tag() -> Result<String, Error> {
    let text = fs::read_to_string(root().join(PIN))?;
    let tag = text.trim();
    if !tag.starts_with('v') || tag.contains(char::is_whitespace) {
        return Err(format!("{PIN} must hold one release tag, such as v0.1.0").into());
    }
    Ok(tag.to_owned())
}

/// The commit of a revision, shortened to twelve digits.
fn commit_of(revision: &str) -> Result<String, Error> {
    let output = Command::new("git")
        .args(["rev-parse", "--verify", "--quiet", "--short=12"])
        .arg(format!("{revision}^{{commit}}"))
        .current_dir(root())
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "the site runs the release {revision}, which this clone lacks; fetch it with \
             `git fetch origin tag {revision}`, or build against the working tree with \
             `cargo xtask site --working-tree`"
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// Extracts the tree of `tag` once into `target/site-engine/<tag>` and
/// puts the working tree's binding crate into it; returns the tree.
fn extract(tag: &str) -> Result<PathBuf, Error> {
    commit_of(tag)?;
    let tree = npm::target_dir().join("site-engine").join(tag);
    let complete = tree.join(".extracted");
    if !complete.exists() {
        if tree.exists() {
            fs::remove_dir_all(&tree)?;
        }
        fs::create_dir_all(&tree)?;
        let archive = Command::new("git")
            .args(["archive", "--format=tar", tag])
            .current_dir(root())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdout = archive.stdout.ok_or("no output from git archive")?;
        let status = Command::new("tar")
            .arg("-x")
            .arg("-C")
            .arg(&tree)
            .stdin(stdout)
            .status()?;
        if !status.success() {
            return Err(format!("extracting the tree of {tag} failed").into());
        }
        fs::write(&complete, "")?;
    }
    let binding = tree.join(BINDING);
    if binding.exists() {
        fs::remove_dir_all(&binding)?;
    }
    for part in BINDING_PARTS {
        super::copy_tree(&root().join(BINDING).join(part), &binding.join(part))?;
    }
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_name_comes_from_the_manifest() {
        assert_eq!(
            package_name(r#"{"name": "@mathconv/mathconv", "version": "{{version}}"}"#).unwrap(),
            "@mathconv/mathconv"
        );
        assert!(package_name(r#"{"version": "1"}"#).is_err());
    }
}
