//! The text reader: parse the line of text into the text tree, then
//! lower it into the math tree.

mod lower;
mod parse;
mod syntax;

use super::{Build, Parsed, Reader};
use crate::TextSourceOptions;
use syntax::Syntax;

/// The reader of the `text` source.
pub struct Text;

/// The text tree and the items of the lists being parsed.
#[derive(Debug, Default)]
pub struct Buffers {
    syntax: Syntax,
    items: Vec<syntax::SynId>,
}

impl Reader for Text {
    type Options = TextSourceOptions;
    type Buffers = Buffers;

    /// Parses the whole input as one formula, which is never a display
    /// formula.
    fn parse(
        _options: &TextSourceOptions,
        input: &str,
        buffers: &mut Buffers,
        scratch: &mut String,
        _carried_tex: Option<&dyn Fn(&str) -> bool>,
    ) -> Option<Parsed> {
        parse::parse(input, &mut buffers.syntax, &mut buffers.items, scratch);
        Some(Parsed {
            display: false,
            carried_tex: None,
            last: None,
        })
    }

    fn lower(_options: &TextSourceOptions, input: &str, buffers: &mut Buffers, build: Build<'_>) {
        lower::lower(input, &buffers.syntax, build);
    }
}
