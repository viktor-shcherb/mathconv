//! The text writer: readable plain Unicode text on one line. Each family
//! of node kinds has its own file.

mod fence;
mod fraction;
mod root;
mod script;
mod style;
mod table;
mod under_over;

use super::{Format, Writer};
use crate::Recorded;
use crate::ledger::Ledger;
use crate::tables;
use crate::tree::{
    Dimensions, FractionLine, NodeId, Notations, TableRole, TextRef, Texts, Token, Tree, UnderOver,
    Variant,
};

/// The narrowest `Space`, in eighteenths of an em, written as a space.
const WIDE_SPACE: i32 = 5;

/// The text target format.
pub struct Text;

/// Appends the text form of `tree` to `out`.
pub fn write(
    tree: &Tree,
    texts: Texts,
    out: &mut String,
    fallbacks: &mut Vec<Recorded>,
    ledger: &mut Ledger,
) {
    Writer::<Text>::new(tree, texts, out, fallbacks, ledger).write();
}

impl Format for Text {
    /// Writes a token's characters, styled by its variant.
    fn token(w: &mut Writer<'_, Self>, token: Token, text: &str) {
        for (offset, character) in text.char_indices() {
            let styled = match token.variant {
                Variant::Normal | Variant::Italic => None,
                variant => tables::styled_letter(character, variant),
            };
            text_char(w, styled.unwrap_or(character));
            w.ledger.written(token.text, offset);
        }
    }

    fn text(w: &mut Writer<'_, Self>, text: TextRef, _variant: Variant) {
        let texts = w.texts;
        for (offset, character) in texts.get(text).char_indices() {
            text_char(w, character);
            w.ledger.written(text, offset);
        }
    }

    fn space(w: &mut Writer<'_, Self>, width: i32) {
        if width >= WIDE_SPACE {
            w.ask_space();
        }
    }

    /// No operator gets spaces inside a script.
    fn spaced_in_script(_text: &str) -> bool {
        false
    }

    fn fraction(w: &mut Writer<'_, Self>, id: NodeId, line: FractionLine) {
        fraction::fraction(w, id, line);
    }

    fn script(w: &mut Writer<'_, Self>, id: NodeId, right_pairs: u32, left_pairs: u32) {
        script::script(w, id, right_pairs, left_pairs);
    }

    fn under_over(w: &mut Writer<'_, Self>, id: NodeId, under_over: UnderOver) {
        under_over::under_over(w, id, under_over);
    }

    fn root(w: &mut Writer<'_, Self>, id: NodeId) {
        root::root(w, id);
    }

    fn fence(w: &mut Writer<'_, Self>, id: NodeId, stretchy: bool) {
        fence::fence(w, id, stretchy);
    }

    fn table(w: &mut Writer<'_, Self>, id: NodeId, role: TableRole, layout: u32) {
        table::table(w, id, role, layout);
    }

    fn enclosure(w: &mut Writer<'_, Self>, id: NodeId, notations: Notations) {
        style::enclosure(w, id, notations);
    }

    fn phantom(w: &mut Writer<'_, Self>, id: NodeId, shown: bool, kept: Dimensions) {
        style::phantom(w, id, shown, kept);
    }
}

/// Writes one character. Spaces are written only between two other
/// characters, and never two in a row.
fn text_char(w: &mut Writer<'_, Text>, character: char) {
    if matches!(character, ' ' | '\u{a0}') {
        w.ask_space();
    } else {
        w.char(character);
    }
}
