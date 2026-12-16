//! Pages and the shared layout: the `{{name}}` placeholders of the
//! authored files, the metadata comment of a page, and the header, footer
//! and head that every page gets from `site/layout.html`.

use std::fmt::Write as _;

use crate::Error;

use super::markdown::Heading;
use super::{CORPUS, Context, REPOSITORY};

/// The width of a page's content, from the layout system of the
/// stylesheet: the frame of a text column between two side columns, the
/// wider grid of a composed page, or the tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Frame,
    Wide,
    Tool,
}

impl Width {
    fn class(self) -> &'static str {
        match self {
            Width::Frame => "w-frame",
            Width::Wide => "w-wide",
            Width::Tool => "w-tool",
        }
    }

    fn parse(name: &str) -> Result<Self, Error> {
        match name {
            "frame" => Ok(Width::Frame),
            "wide" => Ok(Width::Wide),
            "tool" => Ok(Width::Tool),
            _ => Err(format!("unknown width `{name}`; use frame, wide or tool").into()),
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
    /// The section of the site the page belongs to, by its path, such as
    /// `docs/`; empty for pages outside the sections.
    pub section: String,
    /// Elements added to the head: stylesheets, scripts, structured data.
    pub head: String,
    /// The content of `main`, with every address final.
    pub main: String,
    /// How search engines treat the page.
    pub index: Index,
    /// The navigation of the section the page belongs to, which the header
    /// menu holds on narrow screens.
    pub navigation: Option<SectionNav>,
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
/// width: frame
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
        ("commit", escape(&site.engine.commit)),
        ("logo", site.logo.clone()),
        ("menu", menu(&root, page)),
        ("main", page.main.clone()),
        ("footer", footer(site, &root)),
    ];
    filled(&site.layout, &fill, &page.file())
}

/// The header menu: the sections of the site and, on narrow screens, the
/// page's own navigation below them.
fn menu(root: &str, page: &Page) -> String {
    fold(
        "menu",
        &format!("{}<span>Menu</span>", Icon::Menu.svg()),
        &format!(
            "<div class=\"menu-panel\"><nav class=\"site-nav\" aria-label=\"Site\">{}</nav>{}</div>",
            navigation(root, &page.section),
            page.navigation
                .as_ref()
                .map_or_else(String::new, SectionNav::menu),
        ),
    )
}

/// The sections of the site, in the header, with the current one marked.
/// Each section has its own navigation for its pages.
const SECTIONS: [(&str, &str); 4] = [
    ("playground/", "Playground"),
    ("conversions/", "Conversions"),
    ("docs/", "Docs"),
    ("benchmarks/", "Benchmarks"),
];

fn navigation(root: &str, current: &str) -> String {
    let mut html = String::new();
    for (path, label) in SECTIONS {
        let marked = if path == current {
            " aria-current=\"page\""
        } else {
            ""
        };
        let _ = write!(html, "<a href=\"{root}{path}\"{marked}>{label}</a>");
    }
    html.push_str(&icon_link(REPOSITORY, Icon::GitHub, "Source on ", "GitHub"));
    html
}

/// The navigation of a section's pages: in the side column of the frame
/// on wide screens, and in the header menu on narrow ones.
pub struct SectionNav {
    /// The name of the section, such as `Documentation`.
    pub label: &'static str,
    /// What stands above the links in the side column, such as the version
    /// menu of the documentation; empty when nothing does.
    pub side_top: String,
    /// The same for the header menu, such as the versions as a list.
    pub menu_top: String,
    /// The links to the pages.
    pub contents: String,
}

impl SectionNav {
    /// The side column of the frame.
    fn side(&self) -> String {
        format!(
            "<nav class=\"side-nav\" aria-label=\"{label}\">{}{}</nav>",
            self.side_top,
            self.contents,
            label = self.label
        )
    }

    /// The group of the header menu.
    fn menu(&self) -> String {
        format!(
            "<nav class=\"menu-section\" aria-label=\"{label}\"><p class=\"nav-h\">{label}</p>{}{}</nav>",
            self.menu_top,
            self.contents,
            label = self.label
        )
    }
}

/// A link of a section's navigation, marked when it is the page itself.
pub fn nav_link(root: &str, path: &str, label: &str, current: bool) -> String {
    format!(
        "<a href=\"{root}{path}\"{}>{}</a>",
        if current {
            " aria-current=\"page\""
        } else {
            ""
        },
        escape(label)
    )
}

/// The columns of links and the closing lines of the footer.
fn footer(site: &Context, root: &str) -> String {
    let mut use_links = format!(
        "<li><a href=\"{root}playground/\">Playground</a></li>\
         <li><a href=\"{root}conversions/\">Conversions</a></li>\
         <li><a href=\"{root}benchmarks/\">Benchmarks</a></li>\
         <li><a href=\"https://pypi.org/project/mathconv/\">mathconv on PyPI</a></li>"
    );
    if let Some(package) = &site.engine.npm {
        let _ = write!(
            use_links,
            "<li><a href=\"https://www.npmjs.com/package/{package}\">{} on npm</a></li>",
            escape(package)
        );
    }
    let mut docs = format!("<li><a href=\"{root}docs/\">Overview</a></li>");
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
        "<li><a href=\"{REPOSITORY}/blob/main/CHANGELOG.md\">Changelog</a></li>"
    );
    let engine = &site.engine;
    format!(
        "<div class=\"foot-cols\">\
         <div class=\"foot-about\"><p>mathconv converts math formulas {formats}, in one consistent \
         style. Released under the <a href=\"{REPOSITORY}/blob/main/LICENSE\">MIT licence</a>; \
         <a href=\"{root}NOTICE.txt\">third-party notices</a>.</p>\
         <p>Contact: <a href=\"mailto:hello@mathconv.dev\">hello@mathconv.dev</a>. Report security \
         problems as the <a href=\"{REPOSITORY}/security/policy\">security policy</a> describes.</p></div>\
         <nav aria-label=\"Use\"><p class=\"foot-h\">Use</p><ul>{use_links}</ul></nav>\
         <nav aria-label=\"Documentation\"><p class=\"foot-h\">Docs</p><ul>{docs}</ul></nav>\
         <nav aria-label=\"Project\"><p class=\"foot-h\">Project</p><ul>\
         <li><a href=\"{REPOSITORY}\">Source on GitHub</a></li>\
         <li><a href=\"{REPOSITORY}/issues/new/choose\">Report a problem</a></li>\
         <li><a href=\"{REPOSITORY}/blob/dev/CONTRIBUTING.md\">Contributing</a></li>\
         <li><a href=\"{CORPUS}\">The mathconv corpus</a></li>\
         </ul></nav></div>\
         <p class=\"foot-version\">The converter on this site is mathconv {version}, commit \
         <a href=\"{REPOSITORY}/commit/{commit}\"><code>{commit}</code></a>, running in your browser.</p>",
        formats = escape(&site.formats()),
        version = escape(&engine.version),
        commit = escape(&engine.commit),
    )
}

/// The icons of the site, drawn in the text colour on a 24-unit grid:
/// the marks of the services the site links to, filled, and the
/// interface icons, stroked. The Python Package Index is drawn as the
/// cube of its mark, which is too detailed at this size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    GitHub,
    PyPi,
    Npm,
    Copy,
    Link,
    Flag,
    Menu,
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
                "<path d=\"M12 1.8 21 6.9 12 12 3 6.9Z\"/><path d=\"M2.4 8 11.3 13v10.2l-8.9-5Z\"/>\
                 <path d=\"M21.6 8v10.2l-8.9 5V13Z\"/>",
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
            Icon::Menu => ("stroke", "<path d=\"M4 6.5h16M4 12h16M4 17.5h16\"/>"),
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

/// The frame of the documentation and of the conversion pages: a side
/// column with the section's navigation `nav`, and the article in the
/// text column, whose outline takes the other side column.
pub fn frame(nav: &SectionNav, article: &str) -> String {
    format!(
        "<div class=\"frame\">\n{}\n<article class=\"doc\">\n{article}</article>\n</div>\n",
        nav.side()
    )
}

/// A disclosure: a button, `summary`, that opens `content` in a panel
/// anchored to it, and works without JavaScript. The header menu unfolds
/// into the bar where the layout has room for it.
pub fn fold(class: &str, summary: &str, content: &str) -> String {
    format!("<details class=\"fold {class}\"><summary>{summary}</summary>{content}</details>")
}

/// The most top-level sections and the most sections in all that an
/// outline lists in full; a longer outline is long.
const SHORT_OUTLINE: (usize, usize) = (8, 16);

/// The outline of a page: links to its sections down to the heading
/// level `deepest`, the deeper ones nested under their section; nothing
/// for a page without sections. It stands in the article after the lede
/// and takes the side column of the frame where the layout has one. A
/// long outline lists the subsections of the current section only, and
/// on narrow screens becomes a bar that sticks to the top of the window
/// and opens the outline in a panel.
pub fn outline(headings: &[Heading], deepest: u8) -> String {
    let shown: Vec<&Heading> = headings
        .iter()
        .filter(|heading| heading.level <= deepest)
        .collect();
    let Some(top) = shown.iter().map(|heading| heading.level).min() else {
        return String::new();
    };
    let sections = shown.iter().filter(|heading| heading.level == top).count();
    let long = sections > SHORT_OUTLINE.0 || shown.len() > SHORT_OUTLINE.1;
    let mut list = String::from("<ul>");
    let (mut item, mut nested) = (false, false);
    for heading in shown {
        let link = format!(
            "<a href=\"#{}\">{}</a>",
            heading.id,
            strip_links(&heading.html)
        );
        if heading.level == top || !item {
            if nested {
                list.push_str("</ul>");
                nested = false;
            }
            if item {
                list.push_str("</li>");
            }
            let _ = write!(list, "<li>{link}");
            item = true;
        } else {
            if !nested {
                list.push_str("<ul>");
                nested = true;
            }
            let _ = write!(list, "<li>{link}</li>");
        }
    }
    if nested {
        list.push_str("</ul>");
    }
    list.push_str("</li></ul>");
    format!(
        "<div class=\"outline{}\">{}</div>",
        if long { " long" } else { "" },
        fold(
            "toc-menu",
            "<span class=\"toc-label\">On this page</span><span class=\"toc-now\"></span>",
            &format!(
                "<nav class=\"toc\" aria-label=\"On this page\"><p class=\"toc-h\">On this page</p>{list}</nav>"
            ),
        )
    )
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
    fn the_outline_nests_sections_down_to_a_level() {
        let heading = |level, id: &str, html: &str| Heading {
            level,
            id: id.to_owned(),
            html: html.to_owned(),
        };
        let headings = [
            heading(2, "a", "A <a href=\"x\">link</a>"),
            heading(3, "b", "B"),
            heading(2, "c", "C"),
        ];
        let shallow = outline(&headings, 2);
        assert!(shallow.starts_with("<div class=\"outline\"><details class=\"fold toc-menu\">"));
        assert!(
            shallow.contains(
                "<ul><li><a href=\"#a\">A link</a></li><li><a href=\"#c\">C</a></li></ul>"
            )
        );
        assert!(!shallow.contains("#b"));
        assert!(
            outline(&headings, 3).contains(
                "<li><a href=\"#a\">A link</a><ul><li><a href=\"#b\">B</a></li></ul></li>"
            )
        );
        assert_eq!(outline(&headings[..0], 2), "");
        let many: Vec<Heading> = (0..9).map(|n| heading(2, &n.to_string(), "S")).collect();
        assert!(outline(&many, 2).starts_with("<div class=\"outline long\">"));
        assert!(outline(&many[..8], 2).starts_with("<div class=\"outline\">"));
    }

    #[test]
    fn the_root_prefix_follows_the_depth() {
        assert_eq!(root_of(""), "");
        assert_eq!(root_of("playground/"), "../");
        assert_eq!(root_of("docs/guide/usage/"), "../../../");
        assert_eq!(root_of("404.html"), "/");
    }
}
