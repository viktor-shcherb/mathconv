//! Checks of the built site: every address that a page links to or loads
//! from the site exists, with the anchor it names, and so does every
//! address of the site that the README links to; the sitemap lists
//! exactly the pages that are indexed under their own address; and each
//! of those pages is linked from another page.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::Error;

/// The directories of copied packages, whose files are not checked.
const COPIED: [&str; 2] = ["vendor", "pkg"];

/// The pages of the site: each HTML file, by its path relative to the
/// output directory, with its text.
fn pages(out: &Path) -> Result<BTreeMap<String, String>, Error> {
    let mut pages = BTreeMap::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        for entry in fs::read_dir(out.join(&relative))? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = relative.join(&name);
            if entry.file_type()?.is_dir() {
                if !(relative.as_os_str().is_empty() && COPIED.contains(&name.as_str())) {
                    pending.push(path);
                }
            } else if Path::new(&name).extension().is_some_and(|e| e == "html") {
                let key = path.to_string_lossy().replace('\\', "/");
                pages.insert(key, fs::read_to_string(out.join(&path))?);
            }
        }
    }
    Ok(pages)
}

/// The values of an attribute in HTML, in double quotes.
fn attribute_values<'a>(html: &'a str, name: &str) -> Vec<&'a str> {
    let pattern = format!(" {name}=\"");
    html.match_indices(&pattern)
        .filter_map(|(index, _)| {
            let rest = html.get(index + pattern.len()..)?;
            rest.split('"').next()
        })
        .collect()
}

/// HTML entity references of a URL in an attribute, decoded.
fn unescaped(url: &str) -> String {
    url.replace("&amp;", "&").replace("&quot;", "\"")
}

/// The page file that an address leads to from `page`, and its anchor:
/// `None` for an address on another site.
pub fn resolve(page: &str, url: &str) -> Option<(String, String)> {
    if url.contains(':') || url.starts_with("//") {
        return None;
    }
    let (path, fragment) = url.split_once('#').unwrap_or((url, ""));
    let path = path.split('?').next().unwrap_or_default();
    let mut parts: Vec<&str> = if path.starts_with('/') {
        Vec::new()
    } else {
        let mut base: Vec<&str> = page.split('/').collect();
        base.pop();
        base
    };
    if path.is_empty() {
        return Some((page.to_owned(), fragment.to_owned()));
    }
    for part in path.trim_start_matches('/').split('/') {
        match part {
            "" | "." => {}
            ".." => {
                // Above the root of the site: a file that never exists.
                if parts.pop().is_none() {
                    return Some(("..".to_owned(), String::new()));
                }
            }
            other => parts.push(other),
        }
    }
    let mut file = parts.join("/");
    if path.ends_with('/') || file.is_empty() {
        if !file.is_empty() {
            file.push('/');
        }
        file.push_str("index.html");
    }
    Some((file, fragment.to_owned()))
}

/// Checks the links of every page of the built site in `out`, and the
/// links to the site in `readme`.
pub fn check(out: &Path, site_url: &str, readme: &str) -> Result<(), Error> {
    let pages = pages(out)?;
    let ids: BTreeMap<&str, Vec<&str>> = pages
        .iter()
        .map(|(path, html)| (path.as_str(), attribute_values(html, "id")))
        .collect();
    let mut broken = Vec::new();
    // The pages that another page links to.
    let mut linked = BTreeSet::new();
    for (page, html) in &pages {
        let urls = attribute_values(html, "href")
            .into_iter()
            .chain(attribute_values(html, "src"));
        for raw in urls {
            let url = unescaped(raw);
            let url = url
                .strip_prefix(site_url)
                .map_or(url.clone(), |rest| format!("/{rest}"));
            let Some((file, fragment)) = resolve(page, &url) else {
                continue;
            };
            let exists = out.join(&file).is_file();
            let anchored = fragment.is_empty()
                || fragment.starts_with("s=")
                || ids
                    .get(file.as_str())
                    .is_some_and(|ids| ids.contains(&fragment.as_str()));
            if !exists {
                broken.push(format!("{page}: {raw} leads to a missing {file}"));
            } else if !anchored {
                broken.push(format!("{page}: {raw} names a missing anchor in {file}"));
            } else if file != *page {
                linked.insert(file);
            }
        }
    }
    for (index, _) in readme.match_indices(site_url) {
        let rest = readme.get(index + site_url.len()..).unwrap_or_default();
        let end = rest.find([')', ' ', '>', '"', '\n']).unwrap_or(rest.len());
        let url = format!("/{}", rest.get(..end).unwrap_or_default());
        if let Some((file, fragment)) = resolve("index.html", &url) {
            let anchored = fragment.is_empty()
                || ids
                    .get(file.as_str())
                    .is_some_and(|ids| ids.contains(&fragment.as_str()));
            if !out.join(&file).is_file() || !anchored {
                broken.push(format!(
                    "README.md: {site_url}{} is not on the site",
                    url.trim_start_matches('/')
                ));
            }
        }
    }
    check_sitemap(out, &pages, site_url, &mut broken)?;
    let listed = fs::read_to_string(out.join("sitemap.xml"))?;
    for page in sitemap_pages(&listed, site_url) {
        if !linked.contains(&page) {
            broken.push(format!(
                "{page} is listed in the sitemap but linked from no other page"
            ));
        }
    }
    if broken.is_empty() {
        eprintln!("site: checked the links of {} pages", pages.len());
        Ok(())
    } else {
        Err(format!(
            "the built site has broken links:\n  {}",
            broken.join("\n  ")
        )
        .into())
    }
}

/// The sitemap lists every page that is indexed and is its own canonical
/// page, and only those.
fn check_sitemap(
    out: &Path,
    pages: &BTreeMap<String, String>,
    site_url: &str,
    broken: &mut Vec<String>,
) -> Result<(), Error> {
    let sitemap = fs::read_to_string(out.join("sitemap.xml"))?;
    let listed = sitemap_pages(&sitemap, site_url);
    for (page, html) in pages {
        let indexed = !html.contains("<meta name=\"robots\" content=\"noindex\">");
        let own = format!(
            "{site_url}{}",
            page.strip_suffix("index.html").unwrap_or(page)
        );
        let canonical = html.contains(&format!("<link rel=\"canonical\" href=\"{own}\">"));
        let expected = indexed && canonical;
        if expected != listed.contains(page) {
            broken.push(format!(
                "sitemap.xml: {page} is {}",
                if expected {
                    "not listed"
                } else {
                    "listed but not indexed under its own address"
                }
            ));
        }
    }
    for page in &listed {
        if !pages.contains_key(page) {
            broken.push(format!("sitemap.xml lists a missing {page}"));
        }
    }
    Ok(())
}

/// The page files that a sitemap lists.
fn sitemap_pages(sitemap: &str, site_url: &str) -> Vec<String> {
    sitemap
        .split("<loc>")
        .skip(1)
        .filter_map(|rest| rest.split("</loc>").next())
        .map(|url| {
            let path = url.strip_prefix(site_url).unwrap_or(url);
            format!("{path}index.html")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_resolve_to_page_files() {
        let resolved =
            |page, url| resolve(page, url).map(|(file, fragment)| format!("{file}#{fragment}"));
        assert_eq!(
            resolved("docs/guide/a/index.html", "../b/#x").unwrap(),
            "docs/guide/b/index.html#x"
        );
        assert_eq!(
            resolved("playground/index.html", "../").unwrap(),
            "index.html#"
        );
        assert_eq!(resolved("index.html", "style.css").unwrap(), "style.css#");
        assert_eq!(resolved("404.html", "/docs/").unwrap(), "docs/index.html#");
        assert_eq!(resolved("index.html", "#top").unwrap(), "index.html#top");
        assert_eq!(resolved("index.html", "https://example.org/"), None);
        assert_eq!(resolved("index.html", "mailto:a@b"), None);
        assert_eq!(resolved("index.html", "../x").unwrap(), "..#");
    }

    #[test]
    fn a_listed_page_without_links_to_it_is_reported() {
        let out = crate::npm::target_dir()
            .join("site-links-tests")
            .join(std::process::id().to_string());
        let url = "https://example.org/";
        let page = |links: &str| format!("<link rel=\"canonical\" href=\"{url}{{}}\">{links}");
        let files = [
            ("index.html", page("<a href=\"a/\">").replace("{}", "")),
            ("a/index.html", page("<a href=\"../\">").replace("{}", "a/")),
            ("b/index.html", page("<a href=\"../\">").replace("{}", "b/")),
            (
                "sitemap.xml",
                format!("<loc>{url}</loc><loc>{url}a/</loc><loc>{url}b/</loc>"),
            ),
        ];
        for (path, text) in &files {
            let file = out.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let error = check(&out, url, "").unwrap_err().to_string();
        fs::remove_dir_all(&out).unwrap();
        assert!(
            error.contains("b/index.html is listed in the sitemap but linked from no other page"),
            "{error}"
        );
        assert!(!error.contains("a/index.html"), "{error}");
    }

    #[test]
    fn attributes_are_found() {
        assert_eq!(
            attribute_values("<a href=\"a\" id=\"b\"><img src=\"c\">", "href"),
            ["a"]
        );
        assert_eq!(
            attribute_values("<p id=\"x\"></p><h2 id=\"y\">", "id"),
            ["x", "y"]
        );
    }
}
