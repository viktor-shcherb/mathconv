//! Fractions: `Fraction` nodes.

use super::{Look, Operand, Place, Text, WIDE_SPACE, open_call};
use crate::tables;
use crate::tree::{Class, FractionLine, Kind, NodeId, Token};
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
    let next_to_item = before.is_some_and(|n| is_item(w, n, tables::closes))
        || after.is_some_and(|n| is_item(w, n, tables::opens));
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
    let operand = Operand::of(w, id, Place::Operand);
    if let Kind::Token(
        token @ Token {
            class: Class::Operator(_),
            ..
        },
    ) = operand.kind
    {
        // An operator alone takes no spaces, which would part it from
        // the slash.
        for (offset, character) in w.texts.get(token.text).char_indices() {
            w.char(character);
            w.ledger.written(token.text, offset);
        }
    } else if operand.look == Look::Compound {
        w.open_delimiter('(');
        w.node(operand.id);
        w.close_delimiter(')');
    } else {
        w.node(operand.id);
    }
}

/// Whether a node next to a fraction is an item: not an operator other
/// than a bracket that faces away from the fraction, as `outer` tells,
/// and not a space that is written.
fn is_item(w: &Writer<'_, Text>, id: NodeId, outer: fn(char) -> bool) -> bool {
    match w.tree.kind(id) {
        Kind::Token(token) => match token.class {
            Class::Operator(_) => w.texts.get(token.text).starts_with(outer),
            _ => true,
        },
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
