//! Items set below and above a base: `munder`, `mover` and
//! `munderover`.

use super::{At, Lowering};
use crate::read::mathml::names::{Attr, Name};
use crate::tables;
use crate::tree::{
    Class, Form, Kind, NodeId, OperatorProperties, TextRef, Token, Tree, UnderOver, Variant,
};

impl Lowering<'_> {
    /// Lowers the element as an `UnderOver` node. `munder` lacks the item
    /// above and `mover` the item below; each is an empty row.
    pub(super) fn under_over(&mut self, at: At) {
        // The flags need the lowered items, so the node starts with none.
        let flags = Kind::UnderOver(UnderOver {
            accent_below: false,
            accent_above: false,
        });
        let node = match at.element.name {
            Name::Munder => self.operands_with_empty(at, flags, 3, 2),
            Name::Mover => self.operands_with_empty(at, flags, 3, 1),
            _ => self.operands(at, flags, 3),
        };
        self.drop_base_spaces(node);
        // Space set below or above a base only widens it: it is no item.
        let scripts: [Option<NodeId>; 2] = {
            let mut items = self.tree.children(node).skip(1);
            [items.next(), items.next()]
        };
        for item in scripts.into_iter().flatten() {
            match self.tree.kind(item) {
                Kind::Space { .. } => self.tree.replace(item, Kind::Row),
                Kind::Text { text, .. }
                | Kind::Token(Token {
                    class: Class::Identifier,
                    text,
                    ..
                }) => self.mark_as_operator(item, text),
                _ => {}
            }
        }
        let kind = self.under_over_flags(at, node);
        self.tree.replace(node, kind);
    }

    /// Space at either end of a base that is a row of one operator only
    /// widens it, so it is left out: a labelled arrow is still the arrow
    /// when it is padded. Space around other content, as in
    /// `\widehat{r\,}`, widens the mark over it and stays.
    fn drop_base_spaces(&mut self, node: NodeId) {
        let Some(base) = self.tree.children(node).next() else {
            return;
        };
        if self.tree.kind(base) != Kind::Row {
            return;
        }
        let is_space = |tree: &Tree, id| matches!(tree.kind(id), Kind::Space { .. });
        let first = self
            .tree
            .children(base)
            .find(|&id| !is_space(self.tree, id));
        let last = self
            .tree
            .children(base)
            .filter(|&id| !is_space(self.tree, id))
            .last();
        let (Some(first), Some(last)) = (first, last) else {
            return;
        };
        let operator = matches!(
            self.tree.kind(first),
            Kind::Token(Token {
                class: Class::Operator(_),
                ..
            })
        );
        if first != last || !operator {
            return;
        }
        let mut id = base.saturating_add(1);
        let end = self.tree.end(base);
        while id < end {
            if is_space(self.tree, id) && (id < first || id > last) {
                self.tree.replace(id, Kind::Row);
            }
            id = self.tree.end(id).max(id.saturating_add(1));
        }
    }

    /// Makes item `id`, a text or an identifier, the operator that its
    /// one character spells when the operator dictionary lists that
    /// character as an accent: a mark that draws an accent is one in
    /// whatever token element the markup holds it.
    fn mark_as_operator(&mut self, id: NodeId, text: TextRef) {
        let mut characters = self.texts().get(text).chars();
        let (Some(_), None) = (characters.next(), characters.next()) else {
            return;
        };
        let operator = tables::dictionary_operator(self.texts().get(text), Form::Postfix);
        if operator.properties.contains(OperatorProperties::ACCENT) {
            self.tree.replace(
                id,
                Kind::Token(Token {
                    class: Class::Operator(operator),
                    text,
                    variant: Variant::Normal,
                }),
            );
        }
    }

    /// The flags of an `UnderOver` node whose children are lowered. An
    /// item is an accent when the `accent` attribute of `mover` or
    /// `munderover` (`accentunder` of `munder` or `munderover` for the
    /// item below) is `true`, and otherwise when it is an operator with
    /// the accent property. The value `false` does not take the property
    /// away: it only tells a browser where to put the item.
    fn under_over_flags(&self, at: At, node: NodeId) -> Kind {
        let name = at.element.name;
        let mut children = self.tree.children(node);
        children.next();
        let below = children.next();
        let above = children.next();
        let accent = |item: Option<NodeId>, attribute: Attr, applies: bool| {
            let explicit = self
                .document
                .attribute(at.element, attribute, self.texts())
                .map(str::trim)
                .filter(|_| applies);
            explicit == Some("true") || self.has_property(item, OperatorProperties::ACCENT)
        };
        Kind::UnderOver(UnderOver {
            accent_below: accent(
                below,
                Attr::AccentUnder,
                matches!(name, Name::Munder | Name::Munderover),
            ),
            accent_above: accent(
                above,
                Attr::Accent,
                matches!(name, Name::Mover | Name::Munderover),
            ),
        })
    }

    /// Whether node `id` is an operator with `property`.
    fn has_property(&self, id: Option<NodeId>, property: OperatorProperties) -> bool {
        id.is_some_and(|item| match self.tree.kind(item) {
            Kind::Token(token) => matches!(
                token.class,
                Class::Operator(operator) if operator.properties.contains(property)
            ),
            _ => false,
        })
    }
}
