//! Arbitrary input never makes a conversion panic or produce a raw tag:
//! random bytes, random markup from MathML fragments, every truncation
//! of the test case inputs, and deep nesting.

#![allow(clippy::unwrap_used, reason = "test helpers stop at the first error")]

use mathconv::{
    Converter, Delimiters, FallbackCode, LatexOptions, MathMlOptions, Source, Target, Workspace,
};

const FRAGMENTS: [&str; 40] = [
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
    "<semantics>",
    "</semantics>",
    "<annotation encoding=\"TeX\">",
    "</annotation>",
    "<annotation-xml encoding='MathML-Presentation'>",
    "<apply><plus/>",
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
    "&foo;",
    "&",
    "<",
    ">",
    "x",
    "2",
    "\u{2061}",
    "\u{1d431}",
    " \u{2009}\u{a0}",
];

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

fn converters() -> Vec<Converter> {
    let mut converters = vec![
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
    ];
    converters.push(Converter::new(Source::default(), Target::default()).unwrap());
    converters
}

fn has_raw_tag(text: &str) -> bool {
    text.chars().zip(text.chars().skip(1)).any(|(first, next)| {
        first == '<' && (next.is_alphabetic() || matches!(next, '/' | '!' | '?'))
    })
}

fn check(input: &str, workspace: &mut Workspace) {
    for converter in converters() {
        let result = converter.convert(input, workspace);
        assert!(
            !has_raw_tag(result.output),
            "raw tag in {:?} from {input:?}",
            result.output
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

#[test]
fn truncated_case_inputs() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cases");
    let mut directories = vec![root];
    let mut workspace = Workspace::new();
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for end in (0..=text.len()).filter(|&end| text.is_char_boundary(end)) {
                check(&text[..end], &mut workspace);
                check(&text[end..], &mut workspace);
            }
        }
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
