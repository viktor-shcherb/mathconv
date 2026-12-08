//! Fences: `Fence` nodes.

use super::{Latex, fraction, table};
use crate::tree::{Class, Form, FractionLine, Kind, NodeId, Token};
use crate::write::Writer;

/// Writes the delimiters around the content, with `\left` and `\right`
/// when the fence stretches and its content is tall. A fraction without
/// a line inside round parentheses is `\binom`, and a table inside a
/// fence that an environment can include is that environment; the
/// delimiters are then part of the command.
pub(super) fn fence(w: &mut Writer<'_, Latex>, id: NodeId, stretchy: bool) {
    let Some(parts) = w.tree.fence_parts(id) else {
        w.children(id);
        return;
    };
    if let (Some(quad), _) = w.neighbours(id)
        && let Some((command, argument)) = pmod(w, quad, id)
    {
        w.command(command);
        w.open_group();
        for item in w.tree.children(parts.content).skip(argument) {
            w.node(item);
        }
        w.close_group();
        w.absorb(parts.open);
        w.absorb(parts.close);
        if let Some(name) = w.tree.children(parts.content).next() {
            w.absorb(name);
        }
        return;
    }
    if let Some(inner) = w.tree.whole_content(parts.content) {
        let open = w.delimiter_text(parts.open);
        let close = w.delimiter_text(parts.close);
        let written = match w.tree.kind(inner) {
            Kind::Fraction {
                line: FractionLine::None,
            } if stretchy && (open, close) == ("(", ")") => {
                fraction::binom(w, inner);
                true
            }
            Kind::Table { .. } => {
                table::fenced(w, inner, table::Surround::of_fence(open, close, stretchy))
            }
            _ => false,
        };
        if written {
            w.absorb(parts.open);
            w.absorb(parts.close);
            return;
        }
    }
    // A delimiter of a fixed size keeps it. A bar that does not pair
    // without them keeps `\left` and `\right` at any height, so that
    // reading the output pairs it again.
    let sized = stretchy
        && ![parts.open, parts.close]
            .iter()
            .any(|&delimiter| has_fixed_size(w, delimiter))
        && (w.tree.is_tall(parts.content) || !is_pair(text(w, parts.open), text(w, parts.close)))
        && [parts.open, parts.close]
            .iter()
            .all(|&delimiter| sizable(w, delimiter))
        && [parts.open, parts.close]
            .iter()
            .any(|&delimiter| !text(w, delimiter).is_empty());
    if sized {
        w.command("\\left");
        side(w, parts.open, Form::Prefix);
    } else {
        w.delimiter(parts.open, Form::Prefix);
    }
    w.node(parts.content);
    if sized {
        w.no_space();
        w.command("\\right");
        side(w, parts.close, Form::Postfix);
    } else {
        w.delimiter(parts.close, Form::Postfix);
    }
}

/// The command that the space `quad` and the fence `fence` after it are
/// what reads as, with the index of its argument's first item in the
/// fence's content: `\pmod{n}`, a space of 18 eighteenths in a display
/// formula and of 8 in an inline one, as amsmath sets it, then `(`, the
/// function name `mod`, a space of 6 eighteenths, the argument and `)`;
/// and in an inline formula `\pod{n}`, the space of 8 and the argument
/// in parentheses. The space is then not written, and the fence is
/// written as the command.
pub(super) fn pmod(
    w: &Writer<'_, Latex>,
    quad: NodeId,
    fence: NodeId,
) -> Option<(&'static str, usize)> {
    let width = if w.is_display() { 18 } else { 8 };
    if w.tree.kind(quad) != (Kind::Space { width }) {
        return None;
    }
    let parts = w.tree.fence_parts(fence)?;
    if (text(w, parts.open), text(w, parts.close)) != ("(", ")") {
        return None;
    }
    let mut items = w.tree.children(parts.content);
    let first = items.next()?;
    let name = matches!(
        w.tree.kind(first),
        Kind::Token(Token { class: Class::FunctionName, text, .. }) if w.texts.get(text) == "mod"
    );
    if name
        && items
            .next()
            .is_some_and(|space| w.tree.kind(space) == (Kind::Space { width: 6 }))
        && items.next().is_some()
    {
        return Some(("\\pmod", 2));
    }
    (width == 8).then_some(("\\pod", 0))
}

/// Whether node `quad`, an item of the row being written, starts what
/// `\mod{n}` reads as: a space of 18 eighteenths in a display formula and
/// of 12 in an inline one, as amsmath sets it, the function name `mod`, a
/// space of 6 eighteenths and the argument. The three are then written as
/// `\mod`.
pub(super) fn plain_mod(w: &Writer<'_, Latex>, quad: NodeId) -> bool {
    let width = if w.is_display() { 18 } else { 12 };
    let (name, space) = (quad.saturating_add(1), quad.saturating_add(2));
    quad > w.row
        && space.saturating_add(1) < w.tree.end(w.row)
        && w.tree.kind(quad) == (Kind::Space { width })
        && matches!(
            w.tree.kind(name),
            Kind::Token(Token { class: Class::FunctionName, text, .. }) if w.texts.get(text) == "mod"
        )
        && w.tree.kind(space) == (Kind::Space { width: 6 })
}

/// Writes a delimiter after `\left` or `\right`, or a dot when the side
/// has none.
fn side(w: &mut Writer<'_, Latex>, delimiter: NodeId, side: Form) {
    if text(w, delimiter).is_empty() {
        w.char('.');
    } else {
        w.delimiter(delimiter, side);
    }
}

fn text<'a>(w: &Writer<'a, Latex>, delimiter: NodeId) -> &'a str {
    w.delimiter_text(delimiter)
}

/// Whether reading the delimiters without `\left` and `\right` pairs
/// them again: unless a bar stands with another delimiter, or opens
/// without one, where reading takes it for a relation or pairs it with
/// another bar.
fn is_pair(open: &str, close: &str) -> bool {
    let bar = |text: &str| matches!(text, "|" | "\u{2016}");
    bar(open) == bar(close) || open.is_empty()
}

/// Whether `\left` and `\right` take the delimiter in both KaTeX and
/// MathJax: an empty one, which is a dot, or a bracket or bar.
fn sizable(w: &Writer<'_, Latex>, delimiter: NodeId) -> bool {
    matches!(
        text(w, delimiter),
        "" | "("
            | ")"
            | "["
            | "]"
            | "{"
            | "}"
            | "|"
            | "\u{2016}"
            | "\u{27e8}"
            | "\u{27e9}"
            | "\u{2308}"
            | "\u{2309}"
            | "\u{230a}"
            | "\u{230b}"
    )
}

/// Whether a delimiter has a fixed size, as `\bigl(` gives it.
fn has_fixed_size(w: &Writer<'_, Latex>, delimiter: NodeId) -> bool {
    matches!(
        w.tree.kind(delimiter),
        Kind::Token(Token {
            class: Class::Operator(operator),
            ..
        }) if operator.size > 0
    )
}
