//! Readers: each turns one formula in its source format into a math tree.
//!
//! A reader implements [`Reader`] in a module of its own and depends on no
//! other reader. What several readers share lives outside them: the
//! markup scanner for formats written in XML, the character tables and the
//! tree builder.

#[cfg(feature = "read-latex")]
pub mod latex;
#[cfg(feature = "read-mathml")]
pub mod mathml;
#[cfg(feature = "read-text")]
pub mod text;

use crate::ledger::Ledger;
use crate::tables;
use crate::tree::{Class, Form, Kind, TextRef, Texts, Token, Tree, Variant};
use crate::{FallbackCode, Recorded, TakenFrom};

/// A source format's reader. A conversion parses the input, which may
/// end it early with carried TeX, and then lowers what it parsed into
/// the math tree.
pub trait Reader {
    /// The options of the format, as declared in [`crate::formats`].
    type Options;
    /// What the reader keeps between its two steps and reuses from one
    /// conversion to the next, such as its syntax tree. It lives in the
    /// workspace.
    type Buffers: Default + std::fmt::Debug;

    /// Parses `input` into `buffers`, writing any text that differs from
    /// the input to the end of `scratch`. Returns `None` when the input
    /// holds no formula. When `carried_tex` is given, the reader looks
    /// for TeX that the formula carries and returns the first that the
    /// function accepts.
    fn parse(
        options: &Self::Options,
        input: &str,
        buffers: &mut Self::Buffers,
        scratch: &mut String,
        carried_tex: Option<&dyn Fn(&str) -> bool>,
    ) -> Option<Parsed>;

    /// Lowers the parsed formula into a valid math tree.
    fn lower(options: &Self::Options, input: &str, buffers: &mut Self::Buffers, build: Build<'_>);

    /// Whether the options ask for carried TeX instead of a conversion.
    fn prefers_carried_tex(_options: &Self::Options) -> bool {
        false
    }
}

/// What parsing found besides the syntax tree.
pub struct Parsed {
    /// Whether the formula is a display formula.
    pub display: bool,
    /// The carried TeX that was accepted, and where it was found.
    pub carried_tex: Option<(TextRef, TakenFrom)>,
    /// A fallback recorded once the conversion is done, after those of
    /// the later stages, with a count as its detail.
    pub last: Option<(FallbackCode, u32)>,
}

/// The tree builder: what lowering writes to. Each node is appended to
/// `tree` in pre-order. Text that differs from the input goes to the end
/// of `scratch`, every character of a token or text node is entered in
/// `ledger`, and what cannot be converted is recorded in `fallbacks`.
pub struct Build<'a> {
    pub tree: &'a mut Tree,
    pub scratch: &'a mut String,
    pub fallbacks: &'a mut Vec<Recorded>,
    pub ledger: &'a mut Ledger,
}

/// Lowers a degree sign as the ring operator in the superscript of a
/// script with an empty base, as LaTeX writes it with `^\circ`, so that
/// every way of writing it gives one tree.
pub(crate) fn degree_sign(tree: &mut Tree, input: &str, scratch: &mut String, ledger: &mut Ledger) {
    ledger.left_out("degree-sign", '\u{b0}');
    let start = scratch.len();
    scratch.push('\u{2218}');
    let ring = TextRef::scratch(start, scratch.len());
    let operator = tables::dictionary_operator("\u{2218}", Form::Infix);
    let script = tree.open(Kind::Script {
        right_pairs: 1,
        left_pairs: 0,
    });
    tree.leaf(Kind::Row);
    tree.leaf(Kind::Row);
    let texts = Texts { input, scratch };
    ledger.enter(ring, texts);
    tree.text_leaf(
        Kind::Token(Token {
            class: Class::Operator(operator),
            text: ring,
            variant: Variant::Normal,
        }),
        texts,
    );
    tree.close(script);
}

/// A lowering that sets the combining accents at the end of a token's
/// text over what comes before them, as [`marked`] does.
#[cfg(any(feature = "read-latex", feature = "read-text"))]
pub(crate) trait Accents {
    /// The tree being built.
    fn tree(&mut self) -> &mut Tree;
    /// The characters of `text`.
    fn text(&self, text: TextRef) -> &str;
    /// Lowers the accent `text` as an operator with the accent property.
    fn accent_mark(&mut self, text: TextRef);
}

/// Lowers the text of a letter or symbol that may end in combining
/// accents, as `lower` lowers text without them. Each of the last
/// [`tables::MAX_ACCENTS`] accents that follows other text becomes the
/// item of an `UnderOver` node over what comes before it, the last
/// accent outermost; accents before those stay in the text.
#[cfg(any(feature = "read-latex", feature = "read-text"))]
pub(crate) fn marked<L: Accents>(
    lowering: &mut L,
    text: TextRef,
    slot: crate::tree::Slot,
    lower: fn(&mut L, TextRef, crate::tree::Slot),
) {
    let mut accents = [(0, '\0'); tables::MAX_ACCENTS];
    let mut count = 0;
    let mut rest = lowering.text(text);
    while count < tables::MAX_ACCENTS
        && let Some(last) = rest.chars().next_back()
        && rest.chars().nth(1).is_some()
        && tables::is_combining_accent(last)
    {
        let split = rest.len() - last.len_utf8();
        if let Some(place) = accents.get_mut(count) {
            *place = (split, last);
        }
        count += 1;
        rest = rest.get(..split).unwrap_or("");
    }
    // Accents stand over a character that is not an accent.
    if count > 0 && rest.chars().all(tables::is_combining_accent) {
        count = 0;
        rest = lowering.text(text);
    }
    if count == 0 {
        lower(lowering, text, slot);
        return;
    }
    let base_len = rest.len();
    let accents = accents.get(..count).unwrap_or(&[]);
    let mut nodes = [0; tables::MAX_ACCENTS];
    for (node, &(_, accent)) in nodes.iter_mut().zip(accents) {
        let below = tables::is_accent_below(accent);
        *node = lowering
            .tree()
            .open(Kind::UnderOver(crate::tree::UnderOver {
                accent_below: below,
                accent_above: !below,
            }));
    }
    lower(lowering, text.slice(0, base_len), crate::tree::Slot::Fixed);
    for (&node, &(split, accent)) in nodes.iter().zip(accents).rev() {
        let mark = text.slice(split, split + accent.len_utf8());
        if tables::is_accent_below(accent) {
            lowering.accent_mark(mark);
            lowering.tree().leaf(Kind::Row);
        } else {
            lowering.tree().leaf(Kind::Row);
            lowering.accent_mark(mark);
        }
        lowering.tree().close(node);
    }
}

/// The text of a letter that Unicode composes from a base letter and
/// accents, such as `ĥ`, followed by any combining accents typed after
/// it, as the base letter followed by all the accents, innermost first,
/// written to the end of `scratch`, so that a reader sets every accent
/// over the letter as it sets typed combining accents. `None` for any
/// other text.
#[cfg(any(feature = "read-latex", feature = "read-mathml"))]
#[inline]
pub(crate) fn decomposed_letter(text: &str, scratch: &mut String) -> Option<TextRef> {
    let mut characters = text.chars();
    let letter = characters.next()?;
    if letter.is_ascii()
        || !letter.is_alphabetic()
        || !characters.clone().all(tables::is_combining_accent)
    {
        return None;
    }
    let mut base = letter;
    let mut marks = [None; tables::MAX_ACCENTS];
    let mut count = 0;
    while let Some((next, mark)) = tables::decompose(base)
        && tables::is_combining_accent(mark)
        && let Some(slot) = marks.get_mut(count)
    {
        *slot = Some(mark);
        base = next;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let start = scratch.len();
    scratch.push(base);
    // The accent applied last is the first one found and the
    // outermost, so it comes last in the text.
    for mark in marks.iter().take(count).rev().flatten() {
        scratch.push(*mark);
    }
    scratch.extend(characters);
    Some(TextRef::scratch(start, scratch.len()))
}
