//! Arbitrary input never makes a conversion panic, take long, or write a
//! raw tag or a control character: random bytes, random markup from
//! MathML fragments, truncations of the test case inputs, long inputs
//! and deep nesting. Every character of the math tree is accounted for.

#![allow(clippy::unwrap_used, reason = "test helpers stop at the first error")]

use std::path::Path;
use std::time::{Duration, Instant};

use mathconv::{
    Converter, Delimiters, FallbackCode, LatexOptions, MathMlOptions, Source, Target, Workspace,
};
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

/// The longest any one conversion may take.
const BUDGET: Duration = Duration::from_secs(2);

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

fn converters() -> [Converter; 3] {
    [
        Converter::new(Source::default(), Target::Text).unwrap(),
        Converter::new(
            Source::MathMl(MathMlOptions {
                prefer_carried_tex: true,
            }),
            Target::Latex(LatexOptions {
                delimiters: Delimiters::Paren,
            }),
        )
        .unwrap(),
        Converter::new(Source::default(), Target::default()).unwrap(),
    ]
}

fn has_raw_tag(text: &str) -> bool {
    text.chars().zip(text.chars().skip(1)).any(|(first, next)| {
        first == '<' && (next.is_alphabetic() || matches!(next, '/' | '!' | '?'))
    })
}

/// A control character other than tab, line feed and carriage return,
/// or the byte order mark.
fn is_control(character: char) -> bool {
    (character.is_control() && !matches!(character, '\t' | '\n' | '\r')) || character == '\u{feff}'
}

fn check(input: &str, workspace: &mut Workspace) {
    for converter in converters() {
        let start = Instant::now();
        let result = converter.convert(input, workspace);
        let elapsed = start.elapsed();
        assert!(
            elapsed < BUDGET,
            "{elapsed:?} for {} bytes: {:?}",
            input.len(),
            input.get(..input.len().min(200))
        );
        assert!(
            !has_raw_tag(result.output),
            "raw tag in {:?} from {input:?}",
            result.output
        );
        assert!(
            !result.output.chars().any(is_control),
            "control character in {:?} from {input:?}",
            result.output
        );
        let unaccounted: Vec<&str> = result.unaccounted().collect();
        assert!(
            unaccounted.is_empty(),
            "characters unaccounted for: {unaccounted:?} from {input:?}"
        );
        assert_eq!(result.fallbacks.iter().count(), result.fallbacks.len());
    }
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

#[test]
fn long_inputs_convert_in_bounded_time() {
    let mut workspace = Workspace::new();
    let n = 200_000;
    for input in [
        format!("<math>{}{}", "<mrow>".repeat(n), "</mi>".repeat(n)),
        format!("<math>{}{}", "<foo>".repeat(n), "</bar>".repeat(n)),
        format!("<math>{}", "<mrow><mi>x</mi>".repeat(n)),
        format!("<math><mi>{}</mi></math>", "&alpha;".repeat(n)),
        format!("<math><mtext>{}</mtext></math>", "\u{2003}".repeat(n)),
        format!("<math><mi {}>x</mi></math>", "a='b' ".repeat(n)),
        format!("<math>{}", "<!--".repeat(n)),
        format!("<math>{}", "x\u{1d431}<b>".repeat(n)),
        format!("<math><mi>x{}</mi></math>", "\u{302}".repeat(50_000)),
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
    let converter = Converter::new(Source::default(), Target::default()).unwrap();
    let result = converter.convert(&input, &mut workspace);
    assert_eq!(result.output, "x");
    let codes: Vec<_> = result.fallbacks.iter().map(|f| f.code).collect();
    assert_eq!(codes, [FallbackCode::DepthLimit]);
}
