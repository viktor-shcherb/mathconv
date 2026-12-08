//! Scripts: `Script` nodes. The helpers [`base`] and [`scripts`] write
//! one base with one subscript and one superscript, as limits do.

use super::{Latex, under_over, variant_command};
use crate::tree::{Class, Kind, MathStyle, NodeId, Stated, Token};
use crate::write::under_over::{Limits, limits};
use crate::write::{Held, Superscript, Writer};

/// Writes a script node: the left pairs, then the base, then the right
/// pairs. Each pair of left scripts follows an empty group, and the base
/// follows them. A right pair after the first written one also follows
/// an empty group, so that it does not join the scripts before it. An
/// empty base is an empty group, left out only when its scripts are a
/// mark that attaches to the item before the node (see [`attaches`]).
pub(super) fn script(w: &mut Writer<'_, Latex>, id: NodeId, right_pairs: u32, left_pairs: u32) {
    let tree = w.tree;
    let Some(base_id) = tree.children(id).next() else {
        return;
    };
    let right = usize::try_from(right_pairs).unwrap_or(usize::MAX);
    let left_parts = tree
        .children(id)
        .skip(right.saturating_mul(2).saturating_add(1));
    // The base comes directly after the left pairs.
    let base_follows = left_pairs > 0 && starts_with_letter_or_digit(w, base_id);
    pairs(w, left_parts, left_pairs, true, base_follows);
    let (before, after) = w.neighbours(id);
    let attached = left_pairs == 0
        && w.is_blank(base_id)
        && first_pair(w, tree.children(id).skip(1), right_pairs)
            .zip(before)
            .is_some_and(|((sub, sup), before)| attaches(w, before, sub, sup));
    if !attached {
        // In display style LaTeX sets the scripts of an operator with
        // movable limits below and above it; scripts beside it need
        // `\nolimits` there, unless the operator is written as an
        // ordinary item, which takes its scripts beside it anyway.
        if right_pairs > 0
            && w.math_style() == MathStyle::Display
            && limits(w, base_id) == Some(Limits::Plain)
            && !is_written_ordinary(w, base_id)
        {
            limited_base(w, base_id, "\\nolimits");
        } else {
            base(w, base_id);
        }
    }
    let followed = after.is_some_and(|next| starts_with_letter_or_digit(w, next));
    pairs(w, tree.children(id).skip(1), right_pairs, false, followed);
}

/// Writes the base at `id` followed by `control`, `\limits` or
/// `\nolimits`. These follow only an operator, so an operator that
/// LaTeX knows only as its character is written in `\mathop`.
pub(super) fn limited_base(w: &mut Writer<'_, Latex>, id: NodeId, control: &str) {
    if is_bare_character(w, id) {
        w.command("\\mathop");
        w.open_group();
        w.node(id);
        w.close_group();
    } else {
        base(w, id);
    }
    let space = w.take_space();
    w.command(control);
    if space {
        w.ask_space();
    }
}

/// Whether the base at `id` is an operator written as its one character
/// without a class command.
fn is_bare_character(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    let Kind::Token(Token {
        class: class @ Class::Operator(operator),
        text,
        ..
    }) = w.tree.kind(w.sole(id))
    else {
        return false;
    };
    let text = w.texts.get(text);
    let mut characters = text.chars();
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return false;
    };
    !matches!(
        super::spelling(character, class),
        super::Spelling::Command(_)
    ) && super::class_command(operator, text, super::reread_form(w, id, operator, text)).is_none()
}

/// Whether the base at `id` is an operator written in a group or with a
/// class command other than `\mathop`, which makes it an item that
/// takes no limits.
fn is_written_ordinary(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    let Kind::Token(Token {
        class: Class::Operator(operator),
        text,
        ..
    }) = w.tree.kind(id)
    else {
        return false;
    };
    let text = w.texts.get(text);
    super::class_command(operator, text, super::reread_form(w, id, operator, text))
        .is_some_and(|command| command != "\\mathop")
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

/// Whether scripts `sub` and `sup` on an empty base attach to node
/// `before`, the item before it in the same row, without the empty group
/// between them. That holds only for a mark that the author attaches to
/// that item: a superscript of primes or a degree sign with no
/// subscript, after an identifier, a number or a fence that carries no
/// superscript yet. Any other empty base keeps its group, as it changes
/// where TeX sets the scripts.
fn attaches(w: &Writer<'_, Latex>, before: NodeId, sub: NodeId, sup: NodeId) -> bool {
    w.is_blank(sub)
        && w.held().superscript == Superscript::None
        && (w.is_primes(sup) || is_degree(w, sup))
        && match w.tree.kind(before) {
            Kind::Token(Token {
                class: Class::Identifier | Class::Number,
                text,
                ..
            }) => !w.texts.get(text).is_empty(),
            Kind::Fence { .. } => true,
            _ => false,
        }
}

/// Whether node `id` is a degree sign: the ring operator or the degree
/// character, alone.
fn is_degree(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    match w.tree.kind(w.sole(id)) {
        Kind::Token(Token { text, .. }) => matches!(w.texts.get(text), "\u{2218}" | "\u{b0}"),
        _ => false,
    }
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

/// Writes the base of a script: as it is when it is one token, one text,
/// a fence or a command with its arguments, and in braces otherwise. An
/// empty base is an empty group, so that the scripts do not attach to the
/// item before it. A base that ends in a script of its own, such as a
/// token that ends in a prime, is in braces too, and so is the degree
/// sign, on its empty group.
pub(super) fn base(w: &mut Writer<'_, Latex>, id: NodeId) {
    let id = w.sole(id);
    if w.is_blank(id) {
        w.command("{}");
    } else if matches!(w.tree.kind(id), Kind::Token(Token { text, .. }) if w.texts.get(text) == "\u{b0}")
    {
        // The degree sign is written as a superscript, which the base's
        // braces keep on an empty group of its own.
        w.open_group();
        w.node(id);
        w.close_group();
    } else if is_atom(w, id) {
        let asked = w.is_space_asked();
        let start = w.out.len();
        w.node(id);
        if w.held() != Held::default() {
            brace_from(w, start, asked);
        }
    } else {
        w.open_group();
        w.node(id);
        w.close_group();
    }
}

/// Puts the output from `start` on in braces, as if they had been opened
/// there. A space at `start` stays before them when it was `asked` for;
/// otherwise it only separated a control word from a letter, which the
/// brace does too. An empty group that keeps a prime off the item before
/// gives way to the brace.
fn brace_from(w: &mut Writer<'_, Latex>, start: usize, asked: bool) {
    let mut at = start;
    let mut end = start;
    if w.out
        .get(start..)
        .is_some_and(|written| written.starts_with(' '))
    {
        if asked {
            at += 1;
        }
        end += 1;
    }
    if w.out
        .get(end..)
        .is_some_and(|written| written.starts_with("{}'"))
    {
        end += 2;
    }
    w.out.replace_range(at..end, "{");
    w.close_group();
}

/// Whether node `id` is written as one unit that a script can follow: a
/// token, a text, a fence, a command kept as written, an accent or
/// other command with its arguments, an enclosure in a command, or a row
/// written as one run.
fn is_atom(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    match w.tree.kind(id) {
        Kind::Token(_) | Kind::Text { .. } | Kind::Fence { .. } | Kind::Verbatim(_) => true,
        Kind::Enclosure { notations, .. } => notations.layers().iter().any(Option::is_some),
        Kind::Row => w.is_one_run(id),
        Kind::UnderOver(_) => under_over::is_unit(w, id),
        _ => false,
    }
}

/// Writes the subscript and the superscript that attach to what was
/// written before, the subscript first. An empty script is left out. A
/// superscript of primes is written as apostrophes, and the primes that
/// start a longer superscript too, before the rest. The writer notes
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
    } else if let Some(primes) = leading_primes(w, sup) {
        // Primes and more: the apostrophes, then the rest as a
        // superscript, which joins them, as in `f''^2`.
        w.in_script(|w| {
            for child in w.tree.children(sup).take(primes) {
                w.node(child);
            }
        });
        let mut rest = w.tree.children(sup).skip(primes);
        if let (Some(only), None) = (rest.next(), rest.next()) {
            part(w, '^', only, brace);
        } else {
            w.char('^');
            w.in_script(|w| {
                w.open_group();
                for child in w.tree.children(sup).skip(primes) {
                    w.node(child);
                }
                w.close_group();
            });
        }
        Superscript::Other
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

/// How many prime tokens start the row `id` when more items follow
/// them; none when no prime starts it.
fn leading_primes(w: &Writer<'_, Latex>, id: NodeId) -> Option<usize> {
    if !w.tree.is_row(id) {
        return None;
    }
    let primes = w
        .tree
        .children(id)
        .take_while(|&child| w.is_primes(child))
        .count();
    (primes > 0 && w.tree.children(id).nth(primes).is_some()).then_some(primes)
}

/// Writes a script after its marker: bare when it is one Latin letter or
/// one digit and `brace` is false, or an operator written in a group of
/// its own, which is the whole script; in braces otherwise.
fn part(w: &mut Writer<'_, Latex>, marker: char, id: NodeId, brace: bool) {
    w.char(marker);
    w.in_script(|w| {
        if is_bare(w, id, brace) {
            w.node(id);
        } else {
            w.open_group();
            w.node(id);
            w.close_group();
        }
    });
}

/// Whether node `id` is a script part written without braces of its own:
/// one Latin letter or digit, unless `brace`, or an operator whose class
/// command groups it. Only an operator whose form the source states
/// takes a class.
fn is_bare(w: &Writer<'_, Latex>, id: NodeId, brace: bool) -> bool {
    let Kind::Token(Token {
        class,
        text,
        variant,
    }) = w.tree.kind(id)
    else {
        return false;
    };
    let text = w.texts.get(text);
    let mut characters = text.chars();
    let letter_or_digit = matches!((characters.next(), characters.next()), (Some(c), None) if c.is_ascii_alphanumeric())
        && variant_command(variant, text).is_none();
    (!brace && letter_or_digit)
        || matches!(class, Class::Operator(operator)
            if operator.stated.contains(Stated::FORM)
                && super::class_written(w, id, operator, text) == Some(""))
}
