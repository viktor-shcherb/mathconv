//! Fences: `Fence` nodes.

use super::{Text, fraction, table};
use crate::tree::{Form, FractionLine, Kind, NodeId};
use crate::write::Writer;

/// Writes the opening delimiter, the content and the closing delimiter.
/// A fraction without a line inside round parentheses is `binom(n, k)`
/// with no further parentheses, and a table inside a fence is a matrix
/// in the fence's delimiters.
pub(super) fn fence(w: &mut Writer<'_, Text>, id: NodeId, stretchy: bool) {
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
            } if stretchy && (open, close) == ("(", ")") => {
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
