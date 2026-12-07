//! The MathML reader: parse into the MathML tree, then lower it into the
//! math tree.

mod annotation;
mod lower;
mod names;
mod operators;
mod parse;

use super::{Build, Parsed, Reader};
use crate::tree::Texts;
use crate::{FallbackCode, MathMlSourceOptions};
use lower::ColumnFacts;
use names::Attr;
use parse::Document;

/// Whether the `math` element sets a display formula.
fn is_display(document: &Document, math: parse::Element, texts: Texts<'_>) -> bool {
    let is = |name: Attr, value: &str| {
        document
            .attribute(math, name, texts)
            .is_some_and(|found| found.trim().eq_ignore_ascii_case(value))
    };
    is(Attr::Display, "block") || is(Attr::Mode, "display")
}

/// The reader of the `mathml` source.
pub struct MathMl;

/// The MathML tree and what lowering measures of the columns of a table.
#[derive(Debug, Default)]
pub struct Buffers {
    document: Document,
    columns: Vec<ColumnFacts>,
    /// The `mstyle` elements that set the whole inline formula in display
    /// style, which it is read without.
    whole_display: Vec<u32>,
    /// Whether the `math` element is a display formula.
    display: bool,
}

impl Reader for MathMl {
    type Options = MathMlSourceOptions;
    type Buffers = Buffers;

    /// Parses the first `math` element; `None` when the input has none.
    /// The `math` elements after it are counted, and recorded as the
    /// fallback `extra-math`.
    fn parse(
        _options: &MathMlSourceOptions,
        input: &str,
        buffers: &mut Buffers,
        scratch: &mut String,
        carried_tex: Option<&dyn Fn(&str) -> bool>,
    ) -> Option<Parsed> {
        let document = &mut buffers.document;
        buffers.columns.clear();
        parse::parse(input, document, scratch);
        let root = document.root().and_then(|root| document.element(root))?;
        let texts = Texts { input, scratch };
        let display = is_display(document, root, texts);
        buffers.display = display;
        let carried_tex = carried_tex
            .and_then(|accepts| annotation::carried_tex(document, input, scratch, accepts));
        let extra_math = document.extra_math();
        Some(Parsed {
            display,
            carried_tex,
            last: (extra_math > 0).then_some((FallbackCode::ExtraMath, extra_math)),
        })
    }

    fn lower(options: &MathMlSourceOptions, input: &str, buffers: &mut Buffers, build: Build<'_>) {
        lower::lower(
            input,
            &buffers.document,
            build,
            &mut buffers.columns,
            &mut buffers.whole_display,
            buffers.display,
            !options.drop_labels,
        );
    }

    fn prefers_carried_tex(options: &MathMlSourceOptions) -> bool {
        options.prefer_carried_tex
    }
}
