//! Markdown to HTML for the documentation and the authored content of the
//! pages: GitHub-flavoured tables and fenced code, headings with the
//! anchors GitHub gives them, highlighted code, and every link address
//! passed through the caller's rewriting.

use pulldown_cmark::{
    CodeBlockKind, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html,
};

use crate::Error;

use super::highlight::highlight;
use super::template::escape;

/// A heading of a rendered document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub id: String,
    /// The heading as HTML, without its anchor link.
    pub html: String,
}

/// A rendered document: its HTML and its headings.
pub struct Rendered {
    pub html: String,
    pub headings: Vec<Heading>,
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// Renders Markdown. `link` rewrites each link and image address, or
/// refuses it. Headings get the anchors that GitHub gives them, unique
/// within the document.
pub fn render(
    source: &str,
    link: &mut dyn FnMut(&str) -> Result<String, Error>,
) -> Result<Rendered, Error> {
    let mut events = Vec::new();
    let mut headings = Vec::new();
    let mut used: Vec<String> = Vec::new();
    let mut parser = Parser::new_ext(source, options());
    while let Some(event) = parser.next() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                let mut inner = Vec::new();
                let mut text = String::new();
                for event in parser.by_ref() {
                    match event {
                        Event::End(TagEnd::Heading(_)) => break,
                        Event::Text(ref t) | Event::Code(ref t) => text.push_str(t),
                        _ => {}
                    }
                    inner.push(rewrite(event, link)?);
                }
                let id = unique(&slug(&text), &mut used);
                let mut html_inner = String::new();
                html::push_html(&mut html_inner, inner.into_iter());
                let number = heading_number(level);
                events.push(Event::Html(CowStr::from(format!(
                    "<h{number} id=\"{id}\">{html_inner}<a class=\"anchor\" href=\"#{id}\" \
                     aria-label=\"Link to the section {}\">#</a></h{number}>\n",
                    escape(&text)
                ))));
                headings.push(Heading {
                    level: number,
                    id,
                    html: html_inner,
                });
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let language = match &kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                let mut code = String::new();
                for event in parser.by_ref() {
                    match event {
                        Event::End(TagEnd::CodeBlock) => break,
                        Event::Text(text) => code.push_str(&text),
                        _ => {}
                    }
                }
                events.push(Event::Html(CowStr::from(code_block(&code, &language))));
            }
            Event::Start(Tag::Table(_)) => {
                events.push(Event::Html(CowStr::from("<div class=\"table-wrap\">")));
                events.push(event);
            }
            Event::End(TagEnd::Table) => {
                events.push(event);
                events.push(Event::Html(CowStr::from("</div>\n")));
            }
            other => events.push(rewrite(other, link)?),
        }
    }
    let mut out = String::with_capacity(source.len() * 3 / 2);
    html::push_html(&mut out, events.into_iter());
    Ok(Rendered {
        html: out,
        headings,
    })
}

/// A fenced code block, highlighted.
pub fn code_block(code: &str, language: &str) -> String {
    let class = if language.is_empty() {
        String::new()
    } else {
        format!(" class=\"language-{}\"", escape(language))
    };
    format!(
        "<pre class=\"block\"><code{class}>{}</code></pre>\n",
        highlight(code.strip_suffix('\n').unwrap_or(code), language)
    )
}

/// Renders a line of Markdown without its paragraph element.
pub fn inline(text: &str) -> Result<String, Error> {
    let rendered = render(text, &mut |url| Ok(url.to_owned()))?.html;
    let trimmed = rendered.trim();
    Ok(trimmed
        .strip_prefix("<p>")
        .and_then(|rest| rest.strip_suffix("</p>"))
        .unwrap_or(trimmed)
        .to_owned())
}

/// The text of Markdown, without its markup, on one line.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    for event in Parser::new_ext(text, options()) {
        match event {
            Event::Text(t) | Event::Code(t) => out.push_str(&t),
            Event::SoftBreak | Event::HardBreak => out.push(' '),
            _ => {}
        }
    }
    out
}

fn rewrite<'a>(
    event: Event<'a>,
    link: &mut dyn FnMut(&str) -> Result<String, Error>,
) -> Result<Event<'a>, Error> {
    Ok(match event {
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: CowStr::from(link(&dest_url)?),
            title,
            id,
        }),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Image {
            link_type,
            dest_url: CowStr::from(link(&dest_url)?),
            title,
            id,
        }),
        other => other,
    })
}

fn heading_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// The anchor GitHub derives from a heading: lowercase, with spaces as
/// hyphens and every character other than letters, digits, hyphens and
/// underscores removed.
pub fn slug(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

/// `id`, or with `-1`, `-2` and so on appended when it is taken.
fn unique(id: &str, used: &mut Vec<String>) -> String {
    let mut candidate = id.to_owned();
    let mut number = 0;
    while used.contains(&candidate) {
        number += 1;
        candidate = format!("{id}-{number}");
    }
    used.push(candidate.clone());
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_follow_github() {
        assert_eq!(slug("Formats and options"), "formats-and-options");
        assert_eq!(
            slug("The `Converter` class: 2.0!"),
            "the-converter-class-20"
        );
        assert_eq!(slug("Errors & warnings"), "errors--warnings");
        let rendered = render("# A\n\n## B\n\n## B\n", &mut |u| Ok(u.to_owned())).unwrap();
        let ids: Vec<_> = rendered.headings.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "b-1"]);
        assert!(
            rendered
                .html
                .contains("<h2 id=\"b-1\">B<a class=\"anchor\" href=\"#b-1\"")
        );
    }

    #[test]
    fn links_are_rewritten_and_tables_wrapped() {
        let rendered = render(
            "See [usage](02-usage.md#x).\n\n| a |\n| - |\n| 1 |\n",
            &mut |url| Ok(format!("/{url}")),
        )
        .unwrap();
        assert!(
            rendered
                .html
                .contains("<a href=\"/02-usage.md#x\">usage</a>")
        );
        assert!(rendered.html.contains("<div class=\"table-wrap\"><table>"));
        assert!(render("[x](y)", &mut |_| Err("no".into())).is_err());
    }

    #[test]
    fn code_blocks_are_highlighted_and_inline_text_unwrapped() {
        let rendered = render("```python\nx = 1\n```\n", &mut |u| Ok(u.to_owned())).unwrap();
        assert_eq!(
            rendered.html,
            "<pre class=\"block\"><code class=\"language-python\">x = <span class=\"hl-n\">1</span></code></pre>\n"
        );
        assert_eq!(
            inline("*Done*: `a<b`").unwrap(),
            "<em>Done</em>: <code>a&lt;b</code>"
        );
        assert_eq!(plain("A [link](x) and `code`."), "A link and code.");
    }
}
