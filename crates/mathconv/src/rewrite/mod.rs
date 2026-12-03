//! Rewriting: ordered rules that normalise the math tree so that writers
//! see one shape for each kind of formula.
//!
//! A rule is a hook that the walker calls for every node, in pre-order:
//! it keeps the node, drops it, replaces its kind, unwraps it so that
//! its children take its place, or makes it the first delimiter of a
//! node that encloses the siblings after it. The walker copies the tree into a second
//! tree as the hook decides; the two trees then swap roles for the next
//! rule. A rule whose pre-scan finds nothing to do is skipped.
//!
//! A rule does one job, may rely on the rules before it, gives the same
//! tree when applied to its own output, and produces a valid tree.

mod drop_invisible_operators;
mod pair_fences;
mod unwrap_single_line_tables;

pub use pair_fences::Mark;

use crate::ledger::Ledger;
use crate::tree::{
    Children, Class, Form, Kind, NodeId, Operator, OperatorProperties, Slot, TextRef, Texts,
};
use crate::tree::{Token, Tree, Variant};

/// What a rule does with one node.
pub enum Action {
    /// Copy the node and walk its children.
    Keep,
    /// Leave the node and everything inside it out. The walker leaves
    /// what its slot requires: nothing in a row, an empty delimiter in a
    /// fence, an empty row elsewhere.
    Drop,
    /// Copy the node as this kind, with its children walked as usual.
    Replace(Kind),
    /// Leave the node out and walk its children in its place. Allowed in a
    /// row, or where the node has exactly one child; elsewhere the node is
    /// kept.
    Unwrap,
    /// Make the node the opening delimiter of a new node of kind `node`,
    /// whose content is a row of the siblings between this node and its
    /// later sibling `close`, and whose closing delimiter is `close`.
    /// The siblings between are walked as usual, so rules inside them
    /// apply. Allowed where the node is an item of a row; elsewhere the
    /// node is kept. `close` must be a later sibling.
    Enclose { node: Kind, close: NodeId },
}

/// What a rule sees besides the tree.
pub struct Context<'a> {
    pub texts: Texts<'a>,
    /// Where the walker marks the characters a rule removes. A rule that
    /// changes the text of a node it keeps marks the removed characters
    /// itself.
    pub ledger: &'a mut Ledger,
    /// A mark for each node of the tree being walked, which a rule may
    /// use to pass what it found in one node to the nodes after it. It
    /// is empty when a rule starts.
    pub marks: &'a mut Vec<Mark>,
}

/// One rewrite rule.
pub struct Rule {
    /// The rule's name, as in its file name and its test tag.
    pub name: &'static str,
    /// Whether the tree holds anything the rule changes. The walk is
    /// skipped when it does not.
    pub applies: fn(&Tree, &Context) -> bool,
    /// What the rule does with node `id`.
    pub visit: fn(&Tree, NodeId, &mut Context) -> Action,
}

/// The rules in the order they run. This list is the only place that
/// states the order.
const RULES: &[Rule] = &[
    unwrap_single_line_tables::RULE,
    drop_invisible_operators::RULE,
    pair_fences::RULE,
];

/// Applies every rule to `tree`, using `spare` as the second tree.
pub fn rewrite(
    tree: &mut Tree,
    spare: &mut Tree,
    marks: &mut Vec<Mark>,
    texts: Texts,
    ledger: &mut Ledger,
) {
    spare.reserve_like(tree);
    tree.reserve_like(spare);
    let mut context = Context {
        texts,
        ledger,
        marks,
    };
    for rule in RULES {
        let Some(root) = tree.root() else {
            return;
        };
        if !(rule.applies)(tree, &context) {
            continue;
        }
        spare.clear();
        context.marks.clear();
        let mut walk = Walk {
            rule,
            from: tree,
            out: spare,
            context: &mut context,
        };
        walk.root(root);
        std::mem::swap(tree, spare);
    }
}

struct Walk<'a, 'b> {
    rule: &'a Rule,
    from: &'a Tree,
    out: &'a mut Tree,
    context: &'a mut Context<'b>,
}

/// The siblings of a node that a walk has not reached yet, with each
/// one's position. The walker takes nodes from it one by one; an action
/// that encloses siblings takes the ones it encloses.
type Siblings<'a> = std::iter::Peekable<std::iter::Enumerate<Children<'a>>>;

impl<'a> Walk<'a, '_> {
    /// Walks the root of the tree, which has no siblings.
    fn root(&mut self, id: NodeId) {
        let mut none = self.from.children(NodeId::MAX).enumerate().peekable();
        self.node(id, Slot::Fixed, &mut none);
    }

    /// Walks node `id`, which stands in `slot` before the nodes of
    /// `siblings`.
    fn node(&mut self, id: NodeId, slot: Slot, siblings: &mut Siblings<'a>) {
        let kind = self.from.kind(id);
        match (self.rule.visit)(self.from, id, self.context) {
            Action::Keep => self.copy(id, kind),
            Action::Replace(replacement) => {
                if text_of(kind) != text_of(replacement) {
                    self.remove(id);
                    if let Some(text) = text_of(replacement) {
                        self.context.ledger.enter(text, self.context.texts);
                    }
                }
                self.copy(id, replacement);
            }
            Action::Drop => {
                self.remove(id);
                self.leave(kind, slot);
            }
            Action::Unwrap => {
                if text_of(kind).is_some() {
                    self.remove(id);
                }
                let mut children = self.from.children(id);
                let single = children.next().is_some() && children.next().is_none();
                if slot == Slot::Item || single {
                    let mut inner = self.from.children(id).enumerate().peekable();
                    while let Some((_, child)) = inner.next() {
                        self.node(child, slot, &mut inner);
                    }
                } else {
                    self.copy(id, kind);
                }
            }
            Action::Enclose { node, close } => {
                if slot == Slot::Item {
                    self.enclose(id, node, close, siblings);
                } else {
                    self.copy(id, kind);
                }
            }
        }
    }

    /// Writes `node` around the siblings from `open` to `close`, which
    /// are the first and last of its delimiters.
    fn enclose(&mut self, open: NodeId, node: Kind, close: NodeId, siblings: &mut Siblings<'a>) {
        let enclosing = self.out.open_from(self.from, node);
        let open_kind = self.from.kind(open);
        self.copy(open, open_kind);
        let content = self.out.open(Kind::Row);
        while let Some(&(_, next)) = siblings.peek() {
            if next == close {
                break;
            }
            siblings.next();
            self.node(next, Slot::Item, siblings);
        }
        self.out.close(content);
        if siblings.next_if(|&(_, next)| next == close).is_some() {
            let close_kind = self.from.kind(close);
            self.copy(close, close_kind);
        } else {
            self.leave(open_kind, Slot::Delimiter);
        }
        self.out.close(enclosing);
    }

    /// Copies node `id` as `kind` and walks its children.
    fn copy(&mut self, id: NodeId, kind: Kind) {
        let copied = self.out.open_from(self.from, kind);
        let mut children = self.from.children(id).enumerate().peekable();
        while let Some((index, child)) = children.next() {
            let slot = kind.slot(index, children.peek().is_none());
            self.node(child, slot, &mut children);
        }
        self.out.close(copied);
    }

    /// Marks the characters of node `id` and of the nodes inside it as
    /// removed by the rule.
    fn remove(&mut self, id: NodeId) {
        for node in self.from.subtree(id) {
            if let Some(text) = text_of(self.from.kind(node)) {
                self.context
                    .ledger
                    .removed(self.rule.name, text, self.context.texts);
            }
        }
    }

    /// Writes what a slot holds once its node is dropped.
    fn leave(&mut self, dropped: Kind, slot: Slot) {
        match slot {
            Slot::Item => {}
            Slot::Delimiter => {
                let class = match dropped {
                    Kind::Token(token) => token.class,
                    _ => Class::Operator(Operator {
                        form: Form::Infix,
                        properties: OperatorProperties::NONE,
                        space_before: 0,
                        space_after: 0,
                        form_fixed: false,
                    }),
                };
                self.out.leaf(Kind::Token(Token {
                    class,
                    text: TextRef::EMPTY,
                    variant: Variant::Normal,
                }));
            }
            Slot::Fixed => {
                self.out.leaf(Kind::Row);
            }
        }
    }
}

/// The text of a token or text node.
fn text_of(kind: Kind) -> Option<TextRef> {
    match kind {
        Kind::Token(Token { text, .. }) | Kind::Text { text, .. } => Some(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(text: TextRef) -> Kind {
        Kind::Token(Token {
            class: Class::Identifier,
            text,
            variant: Variant::Italic,
        })
    }

    /// `<x>` is the token `x` of the input below.
    const INPUT: &str = "xyz";

    fn texts() -> Texts<'static> {
        Texts {
            input: INPUT,
            scratch: "",
        }
    }

    fn named(tree: &Tree, id: NodeId, name: &str) -> bool {
        matches!(tree.kind(id), Kind::Token(t) if texts().get(t.text) == name)
    }

    /// A row of a fence around `y`, delimited by `x` and `z`, a script
    /// with base `y`, and a row holding `y`.
    fn sample() -> Tree {
        let mut tree = Tree::default();
        let row = tree.open(Kind::Row);
        let fence = tree.open(Kind::Fence { stretchy: false });
        tree.leaf(token(TextRef::input(0, 1)));
        tree.leaf(token(TextRef::input(1, 2)));
        tree.leaf(token(TextRef::input(2, 3)));
        tree.close(fence);
        let script = tree.open(Kind::Script {
            right_pairs: 0,
            left_pairs: 0,
        });
        tree.leaf(token(TextRef::input(1, 2)));
        tree.close(script);
        let inner = tree.open(Kind::Row);
        tree.leaf(token(TextRef::input(1, 2)));
        tree.close(inner);
        tree.close(row);
        tree
    }

    fn run(rule: &Rule, tree: &Tree) -> Tree {
        let mut out = Tree::default();
        let mut ledger = Ledger::default();
        let mut marks = Vec::new();
        let mut context = Context {
            texts: texts(),
            ledger: &mut ledger,
            marks: &mut marks,
        };
        let mut walk = Walk {
            rule,
            from: tree,
            out: &mut out,
            context: &mut context,
        };
        walk.root(0);
        out
    }

    fn shape(tree: &Tree, id: NodeId, out: &mut String) {
        match tree.kind(id) {
            Kind::Token(t) => out.push_str(texts().get(t.text)),
            kind => {
                out.push_str(match kind {
                    Kind::Row => "row(",
                    Kind::Fence { .. } => "fence(",
                    Kind::Script { .. } => "script(",
                    _ => "other(",
                });
                for child in tree.children(id) {
                    shape(tree, child, out);
                    out.push(' ');
                }
                out.push(')');
            }
        }
    }

    fn shape_of(tree: &Tree) -> String {
        let mut out = String::new();
        shape(tree, 0, &mut out);
        out
    }

    #[test]
    fn a_dropped_node_leaves_what_its_slot_requires() {
        let rule = Rule {
            name: "drop-y",
            applies: |_, _| true,
            visit: |tree, id, _| {
                if named(tree, id, "y") || named(tree, id, "x") {
                    Action::Drop
                } else {
                    Action::Keep
                }
            },
        };
        let out = run(&rule, &sample());
        assert_eq!(
            shape_of(&out),
            "row(fence( row() z ) script(row() ) row() )"
        );
    }

    #[test]
    fn unwrapping_splices_children_into_a_row_only() {
        let rule = Rule {
            name: "unwrap",
            applies: |_, _| true,
            visit: |tree, id, _| match tree.kind(id) {
                Kind::Row if id != 0 => Action::Unwrap,
                Kind::Script { .. } => Action::Replace(Kind::Row),
                _ => Action::Keep,
            },
        };
        let out = run(&rule, &sample());
        assert_eq!(shape_of(&out), "row(fence(x y z ) row(y ) y )");
    }

    /// A row of the tokens `x`, `y`, `z`, `y`.
    fn run_of_tokens() -> Tree {
        let mut tree = Tree::default();
        let row = tree.open(Kind::Row);
        for (start, end) in [(0, 1), (1, 2), (2, 3), (1, 2)] {
            tree.leaf(token(TextRef::input(start, end)));
        }
        tree.close(row);
        tree
    }

    /// Encloses the siblings after each `x` up to the `z`.
    fn enclosing() -> Rule {
        Rule {
            name: "enclose",
            applies: |_, _| true,
            visit: |tree, id, _| {
                if named(tree, id, "x") {
                    Action::Enclose {
                        node: Kind::Fence { stretchy: true },
                        close: tree.ids().find(|&i| named(tree, i, "z")).unwrap_or(0),
                    }
                } else {
                    Action::Keep
                }
            },
        }
    }

    #[test]
    fn enclosing_makes_a_fence_of_the_siblings_between() {
        let out = run(&enclosing(), &run_of_tokens());
        assert_eq!(shape_of(&out), "row(fence(x row(y ) z ) y )");
    }

    #[test]
    fn enclosing_where_the_closing_node_is_missing_ends_with_an_empty_delimiter() {
        let rule = Rule {
            name: "enclose",
            applies: |_, _| true,
            visit: |tree, id, _| {
                if named(tree, id, "x") {
                    Action::Enclose {
                        node: Kind::Fence { stretchy: true },
                        close: NodeId::MAX,
                    }
                } else {
                    Action::Keep
                }
            },
        };
        let out = run(&rule, &run_of_tokens());
        assert_eq!(shape_of(&out), "row(fence(x row(y z y )  ) )");
    }

    #[test]
    fn rule_names_are_distinct() {
        for (i, a) in RULES.iter().enumerate() {
            assert!(RULES.iter().skip(i + 1).all(|b| b.name != a.name));
        }
    }
}
