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
mod flatten_rows;
mod pair_fences;
mod recognise_function_names;
mod unwrap_single_line_tables;

pub use pair_fences::Mark;

use crate::ledger::Ledger;
use crate::tables;
use crate::tree::{
    Children, Class, Form, Kind, NodeId, Operator, OperatorProperties, Slot, TextRef, Texts,
};
use crate::tree::{Token, Tree, Variant};
use std::ops::Range;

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
    /// row, or where any node may stand and the node has exactly one
    /// child, or is a row that has exactly one once its children are
    /// walked; elsewhere the node is kept. Operators among the children
    /// take the forms their new positions in the row give them.
    Unwrap,
    /// Replace the node and the siblings after it that come before node
    /// `until` by one node of this kind. Only the siblings in
    /// [`Neighbours::after`] can be joined.
    Join { kind: Kind, until: NodeId },
    /// Make the node the opening delimiter of a new node of kind `node`,
    /// whose content is a row of the siblings between this node and its
    /// later sibling `close`, and whose closing delimiter is `close`.
    /// The siblings between are walked as usual, so rules inside them
    /// apply. Allowed where the node is an item of a row; elsewhere the
    /// node is kept. `close` must be a later sibling.
    Enclose { node: Kind, close: NodeId },
}

/// The siblings of the visited node in its row. Both are empty where the
/// node does not stand in a row.
#[derive(Clone, Debug, Default)]
pub struct Neighbours {
    /// The sibling directly before the node.
    pub before: Option<NodeId>,
    /// The nodes after the node: the indices from the next sibling to the
    /// end of the row.
    pub after: Range<NodeId>,
}

/// What a rule sees besides the tree.
pub struct Context<'a> {
    pub input: &'a str,
    /// Text that differs from the input. A rule that makes new text
    /// appends it here.
    pub scratch: &'a mut String,
    /// Where the walker marks the characters a rule removes. A rule that
    /// changes the text of a node it keeps marks the removed characters
    /// itself.
    pub ledger: &'a mut Ledger,
    /// A mark for each node of the tree being walked, which a rule may
    /// use to pass what it found in one node to the nodes after it. It
    /// is empty when a rule starts.
    pub marks: &'a mut Vec<Mark>,
    /// Where the visited node stands.
    pub neighbours: Neighbours,
    /// What may stand at the position of the visited node.
    pub slot: Slot,
}

impl Context<'_> {
    pub fn texts(&self) -> Texts<'_> {
        Texts {
            input: self.input,
            scratch: self.scratch,
        }
    }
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
    flatten_rows::RULE,
    recognise_function_names::RULE,
    drop_invisible_operators::RULE,
    pair_fences::RULE,
];

/// Applies every rule to `tree`, using `spare` as the second tree.
pub fn rewrite(
    tree: &mut Tree,
    spare: &mut Tree,
    marks: &mut Vec<Mark>,
    input: &str,
    scratch: &mut String,
    ledger: &mut Ledger,
) {
    spare.reserve_like(tree);
    tree.reserve_like(spare);
    let mut context = Context {
        input,
        scratch,
        ledger,
        marks,
        neighbours: Neighbours::default(),
        slot: Slot::Row,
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
            spliced: false,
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
    /// Whether children were unwrapped into the node being copied.
    spliced: bool,
}

/// The siblings of a node that a walk has not reached yet, with each
/// one's position. The walker takes nodes from it one by one; an action
/// that encloses or joins siblings takes the ones it uses.
struct Siblings<'a> {
    items: std::iter::Peekable<std::iter::Enumerate<Children<'a>>>,
    /// The sibling taken before the last one.
    previous: Option<NodeId>,
    /// The sibling taken last.
    current: Option<NodeId>,
    /// The end index of the parent.
    end: NodeId,
}

impl<'a> Siblings<'a> {
    fn of(tree: &'a Tree, parent: NodeId) -> Self {
        Self {
            items: tree.children(parent).enumerate().peekable(),
            previous: None,
            current: None,
            end: tree.end(parent),
        }
    }

    fn peek(&mut self) -> Option<&(usize, NodeId)> {
        self.items.peek()
    }

    fn next(&mut self) -> Option<(usize, NodeId)> {
        let item = self.items.next()?;
        self.previous = self.current;
        self.current = Some(item.1);
        Some(item)
    }

    fn next_if(
        &mut self,
        matches: impl FnOnce(&(usize, NodeId)) -> bool,
    ) -> Option<(usize, NodeId)> {
        let item = *self.items.peek()?;
        if matches(&item) { self.next() } else { None }
    }
}

impl<'a> Walk<'a, '_> {
    /// Walks the root of the tree, which has no siblings.
    fn root(&mut self, id: NodeId) {
        let mut none = Siblings::of(self.from, NodeId::MAX);
        self.node(id, Slot::Row, &mut none);
    }

    /// Walks node `id`, which stands in `slot` before the nodes of
    /// `siblings`.
    fn node(&mut self, id: NodeId, slot: Slot, siblings: &mut Siblings<'a>) {
        let kind = self.from.kind(id);
        self.context.slot = slot;
        self.context.neighbours = if slot == Slot::Item {
            let end = siblings.end;
            Neighbours {
                before: siblings.previous,
                after: siblings.peek().map_or(end, |&(_, next)| next)..end,
            }
        } else {
            Neighbours::default()
        };
        match (self.rule.visit)(self.from, id, self.context) {
            Action::Keep => {
                self.copy(id, kind);
            }
            Action::Replace(replacement) => {
                self.replace_text(id, kind, replacement);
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
                if slot.can_unwrap(single) {
                    self.spliced |= slot == Slot::Item;
                    let mut inner = Siblings::of(self.from, id);
                    while let Some((_, child)) = inner.next() {
                        self.node(child, slot, &mut inner);
                    }
                } else {
                    let copied = self.copy(id, kind);
                    if slot == Slot::Fixed && kind == Kind::Row && self.out.has_one_child(copied) {
                        self.out.unwrap(copied);
                    }
                }
            }
            Action::Join {
                kind: joined,
                until,
            } => {
                self.replace_text(id, kind, joined);
                if slot == Slot::Item {
                    while let Some(&(_, next)) = siblings.peek() {
                        if next >= until {
                            break;
                        }
                        siblings.next();
                        self.remove(next);
                    }
                }
                self.copy(id, joined);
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

    /// Marks the text of node `id` as removed and enters the text of its
    /// replacement, when they differ.
    fn replace_text(&mut self, id: NodeId, kind: Kind, replacement: Kind) {
        if text_of(kind) != text_of(replacement) {
            self.remove(id);
            if let Some(text) = text_of(replacement) {
                let Context {
                    input,
                    scratch,
                    ledger,
                    ..
                } = &mut *self.context;
                let texts = Texts {
                    input,
                    scratch: scratch.as_str(),
                };
                ledger.enter(text, texts);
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
        self.settle_forms(content);
        // The fence is one item of the row that holds it, so the
        // operators around it are settled again.
        self.spliced = true;
        if siblings.next_if(|&(_, next)| next == close).is_some() {
            let close_kind = self.from.kind(close);
            self.copy(close, close_kind);
        } else {
            self.leave(open_kind, Slot::Delimiter);
        }
        self.out.close(enclosing);
    }

    /// Copies node `id` as `kind` and walks its children. Returns the
    /// copy.
    fn copy(&mut self, id: NodeId, kind: Kind) -> NodeId {
        let copied = self.out.open_from(self.from, kind);
        let outer = std::mem::take(&mut self.spliced);
        let mut children = Siblings::of(self.from, id);
        while let Some((index, child)) = children.next() {
            let last = children.peek().is_none();
            self.node(child, kind.slot(index, last), &mut children);
        }
        self.out.close(copied);
        if self.spliced && matches!(kind, Kind::Row | Kind::Unknown) {
            self.settle_forms(copied);
        }
        self.spliced = outer;
        copied
    }

    /// Gives the operators among the items of a row the forms their
    /// positions give them: the only item is infix, the first of several
    /// prefix, the last postfix, any other infix. An operator whose form
    /// the markup states keeps it.
    fn settle_forms(&mut self, row: NodeId) {
        let end = self.out.end(row);
        let mut count = 0_usize;
        let mut id = row.saturating_add(1);
        while id < end {
            count += 1;
            id = self.out.end(id).max(id.saturating_add(1));
        }
        let mut index = 0_usize;
        let mut id = row.saturating_add(1);
        while id < end {
            if let Kind::Token(token) = self.out.kind(id)
                && let Class::Operator(operator) = token.class
                && !operator.form_fixed
            {
                let form = Form::at(index, count);
                if form != operator.form {
                    let text = self.context.texts().get(token.text);
                    let operator = tables::operator_in_form(operator, text, form);
                    self.out.replace(
                        id,
                        Kind::Token(Token {
                            class: Class::Operator(operator),
                            ..token
                        }),
                    );
                }
            }
            index += 1;
            id = self.out.end(id).max(id.saturating_add(1));
        }
    }

    /// Marks the characters of node `id` and of the nodes inside it as
    /// removed by the rule.
    fn remove(&mut self, id: NodeId) {
        let Context {
            input,
            scratch,
            ledger,
            ..
        } = &mut *self.context;
        let texts = Texts {
            input,
            scratch: scratch.as_str(),
        };
        for node in self.from.subtree(id) {
            if let Some(text) = text_of(self.from.kind(node)) {
                ledger.removed(self.rule.name, text, texts);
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
            Slot::Fixed | Slot::Row => {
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
        let mut scratch = String::new();
        let mut context = Context {
            input: INPUT,
            scratch: &mut scratch,
            ledger: &mut ledger,
            marks: &mut marks,
            neighbours: Neighbours::default(),
            slot: Slot::Row,
        };
        let mut walk = Walk {
            rule,
            from: tree,
            out: &mut out,
            context: &mut context,
            spliced: false,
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
    fn joining_replaces_the_following_siblings() {
        // Visits the first token of the row below: joins the next two
        // siblings into it, reading them from the siblings of the node.
        let rule = Rule {
            name: "join",
            applies: |_, _| true,
            visit: |tree, id, context| {
                let after = context.neighbours.after.clone();
                assert_eq!(context.neighbours.before.is_some(), id > 1);
                if id == 1 && named(tree, id, "x") && after.len() == 2 {
                    Action::Join {
                        kind: token(TextRef::input(0, 3)),
                        until: after.end,
                    }
                } else {
                    Action::Keep
                }
            },
        };
        let mut tree = Tree::default();
        let row = tree.open(Kind::Row);
        tree.leaf(token(TextRef::input(0, 1)));
        tree.leaf(token(TextRef::input(1, 2)));
        tree.leaf(token(TextRef::input(2, 3)));
        tree.close(row);
        let out = run(&rule, &tree);
        assert_eq!(shape_of(&out), "row(xyz )");
    }

    #[test]
    fn unwrapping_settles_the_forms_of_operators() {
        let operator = |form| {
            Kind::Token(Token {
                class: Class::Operator(tables::dictionary_operator("x", form)),
                text: TextRef::input(0, 1),
                variant: Variant::Normal,
            })
        };
        let rule = Rule {
            name: "unwrap",
            applies: |_, _| true,
            visit: |tree, id, _| match tree.kind(id) {
                Kind::Row if id != 0 => Action::Unwrap,
                _ => Action::Keep,
            },
        };
        let mut tree = Tree::default();
        let row = tree.open(Kind::Row);
        tree.leaf(token(TextRef::input(1, 2)));
        let inner = tree.open(Kind::Row);
        tree.leaf(operator(Form::Prefix));
        tree.leaf(token(TextRef::input(1, 2)));
        tree.close(inner);
        tree.close(row);
        let out = run(&rule, &tree);
        let Kind::Token(Token {
            class: Class::Operator(operator),
            ..
        }) = out.kind(2)
        else {
            panic!("an operator");
        };
        assert_eq!(operator.form, Form::Infix);
    }

    #[test]
    fn rule_names_are_distinct() {
        for (i, a) in RULES.iter().enumerate() {
            assert!(RULES.iter().skip(i + 1).all(|b| b.name != a.name));
        }
    }
}
