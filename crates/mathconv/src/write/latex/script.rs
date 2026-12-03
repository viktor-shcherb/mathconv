//! Scripts: `Script` nodes. The helpers [`base`] and [`scripts`] write
//! one base with one subscript and one superscript, as limits do.

use super::{Latex, NEGATION_OVERLAY, style_span, under_over, variant_command};
use crate::tree::{Class, Form, Kind, NodeId, Operator, OperatorProperties, Token};
use crate::write::prime_count;
use crate::write::{Held, Superscript, Writer};

/// Writes a script node: the left pairs, then the base, then the right
/// pairs. Each pair of left scripts follows an empty group, and the base
/// follows them. A right pair after the first written one also follows
/// an empty group, so that it does not join the scripts before it. An
/// empty base with no left scripts is left out when its scripts attach
/// to the item before the node (see [`attaches`]), unless that item has a
/// superscript already.
pub(super) fn script(w: &mut Writer<'_, Latex>, id: NodeId, right_pairs: u32, left_pairs: u32) {
    let tree = w.tree;
    let Some(base_id) = tree.children(id).next() else {
        return;
    };
    let right = usize::try_from(right_pairs).unwrap_or(usize::MAX);
    let left_parts = tree
        .children(id)
        .skip(right.saturating_mul(2).saturating_add(1));
    pairs(w, left_parts, left_pairs, true, false);
    let (before, after) = w.neighbours(id);
    let attached = left_pairs == 0
        && w.held().superscript != Superscript::Other
        && w.is_blank(base_id)
        && first_pair(w, tree.children(id).skip(1), right_pairs)
            .zip(before)
            .is_some_and(|((sub, sup), before)| attaches(w, before, sub, sup));
    if !attached {
        base(w, base_id);
    }
    let followed = after.is_some_and(|next| starts_with_letter_or_digit(w, next));
    pairs(w, tree.children(id).skip(1), right_pairs, false, followed);
}

/// Writes the script of the `Script` node `id` after a run of letters
/// that ends with its base, which the run's command already holds.
pub(super) fn after_run(w: &mut Writer<'_, Latex>, id: NodeId) {
    let mut parts = w.tree.children(id).skip(1);
    let (Some(sub), Some(sup)) = (parts.next(), parts.next()) else {
        return;
    };
    let next = w.tree.end(id);
    let followed = next < w.tree.end(w.row) && starts_with_letter_or_digit(w, next);
    scripts(w, sub, sup, followed);
}

/// The first pair of `count` pairs of scripts that holds a script.
fn first_pair(
    w: &Writer<'_, Latex>,
    mut parts: impl Iterator<Item = NodeId>,
    count: u32,
) -> Option<(NodeId, NodeId)> {
    for _ in 0..count {
        let (sub, sup) = (parts.next()?, parts.next()?);
        if !(w.is_blank(sub) && w.is_blank(sup)) {
            return Some((sub, sup));
        }
    }
    None
}

/// Whether scripts `sub` and `sup` can attach to node `before`, the item
/// before an empty base, without an empty group between them. That holds
/// when `before` is a token that is not an operator or is one that takes
/// scripts (see [`takes_scripts`]), a text, a fence, or
/// a script with one pair whose scripts do not clash: the new scripts
/// may not repeat a script it holds, and a subscript may not follow its
/// superscript.
fn attaches(w: &Writer<'_, Latex>, before: NodeId, sub: NodeId, sup: NodeId) -> bool {
    match w.tree.kind(before) {
        Kind::Token(Token { class, text, .. }) => {
            let operator = match class {
                Class::Operator(operator) => takes_scripts(operator),
                _ => true,
            };
            operator && !w.texts.get(text).is_empty() && !ends_with_prime(w, before)
        }
        Kind::Text { text, .. } => !w.texts.get(text).is_empty(),
        Kind::Fence { .. } => true,
        Kind::Script {
            right_pairs: 1,
            left_pairs: _,
        } => {
            let mut held = w.tree.children(before);
            let (Some(base), Some(below), Some(above)) = (held.next(), held.next(), held.next())
            else {
                return false;
            };
            let (held_below, held_above) = (!w.is_blank(below), !w.is_blank(above));
            let (added_below, added_above) = (!w.is_blank(sub), !w.is_blank(sup));
            let clash = (held_below && added_below) || (held_above && (added_above || added_below));
            !w.is_blank(base) && !clash
        }
        _ => false,
    }
}

/// Whether an operator carries scripts of its own: a large operator, which
/// takes limits, and a relation or an arrow, which the dictionary sets
/// apart with thick space on both sides and over which marks are set.
/// Any other operator, such as a sign, is no base for a script that
/// stands on an empty group.
fn takes_scripts(operator: Operator) -> bool {
    operator
        .properties
        .contains(OperatorProperties::LARGE_OPERATOR)
        || (operator.form == Form::Infix && operator.space_before >= 5 && operator.space_after >= 5)
}

/// Whether node `id` is written starting with a Latin letter or a digit
/// that no command precedes.
pub(super) fn starts_with_letter_or_digit(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    match w.tree.kind(id) {
        Kind::Token(Token {
            class,
            text,
            variant,
            ..
        }) => {
            let text = w.texts.get(text);
            !matches!(class, Class::FunctionName)
                && text
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric())
                && variant_command(variant, text).is_none()
        }
        Kind::Script { left_pairs: 0, .. } | Kind::Row | Kind::Unknown => w
            .tree
            .children(id)
            .next()
            .is_some_and(|first| starts_with_letter_or_digit(w, first)),
        _ => false,
    }
}

/// Writes `count` pairs of scripts, each pair after an empty group
/// except, when `group_first` is false, the first one written. The last
/// pair is `followed` when an item that starts with a letter or digit
/// comes directly after the node.
fn pairs(
    w: &mut Writer<'_, Latex>,
    mut parts: impl Iterator<Item = NodeId>,
    count: u32,
    group_first: bool,
    followed: bool,
) {
    let mut grouped = group_first;
    for index in 0..count {
        let (Some(sub), Some(sup)) = (parts.next(), parts.next()) else {
            return;
        };
        if w.is_blank(sub) && w.is_blank(sup) {
            continue;
        }
        if grouped {
            w.command("{}");
        }
        scripts(w, sub, sup, followed && index + 1 == count);
        grouped = true;
    }
}

/// Whether node `id` is a token written with a prime as its last
/// character, outside any style command, such as `f'`, `\mathrm{f}?'`, a
/// struck prime `\not'` or a prime alone. A script after it would be a
/// second superscript.
fn ends_with_prime(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    let Kind::Token(Token { text, variant, .. }) = w.tree.kind(id) else {
        return false;
    };
    let text = w.texts.get(text);
    // The combining slash after a prime is written as `\not` before it.
    text.trim_end_matches(NEGATION_OVERLAY)
        .chars()
        .next_back()
        .is_some_and(|c| prime_count(c) > 0)
        && style_span(variant, text).is_none_or(|(_, _, end)| end < text.len())
}

/// Writes the base of a script: as it is when it is one token, one text,
/// a fence or a command with its arguments, and in braces otherwise. An
/// empty base is an empty group, so that the scripts do not attach to the
/// item before it. A token that ends with a prime, which is a script of
/// its own, is in braces too.
pub(super) fn base(w: &mut Writer<'_, Latex>, id: NodeId) {
    let id = w.sole(id);
    if w.is_blank(id) {
        w.command("{}");
    } else if is_atom(w, id) {
        w.node(id);
    } else {
        w.open_group();
        w.node(id);
        w.close_group();
    }
}

/// Whether node `id` is written as one unit that a script can follow: a
/// token, a text, a fence, or an accent or other command with its
/// arguments.
fn is_atom(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    match w.tree.kind(id) {
        Kind::Token(_) => !ends_with_prime(w, id),
        Kind::Text { .. } | Kind::Fence { .. } => true,
        Kind::UnderOver(_) => under_over::is_unit(w, id),
        _ => false,
    }
}

/// Writes the subscript and the superscript that attach to what was
/// written before, the subscript first. An empty script is left out. A
/// superscript of primes is written as apostrophes. The writer notes
/// the scripts that the item then carries, which a script or a prime
/// after it must not join. The space that the last item asked for comes
/// after the scripts. When `followed`, a letter
/// or a digit comes directly after them, so a last script that would be
/// bare is braced, unless that space separates them.
pub(super) fn scripts(w: &mut Writer<'_, Latex>, sub: NodeId, sup: NodeId, followed: bool) {
    let held = w.held();
    let space = w.take_space();
    let brace = followed && !space;
    let subscript = !w.is_blank(sub);
    if subscript {
        part(w, '_', sub, brace && w.is_blank(sup));
    }
    let superscript = if w.is_primes(sup) {
        w.in_script(|w| w.node(sup));
        Superscript::Primes
    } else if !w.is_blank(sup) {
        part(w, '^', sup, brace);
        Superscript::Other
    } else {
        held.superscript
    };
    w.hold(Held {
        subscript: held.subscript || subscript,
        superscript,
    });
    if space {
        w.ask_space();
    }
}

/// Writes a script after its marker: bare when it is one Latin letter or
/// one digit and `brace` is false, in braces otherwise.
fn part(w: &mut Writer<'_, Latex>, marker: char, id: NodeId, brace: bool) {
    w.char(marker);
    w.in_script(|w| {
        if !brace && is_letter_or_digit(w, id) {
            w.node(id);
        } else {
            w.open_group();
            w.node(id);
            w.close_group();
        }
    });
}

/// Whether node `id` is written as exactly one Latin letter or digit.
fn is_letter_or_digit(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    let Kind::Token(Token { text, variant, .. }) = w.tree.kind(id) else {
        return false;
    };
    let text = w.texts.get(text);
    let mut characters = text.chars();
    matches!((characters.next(), characters.next()), (Some(c), None) if c.is_ascii_alphanumeric())
        && variant_command(variant, text).is_none()
}
