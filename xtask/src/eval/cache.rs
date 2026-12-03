//! Answers of the render check, kept between runs.
//!
//! The render check is deterministic, so an answer depends only on its
//! request, on the renderer versions and on the settings in
//! `render-check.mjs`. The cache is a JSON Lines file in `target/eval/`
//! whose name holds a digest of the last two; a request is looked up
//! by the digest of its text.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead as _, BufReader, BufWriter, Write as _};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::render::{self, Renderer};
use crate::{Error, download, root};

/// Hexadecimal digits of the digest that name a request or a cache.
const KEY_DIGITS: usize = 32;

pub struct RenderCache {
    answers: HashMap<String, Value>,
    writer: BufWriter<File>,
    renderer: Option<Renderer>,
}

/// The first `digits` hexadecimal digits of the SHA-256 digest of the
/// parts; `digits` is even.
fn digest(parts: &[&[u8]], digits: usize) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    let bytes = hasher.finalize();
    download::hex(bytes.get(..digits / 2).unwrap_or_default())
}

impl RenderCache {
    /// Opens the cache for the installed renderers, failing with
    /// installation instructions when they are missing. Caches of other
    /// renderer versions are deleted.
    pub fn open() -> Result<Self, Error> {
        let versions = render::versions()?;
        let script = std::fs::read(root().join("tools/render-check/render-check.mjs"))?;
        let name = format!(
            "render-cache-{}.jsonl",
            digest(&[versions.as_bytes(), &script], 12)
        );
        let directory = root().join("target/eval");
        std::fs::create_dir_all(&directory)?;
        for entry in std::fs::read_dir(&directory)? {
            let path = entry?.path();
            let stale = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("render-cache-") && n != name);
            if stale {
                std::fs::remove_file(path)?;
            }
        }
        let path = directory.join(name);
        let mut answers = HashMap::new();
        if let Ok(file) = File::open(&path) {
            for line in BufReader::new(file).lines() {
                // A line cut short by an interrupted run is ignored.
                if let Ok(entry) = serde_json::from_str::<Value>(&line?)
                    && let (Some(key), answer) = (entry["k"].as_str(), &entry["a"])
                {
                    answers.insert(key.to_owned(), answer.clone());
                }
            }
        }
        let writer = BufWriter::new(File::options().create(true).append(true).open(path)?);
        Ok(Self {
            answers,
            writer,
            renderer: None,
        })
    }

    /// The answer to each request, in order. Requests the cache does not
    /// hold go to the render check in one batch, which starts on first
    /// use.
    pub fn ask(&mut self, requests: &[Value]) -> Result<Vec<Value>, Error> {
        let keys: Vec<String> = requests
            .iter()
            .map(|request| digest(&[request.to_string().as_bytes()], KEY_DIGITS))
            .collect();
        let mut missing: Vec<usize> = Vec::new();
        let mut asked = std::collections::HashSet::new();
        for (index, key) in keys.iter().enumerate() {
            if !self.answers.contains_key(key) && asked.insert(key) {
                missing.push(index);
            }
        }
        if !missing.is_empty() {
            if self.renderer.is_none() {
                self.renderer = Some(Renderer::start()?);
            }
            let batch: Vec<Value> = missing
                .iter()
                .filter_map(|&index| requests.get(index).cloned())
                .collect();
            let renderer = self.renderer.as_mut().ok_or("no render check")?;
            let answers = renderer.ask(&batch)?;
            for (&index, answer) in missing.iter().zip(answers) {
                let key = keys.get(index).ok_or("missing key")?;
                writeln!(self.writer, "{}", json!({ "k": key, "a": answer }))?;
                self.answers.insert(key.clone(), answer);
            }
            self.writer.flush()?;
        }
        keys.iter()
            .map(|key| {
                self.answers
                    .get(key)
                    .cloned()
                    .ok_or_else(|| "missing answer".into())
            })
            .collect()
    }

    /// Ends the render check if it was started.
    pub fn finish(self) -> Result<(), Error> {
        match self.renderer {
            Some(renderer) => renderer.finish(),
            None => Ok(()),
        }
    }
}
