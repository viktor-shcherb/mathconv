//! Drops tokens that hold only invisible operators (function application,
//! invisible times, invisible separator and invisible plus) and operators
//! without text, such as one that held only invisible characters. The
//! linear notations have no invisible operators and leave them unwritten,
//! so the rule belongs to conversions to those.

use super::{Action, Context, Reach, Rule, Scope};
use crate::tables;
use crate::tree::{Class, Features, Kind, Kinds, NodeId, Texts, Tree};

pub const RULE: Rule = Rule {
    name: "drop-invisible-operators",
    scope: Scope::Formats {
        sources: &[],
        targets: &["latex", "text"],
    },
    reach: Reach::Node,
    needs: Features::INVISIBLE,
    kinds: Kinds::TOKEN,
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
    // An empty token of another class stands for a missing item, which
    // other rules and the writers handle.
    (matches!(token.class, Class::Operator(_)) || !text.is_empty())
        && tables::is_invisible_operator(text)
}
