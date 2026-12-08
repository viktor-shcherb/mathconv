//! The render check: KaTeX and MathJax accept every LaTeX output of the
//! test cases, of the examples in the LaTeX style document and of every
//! combining mark in the places text and tokens hold it, and each case
//! with a `reference` matches it.
//!
//! The renderers run in `tools/render-check`, a Node.js program that
//! answers JSON Lines requests; see its source for the protocol.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use mathconv::{Converter, Delimiters, Source, Target, Workspace};
use mathconv_cases::{Case, case_paths};
use serde_json::{Value, json};

use crate::{Error, root};

const STYLE_DOCUMENT: &str = "docs/guide/11-latex-style.md";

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
    /// The input, when it is LaTeX: a renderer that rejects it is not
    /// asked to accept the output, which keeps what it does not know.
    source_tex: Option<String>,
}

/// Strings that leave state behind when a renderer keeps it between
/// requests, each followed by strings that depend on that state. The
/// answer to a request must not depend on the requests before it.
const POLLUTERS: &[&str] = &[
    r"\def\|{x}\|",
    r"\gdef\shared{y}\shared",
    r"\newcommand{\defined}{y}\defined",
    r"\let\brace=\{ \left\brace x \right\}",
    r"\DeclareMathOperator*{\R}{R}a\R b",
    r"\newenvironment{boxed}{[}{]}\begin{boxed}x\end{boxed}",
    r"\require{cancel}\cancel{x}",
    r"\require{braket}\bra{a}",
    r"a\label{one}\tag{1} b",
    r"x_a_b",
    r"\left( x",
    r"\begin{aligned} a &= b",
];

/// Strings whose answer a polluter could change.
const PROBES: &[&str] = &[
    r"\left\| x \right\|",
    r"\shared",
    r"\defined",
    r"\brace",
    r"\R",
    r"\begin{boxed}x\end{boxed}",
    r"\bra{a}",
    r"\label{one}",
    r"x_a",
    r"\left( x \right)",
    r"\begin{aligned} a &= b \end{aligned}",
];

/// The requests of the isolation check: every string alone, and each
/// probe compared with a string that differs from it by a spelling.
fn isolation_requests() -> Vec<Value> {
    let mut requests = Vec::new();
    for tex in POLLUTERS.iter().chain(PROBES) {
        requests.push(json!({ "tex": tex, "display": false }));
        requests.push(json!({ "tex": tex, "display": true }));
    }
    for probe in PROBES {
        for polluter in POLLUTERS {
            requests.push(json!({ "look": [probe, polluter], "display": false }));
        }
    }
    requests
}

/// Fails unless the answers to the same requests are identical in
/// every order, in every split of the requests into batches and among
/// processes. Strings that define macros, labels and tags, and strings
/// that fail to parse, stand before and after the strings they could
/// change.
pub fn isolation() -> Result<(), Error> {
    let requests = isolation_requests();
    let expected = ask(&requests)?;
    let mut failures = Vec::new();
    // The first answers are not trusted: strings that nothing defined
    // are rejected, and a delimiter that a string redefined elsewhere
    // is still accepted here.
    for (request, answer) in requests.iter().zip(&expected) {
        let rejected = |renderer: &str| !answer[renderer].is_null();
        match request["tex"].as_str() {
            Some(r"\defined" | r"\shared") if !(rejected("katex") && rejected("mathjax")) => {
                failures.push(format!("{request} is accepted although nothing defines it"));
            }
            Some(r"\left\| x \right\|") if rejected("katex") || rejected("mathjax") => {
                failures.push(format!("{request} is rejected: {answer}"));
            }
            _ => {}
        }
    }
    let mut compare = |name: &str, answers: Vec<Value>, order: &[usize]| {
        for (answer, &index) in answers.iter().zip(order) {
            if answer != &expected[index] {
                failures.push(format!(
                    "{name}: {}\n  alone first: {}\n  here:        {answer}",
                    requests[index], expected[index]
                ));
            }
        }
    };
    // Reversed, so that each string follows the strings it preceded.
    let reversed: Vec<usize> = (0..requests.len()).rev().collect();
    let asked: Vec<Value> = reversed.iter().map(|&i| requests[i].clone()).collect();
    compare("reversed order", ask(&asked)?, &reversed);
    // Interleaved halves, in two processes at once, and in one process
    // that receives uneven batches.
    let halves: [Vec<usize>; 2] = [
        (0..requests.len()).step_by(2).collect(),
        (1..requests.len()).step_by(2).collect(),
    ];
    let answers = std::thread::scope(|scope| {
        let handles: Vec<_> = halves
            .iter()
            .map(|half| {
                let asked: Vec<Value> = half.iter().map(|&i| requests[i].clone()).collect();
                scope.spawn(move || ask(&asked).map_err(|error| error.to_string()))
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().map_err(|_| "a render check panicked")?)
            .collect::<Result<Vec<_>, String>>()
    })?;
    for (half, answers) in halves.iter().zip(answers) {
        compare("two processes", answers, half);
    }
    let mut renderer = Renderer::start()?;
    let mut answers = Vec::new();
    let mut rest = &requests[..];
    for size in [1, 5, 2, 40, rest.len()] {
        let (batch, tail) = rest.split_at(size.min(rest.len()));
        answers.extend(renderer.ask(batch)?);
        rest = tail;
    }
    compare(
        "uneven batches",
        answers,
        &(0..requests.len()).collect::<Vec<_>>(),
    );
    renderer.finish()?;
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the render check answers depend on other requests:\n{}",
            failures.join("\n")
        )
        .into())
    }
}

/// Runs the render check over the test cases, the style document and
/// the combining marks.
pub fn check() -> Result<(), Error> {
    isolation()?;
    let mut items = case_items()?;
    items.extend(document_items(STYLE_DOCUMENT, "latex")?);
    items.extend(mark_items()?);
    let mut requests = Vec::new();
    for item in &items {
        requests.push(json!({ "tex": item.output, "display": item.display }));
        if let Some(tex) = &item.source_tex {
            requests.push(json!({ "tex": tex, "display": item.display }));
        }
        if let Some(reference) = &item.reference {
            requests.push(json!({ "look": [item.output, reference], "display": item.display }));
        }
    }
    let mut answers = ask(&requests)?.into_iter();
    let mut failures = 0;
    for item in &items {
        let accepted = answers.next().ok_or("missing answer")?;
        let input = match &item.source_tex {
            Some(_) => Some(answers.next().ok_or("missing answer")?),
            None => None,
        };
        for (renderer, key) in [("KaTeX", "katex"), ("MathJax", "mathjax")] {
            let input_rejected = input.as_ref().is_some_and(|input| !input[key].is_null());
            if let Some(message) = accepted[key].as_str()
                && !input_rejected
            {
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
        if case.reference.is_some() && case.target != "latex" {
            return Err(format!("{origin}: `reference` needs the latex target").into());
        }
        let Some(converter) = case.converter() else {
            continue;
        };
        let outcome = case.convert(converter, &mut Workspace::new());
        if case.target != "latex" || outcome.taken_from != "markup" {
            continue;
        }
        items.push(Item {
            origin,
            input: case.input.clone(),
            output: without_delimiters(&outcome.output, case.delimiters, outcome.display),
            display: outcome.display,
            reference: case.reference.clone(),
            source_tex: (case.source == "latex").then(|| latex_body(&case.input)),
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

/// The outputs shown in the examples of an output document in format
/// `target`: the cells of two-column tables headed Input and Output, and
/// the lines that start with `output:` in code blocks, after an input
/// that may go on over indented lines. Fails when the converter writes
/// another output for an example's input: MathML, or LaTeX where it does
/// not start with `<`. An input that ends in `…` is cut short and is not
/// converted. MathML shown without its `math` element stands for the
/// output of an inline formula.
fn document_items(document: &str, target: &str) -> Result<Vec<Item>, Error> {
    let text = std::fs::read_to_string(root().join(document))?;
    let mut items = Vec::new();
    let mut in_examples = false;
    let mut input = String::new();
    let mut in_code = false;
    for (index, line) in text.lines().enumerate() {
        let origin = format!("{document}:{}", index + 1);
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            if let Some(output) = line.strip_prefix("output: ") {
                items.push(example(origin, &input, output));
            } else if let Some(markup) = line.strip_prefix("input:  ") {
                markup.clone_into(&mut input);
            } else if let Some(markup) = line.strip_prefix("        ") {
                // The input goes on over the indented lines that follow.
                input.push_str(markup.trim());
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
    let from_mathml = Converter::from_names("mathml", target, [])?;
    let from_latex = Converter::from_names("latex", target, [])?;
    let mut workspace = Workspace::new();
    let mut differing = Vec::new();
    for item in items
        .iter_mut()
        .filter(|item| !item.input.ends_with('\u{2026}'))
    {
        let markup;
        let conversion = if item.input.starts_with("<math") {
            from_mathml.convert(&item.input, &mut workspace)
        } else if item.input.starts_with('<') {
            markup = format!("<math>{}</math>", item.input);
            from_mathml.convert(&markup, &mut workspace)
        } else {
            from_latex.convert(&item.input, &mut workspace)
        };
        item.display = conversion.display;
        let written = conversion.output;
        let written = if target == "mathml" && !item.output.starts_with("<math") {
            written
                .strip_prefix("<math>")
                .and_then(|body| body.strip_suffix("</math>"))
                .unwrap_or(written)
        } else {
            written
        }
        .to_owned();
        if written != item.output {
            differing.push(format!(
                "{}: the converter writes `{written}`, the example shows `{}`",
                item.origin, item.output
            ));
        }
    }
    if !differing.is_empty() {
        return Err(differing.join("\n").into());
    }
    Ok(items)
}

/// An example of the style document, inline until its conversion says
/// whether it is a display formula.
fn example(origin: String, input: &str, output: &str) -> Item {
    Item {
        origin,
        input: input.to_owned(),
        output: output.to_owned(),
        display: false,
        reference: None,
        source_tex: None,
    }
}

/// The body of a LaTeX input in math delimiters; an input in a display
/// environment, or without delimiters, as it stands.
fn latex_body(input: &str) -> String {
    let input = input.trim();
    for (open, close) in [("$$", "$$"), ("$", "$"), ("\\[", "\\]"), ("\\(", "\\)")] {
        if let Some(body) = input
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close))
        {
            return body.to_owned();
        }
    }
    input.to_owned()
}

/// The blocks of combining marks: the Combining Diacritical Marks with
/// their Extended and Supplement blocks, the marks for symbols and the
/// half marks.
const MARK_BLOCKS: [(u32, u32); 5] = [
    (0x300, 0x36f),
    (0x1ab0, 0x1aff),
    (0x1dc0, 0x1dff),
    (0x20d0, 0x20ff),
    (0xfe20, 0xfe2f),
];

/// Formulas with a place for a combining mark, written `{}`: in text
/// after a letter, a space and an escaped character and at the start, in
/// an identifier after a letter and after a character with no command,
/// and alone in an operator.
const MARK_PLACES: [&str; 7] = [
    "<math><mtext>g{}</mtext></math>",
    "<math><mtext>a {}b</mtext></math>",
    "<math><mtext>%{}</mtext></math>",
    "<math><mtext>{}b</mtext></math>",
    "<math><mi>g{}</mi></math>",
    "<math><mi>\u{5b57}{}</mi></math>",
    "<math><mo>{}</mo></math>",
];

/// The LaTeX outputs of every code point of [`MARK_BLOCKS`] in each of
/// [`MARK_PLACES`].
fn mark_items() -> Result<Vec<Item>, Error> {
    let converter = Converter::new(Source::default(), Target::default())?;
    let mut workspace = Workspace::new();
    let mut items = Vec::new();
    for (first, last) in MARK_BLOCKS {
        for code in first..=last {
            for place in MARK_PLACES {
                let input = place.replace("{}", &format!("&#x{code:X};"));
                let output = converter.convert(&input, &mut workspace).output.to_owned();
                items.push(example(
                    format!("combining mark U+{code:04X}"),
                    &input,
                    &output,
                ));
            }
        }
    }
    Ok(items)
}

/// The text of a cell that is one code span.
fn code(cell: &str) -> Option<&str> {
    cell.strip_prefix('`')?.strip_suffix('`')
}

#[cfg(test)]
mod tests {
    use super::{Difference, STYLE_DOCUMENT, TOLERANCE, document_items};

    /// The document of the MathML output rules, whose examples are
    /// checked as those of [`STYLE_DOCUMENT`] are.
    const MATHML_DOCUMENT: &str = "docs/guide/13-mathml-output.md";
    use serde_json::json;

    /// Each example of the output documents shows what the converter
    /// writes for its input.
    #[test]
    fn style_examples_are_the_converter_output() {
        for (document, target) in [(STYLE_DOCUMENT, "latex"), (MATHML_DOCUMENT, "mathml")] {
            if let Err(error) = document_items(document, target) {
                panic!("{error}");
            }
        }
    }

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
