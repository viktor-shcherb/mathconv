//! Items set below and above a base: `UnderOver` nodes.

use super::{Latex, script, square_argument};
use crate::tables;
use crate::tree::{
    Class, Form, Kind, MathStyle, NodeId, OperatorProperties, Stated, Token, UnderOver,
};
use crate::write::Writer;
use crate::write::under_over::{self, Accent, Items, Limits, Shape};

/// Writes a base with limits as scripts, a brace with its label as a
/// script, and anything else as a command that takes the base.
pub(super) fn under_over(w: &mut Writer<'_, Latex>, id: NodeId, flags: UnderOver) {
    let Some(items) = under_over::items(w, id) else {
        w.children(id);
        return;
    };
    let followed = w
        .neighbours(id)
        .1
        .is_some_and(|next| script::starts_with_letter_or_digit(w, next));
    match under_over::shape(w, id) {
        Shape::Limits(limits) => {
            script::base(w, items.base);
            // In display style an operator whose limits the dictionary
            // moves sets them below and above without `\limits`.
            let shown = limits == Limits::Explicit
                && !(w.math_style() == MathStyle::Display && moves_limits(w, items.base));
            if shown && !(w.is_blank(items.below) && w.is_blank(items.above)) {
                let space = w.take_space();
                w.command("\\limits");
                if space {
                    w.ask_space();
                }
            }
            script::scripts(w, items.below, items.above, followed);
        }
        Shape::Label => {
            w.node(items.base);
            script::scripts(w, items.below, items.above, followed);
        }
        Shape::Call => call(w, items, flags),
    }
}

/// Whether the base is an operator that the dictionary gives movable
/// limits, as a sum has.
fn moves_limits(w: &Writer<'_, Latex>, base: NodeId) -> bool {
    match w.tree.kind(base) {
        Kind::Token(Token {
            class: Class::Operator(_),
            text,
            ..
        }) => tables::operator(w.texts.get(text), Form::Prefix).is_some_and(|entry| {
            entry
                .properties
                .contains(OperatorProperties::MOVABLE_LIMITS)
        }),
        _ => false,
    }
}

/// Writes the base inside the commands of the items set below and above
/// it, the one below outermost.
fn call(w: &mut Writer<'_, Latex>, items: Items, flags: UnderOver) {
    if let Some(command) = arrow(w, items.base) {
        w.command(command);
        w.account(items.base);
        if !w.is_blank(items.below) {
            square_argument(w, items.below);
        }
        w.open_group();
        w.in_script(|w| w.node(items.above));
        w.close_group();
        return;
    }
    let below = !w.is_blank(items.below);
    let above = !w.is_blank(items.above);
    if below {
        open_below(w, items.below, flags.accent_below);
    }
    if above {
        open_above(w, items, flags.accent_above);
    }
    w.node(items.base);
    if above {
        w.close_group();
    }
    if below {
        w.close_group();
    }
}

/// The command that stretches over its label when the base is an arrow
/// of a kind that both renderers draw so.
fn arrow(w: &Writer<'_, Latex>, base: NodeId) -> Option<&'static str> {
    let stretchy = matches!(
        w.tree.kind(base),
        Kind::Token(Token {
            class: Class::Operator(operator),
            ..
        }) if operator.properties.contains(OperatorProperties::STRETCHY)
    );
    if !stretchy {
        return None;
    }
    match under_over::mark(w, base)? {
        '\u{2192}' | '\u{27f6}' => Some("\\xrightarrow"),
        '\u{2190}' | '\u{27f5}' => Some("\\xleftarrow"),
        '\u{21a6}' | '\u{27fc}' => Some("\\xmapsto"),
        _ => None,
    }
}

/// The command that draws the item set above the base, when it is a
/// brace or an accent.
fn above_command(w: &Writer<'_, Latex>, items: Items, flagged: bool) -> Option<&'static str> {
    let item = items.above;
    if under_over::is_brace(w, item) {
        Some("\\overbrace")
    } else {
        under_over::accent(w, item, flagged, false).map(|accent| {
            let narrow = stated_stretch(w, item).map_or_else(
                || {
                    let long = accent == Accent::Bar && under_over::is_long_line(w, item);
                    under_over::is_narrow(w, items.base) && !long
                },
                |stretchy| !stretchy,
            );
            over_command(accent, narrow)
        })
    }
}

/// Whether the accent `item` stretches, when its source states it.
fn stated_stretch(w: &Writer<'_, Latex>, item: NodeId) -> Option<bool> {
    match w.tree.kind(item) {
        Kind::Token(Token {
            class: Class::Operator(operator),
            ..
        }) if operator.stated.contains(Stated::STRETCH) => {
            Some(operator.properties.contains(OperatorProperties::STRETCHY))
        }
        _ => None,
    }
}

/// The command that draws the item set below the base, when it is a
/// brace or an accent.
fn below_command(w: &Writer<'_, Latex>, item: NodeId, flagged: bool) -> Option<&'static str> {
    if under_over::is_brace(w, item) {
        Some("\\underbrace")
    } else {
        under_over::accent(w, item, flagged, true).map(under_command)
    }
}

/// Writes the command for the item set above the base, and opens the
/// group of its argument that holds what lies below it.
fn open_above(w: &mut Writer<'_, Latex>, items: Items, flagged: bool) {
    let command = above_command(w, items, flagged);
    open(w, items.above, command, "\\overset");
}

/// Writes the command for the item set below the base, and opens the
/// group of its argument that holds what lies above it.
fn open_below(w: &mut Writer<'_, Latex>, item: NodeId, flagged: bool) {
    let command = below_command(w, item, flagged);
    open(w, item, command, "\\underset");
}

/// Whether the node is written as one accent or brace command with its
/// argument, which a script can follow as it follows a token. A construct
/// of `\overset`, `\underset` or a labelled arrow is not: both renderers
/// read a script after it as a script of a limit.
pub(super) fn is_unit(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    let (Some(items), Kind::UnderOver(flags)) = (under_over::items(w, id), w.tree.kind(id)) else {
        return false;
    };
    if under_over::shape(w, id) != Shape::Call || arrow(w, items.base).is_some() {
        return false;
    }
    match (w.is_blank(items.below), w.is_blank(items.above)) {
        (true, false) => above_command(w, items, flags.accent_above).is_some(),
        (false, true) => below_command(w, items.below, flags.accent_below).is_some(),
        _ => false,
    }
}

/// Writes `command`, which the mark `item` stands for, and opens its
/// argument. Without one, `fallback` takes `item` as its first argument
/// and the base as its second.
fn open(w: &mut Writer<'_, Latex>, item: NodeId, command: Option<&str>, fallback: &str) {
    if let Some(command) = command {
        w.command(command);
        w.account(item);
    } else {
        w.command(fallback);
        w.open_group();
        w.in_script(|w| w.node(item));
        w.close_group();
    }
    w.open_group();
}

/// The command of an accent above a base: the wide command when the
/// base is not narrow and there is one.
fn over_command(accent: Accent, narrow: bool) -> &'static str {
    match (accent, narrow) {
        (Accent::Hat, true) => "\\hat",
        (Accent::Hat, false) => "\\widehat",
        (Accent::Tilde, true) => "\\tilde",
        (Accent::Tilde, false) => "\\widetilde",
        (Accent::Bar, true) => "\\bar",
        (Accent::Bar, false) => "\\overline",
        (Accent::Right, true) => "\\vec",
        (Accent::Right, false) => "\\overrightarrow",
        (Accent::Left, _) => "\\overleftarrow",
        (Accent::Both, _) => "\\overleftrightarrow",
        (Accent::Dot, _) => "\\dot",
        (Accent::Ddot, _) => "\\ddot",
        (Accent::Dddot, _) => "\\dddot",
        (Accent::Ddddot, _) => "\\ddddot",
        (Accent::Check, _) => "\\check",
        (Accent::Breve, _) => "\\breve",
        (Accent::Acute, _) => "\\acute",
        (Accent::Grave, _) => "\\grave",
        (Accent::Ring, _) => "\\mathring",
    }
}

/// The command that sets the combining mark over a letter, as `\acute`
/// does for U+0301.
pub(super) fn mark_command(mark: char) -> Option<&'static str> {
    under_over::accent_of_mark(mark).map(|accent| over_command(accent, true))
}

/// The command of an accent below a base. Only an accent that can be set
/// below a base reaches it.
fn under_command(accent: Accent) -> &'static str {
    match accent {
        Accent::Right => "\\underrightarrow",
        Accent::Left => "\\underleftarrow",
        Accent::Both => "\\underleftrightarrow",
        _ => "\\underline",
    }
}
