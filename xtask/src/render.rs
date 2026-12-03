//! The render check: KaTeX and MathJax accept every LaTeX output of the
//! test cases and of the examples in the LaTeX style document, and each
//! case with a `reference` matches it.
//!
//! The renderers run in `tools/render-check`, a Node.js program that
//! answers JSON Lines requests; see its source for the protocol.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use mathconv::{Delimiters, Workspace};
use mathconv_cases::{Case, case_paths};
use serde_json::{Value, json};

use crate::{Error, root};

const STYLE_DOCUMENT: &str = "docs/04-latex-style.md";

const MISSING_NODE: &str = "the render check needs Node.js, which was not found.\n\
    Install the current long-term-support release from https://nodejs.org or with \
    your package manager (for example `brew install node`), then run \
    `npm ci --prefix tools/render-check`.";

const MISSING_PACKAGES: &str = "the render check needs its packages, which are not installed.\n\
    Run `npm ci --prefix tools/render-check`.";

/// Fails with installation instructions unless Node.js and the packages
/// of the render check are present; returns the directory of the check.
pub fn prepare() -> Result<PathBuf, Error> {
    let directory = root().join("tools/render-check");
    if Command::new("node")
        .arg("--version")
        .output()
        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    {
        return Err(MISSING_NODE.into());
    }
    if !directory.join("node_modules").is_dir() {
        return Err(MISSING_PACKAGES.into());
    }
    Ok(directory)
}

/// The installed versions of KaTeX and MathJax, read from their
/// packages without starting Node.js.
pub fn versions() -> Result<String, Error> {
    let modules = prepare()?.join("node_modules");
    let mut found = Vec::new();
    for package in ["katex", "@mathjax/src"] {
        let text = std::fs::read_to_string(modules.join(package).join("package.json"))?;
        let manifest: Value = serde_json::from_str(&text)?;
        let version = manifest["version"]
            .as_str()
            .ok_or_else(|| format!("{package} has no version"))?;
        found.push(format!("{package} {version}"));
    }
    Ok(found.join(", "))
}

/// The largest displacement, in em, that two drawings may have and still
/// count as looking alike. MathJax measures the drawings in thousandths
/// of an em. The value lies between the spacing of the two kinds of
/// space `\;` and `\ ` that MathJax sets 0.054 em apart, which no reader
/// tells apart, and a missing thin space, which moves everything after
/// it by 0.167 em.
pub const TOLERANCE: f64 = 0.1;

/// How MathJax's drawings of two strings differ, from the answer to a
/// `look` request.
pub struct Difference {
    /// Primitives, glyphs and rules, that have no partner in the other
    /// drawing.
    pub unpaired: u64,
    /// The largest displacement among the paired primitives and between
    /// the frames, in em.
    pub shift: f64,
}

impl Difference {
    /// Reads the answer; when MathJax rejects a string, returns its
    /// message for each of the two strings.
    pub fn read(answer: &Value) -> Result<Self, [Option<String>; 2]> {
        if let Some(errors) = answer["errors"].as_array() {
            let message = |index: usize| errors.get(index)?.as_str().map(str::to_owned);
            return Err([message(0), message(1)]);
        }
        Ok(Self {
            unpaired: answer["unpaired"].as_u64().unwrap_or(u64::MAX),
            shift: answer["shift"].as_f64().unwrap_or(f64::INFINITY),
        })
    }

    /// Whether the drawings are the same.
    pub fn identical(&self) -> bool {
        self.unpaired == 0 && self.shift < 1e-9
    }

    /// Whether every primitive has a partner and none is displaced by
    /// more than [`TOLERANCE`].
    pub fn alike(&self) -> bool {
        self.unpaired == 0 && self.shift <= TOLERANCE
    }
}

/// The source files of the render check, one after the other, so that a
/// digest of them changes with any setting.
pub fn sources() -> Result<Vec<u8>, Error> {
    let directory = root().join("tools/render-check");
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(&directory)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "mjs") {
            files.push(path);
        }
    }
    files.sort();
    let mut bytes = Vec::new();
    for file in files {
        bytes.extend(std::fs::read(file)?);
    }
    Ok(bytes)
}

/// A running render check that answers batches of requests.
pub struct Renderer {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Renderer {
    /// Starts the render check.
    pub fn start() -> Result<Self, Error> {
        let mut child = Command::new("node")
            .arg("render-check.mjs")
            .current_dir(prepare()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdin = child.stdin.take().ok_or("no standard input")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("no standard output")?);
        Ok(Self {
            child,
            stdin,
            stdout,
        })
    }

    /// Sends the requests and returns their answers in the same order.
    pub fn ask(&mut self, requests: &[Value]) -> Result<Vec<Value>, Error> {
        let mut lines: Vec<String> = requests.iter().map(Value::to_string).collect();
        lines.push(json!({ "flush": true }).to_string());
        let stdin = &mut self.stdin;
        let stdout = &mut self.stdout;
        let answers = std::thread::scope(|scope| -> Result<Vec<Value>, Error> {
            // A thread writes while this one reads, so that neither pipe
            // fills.
            let writer = scope.spawn(move || -> std::io::Result<()> {
                for line in lines {
                    writeln!(stdin, "{line}")?;
                }
                stdin.flush()
            });
            let mut answers = Vec::with_capacity(requests.len());
            let mut line = String::new();
            while answers.len() < requests.len() {
                line.clear();
                if stdout.read_line(&mut line)? == 0 {
                    return Err("the render check ended early".into());
                }
                answers.push(serde_json::from_str::<Value>(&line)?);
            }
            writer.join().map_err(|_| "the writer thread panicked")??;
            Ok(answers)
        })?;
        if let Some(failure) = answers.iter().find_map(|answer| answer["failure"].as_str()) {
            return Err(format!("the render check failed: {failure}").into());
        }
        Ok(answers)
    }

    /// Ends the render check.
    pub fn finish(self) -> Result<(), Error> {
        let Self {
            mut child, stdin, ..
        } = self;
        drop(stdin);
        let status = child.wait()?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("the render check failed: {status}").into())
        }
    }
}

/// Sends the requests to one run of the render check and returns its
/// answers in the same order.
pub fn ask(requests: &[Value]) -> Result<Vec<Value>, Error> {
    let mut renderer = Renderer::start()?;
    let answers = renderer.ask(requests)?;
    renderer.finish()?;
    Ok(answers)
}

/// One LaTeX string to check, with where it came from.
struct Item {
    /// The case path or document line.
    origin: String,
    input: String,
    output: String,
    display: bool,
    reference: Option<String>,
}

/// Runs the render check over the test cases and the style document.
pub fn check() -> Result<(), Error> {
    let mut items = case_items()?;
    items.extend(document_items()?);
    let mut requests = Vec::new();
    for item in &items {
        requests.push(json!({ "tex": item.output, "display": item.display }));
        if let Some(reference) = &item.reference {
            requests.push(json!({ "look": [item.output, reference], "display": item.display }));
        }
    }
    let mut answers = ask(&requests)?.into_iter();
    let mut failures = 0;
    for item in &items {
        let accepted = answers.next().ok_or("missing answer")?;
        for (renderer, message) in [
            ("KaTeX", &accepted["katex"]),
            ("MathJax", &accepted["mathjax"]),
        ] {
            if let Some(message) = message.as_str() {
                failures += 1;
                report(item, &format!("{renderer} rejects the output: {message}"));
            }
        }
        if let Some(reference) = &item.reference {
            let compared = answers.next().ok_or("missing answer")?;
            let problem = match Difference::read(&compared) {
                Err(messages) => {
                    let messages: Vec<String> = messages.into_iter().flatten().collect();
                    Some(format!(": MathJax rejects {}", messages.join("; ")))
                }
                Ok(difference) if difference.alike() => None,
                Ok(difference) => Some(format!(
                    ": {} primitives unpaired, largest displacement {:.3} em",
                    difference.unpaired, difference.shift
                )),
            };
            if let Some(detail) = problem {
                failures += 1;
                report(
                    item,
                    &format!("the output does not look like the reference {reference}{detail}"),
                );
            }
        }
    }
    if failures == 0 {
        Ok(())
    } else {
        Err(format!("the render check found {failures} problems").into())
    }
}

fn report(item: &Item, problem: &str) {
    eprintln!(
        "render: {}\n  {problem}\n  input:  {}\n  output: {}",
        item.origin, item.input, item.output
    );
}

/// The LaTeX outputs of the test cases that the converter wrote itself.
/// Carried TeX is returned as its author wrote it and is not checked.
fn case_items() -> Result<Vec<Item>, Error> {
    let cases = root().join("tests/cases");
    let mut items = Vec::new();
    for path in case_paths(&cases)? {
        if path.file_name().is_some_and(|name| name == "tags.toml") {
            continue;
        }
        let origin = relative(&path);
        let case = Case::read(&path).map_err(|error| format!("{origin}: {error}"))?;
        if case.reference.is_some() && !case.latex_target {
            return Err(format!("{origin}: `reference` needs the latex target").into());
        }
        let outcome = case.convert(&mut Workspace::new());
        if !case.latex_target || outcome.taken_from != "markup" {
            continue;
        }
        items.push(Item {
            origin,
            input: case.input.clone(),
            output: without_delimiters(&outcome.output, case.delimiters, outcome.display),
            display: outcome.display,
            reference: case.reference.clone(),
        });
    }
    Ok(items)
}

fn relative(path: &Path) -> String {
    path.strip_prefix(root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The body between the markers that the `delimiters` option writes.
fn without_delimiters(output: &str, delimiters: Delimiters, display: bool) -> String {
    let (open, close) = match (delimiters, display) {
        (Delimiters::None, _) => return output.to_owned(),
        (Delimiters::Dollar, false) => ("$", "$"),
        (Delimiters::Dollar, true) => ("$$", "$$"),
        (Delimiters::Paren, false) => ("\\(", "\\)"),
        (Delimiters::Paren, true) => ("\\[", "\\]"),
    };
    output
        .strip_prefix(open)
        .and_then(|body| body.strip_suffix(close))
        .unwrap_or(output)
        .to_owned()
}

/// The outputs shown in the examples of the LaTeX style document: the
/// cells of two-column tables headed Input and Output, and the lines
/// that start with `output:` in code blocks.
fn document_items() -> Result<Vec<Item>, Error> {
    let text = std::fs::read_to_string(root().join(STYLE_DOCUMENT))?;
    let mut items = Vec::new();
    let mut in_examples = false;
    let mut input = String::new();
    let mut in_code = false;
    for (index, line) in text.lines().enumerate() {
        let origin = format!("{STYLE_DOCUMENT}:{}", index + 1);
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            if let Some(output) = line.strip_prefix("output: ") {
                items.push(example(origin, &input, output));
            } else if let Some(markup) = line.strip_prefix("input:  ") {
                markup.clone_into(&mut input);
            }
            continue;
        }
        if !line.starts_with('|') {
            in_examples = false;
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split(" | ").map(str::trim).collect();
        match cells[..] {
            ["Input", "Output"] => in_examples = true,
            [first, second] if in_examples => {
                if let (Some(markup), Some(output)) = (code(first), code(second)) {
                    items.push(example(origin, markup, output));
                }
            }
            _ => {}
        }
    }
    Ok(items)
}

fn example(origin: String, input: &str, output: &str) -> Item {
    Item {
        origin,
        input: input.to_owned(),
        output: output.to_owned(),
        display: false,
        reference: None,
    }
}

/// The text of a cell that is one code span.
fn code(cell: &str) -> Option<&str> {
    cell.strip_prefix('`')?.strip_suffix('`')
}

#[cfg(test)]
mod tests {
    use super::{Difference, TOLERANCE};
    use serde_json::json;

    fn read(unpaired: u64, shift: f64) -> Difference {
        Difference::read(&json!({ "unpaired": unpaired, "shift": shift })).unwrap_or_else(|_| {
            panic!("an answer with measures is not a rejection");
        })
    }

    #[test]
    fn identical_drawings_have_no_displacement_and_no_unpaired_primitive() {
        assert!(read(0, 0.0).identical());
        assert!(!read(0, 0.001).identical());
        assert!(!read(1, 0.0).identical());
    }

    #[test]
    fn drawings_look_alike_up_to_the_tolerance() {
        assert!(read(0, 0.054).alike());
        assert!(read(0, TOLERANCE).alike());
        assert!(!read(0, 0.167).alike());
        assert!(!read(2, 0.0).alike());
    }

    #[test]
    fn a_rejected_string_gives_its_message() {
        let answer = json!({ "errors": [null, "Undefined control sequence \\foo"] });
        let Err([first, second]) = Difference::read(&answer) else {
            panic!("an answer with errors is a rejection");
        };
        assert_eq!(first, None);
        assert_eq!(second.as_deref(), Some("Undefined control sequence \\foo"));
    }
}
