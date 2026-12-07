//! Unwraps tables that hold one line: a table of one cell is its cell,
//! and a table of equations with one row is the cells of that row one
//! after another. Such a table only wraps a display equation, or splits
//! one equation at its relation sign. MathML producers write such tables
//! for layout, so the rule belongs to conversions from MathML, and to
//! conversions to MathML, whose output reads back the same.

use super::{Action, Context, Mark, Reach, Rule, Scope};
use crate::tree::{Class, Features, Kind, NodeId, TableRole, Texts, Token, Tree};

pub const RULE: Rule = Rule {
    name: "unwrap-single-line-tables",
    scope: Scope::Formats {
        sources: &["mathml"],
        targets: &["mathml"],
    },
    reach: Reach::Row,
    needs: Features::TABLE,
    changes,
    visit,
};

fn changes(tree: &Tree, id: NodeId, kind: Kind, _: Texts) -> bool {
    replacement(tree, id, kind).is_some()
}

/// A row of equations that is the whole content of a fence is a row of
/// a matrix in that fence, so it stays a table.
fn visit(tree: &Tree, id: NodeId, kind: Kind, context: &mut Context) -> Action {
    if matches!(kind, Kind::Fence { .. })
        && let Some(parts) = tree.fence_parts(id)
        && let Some(table) = tree.whole_content(parts.content)
    {
        let size = usize::try_from(tree.next_id()).unwrap_or(0);
        if context.marks.len() < size {
            context.marks.resize(size, Mark::None);
        }
        if let Some(slot) = usize::try_from(table)
            .ok()
            .and_then(|i| context.marks.get_mut(i))
        {
            *slot = Mark::Fenced;
        }
        return Action::Keep;
    }
    let fenced = usize::try_from(id)
        .ok()
        .and_then(|i| context.marks.get(i))
        .is_some_and(|&mark| mark == Mark::Fenced)
        || between_brackets(tree, context);
    match replacement(tree, id, kind) {
        Some(Action::Replace(_)) if fenced => Action::Keep,
        action => action.unwrap_or(Action::Keep),
    }
}

/// What replaces node `id` of kind `kind`, when it is a table of one line.
fn replacement(tree: &Tree, id: NodeId, kind: Kind) -> Option<Action> {
    let Kind::Table {
        role,
        layout,
        labelled: false,
    } = kind
    else {
        return None;
    };
    let width = tree.columns(layout).len();
    let cells = tree.children(id).take(width.saturating_add(1)).count();
    if cells == 1 {
        Some(Action::Unwrap)
    } else if role == TableRole::Equations && width > 0 && cells == width {
        Some(Action::Replace(Kind::Row))
    } else {
        None
    }
}

/// Whether the visited node stands directly between an opening and a
/// closing bracket that are its siblings, as the matrix of a pair of
/// brackets written as plain characters does.
fn between_brackets(tree: &Tree, context: &Context) -> bool {
    let texts = context.texts();
    let text_of = |id: NodeId| match tree.kind(id) {
        Kind::Token(Token {
            class: Class::Operator(_),
            text,
            ..
        }) => texts.get(text),
        _ => "",
    };
    let Some(before) = context.neighbours.before else {
        return false;
    };
    let after = context.neighbours.after.start;
    context.neighbours.after.start < context.neighbours.after.end
        && matches!(
            text_of(before),
            "(" | "["
                | "{"
                | "|"
                | "\u{2223}"
                | "\u{2016}"
                | "\u{2225}"
                | "\u{27e8}"
                | "\u{2308}"
                | "\u{230a}"
        )
        && matches!(
            text_of(after),
            ")" | "]"
                | "}"
                | "|"
                | "\u{2223}"
                | "\u{2016}"
                | "\u{2225}"
                | "\u{27e9}"
                | "\u{2309}"
                | "\u{230b}"
        )
}
