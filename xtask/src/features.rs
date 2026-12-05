//! `cargo xtask features`: lints and tests the engine built with each
//! reader and writer pair alone, and with every format, through the
//! Cargo features that the declaration of the formats names.

use mathconv::{FORMATS, Role};

use crate::{Error, run};

/// Lints and tests each build of [`builds`].
pub fn run_all() -> Result<(), Error> {
    for features in builds() {
        eprintln!("features: {}", features.join(", "));
        let selected: Vec<String> = features
            .iter()
            .map(|feature| format!("mathconv/{feature}"))
            .collect();
        let selected = selected.join(",");
        let packages = ["--package", "mathconv", "--package", "mathconv-cases"];
        let build = ["--no-default-features", "--features", &selected];
        run(
            "cargo",
            &[
                &["clippy", "--quiet", "--all-targets"][..],
                &packages,
                &build,
                &["--", "--deny", "warnings"],
            ]
            .concat(),
        )?;
        run(
            "cargo",
            &[&["test", "--quiet"][..], &packages, &build].concat(),
        )?;
    }
    eprintln!("features: all builds passed");
    Ok(())
}

/// The builds that make sense: each reader with each writer, then every
/// format, each as the features of the engine.
pub fn builds() -> Vec<Vec<&'static str>> {
    let features = |role| -> Vec<&'static str> {
        FORMATS
            .iter()
            .filter(|format| format.role == role)
            .map(|format| format.feature)
            .collect()
    };
    let (readers, writers) = (features(Role::Source), features(Role::Target));
    let mut builds: Vec<Vec<&str>> = readers
        .iter()
        .flat_map(|reader| writers.iter().map(move |writer| vec![*reader, *writer]))
        .collect();
    builds.push(FORMATS.iter().map(|format| format.feature).collect());
    builds
}
