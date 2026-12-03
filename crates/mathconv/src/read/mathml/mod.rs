//! The MathML reader: parse into the MathML tree, then lower it into the
//! math tree.

mod annotation;
mod lower;
mod names;
mod operators;
mod parse;

pub use lower::{ColumnFacts, lower};
pub use parse::Document;

use crate::tree::{TextRef, Texts};
use crate::{Delimiters, TakenFrom};
use names::Attr;

/// Whether a character never reaches the output: a C0 or C1 control
/// other than the whitespace characters tab, line feed and carriage
/// return, or one of the invisible format characters that
/// `command-choices.txt` lists, such as the zero width space and the
/// byte order mark.
pub fn is_left_out(character: char) -> bool {
    (character.is_control() && !matches!(character, '\t' | '\n' | '\r'))
        || crate::tables::is_dropped(character)
}

/// What parsing reports about the formula besides its MathML tree.
pub struct Parsed {
    pub display: bool,
    /// The usable carried TeX and where it was found, when it was asked
    /// for.
    pub carried_tex: Option<(TextRef, TakenFrom)>,
    /// The number of `math` elements after the first, which are ignored.
    pub extra_math: u32,
}

/// Parses the input into `document`. Returns `None` when the input has
/// no `math` element. Looks for carried TeX only when `carried_tex` names
/// the delimiters it will be written between.
pub fn parse(
    input: &str,
    document: &mut Document,
    scratch: &mut String,
    carried_tex: Option<Delimiters>,
) -> Option<Parsed> {
    parse::parse(input, document, scratch);
    let root = document.root().and_then(|root| document.element(root))?;
    let texts = Texts { input, scratch };
    let is = |name: Attr, value: &str| {
        document
            .attribute(root, name, texts)
            .is_some_and(|found| found.trim().eq_ignore_ascii_case(value))
    };
    let display = is(Attr::Display, "block") || is(Attr::Mode, "display");
    let carried_tex = carried_tex
        .and_then(|delimiters| annotation::carried_tex(document, input, scratch, delimiters));
    Some(Parsed {
        display,
        carried_tex,
        extra_math: document.extra_math(),
    })
}
