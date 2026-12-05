//! Drops phantoms that hold nothing. An empty phantom takes no space, so
//! leaving it out changes nothing that a reader sees.

use super::{Action, Context, Reach, Rule, Scope};
use crate::tree::{Features, Kind, NodeId, Texts, Tree};

pub const RULE: Rule = Rule {
    name: "drop-empty-phantoms",
    scope: Scope::All,
    reach: Reach::Node,
    needs: Features::PHANTOM,
    changes,
    visit,
};

fn changes(tree: &Tree, id: NodeId, kind: Kind, _: Texts) -> bool {
    is_empty_phantom(tree, id, kind)
}

fn visit(tree: &Tree, id: NodeId, kind: Kind, _: &mut Context) -> Action {
    if is_empty_phantom(tree, id, kind) {
        Action::Drop
    } else {
        Action::Keep
    }
}

fn is_empty_phantom(tree: &Tree, id: NodeId, kind: Kind) -> bool {
    matches!(kind, Kind::Phantom { .. }) && tree.children(id).all(|child| tree.is_empty(child))
}
