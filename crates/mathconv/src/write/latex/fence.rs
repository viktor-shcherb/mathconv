//! Fences: `Fence` nodes.

use super::Latex;
use crate::tree::{Form, Kind, NodeId};
use crate::write::Writer;

/// Writes the delimiters around the content, with `\left` and `\right`
/// when the fence stretches and its content is tall.
pub(super) fn fence(w: &mut Writer<'_, Latex>, id: NodeId, stretchy: bool) {
    let Some(parts) = w.tree.fence_parts(id) else {
        w.children(id);
        return;
    };
    let sized = stretchy
        && w.tree.is_tall(parts.content)
        && [parts.open, parts.close]
            .iter()
            .all(|&delimiter| sizable(w, delimiter))
        && [parts.open, parts.close]
            .iter()
            .any(|&delimiter| !text(w, delimiter).is_empty());
    if sized {
        w.command("\\left");
        side(w, parts.open, Form::Prefix);
    } else {
        w.delimiter(parts.open, Form::Prefix);
    }
    w.node(parts.content);
    if sized {
        w.no_space();
        w.command("\\right");
        side(w, parts.close, Form::Postfix);
    } else {
        w.delimiter(parts.close, Form::Postfix);
    }
}

/// Writes a delimiter after `\left` or `\right`, or a dot when the side
/// has none.
fn side(w: &mut Writer<'_, Latex>, delimiter: NodeId, side: Form) {
    if text(w, delimiter).is_empty() {
        w.char('.');
    } else {
        w.delimiter(delimiter, side);
    }
}

fn text<'a>(w: &Writer<'a, Latex>, delimiter: NodeId) -> &'a str {
    match w.tree.kind(delimiter) {
        Kind::Token(token) => w.texts.get(token.text),
        _ => "",
    }
}

/// Whether `\left` and `\right` take the delimiter in both KaTeX and
/// MathJax: an empty one, which is a dot, or a bracket or bar.
fn sizable(w: &Writer<'_, Latex>, delimiter: NodeId) -> bool {
    matches!(
        text(w, delimiter),
        "" | "("
            | ")"
            | "["
            | "]"
            | "{"
            | "}"
            | "|"
            | "\u{2016}"
            | "\u{27e8}"
            | "\u{27e9}"
            | "\u{2308}"
            | "\u{2309}"
            | "\u{230a}"
            | "\u{230b}"
    )
}
