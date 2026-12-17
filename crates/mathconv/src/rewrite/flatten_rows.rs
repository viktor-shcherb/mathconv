//! Flattens rows: a row inside a row is replaced by its children, and a
//! row with one child, where any node may stand, by that child. A row
//! that a slot needs, and a row of several items that is an argument of
//! a fixed slot, stay.

use super::{Action, Context, Reach, Rule, Scope};
use crate::tree::{Features, Kind, Kinds, NodeId, Texts, Tree};

pub const RULE: Rule = Rule {
    name: "flatten-rows",
    scope: Scope::All,
    reach: Reach::Node,
    needs: Features::INNER_ROW,
    kinds: Kinds::PARENTS,
    changes,
    visit,
};

/// Whether a child of the node is a row the walker unwraps: any row in a
/// row, or a row of one child where any node may stand.
fn changes(tree: &Tree, id: NodeId, kind: Kind, _: Texts) -> bool {
    let end = tree.end(id);
    tree.children(id).enumerate().any(|(index, child)| {
        tree.is_row(child)
            && kind
                .slot(index, tree.end(child) >= end)
                .can_unwrap(tree.has_one_child(child))
    })
}

fn visit(_: &Tree, _: NodeId, kind: Kind, _: &mut Context) -> Action {
    match kind {
        Kind::Row => Action::Unwrap,
        _ => Action::Keep,
    }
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
        (0..tree.next_id())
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
            &mut crate::rewrite::Buffers::default(),
            "x",
            &mut scratch,
            &mut Ledger::default(),
            u32::MAX,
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
