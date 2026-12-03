//! The checks of the Python package: its formatting and lints, and the
//! built wheel with its tests, run by `cargo xtask check`.

use std::fs;

use crate::{Error, root, run};

/// Python sources the formatter and linter cover.
const SOURCES: [&str; 3] = ["python", "tests/python", "bench/python"];

const RUFF: &str = "ruff==0.17.6";
const MYPY: &str = "mypy==2.4.1";
const PYTEST: &str = "pytest==9.2.0";
const PYTEST_CODSPEED: &str = "pytest-codspeed==5.0.4";

/// Where the wheel of the check is built.
const WHEEL_DIR: &str = "target/wheel";

/// Checks the formatting and lints of the Python sources.
pub fn lints() -> Result<(), Error> {
    for command in [["format", "--check"], ["check", "--quiet"]] {
        let mut arguments = vec!["--quiet", "--from", RUFF, "ruff"];
        arguments.extend(command);
        arguments.extend(SOURCES);
        run("uvx", &arguments)?;
    }
    Ok(())
}

/// Builds the wheel, then, in an environment that holds only the wheel
/// and the test tools, runs the tests of the installed package and
/// checks the type stubs against the compiled module and the tests
/// against the stubs.
pub fn wheel() -> Result<(), Error> {
    let directory = root().join(WHEEL_DIR);
    if directory.exists() {
        fs::remove_dir_all(&directory)?;
    }
    run(
        "uv",
        &["build", "--quiet", "--wheel", "--out-dir", WHEEL_DIR],
    )?;
    let wheel = fs::read_dir(&directory)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .find(|path| path.extension().is_some_and(|extension| extension == "whl"))
        .ok_or("no wheel was built")?;
    let wheel = wheel.to_string_lossy();
    let installed = |command: &[&str]| {
        let mut arguments = vec![
            "run",
            "--quiet",
            "--no-project",
            "--isolated",
            "--with",
            &wheel,
            "--with",
            PYTEST,
            "--with",
            PYTEST_CODSPEED,
            "--with",
            MYPY,
            "python",
            "-I",
            "-m",
        ];
        arguments.extend(command);
        run("uv", &arguments)
    };
    installed(&["pytest", "--quiet", "tests/python", "bench/python"])?;
    installed(&["mypy.stubtest", "mathconv"])?;
    installed(&["mypy", "tests/python", "bench/python"])
}
