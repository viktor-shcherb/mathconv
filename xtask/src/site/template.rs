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
    /// How search engines treat the page.
    pub index: Index,
    /// The version menu of the header, when the page has its own; other
    /// pages get the menu that leads to each version's index.
    pub versions: Option<String>,
    /// Whether the page is an article, such as a page of the documentation,
    /// rather than a page of the site itself; the Open Graph type says so.
    pub article: bool,
}

/// How search engines treat a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Index {
    /// Indexed, its own canonical address, and listed in the sitemap.
    Listed,
    /// Indexed with the canonical address of the page at this path, which
    /// the sitemap lists instead.
    Twin(String),
    /// Not indexed.
    Hidden,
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
    let canonical = match &page.index {
        Index::Twin(path) => format!("{}{path}", site.url),
        Index::Listed | Index::Hidden => url.clone(),
    };
    let fill = [
        ("root", root.clone()),
        ("title", escape(&page.title)),
        ("description", escape(&page.description)),
        ("url", escape(&url)),
        ("canonical", escape(&canonical)),
        ("site", escape(&site.url)),
        (
            "robots",
            if page.index == Index::Hidden {
                "<meta name=\"robots\" content=\"noindex\">\n".to_owned()
            } else {
                String::new()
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
        (
            "versions",
            page.versions
                .clone()
                .unwrap_or_else(|| site.library.menu(&root, None)),
        ),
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
    html.push_str(&icon_link(REPOSITORY, Icon::GitHub, "Source on ", "GitHub"));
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
    for section in &site.library.latest().docs.sections {
        if let Some(first) = section.pages.first() {
            let _ = write!(
                docs,
                "<li><a href=\"{root}{}\">{}</a></li>",
                first.path,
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

/// The icons of the site, drawn in the text colour on a 24-unit grid:
/// the marks of the services the site links to, filled, and the
/// interface icons, stroked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    GitHub,
    PyPi,
    Npm,
    Copy,
    Link,
    Flag,
}

impl Icon {
    /// The icon as inline SVG, hidden from assistive technology: the
    /// control or link that holds it carries the name.
    pub fn svg(self) -> String {
        let (paint, shape) = match self {
            Icon::GitHub => (
                "fill",
                "<path d=\"M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12\"/>",
            ),
            Icon::PyPi => (
                "fill",
                "<path d=\"M23.922 13.58v3.912L20.55 18.72l-.078.055.052.037 3.45-1.256.026-.036v-3.997l-.053-.036-.025.092z M23.621 5.618l-3.04 1.107v3.912l3.339-1.215V5.509zM23.92 13.457V9.544l-3.336 1.215v3.913zM20.47 14.71V10.8L17.17 12v3.913zM17.034 19.996v-3.912l-3.313 1.206v3.912zM17.17 16.057v3.868l3.314-1.206V14.85l-3.314 1.206zm2.093 1.882c-.367.134-.663-.074-.663-.463s.296-.814.663-.947c.365-.133.662.075.662.464s-.297.814-.662.946z M13.225 9.315l.365-.132-3.285-1.197-3.323 1.21.102.037 3.184 1.16zM20.507 10.664V6.751L17.17 7.965v3.913zM17.058 11.918V8.005l-3.302 1.202v3.912zM13.643 9.246l-3.336 1.215v3.913l3.336-1.215zM6.907 13.165l3.322 1.209v-3.913L6.907 9.252z M10.34 7.873l3.281 1.193V5.198l-3.28-1.193zM20.507 2.715L17.19 3.922v3.913l3.317-1.207zM16.95 3.903L13.724 2.73l-3.269 1.19 3.225 1.174zM15.365 4.606l-1.624.592v3.868l3.317-1.207V3.991l-1.693.615zm-.391 2.778c-.367.134-.662-.074-.662-.464s.295-.813.662-.946c.366-.133.663.074.663.464s-.297.813-.663.946z M10.229 18.41v-3.914l-3.322-1.209V17.2zM13.678 17.182v-3.913l-3.371 1.227v3.913z M13.756 17.154l3.3-1.2V12.04l-3.3 1.2zM13.678 21.217l-3.371 1.227v-3.912h-.078v3.912l-3.322-1.209v-3.913l-.053-.058-.025-.06-3.336-1.21v-3.948l.034.013 3.287 1.196.015-.078-3.261-1.187 3.26-1.187v-.109L3.876 9.62l-.307-.112 3.26-1.188v.877l.079-.055V6.769l3.257 1.185.058-.061L7.084 6.75l-.102-.037 3.24-1.179v-.083L6.854 6.677v.018l-.025.018v1.523L3.44 9.47v.02l-.025.017v4.007l-3.39 1.233v.019L0 14.784v3.995l.025.037 3.4 1.237.008-.006.007.01 3.4 1.238.008-.006.006.01 3.4 1.237.014-.009.012.01 3.45-1.256.026-.037-.078-.027zM3.493 9.563l3.257 1.185-3.257 1.187V9.562zM3.4 19.96L.078 18.752v-3.913l2.361.86.96.349v3.913zm.015-3.99L.335 14.85l-.182-.066 3.262-1.187v2.374zm3.399 5.231l-3.321-1.209v-3.912l3.321 1.209v3.912zM23.791 5.434l-3.21-1.17v2.338zM20.387 2.643l-3.24-1.18-3.27 1.19 3.247 1.182z\"/>",
            ),
            Icon::Npm => (
                "fill",
                "<path d=\"M1.763 0C.786 0 0 .786 0 1.763v20.474C0 23.214.786 24 1.763 24h20.474c.977 0 1.763-.786 1.763-1.763V1.763C24 .786 23.214 0 22.237 0zM5.13 5.323l13.837.019-.009 13.836h-3.464l.01-10.382h-3.456L12.04 19.17H5.113z\"/>",
            ),
            Icon::Copy => (
                "stroke",
                "<rect x=\"9\" y=\"9\" width=\"12\" height=\"12\" rx=\"2\"/>\
                 <path d=\"M5 15H4.5A1.5 1.5 0 0 1 3 13.5v-9A1.5 1.5 0 0 1 4.5 3h9A1.5 1.5 0 0 1 15 4.5V5\"/>",
            ),
            Icon::Link => (
                "stroke",
                "<path d=\"M10 13.5a4.5 4.5 0 0 0 6.4.4l3-3a4.5 4.5 0 0 0-6.4-6.4l-1.6 1.6\"/>\
                 <path d=\"M14 10.5a4.5 4.5 0 0 0-6.4-.4l-3 3a4.5 4.5 0 0 0 6.4 6.4l1.6-1.6\"/>",
            ),
            Icon::Flag => (
                "stroke",
                "<path d=\"M5 21V3.5\"/><path d=\"M5 4h12.5l-2.5 4.5 2.5 4.5H5\"/>",
            ),
        };
        let paint = if paint == "fill" {
            "fill=\"currentColor\""
        } else {
            "fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" \
             stroke-linejoin=\"round\""
        };
        format!(
            "<svg class=\"icon\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" {paint} \
             aria-hidden=\"true\" focusable=\"false\">{shape}</svg>"
        )
    }
}

/// A link with an icon before its label. `hidden` is the part of the
/// label that only assistive technology reads, such as `Source on ` before
/// a visible `GitHub`; the whole label is also the link's tooltip.
pub fn icon_link(href: &str, icon: Icon, hidden: &str, label: &str) -> String {
    format!(
        "<a class=\"icon-link\" href=\"{href}\" title=\"{}{}\">{}<span class=\"icon-label\">\
         <span class=\"sr\">{}</span>{}</span></a>",
        escape(hidden),
        escape(label),
        icon.svg(),
        escape(hidden),
        escape(label)
    )
}

/// A button that shows only an icon: `label` is its accessible name and
/// its tooltip.
pub fn icon_button(icon: Icon, label: &str, attributes: &str) -> String {
    format!(
        "<button type=\"button\" class=\"ib js-only\" aria-label=\"{label}\" data-tip=\"{label}\" \
         {attributes}>{}</button>",
        icon.svg(),
        label = escape(label),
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
/// level `deepest`, folded on narrow screens; nothing for a page without
/// sections.
pub fn outline(headings: &[Heading], deepest: u8) -> String {
    if !headings.iter().any(|heading| heading.level <= deepest) {
        return String::new();
    }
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
        assert_eq!(outline(&headings[1..], 2), "");
    }

    #[test]
    fn the_root_prefix_follows_the_depth() {
        assert_eq!(root_of(""), "");
        assert_eq!(root_of("playground/"), "../");
        assert_eq!(root_of("docs/guide/usage/"), "../../../");
        assert_eq!(root_of("404.html"), "/");
    }
}
