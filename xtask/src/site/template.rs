//! Pages and the shared layout: the `{{name}}` placeholders of the
//! authored files, the metadata comment of a page, and the header, footer
//! and head that every page gets from `site/layout.html`.

use std::fmt::Write as _;

use crate::Error;

use super::markdown::Heading;
use super::{Context, REPOSITORY};

/// The width of a page's content, from the layout system of the
/// stylesheet: a text column with a side column, the docs' three columns,
/// the wider grid of a composed page, or the tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Read,
    Docs,
    Wide,
    Tool,
}

impl Width {
    fn class(self) -> &'static str {
        match self {
            Width::Read => "w-read",
            Width::Docs => "w-docs",
            Width::Wide => "w-wide",
            Width::Tool => "w-tool",
        }
    }

    fn parse(name: &str) -> Result<Self, Error> {
        match name {
            "read" => Ok(Width::Read),
            "docs" => Ok(Width::Docs),
            "wide" => Ok(Width::Wide),
            "tool" => Ok(Width::Tool),
            _ => Err(format!("unknown width `{name}`; use read, docs, wide or tool").into()),
        }
    }
}

/// One page of the site.
pub struct Page {
    /// The address relative to the site root: `""` for the home page,
    /// `playground/` for a directory page, `404.html` for a file.
    pub path: String,
    pub title: String,
    pub description: String,
    pub width: Width,
    /// The navigation entry marked as current, by its path.
    pub section: String,
    /// Elements added to the head: stylesheets, scripts, structured data.
    pub head: String,
    /// The content of `main`, with every address final.
    pub main: String,
    /// Whether search engines may index the page; indexed pages are listed
    /// in the sitemap.
    pub indexed: bool,
    /// Whether the page is an article, such as a page of the documentation,
    /// rather than a page of the site itself; the Open Graph type says so.
    pub article: bool,
}

impl Page {
    /// The prefix that leads from the page to the site root.
    pub fn root(&self) -> String {
        root_of(&self.path)
    }

    /// The file the page is written to, relative to the output directory.
    pub fn file(&self) -> String {
        if self.path.is_empty() || self.path.ends_with('/') {
            format!("{}index.html", self.path)
        } else {
            self.path.clone()
        }
    }
}

/// The prefix that leads from the page at `path` to the site root. The
/// not-found page is served at every missing address, so it uses
/// addresses from the root of the domain.
pub fn root_of(path: &str) -> String {
    if path == "404.html" {
        "/".to_owned()
    } else {
        "../".repeat(path.matches('/').count())
    }
}

/// An authored page: the metadata comment at its start and its body.
pub struct Authored {
    pub title: String,
    pub description: String,
    pub width: Width,
    pub body: String,
    /// Further fields of the metadata, which the page's builder reads.
    pub fields: Vec<(String, String)>,
}

impl Authored {
    /// A further field of the metadata.
    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, value)| value.as_str())
    }
}

/// Reads the metadata comment that starts an authored page:
///
/// ```text
/// <!--
/// title: …
/// description: …
/// width: read
/// -->
/// ```
pub fn authored(text: &str, name: &str) -> Result<Authored, Error> {
    let rest = text
        .strip_prefix("<!--\n")
        .ok_or_else(|| format!("{name}: a page starts with its metadata comment"))?;
    let (meta, body) = rest
        .split_once("\n-->\n")
        .ok_or_else(|| format!("{name}: unclosed metadata comment"))?;
    let fields = fields(meta, name)?;
    let field = |key: &str| {
        fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| format!("{name}: no `{key}` in the metadata"))
    };
    Ok(Authored {
        title: field("title")?,
        description: field("description")?,
        width: Width::parse(&field("width")?)?,
        body: body.to_owned(),
        fields,
    })
}

/// The `key: value` lines of a metadata block. A value may continue on
/// following lines that start with spaces.
pub fn fields(block: &str, name: &str) -> Result<Vec<(String, String)>, Error> {
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in block.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with(' ') {
            let (_, value) = fields
                .last_mut()
                .ok_or_else(|| format!("{name}: a continuation line without a field"))?;
            value.push(' ');
            value.push_str(line.trim());
            continue;
        }
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| format!("{name}: `{line}` is not `key: value`"))?;
        if fields.iter().any(|(k, _)| k == key.trim()) {
            return Err(format!("{name}: `{}` is given twice", key.trim()).into());
        }
        fields.push((key.trim().to_owned(), value.trim().to_owned()));
    }
    Ok(fields)
}

/// Fills the `{{name}}` placeholders of a text; fails on an unknown one.
/// Values are inserted as they are and not searched for placeholders.
pub fn filled(text: &str, fill: &[(&str, String)], page: &str) -> Result<String, Error> {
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

/// The complete HTML of a page in the shared layout.
pub fn render(site: &Context, page: &Page) -> Result<String, Error> {
    let root = page.root();
    let url = format!("{}{}", site.url, page.path);
    let fill = [
        ("root", root.clone()),
        ("title", escape(&page.title)),
        ("description", escape(&page.description)),
        ("url", escape(&url)),
        ("site", escape(&site.url)),
        (
            "robots",
            if page.indexed {
                String::new()
            } else {
                "<meta name=\"robots\" content=\"noindex\">\n".to_owned()
            },
        ),
        ("head", page.head.clone()),
        (
            "type",
            if page.article { "article" } else { "website" }.to_owned(),
        ),
        ("width", page.width.class().to_owned()),
        (
            "page",
            escape(if page.path.is_empty() {
                "home"
            } else {
                &page.path
            }),
        ),
        ("version", escape(&site.engine.version)),
        ("commit", escape(&site.engine.commit)),
        ("logo", site.logo.clone()),
        ("nav", navigation(site, &root, &page.section)),
        ("main", page.main.clone()),
        ("footer", footer(site, &root)),
    ];
    filled(&site.layout, &fill, &page.file())
}

/// The links of the header, with the current section marked.
fn navigation(site: &Context, root: &str, current: &str) -> String {
    let mut entries = vec![("playground/".to_owned(), "Playground".to_owned())];
    for conversion in &site.conversions {
        entries.push((conversion.path(), conversion.title.clone()));
    }
    entries.push(("benchmarks/".to_owned(), "Benchmarks".to_owned()));
    entries.push(("docs/".to_owned(), "Docs".to_owned()));
    let mut html = String::new();
    for (path, label) in entries {
        let marked = if path == current {
            " aria-current=\"page\""
        } else {
            ""
        };
        let _ = write!(
            html,
            "<a href=\"{root}{path}\"{marked}>{}</a>",
            escape(&label)
        );
    }
    let _ = write!(html, "<a href=\"{REPOSITORY}\">GitHub</a>");
    html
}

/// The columns of links and the closing lines of the footer.
fn footer(site: &Context, root: &str) -> String {
    let mut tools = format!("<li><a href=\"{root}playground/\">Playground</a></li>");
    for conversion in &site.conversions {
        let _ = write!(
            tools,
            "<li><a href=\"{root}{}\">{}</a></li>",
            conversion.path(),
            escape(&conversion.title)
        );
    }
    let _ = write!(
        tools,
        "<li><a href=\"{root}benchmarks/\">Benchmarks</a></li>\
         <li><a href=\"https://pypi.org/project/mathconv/\">mathconv on PyPI</a></li>"
    );
    if let Some(package) = &site.engine.npm {
        let _ = write!(
            tools,
            "<li><a href=\"https://www.npmjs.com/package/{package}\">{} on npm</a></li>",
            escape(package)
        );
    }
    let mut docs = format!("<li><a href=\"{root}docs/\">Documentation</a></li>");
    for section in &site.docs.sections {
        if let Some(first) = section.pages.first() {
            let _ = write!(
                docs,
                "<li><a href=\"{root}{}\">{}</a></li>",
                first.path(),
                escape(section.title)
            );
        }
    }
    let _ = write!(
        docs,
        "<li><a href=\"{REPOSITORY}/blob/main/CHANGELOG.md\">Changelog</a></li>\
         <li><a href=\"{REPOSITORY}/blob/dev/CONTRIBUTING.md\">Contributing</a></li>"
    );
    let engine = &site.engine;
    format!(
        "<div class=\"foot-cols\">\
         <div class=\"foot-about\"><p>MathML to LaTeX and plain text in one consistent style. \
         Released under the <a href=\"{REPOSITORY}/blob/main/LICENSE\">MIT licence</a>; \
         <a href=\"{root}NOTICE.txt\">third-party notices</a>.</p>\
         <p>Contact: <a href=\"mailto:hello@mathconv.dev\">hello@mathconv.dev</a>. Report security \
         problems as the <a href=\"{REPOSITORY}/security/policy\">security policy</a> describes.</p></div>\
         <nav aria-label=\"Tools\"><p class=\"foot-h\">Use</p><ul>{tools}</ul></nav>\
         <nav aria-label=\"Documentation\"><p class=\"foot-h\">Learn</p><ul>{docs}</ul></nav>\
         <nav aria-label=\"Project\"><p class=\"foot-h\">Project</p><ul>\
         <li><a href=\"{REPOSITORY}\">Source on GitHub</a></li>\
         <li><a href=\"{REPOSITORY}/issues/new/choose\">Report a problem</a></li>\
         <li><a href=\"https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus\">The mathconv corpus</a></li>\
         </ul></nav></div>\
         <p class=\"foot-version\">The converter on this site is mathconv {}, commit \
         <a href=\"{REPOSITORY}/commit/{}\"><code>{}</code></a>, running in your browser.</p>",
        escape(&engine.version),
        escape(&engine.commit),
        escape(&engine.commit)
    )
}

/// A figure of a `stats` list: its label, its value and a qualifier, the
/// label and the qualifier as HTML. With `href`, the whole tile links to
/// what backs the figure.
pub fn stat(label: &str, value: &str, note: &str, href: Option<&str>) -> String {
    let label = match href {
        Some(href) => format!("<a class=\"stat-a\" href=\"{href}\">{label}</a>"),
        None => label.to_owned(),
    };
    format!(
        "<li class=\"stat\"><span class=\"stat-k\">{label}</span>\
         <span class=\"stat-n\">{}</span><span class=\"stat-t\">{note}</span></li>",
        escape(value)
    )
}

/// A disclosure: `content` folded under `summary` on narrow screens. The
/// stylesheet unfolds it, hiding the summary, where the layout has room
/// for the content, so pages read the same without JavaScript.
pub fn fold(class: &str, summary: &str, content: &str) -> String {
    format!("<details class=\"fold {class}\"><summary>{summary}</summary>{content}</details>")
}

/// The outline of a page: links to its sections down to the heading
/// level `deepest`, folded on narrow screens.
pub fn outline(headings: &[Heading], deepest: u8) -> String {
    let mut html = String::from(
        "<nav class=\"toc\" aria-label=\"On this page\"><p class=\"toc-h\">On this page</p><ul>",
    );
    for heading in headings.iter().filter(|heading| heading.level <= deepest) {
        let _ = write!(
            html,
            "<li class=\"toc-{}\"><a href=\"#{}\">{}</a></li>",
            heading.level,
            heading.id,
            strip_links(&heading.html)
        );
    }
    html.push_str("</ul></nav>");
    fold("toc-fold", "On this page", &html)
}

/// HTML without its `a` elements, keeping their content.
fn strip_links(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find("<a ") {
        out.push_str(rest.get(..start).unwrap_or_default());
        let after = rest.get(start..).unwrap_or_default();
        let end = after.find('>').map_or(after.len(), |i| i + 1);
        rest = after.get(end..).unwrap_or_default();
    }
    out.push_str(rest);
    out.replace("</a>", "")
}

/// Text with the characters that HTML treats specially escaped.
pub fn escape(text: &str) -> String {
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

/// A JSON-LD block of structured data.
pub fn structured_data(value: &serde_json::Value) -> String {
    // `</` cannot close the script element inside a JSON string.
    let json = value.to_string().replace("</", "<\\/");
    format!("<script type=\"application/ld+json\">{json}</script>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_filled_and_unknown_ones_refused() {
        let fill = [("a", "1{{b}}".to_owned())];
        assert_eq!(
            filled("x{{a}}y{{a}}", &fill, "p").unwrap(),
            "x1{{b}}y1{{b}}"
        );
        assert!(filled("{{b}}", &fill, "p").is_err());
        assert!(filled("{{a", &fill, "p").is_err());
    }

    #[test]
    fn metadata_is_read_from_the_leading_comment() {
        let page = authored(
            "<!--\ntitle: A\ndescription: One\n  two.\nwidth: tool\n-->\n<p>x</p>\n",
            "p",
        )
        .unwrap();
        assert_eq!(page.title, "A");
        assert_eq!(page.description, "One two.");
        assert_eq!(page.width, Width::Tool);
        assert_eq!(page.body, "<p>x</p>\n");
        assert!(authored("<p>x</p>", "p").is_err());
        assert!(authored("<!--\ntitle: A\n-->\n", "p").is_err());
        assert!(fields("a: 1\na: 2", "p").is_err());
    }

    #[test]
    fn the_outline_lists_sections_down_to_a_level_in_a_fold() {
        let heading = |level, id: &str, html: &str| Heading {
            level,
            id: id.to_owned(),
            html: html.to_owned(),
        };
        let headings = [
            heading(2, "a", "A <a href=\"x\">link</a>"),
            heading(3, "b", "B"),
        ];
        let shallow = outline(&headings, 2);
        assert!(
            shallow.starts_with("<details class=\"fold toc-fold\"><summary>On this page</summary>")
        );
        assert!(shallow.contains("<a href=\"#a\">A link</a>"));
        assert!(!shallow.contains("#b"));
        assert!(outline(&headings, 3).contains("<li class=\"toc-3\"><a href=\"#b\">B</a></li>"));
    }

    #[test]
    fn the_root_prefix_follows_the_depth() {
        assert_eq!(root_of(""), "");
        assert_eq!(root_of("playground/"), "../");
        assert_eq!(root_of("docs/guide/usage/"), "../../../");
        assert_eq!(root_of("404.html"), "/");
    }
}
