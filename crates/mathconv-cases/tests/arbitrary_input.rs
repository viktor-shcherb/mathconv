//! Arbitrary input never makes a conversion panic, take long, or write a
//! raw tag or a control character: random bytes, random markup from
//! MathML fragments, truncations of the test case inputs, long inputs
//! and deep nesting. Every character of the math tree is accounted for.

#![allow(clippy::unwrap_used, reason = "test helpers stop at the first error")]

use std::fs;
use std::path::Path;
use std::time::Duration;

use mathconv::{Converter, FallbackCode, Source, Target, Workspace};
use mathconv_cases::checks::{self, Limit};
use mathconv_cases::{Case, case_paths};

const FRAGMENTS: &[&str] = &[
    "<math>",
    "</math>",
    "<mml:math display=\"block\">",
    "<mrow>",
    "</mrow>",
    "<mi>",
    "</mi>",
    "<mn>",
    "</mn>",
    "<mo>",
    "</mo>",
    "<mo form=prefix stretchy='true'>",
    "<mtext>",
    "</mtext>",
    "<ms>",
    "<mspace width=\"1em\"/>",
    "<msub>",
    "</msub>",
    "<msup>",
    "<msubsup>",
    "<mmultiscripts>",
    "<mprescripts/>",
    "<none/>",
    "<munder>",
    "<mover accent=\"true\">",
    "<munderover>",
    "<mfrac linethickness=\"0\">",
    "</mfrac>",
    "<msqrt>",
    "<mroot>",
    "<mfenced open=\"[\" separators=\";\">",
    "<menclose notation=\"box\">",
    "<mtable columnalign=\"right left\">",
    "<mtr>",
    "<mlabeledtr>",
    "<mtd>",
    "</mtd>",
    "<mstyle mathvariant=\"bold\">",
    "</mstyle>",
    "<mpadded>",
    "<mphantom>",
    "<merror>",
    "<maction selection=\"2\">",
    "<semantics>",
    "</semantics>",
    "<annotation encoding=\"TeX\">",
    "</annotation>",
    "<annotation-xml encoding='MathML-Presentation'>",
    "<apply><plus/>",
    "<mstack>",
    "<mglyph alt=\"",
    "<b>",
    "</b>",
    "<!--",
    "-->",
    "<![CDATA[",
    "]]>",
    "<?xml?>",
    "&alpha;",
    "&#x3B1;",
    "&#0;",
    "&#1;",
    "&#x9F;",
    "&#xFEFF;",
    "&#x2061;",
    "&foo;",
    "&",
    "<",
    ">",
    "x",
    "2",
    "%",
    "\\",
    "$",
    "\u{1}",
    "\u{2061}",
    "\u{1d431}",
    "\u{1d6db}",
    " \u{2009}\u{a0}",
    "\u{2003}",
];

/// The longest any one conversion may take: linear in the input, with
/// room for the test build, where the LaTeX reader makes a node of each
/// letter of a long MathML input read as LaTeX. A conversion that grows
/// faster than its input exceeds it by far on the long inputs.
const LIMIT: Limit = Limit {
    fixed: Duration::from_secs(2),
    per_byte: Duration::from_micros(1),
};

/// Truncation points tried per test case input.
const CUTS: usize = 12;

/// A small deterministic generator of pseudo-random numbers.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).unwrap()).unwrap()
    }
}

fn check(input: &str, workspace: &mut Workspace) {
    checks::check(input, workspace, LIMIT).unwrap();
}

#[test]
fn random_bytes() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut workspace = Workspace::new();
    for _ in 0..2000 {
        let len = random.below(64);
        let bytes: Vec<u8> = (0..len).map(|_| random.next().to_le_bytes()[0]).collect();
        check(&String::from_utf8_lossy(&bytes), &mut workspace);
    }
}

#[test]
fn random_markup() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let mut workspace = Workspace::new();
    for _ in 0..5000 {
        let mut input = String::from("<math>");
        for _ in 0..random.below(24) {
            input.push_str(FRAGMENTS[random.below(FRAGMENTS.len())]);
        }
        check(&input, &mut workspace);
    }
}

/// Each case input cut at a few points, as a prefix and as a suffix.
#[test]
fn truncated_case_inputs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cases");
    let mut workspace = Workspace::new();
    for path in case_paths(&root).unwrap() {
        if path.file_name().is_some_and(|name| name == "tags.toml") {
            continue;
        }
        let input = Case::read(&path).unwrap().input;
        let boundaries: Vec<usize> = (0..=input.len())
            .filter(|&end| input.is_char_boundary(end))
            .collect();
        let step = boundaries.len().div_ceil(CUTS).max(1);
        for &end in boundaries.iter().step_by(step) {
            check(&input[..end], &mut workspace);
            check(&input[end..], &mut workspace);
        }
    }
}

/// The seed corpus of the fuzz targets, the case inputs and the
/// benchmark formulas, read as LaTeX: most of it is MathML, whose markup
/// a LaTeX reader takes for text.
#[test]
fn seed_corpus_read_as_latex() {
    let Some(latex) = Source::ALL.iter().find(|source| source.name() == "latex") else {
        return;
    };
    let converters = checks::converters_from(latex);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut inputs = Vec::new();
    for path in case_paths(&root.join("tests/cases")).unwrap() {
        if path.file_name().is_some_and(|name| name != "tags.toml") {
            inputs.push(Case::read(&path).unwrap().input);
        }
    }
    for entry in fs::read_dir(root.join("bench/formulas")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "txt") {
            inputs.extend(fs::read_to_string(path).unwrap().lines().map(String::from));
        }
    }
    let mut workspace = Workspace::new();
    for input in &inputs {
        checks::check_with(&converters, input, &mut workspace, LIMIT).unwrap();
    }
}

#[test]
fn long_inputs_convert_in_bounded_time() {
    let mut workspace = Workspace::new();
    let n = 200_000;
    for input in [
        format!("<math>{}{}", "<mrow>".repeat(n), "</mi>".repeat(n)),
        format!("<math>{}{}", "<foo>".repeat(n), "</bar>".repeat(n)),
        format!("<math>{}", "<mrow><mi>x</mi>".repeat(n)),
        format!(
            "<math display=\"block\">{}",
            "<msub><mo>\u{2211}</mo><mi>i</mi></msub>".repeat(n)
        ),
        format!("<math><mi>{}</mi></math>", "&alpha;".repeat(n)),
        format!("<math><mtext>{}</mtext></math>", "\u{2003}".repeat(n)),
        format!("<math><mi {}>x</mi></math>", "a='b' ".repeat(n)),
        format!("<math>{}", "<!--".repeat(n)),
        format!("<math>{}", "x\u{1d431}<b>".repeat(n)),
        format!("<math><mi>x{}</mi></math>", "\u{302}".repeat(50_000)),
        format!(
            "<math><mrow>{}</mrow></math>",
            format!("<mn>\u{feff}{}</mn>", "\u{20e1}".repeat(32_000)).repeat(6)
        ),
        format!(
            "<math>{}{}</math>",
            "<mo>(</mo><mi>x</mi>".repeat(20_000),
            "<mo>)</mo>".repeat(20_000)
        ),
    ] {
        check(&input, &mut workspace);
    }
}

#[test]
fn deep_nesting_is_cut_at_the_depth_limit() {
    let depth = 100_000;
    let input = format!("<math>{}<mi>x</mi>", "<mrow>".repeat(depth));
    let mut workspace = Workspace::new();
    // The limit is the MathML reader's; a build without it has nothing
    // to check.
    let Ok(converter) = Converter::from_names("mathml", Target::default().name(), []) else {
        return;
    };
    let shallow = converter
        .convert("<math><mi>x</mi></math>", &mut workspace)
        .output
        .to_owned();
    let result = converter.convert(&input, &mut workspace);
    assert_eq!(result.output, shallow);
    let codes: Vec<_> = result.fallbacks.iter().map(|f| f.code).collect();
    assert_eq!(codes, [FallbackCode::DepthLimit]);
}
