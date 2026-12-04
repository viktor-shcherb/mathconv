//! `cargo xtask site`: builds the website into `target/site`.
//!
//! The site is the directory `site/` with its placeholders filled, the
//! WebAssembly build of the converter in `pkg/`, and KaTeX, MathJax and
//! MathJax's font in `vendor/`, copied from the render check's pinned
//! packages. The figures, the coverage table, the install line and the
//! Python examples come from the README and from `bench/throughput.json`,
//! which `cargo xtask check` keeps up to date. With `--serve`, the built
//! site is also served on a local port.

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use flate2::Compression;
use flate2::write::GzEncoder;

use crate::{Error, release, root, run as run_command, throughput};

/// Where the site is built, relative to the repository root.
const OUT: &str = "target/site";
const SOURCE: &str = "site";
const README: &str = "README.md";
/// The installed packages of the render check, with the pinned renderers.
const MODULES: &str = "tools/render-check/node_modules";
const WASM_TARGET: &str = "wasm32-unknown-unknown";
/// The pages whose `{{name}}` placeholders the build fills.
const TEMPLATES: [&str; 3] = ["index.html", "404.html", "llms.txt"];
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

/// `cargo xtask site [--serve [port]]`.
pub fn run(arguments: &[String]) -> Result<(), Error> {
    let port = match arguments {
        [] => None,
        [flag] if flag == "--serve" => Some(PORT),
        [flag, port] if flag == "--serve" => Some(port.parse()?),
        _ => return Err("usage: cargo xtask site [--serve [port]]".into()),
    };
    let out = build()?;
    match port {
        Some(port) => serve(&out, port),
        None => Ok(()),
    }
}

/// Builds the site and returns its directory. This is the `site` step of
/// `cargo xtask check`, which also tests the WebAssembly module.
pub fn build() -> Result<PathBuf, Error> {
    let out = root().join(OUT);
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    fs::create_dir_all(&out)?;
    webassembly(&out.join("pkg"))?;
    copy_tree(&root().join(SOURCE), &out)?;
    let fill = placeholders()?;
    for page in TEMPLATES {
        let path = out.join(page);
        fs::write(&path, filled(&fs::read_to_string(&path)?, &fill, page)?)?;
    }
    fs::copy(root().join("NOTICE"), out.join("NOTICE.txt"))?;
    vendor(&out.join("vendor"))?;
    eprintln!("site: built {}", out.display());
    Ok(out)
}

/// The directory of build output for a target and profile.
fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root().join("target"), PathBuf::from)
}

/// Builds the WebAssembly module and its JavaScript glue into `pkg`, then
/// converts formulas through them under Node.js.
fn webassembly(pkg: &Path) -> Result<(), Error> {
    let wanted = locked_version("wasm-bindgen")?;
    let installed = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    if installed.as_deref() != Some(&format!("wasm-bindgen {wanted}")) {
        return Err(format!(
            "the site needs wasm-bindgen {wanted}, found {}; install it with \
             `cargo install wasm-bindgen-cli --version {wanted} --locked`",
            installed.unwrap_or_else(|| "none".to_owned())
        )
        .into());
    }
    run_command(
        "cargo",
        &[
            "build",
            "--quiet",
            "--profile",
            "wasm",
            "--target",
            WASM_TARGET,
            "--package",
            "mathconv-wasm",
        ],
    )
    .map_err(|error| {
        format!("{error}; the site needs the target: `rustup target add {WASM_TARGET}`")
    })?;
    let module = target_dir()
        .join(WASM_TARGET)
        .join("wasm/mathconv_wasm.wasm");
    let status = Command::new("wasm-bindgen")
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--out-name",
            "mathconv",
            "--out-dir",
        ])
        .arg(pkg)
        .arg(&module)
        .status()?;
    if !status.success() {
        return Err("wasm-bindgen failed".into());
    }
    shrink(&pkg.join("mathconv_bg.wasm"))?;
    let test = root().join("crates/mathconv-wasm/tests/binding.mjs");
    let status = Command::new("node").arg(test).arg(pkg).status()?;
    if !status.success() {
        return Err("the test of the WebAssembly module failed".into());
    }
    let bytes = fs::read(pkg.join("mathconv_bg.wasm"))?;
    eprintln!(
        "site: mathconv_bg.wasm is {} bytes, {} gzipped",
        bytes.len(),
        gzipped(&bytes)?
    );
    Ok(())
}

/// Optimises the module for size with `wasm-opt -Oz` from binaryen when
/// it is installed. Without it the module stays as the compiler wrote it,
/// which is larger but behaves the same.
fn shrink(module: &Path) -> Result<(), Error> {
    let Ok(version) = Command::new("wasm-opt").arg("--version").output() else {
        eprintln!(
            "site: wasm-opt not found, so the module is not optimised for size; \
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
        "site: optimised the module with {}",
        String::from_utf8_lossy(&version.stdout).trim()
    );
    Ok(())
}

/// The version of a package in `Cargo.lock`.
fn locked_version(package: &str) -> Result<String, Error> {
    let lock = fs::read_to_string(root().join("Cargo.lock"))?;
    let entry = format!("name = \"{package}\"\nversion = \"");
    let start = lock
        .find(&entry)
        .ok_or_else(|| format!("Cargo.lock has no package {package}"))?
        + entry.len();
    let rest = lock.get(start..).unwrap_or_default();
    Ok(rest.split('"').next().unwrap_or_default().to_owned())
}

/// The size of `bytes` compressed with gzip at its highest level.
fn gzipped(bytes: &[u8]) -> Result<usize, Error> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(bytes)?;
    Ok(encoder.finish()?.len())
}

/// Copies the files under `from` into `to`, creating directories.
fn copy_tree(from: &Path, to: &Path) -> Result<(), Error> {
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

/// The value of each placeholder of the templates.
fn placeholders() -> Result<Vec<(&'static str, String)>, Error> {
    let readme = fs::read_to_string(root().join(README))?;
    let (version, prerelease) = release::published_version()?;
    let coverage = between(&readme, "<!-- coverage:start -->", "<!-- coverage:end -->")?;
    let commit = git_commit()?;
    Ok(vec![
        ("version", escape(&version)),
        (
            "release",
            if prerelease {
                "pre-release".to_owned()
            } else {
                escape(&version)
            },
        ),
        ("commit", escape(&commit)),
        ("install", escape(&install_line(&readme)?)),
        ("facts", facts(coverage)?),
        ("coverage", coverage_html(coverage)),
        ("usage", usage(&readme)?),
        ("logo", logo()?),
    ])
}

/// Fills the `{{name}}` placeholders of a page; fails on an unknown one.
fn filled(text: &str, fill: &[(&str, String)], page: &str) -> Result<String, Error> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(rest.get(..start).unwrap_or_default());
        let after = rest.get(start + 2..).unwrap_or_default();
        let end = after
            .find("}}")
            .ok_or_else(|| format!("{page}: unclosed placeholder"))?;
        let name = after.get(..end).unwrap_or_default();
        let value = fill
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value)
            .ok_or_else(|| format!("{page}: unknown placeholder {{{{{name}}}}}"))?;
        out.push_str(value);
        rest = after.get(end + 2..).unwrap_or_default();
    }
    out.push_str(rest);
    Ok(out)
}

/// The commit the site is built from, shortened to twelve digits.
fn git_commit() -> Result<String, Error> {
    let output = Command::new("git")
        .args(["rev-parse", "--short=12", "HEAD"])
        .current_dir(root())
        .output()?;
    if !output.status.success() {
        return Err("`git rev-parse HEAD` failed".into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// The text between two marker comments.
fn between<'a>(text: &'a str, start: &str, end: &str) -> Result<&'a str, Error> {
    let from = text
        .find(start)
        .ok_or_else(|| format!("the README has no `{start}` marker"))?
        + start.len();
    let rest = text.get(from..).unwrap_or_default();
    let to = rest
        .find(end)
        .ok_or_else(|| format!("the README has no `{end}` marker"))?;
    Ok(rest.get(..to).unwrap_or_default().trim())
}

/// The fenced code blocks of `language` in the section under `heading`.
fn code_blocks<'a>(readme: &'a str, heading: &str, language: &str) -> Vec<&'a str> {
    let section = readme
        .split("\n## ")
        .find(|section| section.starts_with(heading))
        .unwrap_or_default();
    let fence = format!("```{language}\n");
    section
        .split(&fence)
        .skip(1)
        .filter_map(|block| block.split("\n```").next())
        .collect()
}

/// The install command of the README.
fn install_line(readme: &str) -> Result<String, Error> {
    code_blocks(readme, "Installation", "sh")
        .first()
        .and_then(|block| block.lines().next())
        .map(str::to_owned)
        .ok_or_else(|| "the README has no install command under Installation".into())
}

/// The Python examples of the README's usage section, as code blocks.
fn usage(readme: &str) -> Result<String, Error> {
    let blocks = code_blocks(readme, "Usage", "python");
    if blocks.is_empty() {
        return Err("the README has no Python examples under Usage".into());
    }
    Ok(blocks
        .iter()
        .map(|block| format!("<pre class=\"block\"><code>{}</code></pre>", escape(block)))
        .collect::<Vec<_>>()
        .join("\n  "))
}

/// The cells of a Markdown table row.
fn cells(line: &str) -> Vec<&str> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

/// The rows of the coverage table: the header and the body rows, and the
/// paragraph under it.
fn coverage_parts(block: &str) -> (Vec<Vec<&str>>, Vec<bool>, String) {
    let mut rows = Vec::new();
    let mut right = Vec::new();
    let mut paragraph = Vec::new();
    for line in block.lines() {
        if line.starts_with('|') {
            let row = cells(line);
            if row.iter().all(|cell| cell.starts_with("---")) {
                right = row.iter().map(|cell| cell.ends_with(':')).collect();
            } else {
                rows.push(row);
            }
        } else if !line.trim().is_empty() {
            paragraph.push(line.trim());
        }
    }
    (rows, right, paragraph.join(" "))
}

/// The coverage table and its note as HTML.
fn coverage_html(block: &str) -> String {
    let (rows, right, note) = coverage_parts(block);
    let class = |column: usize| {
        if right.get(column).copied().unwrap_or(true) {
            ""
        } else {
            " class=\"l\""
        }
    };
    let mut html = String::from("<div class=\"table-wrap\"><table>\n");
    for (index, row) in rows.iter().enumerate() {
        let tag = if index == 0 { "th" } else { "td" };
        html.push_str("<tr>");
        for (column, cell) in row.iter().enumerate() {
            let scope = if index == 0 { " scope=\"col\"" } else { "" };
            let _ = write!(
                html,
                "<{tag}{}{scope}>{}</{tag}>",
                class(column),
                escape(cell)
            );
        }
        html.push_str("</tr>\n");
    }
    html.push_str("</table></div>\n");
    let _ = write!(html, "  <p>{}</p>", inline_markdown(&note));
    html
}

/// The key figures of the lead: conversion and renderer acceptance from
/// the LaTeX row of the coverage table, and the speed of the README.
fn facts(block: &str) -> Result<String, Error> {
    let (rows, _, _) = coverage_parts(block);
    let header = rows.first().ok_or("the coverage table has no rows")?;
    let latex = rows
        .iter()
        .find(|row| row.get(1) == Some(&"latex"))
        .ok_or("the coverage table has no row for LaTeX")?;
    let column = |name: &str| {
        header
            .iter()
            .position(|cell| *cell == name)
            .and_then(|index| latex.get(index))
            .copied()
            .ok_or_else(|| format!("the coverage table has no column `{name}`"))
    };
    let formulas = column("Formulas")?;
    let converted = column("Fully converted")?;
    let katex = column("Accepted by KaTeX")?;
    let mathjax = column("Accepted by MathJax")?;
    let sample = format!("MathML to LaTeX, measured on {formulas} formulas held out for testing");
    let mut items = vec![format!(
        "<li><a href=\"#coverage\" title=\"{sample}\"><b>{}</b> fully converted</a></li>",
        escape(converted)
    )];
    if katex == mathjax {
        items.push(format!(
            "<li><a href=\"#coverage\" title=\"{sample}\"><b>{}</b> accepted by KaTeX and MathJax</a></li>",
            escape(katex)
        ));
    } else {
        items.push(format!(
            "<li><a href=\"#coverage\" title=\"{sample}\"><b>{}</b> accepted by KaTeX, <b>{}</b> by MathJax</a></li>",
            escape(katex),
            escape(mathjax)
        ));
    }
    let (rate, date, document) = throughput::site_figure()?;
    items.push(format!(
        "<li><a href=\"{document}\" title=\"MathML to LaTeX through Converter.convert_batch, \
         on one core of a GitHub-hosted runner, measured on {date}\">about <b>{}</b> typical \
         formulas a second on one core</a></li>",
        escape(&rate)
    ));
    Ok(items.join(""))
}

/// The links, emphasis and code spans of a line of Markdown as HTML.
fn inline_markdown(text: &str) -> String {
    let mut html = String::new();
    let mut rest = text;
    while let Some(index) = rest.find(['[', '*', '`']) {
        html.push_str(&escape(rest.get(..index).unwrap_or_default()));
        let tail = rest.get(index..).unwrap_or_default();
        let span = if let Some(link) = tail.strip_prefix('[') {
            link.split_once("](").and_then(|(label, after)| {
                after.split_once(')').map(|(url, after)| {
                    (
                        format!("<a href=\"{}\">{}</a>", escape(url), escape(label)),
                        after,
                    )
                })
            })
        } else if let Some(code) = tail.strip_prefix('`') {
            code.split_once('`')
                .map(|(code, after)| (format!("<code>{}</code>", escape(code)), after))
        } else {
            tail.strip_prefix('*').and_then(|emphasis| {
                emphasis
                    .split_once('*')
                    .map(|(words, after)| (format!("<em>{}</em>", escape(words)), after))
            })
        };
        if let Some((markup, after)) = span {
            html.push_str(&markup);
            rest = after;
        } else {
            html.push_str(&escape(tail.get(..1).unwrap_or_default()));
            rest = tail.get(1..).unwrap_or_default();
        }
    }
    html.push_str(&escape(rest));
    html
}

/// The lockup as inline SVG for the page header, drawn in the text colour.
fn logo() -> Result<String, Error> {
    let svg = fs::read_to_string(root().join(SOURCE).join("logo/lockup.svg"))?;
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

/// Text with the characters that HTML treats specially escaped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// Serves the built site on `127.0.0.1:port` until interrupted.
fn serve(out: &Path, port: u16) -> Result<(), Error> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    eprintln!(
        "site: serving {} at http://127.0.0.1:{port}/",
        out.display()
    );
    for stream in listener.incoming() {
        if let Err(error) = respond(out, stream?) {
            eprintln!("site: {error}");
        }
    }
    Ok(())
}

/// Answers one request: the file at its path, `index.html` for a
/// directory, or `404.html` with status 404.
fn respond(out: &Path, mut stream: TcpStream) -> Result<(), Error> {
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let path = target.split(['?', '#']).next().unwrap_or("/");
    let relative = Path::new(path.trim_start_matches('/'));
    let safe = relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    let mut file = out.join(relative);
    if file.is_dir() {
        file = file.join("index.html");
    }
    let (status, file) = if safe && file.is_file() {
        ("200 OK", file)
    } else {
        ("404 Not Found", out.join("404.html"))
    };
    let body = fs::read(&file)?;
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        content_type(&file),
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&body)?;
    Ok(())
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("json") => "application/json",
        Some("xml") => "application/xml",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_markdown_writes_links_emphasis_and_code() {
        assert_eq!(
            inline_markdown("See [the corpus](https://x/a?b&c) at `abc`. *Done*: a < b"),
            "See <a href=\"https://x/a?b&amp;c\">the corpus</a> at <code>abc</code>. \
             <em>Done</em>: a &lt; b"
        );
        assert_eq!(inline_markdown("a [b c"), "a [b c");
    }

    #[test]
    fn placeholders_are_filled_and_unknown_ones_refused() {
        let fill = [("a", "1".to_owned())];
        assert_eq!(filled("x{{a}}y{{a}}", &fill, "p").unwrap(), "x1y1");
        assert!(filled("{{b}}", &fill, "p").is_err());
        assert!(filled("{{a", &fill, "p").is_err());
    }

    #[test]
    fn coverage_rows_and_alignment_are_read() {
        let block =
            "| From | To | N |\n| --- | --- | ---: |\n| mathml | latex | 5 |\n\nNote *x*.\n";
        let (rows, right, note) = coverage_parts(block);
        assert_eq!(
            rows,
            vec![vec!["From", "To", "N"], vec!["mathml", "latex", "5"]]
        );
        assert_eq!(right, vec![false, false, true]);
        assert_eq!(note, "Note *x*.");
    }
}
