//! Drops operator tokens that hold only invisible operators: function
//! application, invisible times, invisible separator and invisible plus.

use super::{Action, Context, Rule};
use crate::tree::{Class, Kind, NodeId, Tree};

pub const RULE: Rule = Rule {
    name: "drop-invisible-operators",
    applies,
    visit,
};

fn applies(tree: &Tree, context: &Context) -> bool {
    tree.ids().any(|id| is_invisible(tree, id, context))
}

fn visit(tree: &Tree, id: NodeId, context: &mut Context) -> Action {
    if is_invisible(tree, id, context) {
        Action::Drop
    } else {
        Action::Keep
    }
}

fn is_invisible(tree: &Tree, id: NodeId, context: &Context) -> bool {
    let Kind::Token(token) = tree.kind(id) else {
        return false;
    };
    let text = context.texts().get(token.text);
    matches!(token.class, Class::Operator(_))
        && !text.is_empty()
        && text.chars().all(|c| matches!(c, '\u{2061}'..='\u{2064}'))
}
