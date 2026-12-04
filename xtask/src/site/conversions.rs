//! The page of each conversion the engine offers, such as
//! `/mathml-to-latex/`, and the compact converter that these pages and the
//! home page share.
//!
//! The conversions are the rows of the coverage table, so a page exists
//! exactly for each conversion that is measured. Each needs a content
//! file, `site/conversions/<source>-to-<target>.md`: front matter with the
//! title, the meta description, the names of the formats, the
//! documentation page of the output style and the examples to show, then
//! Markdown whose first paragraph is the lead. Lines that
//! hold only `{{examples}}`, `{{python}}`, `{{javascript}}` or
//! `{{figures}}` receive the worked examples, the Python usage, the
//! JavaScript section and the measured figures, all generated with the
//! engine of the site. The JavaScript section, with its heading, appears
//! only when the release the site runs ships the npm package.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::Error;
use crate::bench::grouped;

use super::Context;
use super::engine::{Converted, Request};
use super::examples::{self, Example};
use super::markdown;
use super::template::{self, Icon, Index, Page, Width, escape, root_of};

/// The placeholders a conversion page fills, each on a line of its own.
const SECTIONS: [&str; 4] = ["examples", "python", "javascript", "figures"];

pub struct Conversion {
    pub source: String,
    pub target: String,
    pub title: String,
    pub description: String,
    /// The names of the formats as readers write them, such as `LaTeX`.
    pub input: String,
    pub output: String,
    /// The examples, by slug; the first fills the converter.
    pub examples: Vec<String>,
    /// The documentation page of the output style, by its path in the
    /// repository.
    pub style: String,
    /// The lead paragraph and the rest of the content, as Markdown.
    lede: String,
    body: String,
}

impl Conversion {
    pub fn path(&self) -> String {
        format!("{}-to-{}/", self.source, self.target)
    }
}

/// Reads the content file of each measured conversion from `directory`;
/// fails on a missing one and on a file for a conversion that is not
/// measured.
pub fn load(directory: &Path, measured: &[(String, String)]) -> Result<Vec<Conversion>, Error> {
    let mut conversions = Vec::new();
    for (source, target) in measured {
        let name = format!("{source}-to-{target}.md");
        let text = fs::read_to_string(directory.join(&name)).map_err(|error| {
            format!("site/conversions/{name}: the conversion {source} to {target} needs its page: {error}")
        })?;
        conversions.push(
            parse(source, target, &text)
                .map_err(|error| format!("site/conversions/{name}: {error}"))?,
        );
    }
    for entry in fs::read_dir(directory)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if !conversions
            .iter()
            .any(|c| format!("{}-to-{}.md", c.source, c.target) == name)
        {
            return Err(format!(
                "site/conversions/{name}: no such conversion in the coverage table of the engine"
            )
            .into());
        }
    }
    Ok(conversions)
}

fn parse(source: &str, target: &str, text: &str) -> Result<Conversion, Error> {
    let rest = text
        .strip_prefix("---\n")
        .ok_or("the file starts with front matter")?;
    let (front, body) = rest.split_once("\n---\n").ok_or("unclosed front matter")?;
    let fields = template::fields(front, "front matter")?;
    let field = |key: &str| {
        fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| format!("no `{key}` in the front matter"))
    };
    let body = body.trim_start();
    let (lede, body) = body.split_once("\n\n").unwrap_or((body, ""));
    if lede.starts_with('#') {
        return Err("the content starts with its lead paragraph".into());
    }
    for section in SECTIONS {
        if !body
            .lines()
            .any(|line| line == format!("{{{{{section}}}}}"))
        {
            return Err(format!("the content has no line {{{{{section}}}}}").into());
        }
    }
    let examples: Vec<String> = field("examples")?
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if examples.len() < 2 {
        return Err("name at least two examples".into());
    }
    Ok(Conversion {
        source: source.to_owned(),
        target: target.to_owned(),
        title: field("title")?,
        description: field("description")?,
        input: field("input")?,
        output: field("output")?,
        style: field("style")?,
        examples,
        lede: lede.to_owned(),
        body: body.to_owned(),
    })
}

/// A request to convert an example to `target`, with the example's
/// options other than the target.
pub fn request(example: &Example, target: &str) -> Request {
    let mut options = Map::new();
    for (key, value) in &example.options {
        if key != "target" {
            options.insert(key.clone(), value.clone());
        }
    }
    Request::Convert {
        input: example.mathml.clone(),
        target: target.to_owned(),
        options: Value::Object(options),
    }
}

/// The compact converter, filled with the first of `shown` converted at
/// build time, with a button for each of them.
pub struct Widget<'a> {
    pub id: &'a str,
    pub heading: &'a str,
    pub target: &'a str,
    pub input: &'a str,
    pub output: &'a str,
    pub shown: Vec<&'a Example>,
}

impl Widget<'_> {
    pub fn html(&self, site: &Context, root: &str) -> Result<String, Error> {
        let first = self
            .shown
            .first()
            .ok_or("a converter shows at least one example")?;
        let converted = site
            .engine
            .convert(&[request(first, self.target)])?
            .pop()
            .ok_or("no conversion")?;
        let id = self.id;
        let mut chips = String::new();
        for (index, example) in self.shown.iter().enumerate() {
            let _ = write!(
                chips,
                "<button type=\"button\" data-example=\"{}\" aria-pressed=\"{}\">{}</button>",
                escape(&example.slug),
                index == 0,
                escape(&example.name)
            );
        }
        let rendered = if self.target == "latex" {
            let html = site
                .engine
                .katex(&[(converted.output.clone(), converted.display)])?
                .pop()
                .unwrap_or_default();
            format!(
                "<div class=\"math\" role=\"img\" aria-label=\"The LaTeX output as KaTeX draws it\">{html}</div>"
            )
        } else {
            String::new()
        };
        let (class, state) = status(&converted);
        Ok(format!(
            "<section class=\"mini\" data-converter data-target=\"{target}\" aria-labelledby=\"{id}-title\">\n\
             <div class=\"mini-head\"><h2 id=\"{id}-title\">{heading}</h2>\
             <div class=\"chips js-only\" role=\"group\" aria-label=\"Examples\">{chips}</div></div>\n\
             <div class=\"mini-panes\">\n\
             <div class=\"pane\"><label class=\"ch\" for=\"{id}-input\">Input · {input}</label>\
             <textarea id=\"{id}-input\" spellcheck=\"false\" autocapitalize=\"off\" autocomplete=\"off\" wrap=\"off\">{mathml}</textarea></div>\n\
             <div class=\"pane\"><div class=\"ch\"><span>Output · {output}</span>\
             {copy}</div>\
             <pre class=\"outc\" id=\"{id}-output\" aria-live=\"polite\">{result}</pre>{rendered}</div>\n\
             </div>\n\
             <div class=\"mini-foot\"><span data-status class=\"{class}\">{state}</span>\
             <a data-open href=\"{root}playground/\">Open in the playground</a></div>\n\
             </section>\n",
            target = escape(self.target),
            heading = escape(self.heading),
            input = escape(self.input),
            output = escape(self.output),
            mathml = escape(&first.mathml),
            result = escape(&converted.output),
            copy = template::icon_button(
                Icon::Copy,
                "Copy",
                &format!("data-copy-from=\"{id}-output\"")
            ),
        ))
    }
}

/// The class and the text of a result's status.
fn status(converted: &Converted) -> (&'static str, String) {
    match converted.fallbacks.len() {
        0 => ("ok", "● fully converted".to_owned()),
        1 => ("partial", "● 1 fallback".to_owned()),
        count => ("partial", format!("● {count} fallbacks")),
    }
}

/// The page of a conversion.
pub fn page(site: &Context, conversion: &Conversion) -> Result<Page, Error> {
    let path = conversion.path();
    let root = root_of(&path);
    let shown: Vec<&Example> = conversion
        .examples
        .iter()
        .map(|slug| examples::find(&site.examples, slug))
        .collect::<Result<_, _>>()?;
    let widget = Widget {
        id: "try",
        heading: &format!("Convert {} to {}", conversion.input, conversion.output),
        target: &conversion.target,
        input: &conversion.input,
        output: &conversion.output,
        shown: shown.clone(),
    }
    .html(site, &root)?;
    let (body, headings) = article(site, conversion, &shown, &root)?;
    let main = template::frame(
        "Conversions",
        &navigation(site, conversion, &root)?,
        &template::outline(&headings, 2),
        &format!(
            "<h1>{title}</h1>\n<p class=\"lede\">{lede}</p>\n{widget}{body}",
            title = escape(&conversion.title),
            lede = markdown::inline(&conversion.lede)?,
        ),
    );
    let url = format!("{}{path}", site.url);
    let head = format!(
        "<link rel=\"stylesheet\" href=\"{root}vendor/katex/katex.min.css\">\n\
         <script type=\"module\" src=\"{root}converter.js\"></script>\n{}",
        template::structured_data(&serde_json::json!({
            "@context": "https://schema.org",
            "@type": "TechArticle",
            "headline": conversion.title,
            "description": conversion.description,
            "url": url,
            "inLanguage": "en",
            "about": {"@type": "SoftwareApplication", "name": "mathconv", "url": site.url},
        }))
    );
    Ok(Page {
        path: path.clone(),
        title: format!("{} · mathconv", conversion.title),
        description: conversion.description.clone(),
        width: Width::Frame,
        section: path,
        head,
        main,
        index: Index::Listed,
        versions: None,
        article: true,
    })
}

/// The side navigation of a conversion page: every conversion, with this
/// one marked, and the pages of the site about this one.
fn navigation(site: &Context, conversion: &Conversion, root: &str) -> Result<String, Error> {
    let mut html = String::from(
        "<nav class=\"side-nav\" aria-label=\"Conversions\"><p class=\"side-nav-h\">Conversions</p><ul>",
    );
    for other in &site.conversions {
        let marked = if other.path() == conversion.path() {
            " aria-current=\"page\""
        } else {
            ""
        };
        let _ = write!(
            html,
            "<li><a href=\"{root}{}\"{marked}>{}</a></li>",
            other.path(),
            escape(&other.title)
        );
    }
    let docs = &site.library.latest().docs;
    let mut related = Vec::new();
    for source in [conversion.style.as_str(), "docs/guide/04-options.md"] {
        let page = docs
            .pages()
            .find(|page| page.source == source)
            .ok_or_else(|| format!("{source} is no page of the documentation"))?;
        related.push((format!("{root}{}", page.path), page.title.clone()));
    }
    related.push((
        format!("{root}benchmarks/#coverage"),
        "Coverage and speed".to_owned(),
    ));
    related.push((format!("{root}playground/"), "Playground".to_owned()));
    let _ = write!(
        html,
        "</ul><p class=\"side-nav-h\">{} output</p><ul>",
        escape(&conversion.output)
    );
    for (href, title) in related {
        let _ = write!(html, "<li><a href=\"{href}\">{}</a></li>", escape(&title));
    }
    html.push_str("</ul></nav>");
    Ok(html)
}

/// The article of a conversion page: its content with the generated
/// sections in place, and its headings.
fn article(
    site: &Context,
    conversion: &Conversion,
    shown: &[&Example],
    root: &str,
) -> Result<(String, Vec<markdown::Heading>), Error> {
    let samples = Samples::new(site, conversion, shown)?;
    let generated = [
        ("examples", worked_examples(site, conversion, shown)?),
        ("python", samples.python()?),
        ("figures", figures(site, conversion, root)?),
    ];
    // The JavaScript section is Markdown, with its own heading.
    let javascript = match &site.engine.npm {
        Some(package) => samples.javascript(package)?,
        None => String::new(),
    };
    let mut body = String::new();
    let mut headings = Vec::new();
    let mut chunk = String::new();
    let mut link = |url: &str| content_link(site, url, root);
    for line in conversion.body.lines() {
        if line == "{{javascript}}" {
            chunk.push_str(&javascript);
        } else if let Some((_, html)) = generated
            .iter()
            .find(|(name, _)| line == format!("{{{{{name}}}}}"))
        {
            let rendered = markdown::render(&chunk, &mut link)?;
            body.push_str(&rendered.html);
            headings.extend(rendered.headings);
            body.push_str(html);
            chunk.clear();
        } else {
            chunk.push_str(line);
            chunk.push('\n');
        }
    }
    let rendered = markdown::render(&chunk, &mut link)?;
    body.push_str(&rendered.html);
    headings.extend(rendered.headings);
    Ok((body, headings))
}

/// A link of the content from the page: a documentation file by its path
/// in the repository, such as `docs/guide/04-options.md`, or a page of the
/// site by its address from the site root, such as `playground/`.
fn content_link(site: &Context, url: &str, root: &str) -> Result<String, Error> {
    if url.contains(':') || url.starts_with('#') {
        Ok(url.to_owned())
    } else if url.starts_with("docs/")
        && url
            .split('#')
            .next()
            .is_some_and(|path| Path::new(path).extension().is_some_and(|e| e == "md"))
    {
        site.library.latest().docs.source_link(root, url)
    } else {
        Ok(format!("{root}{url}"))
    }
}

/// The worked examples: each input, its output, and for LaTeX the output
/// as KaTeX draws it.
fn worked_examples(
    site: &Context,
    conversion: &Conversion,
    shown: &[&Example],
) -> Result<String, Error> {
    let target = &conversion.target;
    let requests: Vec<Request> = shown
        .iter()
        .map(|example| request(example, target))
        .collect();
    let converted = site.engine.convert(&requests)?;
    let rendered = if target == "latex" {
        site.engine.katex(
            &converted
                .iter()
                .map(|c| (c.output.clone(), c.display))
                .collect::<Vec<_>>(),
        )?
    } else {
        Vec::new()
    };
    let mut html = String::new();
    for (index, (example, result)) in shown.iter().zip(&converted).enumerate() {
        let drawing = rendered.get(index).map_or_else(String::new, |html| {
            format!(
                "<div class=\"math\" role=\"img\" aria-label=\"{} as KaTeX draws it\">{html}</div>",
                escape(&example.name)
            )
        });
        let (class, state) = status(result);
        let _ = write!(
            html,
            "<figure class=\"worked\">\n<figcaption>{name} <span class=\"{class}\">{state}</span></figcaption>\n\
             <div class=\"example-io\">\
             <div><p class=\"ch\">{input}</p>{code}</div>\
             <div><p class=\"ch\">{output}</p><pre class=\"block out\"><code>{result}</code></pre>{drawing}</div>\
             </div>\n</figure>\n",
            name = escape(&example.name),
            input = escape(&conversion.input),
            output = escape(&conversion.output),
            code = markdown::code_block(&example.mathml, "xml"),
            result = escape(&result.output),
        );
    }
    Ok(html)
}

/// The two shortest examples of a page on one line each, with the outputs
/// the engine gives them, for the code samples.
struct Samples<'a> {
    inputs: Vec<String>,
    outputs: Vec<String>,
    conversion: &'a Conversion,
}

impl<'a> Samples<'a> {
    fn new(site: &Context, conversion: &'a Conversion, shown: &[&Example]) -> Result<Self, Error> {
        let mut short: Vec<String> = shown.iter().map(|example| example.compact()).collect();
        short.sort_by_key(String::len);
        short.truncate(2);
        let requests: Vec<Request> = short
            .iter()
            .map(|input| Request::Convert {
                input: input.clone(),
                target: conversion.target.clone(),
                options: Value::Object(Map::new()),
            })
            .collect();
        let outputs = site
            .engine
            .convert(&requests)?
            .into_iter()
            .map(|converted| converted.output)
            .collect();
        Ok(Samples {
            inputs: short,
            outputs,
            conversion,
        })
    }

    fn first(&self) -> Result<(&str, &str), Error> {
        Ok((
            self.inputs.first().ok_or("no example")?,
            self.outputs.first().ok_or("no conversion")?,
        ))
    }

    /// Python usage: one formula, then a batch.
    fn python(&self) -> Result<String, Error> {
        let (source, target) = (&self.conversion.source, &self.conversion.target);
        let arguments = if source == "mathml" {
            format!("target=\"{target}\"")
        } else {
            format!("source=\"{source}\", target=\"{target}\"")
        };
        let (input, output) = self.first()?;
        let mut code = format!(
            "import mathconv\n\n{source} = {}\nmathconv.convert({source}, {arguments})\n# {}\n\n\
             converter = mathconv.Converter({arguments})\nformulas = [\n",
            string_literal(input),
            string_literal(output),
        );
        for input in &self.inputs {
            let _ = writeln!(code, "    {},", string_literal(input));
        }
        let outputs: Vec<String> = self.outputs.iter().map(|o| string_literal(o)).collect();
        let _ = write!(
            code,
            "]\nconverter.convert_batch(formulas)\n# [{}]\n",
            outputs.join(", ")
        );
        Ok(markdown::code_block(&code, "python"))
    }

    /// JavaScript usage with the npm package `package`, as Markdown with
    /// its heading, since the section exists only when the release ships
    /// the package.
    fn javascript(&self, package: &str) -> Result<String, Error> {
        let (source, target) = (&self.conversion.source, &self.conversion.target);
        let options = if source == "mathml" {
            format!("{{ target: \"{target}\" }}")
        } else {
            format!("{{ source: \"{source}\", target: \"{target}\" }}")
        };
        let (input, output) = self.first()?;
        let mut code = format!(
            "import {{ Converter, convert }} from \"{package}\";\n\n\
             const {source} = {};\nconvert({source}, {options});\n// {}\n\n\
             const converter = new Converter({options});\nconverter.convertBatch([\n",
            string_literal(input),
            string_literal(output),
        );
        for input in &self.inputs {
            let _ = writeln!(code, "  {},", string_literal(input));
        }
        let outputs: Vec<String> = self.outputs.iter().map(|o| string_literal(o)).collect();
        let _ = writeln!(code, "]);\n// [{}]", outputs.join(", "));
        Ok(format!(
            "## In JavaScript\n\n\
             The npm package [`{package}`](https://www.npmjs.com/package/{package}) is the same \
             engine compiled to WebAssembly, with the options of the Python package. It works in \
             Node.js 22.12 and later, Deno 2.9 and later, bundlers such as webpack, Vite and \
             esbuild, and browsers that load ES modules. Deno needs permission to read the \
             package's `.wasm` file, granted with `--allow-read`. Node.js and Deno load the module \
             when the package is imported; elsewhere, call `await init()` once before the first \
             conversion.\n\n\
             ```sh\nnpm install {package}\n```\n\n```js\n{code}```\n\n\
             The [JavaScript API reference](docs/guide/03-javascript-api.md) covers loading the \
             module and every call.\n\n"
        ))
    }
}

/// A string literal as Python's `repr` writes it, which JavaScript reads
/// as the same string.
pub fn string_literal(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => {
                let _ = write!(out, "\\x{:02x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// The measured coverage and speed of a conversion.
fn figures(site: &Context, conversion: &Conversion, root: &str) -> Result<String, Error> {
    let (source, target) = (&conversion.source, &conversion.target);
    let figures = &site.figures;
    let formulas = figures.cell(source, target, "Formulas")?;
    let mut stats = String::new();
    for column in figures.measure_columns() {
        let value = figures.cell(source, target, column)?;
        if value != "-" {
            stats.push_str(&template::stat(
                &escape(column),
                value,
                &format!("of {} formulas", escape(formulas)),
                None,
            ));
        }
    }
    let speed = figures.speed(source, target)?;
    let mut rates = template::stat(
        "Speed, <code>convert_batch</code>",
        &grouped(speed.typical_batch),
        "typical formulas a second",
        None,
    );
    rates.push_str(&template::stat(
        "Speed, Rust core",
        &grouped(speed.typical_core),
        "typical formulas a second",
        None,
    ));
    Ok(format!(
        "<ul class=\"stats\">{stats}</ul>\n<ul class=\"stats\">{rates}</ul>\n<p>Coverage is measured on {formulas} formulas held out \
         for testing from the mathconv corpus, and speed on one core of {runner}, for mathconv {version}. \
         <a href=\"{root}benchmarks/\">Benchmarks</a> has every figure, and the documentation \
         describes <a href=\"{coverage}\">the corpus evaluation</a> and \
         <a href=\"{throughput}\">the speed measurement</a>.</p>\n",
        formulas = escape(formulas),
        runner = escape(&figures.throughput.runner),
        version = escape(&site.engine.version),
        coverage = site
            .library
            .latest()
            .docs
            .anchor(root, "corpus-evaluation")?,
        throughput = site.library.latest().docs.anchor(root, "throughput")?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_literals_are_written_as_repr_writes_them() {
        assert_eq!(string_literal("\\frac{a}{b}"), "'\\\\frac{a}{b}'");
        assert_eq!(string_literal("it's"), "\"it's\"");
        assert_eq!(string_literal("'\""), "'\\'\"'");
        assert_eq!(string_literal("a\nb"), "'a\\nb'");
    }

    #[test]
    fn content_files_need_their_sections() {
        let text = "---\ntitle: A to B\ndescription: D\ninput: A\noutput: B\nstyle: s.md\nexamples: x y\n---\n\
                    Lead.\n\n## Examples\n\n{{examples}}\n\n{{python}}\n\n{{javascript}}\n\n{{figures}}\n";
        let conversion = parse("a", "b", text).unwrap();
        assert_eq!(conversion.path(), "a-to-b/");
        assert_eq!(conversion.lede, "Lead.");
        assert_eq!(conversion.examples, ["x", "y"]);
        assert!(parse("a", "b", &text.replace("{{python}}", "")).is_err());
        assert!(parse("a", "b", &text.replace("examples: x y", "examples: x")).is_err());
    }
}
