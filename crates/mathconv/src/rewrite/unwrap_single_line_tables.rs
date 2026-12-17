//! Unwraps tables that hold one line, and leaves out tables that hold
//! none: a table of cells that write nothing is left out, whatever made
//! them empty, a table of one cell is its cell,
//! and a table of equations with one row is the cells of that row one
//! after another. Such a table only wraps a display equation, or splits
//! one equation at its relation sign, and looks the same as the line.
//! Lines of equations are in display style: a cell of one that display
//! style changes is that cell in display style, and several such cells
//! stay a table.
//! MathML producers write such tables for layout, and every writer
//! writes the line, so that each conversion gives the same output.

use super::{Action, Context, Mark, Reach, Rule, Scope};
use crate::tables;
use crate::tree::{
    Class, Features, Kind, Kinds, Line, MathStyle, NodeId, Style, TableRole, TextRef, Texts, Token,
    Tree, Verbatim, VerbatimForm,
};

pub const RULE: Rule = Rule {
    name: "unwrap-single-line-tables",
    scope: Scope::All,
    reach: Reach::Row,
    needs: Features::TABLE,
    kinds: Kinds::TABLE,
    changes,
    visit,
};

fn changes(tree: &Tree, id: NodeId, kind: Kind, texts: Texts) -> bool {
    matches!(kind, Kind::Table { .. }) && replacement(tree, id, kind, texts).is_some()
}

/// A row of equations that is the whole content of a fence is a row of
/// a matrix in that fence, so it stays a table, and so does the body of
/// an environment kept as written.
fn visit(tree: &Tree, id: NodeId, kind: Kind, context: &mut Context) -> Action {
    let kept = match kind {
        Kind::Fence { .. } => tree
            .fence_parts(id)
            .and_then(|parts| tree.whole_content(parts.content))
            .map(|table| (table, Mark::Fenced)),
        Kind::Verbatim(Verbatim {
            form: VerbatimForm::Environment,
            ..
        }) => tree.children(id).last().map(|body| (body, Mark::Body)),
        _ => None,
    };
    if let Some((table, mark)) = kept {
        let size = usize::try_from(tree.next_id()).unwrap_or(0);
        if context.marks.len() < size {
            context.marks.resize(size, Mark::None);
        }
        if let Some(slot) = usize::try_from(table)
            .ok()
            .and_then(|i| context.marks.get_mut(i))
        {
            *slot = mark;
        }
        return Action::Keep;
    }
    let mark = usize::try_from(id)
        .ok()
        .and_then(|i| context.marks.get(i))
        .copied();
    let fenced = mark == Some(Mark::Fenced) || between_brackets(tree, context);
    match replacement(tree, id, kind, context.texts()) {
        _ if mark == Some(Mark::Body) => Action::Keep,
        // A table of one cell is its cell wherever it stands.
        Some(Action::Replace(_)) if fenced && tree.children(id).take(2).count() > 1 => Action::Keep,
        action => action.unwrap_or(Action::Keep),
    }
}

/// What replaces node `id` of kind `kind`, when it is a table of one line.
fn replacement(tree: &Tree, id: NodeId, kind: Kind, texts: Texts) -> Option<Action> {
    if matches!(kind, Kind::Table { .. }) && is_blank(tree, id, texts) {
        return Some(Action::Drop);
    }
    let Kind::Table {
        role,
        layout,
        labelled: false,
    } = kind
    else {
        return None;
    };
    let width = tree.columns(layout).len();
    if tree.children(id).take(2).count() == 1 {
        // Lines of equations are in display style, which a fraction or a
        // large operator in their one cell shows.
        let display =
            role == TableRole::Equations && tree.children(id).any(|cell| tree.is_tall(cell));
        return Some(if display {
            Action::Replace(Kind::Style(Style {
                math_style: Some(MathStyle::Display),
                colour: TextRef::EMPTY,
            }))
        } else {
            Action::Unwrap
        });
    }
    if width == 0 || !(role == TableRole::Equations || width == 1) {
        return None;
    }
    // Rows of one empty cell at the end are no lines: LaTeX output leaves
    // them out, as a row break before `\end` starts no row.
    let row_lines = tree.row_lines(layout);
    let mut rows = tree.rows(id).enumerate();
    rows.next()?;
    let more_lines = rows.any(|(index, row)| {
        let mut cells = row.cells.clone();
        row_lines
            .get(index - 1)
            .is_some_and(|&line| line != Line::None)
            || !(cells.next().is_some_and(|cell| is_blank(tree, cell, texts))
                && cells.next().is_none())
    });
    // A line of equations with display content in more than one cell
    // stays a table, which keeps the display style.
    let display = || {
        role == TableRole::Equations
            && tree
                .children(id)
                .filter(|&cell| !is_blank(tree, cell, texts))
                .nth(1)
                .is_some()
            && tree.children(id).any(|cell| tree.is_tall(cell))
    };
    (!more_lines && !display()).then_some(Action::Replace(Kind::Row))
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

/// Whether a node shows nothing: it writes nothing, or holds nothing but
/// invisible operators, which MathML input leaves out of a table.
fn is_blank(tree: &Tree, id: NodeId, texts: Texts) -> bool {
    match tree.kind(id) {
        Kind::Row | Kind::Unknown | Kind::Table { .. } => {
            tree.children(id).all(|child| is_blank(tree, child, texts))
        }
        Kind::Token(Token {
            class: Class::Operator(_),
            text,
            ..
        }) if tables::is_invisible_operator(texts.get(text)) => true,
        _ => tree.writes_nothing(id, texts),
    }
}
