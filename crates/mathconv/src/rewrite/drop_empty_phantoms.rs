//! Drops phantoms that hold nothing: content that writes nothing, such
//! as another phantom of nothing. An empty phantom takes no space, so
//! leaving it out changes nothing that a reader sees.

use super::{Action, Context, Reach, Rule, Scope};
use crate::tree::{Features, Kind, Kinds, NodeId, Texts, Tree};

pub const RULE: Rule = Rule {
    name: "drop-empty-phantoms",
    scope: Scope::All,
    reach: Reach::Node,
    needs: Features::PHANTOM,
    kinds: Kinds::PHANTOM,
    changes,
    visit,
};

fn changes(tree: &Tree, id: NodeId, kind: Kind, texts: Texts) -> bool {
    is_empty_phantom(tree, id, kind, texts)
}

fn visit(tree: &Tree, id: NodeId, kind: Kind, context: &mut Context) -> Action {
    if is_empty_phantom(tree, id, kind, context.texts()) {
        Action::Drop
    } else {
        Action::Keep
    }
}

fn is_empty_phantom(tree: &Tree, id: NodeId, kind: Kind, texts: Texts) -> bool {
    matches!(kind, Kind::Phantom { .. }) && tree.writes_nothing(id, texts)
}
