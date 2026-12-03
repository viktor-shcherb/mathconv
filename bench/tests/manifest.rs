//! The manifest accounts for every formula of the benchmark set: each
//! file is listed, and each of its lines is either a corpus row of a
//! listed document or a described synthetic formula.

#![allow(clippy::unwrap_used, reason = "test helpers stop at the first error")]
#![allow(
    clippy::indexing_slicing,
    reason = "test helpers stop at the first error"
)]

use std::collections::BTreeSet;
use std::path::Path;

use toml_edit::DocumentMut;

fn formulas() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/formulas"))
}

#[test]
fn every_line_has_one_source() {
    let manifest: DocumentMut = std::fs::read_to_string(formulas().join("manifest.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let documents: BTreeSet<i64> = manifest["document"]
        .as_array_of_tables()
        .unwrap()
        .iter()
        .map(|document| {
            for field in ["source", "origin", "licence"] {
                assert!(
                    document[field]
                        .as_str()
                        .is_some_and(|text| !text.is_empty())
                );
            }
            document["id"].as_integer().unwrap()
        })
        .collect();

    let listed = manifest["file"].as_array_of_tables().unwrap();
    let files = mathconv_bench::load(formulas()).unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|file| file["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        files
            .iter()
            .map(|file| file.name.as_str())
            .collect::<Vec<_>>(),
        "the manifest lists the files of the directory in name order"
    );
    for (listed, file) in listed.iter().zip(&files) {
        let count = file.formulas.len();
        assert_eq!(
            listed["formulas"].as_integer().unwrap(),
            i64::try_from(count).unwrap()
        );
        assert!(
            file.formulas.iter().all(|formula| !formula.is_empty()),
            "{}",
            file.name
        );
        let mut lines = BTreeSet::new();
        for (key, field) in [("real", "document"), ("synthetic", "about")] {
            let Some(entries) = listed.get(key).and_then(|entries| entries.as_array()) else {
                continue;
            };
            for entry in entries {
                let entry = entry.as_inline_table().unwrap();
                let line = entry["line"].as_integer().unwrap();
                assert!(
                    lines.insert(line),
                    "{}: line {line} listed twice",
                    file.name
                );
                assert!(
                    entry.contains_key(field),
                    "{}: line {line}: no {field}",
                    file.name
                );
                if key == "real" {
                    let document = entry["document"].as_integer().unwrap();
                    assert!(documents.contains(&document), "{}: line {line}", file.name);
                    assert_eq!(entry["id"].as_str().unwrap().len(), 16);
                }
            }
        }
        let expected: BTreeSet<i64> = (1..=i64::try_from(count).unwrap()).collect();
        assert_eq!(lines, expected, "{}: every line has one source", file.name);
    }
}
