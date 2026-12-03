//! The conversion checks that hold for every input and need no renderer:
//! the arbitrary input test and the fuzz targets run them.

use std::time::{Duration, Instant};

use mathconv::{Converter, Delimiters, LatexOptions, MathMlOptions, Source, Target, Workspace};

use crate::Outcome;

/// The longest any one conversion may take.
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    pub fixed: Duration,
    pub per_byte: Duration,
}

impl Limit {
    fn of(self, input_len: usize) -> Duration {
        self.fixed
            + self
                .per_byte
                .saturating_mul(u32::try_from(input_len).unwrap_or(u32::MAX))
    }
}

/// A converter for every pair of formats and every combination of
/// their options. Each match lists the options of a format, so a new
/// format or option fails to compile here until the checks cover it.
pub fn converters() -> Vec<Converter> {
    let sources = Source::ALL.into_iter().flat_map(|source| match source {
        Source::MathMl(_) => [false, true]
            .map(|prefer_carried_tex| Source::MathMl(MathMlOptions { prefer_carried_tex })),
    });
    let targets: Vec<Target> = Target::ALL
        .into_iter()
        .flat_map(|target| match target {
            Target::Latex(_) => [Delimiters::None, Delimiters::Dollar, Delimiters::Paren]
                .map(|delimiters| Target::Latex(LatexOptions { delimiters }))
                .to_vec(),
            Target::Text => vec![Target::Text],
        })
        .collect();
    sources
        .flat_map(|source| {
            targets
                .iter()
                .filter_map(move |&target| Converter::new(source, target).ok())
        })
        .collect()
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

/// The start of `input`, for failure messages.
fn head(input: &str) -> &str {
    let end = (0..=input.len().min(500))
        .rev()
        .find(|&end| input.is_char_boundary(end))
        .unwrap_or(0);
    input.get(..end).unwrap_or_default()
}

/// Converts `input` with every converter and checks each result. A
/// second conversion with the same workspace and a conversion with a
/// fresh one must give the same result as the first.
///
/// # Errors
///
/// Returns a message that describes the first check that fails.
pub fn check(input: &str, workspace: &mut Workspace, limit: Limit) -> Result<(), String> {
    for converter in converters() {
        let fail = |what: String| {
            format!(
                "{what}\n{converter:?}, {} bytes, starting {:?}",
                input.len(),
                head(input)
            )
        };
        let start = Instant::now();
        let result = converter.convert(input, workspace);
        let elapsed = start.elapsed();
        if elapsed >= limit.of(input.len()) {
            return Err(fail(format!("took {elapsed:?}")));
        }
        if has_raw_tag(result.output) {
            return Err(fail(format!("raw tag in {:?}", head(result.output))));
        }
        if result.output.chars().any(is_control) {
            return Err(fail(format!(
                "control character in {:?}",
                head(result.output)
            )));
        }
        let unaccounted: Vec<&str> = result.unaccounted().collect();
        if !unaccounted.is_empty() {
            let shown = unaccounted.get(..unaccounted.len().min(20));
            return Err(fail(format!("characters unaccounted for: {shown:?}")));
        }
        if result.fallbacks.iter().count() != result.fallbacks.len() {
            return Err(fail("the fallback count differs from the fallbacks".into()));
        }
        let outcome = Outcome::of(&result);
        if Outcome::of(&converter.convert(input, workspace)) != outcome {
            return Err(fail(
                "converting again in the same workspace differs".into(),
            ));
        }
        if Outcome::of(&converter.convert(input, &mut Workspace::new())) != outcome {
            return Err(fail("converting in a fresh workspace differs".into()));
        }
    }
    Ok(())
}
