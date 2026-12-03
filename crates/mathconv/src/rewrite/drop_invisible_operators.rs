//! Drops operator tokens that hold only invisible operators: function
//! application, invisible times, invisible separator and invisible plus.

use crate::tree::{Class, Kind, NodeId, TextRef, Texts, Token, Tree, Variant};

pub fn apply(tree: &Tree, out: &mut Tree, texts: Texts) {
    if let Some(root) = tree.root() {
        copy(tree, root, out, texts, Place::Fixed);
    }
}

/// What may stand where a node is.
#[derive(Clone, Copy)]
enum Place {
    /// A child of a row or an unknown node: a dropped token leaves nothing.
    Row,
    /// A delimiter of a fence: a dropped token leaves an empty delimiter.
    Delimiter,
    /// Any other position: a dropped token leaves an empty row.
    Fixed,
}

fn copy(tree: &Tree, id: NodeId, out: &mut Tree, texts: Texts, place: Place) {
    if let Kind::Token(token) = tree.kind(id)
        && is_invisible(token, texts)
    {
        match place {
            Place::Row => {}
            Place::Delimiter => {
                out.leaf(Kind::Token(Token {
                    text: TextRef::EMPTY,
                    variant: Variant::Normal,
                    ..token
                }));
            }
            Place::Fixed => {
                out.leaf(Kind::Row);
            }
        }
        return;
    }
    let kind = tree.kind(id);
    let copied = out.open_copy(tree, id);
    let last = tree.children(id).count().saturating_sub(1);
    for (n, child) in tree.children(id).enumerate() {
        let place = match kind {
            Kind::Row | Kind::Unknown => Place::Row,
            Kind::Fence { .. } if n == 0 || n == last => Place::Delimiter,
            _ => Place::Fixed,
        };
        copy(tree, child, out, texts, place);
    }
    out.close(copied);
}

fn is_invisible(token: Token, texts: Texts) -> bool {
    let text = texts.get(token.text);
    matches!(token.class, Class::Operator(_))
        && !text.is_empty()
        && text.chars().all(|c| matches!(c, '\u{2061}'..='\u{2064}'))
}
