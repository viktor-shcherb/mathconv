//! Scripts: `Script` nodes. The helpers [`base`] and [`scripts`] write
//! one base with one subscript and one superscript, as limits do.

use super::{Look, Operand, Place, Text, WIDE_SPACE, is_letter_or_digit, is_void, name_run};
use crate::tables;
use crate::tree::{Class, Kind, NodeId, TextRef, Token};
use crate::write::{Writer, prime_count};

/// Writes a script node: the left pairs, a space, the base, then the
/// right pairs.
pub(super) fn script(w: &mut Writer<'_, Text>, id: NodeId, right_pairs: u32, left_pairs: u32) {
    let tree = w.tree;
    let Some(base_id) = tree.children(id).next() else {
        return;
    };
    // Asked before the base is written, which moves the writer into
    // the rows inside it.
    let after = After::of(w, id);
    let right = usize::try_from(right_pairs).unwrap_or(usize::MAX);
    let mut left = tree
        .children(id)
        .skip(right.saturating_mul(2).saturating_add(1));
    for _ in 0..left_pairs {
        let (Some(sub), Some(sup)) = (left.next(), left.next()) else {
            break;
        };
        let (sub, sup) = (
            Operand::of(w, sub, Place::Script),
            Operand::of(w, sup, Place::Script),
        );
        if sub.look == Look::Void && sup.look == Look::Void {
            w.hide(sub.id);
            w.hide(sup.id);
        } else {
            w.ask_space();
            parts(w, sub, sup, None);
            w.ask_space();
        }
    }
    // Scripts that write nothing leave the base as it is, and a degree
    // sign needs no base.
    base(w, base_id, |w| {
        let mut parts = tree.children(id).skip(1);
        let degree_sign = right_pairs == 1
            && match (parts.next(), parts.next()) {
                (Some(sub), Some(sup)) => {
                    Operand::of(w, sub, Place::Script).look == Look::Void
                        && degree(w, Operand::of(w, sup, Place::Script)).is_some()
                }
                _ => false,
            };
        degree_sign || tree.children(id).skip(1).all(|part| is_void(w, part))
    });
    let mut right = tree.children(id).skip(1);
    for index in 0..right_pairs {
        let (Some(sub), Some(sup)) = (right.next(), right.next()) else {
            break;
        };
        scripts(w, sub, sup, after.filter(|_| index + 1 == right_pairs));
    }
}

/// Writes the base of a script: as it is when it is simple, a token, a
/// word of text or a fence, or when `scripts_stand_alone` tells that its
/// scripts need no base, and in parentheses otherwise. An empty base is
/// not written.
pub(super) fn base(
    w: &mut Writer<'_, Text>,
    id: NodeId,
    scripts_stand_alone: impl FnOnce(&Writer<'_, Text>) -> bool,
) {
    let base = Operand::of(w, id, Place::Base);
    match base.look {
        Look::Void => w.hide(base.id),
        Look::Simple => w.node(base.id),
        Look::Compound if scripts_stand_alone(w) => w.node(base.id),
        Look::Compound => parenthesised(w, base.id),
    }
}

/// Writes the subscript and the superscript that attach to what was
/// written before, the subscript first. An empty script is left out. A
/// superscript of primes is written as apostrophes. The space that the
/// last item asked for comes after the scripts, unless primes follow
/// them, which never attach to scripts. A last script that what comes
/// `after` them would join is put in parentheses, unless that space
/// separates them.
pub(super) fn scripts(w: &mut Writer<'_, Text>, sub: NodeId, sup: NodeId, after: Option<After>) {
    let space = w.take_space();
    let (sub, sup) = (
        Operand::of(w, sub, Place::Script),
        Operand::of(w, sup, Place::Script),
    );
    parts(w, sub, sup, after.filter(|_| !space));
    if space && !after.is_some_and(|after| after.is_primes(w)) {
        w.ask_space();
    }
}

/// The text of a superscript that is exactly the ring operator or the
/// degree sign, which is written as `°`.
fn degree(w: &Writer<'_, Text>, sup: Operand) -> Option<TextRef> {
    match sup.kind {
        Kind::Token(Token { text, .. }) | Kind::Text { text, .. }
            if matches!(w.texts.get(text), "\u{2218}" | "\u{b0}") =>
        {
            Some(text)
        }
        _ => None,
    }
}

/// Writes the two scripts of a pair, the last one before what comes
/// `after` them; a script that writes nothing is left out. A superscript
/// that is the ring operator or the degree sign, with no subscript, is
/// written as `°` directly after what came before.
fn parts(w: &mut Writer<'_, Text>, sub: Operand, sup: Operand, after: Option<After>) {
    if sub.look == Look::Void
        && let Some(text) = degree(w, sup)
    {
        w.hide(sub.id);
        w.char('\u{b0}');
        w.ledger.written(text, 0);
        return;
    }
    if sub.look == Look::Void {
        w.hide(sub.id);
    } else {
        part(w, '_', sub, after.filter(|_| sup.look == Look::Void));
    }
    if sup.look == Look::Void {
        w.hide(sup.id);
    } else if w.is_primes(sup.id) {
        w.in_script(|w| w.node(sup.id));
    } else {
        part(w, '^', sup, after);
    }
}

/// Writes a script after its marker, in parentheses unless it is simple.
/// A token, a text or a row that what comes `after` it would join is in
/// parentheses too.
fn part(w: &mut Writer<'_, Text>, marker: char, script: Operand, after: Option<After>) {
    w.char(marker);
    w.in_script(|w| {
        let joined = || script.ends_open(w) && after.is_some_and(|after| after.joins(w));
        if script.look == Look::Simple && !joined() {
            w.node(script.id);
        } else {
            parenthesised(w, script.id);
        }
    });
}

/// What comes after a node in its row: the item after it and the end
/// of the row. It is taken before the node is written, which moves the
/// writer into the rows inside it.
#[derive(Clone, Copy)]
pub(super) struct After {
    next: NodeId,
    end: NodeId,
}

impl After {
    /// What comes after node `id`, when the writer is writing it as an
    /// item of its row and an item follows it.
    pub(super) fn of(w: &Writer<'_, Text>, id: NodeId) -> Option<Self> {
        let next = w.neighbours(id).1?;
        Some(Self {
            next,
            end: w.tree.end(w.row),
        })
    }

    /// Whether the next item is a token that starts with a prime.
    fn is_primes(self, w: &Writer<'_, Text>) -> bool {
        matches!(w.tree.kind(self.next), Kind::Token(Token { text, .. })
            if w.texts.get(text).chars().next().is_some_and(|c| prime_count(c) > 0))
    }

    /// Whether the first item that writes something starts with a letter
    /// or a digit, with nothing written before it, so that it would join
    /// a letter or a digit written before it.
    pub(super) fn joins(self, w: &Writer<'_, Text>) -> bool {
        let Self { mut next, end } = self;
        loop {
            let silent = match w.tree.kind(next) {
                Kind::Space { width } => width < WIDE_SPACE,
                Kind::Token(Token { text, .. }) => {
                    let text = w.texts.get(text);
                    text.is_empty() || tables::is_invisible_operator(text)
                }
                _ => w.tree.writes_nothing(next, w.texts),
            };
            if !silent {
                return starts_with_letter_or_digit(w, next);
            }
            next = w.tree.end(next).max(next.saturating_add(1));
            if next >= end {
                return false;
            }
        }
    }
}

/// Whether node `id` is written starting with a letter or a digit.
pub(super) fn starts_with_letter_or_digit(w: &Writer<'_, Text>, id: NodeId) -> bool {
    match w.tree.kind(id) {
        // A space separates a function name from a letter or a digit.
        Kind::Token(Token {
            class: Class::FunctionName,
            ..
        }) => false,
        // Nor from letters that spell one.
        Kind::Token(Token { text, .. }) => {
            let text = w.texts.get(text);
            text.chars().next().is_some_and(is_letter_or_digit) && name_run(text).is_none()
        }
        Kind::Text { text, .. } => w
            .texts
            .get(text)
            .chars()
            .next()
            .is_some_and(is_letter_or_digit),
        Kind::Script { left_pairs: 0, .. } | Kind::Row | Kind::Unknown | Kind::Style(_) => w
            .tree
            .children(id)
            .next()
            .is_some_and(|first| starts_with_letter_or_digit(w, first)),
        _ => false,
    }
}

fn parenthesised(w: &mut Writer<'_, Text>, id: NodeId) {
    w.char('(');
    w.node(id);
    w.take_space();
    w.char(')');
}
