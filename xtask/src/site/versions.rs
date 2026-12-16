//! The documentation of every release, and the version menu that switches
//! between them.
//!
//! `/docs/` is the documentation of the latest release, the one that
//! `site/engine-release` names, and its addresses are the stable ones that
//! the README and the package pages link to. `/docs/<version>/` is the
//! documentation of each release, rendered from the `docs/` tree of its
//! tag, and `/docs/dev/` that of the commit the site is built from. The
//! releases are the `v*` tags up to the latest whose tree has the layout
//! of [`docs`](super::docs), `docs/guide/` and `docs/internals/`; older
//! tags are skipped. A version starts with a digit and the sections are
//! words other than `dev`, so the three kinds of address never collide.
//!
//! A tag's tree must keep rendering with the current generator: a release
//! whose documentation breaks the rules of [`docs`](super::docs) fails the
//! build with the tag and the file named.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Error, npm, release};

use super::REPOSITORY;
use super::docs::{Docs, Origin, SECTIONS};
use super::template::{Index, Page, escape, fold};

/// The address segment of the development documentation.
pub const DEV: &str = "dev";

/// What an edition of the documentation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The latest release, at `/docs/`.
    Latest,
    /// A release, at `/docs/<version>/`.
    Release,
    /// The commit the site is built from, at `/docs/dev/`.
    Dev,
}

/// One edition of the documentation: its kind, its version (`dev` for the
/// development documentation) and its pages.
pub struct Edition {
    pub kind: Kind,
    pub version: String,
    pub docs: Docs,
}

/// Every edition: the latest release first, then the releases, newest
/// first, then the development documentation.
pub struct Library {
    pub editions: Vec<Edition>,
}

/// The address prefix of an edition.
fn base(kind: Kind, version: &str) -> String {
    match kind {
        Kind::Latest => "docs/".to_owned(),
        Kind::Release => format!("docs/{version}/"),
        Kind::Dev => format!("docs/{DEV}/"),
    }
}

/// Whether a page of the site belongs to a release or to the development
/// documentation rather than to `/docs/` itself.
pub fn versioned(path: &str) -> bool {
    path.strip_prefix("docs/")
        .and_then(|rest| rest.split('/').next())
        .is_some_and(|segment| segment == DEV || segment.starts_with(|c: char| c.is_ascii_digit()))
}

/// Whether a tree has the layout of the documentation: a directory for
/// each section. `is_directory` answers for a path of the tree.
pub fn has_layout(is_directory: impl Fn(&str) -> bool) -> bool {
    SECTIONS
        .iter()
        .all(|(key, _, _)| is_directory(&format!("docs/{key}")))
}

impl Library {
    /// The documentation of the releases, `latest` being the version that
    /// `/docs/` shows, and of the development tree.
    pub fn assemble(
        latest: &str,
        releases: Vec<(String, Origin)>,
        dev: Origin,
    ) -> Result<Library, Error> {
        let origin = releases
            .iter()
            .find(|(version, _)| version == latest)
            .map(|(_, origin)| origin.clone())
            .ok_or_else(|| format!("the latest release {latest} is not among the releases"))?;
        let mut editions = vec![Edition {
            kind: Kind::Latest,
            version: latest.to_owned(),
            docs: Docs::load(origin, base(Kind::Latest, latest))?,
        }];
        for (version, origin) in releases {
            if !version.starts_with(|c: char| c.is_ascii_digit()) {
                return Err(format!("{version} is no release version").into());
            }
            editions.push(Edition {
                kind: Kind::Release,
                docs: Docs::load(origin, base(Kind::Release, &version))?,
                version,
            });
        }
        editions.push(Edition {
            kind: Kind::Dev,
            version: DEV.to_owned(),
            docs: Docs::load(dev, base(Kind::Dev, DEV))?,
        });
        Ok(Library { editions })
    }

    /// Every page of every edition. `url` is the address of the site.
    pub fn render(&self, url: &str) -> Result<Vec<Page>, Error> {
        let mut pages = Vec::new();
        for (index, edition) in self.editions.iter().enumerate() {
            pages.extend(edition.docs.render(self, index, url)?);
        }
        Ok(pages)
    }

    /// The documentation at `/docs/`.
    pub fn latest(&self) -> &Edition {
        &self.editions[0]
    }

    /// The documentation of the working tree, at `/docs/dev/`.
    pub fn dev(&self) -> &Edition {
        &self.editions[self.editions.len() - 1]
    }

    /// The address of the page `key` (`section/slug`, or `""` for the
    /// index) in an edition: the page itself when the edition has it,
    /// otherwise the edition's index.
    pub fn address(&self, edition: usize, key: &str) -> String {
        let docs = &self.editions[edition].docs;
        if key.is_empty() || !docs.has(key) {
            docs.base.clone()
        } else {
            format!("{}{key}/", docs.base)
        }
    }

    /// The version menu at the top of the documentation's navigation: the
    /// version shown, which opens the [`choices`](Library::choices).
    pub fn menu(&self, root: &str, current: Option<(usize, &str)>) -> String {
        let shown = &self.editions[current.map_or(0, |(edition, _)| edition)].version;
        fold(
            "versions",
            &format!(
                "<span class=\"versions-k\">Documentation version</span> {}",
                escape(shown)
            ),
            &self.choices(root, current),
        )
    }

    /// The versions as a list of links. On a page of the documentation,
    /// `current` is its edition and key, and each entry leads to the same
    /// page in that version where it exists, otherwise to the version's
    /// index; on other pages each entry leads to the version's index.
    pub fn choices(&self, root: &str, current: Option<(usize, &str)>) -> String {
        let (shown, key) = current.unwrap_or((0, ""));
        let shown = &self.editions[shown].version;
        let latest = &self.latest().version;
        let mut items = String::new();
        for (index, edition) in self.editions.iter().enumerate() {
            let label = match edition.kind {
                Kind::Latest => format!("latest ({latest})"),
                Kind::Release if edition.version == *latest => continue,
                Kind::Release => edition.version.clone(),
                Kind::Dev => format!("{DEV}, unreleased"),
            };
            let marked = if edition.version == *shown {
                " aria-current=\"true\""
            } else {
                ""
            };
            let _ = write!(
                items,
                "<li><a href=\"{root}{}\"{marked}>{}</a></li>",
                self.address(index, key),
                escape(&label)
            );
        }
        format!("<ul class=\"version-list\">{items}</ul>")
    }

    /// The note at the top of a page that is not the latest release's.
    pub fn notice(&self, edition: usize, key: &str, root: &str) -> String {
        let current = &self.editions[edition];
        let latest = &self.latest().version;
        let reading = match current.kind {
            Kind::Release if current.version != *latest => format!(
                "You are reading the documentation of mathconv {}.",
                escape(&current.version)
            ),
            Kind::Dev => "You are reading the documentation of the development version on the \
                          <code>dev</code> branch, which is not released."
                .to_owned(),
            _ => return String::new(),
        };
        let latest = escape(latest);
        let address = self.address(0, key);
        let pointer = if key.is_empty() || self.latest().docs.has(key) {
            format!(
                "The latest release is {latest}: <a href=\"{root}{address}\">this page in {latest}</a>."
            )
        } else {
            format!(
                "The latest release is {latest}, whose documentation does not have this page: \
                 <a href=\"{root}{address}\">the documentation of {latest}</a>."
            )
        };
        format!("<p class=\"version-note\">{reading} {pointer}</p>\n")
    }

    /// How search engines treat a page: the pages of `/docs/` are
    /// canonical; a release's page points to its twin in `/docs/` when
    /// the latest release has the page, and is its own canonical page
    /// otherwise; the development documentation is not indexed.
    pub fn index(&self, edition: usize, key: &str) -> Index {
        match self.editions[edition].kind {
            Kind::Release if key.is_empty() || self.latest().docs.has(key) => {
                Index::Twin(self.address(0, key))
            }
            Kind::Latest | Kind::Release => Index::Listed,
            Kind::Dev => Index::Hidden,
        }
    }

    /// The link at the end of a page to its source: to edit it on `dev`
    /// for the latest release and the development documentation, to view
    /// it at the tag for the other releases.
    pub fn source(&self, edition: usize, source: &str) -> String {
        let edition = &self.editions[edition];
        match edition.kind {
            Kind::Release => format!(
                "<a href=\"{REPOSITORY}/blob/v{version}/{source}\">View the source of this page \
                 at v{version}</a>",
                version = escape(&edition.version)
            ),
            Kind::Latest | Kind::Dev => {
                format!("<a href=\"{REPOSITORY}/edit/dev/{source}\">Edit this page on GitHub</a>")
            }
        }
    }
}

/// The documentation of the site: the release tags up to `pinned` with
/// the layout, each read from its tag, and the working tree at `commit`.
/// With `all` false, only the release `pinned` is read, for a quick build.
pub fn load(pinned: &str, root: &Path, commit: &str, all: bool) -> Result<Library, Error> {
    let (latest, latest_key) =
        release::release_of(pinned).ok_or_else(|| format!("{pinned} names no release"))?;
    let tags = if all {
        git(root, &["tag", "--list", "v*"])?
            .lines()
            .map(str::to_owned)
            .collect()
    } else {
        vec![pinned.to_owned()]
    };
    let mut releases = Vec::new();
    for tag in tags {
        let Some((version, key)) = release::release_of(&tag) else {
            continue;
        };
        if key > latest_key {
            continue;
        }
        let directories = git(root, &["ls-tree", "-d", "--name-only", &tag, "docs/"])?;
        if !has_layout(|path| directories.lines().any(|line| line == path)) {
            if tag == pinned {
                return Err(format!(
                    "{tag}, the release the site runs, has no documentation in docs/guide/ \
                     and docs/internals/"
                )
                .into());
            }
            continue;
        }
        releases.push((key, version, extract(root, &tag)?));
    }
    releases.sort_by_key(|release| std::cmp::Reverse(release.0));
    let releases = releases
        .into_iter()
        .map(|(_, version, origin)| (version, origin))
        .collect();
    Library::assemble(&latest, releases, Origin::working_tree(root, commit))
}

/// The output of a Git command in `root`.
fn git(root: &Path, arguments: &[&str]) -> Result<String, Error> {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "`git {}` failed: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

/// The documentation of `tag`: its `docs/` extracted once into
/// `target/site-docs/<tag>`, with the paths of the whole tree, which its
/// links may name.
fn extract(root: &Path, tag: &str) -> Result<Origin, Error> {
    let directory: PathBuf = npm::target_dir().join("site-docs").join(tag);
    let complete = directory.join(".extracted");
    if !complete.exists() {
        if directory.exists() {
            fs::remove_dir_all(&directory)?;
        }
        fs::create_dir_all(&directory)?;
        let archive = Command::new("git")
            .args(["archive", "--format=tar", tag, "docs"])
            .current_dir(root)
            .stdout(Stdio::piped())
            .spawn()?;
        let stdout = archive.stdout.ok_or("no output from git archive")?;
        let status = Command::new("tar")
            .arg("-x")
            .arg("-C")
            .arg(&directory)
            .stdin(stdout)
            .status()?;
        if !status.success() {
            return Err(format!("extracting the documentation of {tag} failed").into());
        }
        fs::write(&complete, "")?;
    }
    let mut paths = BTreeMap::new();
    for line in git(root, &["ls-tree", "-r", "-t", tag])?.lines() {
        if let Some((meta, path)) = line.split_once('\t') {
            let kind = if meta.split(' ').nth(1) == Some("tree") {
                "tree"
            } else {
                "blob"
            };
            paths.insert(path.to_owned(), kind);
        }
    }
    Ok(Origin::tag(directory, tag, paths))
}

#[cfg(test)]
mod tests {
    use super::super::docs::tests::{Fixture, page};
    use super::*;

    #[test]
    fn sections_versions_and_dev_cannot_collide() {
        for (key, _, _) in SECTIONS {
            assert_ne!(key, DEV);
            assert!(key.starts_with(|c: char| c.is_ascii_lowercase()));
            assert!(!versioned(&format!("docs/{key}/a/")));
        }
        assert!(versioned("docs/0.1.0a4/guide/a/"));
        assert!(versioned("docs/dev/"));
        assert!(!versioned("docs/"));
        assert!(!versioned("playground/"));
        let (version, _) = release::release_of("v0.1.0a4").unwrap();
        assert_eq!(version, "0.1.0a4");
        assert!(release::release_of("v0.1.0a4.dev0").is_none());
        assert!(release::release_of("latest").is_none());
    }

    #[test]
    fn only_trees_with_a_directory_for_each_section_have_the_layout() {
        let both = ["docs/guide", "docs/internals"];
        assert!(has_layout(|path| both.contains(&path)));
        assert!(!has_layout(|path| path == "docs/guide"));
        assert!(!has_layout(|_| false));
        let fixture = Fixture::new("layout");
        let old = fixture.tree("old", &[("docs/01-concepts.md", "# A\n\nB.\n")]);
        assert!(!has_layout(|path| old.dir.join(path).is_dir()));
        let new = fixture.tree(
            "new",
            &[
                ("docs/guide/01-a.md", "# A\n\nB.\n"),
                ("docs/internals/01-b.md", "# B\n\nC.\n"),
            ],
        );
        assert!(has_layout(|path| new.dir.join(path).is_dir()));
    }

    /// Three releases and the development tree: `gone` exists only in the
    /// oldest release, `new` from the second on, `next` only in `dev`.
    fn library(fixture: &Fixture) -> Library {
        let a = "# A\n\nThe page a.\n\nSee [b](02-gone.md).\n";
        let internals = ("docs/internals/01-x.md", "# X\n\nThe page x.\n");
        let first = fixture.tree(
            "first",
            &[
                ("docs/guide/01-a.md", a),
                ("docs/guide/02-gone.md", "# Gone\n\nRemoved later.\n"),
                internals,
            ],
        );
        let page_a = "# A\n\nThe page a.\n\nSee [new](02-new.md).\n";
        let new = (
            "docs/guide/02-new.md",
            "# New\n\nAdded in the second release.\n",
        );
        let second = fixture.tree("second", &[("docs/guide/01-a.md", page_a), new, internals]);
        let third = fixture.tree("third", &[("docs/guide/01-a.md", page_a), new, internals]);
        let dev = fixture.tree(
            "dev",
            &[
                ("docs/guide/01-a.md", page_a),
                new,
                ("docs/guide/03-next.md", "# Next\n\nNot released.\n"),
                internals,
            ],
        );
        Library::assemble(
            "0.3.0",
            vec![
                ("0.3.0".to_owned(), third),
                ("0.2.0".to_owned(), second),
                ("0.1.0".to_owned(), first),
            ],
            dev,
        )
        .unwrap()
    }

    #[test]
    fn every_edition_has_its_own_addresses() {
        let fixture = Fixture::new("addresses");
        let library = library(&fixture);
        let paths: Vec<String> = library
            .render("https://example.org/")
            .unwrap()
            .into_iter()
            .map(|page| page.path)
            .collect();
        for path in [
            "docs/",
            "docs/guide/a/",
            "docs/guide/new/",
            "docs/0.3.0/guide/new/",
            "docs/0.2.0/guide/a/",
            "docs/0.1.0/guide/gone/",
            "docs/dev/guide/next/",
        ] {
            assert!(
                paths.iter().any(|p| p == path),
                "{path} missing from {paths:?}"
            );
        }
        assert!(!paths.iter().any(|p| p == "docs/guide/gone/"));
        assert!(!paths.iter().any(|p| p == "docs/0.1.0/guide/new/"));
    }

    #[test]
    fn the_menu_leads_to_the_same_page_or_the_version_index() {
        let fixture = Fixture::new("menu");
        let library = library(&fixture);
        let root = "../../../../";
        // On the page that only the oldest release has.
        let menu = library.menu(root, Some((3, "guide/gone")));
        assert!(
            menu.contains(
                "<span class=\"versions-k\">Documentation version</span> 0.1.0</summary>"
            )
        );
        assert!(menu.contains(&format!("<a href=\"{root}docs/\">latest (0.3.0)</a>")));
        assert!(menu.contains(&format!("<a href=\"{root}docs/0.2.0/\">0.2.0</a>")));
        assert!(menu.contains(&format!(
            "<a href=\"{root}docs/0.1.0/guide/gone/\" aria-current=\"true\">0.1.0</a>"
        )));
        assert!(menu.contains(&format!("<a href=\"{root}docs/dev/\">dev, unreleased</a>")));
        // The latest release is listed once, as latest.
        assert!(!menu.contains("docs/0.3.0/"));
        // On a page that every version has.
        let menu = library.menu("../../", Some((0, "guide/a")));
        assert!(
            menu.contains(
                "<a href=\"../../docs/guide/a/\" aria-current=\"true\">latest (0.3.0)</a>"
            )
        );
        assert!(menu.contains("<a href=\"../../docs/0.1.0/guide/a/\">0.1.0</a>"));
        assert!(menu.contains("<a href=\"../../docs/dev/guide/a/\">dev, unreleased</a>"));
        // On a page that only the development documentation has.
        let menu = library.menu("x/", Some((4, "guide/next")));
        assert!(menu.contains("<a href=\"x/docs/\">latest (0.3.0)</a>"));
        assert!(menu.contains("<a href=\"x/docs/dev/guide/next/\" aria-current=\"true\">"));
        // Elsewhere on the site.
        let menu = library.menu("", None);
        assert!(menu.contains("<a href=\"docs/\" aria-current=\"true\">latest (0.3.0)</a>"));
        assert!(menu.contains("<a href=\"docs/0.2.0/\">0.2.0</a>"));
    }

    #[test]
    fn older_and_development_pages_say_so_and_point_to_the_latest() {
        let fixture = Fixture::new("notice");
        let library = library(&fixture);
        assert_eq!(library.notice(0, "guide/a", ""), "");
        assert_eq!(library.notice(1, "guide/a", ""), "");
        let old = library.notice(2, "guide/a", "r/");
        assert!(old.contains("documentation of mathconv 0.2.0. The latest release is 0.3.0"));
        assert!(old.contains("<a href=\"r/docs/guide/a/\">this page in 0.3.0</a>"));
        let gone = library.notice(3, "guide/gone", "r/");
        assert!(gone.contains(
            "does not have this page: <a href=\"r/docs/\">the documentation of 0.3.0</a>"
        ));
        let dev = library.notice(4, "guide/next", "r/");
        assert!(dev.contains("development version"));
        assert!(dev.contains("<a href=\"r/docs/\">"));
    }

    #[test]
    fn canonical_addresses_point_to_the_latest_twin() {
        let fixture = Fixture::new("canonical");
        let library = library(&fixture);
        assert_eq!(library.index(0, "guide/a"), Index::Listed);
        assert_eq!(
            library.index(2, "guide/a"),
            Index::Twin("docs/guide/a/".to_owned())
        );
        assert_eq!(library.index(2, ""), Index::Twin("docs/".to_owned()));
        assert_eq!(library.index(3, "guide/gone"), Index::Listed);
        assert_eq!(library.index(4, "guide/a"), Index::Hidden);
        assert!(
            library
                .source(3, "docs/guide/02-gone.md")
                .contains("/blob/v0.1.0/docs/guide/02-gone.md")
        );
        assert!(
            library
                .source(0, "docs/guide/01-a.md")
                .contains("/edit/dev/docs/guide/01-a.md")
        );
    }

    #[test]
    fn rendered_pages_carry_menu_notice_and_canonical_address() {
        let fixture = Fixture::new("render");
        let library = library(&fixture);
        let pages = library.render("https://example.org/").unwrap();
        let gone = page(&pages, "docs/0.1.0/guide/gone/");
        assert!(gone.main.contains("class=\"version-note\""));
        assert_eq!(gone.index, Index::Listed);
        assert!(
            gone.main
                .contains("docs/0.1.0/guide/gone/\" aria-current=\"true\"")
        );
        let twin = page(&pages, "docs/0.2.0/guide/a/");
        assert_eq!(twin.index, Index::Twin("docs/guide/a/".to_owned()));
        // Links between pages stay within the edition.
        assert!(
            twin.main
                .contains("href=\"../../../../docs/0.2.0/guide/new/\"")
        );
        let latest = page(&pages, "docs/guide/a/");
        assert!(!latest.main.contains("version-note"));
        assert_eq!(page(&pages, "docs/dev/guide/next/").index, Index::Hidden);
    }

    #[test]
    fn a_release_that_breaks_the_rules_names_the_tag_and_the_file() {
        let fixture = Fixture::new("broken");
        let good = fixture.tree(
            "good",
            &[
                ("docs/guide/01-a.md", "# A\n\nB.\n"),
                ("docs/internals/01-b.md", "# B\n\nC.\n"),
            ],
        );
        let mut broken = fixture.tree(
            "broken",
            &[
                ("docs/guide/1-a.md", "# A\n\nB.\n"),
                ("docs/internals/01-b.md", "# B\n\nC.\n"),
            ],
        );
        broken.revision = "v0.1.0".to_owned();
        broken.tag = true;
        let error = Library::assemble(
            "0.2.0",
            vec![
                ("0.2.0".to_owned(), good.clone()),
                ("0.1.0".to_owned(), broken),
            ],
            good,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(error.contains("v0.1.0"), "{error}");
        assert!(error.contains("docs/guide/1-a.md"), "{error}");
    }
}
