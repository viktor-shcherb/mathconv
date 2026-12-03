//! The text writer: readable plain Unicode text on one line.

use super::starts_tag;
use crate::tables;
use crate::tree::{Class, Kind, NodeId, Texts, Token, Tree, Variant};

/// The narrowest `Space`, in eighteenths of an em, written as a space.
const WIDE_SPACE: i32 = 5;

/// Appends the text form of `tree` to `out`.
pub fn write(tree: &Tree, texts: Texts, out: &mut String) {
    let mut writer = Writer {
        tree,
        texts,
        out,
        pending_space: false,
    };
    if let Some(root) = tree.root() {
        writer.node(root);
    }
}

struct Writer<'a> {
    tree: &'a Tree,
    texts: Texts<'a>,
    out: &'a mut String,
    /// A space has been asked for and not yet written. Spaces are written
    /// only between two other characters, and never two in a row.
    pending_space: bool,
}

impl Writer<'_> {
    fn node(&mut self, id: NodeId) {
        match self.tree.kind(id) {
            Kind::Token(token) => self.token(token),
            Kind::Text { text, .. } => {
                for character in self.texts.get(text).chars() {
                    self.char(character);
                }
            }
            Kind::Space { width } => {
                if width >= WIDE_SPACE {
                    self.pending_space = true;
                }
            }
            // The kinds the MathML reader does not produce are written as
            // a row of their children.
            Kind::Row
            | Kind::Unknown
            | Kind::Fraction { .. }
            | Kind::Script { .. }
            | Kind::UnderOver { .. }
            | Kind::Root
            | Kind::Fence { .. }
            | Kind::Table { .. }
            | Kind::Enclosure { .. }
            | Kind::Phantom { .. }
            | Kind::Verbatim(_) => {
                for child in self.tree.children(id) {
                    self.node(child);
                }
            }
        }
    }

    /// Writes a token's characters, styled by its variant, with the space
    /// the operator dictionary gives an operator.
    fn token(&mut self, token: Token) {
        let text = self.texts.get(token.text);
        if text.is_empty() {
            return;
        }
        let operator = match token.class {
            Class::Operator(operator) => Some(operator),
            _ => None,
        };
        if operator.is_some_and(|o| o.space_before > 0) {
            self.pending_space = true;
        }
        for character in text.chars() {
            let styled = match token.variant {
                Variant::Normal | Variant::Italic => None,
                variant => tables::styled_letter(character, variant),
            };
            self.char(styled.unwrap_or(character));
        }
        if operator.is_some_and(|o| o.space_after > 0) {
            self.pending_space = true;
        }
    }

    fn char(&mut self, character: char) {
        if matches!(character, ' ' | '\u{a0}') {
            self.pending_space = true;
            return;
        }
        let after_lt = self.out.ends_with('<') && starts_tag(character);
        if (self.pending_space || after_lt) && !self.out.is_empty() {
            self.out.push(' ');
        }
        self.pending_space = false;
        self.out.push(character);
    }
}
