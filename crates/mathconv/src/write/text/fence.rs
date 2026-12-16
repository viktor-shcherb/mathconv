//! Fences: `Fence` nodes.

use super::{Text, fraction, table};
use crate::tree::{Form, FractionLine, Kind, NodeId};
use crate::write::Writer;

/// Whether fence `id` is written as `binom(n, k)`: a stretchy fence in
/// round parentheses around a fraction without a line.
pub(super) fn is_binomial(w: &Writer<'_, Text>, id: NodeId) -> bool {
    matches!(w.tree.kind(id), Kind::Fence { stretchy: true })
        && w.tree.fence_parts(id).is_some_and(|parts| {
            (w.delimiter_text(parts.open), w.delimiter_text(parts.close)) == ("(", ")")
                && w.tree.whole_content(parts.content).is_some_and(|inner| {
                    matches!(
                        w.tree.kind(inner),
                        Kind::Fraction {
                            line: FractionLine::None
                        }
                    )
                })
        })
}

/// Writes the opening delimiter, the content and the closing delimiter.
/// A fraction without a line inside round parentheses is `binom(n, k)`
/// with no further parentheses, and a table inside a fence is a matrix
/// in the fence's delimiters.
pub(super) fn fence(w: &mut Writer<'_, Text>, id: NodeId) {
    let Some(parts) = w.tree.fence_parts(id) else {
        w.children(id);
        return;
    };
    let open = w.delimiter_text(parts.open);
    let close = w.delimiter_text(parts.close);
    if let Some(inner) = w.tree.whole_content(parts.content) {
        match w.tree.kind(inner) {
            Kind::Fraction {
                line: FractionLine::None,
            } if is_binomial(w, id) => {
                fraction::stack(w, inner, "binom");
                w.absorb(parts.open);
                w.absorb(parts.close);
                return;
            }
            Kind::Table { .. } => {
                let cases = (open, close) == ("{", "");
                w.delimiter(parts.open, Form::Prefix);
                if table::fenced(w, inner, cases) {
                    w.delimiter(parts.close, Form::Postfix);
                    return;
                }
                w.node(parts.content);
                w.delimiter(parts.close, Form::Postfix);
                return;
            }
            _ => {}
        }
    }
    w.delimiter(parts.open, Form::Prefix);
    w.node(parts.content);
    w.delimiter(parts.close, Form::Postfix);
}
