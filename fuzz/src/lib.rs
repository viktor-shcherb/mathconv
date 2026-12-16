//! Shared code of the fuzz targets: the conversion checks and the
//! MathML grammar.

use std::sync::OnceLock;
use std::time::Duration;

use mathconv::{Converter, Source, Target, Workspace};
use mathconv_cases::checks::{self, Limit};

pub mod grammar;

/// The longest a conversion may take: a fixed part and a part in
/// proportion to the input, so that input which makes the time grow
/// faster than its length is reported. Fuzz builds run tens of times
/// slower than release builds, and the machine may be busy, so the
/// constants allow for a throughput far below the real one. The LaTeX
/// reader makes about one node of each byte of MathML read as LaTeX,
/// which a fuzz build on a CI runner converts at about 10 µs a byte.
const LIMIT: Limit = Limit {
    fixed: Duration::from_millis(100),
    per_byte: Duration::from_micros(25),
};

/// Runs the conversion checks on `input` and stops the process, which
/// the fuzzer reports as a finding, when one fails.
///
/// # Panics
///
/// Panics with the message of the failed check.
pub fn check(input: &str) {
    if let Err(message) = checks::check(input, &mut Workspace::new(), LIMIT) {
        panic!("{message}");
    }
}

/// Runs the conversion checks on `input`, markup that the grammar
/// generates, with every converter that reads MathML and with the
/// LaTeX-to-LaTeX converter, and stops the process when one fails. The
/// grammar's markup reaches hundreds of kilobytes, which the LaTeX and
/// text readers take in about one node a byte, so that every converter
/// of theirs would multiply the time of one input past the fuzzer's
/// timeout; the byte target reads its inputs with all of them.
///
/// # Panics
///
/// Panics with the message of the failed check.
pub fn check_markup(input: &str) {
    static CONVERTERS: OnceLock<Vec<(Converter, Target)>> = OnceLock::new();
    let converters = CONVERTERS.get_or_init(|| {
        let mut converters = Vec::new();
        for source in Source::ALL {
            if source.name() == "mathml" {
                converters.extend(checks::converters_from(source));
            }
        }
        if let Some(target) = Target::ALL.iter().find(|target| target.name() == "latex")
            && let Ok(converter) = Converter::from_names("latex", "latex", [])
        {
            converters.push((converter, *target));
        }
        converters
    });
    if let Err(message) = checks::check_with(converters, input, &mut Workspace::new(), LIMIT) {
        panic!("{message}");
    }
}
