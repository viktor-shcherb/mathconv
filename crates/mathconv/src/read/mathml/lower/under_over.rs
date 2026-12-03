//! Items set below and above a base: `munder`, `mover` and
//! `munderover`.

use super::{At, Lowering};
use crate::read::mathml::names::{Attr, Name};
use crate::tree::{Class, Kind, NodeId, OperatorProperties, UnderOver};

impl Lowering<'_> {
    /// Lowers the element as an `UnderOver` node. `munder` lacks the item
    /// above and `mover` the item below; each is an empty row.
    pub(super) fn under_over(&mut self, at: At) {
        // The flags need the lowered items, so the node starts with none.
        let flags = Kind::UnderOver(UnderOver {
            accent_below: false,
            accent_above: false,
            movable_limits: false,
        });
        let node = match at.element.name {
            Name::Munder => self.operands_with_empty(at, flags, 3, 2),
            Name::Mover => self.operands_with_empty(at, flags, 3, 1),
            _ => self.operands(at, flags, 3),
        };
        // Space set below or above a base only widens it: it is no item.
        let scripts: [Option<NodeId>; 2] = {
            let mut items = self.tree.children(node).skip(1);
            [items.next(), items.next()]
        };
        for item in scripts.into_iter().flatten() {
            if matches!(self.tree.kind(item), Kind::Space { .. }) {
                self.tree.replace(item, Kind::Row);
            }
        }
        let kind = self.under_over_flags(at, node);
        self.tree.replace(node, kind);
    }

    /// The flags of an `UnderOver` node whose children are lowered. An
    /// item is an accent when the `accent` attribute of `mover` or
    /// `munderover` (`accentunder` of `munder` or `munderover` for the
    /// item below) says so, and otherwise when it is an operator with the
    /// accent property. The limits of a base move when its operator has
    /// movable limits.
    fn under_over_flags(&self, at: At, node: NodeId) -> Kind {
        let name = at.element.name;
        let mut children = self.tree.children(node);
        let base = children.next();
        let below = children.next();
        let above = children.next();
        let accent = |item: Option<NodeId>, attribute: Attr, applies: bool| {
            let explicit = self
                .document
                .attribute(at.element, attribute, self.texts())
                .map(str::trim)
                .filter(|_| applies);
            match explicit {
                Some("true") => true,
                Some("false") => false,
                _ => self.has_property(item, OperatorProperties::ACCENT),
            }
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
            movable_limits: self.has_property(base, OperatorProperties::MOVABLE_LIMITS),
        })
    }

    /// Whether the operator that node `id` consists of has `property`: a
    /// token, or a row holding only such a node.
    fn has_property(&self, id: Option<NodeId>, property: OperatorProperties) -> bool {
        let mut id = id;
        while let Some(current) = id {
            match self.tree.kind(current) {
                Kind::Token(token) => {
                    return matches!(
                        token.class,
                        Class::Operator(operator) if operator.properties.contains(property)
                    );
                }
                Kind::Row => {
                    let mut items = self.tree.children(current);
                    id = items.next().filter(|_| items.next().is_none());
                }
                _ => return false,
            }
        }
        false
    }
}
