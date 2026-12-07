//! `cargo xtask release`: cuts a release from `dev`, and the change
//! fragments that become its release notes.
//!
//! A change that users notice adds a fragment, `changes/<slug>.<category>.md`.
//! A release moves the fragments into `CHANGELOG.md`, sets the version
//! in the root `Cargo.toml`, the one place that defines it, and commits.

use std::fmt;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bench::git;
use crate::{Error, check, root, run as run_command, throughput};

const CHANGES: &str = "changes";
const CHANGELOG: &str = "CHANGELOG.md";
const MANIFEST: &str = "Cargo.toml";
/// Where a release writes its notes, for the body of the GitHub Release.
const NOTES: &str = "target/release-notes.md";
/// The file in `changes/` that describes the fragments and is no fragment.
const FRAGMENT_GUIDE: &str = "README.md";

/// The fragment categories, in the order of a changelog section: the
/// suffix of the file name and the heading.
const CATEGORIES: [(&str, &str); 5] = [
    ("added", "Added"),
    ("changed", "Changed"),
    ("fixed", "Fixed"),
    ("performance", "Performance"),
    ("removed", "Removed"),
];

const USAGE: &str = "\
usage: cargo xtask release <version>
       cargo xtask release --next <version>
       cargo xtask release --verify-tag <tag> <notes-file>";

/// The kind of a pre-release, in the order of its versions.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Pre {
    Alpha,
    Beta,
    Candidate,
}

impl Pre {
    fn prefix(self) -> &'static str {
        match self {
            Pre::Alpha => "a",
            Pre::Beta => "b",
            Pre::Candidate => "rc",
        }
    }
}

/// A version in the form Python writes it: `0.1.0`, `0.1.0a1`, `0.1.0b1`,
/// `0.1.0rc1`, each with an optional `.dev0` suffix for the development
/// versions between releases.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Version {
    release: [u32; 3],
    pre: Option<(Pre, u32)>,
    dev: bool,
}

impl Version {
    fn parse(text: &str) -> Result<Version, Error> {
        let invalid = || format!("`{text}` is not a version such as 0.1.0, 0.1.0a1 or 0.1.0rc1");
        let (rest, dev) = match text.strip_suffix(".dev0") {
            Some(rest) => (rest, true),
            None => (text, false),
        };
        let digits = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        let (numbers, suffix) = rest.split_at(digits);
        let parts = numbers
            .split('.')
            .map(|part| match part {
                "0" => Ok(0),
                p if !p.starts_with('0') => p.parse::<u32>().map_err(|_| ()),
                _ => Err(()),
            })
            .collect::<Result<Vec<u32>, ()>>()
            .map_err(|()| invalid())?;
        let release: [u32; 3] = parts.try_into().map_err(|_| invalid())?;
        let pre = if suffix.is_empty() {
            None
        } else {
            let (kind, digits) = [Pre::Alpha, Pre::Beta, Pre::Candidate]
                .into_iter()
                .find_map(|kind| suffix.strip_prefix(kind.prefix()).map(|n| (kind, n)))
                .ok_or_else(invalid)?;
            let number: u32 = digits.parse().map_err(|_| invalid())?;
            if digits.starts_with('0') {
                return Err(invalid().into());
            }
            Some((kind, number))
        };
        Ok(Version { release, pre, dev })
    }

    /// Parses the form Cargo writes: `0.1.0-a1`, `0.1.0-dev0`, `0.1.0-a2.dev0`.
    fn from_cargo(text: &str) -> Result<Version, Error> {
        Version::parse(&text.replacen("-dev0", ".dev0", 1).replacen('-', "", 1))
    }

    /// The form of the root `Cargo.toml`, which maturin turns back into
    /// the Python form.
    fn cargo(self) -> String {
        let base = self.base();
        match (self.pre, self.dev) {
            (None, false) => base,
            (None, true) => format!("{base}-dev0"),
            (Some((kind, n)), false) => format!("{base}-{}{n}", kind.prefix()),
            (Some((kind, n)), true) => format!("{base}-{}{n}.dev0", kind.prefix()),
        }
    }

    /// The form of the npm package, a semantic version: `0.1.0-alpha.4`
    /// for `0.1.0a4`, `0.1.0-beta.1`, `0.1.0-rc.1`, and `0.1.0-alpha.4.dev.0`
    /// and `0.1.0-dev.0` for the development versions, which are never
    /// published.
    fn npm(self) -> String {
        let mut parts = Vec::new();
        if let Some((kind, n)) = self.pre {
            let name = match kind {
                Pre::Alpha => "alpha",
                Pre::Beta => "beta",
                Pre::Candidate => "rc",
            };
            parts.push(format!("{name}.{n}"));
        }
        if self.dev {
            parts.push("dev.0".to_owned());
        }
        if parts.is_empty() {
            self.base()
        } else {
            format!("{}-{}", self.base(), parts.join("."))
        }
    }

    fn base(self) -> String {
        let [major, minor, patch] = self.release;
        format!("{major}.{minor}.{patch}")
    }

    /// The version a development version continues: the same without `.dev0`.
    fn with_dev(self) -> Version {
        Version { dev: true, ..self }
    }

    /// The order of Python versions: a development version of a final
    /// release comes before its alpha, and `a2.dev0` before `a2`.
    fn key(self) -> ([u32; 3], u8, u32, bool) {
        let (phase, number) = match self.pre {
            None if self.dev => (0, 0),
            Some((kind, n)) => (1 + kind as u8, n),
            None => (4, 0),
        };
        (self.release, phase, number, !self.dev)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.base())?;
        if let Some((kind, n)) = self.pre {
            write!(f, "{}{n}", kind.prefix())?;
        }
        if self.dev {
            write!(f, ".dev0")?;
        }
        Ok(())
    }
}

/// The version of the tree, from `[workspace.package]` of the root manifest.
fn tree_version() -> Result<Version, Error> {
    version_at(&root())
}

/// The version of the tree at `tree`.
fn version_at(tree: &Path) -> Result<Version, Error> {
    manifest_version(&fs::read_to_string(tree.join(MANIFEST))?)
}

/// The version that a root manifest sets in `[workspace.package]`.
fn manifest_version(manifest: &str) -> Result<Version, Error> {
    let line = version_line(manifest).ok_or("no version in [workspace.package]")?;
    Version::from_cargo(quoted(line))
}

/// The version that a release tag such as `v0.1.0a1` names.
fn tag_version(tag: &str) -> Result<Version, Error> {
    Version::parse(
        tag.strip_prefix('v')
            .ok_or("a release tag starts with `v`")?,
    )
}

/// The version of a release tag such as `v0.1.0a1` in the form Python
/// writes it, with a key that orders releases, or `None` when the tag names
/// no release.
pub fn release_of(tag: &str) -> Option<(String, impl Ord + Copy + use<>)> {
    tag_version(tag)
        .ok()
        .filter(|version| !version.dev)
        .map(|version| (version.to_string(), version.key()))
}

/// The version of the tree at `tree` in the form Python writes it.
pub fn published_version(tree: &Path) -> Result<String, Error> {
    Ok(version_at(tree)?.to_string())
}

/// The version of the tree at `tree` in the form of the npm package.
pub fn npm_version(tree: &Path) -> Result<String, Error> {
    Ok(version_at(tree)?.npm())
}

/// The npm version of the release that `tag` names and the dist-tag its
/// package is published under, both read from the tagged tree. The
/// dist-tag is `latest`, which `npm install @mathconv/mathconv` installs,
/// for a release, and for a pre-release as long as the changelog has no
/// release; `next` for a pre-release after the first release.
pub fn npm_release(tag: &str) -> Result<(String, &'static str), Error> {
    let version = tag_version(tag)?;
    let root = root();
    let at_tag = |path: &str| git(&root, &["show", &format!("refs/tags/{tag}:{path}")]);
    let in_tree = manifest_version(&at_tag(MANIFEST)?)?;
    if version != in_tree {
        return Err(
            format!("the tag {tag} does not match the version {in_tree} of its tree").into(),
        );
    }
    Ok((version.npm(), dist_tag(version, &at_tag(CHANGELOG)?)?))
}

fn dist_tag(version: Version, changelog: &str) -> Result<&'static str, Error> {
    if version.dev {
        return Err(format!("{version} is a development version and is not published").into());
    }
    let released = changelog
        .lines()
        .filter_map(heading_version)
        .collect::<Result<Vec<Version>, Error>>()?
        .iter()
        .any(|released| released.pre.is_none());
    Ok(if version.pre.is_none() || !released {
        "latest"
    } else {
        "next"
    })
}

/// The line `version = "..."` of `[workspace.package]`.
fn version_line(manifest: &str) -> Option<&str> {
    let mut in_section = false;
    for line in manifest.lines() {
        if line.starts_with('[') {
            in_section = line.trim() == "[workspace.package]";
        } else if in_section && line.starts_with("version = ") {
            return Some(line);
        }
    }
    None
}

fn quoted(line: &str) -> &str {
    line.split('"').nth(1).unwrap_or_default()
}

/// Sets the version of the tree: the root manifest and the lock file.
fn set_version(version: Version) -> Result<(), Error> {
    let path = root().join(MANIFEST);
    let manifest = fs::read_to_string(&path)?;
    let line = version_line(&manifest).ok_or("no version in [workspace.package]")?;
    let updated = manifest.replacen(line, &format!("version = \"{}\"", version.cargo()), 1);
    fs::write(&path, updated)?;
    run_command("cargo", &["update", "--workspace", "--offline", "--quiet"])
}

/// One change fragment: a plain-language note about a change users see.
#[derive(Debug)]
struct Fragment {
    category: usize,
    name: String,
    text: String,
}

/// Splits a fragment file name `<slug>.<category>.md` into the category
/// index, or says what is wrong with the name.
fn parse_fragment_name(name: &str) -> Result<usize, String> {
    let stem = name
        .strip_suffix(".md")
        .ok_or("the name must end in .<category>.md")?;
    let (slug, category) = stem
        .rsplit_once('.')
        .ok_or("the name must be <slug>.<category>.md")?;
    let slug_ok = !slug.is_empty()
        && slug.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
    if !slug_ok {
        return Err(format!(
            "the slug `{slug}` must be lowercase words joined by hyphens"
        ));
    }
    CATEGORIES
        .iter()
        .position(|(suffix, _)| *suffix == category)
        .ok_or_else(|| {
            let names: Vec<&str> = CATEGORIES.iter().map(|(suffix, _)| *suffix).collect();
            format!(
                "the category `{category}` must be one of: {}",
                names.join(", ")
            )
        })
}

/// Reads and validates the fragments, sorted by category and name.
fn fragments() -> Result<Vec<Fragment>, Error> {
    let directory = root().join(CHANGES);
    let mut found = Vec::new();
    let mut problems = Vec::new();
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == FRAGMENT_GUIDE {
            continue;
        }
        if !entry.file_type()?.is_file() {
            problems.push(format!("{CHANGES}/{name}: only files belong here"));
            continue;
        }
        match parse_fragment_name(&name) {
            Err(problem) => problems.push(format!("{CHANGES}/{name}: {problem}")),
            Ok(category) => {
                let text = fs::read_to_string(entry.path())?.trim().to_owned();
                if text.is_empty() {
                    problems.push(format!("{CHANGES}/{name}: the fragment is empty"));
                } else {
                    found.push(Fragment {
                        category,
                        name,
                        text,
                    });
                }
            }
        }
    }
    if !problems.is_empty() {
        problems.sort();
        return Err(problems.join("\n").into());
    }
    found.sort_by(|a, b| (a.category, &a.name).cmp(&(b.category, &b.name)));
    Ok(found)
}

/// The check of `cargo xtask check`: every fragment has a valid name and
/// some text.
pub fn check_fragments() -> Result<(), Error> {
    fragments().map(|_| ())
}

/// The body of a changelog section: the fragments grouped by category.
fn section_body(fragments: &[Fragment]) -> String {
    let mut body = String::new();
    for (index, (_, heading)) in CATEGORIES.iter().enumerate() {
        let mut in_category = fragments.iter().filter(|f| f.category == index).peekable();
        if in_category.peek().is_none() {
            continue;
        }
        body.push_str("### ");
        body.push_str(heading);
        body.push_str("\n\n");
        for fragment in in_category {
            body.push_str("- ");
            body.push_str(&fragment.text.replace('\n', "\n  "));
            body.push('\n');
        }
        body.push('\n');
    }
    body.trim_end().to_owned() + "\n"
}

/// The changelog with a new section above the newest one.
fn insert_section(changelog: &str, version: Version, date: &str, body: &str) -> String {
    let section = format!("## {version} ({date})\n\n{body}\n");
    let mut offset = 0;
    for line in changelog.split_inclusive('\n') {
        if line.starts_with("## ") {
            return format!("{}{section}{}", &changelog[..offset], &changelog[offset..]);
        }
        offset += line.len();
    }
    let separator = if changelog.ends_with("\n\n") {
        ""
    } else {
        "\n"
    };
    format!("{changelog}{separator}{section}")
        .trim_end()
        .to_owned()
        + "\n"
}

/// The version of a changelog heading `## <version> (<date>)`.
fn heading_version(line: &str) -> Option<Result<Version, Error>> {
    let rest = line.strip_prefix("## ")?;
    Some(Version::parse(rest.split(' ').next().unwrap_or_default()))
}

/// The newest released version, from the first heading of the changelog.
fn latest_released(changelog: &str) -> Result<Option<Version>, Error> {
    changelog.lines().find_map(heading_version).transpose()
}

/// The text of the changelog section of a version, without its heading.
fn notes_for(changelog: &str, version: Version) -> Option<String> {
    let mut lines = changelog.lines();
    lines.find(|line| heading_version(line).and_then(Result::ok) == Some(version))?;
    let body: Vec<&str> = lines.take_while(|line| !line.starts_with("## ")).collect();
    Some(body.join("\n").trim().to_owned() + "\n")
}

/// Today's date in UTC as `YYYY-MM-DD`.
pub fn today() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    date_of_day(i64::try_from(seconds / 86_400).unwrap_or(0))
}

/// The proleptic Gregorian date of a day count since 1970-01-01.
fn date_of_day(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Fails unless the tree is on `dev` with nothing uncommitted.
fn require_clean_dev() -> Result<(), Error> {
    let root = root();
    let branch = git(&root, &["branch", "--show-current"])?;
    if branch != "dev" {
        return Err(format!("releases are cut on `dev`; this tree is on `{branch}`").into());
    }
    if !git(&root, &["status", "--porcelain"])?.is_empty() {
        return Err("the tree has uncommitted changes".into());
    }
    Ok(())
}

fn commit(paths: &[&str], subject: &str, body: &str) -> Result<(), Error> {
    let root = root();
    let mut add = vec!["add", "--all", "--"];
    add.extend(paths);
    git(&root, &add)?;
    git(&root, &["commit", "--quiet", "-m", subject, "-m", body])?;
    Ok(())
}

pub fn run(arguments: &[String]) -> Result<(), Error> {
    match arguments {
        [flag, version] if flag == "--next" => start_next(Version::parse(version)?),
        [flag, tag, notes] if flag == "--verify-tag" => verify_tag(tag, Path::new(notes)),
        [version] if !version.starts_with('-') => release(Version::parse(version)?),
        _ => Err(USAGE.into()),
    }
}

/// Cuts a release: checks the tree, sets the version, moves the
/// fragments into the changelog and commits.
fn release(version: Version) -> Result<(), Error> {
    if version.dev {
        return Err(format!("{version} is a development version and cannot be released").into());
    }
    require_clean_dev()?;
    let root = root();
    let changelog_path = root.join(CHANGELOG);
    let changelog = fs::read_to_string(&changelog_path)?;
    if let Some(latest) = latest_released(&changelog)?
        && version.key() <= latest.key()
    {
        return Err(format!("{version} does not come after the released version {latest}").into());
    }
    if version.key() <= tree_version()?.key() {
        return Err(format!("{version} does not come after the version of the tree").into());
    }
    let tag = format!("v{version}");
    if !git(&root, &["tag", "--list", &tag])?.is_empty() {
        return Err(format!("the tag {tag} exists already").into());
    }
    let fragments = fragments()?;
    if fragments.is_empty() {
        return Err(
            format!("{CHANGES}/ holds no fragments, so there is nothing to release").into(),
        );
    }

    // The release states the speed that continuous integration measured
    // for the commit it releases, which has the code of the release.
    let head = git(&root, &["rev-parse", "HEAD"])?;
    throughput::fetch(&head)?;
    throughput::update_readme()?;
    // The coverage tables state the speed of each conversion as well.
    crate::eval::run(&crate::eval::Mode::Update, false)?;

    check::run()?;

    // The check has confirmed that the generated tables, the coverage
    // table and the speed sentence are current; none of them depends on
    // the version.
    set_version(version)?;
    let body = format!(
        "{}\n{}",
        section_body(&fragments),
        throughput::release_notes_paragraph()?
    );
    fs::write(
        &changelog_path,
        insert_section(&changelog, version, &today(), &body),
    )?;
    let notes_path = root.join(NOTES);
    if let Some(parent) = notes_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&notes_path, &body)?;
    for fragment in &fragments {
        fs::remove_file(root.join(CHANGES).join(&fragment.name))?;
    }
    commit(
        &[
            CHANGES,
            CHANGELOG,
            MANIFEST,
            "Cargo.lock",
            "README.md",
            throughput::FILE,
        ],
        &format!("Release {version}"),
        &format!(
            "Set the version to {version}, move the change fragments into\n{CHANGELOG} and \
             state the speed measured for {}.",
            crate::bench::short(&head)
        ),
    )?;
    let hash = git(&root, &["rev-parse", "HEAD"])?;
    println!(
        "\nCommitted release {version} as {hash}; its notes are in {NOTES}.\n\
         Publishing is your step. Review the commit, then run:\n\n  \
         git push origin dev\n  \
         # wait until `check` and `benchmark-gate` have passed on {hash}\n  \
         git push origin {hash}:main\n  \
         git tag -a {tag} -m \"mathconv {version}\" {hash}\n  \
         git push origin {tag}\n\n\
         When the release is published, start the next version with\n\
         `cargo xtask release --next <version>`."
    );
    Ok(())
}

/// Sets the development version that follows a release, and points the
/// website at the release, whose tag must be in the clone.
fn start_next(next: Version) -> Result<(), Error> {
    if next.dev {
        return Err("give the version of the next release, without .dev0".into());
    }
    require_clean_dev()?;
    let current = tree_version()?;
    if current.dev || next.key() <= current.key() {
        return Err(format!(
            "the tree is at {current}; the next release must come after a released version"
        )
        .into());
    }
    let tag = format!("v{current}");
    if git(&root(), &["tag", "--list", &tag])?.is_empty() {
        return Err(format!("the tag {tag} is missing; push the release and its tag first").into());
    }
    let version = next.with_dev();
    set_version(version)?;
    fs::write(root().join(crate::site::PIN), format!("{tag}\n"))?;
    commit(
        &[MANIFEST, "Cargo.lock", crate::site::PIN],
        &format!("Start development of {next}"),
        &format!(
            "Set the version to {version}, so that builds of `dev` are not mistaken for a\n\
             release, and run the website on the release {tag}."
        ),
    )?;
    println!(
        "\nThe tree is at {version} and the website runs {tag}. Push it with \
         `git push origin dev`, then release the website by starting the `pages` workflow on `dev`."
    );
    Ok(())
}

/// Checks that a tag names the version of the tree, a version that can
/// be released, and writes that version's changelog section to a file.
fn verify_tag(tag: &str, notes_file: &Path) -> Result<(), Error> {
    let version = tag_version(tag)?;
    let in_tree = tree_version()?;
    if version.dev || version != in_tree {
        return Err(format!("the tag {tag} does not match the tree version {in_tree}").into());
    }
    let changelog = fs::read_to_string(root().join(CHANGELOG))?;
    let notes = notes_for(&changelog, version)
        .ok_or_else(|| format!("{CHANGELOG} has no section for {version}"))?;
    fs::write(notes_file, notes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_round_trip_between_python_and_cargo() {
        for (python, cargo) in [
            ("0.1.0", "0.1.0"),
            ("0.1.0a1", "0.1.0-a1"),
            ("1.2.3b12", "1.2.3-b12"),
            ("0.1.0rc1", "0.1.0-rc1"),
            ("0.1.0.dev0", "0.1.0-dev0"),
            ("0.1.0a2.dev0", "0.1.0-a2.dev0"),
        ] {
            assert_eq!(version(python).cargo(), cargo);
            assert_eq!(Version::from_cargo(cargo).unwrap(), version(python));
            assert_eq!(version(python).to_string(), python);
        }
    }

    #[test]
    fn npm_versions_are_semantic_versions() {
        for (python, npm) in [
            ("0.1.0", "0.1.0"),
            ("0.1.0a4", "0.1.0-alpha.4"),
            ("1.2.3b12", "1.2.3-beta.12"),
            ("0.1.0rc1", "0.1.0-rc.1"),
            ("0.1.0.dev0", "0.1.0-dev.0"),
            ("0.1.0a2.dev0", "0.1.0-alpha.2.dev.0"),
        ] {
            assert_eq!(version(python).npm(), npm);
        }
    }

    #[test]
    fn pre_releases_are_latest_until_the_first_release() {
        let alphas = "# Changelog\n\n## 0.1.0a2 (2026-01-02)\n\n## 0.1.0a1 (2026-01-01)\n";
        assert_eq!(dist_tag(version("0.1.0a2"), alphas).unwrap(), "latest");
        let released = "# Changelog\n\n## 0.1.0 (2026-02-01)\n\n## 0.1.0a2 (2026-01-02)\n";
        assert_eq!(dist_tag(version("0.1.0"), released).unwrap(), "latest");
        assert_eq!(dist_tag(version("0.2.0b1"), released).unwrap(), "next");
        assert_eq!(dist_tag(version("0.1.1"), released).unwrap(), "latest");
        assert!(dist_tag(version("0.1.1.dev0"), released).is_err());
    }

    #[test]
    fn malformed_versions_are_refused() {
        for text in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.3a",
            "1.2.3a0",
            "1.2.3c1",
            "v1.2.3",
            "1.2.3-a1",
            "1.2.3.dev1",
        ] {
            assert!(Version::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn versions_are_ordered_as_python_orders_them() {
        assert!(version("0.1.0.dev0").key() < version("0.1.0a1.dev0").key());
        assert!(version("0.1.0a1.dev0").key() < version("0.1.0a1").key());
        assert!(version("0.1.0a2").key() < version("0.1.0b1").key());
        assert!(version("0.1.0rc1").key() < version("0.1.0").key());
        assert!(version("0.1.0").key() < version("0.1.1.dev0").key());
    }

    #[test]
    fn fragment_names_are_validated() {
        assert_eq!(parse_fragment_name("scripts.added.md"), Ok(0));
        assert_eq!(parse_fragment_name("row-rules.performance.md"), Ok(3));
        for name in [
            "scripts.md",
            "scripts.added.txt",
            "Scripts.added.md",
            "-scripts.added.md",
            "a--b.added.md",
            ".added.md",
            "scripts.new.md",
        ] {
            assert!(parse_fragment_name(name).is_err(), "{name}");
        }
    }

    fn fragment(category: usize, name: &str, text: &str) -> Fragment {
        Fragment {
            category,
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn sections_group_fragments_by_category() {
        let body = section_body(&[
            fragment(0, "a.added.md", "Adds a."),
            fragment(0, "b.added.md", "Adds b,\nover two lines."),
            fragment(2, "c.fixed.md", "Fixes c."),
        ]);
        assert_eq!(
            body,
            "### Added\n\n- Adds a.\n- Adds b,\n  over two lines.\n\n### Fixed\n\n- Fixes c.\n"
        );
    }

    #[test]
    fn sections_go_above_the_newest_and_can_be_found_again() {
        let intro = "# Changelog\n\nIntro.\n";
        let first = insert_section(
            intro,
            version("0.1.0a1"),
            "2026-01-02",
            "### Added\n\n- One.\n",
        );
        assert_eq!(
            first,
            "# Changelog\n\nIntro.\n\n## 0.1.0a1 (2026-01-02)\n\n### Added\n\n- One.\n"
        );
        let second = insert_section(
            &first,
            version("0.1.0"),
            "2026-02-03",
            "### Fixed\n\n- Two.\n",
        );
        assert!(second.contains(
            "Intro.\n\n## 0.1.0 (2026-02-03)\n\n### Fixed\n\n- Two.\n\n## 0.1.0a1 (2026-01-02)"
        ));
        assert_eq!(latest_released(&second).unwrap(), Some(version("0.1.0")));
        assert_eq!(latest_released(intro).unwrap(), None);
        assert_eq!(
            notes_for(&second, version("0.1.0a1")).unwrap(),
            "### Added\n\n- One.\n"
        );
        assert_eq!(
            notes_for(&second, version("0.1.0")).unwrap(),
            "### Fixed\n\n- Two.\n"
        );
        assert_eq!(notes_for(&second, version("0.2.0")), None);
    }

    #[test]
    fn dates_are_civil_dates() {
        assert_eq!(date_of_day(0), "1970-01-01");
        assert_eq!(date_of_day(19_782), "2024-02-29");
        assert_eq!(date_of_day(20_790), "2026-12-03");
    }
}
