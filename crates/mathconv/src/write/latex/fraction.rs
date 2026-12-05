//! Fractions: `Fraction` nodes.

use super::Latex;
use crate::tree::{FractionLine, NodeId};
use crate::write::Writer;

/// Writes a fraction with a line as `\frac` and one without as
/// `\genfrac` with a zero rule.
pub(super) fn fraction(w: &mut Writer<'_, Latex>, id: NodeId, line: FractionLine) {
    match line {
        FractionLine::Normal => w.command("\\frac"),
        FractionLine::None => {
            w.command("\\genfrac");
            w.command("{}{}{0pt}{}");
        }
    }
    arguments(w, id);
}

/// Writes a fraction without a line that is alone inside round
/// parentheses as `\binom`.
pub(super) fn binom(w: &mut Writer<'_, Latex>, id: NodeId) {
    w.command("\\binom");
    arguments(w, id);
}

/// Writes the numerator and the denominator, each in braces.
pub(super) fn arguments(w: &mut Writer<'_, Latex>, id: NodeId) {
    for child in w.tree.children(id) {
        w.open_group();
        w.node(child);
        w.close_group();
    }
}
