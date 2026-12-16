//! `cargo xtask site`: builds the website into `target/site`.
//!
//! The site is generated from `site/`: the shared layout
//! `site/layout.html`, the authored pages of `site/pages/`, a page for each
//! conversion from `site/conversions/`, the documentation of every release
//! and of the working tree as [`versions`] describes, the
//! example formulas of `site/examples/`, and the files of `site/assets/`,
//! which are copied as they are. The engine the site runs, its
//! WebAssembly build in `pkg/`, and the figures the site states come from
//! the release named in `site/engine-release`, as [`engine`] describes.
//! KaTeX, MathJax and MathJax's font are copied into `vendor/` from the
//! render check's pinned packages. The build ends by checking every
//! internal link of the result. With `--serve`, the built site is also
//! served on a local port.

mod conversions;
mod docs;
mod engine;
mod examples;
mod figures;
mod highlight;
mod links;
mod markdown;
mod serve;
mod template;
mod versions;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::bench::grouped;
use crate::throughput::rounded;
use crate::{Error, root};

pub use engine::Choice;

use conversions::{Conversion, Widget};
use engine::Engine;
use examples::Example;
use figures::Figures;
use template::{Icon, Index, Page, Width, escape, filled};
use versions::Library;

/// Where the site is built, relative to the repository root.
const OUT: &str = "target/site";
const SOURCE: &str = "site";
/// The file that names the release the site runs.
pub const PIN: &str = "site/engine-release";
/// The installed packages of the render check, with the pinned renderers.
const MODULES: &str = "tools/render-check/node_modules";
pub const REPOSITORY: &str = "https://github.com/viktor-shcherb/mathconv";
/// The published corpus that coverage is measured on.
pub const CORPUS: &str = "https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus";
const PORT: u16 = 8000;

/// Files copied from the render check's packages: source and destination
/// under `vendor/`. A directory is copied whole.
const VENDORED: &[(&str, &str)] = &[
    ("katex/dist/katex.min.js", "katex/katex.min.js"),
    ("katex/dist/katex.min.css", "katex/katex.min.css"),
    ("katex/LICENSE", "katex/LICENSE"),
    ("@mathjax/src/bundle/tex-chtml.js", "mathjax/tex-chtml.js"),
    (
        "@mathjax/src/bundle/input/tex/extensions",
        "mathjax/input/tex/extensions",
    ),
    ("@mathjax/src/bundle/ui/safe.js", "mathjax/ui/safe.js"),
    ("@mathjax/src/LICENSE", "mathjax/LICENSE"),
    (
        "@mathjax/mathjax-newcm-font/chtml",
        "mathjax-newcm-font/chtml",
    ),
];

const USAGE: &str = "usage: cargo xtask site [--working-tree] [--serve [port]]";

/// `cargo xtask site [--working-tree] [--serve [port]]`.
pub fn run(arguments: &[String]) -> Result<(), Error> {
    let mut choice = Choice::Pinned;
    let mut port = None;
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--working-tree" => choice = Choice::WorkingTree,
            "--serve" => {
                port = Some(PORT);
                if let Some(next) = rest.as_slice().first()
                    && !next.starts_with("--")
                {
                    port = Some(next.parse()?);
                    rest.next();
                }
            }
            _ => return Err(USAGE.into()),
        }
    }
    let out = build(choice)?;
    match port {
        Some(port) => serve::serve(&out, port),
        None => Ok(()),
    }
}

/// What the pages are made from.
pub struct Context {
    /// The address of the site, ending in `/`.
    pub url: String,
    /// The repository root.
    pub root: PathBuf,
    pub engine: Engine,
    pub figures: Figures,
    pub examples: Vec<Example>,
    pub conversions: Vec<Conversion>,
    /// The documentation of every release and of the working tree.
    pub library: Library,
    layout: String,
    logo: String,
}

impl Context {
    /// The formats the conversions read and write, as a sentence says it:
    /// `from LaTeX and MathML to LaTeX, MathML and text`.
    pub fn formats(&self) -> String {
        let names = |formats: Vec<conversions::Format<'_>>| {
            conversions::sentence(&formats.iter().map(|(_, name)| *name).collect::<Vec<_>>())
        };
        format!(
            "from {} to {}",
            names(conversions::inputs(&self.conversions)),
            names(conversions::outputs(&self.conversions))
        )
    }
}

/// Builds the site with the chosen engine and returns its directory. This
/// is the `site` step of `cargo xtask check`, which also tests the
/// WebAssembly module.
pub fn build(choice: Choice) -> Result<PathBuf, Error> {
    let root = root();
    let source = root.join(SOURCE);
    let out = root.join(OUT);
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    fs::create_dir_all(&out)?;
    let engine = Engine::build(choice, &out.join("pkg"))?;
    copy_tree(&source.join("assets"), &out)?;
    fs::copy(root.join("NOTICE"), out.join("NOTICE.txt"))?;
    vendor(&out.join("vendor"))?;

    let figures = Figures::read(&engine.tree)?;
    let measured = figures.conversions()?;
    let conversions = conversions::load(&source.join("conversions"), &measured)?;
    // The examples of the source formats that the engine reads.
    let mut examples = examples::load(&source.join("examples"))?;
    examples.retain(|example| measured.iter().any(|(from, _)| from == example.source));
    fs::write(out.join("examples.js"), examples::module(&examples))?;
    let cname = fs::read_to_string(source.join("assets/CNAME"))?;
    let site = Context {
        url: format!("https://{}/", cname.trim()),
        library: versions::load(
            &engine::pinned_tag()?,
            &root,
            &git_commit(&root)?,
            choice == Choice::Pinned,
        )?,
        root,
        engine,
        figures,
        examples,
        conversions,
        layout: fs::read_to_string(source.join("layout.html"))?,
        logo: logo(&source)?,
    };

    let mut pages = vec![home(&site)?, playground(&site)?, conversions::index(&site)?];
    for conversion in conversions::ordered(&site.conversions) {
        pages.push(conversions::page(&site, conversion)?);
    }
    pages.push(benchmarks(&site)?);
    pages.extend(site.library.render(&site.url)?);
    pages.push(not_found(&site)?);
    for page in &pages {
        let file = out.join(page.file());
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(file, template::render(&site, page)?)?;
    }
    fs::write(out.join("sitemap.xml"), sitemap(&site, &pages))?;
    fs::write(out.join("llms.txt"), llms(&site, &pages)?)?;
    let readme = fs::read_to_string(site.root.join("README.md"))?;
    links::check(&out, &site.url, &readme)?;
    eprintln!("site: built {} pages into {}", pages.len(), out.display());
    Ok(out)
}

/// An authored page of `site/pages/`, with its placeholders filled.
fn authored(name: &str, fill: &[(&str, String)]) -> Result<template::Authored, Error> {
    let source = format!("site/pages/{name}");
    let text = fs::read_to_string(root().join(&source))?;
    let mut page = template::authored(&text, &source)?;
    page.body = filled(&page.body, fill, &source)?;
    Ok(page)
}

/// The install command with its copy button. A narrow column wraps the
/// command between its words, never inside one.
fn install_line(command: &str) -> String {
    let words: Vec<String> = command
        .split_whitespace()
        .map(|word| format!("<span>{}</span>", escape(word)))
        .collect();
    format!(
        "<div class=\"inst\"><span class=\"p\" aria-hidden=\"true\">$</span><code>{}</code>{}</div>",
        words.join(" "),
        template::icon_button(
            Icon::Copy,
            "Copy",
            &format!("data-copy=\"{}\"", escape(command))
        )
    )
}

/// The install commands of the packages the release ships: the Python
/// package, and the npm package when there is one.
fn install_lines(site: &Context) -> String {
    let mut html = install_line(&site.figures.install);
    if let Some(package) = &site.engine.npm {
        html.push_str(&install_line(&format!("npm install {package}")));
    }
    format!("<div class=\"insts\">{html}</div>")
}

/// The usage samples of the home page: the README's first Python example,
/// and, when the release ships the npm package, the same conversions in
/// JavaScript, behind a switch that needs no script.
fn usage(site: &Context) -> Result<String, Error> {
    let python = markdown::code_block(
        site.figures
            .usage
            .first()
            .ok_or("the README has no usage example")?,
        "python",
    );
    let Some(package) = &site.engine.npm else {
        return Ok(python);
    };
    let first = site.examples.first().ok_or("no examples")?;
    let input = first.compact();
    let requests: Vec<engine::Request> = ["latex", "text"]
        .into_iter()
        .map(|target| engine::Request::Convert {
            input: input.clone(),
            source: first.source.to_owned(),
            target: target.to_owned(),
            options: serde_json::Value::Object(serde_json::Map::new()),
        })
        .collect();
    let outputs = site.engine.convert(&requests)?;
    let output = |index: usize| {
        outputs.get(index).map_or_else(String::new, |converted| {
            conversions::string_literal(&converted.output)
        })
    };
    let javascript = markdown::code_block(
        &format!(
            "import {{ convert }} from \"{package}\";\n\nconst mathml = {};\nconvert(mathml);\n// {}\n\
             convert(mathml, {{ target: \"text\" }});\n// {}\n",
            conversions::string_literal(&input),
            output(0),
            output(1)
        ),
        "js",
    );
    Ok(format!(
        "<div class=\"langs\">\
         <input type=\"radio\" name=\"lang\" id=\"lang-python\" checked>\
         <label for=\"lang-python\">Python</label>\
         <input type=\"radio\" name=\"lang\" id=\"lang-javascript\">\
         <label for=\"lang-javascript\">JavaScript</label>\
         <div class=\"lang lang-python\">{python}</div>\
         <div class=\"lang lang-javascript\">{javascript}</div></div>"
    ))
}

fn home(site: &Context) -> Result<Page, Error> {
    let source = template::authored(
        &fs::read_to_string(root().join("site/pages/home.html"))?,
        "site/pages/home.html",
    )?;
    let shown: Vec<&Example> = source
        .field("examples")
        .ok_or("site/pages/home.html: no `examples` in the metadata")?
        .split_whitespace()
        .map(|slug| examples::find(&site.examples, slug))
        .collect::<Result<_, _>>()?;
    let converter = Widget {
        id: "try",
        heading: "Try it",
        source: "mathml",
        target: "latex",
        input: "MathML",
        output: "LaTeX",
        shown,
    }
    .html(site, "")?;
    let fill = [
        ("install", install_lines(site)),
        ("converter", converter),
        ("facts", facts(site)?),
        ("conversions", conversions::matrix(site, "")?),
        ("usage", usage(site)?),
        ("links", project_links(site)),
    ];
    let body = filled(&source.body, &fill, "site/pages/home.html")?;
    let head = format!(
        "<link rel=\"stylesheet\" href=\"vendor/katex/katex.min.css\">\n\
         <script type=\"module\" src=\"converter.js\"></script>\n{}",
        template::structured_data(&serde_json::json!({
            "@context": "https://schema.org",
            "@graph": [
                {
                    "@type": "SoftwareApplication",
                    "name": "mathconv",
                    "url": site.url,
                    "description": source.description,
                    "applicationCategory": "DeveloperApplication",
                    "operatingSystem": "Linux, macOS, Windows",
                    "softwareVersion": site.engine.version,
                    "license": "https://opensource.org/licenses/MIT",
                    "downloadUrl": "https://pypi.org/project/mathconv/",
                    "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
                },
                {
                    "@type": "SoftwareSourceCode",
                    "name": "mathconv",
                    "codeRepository": REPOSITORY,
                    "programmingLanguage": ["Rust", "Python"],
                    "license": "https://opensource.org/licenses/MIT",
                },
            ],
        }))
    );
    Ok(Page {
        path: String::new(),
        title: source.title,
        description: source.description,
        width: source.width,
        section: String::new(),
        head,
        main: body,
        index: Index::Listed,
        navigation: None,
        article: false,
    })
}

/// The links of the home page to the project's places: the repository,
/// the Python package, and the npm package when the release ships one.
fn project_links(site: &Context) -> String {
    let mut html = template::icon_link(REPOSITORY, Icon::GitHub, "Source on ", "GitHub");
    html.push_str(&template::icon_link(
        "https://pypi.org/project/mathconv/",
        Icon::PyPi,
        "mathconv on ",
        "PyPI",
    ));
    if let Some(package) = &site.engine.npm {
        html.push_str(&template::icon_link(
            &format!("https://www.npmjs.com/package/{package}"),
            Icon::Npm,
            &format!("{package} on "),
            "npm",
        ));
    }
    html
}

/// The headline figures of the home page, each linking to what backs it.
fn facts(site: &Context) -> Result<String, Error> {
    let figures = &site.figures;
    let latex = |column| figures.cell("mathml", "latex", column);
    let (katex, mathjax) = (latex("Accepted by KaTeX")?, latex("Accepted by MathJax")?);
    let renders = if katex == mathjax {
        format!("{katex} render in KaTeX and MathJax")
    } else {
        format!("{katex} render in KaTeX, {mathjax} in MathJax")
    };
    let speed = figures.speed("mathml", "latex")?;
    let kilobytes = site.engine.gzipped.div_ceil(1000);
    let converted = latex("Fully converted")?;
    let formulas = latex("Formulas")?;
    Ok([
        template::stat(
            "Coverage",
            converted,
            &format!(
                "of {} held-out formulas fully converted to LaTeX; {}",
                escape(formulas),
                escape(&renders)
            ),
            Some("benchmarks/#coverage"),
        ),
        template::stat(
            "Speed",
            &rounded(speed.typical_batch),
            "typical formulas a second through <code>convert_batch</code>, on one core",
            Some("benchmarks/#throughput"),
        ),
        template::stat(
            "Size",
            &format!("{kilobytes} kB"),
            "the whole converter as gzipped WebAssembly, running in the playground",
            Some("playground/"),
        ),
        template::stat(
            "Licence",
            "MIT",
            "open source, a Rust core with Python wheels for Linux, macOS and Windows",
            Some(&format!("{REPOSITORY}/blob/main/LICENSE")),
        ),
    ]
    .concat())
}

fn playground(site: &Context) -> Result<Page, Error> {
    let first = site.examples.first().ok_or("no examples")?;
    let converted = site
        .engine
        .convert(&[conversions::request(first, "latex")])?
        .pop()
        .ok_or("no conversion")?;
    let rendered = site
        .engine
        .katex(&[(converted.output.clone(), converted.display)])?
        .pop()
        .unwrap_or_default();
    let mut options = String::new();
    for example in &site.examples {
        let _ = write!(
            options,
            "<option value=\"{}\">{}</option>",
            escape(&example.slug),
            escape(&example.name)
        );
    }
    // A choice of source format when the engine reads more than one.
    let mut sources: Vec<&str> = site
        .conversions
        .iter()
        .map(|conversion| conversion.source.as_str())
        .collect();
    sources.dedup();
    let choice = if sources.len() > 1 {
        let mut radios = String::new();
        for (index, source) in sources.iter().enumerate() {
            let _ = write!(
                radios,
                "<label><input type=\"radio\" name=\"source\" value=\"{source}\"{checked}><span>{source}</span></label>",
                source = escape(source),
                checked = if index == 0 { " checked" } else { "" }
            );
        }
        format!(
            "<fieldset class=\"opt-group\">\n      <legend>source</legend>\n      <div class=\"opt\">{radios}</div>\n    </fieldset>"
        )
    } else {
        String::new()
    };
    let page = authored(
        "playground.html",
        &[
            ("root", "../".to_owned()),
            ("input", escape(&first.input)),
            ("sources", choice),
            ("output", escape(&converted.output)),
            ("rendered", rendered),
            ("examples", options),
            (
                "share",
                template::icon_button(Icon::Link, "Copy a link to this conversion", "id=\"share\""),
            ),
            ("report_icon", Icon::Flag.svg()),
            (
                "copy",
                template::icon_button(Icon::Copy, "Copy", "data-copy-from=\"output\""),
            ),
        ],
    )?;
    Ok(Page {
        path: "playground/".to_owned(),
        title: page.title,
        description: page.description,
        width: page.width,
        section: "playground/".to_owned(),
        head: "<link rel=\"stylesheet\" href=\"../vendor/katex/katex.min.css\">\n\
               <link rel=\"modulepreload\" href=\"../pkg/index.js\">\n\
               <script type=\"module\" src=\"../playground.js\"></script>\n"
            .to_owned(),
        main: page.body,
        index: Index::Listed,
        navigation: None,
        article: false,
    })
}

fn benchmarks(site: &Context) -> Result<Page, Error> {
    let root = "../";
    let figures = &site.figures;
    let (mut coverage, mut speed) = (String::new(), String::new());
    for conversion in conversions::ordered(&site.conversions) {
        let (source, target) = (&conversion.source, &conversion.target);
        let label = format!(
            "{} to {}",
            escape(&conversion.input),
            escape(&conversion.output)
        );
        coverage.push_str(&template::stat(
            &label,
            figures.cell(source, target, "Fully converted")?,
            "fully converted",
            None,
        ));
        speed.push_str(&template::stat(
            &label,
            &grouped(figures.speed(source, target)?.typical_batch),
            "typical formulas a second, <code>convert_batch</code>",
            None,
        ));
    }
    let throughput = &figures.throughput;
    let measured = format!(
        "<div><dt>Release</dt><dd>mathconv {version}, commit \
         <a href=\"{REPOSITORY}/commit/{commit}\"><code>{commit}</code></a></dd></div>\
         <div><dt>Coverage</dt><dd>{formulas} held-out formulas of the \
         <a href=\"{CORPUS}\">mathconv corpus</a></dd></div>\
         <div><dt>Speed</dt><dd>measured on {date} at commit <code>{measured}</code>, the median \
         of {runs} runs</dd></div>\
         <div><dt>Machine</dt><dd>one core of {runner}</dd></div>",
        version = escape(&site.engine.version),
        commit = escape(&site.engine.commit),
        formulas = escape(figures.cell("mathml", "latex", "Formulas")?),
        date = escape(&throughput.date),
        measured = escape(crate::bench::short(&throughput.commit)),
        runs = throughput.runs,
        runner = escape(&throughput.runner),
    );
    let page = authored(
        "benchmarks.html",
        &[
            ("root", root.to_owned()),
            ("version", escape(&site.engine.version)),
            ("measured", measured),
            ("coverage_stats", coverage),
            ("coverage_table", figures.coverage_table()),
            ("coverage_note", figures.coverage_note()?),
            ("speed_stats", speed),
            ("speed_table", figures.speed_table()?),
            ("speed_note", figures::speed_note()),
            ("files_table", figures.files_table()?),
            (
                "coverage_method",
                site.library
                    .latest()
                    .docs
                    .anchor(root, "corpus-evaluation")?,
            ),
            (
                "throughput_method",
                site.library.latest().docs.anchor(root, "throughput")?,
            ),
        ],
    )?;
    Ok(Page {
        path: "benchmarks/".to_owned(),
        title: page.title,
        description: page.description,
        width: page.width,
        section: "benchmarks/".to_owned(),
        head: String::new(),
        main: page.body,
        index: Index::Listed,
        navigation: None,
        article: false,
    })
}

fn not_found(_site: &Context) -> Result<Page, Error> {
    let page = authored("404.html", &[("root", "/".to_owned())])?;
    Ok(Page {
        path: "404.html".to_owned(),
        title: page.title,
        description: page.description,
        width: Width::Frame,
        section: String::new(),
        head: String::new(),
        main: page.body,
        index: Index::Hidden,
        navigation: None,
        article: false,
    })
}

/// The sitemap: every page that is indexed under its own address. A
/// release's page whose canonical address is its twin in `/docs/` is left
/// to the twin.
fn sitemap(site: &Context, pages: &[Page]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for page in pages.iter().filter(|page| page.index == Index::Listed) {
        let _ = writeln!(xml, "  <url><loc>{}{}</loc></url>", site.url, page.path);
    }
    xml.push_str("</urlset>\n");
    xml
}

/// `llms.txt`: the summary of `site/llms.txt` followed by the pages.
fn llms(site: &Context, pages: &[Page]) -> Result<String, Error> {
    let keys = |formats: Vec<conversions::Format<'_>>| {
        conversions::sentence(
            &formats
                .iter()
                .map(|(key, _)| format!("`{key}`"))
                .collect::<Vec<_>>(),
        )
    };
    let text = fs::read_to_string(root().join("site/llms.txt"))?;
    let mut list = String::new();
    for page in pages
        .iter()
        .filter(|page| page.index == Index::Listed && !page.path.starts_with("docs/"))
    {
        let _ = writeln!(
            list,
            "- [{}]({}{}): {}",
            page.title, site.url, page.path, page.description
        );
    }
    let mut docs = String::new();
    for page in pages.iter().filter(|page| {
        page.index == Index::Listed
            && page.path.starts_with("docs/")
            && !versions::versioned(&page.path)
    }) {
        let _ = writeln!(
            docs,
            "- [{}]({}{}): {}",
            page.title, site.url, page.path, page.description
        );
    }
    filled(
        &text,
        &[
            ("version", site.engine.version.clone()),
            ("formats", site.formats()),
            ("sources", keys(conversions::inputs(&site.conversions))),
            ("targets", keys(conversions::outputs(&site.conversions))),
            ("install", site.figures.install.clone()),
            (
                "npm",
                site.engine.npm.as_ref().map_or_else(String::new, |package| {
                    format!(
                        "\n\nJavaScript: `npm install {package}` (Node.js 22.12 and later, Deno 2.9 \
                         and later, bundlers and browsers that load ES modules) gives the same \
                         converter with the same options as `convert(text, options)` and \
                         `new Converter(options)`, whose `convertBatch` and `resultBatch` convert \
                         lists."
                    )
                }),
            ),
            ("pages", list.trim_end().to_owned()),
            ("docs", docs.trim_end().to_owned()),
        ],
        "site/llms.txt",
    )
}

/// The full commit of a repository's `HEAD`.
fn git_commit(root: &Path) -> Result<String, Error> {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err("`git rev-parse HEAD` failed".into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// Copies the files under `from` into `to`, creating directories.
pub fn copy_tree(from: &Path, to: &Path) -> Result<(), Error> {
    if from.is_file() {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(from, to)?;
        return Ok(());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy_tree(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

/// Copies the renderers from the render check's packages.
fn vendor(vendor: &Path) -> Result<(), Error> {
    let modules = root().join(MODULES);
    if !modules.exists() {
        return Err(format!(
            "{MODULES} is missing; install the render check with `npm ci --prefix tools/render-check`"
        )
        .into());
    }
    for (from, to) in VENDORED {
        copy_tree(&modules.join(from), &vendor.join(to))
            .map_err(|error| format!("cannot copy {from}: {error}"))?;
    }
    // KaTeX's fonts in the format every current browser loads first.
    let fonts = modules.join("katex/dist/fonts");
    fs::create_dir_all(vendor.join("katex/fonts"))?;
    for entry in fs::read_dir(&fonts)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "woff2")
            && let Some(name) = path.file_name()
        {
            fs::copy(&path, vendor.join("katex/fonts").join(name))?;
        }
    }
    Ok(())
}

/// The lockup as inline SVG for the page header, drawn in the text colour.
fn logo(source: &Path) -> Result<String, Error> {
    let svg = fs::read_to_string(source.join("assets/logo/lockup.svg"))?;
    let style = svg
        .find("<style>")
        .zip(svg.find("</style>"))
        .ok_or("logo/lockup.svg has no style element")?;
    let without_style = format!(
        "{}{}",
        svg.get(..style.0).unwrap_or_default(),
        svg.get(style.1 + "</style>".len()..).unwrap_or_default()
    );
    Ok(without_style.trim().replace(
        "width=\"248\" height=\"64\" role=\"img\"><title>mathconv</title>",
        "width=\"94\" height=\"24\" aria-hidden=\"true\" focusable=\"false\">",
    ))
}
