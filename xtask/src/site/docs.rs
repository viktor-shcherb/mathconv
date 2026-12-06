//! One tree of documentation, `docs/`, rendered under an address prefix
//! such as `/docs/`.
//!
//! The rules that a tree follows are the contract between the
//! documentation and this generator, and every release's tree is held to
//! them, so they stay few. `docs/` holds `README.md`, the index for readers
//! on GitHub, and a directory for each section, `guide` for users and
//! `internals` for contributors, and nothing else. Each page is
//! `docs/<section>/NN-slug.md`; its first line is its `# ` title and its
//! first paragraph a summary, which is also the page's meta description,
//! and it has no other `# ` heading. The number orders the pages and is
//! left out of the address: `docs/guide/02-python-api.md` becomes
//! `guide/python-api/` under the prefix. Links to other pages, with their
//! anchors, must exist in the same tree and are rewritten to their
//! addresses; links to other files of the repository must exist in the
//! same tree and lead to GitHub at its revision. A file that breaks these
//! rules fails the build.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::Error;

use super::REPOSITORY;
use super::markdown;
use super::template::{self, Page, Width, escape, root_of};
use super::versions::Library;

/// The sections: directory, title and who they are for.
pub const SECTIONS: [(&str, &str, &str); 2] = [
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

/// Subheadings of the side navigation: the section, the slug of the page
/// under the subheading, and the subheading, shown where the page exists.
/// The reference pages close the guide.
const SUBHEADINGS: [(&str, &str, &str); 1] = [("guide", "concepts", "Reference")];

/// The index of the documentation for readers on GitHub; the site has
/// its own.
const INDEX: &str = "README.md";

/// Where a tree of documentation comes from: a directory that holds its
/// `docs/`, and the revision its links to other files name.
#[derive(Clone)]
pub struct Origin {
    pub dir: PathBuf,
    /// The tag or the commit.
    pub revision: String,
    /// Whether the tree is that of a release tag, which errors name.
    pub tag: bool,
    /// The paths of the tree and whether each is a file, `blob`, or a
    /// directory, `tree`, when they are not those of `dir`.
    paths: Option<BTreeMap<String, &'static str>>,
}

impl Origin {
    /// The working tree at `dir`, at the commit `commit`.
    pub fn working_tree(dir: &Path, commit: &str) -> Origin {
        Origin {
            dir: dir.to_owned(),
            revision: commit.to_owned(),
            tag: false,
            paths: None,
        }
    }

    /// The documentation of `tag`, extracted into `dir`, with the paths of
    /// the tag's whole tree.
    pub fn tag(dir: PathBuf, tag: &str, paths: BTreeMap<String, &'static str>) -> Origin {
        Origin {
            dir,
            revision: tag.to_owned(),
            tag: true,
            paths: Some(paths),
        }
    }

    /// Whether a path of the tree is a file, `blob`, or a directory, `tree`.
    fn kind(&self, path: &str) -> Option<&'static str> {
        if let Some(paths) = &self.paths {
            return paths.get(path).copied();
        }
        let file = self.dir.join(path);
        if file.is_dir() {
            Some("tree")
        } else if file.is_file() {
            Some("blob")
        } else {
            None
        }
    }

    /// An error of this tree, naming the tag when it is a release's.
    pub fn error(&self, error: impl std::fmt::Display) -> Error {
        if self.tag {
            format!("{}: {error}", self.revision).into()
        } else {
            error.to_string().into()
        }
    }
}

pub struct Docs {
    pub sections: Vec<Section>,
    /// The address prefix, such as `docs/` or `docs/0.1.0a4/`.
    pub base: String,
    origin: Origin,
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
    /// The address of the page, under the prefix of its tree.
    pub path: String,
    body: String,
    /// The anchors of the page's headings.
    anchors: Vec<String>,
}

impl Doc {
    /// The page's place in every tree: `section/slug`.
    pub fn key(&self) -> String {
        format!("{}/{}", self.section, self.slug)
    }
}

impl Docs {
    /// Reads every page of the tree, to be rendered under `base`.
    pub fn load(origin: Origin, base: String) -> Result<Docs, Error> {
        let sections =
            read(&origin.dir.join("docs"), &base).map_err(|error| origin.error(error))?;
        Ok(Docs {
            sections,
            base,
            origin,
        })
    }

    pub fn pages(&self) -> impl Iterator<Item = &Doc> {
        self.sections
            .iter()
            .flat_map(|section| section.pages.iter())
    }

    /// Whether the tree has the page `section/slug`.
    pub fn has(&self, key: &str) -> bool {
        self.pages().any(|doc| doc.key() == key)
    }

    /// The address, from a page at `root`, of the one heading with the
    /// anchor `id` in the documentation.
    pub fn anchor(&self, root: &str, id: &str) -> Result<String, Error> {
        let found: Vec<&Doc> = self
            .pages()
            .filter(|doc| doc.anchors.iter().any(|anchor| anchor == id))
            .collect();
        match found[..] {
            [doc] => Ok(format!("{root}{}#{id}", doc.path)),
            [] => Err(format!("no page of the documentation has a section #{id}").into()),
            _ => Err(format!("several pages of the documentation have a section #{id}").into()),
        }
    }

    /// The file of this tree's page that `source`, the file of a page in
    /// another tree, such as `docs/guide/11-latex-style.md`, stands for:
    /// the page of the same section and slug, whatever its number.
    pub fn counterpart(&self, source: &str) -> Option<&str> {
        let (section, name) = source.strip_prefix("docs/")?.split_once('/')?;
        let key = format!("{section}/{}", file_name(name).ok()?.1);
        self.pages()
            .find(|page| page.key() == key)
            .map(|page| page.source.as_str())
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
            return Ok(format!("{root}{}{fragment}", self.base));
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
        Ok(format!("{root}{}{fragment}", page.path))
    }

    /// The pages of the tree, the `edition` of `library`: the index and
    /// every document. `url` is the address of the site.
    pub fn render(&self, library: &Library, edition: usize, url: &str) -> Result<Vec<Page>, Error> {
        let mut pages = vec![self.index(library, edition)?];
        let all: Vec<&Doc> = self.pages().collect();
        for (index, doc) in all.iter().enumerate() {
            let previous = index.checked_sub(1).and_then(|i| all.get(i)).copied();
            let next = all.get(index + 1).copied();
            pages.push(
                self.page(library, edition, url, doc, previous, next)
                    .map_err(|error| self.origin.error(error))?,
            );
        }
        Ok(pages)
    }

    /// The side navigation, with the page at `key` marked, below the
    /// version menu.
    fn sidebar(&self, library: &Library, edition: usize, root: &str, key: &str) -> String {
        format!(
            "<nav class=\"side-nav\" aria-label=\"Documentation\">{}{}</nav>",
            library.menu(root, Some((edition, key))),
            self.contents(root, key)
        )
    }

    /// The same navigation for the header menu of narrow screens, below
    /// the links of the site: the versions as a list, then the pages.
    fn menu_group(&self, library: &Library, edition: usize, root: &str, key: &str) -> String {
        format!(
            "<nav class=\"menu-docs\" aria-label=\"Documentation\"><p class=\"nav-h\">Documentation</p>\
             <div class=\"menu-versions\"><span>Version</span>{}</div>{}</nav>",
            library.choices(root, Some((edition, key))),
            self.contents(root, key)
        )
    }

    /// The pages as lists by section, with the page at `key` marked.
    fn contents(&self, root: &str, key: &str) -> String {
        let mut html = String::new();
        let marked = |this: &str| {
            if this == key {
                " aria-current=\"page\""
            } else {
                ""
            }
        };
        let _ = write!(
            html,
            "<p><a href=\"{root}{}\"{}>Overview</a></p>",
            self.base,
            marked("")
        );
        for section in &self.sections {
            let _ = write!(html, "<p class=\"nav-h\">{}</p><ul>", escape(section.title));
            for doc in &section.pages {
                if let Some((_, _, subheading)) = SUBHEADINGS
                    .iter()
                    .find(|(key, slug, _)| *key == section.key && *slug == doc.slug)
                {
                    let _ = write!(html, "<li class=\"nav-sub\">{subheading}</li>");
                }
                let _ = write!(
                    html,
                    "<li><a href=\"{root}{}\"{}>{}</a></li>",
                    doc.path,
                    marked(&doc.key()),
                    escape(&doc.title)
                );
            }
            html.push_str("</ul>");
        }
        html
    }

    fn index(&self, library: &Library, edition: usize) -> Result<Page, Error> {
        let path = self.base.clone();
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
                    doc.path,
                    escape(&doc.title),
                    markdown::inline(&doc.summary)?
                );
            }
            sections.push_str("</ul></section>\n");
        }
        let headings: Vec<markdown::Heading> = self
            .sections
            .iter()
            .map(|section| markdown::Heading {
                level: 2,
                id: section.key.to_owned(),
                html: escape(section.title),
            })
            .collect();
        let article = format!(
            "<h1>Documentation</h1>\n\
             <p class=\"lede\">The guide explains how to use mathconv and what its output looks \
             like; the internals describe how it works and how it is tested. The \
             <a href=\"{root}playground/\">playground</a> runs the converter in the browser, and \
             the <a href=\"{REPOSITORY}/blob/main/CHANGELOG.md\">changelog</a> lists what changed \
             in each release.</p>\n{}{}\n{sections}",
            library.notice(edition, "", &root),
            template::outline(&headings, 2),
        );
        let main = template::frame(&self.sidebar(library, edition, &root, ""), &article);
        Ok(Page {
            title: "Documentation · mathconv".to_owned(),
            description:
                "The mathconv documentation: the Python and Rust APIs, the LaTeX and text \
                          output styles, the architecture of the converter and how it is tested."
                    .to_owned(),
            width: Width::Frame,
            section: "docs/".to_owned(),
            head: String::new(),
            main,
            index: library.index(edition, ""),
            versions: Some(library.menu(&root, Some((edition, "")))),
            navigation: Some(self.menu_group(library, edition, &root, "")),
            article: false,
            path,
        })
    }

    fn page(
        &self,
        library: &Library,
        edition: usize,
        url: &str,
        doc: &Doc,
        previous: Option<&Doc>,
        next: Option<&Doc>,
    ) -> Result<Page, Error> {
        let path = doc.path.clone();
        let key = doc.key();
        let root = root_of(&path);
        let mut link = |target: &str| self.link(doc, &root, target);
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
                previous.path,
                escape(&previous.title)
            );
        }
        if let Some(next) = next {
            let _ = write!(
                pager,
                "<a class=\"next\" href=\"{root}{}\"><span>Next</span>{}</a>",
                next.path,
                escape(&next.title)
            );
        }
        let article = format!(
            "<nav class=\"crumbs\" aria-label=\"Breadcrumb\"><a href=\"{root}{base}\">Docs</a> \
             <span aria-hidden=\"true\">/</span> <a href=\"{root}{base}#{section_key}\">{section}</a></nav>\n\
             <h1>{title}</h1>\n<p class=\"lede\">{summary}</p>\n{note}{outline}\n{body}\
             <nav class=\"pager\" aria-label=\"Previous and next page\">{pager}</nav>\n\
             <p class=\"edit\">{source}</p>\n",
            base = self.base,
            section_key = section.key,
            section = escape(section.title),
            title = escape(&doc.title),
            body = rendered.html,
            source = library.source(edition, &doc.source),
            note = library.notice(edition, &key, &root),
            outline = template::outline(&rendered.headings, 3),
        );
        let main = template::frame(&self.sidebar(library, edition, &root, &key), &article);
        let address = format!("{url}{path}");
        let head = template::structured_data(&serde_json::json!({
            "@context": "https://schema.org",
            "@graph": [
                {
                    "@type": "TechArticle",
                    "headline": doc.title,
                    "description": markdown::plain(&doc.summary),
                    "url": address,
                    "inLanguage": "en",
                    "about": {"@type": "SoftwareApplication", "name": "mathconv", "url": url},
                },
                {
                    "@type": "BreadcrumbList",
                    "itemListElement": [
                        {"@type": "ListItem", "position": 1, "name": "Docs", "item": format!("{url}{}", self.base)},
                        {"@type": "ListItem", "position": 2, "name": section.title, "item": format!("{url}{}#{}", self.base, section.key)},
                        {"@type": "ListItem", "position": 3, "name": doc.title, "item": address},
                    ],
                },
            ],
        }));
        Ok(Page {
            title: format!("{} · mathconv docs", doc.title),
            description: markdown::plain(&doc.summary),
            width: Width::Frame,
            section: "docs/".to_owned(),
            head,
            main,
            index: library.index(edition, &key),
            versions: Some(library.menu(&root, Some((edition, &key)))),
            navigation: Some(self.menu_group(library, edition, &root, &key)),
            article: true,
            path,
        })
    }

    /// The address a link of `doc` points to from the built page.
    fn link(&self, doc: &Doc, root: &str, url: &str) -> Result<String, Error> {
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
        let kind = self
            .origin
            .kind(&resolved)
            .ok_or_else(|| format!("{}: the link {url} names a missing file", doc.source))?;
        Ok(format!(
            "{REPOSITORY}/{kind}/{}/{resolved}{fragment}",
            self.origin.revision
        ))
    }
}

/// The sections of the tree at `docs`, with addresses under `base`.
fn read(docs: &Path, base: &str) -> Result<Vec<Section>, Error> {
    for entry in fs::read_dir(docs).map_err(|error| format!("docs: {error}"))? {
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
            let (number, slug) = file_name(&name).map_err(|error| format!("{source}: {error}"))?;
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
            let headings = markdown::render(&body, &mut |url| Ok(url.to_owned()))?.headings;
            if headings.iter().any(|heading| heading.level == 1) {
                return Err(format!("{source}: the page has a second `# ` title").into());
            }
            pages.push(Doc {
                section: key,
                path: format!("{base}{key}/{slug}/"),
                slug,
                source,
                title,
                summary,
                body,
                anchors: headings.into_iter().map(|heading| heading.id).collect(),
            });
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
    Ok(sections)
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
pub mod tests {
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

    /// Trees of documentation written into a directory of the target
    /// directory, removed when the fixture is dropped.
    pub struct Fixture {
        dir: PathBuf,
    }

    impl Fixture {
        pub fn new(name: &str) -> Fixture {
            let dir = crate::npm::target_dir()
                .join("site-docs-tests")
                .join(format!("{name}-{}", std::process::id()));
            if dir.exists() {
                fs::remove_dir_all(&dir).unwrap();
            }
            fs::create_dir_all(&dir).unwrap();
            Fixture { dir }
        }

        /// A tree with `files`, each a path and its text.
        pub fn tree(&self, name: &str, files: &[(&str, &str)]) -> Origin {
            let dir = self.dir.join(name);
            for (path, text) in files {
                let file = dir.join(path);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, text).unwrap();
            }
            Origin::working_tree(&dir, "abc")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    /// The page at `path`.
    pub fn page<'a>(pages: &'a [Page], path: &str) -> &'a Page {
        pages
            .iter()
            .find(|page| page.path == path)
            .unwrap_or_else(|| panic!("no page {path}"))
    }

    #[test]
    fn links_between_pages_and_to_files_are_rewritten() {
        let fixture = Fixture::new("links");
        let origin = fixture.tree(
            "tree",
            &[
                ("docs/guide/01-usage.md", "# Usage\n\nU.\n"),
                (
                    "docs/guide/02-testing.md",
                    "# Testing\n\nT.\n\n## Throughput\n",
                ),
                ("docs/internals/01-x.md", "# X\n\nX.\n"),
                ("CONTRIBUTING.md", "C"),
                ("crates/a.rs", ""),
            ],
        );
        let docs = Docs::load(origin, "docs/".to_owned()).unwrap();
        let from = docs.sections[0].pages.first().unwrap();
        let link = |url: &str| docs.link(from, "../../../", url);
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
        assert!(docs.anchor("", "throughput").is_ok());
        assert!(docs.anchor("", "nothing").is_err());
    }

    #[test]
    fn a_tag_names_files_by_its_own_paths() {
        let fixture = Fixture::new("tag-links");
        let tree = fixture.tree(
            "tree",
            &[
                ("docs/guide/01-a.md", "# A\n\nA.\n"),
                ("docs/internals/01-b.md", "# B\n\nB.\n"),
            ],
        );
        let paths = BTreeMap::from([
            ("src".to_owned(), "tree"),
            ("src/lib.rs".to_owned(), "blob"),
        ]);
        let docs = Docs::load(
            Origin::tag(tree.dir, "v0.1.0", paths),
            "docs/0.1.0/".to_owned(),
        )
        .unwrap();
        let from = docs.sections[0].pages.first().unwrap();
        assert_eq!(from.path, "docs/0.1.0/guide/a/");
        assert_eq!(
            docs.link(from, "", "../../src/lib.rs").unwrap(),
            format!("{REPOSITORY}/blob/v0.1.0/src/lib.rs")
        );
        let error = docs.link(from, "", "../../src/main.rs").unwrap_err();
        assert!(error.to_string().contains("docs/guide/01-a.md"));
    }
}
