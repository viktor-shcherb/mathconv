//! Answers of the render check, kept between runs, and the table of the
//! last evaluation.
//!
//! The render check answers each request on its own, so an answer
//! depends only on its request, on the renderer versions and on the
//! sources of the render check. The cache is a JSON Lines file in `target/eval/`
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
    /// The request of each key, to render it again.
    requests: HashMap<String, Value>,
    writer: BufWriter<File>,
    /// Render checks started so far; large batches are shared among them.
    renderers: Vec<Renderer>,
}

/// Render checks that share a batch, at most.
const WORKERS: usize = 4;

/// Requests that justify one more render check, so that a small batch
/// does not start a process.
const PER_WORKER: usize = 256;

/// The first `digits` hexadecimal digits of the SHA-256 digest of the
/// parts; `digits` is even.
pub fn digest(parts: &[&[u8]], digits: usize) -> String {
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
        let name = format!(
            "render-cache-{}.jsonl",
            digest(&[versions.as_bytes(), &render::sources()?], 12)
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
        let mut requests = HashMap::new();
        if let Ok(file) = File::open(&path) {
            for line in BufReader::new(file).lines() {
                // A line cut short by an interrupted run is ignored.
                if let Ok(entry) = serde_json::from_str::<Value>(&line?)
                    && let (Some(key), answer) = (entry["k"].as_str(), &entry["a"])
                {
                    answers.insert(key.to_owned(), answer.clone());
                    requests.insert(key.to_owned(), entry["r"].clone());
                }
            }
        }
        let writer = BufWriter::new(File::options().create(true).append(true).open(path)?);
        Ok(Self {
            answers,
            requests,
            writer,
            renderers: Vec::new(),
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
            let batch: Vec<Value> = missing
                .iter()
                .filter_map(|&index| requests.get(index).cloned())
                .collect();
            let answers = self.render(&batch)?;
            for (&index, answer) in missing.iter().zip(answers) {
                let key = keys.get(index).ok_or("missing key")?;
                let request = requests.get(index).ok_or("missing request")?;
                writeln!(
                    self.writer,
                    "{}",
                    json!({ "k": key, "r": request, "a": answer })
                )?;
                self.requests.insert(key.clone(), request.clone());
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

    /// Renders a random sample of the cached requests in a new render
    /// check and fails unless every answer equals the cached one.
    pub fn verify(&self, count: usize) -> Result<(), Error> {
        let mut keys: Vec<&String> = self.requests.keys().collect();
        keys.sort();
        // A sample that differs between runs, so that repeated runs
        // cover the cache.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let mut state = u64::try_from(nanos % u128::from(u64::MAX))? | 1;
        let mut sample = Vec::new();
        while sample.len() < count && !keys.is_empty() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            sample.push(keys.swap_remove(usize::try_from(state % keys.len() as u64)?));
        }
        let requests: Vec<Value> = sample
            .iter()
            .map(|key| self.requests[*key].clone())
            .collect();
        let fresh = render::ask(&requests)?;
        let mut different = 0;
        for ((key, request), answer) in sample.iter().zip(&requests).zip(&fresh) {
            if answer != &self.answers[*key] {
                different += 1;
                eprintln!(
                    "cache: {request}\n  cached: {}\n  fresh:  {answer}",
                    self.answers[*key]
                );
            }
        }
        eprintln!(
            "cache: {} of {} cached answers rendered again, {different} differ",
            sample.len(),
            self.answers.len()
        );
        if different == 0 {
            Ok(())
        } else {
            Err(format!("{different} cached answers differ from a fresh render").into())
        }
    }

    /// The answers of the render check to the requests, in order. A
    /// large batch is split among several render checks, which run side
    /// by side.
    fn render(&mut self, batch: &[Value]) -> Result<Vec<Value>, Error> {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let wanted = (batch.len() / PER_WORKER + 1)
            .min(WORKERS)
            .min((cores / 2).max(1));
        while self.renderers.len() < wanted {
            self.renderers.push(Renderer::start()?);
        }
        let parts = batch.len().div_ceil(wanted);
        let results = std::thread::scope(|scope| {
            let handles: Vec<_> = self
                .renderers
                .iter_mut()
                .zip(batch.chunks(parts))
                .map(|(renderer, part)| {
                    scope.spawn(move || renderer.ask(part).map_err(|e| e.to_string()))
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().map_err(|_| "a render check panicked")?)
                .collect::<Result<Vec<_>, String>>()
        })?;
        Ok(results.into_iter().flatten().collect())
    }

    /// Ends the render checks that were started.
    pub fn finish(self) -> Result<(), Error> {
        for renderer in self.renderers {
            renderer.finish()?;
        }
        Ok(())
    }
}

/// Directories and files whose content the evaluation depends on, from
/// the repository root: the engine, the evaluation itself, the render
/// check and the dependency lock file.
const INPUTS: &[&str] = &[
    "Cargo.lock",
    "bench/throughput.json",
    "crates",
    "xtask/Cargo.toml",
    "xtask/src",
    "tools/render-check/package-lock.json",
];

/// The digest of every input of the evaluation: the files of
/// [`INPUTS`], the sources and versions of the render check and the
/// corpus revision. Equal digests give equal tables.
pub fn inputs(corpus: &str) -> Result<String, Error> {
    let mut files = Vec::new();
    for input in INPUTS {
        collect(&root().join(input), &mut files)?;
    }
    files.sort();
    let mut hasher = Sha256::new();
    for file in &files {
        hasher.update(file.to_string_lossy().as_bytes());
        hasher.update(std::fs::read(file)?);
    }
    hasher.update(render::versions()?.as_bytes());
    hasher.update(render::sources()?);
    hasher.update(corpus.as_bytes());
    Ok(download::hex(&hasher.finalize()))
}

/// Adds the file, or the files below the directory, to `files`.
fn collect(path: &std::path::Path, files: &mut Vec<std::path::PathBuf>) -> Result<(), Error> {
    if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            collect(&entry?.path(), files)?;
        }
    } else {
        files.push(path.to_path_buf());
    }
    Ok(())
}

fn table_path(inputs: &str) -> std::path::PathBuf {
    root().join(format!("target/eval/table-{inputs}.md"))
}

/// The table that an evaluation of exactly these inputs produced.
pub fn recall(inputs: &str) -> Option<String> {
    std::fs::read_to_string(table_path(inputs)).ok()
}

/// Keeps the table of an evaluation of these inputs and forgets the
/// tables of other inputs.
pub fn remember(inputs: &str, table: &str) -> Result<(), Error> {
    let directory = root().join("target/eval");
    std::fs::create_dir_all(&directory)?;
    for entry in std::fs::read_dir(&directory)? {
        let path = entry?.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("table-"))
        {
            std::fs::remove_file(path)?;
        }
    }
    std::fs::write(table_path(inputs), table)?;
    Ok(())
}
