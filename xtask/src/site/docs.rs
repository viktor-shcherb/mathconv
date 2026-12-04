//! The documentation of `docs/`, rendered into `/docs/`.
//!
//! Each page is `docs/<section>/NN-slug.md`, in the section `guide`, for
//! users, or `internals`, for contributors. Its first line is its `# `
//! title and its first paragraph a summary, which is also the page's meta
//! description. The number orders the pages and is left out of the
//! address: `docs/guide/02-python-api.md` becomes `/docs/guide/python-api/`.
//! Links to other pages are rewritten to their addresses, and links to
//! other files of the repository to GitHub at the commit of the build. A
//! file that breaks these rules fails the build.

use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::Error;

use super::markdown::{self, Heading};
use super::template::{self, Page, Width, escape, root_of};
use super::{Context, REPOSITORY};

/// The sections: directory, title and who they are for.
const SECTIONS: [(&str, &str, &str); 2] = [
    (
        "guide",
        "Guide",
        "Using mathconv from Python and Rust, and what its output looks like.",
    ),
    (
        "internals",
        "Internals",
        "How mathconv works inside, how it is tested, and how to change it.",
    ),
];

/// Subheadings of the side navigation: the section, the slug of the first
/// page under the subheading, and the subheading. The reference pages
/// close the guide.
const SUBHEADINGS: [(&str, &str, &str); 1] = [("guide", "concepts", "Reference")];

/// The pages about the npm package: section and slug. While the release
/// the site runs does not ship the package, they say so.
const NPM_PAGES: [(&str, &str); 1] = [("guide", "javascript-api")];

/// The index of the documentation for readers on GitHub; the site has
/// its own, at `/docs/`.
const INDEX: &str = "README.md";

pub struct Docs {
    pub sections: Vec<Section>,
}

pub struct Section {
    pub key: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub pages: Vec<Doc>,
}

pub struct Doc {
    pub section: &'static str,
    pub slug: String,
    /// The file, relative to the repository root.
    pub source: String,
    pub title: String,
    /// The summary paragraph, as Markdown.
    pub summary: String,
    body: String,
    /// The anchors of the page's headings, filled when it is rendered.
    anchors: Vec<String>,
}

impl Doc {
    pub fn path(&self) -> String {
        format!("docs/{}/{}/", self.section, self.slug)
    }
}

impl Docs {
    /// Reads every page under `root/docs`.
    pub fn load(root: &Path) -> Result<Docs, Error> {
        let docs = root.join("docs");
        for entry in fs::read_dir(&docs)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name != INDEX && !SECTIONS.iter().any(|(key, _, _)| *key == name) {
                return Err(format!(
                    "docs/{name}: the documentation is in docs/guide/ and docs/internals/, \
                     one NN-slug.md file per page"
                )
                .into());
            }
        }
        let mut sections = Vec::new();
        for (key, title, about) in SECTIONS {
            let directory = docs.join(key);
            let mut names: Vec<String> = fs::read_dir(&directory)
                .map_err(|error| format!("docs/{key}: {error}"))?
                .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
                .collect::<Result<_, _>>()?;
            names.sort();
            let mut pages: Vec<Doc> = Vec::new();
            for name in names {
                let source = format!("docs/{key}/{name}");
                let (number, slug) =
                    file_name(&name).map_err(|error| format!("{source}: {error}"))?;
                if let Some(other) = pages
                    .iter()
                    .find(|page| page.source.contains(&format!("/{number}-")))
                {
                    return Err(
                        format!("{source}: {} has the number {number} too", other.source).into(),
                    );
                }
                let text = fs::read_to_string(directory.join(&name))?;
                let (title, summary, body) =
                    parts(&text).map_err(|error| format!("{source}: {error}"))?;
                let mut doc = Doc {
                    section: key,
                    slug,
                    source,
                    title,
                    summary,
                    body,
                    anchors: Vec::new(),
                };
                let headings = markdown::render(&doc.body, &mut |url| Ok(url.to_owned()))?.headings;
                if headings.iter().any(|heading| heading.level == 1) {
                    return Err(format!("{}: the page has a second `# ` title", doc.source).into());
                }
                doc.anchors = headings.into_iter().map(|heading| heading.id).collect();
                pages.push(doc);
            }
            if pages.is_empty() {
                return Err(format!("docs/{key} has no pages").into());
            }
            sections.push(Section {
                key,
                title,
                about,
                pages,
            });
        }
        for (key, slug) in NPM_PAGES {
            if !sections.iter().any(|section| {
                section.key == key && section.pages.iter().any(|doc| doc.slug == slug)
            }) {
                return Err(format!(
                    "the page docs/{key}/NN-{slug}.md about the npm package is missing"
                )
                .into());
            }
        }
        for (key, slug, subheading) in SUBHEADINGS {
            let found = sections.iter().any(|section| {
                section.key == key && section.pages.iter().any(|doc| doc.slug == slug)
            });
            if !found {
                return Err(format!(
                    "the subheading {subheading} of the documentation starts at docs/{key}/NN-{slug}.md, \
                     which is missing"
                )
                .into());
            }
        }
        Ok(Docs { sections })
    }

    fn pages(&self) -> impl Iterator<Item = &Doc> {
        self.sections
            .iter()
            .flat_map(|section| section.pages.iter())
    }

    /// The address, from a page at `root`, of the one heading with the
    /// anchor `id` in the documentation.
    pub fn anchor(&self, root: &str, id: &str) -> Result<String, Error> {
        let found: Vec<&Doc> = self
            .pages()
            .filter(|doc| doc.anchors.iter().any(|anchor| anchor == id))
            .collect();
        match found[..] {
            [doc] => Ok(format!("{root}{}#{id}", doc.path())),
            [] => Err(format!("no page of the documentation has a section #{id}").into()),
            _ => Err(format!("several pages of the documentation have a section #{id}").into()),
        }
    }

    /// The address, from a page at `root`, of a documentation file given
    /// by its path in the repository, with an optional anchor:
    /// `docs/guide/04-options.md#delimiters`.
    pub fn source_link(&self, root: &str, url: &str) -> Result<String, Error> {
        let (source, fragment) = match url.split_once('#') {
            Some((source, fragment)) => (source, format!("#{fragment}")),
            None => (url, String::new()),
        };
        if source == format!("docs/{INDEX}") {
            return Ok(format!("{root}docs/{fragment}"));
        }
        let page = self
            .pages()
            .find(|page| page.source == source)
            .ok_or_else(|| format!("{source} is no page of the documentation"))?;
        if let Some(anchor) = fragment.strip_prefix('#')
            && !page.anchors.iter().any(|a| a == anchor)
        {
            return Err(format!("{source} has no section #{anchor}").into());
        }
        Ok(format!("{root}{}{fragment}", page.path()))
    }

    /// The pages of the documentation: the index and every document.
    pub fn render(&self, site: &Context) -> Result<Vec<Page>, Error> {
        let mut pages = vec![self.index(site)?];
        let all: Vec<&Doc> = self.pages().collect();
        for (index, doc) in all.iter().enumerate() {
            let previous = index.checked_sub(1).and_then(|i| all.get(i)).copied();
            let next = all.get(index + 1).copied();
            pages.push(self.page(site, doc, previous, next)?);
        }
        Ok(pages)
    }

    /// The side navigation, with the page at `current` marked.
    fn sidebar(&self, site: &Context, root: &str, current: &str) -> String {
        let mut html = String::from("<nav class=\"docs-nav\" aria-label=\"Documentation\">");
        let marked = |path: &str| {
            if path == current {
                " aria-current=\"page\""
            } else {
                ""
            }
        };
        let _ = write!(
            html,
            "<p><a href=\"{root}docs/\"{}>Overview</a></p>",
            marked("docs/")
        );
        for section in &self.sections {
            let _ = write!(
                html,
                "<p class=\"docs-nav-h\">{}</p><ul>",
                escape(section.title)
            );
            for doc in &section.pages {
                if let Some((_, _, subheading)) = SUBHEADINGS
                    .iter()
                    .find(|(key, slug, _)| *key == section.key && *slug == doc.slug)
                {
                    let _ = write!(html, "<li class=\"docs-nav-sub\">{subheading}</li>");
                }
                let path = doc.path();
                let _ = write!(
                    html,
                    "<li><a href=\"{root}{path}\"{}>{}</a></li>",
                    marked(&path),
                    escape(&doc.title)
                );
            }
            html.push_str("</ul>");
        }
        let _ = write!(
            html,
            "<p class=\"docs-version\">The converter on this site runs mathconv {}.</p></nav>",
            escape(&site.engine.version)
        );
        html
    }

    fn index(&self, site: &Context) -> Result<Page, Error> {
        let path = "docs/".to_owned();
        let root = root_of(&path);
        let mut sections = String::new();
        for section in &self.sections {
            let _ = write!(
                sections,
                "<section aria-labelledby=\"{key}\"><h2 id=\"{key}\">{title}</h2><p>{about}</p><ul class=\"doc-list\">",
                key = section.key,
                title = escape(section.title),
                about = escape(section.about)
            );
            for doc in &section.pages {
                let _ = write!(
                    sections,
                    "<li><a href=\"{root}{}\">{}</a><p>{}</p></li>",
                    doc.path(),
                    escape(&doc.title),
                    markdown::inline(&doc.summary)?
                );
            }
            sections.push_str("</ul></section>\n");
        }
        let main = format!(
            "<div class=\"docs\">\n<article class=\"doc\">\n<h1>Documentation</h1>\n\
             <p class=\"lede\">The guide explains how to use mathconv and what its output looks \
             like; the internals describe how it works and how it is tested. The \
             <a href=\"{root}playground/\">playground</a> runs the converter in the browser.</p>\n\
             {sections}</article>\n{}\n</div>\n",
            self.sidebar(site, &root, &path)
        );
        Ok(Page {
            path: path.clone(),
            title: "Documentation · mathconv".to_owned(),
            description:
                "The mathconv documentation: the Python and Rust APIs, the LaTeX and text \
                          output styles, the architecture of the converter and how it is tested."
                    .to_owned(),
            width: Width::Docs,
            section: path,
            head: String::new(),
            main,
            indexed: true,
            article: false,
        })
    }

    fn page(
        &self,
        site: &Context,
        doc: &Doc,
        previous: Option<&Doc>,
        next: Option<&Doc>,
    ) -> Result<Page, Error> {
        let path = doc.path();
        let root = root_of(&path);
        let mut link = |url: &str| self.link(&site.root, &site.commit, doc, &root, url);
        let summary = markdown::inline(&doc.summary)?;
        let rendered = markdown::render(&doc.body, &mut link)?;
        let section = self
            .sections
            .iter()
            .find(|section| section.key == doc.section)
            .ok_or("no section")?;
        let mut pager = String::new();
        if let Some(previous) = previous {
            let _ = write!(
                pager,
                "<a class=\"prev\" href=\"{root}{}\"><span>Previous</span>{}</a>",
                previous.path(),
                escape(&previous.title)
            );
        }
        if let Some(next) = next {
            let _ = write!(
                pager,
                "<a class=\"next\" href=\"{root}{}\"><span>Next</span>{}</a>",
                next.path(),
                escape(&next.title)
            );
        }
        let main = format!(
            "<div class=\"docs\">\n<article class=\"doc\">\n\
             <nav class=\"crumbs\" aria-label=\"Breadcrumb\"><a href=\"{root}docs/\">Docs</a> \
             <span aria-hidden=\"true\">/</span> <a href=\"{root}docs/#{key}\">{section}</a></nav>\n\
             <h1>{title}</h1>\n<p class=\"lede\">{summary}</p>\n{note}{body}\
             <nav class=\"pager\" aria-label=\"Previous and next page\">{pager}</nav>\n\
             <p class=\"edit\"><a href=\"{REPOSITORY}/edit/dev/{source}\">Edit this page on GitHub</a></p>\n\
             </article>\n{sidebar}\n{outline}</div>\n",
            key = section.key,
            section = escape(section.title),
            title = escape(&doc.title),
            body = rendered.html,
            source = doc.source,
            sidebar = self.sidebar(site, &root, &path),
            outline = outline(&rendered.headings),
            note = release_note(site, doc),
        );
        let url = format!("{}{path}", site.url);
        let head = template::structured_data(&serde_json::json!({
            "@context": "https://schema.org",
            "@graph": [
                {
                    "@type": "TechArticle",
                    "headline": doc.title,
                    "description": markdown::plain(&doc.summary),
                    "url": url,
                    "inLanguage": "en",
                    "about": {"@type": "SoftwareApplication", "name": "mathconv", "url": site.url},
                },
                {
                    "@type": "BreadcrumbList",
                    "itemListElement": [
                        {"@type": "ListItem", "position": 1, "name": "Docs", "item": format!("{}docs/", site.url)},
                        {"@type": "ListItem", "position": 2, "name": section.title, "item": format!("{}docs/#{}", site.url, section.key)},
                        {"@type": "ListItem", "position": 3, "name": doc.title, "item": url},
                    ],
                },
            ],
        }));
        Ok(Page {
            path: path.clone(),
            title: format!("{} · mathconv docs", doc.title),
            description: markdown::plain(&doc.summary),
            width: Width::Docs,
            section: "docs/".to_owned(),
            head,
            main,
            indexed: true,
            article: true,
        })
    }

    /// The address a link of `doc` points to from the built page.
    fn link(
        &self,
        repository: &Path,
        commit: &str,
        doc: &Doc,
        root: &str,
        url: &str,
    ) -> Result<String, Error> {
        if url.contains(':') || url.starts_with('#') {
            return Ok(url.to_owned());
        }
        let (target, fragment) = match url.split_once('#') {
            Some((target, fragment)) => (target, format!("#{fragment}")),
            None => (url, String::new()),
        };
        let from = Path::new(&doc.source).parent().unwrap_or(Path::new(""));
        let resolved = normalise(&from.join(target))
            .ok_or_else(|| format!("{}: the link {url} leaves the repository", doc.source))?;
        let resolved = resolved.to_string_lossy().replace('\\', "/");
        if Path::new(&resolved).extension().is_some_and(|e| e == "md")
            && resolved.starts_with("docs/")
        {
            return self
                .source_link(root, &format!("{resolved}{fragment}"))
                .map_err(|error| format!("{}: the link {url}: {error}", doc.source).into());
        }
        let file = repository.join(&resolved);
        let kind = if file.is_dir() {
            "tree"
        } else if file.is_file() {
            "blob"
        } else {
            return Err(format!("{}: the link {url} names a missing file", doc.source).into());
        };
        Ok(format!("{REPOSITORY}/{kind}/{commit}/{resolved}{fragment}"))
    }
}

/// A note on a page whose subject the release the site runs lacks.
fn release_note(site: &Context, doc: &Doc) -> String {
    let about_npm = NPM_PAGES
        .iter()
        .any(|(key, slug)| *key == doc.section && *slug == doc.slug);
    if about_npm && site.engine.npm.is_none() {
        format!(
            "<p class=\"release-note\">The npm package is not part of mathconv {}, the release \
             this site runs; this page describes the development version.</p>\n",
            escape(&site.engine.version)
        )
    } else {
        String::new()
    }
}

/// The outline of a page's sections, for wide screens.
fn outline(headings: &[Heading]) -> String {
    let mut html = String::from(
        "<nav class=\"toc\" aria-label=\"On this page\"><p class=\"toc-h\">On this page</p><ul>",
    );
    for heading in headings.iter().filter(|heading| heading.level <= 3) {
        let _ = write!(
            html,
            "<li class=\"toc-{}\"><a href=\"#{}\">{}</a></li>",
            heading.level,
            heading.id,
            strip_links(&heading.html)
        );
    }
    html.push_str("</ul></nav>");
    html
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

/// The number and the slug of a page's file name, `NN-slug.md`.
pub fn file_name(name: &str) -> Result<(String, String), Error> {
    let stem = name
        .strip_suffix(".md")
        .ok_or("only Markdown pages, NN-slug.md, belong here")?;
    let (number, slug) = stem.split_once('-').ok_or("name the page NN-slug.md")?;
    if number.len() != 2 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return Err("the name starts with a two-digit number, as in 02-python-api.md".into());
    }
    let valid = !slug.is_empty()
        && slug.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
    if !valid {
        return Err("the slug is lowercase words and digits joined by hyphens".into());
    }
    Ok((number.to_owned(), slug.to_owned()))
}

/// The title, the summary paragraph and the rest of a page.
pub fn parts(text: &str) -> Result<(String, String, String), Error> {
    let (first, rest) = text.split_once('\n').ok_or("the page is a single line")?;
    let title = first
        .strip_prefix("# ")
        .filter(|title| !title.trim().is_empty())
        .ok_or("the first line is the page's `# ` title")?;
    let rest = rest
        .strip_prefix('\n')
        .ok_or("a blank line follows the title")?;
    let (summary, body) = rest.split_once("\n\n").unwrap_or((rest, ""));
    let starts_block = summary.starts_with(['#', '-', '*', '>', '|', '`', '<', ' '])
        || summary
            .split_once(". ")
            .is_some_and(|(n, _)| n.bytes().all(|b| b.is_ascii_digit()));
    if summary.trim().is_empty() || starts_block {
        return Err("the title is followed by a one-paragraph summary".into());
    }
    Ok((
        title.trim().to_owned(),
        summary.trim().to_owned(),
        body.to_owned(),
    ))
}

/// A path with `.` and `..` resolved, or `None` when it leaves the root.
fn normalise(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_give_number_and_slug() {
        assert_eq!(
            file_name("02-python-api.md").unwrap(),
            ("02".to_owned(), "python-api".to_owned())
        );
        assert!(file_name("2-api.md").is_err());
        assert!(file_name("02-Python.md").is_err());
        assert!(file_name("02-a--b.md").is_err());
        assert!(file_name("02-api.txt").is_err());
        assert!(file_name("02.md").is_err());
    }

    #[test]
    fn pages_start_with_title_and_summary() {
        let (title, summary, body) =
            parts("# Usage\n\nThe API,\nin short.\n\n## A\n\nText.\n").unwrap();
        assert_eq!(title, "Usage");
        assert_eq!(summary, "The API,\nin short.");
        assert_eq!(body, "## A\n\nText.\n");
        assert!(parts("Usage\n\nSummary.\n").is_err());
        assert!(parts("# Usage\nSummary.\n").is_err());
        assert!(parts("# Usage\n\n## A\n").is_err());
        assert!(parts("# Usage\n\n- item\n").is_err());
    }

    #[test]
    fn paths_are_normalised_within_the_repository() {
        assert_eq!(
            normalise(Path::new("docs/guide/../internals/01-a.md")).unwrap(),
            PathBuf::from("docs/internals/01-a.md")
        );
        assert_eq!(normalise(Path::new("docs/../../x")), None);
    }

    fn doc(section: &'static str, slug: &str, source: &str) -> Doc {
        Doc {
            section,
            slug: slug.to_owned(),
            source: source.to_owned(),
            title: slug.to_owned(),
            summary: String::new(),
            body: String::new(),
            anchors: vec!["throughput".to_owned()],
        }
    }

    #[test]
    fn links_between_pages_and_to_files_are_rewritten() {
        let docs = Docs {
            sections: vec![Section {
                key: "guide",
                title: "Guide",
                about: "",
                pages: vec![
                    doc("guide", "usage", "docs/guide/01-usage.md"),
                    doc("guide", "testing", "docs/guide/02-testing.md"),
                ],
            }],
        };
        let repository = crate::root();
        let from = docs.sections[0].pages.first().unwrap();
        let link = |url: &str| docs.link(&repository, "abc", from, "../../../", url);
        assert_eq!(
            link("02-testing.md#throughput").unwrap(),
            "../../../docs/guide/testing/#throughput"
        );
        assert!(link("02-testing.md#missing").is_err());
        assert_eq!(link("#here").unwrap(), "#here");
        assert_eq!(
            link("https://example.org/a.md").unwrap(),
            "https://example.org/a.md"
        );
        assert_eq!(
            link("../../CONTRIBUTING.md#licence").unwrap(),
            format!("{REPOSITORY}/blob/abc/CONTRIBUTING.md#licence")
        );
        assert_eq!(
            link("../../crates").unwrap(),
            format!("{REPOSITORY}/tree/abc/crates")
        );
        assert!(link("03-missing.md").is_err());
        assert!(link("../../no-such-file.txt").is_err());
        assert!(link("../../../outside").is_err());
        assert!(docs.anchor("", "throughput").is_err());
    }
}
