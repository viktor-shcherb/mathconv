//! The conversion checks that hold for every input and need no renderer:
//! the arbitrary input test and the fuzz targets run them.

use std::time::{Duration, Instant};

use mathconv::{Converter, Delimiters, LatexOptions, MathMlOptions, Source, Target, Workspace};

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

/// The converters the checks run.
pub fn converters() -> Vec<Converter> {
    [
        Converter::new(Source::default(), Target::Text),
        Converter::new(
            Source::MathMl(MathMlOptions {
                prefer_carried_tex: true,
            }),
            Target::Latex(LatexOptions {
                delimiters: Delimiters::Paren,
            }),
        ),
        Converter::new(Source::default(), Target::default()),
    ]
    .into_iter()
    .filter_map(Result::ok)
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

/// Converts `input` with every converter and checks each result.
///
/// # Errors
///
/// Returns a message that describes the first check that fails.
pub fn check(input: &str, workspace: &mut Workspace, limit: Limit) -> Result<(), String> {
    for converter in converters() {
        let start = Instant::now();
        let result = converter.convert(input, workspace);
        let elapsed = start.elapsed();
        let head = || input.get(..input.len().min(200));
        if elapsed >= limit.of(input.len()) {
            return Err(format!(
                "{elapsed:?} for {} bytes: {:?}",
                input.len(),
                head()
            ));
        }
        if has_raw_tag(result.output) {
            return Err(format!("raw tag in {:?} from {input:?}", result.output));
        }
        if result.output.chars().any(is_control) {
            return Err(format!(
                "control character in {:?} from {input:?}",
                result.output
            ));
        }
        let unaccounted: Vec<&str> = result.unaccounted().collect();
        if !unaccounted.is_empty() {
            return Err(format!(
                "characters unaccounted for: {unaccounted:?} from {input:?}"
            ));
        }
        if result.fallbacks.iter().count() != result.fallbacks.len() {
            return Err(format!("fallback count differs from {input:?}"));
        }
    }
    Ok(())
}
