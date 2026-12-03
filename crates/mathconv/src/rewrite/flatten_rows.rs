//! Flattens rows: a row inside a row is replaced by its children, and a
//! row with one child, where any node may stand, by that child. A row
//! that a slot needs, and a row of several items that is an argument of
//! a fixed slot, stay.

use super::{Action, Context, Rule};
use crate::tree::{Kind, NodeId, Slot, Tree};

pub const RULE: Rule = Rule {
    name: "flatten-rows",
    applies,
    visit,
};

fn applies(tree: &Tree, _: &Context) -> bool {
    // Most formulas hold no row besides the root; one pass says so.
    tree.root().is_some_and(|root| {
        tree.ids().skip(1).any(|id| tree.is_row(id)) && holds_flattenable_row(tree, root, Slot::Row)
    })
}

fn visit(tree: &Tree, id: NodeId, _: &mut Context) -> Action {
    match tree.kind(id) {
        Kind::Row => Action::Unwrap,
        _ => Action::Keep,
    }
}

/// Whether node `id`, standing in `slot`, or a node inside it is a row
/// the walker would unwrap.
fn holds_flattenable_row(tree: &Tree, id: NodeId, slot: Slot) -> bool {
    let kind = tree.kind(id);
    if kind == Kind::Row {
        let mut children = tree.children(id);
        let single = children.next().is_some() && children.next().is_none();
        if slot.can_unwrap(single) {
            return true;
        }
    }
    let mut children = tree.children(id).peekable();
    let mut index = 0;
    while let Some(child) = children.next() {
        let child_slot = kind.slot(index, children.peek().is_none());
        if holds_flattenable_row(tree, child, child_slot) {
            return true;
        }
        index += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Ledger;
    use crate::rewrite::rewrite;
    use crate::tree::{Class, FractionLine, TextRef, Token, Variant};

    fn leaf(tree: &mut Tree) {
        tree.leaf(Kind::Token(Token {
            class: Class::Identifier,
            text: TextRef::input(0, 1),
            variant: Variant::Italic,
        }));
    }

    /// The kinds of the nodes in pre-order, as letters.
    fn shape(tree: &Tree) -> String {
        tree.ids()
            .map(|id| match tree.kind(id) {
                Kind::Row => 'r',
                Kind::Token(_) => 't',
                Kind::Fraction { .. } => 'f',
                Kind::Fence { .. } => 'F',
                _ => '?',
            })
            .collect()
    }

    fn flattened(build: impl FnOnce(&mut Tree)) -> String {
        let mut tree = Tree::default();
        build(&mut tree);
        let mut spare = Tree::default();
        let mut scratch = String::new();
        rewrite(
            &mut tree,
            &mut spare,
            &mut Vec::new(),
            "x",
            &mut scratch,
            &mut Ledger::default(),
        );
        shape(&tree)
    }

    #[test]
    fn a_fixed_slot_keeps_a_row_of_several_items() {
        let out = flattened(|tree| {
            let root = tree.open(Kind::Row);
            let fraction = tree.open(Kind::Fraction {
                line: FractionLine::Normal,
            });
            let numerator = tree.open(Kind::Row);
            leaf(tree);
            leaf(tree);
            tree.close(numerator);
            let denominator = tree.open(Kind::Row);
            let inner = tree.open(Kind::Row);
            leaf(tree);
            tree.close(inner);
            tree.close(denominator);
            tree.close(fraction);
            tree.close(root);
        });
        // The numerator stays; the denominator is its only item.
        assert_eq!(out, "rfrttt");
    }

    #[test]
    fn a_slot_that_needs_a_row_keeps_it() {
        let out = flattened(|tree| {
            let root = tree.open(Kind::Row);
            let fence = tree.open(Kind::Fence { stretchy: false });
            leaf(tree);
            let content = tree.open(Kind::Row);
            leaf(tree);
            tree.close(content);
            leaf(tree);
            tree.close(fence);
            tree.close(root);
        });
        assert_eq!(out, "rFtrtt");
    }
}
