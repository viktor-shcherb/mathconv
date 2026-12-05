//! The MathML reader: parse into the MathML tree, then lower it into the
//! math tree.

mod annotation;
mod lower;
mod names;
mod operators;
mod parse;

use super::{Build, Parsed, Reader};
use crate::tree::Texts;
use crate::{FallbackCode, MathMlOptions};
use lower::ColumnFacts;
use names::Attr;
use parse::Document;

/// The reader of the `mathml` source.
pub struct MathMl;

/// The MathML tree and what lowering measures of the columns of a table.
#[derive(Debug, Default)]
pub struct Buffers {
    document: Document,
    columns: Vec<ColumnFacts>,
}

impl Reader for MathMl {
    type Options = MathMlOptions;
    type Buffers = Buffers;

    /// Parses the first `math` element; `None` when the input has none.
    /// The `math` elements after it are counted, and recorded as the
    /// fallback `extra-math`.
    fn parse(
        _options: &MathMlOptions,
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
        let is = |name: Attr, value: &str| {
            document
                .attribute(root, name, texts)
                .is_some_and(|found| found.trim().eq_ignore_ascii_case(value))
        };
        let display = is(Attr::Display, "block") || is(Attr::Mode, "display");
        let carried_tex = carried_tex
            .and_then(|accepts| annotation::carried_tex(document, input, scratch, accepts));
        let extra_math = document.extra_math();
        Some(Parsed {
            display,
            carried_tex,
            last: (extra_math > 0).then_some((FallbackCode::ExtraMath, extra_math)),
        })
    }

    fn lower(options: &MathMlOptions, input: &str, buffers: &mut Buffers, build: Build<'_>) {
        lower::lower(
            input,
            &buffers.document,
            build,
            &mut buffers.columns,
            !options.drop_labels,
        );
    }

    fn prefers_carried_tex(options: &MathMlOptions) -> bool {
        options.prefer_carried_tex
    }
}
