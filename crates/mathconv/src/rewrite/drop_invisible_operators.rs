//! Drops tokens that hold only invisible operators: function application,
//! invisible times, invisible separator and invisible plus.

use super::{Action, Context, Reach, Rule};
use crate::tree::{Kind, NodeId, Texts, Tree};

pub const RULE: Rule = Rule {
    name: "drop-invisible-operators",
    reach: Reach::Node,
    changes,
    visit,
};

fn changes(_: &Tree, _: NodeId, kind: Kind, texts: Texts) -> bool {
    is_invisible(kind, texts)
}

fn visit(_: &Tree, _: NodeId, kind: Kind, context: &mut Context) -> Action {
    if is_invisible(kind, context.texts()) {
        Action::Drop
    } else {
        Action::Keep
    }
}

fn is_invisible(kind: Kind, texts: Texts) -> bool {
    let Kind::Token(token) = kind else {
        return false;
    };
    let text = texts.get(token.text);
    !text.is_empty() && text.chars().all(|c| matches!(c, '\u{2061}'..='\u{2064}'))
}
