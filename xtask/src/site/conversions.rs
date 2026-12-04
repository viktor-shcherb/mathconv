//! The page of each conversion the engine offers, such as
//! `/mathml-to-latex/`, and the compact converter that these pages and the
//! home page share.
//!
//! The conversions are the rows of the coverage table, so a page exists
//! exactly for each conversion that is measured. Each needs a content
//! file, `site/conversions/<source>-to-<target>.md`: front matter with the
//! title, the meta description, the names of the formats and the examples
//! to show, then Markdown whose first paragraph is the lead. Lines that
//! hold only `{{examples}}`, `{{python}}` or `{{figures}}` receive the
//! worked examples, the Python usage and the measured figures, all
//! generated with the engine of the site.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::Error;
use crate::bench::grouped;
use crate::throughput::rounded;

use super::Context;
use super::engine::{Converted, Request};
use super::examples::{self, Example};
use super::markdown;
use super::template::{self, Page, Width, escape, root_of};

/// The placeholders a conversion page fills, each on a line of its own.
const SECTIONS: [&str; 3] = ["examples", "python", "figures"];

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
             <button type=\"button\" class=\"cp js-only\" data-copy-from=\"{id}-output\">copy</button></div>\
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
    let generated = [
        ("examples", worked_examples(site, conversion, &shown)?),
        ("python", python(site, conversion, &shown)?),
        ("figures", figures(site, conversion, &root)?),
    ];
    let mut body = String::new();
    let mut headings = Vec::new();
    let mut chunk = String::new();
    let mut link = |url: &str| content_link(site, url, &root);
    for line in conversion.body.lines() {
        if let Some((_, html)) = generated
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
    let mut outline = String::new();
    for heading in headings.iter().filter(|heading| heading.level == 2) {
        let _ = write!(
            outline,
            "<li><a href=\"#{}\">{}</a></li>",
            heading.id, heading.html
        );
    }
    let (source, target) = (&conversion.source, &conversion.target);
    let converted = site.figures.cell(source, target, "Fully converted")?;
    let speed = site.figures.speed(source, target)?;
    let main = format!(
        "<div class=\"page-head\"><h1>{title}</h1><p class=\"lede\">{lede}</p></div>\n\
         {widget}\
         <div class=\"with-aside\">\n<article class=\"prose\">\n{body}</article>\n\
         <aside class=\"aside\">\
         <div class=\"card\"><p class=\"card-h\">Install</p>{install}</div>\
         <div class=\"card\"><p class=\"card-h\">Measured</p><dl class=\"glance\">\
         <div><dt>Fully converted</dt><dd>{converted}</dd></div>\
         <div><dt>Typical formulas a second</dt><dd>about {rate}</dd></div></dl>\
         <a href=\"{root}benchmarks/\">All benchmarks</a></div>\
         <nav class=\"card\" aria-label=\"On this page\"><p class=\"card-h\">On this page</p><ul>{outline}</ul></nav>\
         </aside>\n</div>\n",
        title = escape(&conversion.title),
        lede = markdown::inline(&conversion.lede)?,
        install = super::install_line(&site.figures.install),
        rate = rounded(speed.typical_batch),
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
        width: Width::Read,
        section: path,
        head,
        main,
        indexed: true,
        article: true,
    })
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
        site.docs.source_link(root, url)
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

/// Python usage with the two shortest examples, and the outputs the
/// engine gives them.
fn python(site: &Context, conversion: &Conversion, shown: &[&Example]) -> Result<String, Error> {
    let mut short: Vec<&&Example> = shown.iter().collect();
    short.sort_by_key(|example| example.compact().len());
    let chosen: Vec<&Example> = short.into_iter().take(2).copied().collect();
    let target = &conversion.target;
    let requests: Vec<Request> = chosen
        .iter()
        .map(|example| Request::Convert {
            input: example.compact(),
            target: target.clone(),
            options: Value::Object(Map::new()),
        })
        .collect();
    let converted = site.engine.convert(&requests)?;
    let arguments = if conversion.source == "mathml" {
        format!("target=\"{target}\"")
    } else {
        format!("source=\"{}\", target=\"{target}\"", conversion.source)
    };
    let first = chosen.first().ok_or("no example")?;
    let mut single = format!(
        "import mathconv\n\n{source} = {}\nmathconv.convert({source}, {arguments})\n# {}\n",
        python_string(&first.compact()),
        python_string(&converted.first().ok_or("no conversion")?.output),
        source = conversion.source,
    );
    let mut batch = format!("converter = mathconv.Converter({arguments})\nformulas = [\n");
    for example in &chosen {
        let _ = writeln!(batch, "    {},", python_string(&example.compact()));
    }
    let outputs: Vec<String> = converted.iter().map(|c| python_string(&c.output)).collect();
    let _ = write!(
        batch,
        "]\nconverter.convert_batch(formulas)\n# [{}]\n",
        outputs.join(", ")
    );
    single.push('\n');
    single.push_str(&batch);
    Ok(format!(
        "<pre class=\"block\"><code class=\"language-python\">{}</code></pre>\n",
        super::highlight::highlight(&single, "python")
    ))
}

/// A Python string literal as `repr` writes it.
pub fn python_string(text: &str) -> String {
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
    let mut stats = String::new();
    for column in figures.measure_columns() {
        let value = figures.cell(source, target, column)?;
        if value != "-" {
            let _ = write!(
                stats,
                "<div class=\"stat\"><span class=\"stat-n\">{}</span><span>{}</span></div>",
                escape(value),
                escape(&lower_first(column))
            );
        }
    }
    let speed = figures.speed(source, target)?;
    let _ = write!(
        stats,
        "<div class=\"stat\"><span class=\"stat-n\">{}</span><span>typical formulas a second through \
         <code>convert_batch</code></span></div>\
         <div class=\"stat\"><span class=\"stat-n\">{}</span><span>in the Rust core</span></div>",
        grouped(speed.typical_batch),
        grouped(speed.typical_core)
    );
    let formulas = figures.cell(source, target, "Formulas")?;
    Ok(format!(
        "<div class=\"stats\">{stats}</div>\n<p>Coverage is measured on {formulas} formulas held out \
         for testing from the mathconv corpus, and speed on one core of {runner}, for mathconv {version}. \
         <a href=\"{root}benchmarks/\">Benchmarks</a> has every figure, and the documentation \
         describes <a href=\"{coverage}\">the corpus evaluation</a> and \
         <a href=\"{throughput}\">the speed measurement</a>.</p>\n",
        formulas = escape(formulas),
        runner = escape(&figures.throughput.runner),
        version = escape(&site.engine.version),
        coverage = site.docs.anchor(root, "corpus-evaluation")?,
        throughput = site.docs.anchor(root, "throughput")?,
    ))
}

/// A column name as the middle of a sentence writes it.
fn lower_first(text: &str) -> String {
    let mut characters = text.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(characters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_strings_are_written_as_repr_writes_them() {
        assert_eq!(python_string("\\frac{a}{b}"), "'\\\\frac{a}{b}'");
        assert_eq!(python_string("it's"), "\"it's\"");
        assert_eq!(python_string("'\""), "'\\'\"'");
        assert_eq!(python_string("a\nb"), "'a\\nb'");
    }

    #[test]
    fn content_files_need_their_sections() {
        let text = "---\ntitle: A to B\ndescription: D\ninput: A\noutput: B\nexamples: x y\n---\n\
                    Lead.\n\n## Examples\n\n{{examples}}\n\n{{python}}\n\n{{figures}}\n";
        let conversion = parse("a", "b", text).unwrap();
        assert_eq!(conversion.path(), "a-to-b/");
        assert_eq!(conversion.lede, "Lead.");
        assert_eq!(conversion.examples, ["x", "y"]);
        assert!(parse("a", "b", &text.replace("{{python}}", "")).is_err());
        assert!(parse("a", "b", &text.replace("examples: x y", "examples: x")).is_err());
    }
}
