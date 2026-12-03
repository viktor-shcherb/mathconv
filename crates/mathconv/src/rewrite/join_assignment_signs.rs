//! Joins a colon and an equals sign that stand next to each other into
//! one operator: `:` `=` is `:=` and `=` `:` is `=:`. Producers write
//! the two characters as separate operators, and spaced as such they
//! read as a colon and an equation, not as the one sign.

use super::{Action, Context, Reach, Rule};
use crate::tables;
use crate::tree::{Class, Kind, NodeId, Texts, Token, Tree};

pub const RULE: Rule = Rule {
    name: "join-assignment-signs",
    reach: Reach::Row,
    changes,
    visit,
};

fn changes(_: &Tree, _: NodeId, kind: Kind, texts: Texts) -> bool {
    matches!(kind, Kind::Token(token) if is_operator(token) && matches!(texts.get(token.text), ":" | "="))
}

fn is_operator(token: Token) -> bool {
    matches!(token.class, Class::Operator(_))
}

fn visit(tree: &Tree, _: NodeId, kind: Kind, context: &mut Context) -> Action {
    let Kind::Token(token) = kind else {
        return Action::Keep;
    };
    let after = context.neighbours.after.clone();
    let Class::Operator(operator) = token.class else {
        return Action::Keep;
    };
    let (first, wanted) = match context.texts().get(token.text) {
        ":" => (":", "="),
        "=" => ("=", ":"),
        _ => return Action::Keep,
    };
    let Some(Kind::Token(next)) = (after.start < after.end).then(|| tree.kind(after.start)) else {
        return Action::Keep;
    };
    if !is_operator(next) || context.texts().get(next.text) != wanted {
        return Action::Keep;
    }
    let start = context.scratch.len();
    context.scratch.push_str(first);
    context.scratch.push_str(wanted);
    let text = crate::tree::TextRef::scratch(start, context.scratch.len());
    let joined = tables::dictionary_operator(context.texts().get(text), operator.form);
    Action::Join {
        kind: Kind::Token(Token {
            class: Class::Operator(joined),
            text,
            variant: token.variant,
        }),
        until: tree.end(after.start),
    }
}
