//! Fractions: `Fraction` nodes.

use super::{Text, WIDE_SPACE, is_simple, open_call};
use crate::tree::{Class, FractionLine, Kind, NodeId};
use crate::write::Writer;

/// Writes a fraction with a line as `numerator/denominator`, in
/// parentheses when it stands next to an item, and a fraction without a
/// line as `stack(numerator, denominator)`.
pub(super) fn fraction(w: &mut Writer<'_, Text>, id: NodeId, line: FractionLine) {
    let mut children = w.tree.children(id);
    let (Some(numerator), Some(denominator)) = (children.next(), children.next()) else {
        w.children(id);
        return;
    };
    if line == FractionLine::None {
        stack(w, id, "stack");
        return;
    }
    let (before, after) = w.neighbours(id);
    let next_to_item = [before, after].into_iter().flatten().any(|n| is_item(w, n));
    if next_to_item {
        w.open_delimiter('(');
    }
    operand(w, numerator);
    w.char('/');
    operand(w, denominator);
    if next_to_item {
        w.close_delimiter(')');
    }
}

/// Writes a numerator or a denominator, in parentheses when it is
/// compound. An empty one is not written.
fn operand(w: &mut Writer<'_, Text>, id: NodeId) {
    if w.tree.is_empty(id) || is_simple(w, id) {
        w.node(id);
    } else {
        w.open_delimiter('(');
        w.node(id);
        w.close_delimiter(')');
    }
}

/// Whether a node next to a fraction is an item: not an operator and
/// not a space that is written.
fn is_item(w: &Writer<'_, Text>, id: NodeId) -> bool {
    match w.tree.kind(id) {
        Kind::Token(token) => !matches!(token.class, Class::Operator(_)),
        Kind::Space { width } => width < WIDE_SPACE,
        _ => true,
    }
}

/// Writes a fraction without a line as `name(numerator, denominator)`.
pub(super) fn stack(w: &mut Writer<'_, Text>, id: NodeId, name: &str) {
    let mut children = w.tree.children(id);
    let (Some(numerator), Some(denominator)) = (children.next(), children.next()) else {
        w.children(id);
        return;
    };
    open_call(w, name);
    w.node(numerator);
    w.char(',');
    w.ask_space();
    w.node(denominator);
    w.close_delimiter(')');
}
