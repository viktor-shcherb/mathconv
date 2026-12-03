//! Fenced content: `mfenced`.

use super::{At, Lowering, OperatorItem, RowItems, is_whitespace};
use crate::read::mathml::is_left_out;
use crate::read::mathml::names::Attr;
use crate::tables;
use crate::tree::{Class, Form, Kind, Operator, OperatorProperties, Slot, TextRef, Token, Variant};

/// The separator characters of an `mfenced` and where the next one is
/// taken from.
#[derive(Clone, Copy)]
pub(super) struct Separators {
    text: TextRef,
    /// The byte of the text's buffer where the next character starts.
    position: usize,
    /// The separator used last, which stands for every one after the
    /// characters run out.
    last: Option<TextRef>,
}

impl Lowering<'_> {
    /// Lowers `mfenced` as a `Fence` around a row of its children, with
    /// the separators between them, except next to a child that is an
    /// operator. An empty `open`, `close` or `separators` means none.
    pub(super) fn fence(&mut self, at: At) {
        // The delimiters default to parentheses only when neither is
        // given; the one that is absent beside a given one is empty.
        let given = |name| self.document.attribute_ref(at.element, name).is_some();
        let (open_given, close_given) = (given(Attr::Open), given(Attr::Close));
        let open = self.fence_text(at, Attr::Open, if close_given { "" } else { "(" });
        let close = self.fence_text(at, Attr::Close, if open_given { "" } else { ")" });
        let separators = self.fence_text(at, Attr::Separators, ",");
        let fence = self.tree.open(Kind::Fence { stretchy: true });
        self.delimiter(open, Form::Prefix);
        let content = self.open_row(Kind::Row, Slot::Row);
        let separators = Separators {
            text: separators,
            position: separators.start(),
            last: None,
        };
        self.row(at.id, at.depth, Some(separators));
        self.close_row(content);
        self.delimiter(close, Form::Postfix);
        self.tree.close(fence);
    }

    /// The value of an attribute without the whitespace around it and
    /// without control characters, or `default` when the element has
    /// none.
    fn fence_text(&mut self, at: At, name: Attr, default: &str) -> TextRef {
        let Some(value) = self.document.attribute_ref(at.element, name) else {
            let start = self.scratch.len();
            self.scratch.push_str(default);
            return TextRef::scratch(start, self.scratch.len());
        };
        let full = self.texts().get(value);
        let start = full.len() - full.trim_start_matches(is_whitespace).len();
        let end = full.trim_end_matches(is_whitespace).len().max(start);
        let trimmed = value.slice(start, end);
        self.drop_characters(trimmed, "dropped-characters", |c, _| is_left_out(c))
    }

    /// Appends a delimiter of a fence: a stretchy fence operator, empty
    /// when the fence has none on that side.
    pub(super) fn delimiter(&mut self, text: TextRef, form: Form) {
        let operator = Operator {
            form,
            properties: OperatorProperties::STRETCHY.union(OperatorProperties::FENCE),
            space_before: 0,
            space_after: 0,
            form_fixed: false,
        };
        self.leaf(Kind::Token(Token {
            class: Class::Operator(operator),
            text,
            variant: Variant::Normal,
        }));
    }

    /// Appends the separator that goes between two elements: the next
    /// character of the separators, or the last one again.
    pub(super) fn separator(&mut self, separators: &mut Separators, items: &mut RowItems) {
        let text = loop {
            let Some(character) = self.char_at(separators.text, separators.position) else {
                break separators.last;
            };
            let offset = separators.position - separators.text.start();
            separators.position += character.len_utf8();
            if !is_whitespace(character) {
                let piece = separators.text.slice(offset, offset + character.len_utf8());
                separators.last = Some(piece);
                break Some(piece);
            }
        };
        let Some(text) = text else {
            return;
        };
        let mut operator = tables::dictionary_operator(self.texts().get(text), Form::Infix);
        operator.properties.set(OperatorProperties::SEPARATOR, true);
        let id = self.leaf(Kind::Token(Token {
            class: Class::Operator(operator),
            text,
            variant: Variant::Normal,
        }));
        items.add(Some(OperatorItem { id, element: None }), Some(id));
    }
}
