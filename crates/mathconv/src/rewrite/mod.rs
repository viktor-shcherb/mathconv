//! Rewriting: ordered rules that normalise the math tree so that writers
//! see one shape for each kind of formula.
//!
//! A rule is a hook that the walker calls for nodes in pre-order: it
//! keeps the node, drops it, replaces its kind, unwraps it so that its
//! children take its place, or makes it the first delimiter of a node
//! that encloses the siblings after it. The walker copies the tree into
//! a second tree as the hooks decide, offering each node to the rules of
//! a pass in their order, and the two trees then swap roles.
//!
//! Consecutive rules that look at the visited node alone share a pass; a
//! rule that reads the other items of a row runs in a pass of its own, so
//! that the items it reads are those the rules before it left.
//! One scan before the passes lists the nodes that rules may change,
//! directly or through a child, with those rules, and a pass runs only
//! when one of its rules is listed; after a pass, the scan asks the rules
//! after it again. A tree that no rule changes is not copied. The walk copies a
//! node with everything inside it as it stands when nothing inside it is
//! listed, its parent is not, and no rule has marked it. The scan asks
//! only the rules whose needed features the tree has, so a tree without
//! any is not scanned.
//!
//! A rule does one job, may rely on the rules before it, gives the same
//! tree when applied to its own output, and produces a valid tree. Its
//! [`Scope`] says which conversions it belongs to: most normalise the
//! math tree whatever the formats, some clean up what the producers of one
//! source format write, and some give the shape that the writers of
//! particular target formats expect.

mod drop_empty_phantoms;
mod drop_invisible_operators;
mod flatten_rows;
mod pair_fences;
mod recognise_function_names;
mod unwrap_single_line_tables;

pub use pair_fences::Mark;

use crate::ledger::Ledger;
use crate::tree::{
    Children, Class, Features, Form, Kind, Kinds, MAX_TREE_DEPTH, NodeId, Operator,
    OperatorProperties, Slot, Stated, TextRef, Texts,
};
use crate::tree::{Token, Tree, Variant};
use std::ops::Range;

/// What a rule does with one node.
pub enum Action {
    /// Copy the node and walk its children, unless a later rule of the
    /// pass acts on it.
    Keep,
    /// Leave the node and everything inside it out. The walker leaves
    /// what its slot requires: nothing in a row, an empty delimiter in a
    /// fence, an empty row elsewhere.
    Drop,
    /// Copy the node as this kind, with its children walked as usual.
    /// The later rules of the pass see the new kind.
    Replace(Kind),
    /// Leave the node out and walk its children in its place. Allowed in a
    /// row, or where any node may stand and the node has exactly one
    /// child, or is a row that has exactly one once its children are
    /// walked; elsewhere the node is kept. A node whose one child is a
    /// row leaves the row's items in a row, and the row where a row is
    /// needed. Operators among the children take the forms their new
    /// positions in the row give them.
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
    /// Make the node the opening delimiter of a new node of kind `node`
    /// with an empty closing delimiter, whose content is the siblings
    /// between this node and its later sibling `until`, which stays
    /// outside. A `until` beyond the last sibling ends the content with
    /// the row. Allowed where the node is an item of a row.
    EncloseOpening { node: Kind, until: NodeId },
    /// Make the node the content of a new node of kind `node` with an
    /// empty opening delimiter and the later sibling `close`, which must
    /// follow the node directly, as its closing delimiter. Allowed where
    /// the node is an item of a row.
    EncloseClosing { node: Kind, close: NodeId },
}

/// Where the delimiters of a node made by [`Action::Enclose`] and its
/// kin come from.
#[derive(Clone, Copy)]
enum Delimiters {
    /// The visited node and the later sibling `close`.
    Both(NodeId),
    /// The visited node, with the content ending before sibling `until`.
    Opening(NodeId),
    /// The sibling `close`, with the visited node as the content.
    Closing(NodeId),
}

/// The siblings of the visited node in its row. Both are empty where the
/// node does not stand in a row, and for rules that do not read their
/// neighbours.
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
    /// is empty when a pass starts.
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

/// What a rule looks at besides the visited node.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// The node alone: the rule keeps, drops, replaces or unwraps it.
    Node,
    /// Also the other items of a row: the siblings of the node, given as
    /// [`Context::neighbours`], or the items of a row the rule visits.
    /// The rule may join or enclose siblings.
    Row,
}

/// The conversions a rule belongs to, by the names of their formats.
#[derive(Clone, Copy)]
pub enum Scope {
    /// Every conversion: a normalisation that holds for any source and
    /// any target.
    All,
    /// Conversions from one of the source formats, whose producers' output
    /// the rule cleans up, or to one of the target formats, whose writers
    /// expect the shape the rule gives.
    Formats {
        sources: &'static [&'static str],
        targets: &'static [&'static str],
    },
}

impl Scope {
    fn holds(self, source: &str, target: &str) -> bool {
        match self {
            Scope::All => true,
            Scope::Formats { sources, targets } => {
                sources.contains(&source) || targets.contains(&target)
            }
        }
    }
}

/// One rewrite rule.
pub struct Rule {
    /// The rule's name, as in its file name and its test tag.
    pub name: &'static str,
    pub scope: Scope,
    pub reach: Reach,
    /// The features of which a tree must have at least one for the rule
    /// to change it.
    pub needs: Features,
    /// The kinds of node for which [`Rule::changes`] may answer yes.
    pub kinds: Kinds,
    /// Whether the rule may change node `id` of kind `kind` or one of its
    /// children. It may answer yes when the rule then changes nothing,
    /// never no when it changes something, except for a node that the
    /// rule changes by a mark it left on it.
    pub changes: fn(&Tree, NodeId, Kind, Texts) -> bool,
    /// What the rule does with node `id`, whose kind the earlier rules of
    /// the pass may have replaced by `kind`.
    pub visit: fn(&Tree, NodeId, Kind, &mut Context) -> Action,
}

/// The rules in the order they run. This list is the only place that
/// states the order.
const RULES: &[Rule] = &[
    unwrap_single_line_tables::RULE,
    drop_empty_phantoms::RULE,
    flatten_rows::RULE,
    recognise_function_names::RULE,
    drop_invisible_operators::RULE,
    pair_fences::RULE,
];

/// The rules that may change a node of each kind, one bit per rule of
/// [`RULES`], by the number of the kind.
const RULES_BY_KIND: [u32; Kinds::COUNT] = {
    const fn rules_of(rules: &[Rule], index: usize) -> u32 {
        match rules {
            [rule, rest @ ..] => {
                let own = if rule.kinds.has_index(index) { 1 } else { 0 };
                own | rules_of(rest, index) << 1
            }
            [] => 0,
        }
    }
    const fn fill(slots: &mut [u32], index: usize) {
        if let [slot, rest @ ..] = slots {
            *slot = rules_of(RULES, index);
            fill(rest, index + 1);
        }
    }
    let mut by_kind = [0; Kinds::COUNT];
    fill(&mut by_kind, 0);
    by_kind
};

/// The rules that belong to conversions from `source` to `target`, one
/// bit per rule of [`RULES`].
pub fn rules_for(source: &str, target: &str) -> u32 {
    RULES
        .iter()
        .enumerate()
        .filter(|(_, rule)| rule.scope.holds(source, target))
        .fold(0, |bits, (bit, _)| bits | 1 << bit)
}

/// What rewriting keeps between conversions, so that a reused workspace
/// stops allocating.
#[derive(Debug, Default)]
pub struct Buffers {
    /// The marks of the pass being walked; see [`Context::marks`].
    marks: Vec<Mark>,
    /// The nodes that a rule may change, with their children, in order.
    changing: Vec<Changing>,
    /// What builds with debug assertions walk every node with.
    #[cfg(debug_assertions)]
    check: Check,
}

impl Buffers {
    pub fn clear(&mut self) {
        self.marks.clear();
        self.changing.clear();
    }
}

/// The buffers of the walk of every node that builds with debug
/// assertions compare each pass with, kept so that a reused workspace
/// stops allocating in those builds too.
#[cfg(debug_assertions)]
#[derive(Debug, Default)]
struct Check {
    tree: Tree,
    everything: Vec<Changing>,
    scratch: String,
    ledger: Ledger,
    marks: Vec<Mark>,
}

/// A node that rules may change, directly or through a child.
#[derive(Clone, Copy, Debug)]
struct Changing {
    id: NodeId,
    /// The rules that may change it, one bit per rule of [`RULES`].
    rules: u32,
}

/// Applies the rules among `enabled`, one bit per rule of [`RULES`], to
/// `tree`, using `spare` as the second tree.
pub fn rewrite(
    tree: &mut Tree,
    spare: &mut Tree,
    buffers: &mut Buffers,
    input: &str,
    scratch: &mut String,
    ledger: &mut Ledger,
    enabled: u32,
) {
    let Buffers {
        marks,
        changing,
        #[cfg(debug_assertions)]
        check,
    } = buffers;
    let Some(root) = tree.root() else {
        return;
    };
    let texts = Texts {
        input,
        scratch: scratch.as_str(),
    };
    // The rules that may change the tree, one bit per rule.
    let mut pending = scan(tree, 0, enabled, texts, changing);
    let mut start = 0;
    while pending >> start != 0 {
        // A rule that does not belong to the conversion runs in no pass.
        if enabled & 1 << start == 0 {
            start += 1;
            continue;
        }
        let pass = pass_at(start, enabled);
        let end = start + pass.len();
        let bits = span(start, end);
        if pending & bits != 0 {
            spare.reserve_like(tree);
            tree.reserve_like(spare);
            spare.clear();
            marks.clear();
            #[cfg(debug_assertions)]
            walk_everything(check, tree, pass, input, scratch, ledger);
            let mut context = Context {
                input,
                scratch,
                ledger,
                marks,
                neighbours: Neighbours::default(),
                slot: Slot::Row,
            };
            Walk::new(pass, tree, spare, &mut context, changing, bits).root(root);
            #[cfg(debug_assertions)]
            debug_assert!(
                spare.same_nodes(&check.tree),
                "copying the nodes that no rule changes as they are gives the tree that walking them gives"
            );
            std::mem::swap(tree, spare);
            // The rules after the pass see the tree it left.
            let texts = Texts {
                input,
                scratch: scratch.as_str(),
            };
            pending = scan(tree, end, enabled, texts, changing);
        }
        start = end;
    }
}

/// Walks every node of `tree` with the rules of a pass into
/// `check.tree`, which a walk that copies the nodes no rule changes must
/// give as well.
#[cfg(debug_assertions)]
fn walk_everything(
    check: &mut Check,
    tree: &Tree,
    rules: &[Rule],
    input: &str,
    scratch: &str,
    ledger: &Ledger,
) {
    let Check {
        tree: out,
        everything,
        scratch: copy,
        ledger: ledger_copy,
        marks,
    } = check;
    out.reserve_like(tree);
    out.clear();
    everything.clear();
    everything.extend((0..tree.next_id()).map(|id| Changing {
        id,
        rules: u32::MAX,
    }));
    copy.clear();
    copy.push_str(scratch);
    ledger_copy.clone_from(ledger);
    marks.clear();
    let mut context = Context {
        input,
        scratch: copy,
        ledger: ledger_copy,
        marks,
        neighbours: Neighbours::default(),
        slot: Slot::Row,
    };
    if let Some(root) = tree.root() {
        Walk::new(rules, tree, out, &mut context, everything, u32::MAX).root(root);
    }
}

/// Every node of the tree, as changed by every rule.
#[cfg(test)]
fn everything(tree: &Tree) -> Vec<Changing> {
    (0..tree.next_id())
        .map(|id| Changing {
            id,
            rules: u32::MAX,
        })
        .collect()
}

/// The pass that starts with rule `start`, which is among `enabled`: that
/// rule and the enabled rules right after it that look at single nodes,
/// or a rule that reads rows alone.
fn pass_at(start: usize, enabled: u32) -> &'static [Rule] {
    let rest = RULES.get(start..).unwrap_or(&[]);
    let len = match rest.first() {
        Some(rule) if rule.reach == Reach::Row => 1,
        _ => rest
            .iter()
            .enumerate()
            .position(|(index, rule)| {
                rule.reach == Reach::Row || enabled & 1 << (start + index) == 0
            })
            .unwrap_or(rest.len()),
    };
    rest.get(..len).unwrap_or(&[])
}

/// The bits of the rules from `start` to `end`.
fn span(start: usize, end: usize) -> u32 {
    let below = |rule: usize| {
        u32::try_from(rule)
            .ok()
            .and_then(|rule| 1_u32.checked_shl(rule))
            .map_or(u32::MAX, |bit| bit - 1)
    };
    below(end) & !below(start)
}

/// Collects in `changing`, in order, the nodes of which a rule among
/// `enabled` from rule `start` on says that it may change them or their
/// children, with those rules, and returns the rules listed. A rule whose
/// needs the tree lacks is not asked. Builds with debug assertions, which the tests and the fuzz
/// targets use, ask every enabled rule as well and check that the
/// answers agree.
fn scan(
    tree: &Tree,
    start: usize,
    enabled: u32,
    texts: Texts,
    changing: &mut Vec<Changing>,
) -> u32 {
    changing.clear();
    let features = tree.features();
    let asked = RULES
        .iter()
        .enumerate()
        .filter(|(_, rule)| rule.needs.meets(features))
        .fold(0_u32, |bits, (bit, _)| bits | 1 << bit)
        & enabled
        & !span(0, start);
    let ask = |asked: u32, id: NodeId, kind: Kind| {
        let mut rules = 0;
        let mut left = asked;
        while left != 0 {
            let bit = left.trailing_zeros();
            left &= left - 1;
            if RULES
                .get(bit as usize)
                .is_some_and(|rule| (rule.changes)(tree, id, kind, texts))
            {
                rules |= 1 << bit;
            }
        }
        rules
    };
    let mut listed = 0;
    if asked != 0 {
        for id in 0..tree.next_id() {
            let asked = asked
                & RULES_BY_KIND
                    .get(tree.kind_index(id))
                    .copied()
                    .unwrap_or(!0);
            if asked == 0 {
                continue;
            }
            let rules = ask(asked, id, tree.kind(id));
            if rules != 0 {
                changing.push(Changing { id, rules });
                listed |= rules;
            }
        }
    }
    debug_assert!(
        (0..tree.next_id()).all(|id| {
            let listed = changing
                .binary_search_by_key(&id, |node| node.id)
                .ok()
                .and_then(|index| changing.get(index))
                .map_or(0, |node| node.rules);
            ask(enabled & !span(0, start), id, tree.kind(id)) & !listed == 0
        }),
        "a rule may change a tree that lacks the features it needs"
    );
    listed
}

struct Walk<'a, 'b> {
    /// The rules of the pass, in order.
    rules: &'a [Rule],
    from: &'a Tree,
    out: &'a mut Tree,
    context: &'a mut Context<'b>,
    /// Whether children were unwrapped into the node being copied.
    spliced: bool,
    /// The number of nodes open in the copy: the depth of the next node.
    depth: u32,
    /// The nodes that rules may change, with their children, in order.
    /// The walk copies a node that no rule of the pass may change with
    /// everything inside it as it is.
    changing: &'a [Changing],
    /// The rules of the pass, one bit per rule of [`RULES`].
    bits: u32,
    /// The index in `changing` of the first node at or after the visited
    /// one.
    next_changing: usize,
    /// Whether a rule may change the visited node through its parent.
    covered: bool,
    /// The last node visited, in debug builds, where the walk checks that
    /// it moves forward.
    #[cfg(debug_assertions)]
    last: NodeId,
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

impl<'a, 'b> Walk<'a, 'b> {
    fn new(
        rules: &'a [Rule],
        from: &'a Tree,
        out: &'a mut Tree,
        context: &'a mut Context<'b>,
        changing: &'a [Changing],
        bits: u32,
    ) -> Self {
        Self {
            rules,
            from,
            out,
            context,
            spliced: false,
            depth: 0,
            changing,
            bits,
            next_changing: 0,
            covered: false,
            #[cfg(debug_assertions)]
            last: 0,
        }
    }

    /// The first node at or after node `id` that a rule may change. The
    /// walk visits nodes in pre-order, so `id` never moves back.
    fn first_changing(&mut self, id: NodeId) -> Option<NodeId> {
        #[cfg(debug_assertions)]
        {
            debug_assert!(id >= self.last, "the walk moves forward");
            self.last = id;
        }
        while let Some(next) = self.changing.get(self.next_changing)
            && (next.id < id || next.rules & self.bits == 0)
        {
            self.next_changing += 1;
        }
        self.changing.get(self.next_changing).map(|next| next.id)
    }

    /// Whether no rule changes node `id` or anything inside it: no rule
    /// may change it or a node inside it, its parent's rules leave it,
    /// and no rule has left a mark on it.
    fn is_unchanged(&mut self, id: NodeId) -> bool {
        let end = self.from.end(id).max(id.saturating_add(1));
        !self.covered
            && self.first_changing(id).is_none_or(|next| next >= end)
            && usize::try_from(id)
                .ok()
                .zip(usize::try_from(end).ok())
                .and_then(|(start, end)| {
                    let marks = &self.context.marks;
                    marks.get(start.min(marks.len())..end.min(marks.len()))
                })
                .is_none_or(|marks| marks.iter().all(|&mark| mark == Mark::None))
    }

    /// Walks the root of the tree, which has no siblings.
    fn root(&mut self, id: NodeId) {
        let mut none = Siblings::of(self.from, NodeId::MAX);
        self.node(id, Slot::Row, &mut none);
    }

    /// Walks node `id`, which stands in `slot` before the nodes of
    /// `siblings`, offering it to each rule of the pass in turn.
    fn node(&mut self, id: NodeId, slot: Slot, siblings: &mut Siblings<'a>) {
        if self.is_unchanged(id) {
            self.out.copy_subtree(self.from, id);
            return;
        }
        let mut kind = self.from.kind(id);
        self.context.slot = slot;
        for rule in self.rules {
            if rule.reach == Reach::Row {
                self.context.neighbours = if slot == Slot::Item {
                    let end = siblings.end;
                    Neighbours {
                        before: siblings.previous,
                        after: siblings.peek().map_or(end, |&(_, next)| next)..end,
                    }
                } else {
                    Neighbours::default()
                };
            }
            let action = (rule.visit)(self.from, id, kind, self.context);
            match action {
                Action::Keep => {}
                Action::Replace(replacement) => {
                    self.replace_text(rule, kind, replacement);
                    kind = replacement;
                }
                Action::Drop => {
                    self.remove(rule, id, kind);
                    self.leave(kind, slot);
                    // The items after the node have new places.
                    self.spliced |= slot == Slot::Item;
                    return;
                }
                Action::Unwrap => {
                    self.unwrap(rule, id, kind, slot);
                    return;
                }
                Action::Join {
                    kind: joined,
                    until,
                } => {
                    self.replace_text(rule, kind, joined);
                    kind = joined;
                    if slot == Slot::Item {
                        while let Some(&(_, next)) = siblings.peek() {
                            if next >= until {
                                break;
                            }
                            siblings.next();
                            self.remove(rule, next, self.from.kind(next));
                        }
                    }
                }
                Action::Enclose { node, close } => {
                    if self.enclosed(id, kind, node, Delimiters::Both(close), slot, siblings) {
                        return;
                    }
                }
                Action::EncloseOpening { node, until } => {
                    if self.enclosed(id, kind, node, Delimiters::Opening(until), slot, siblings) {
                        return;
                    }
                }
                Action::EncloseClosing { node, close } => {
                    if self.enclosed(id, kind, node, Delimiters::Closing(close), slot, siblings) {
                        return;
                    }
                }
            }
        }
        self.copy(id, kind);
    }

    /// Leaves node `id` of kind `kind` out and walks its children in its
    /// place, as [`Action::Unwrap`] describes.
    fn unwrap(&mut self, rule: &Rule, id: NodeId, kind: Kind, slot: Slot) {
        if text_of(kind).is_some() {
            self.remove(rule, id, kind);
        }
        let outer = std::mem::replace(&mut self.covered, true);
        let mut children = self.from.children(id);
        let only = children.next().filter(|_| children.next().is_none());
        let row = only.filter(|&child| self.from.is_row(child));
        if let Some(row) = row
            && slot == Slot::Row
        {
            let mut none = Siblings::of(self.from, NodeId::MAX);
            self.node(row, slot, &mut none);
        } else if slot.can_unwrap(only.is_some()) {
            self.spliced |= slot == Slot::Item;
            let parent = row.filter(|_| slot == Slot::Item).unwrap_or(id);
            let mut inner = Siblings::of(self.from, parent);
            while let Some((_, child)) = inner.next() {
                self.node(child, slot, &mut inner);
            }
        } else {
            let copied = self.copy(id, kind);
            if slot == Slot::Fixed && kind == Kind::Row && self.out.has_one_child(copied) {
                self.out.unwrap(copied);
            }
        }
        self.covered = outer;
    }

    /// Marks the text of `kind` as removed by `rule` and enters the text of
    /// its replacement, when they differ.
    fn replace_text(&mut self, rule: &Rule, kind: Kind, replacement: Kind) {
        if text_of(kind) == text_of(replacement) {
            return;
        }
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
        if let Some(text) = text_of(kind) {
            ledger.removed(rule.name, text, texts);
        }
        if let Some(text) = text_of(replacement) {
            ledger.enter(text, texts);
        }
    }

    /// Writes the enclosing node of an [`Action::Enclose`] or one of its
    /// kin, and returns whether it did. The new node and its content row
    /// go two levels deeper, three with a script on the closing
    /// delimiter; where that passes the tree's depth limit, or the node
    /// is no item of a row, the siblings stay as they are.
    fn enclosed(
        &mut self,
        id: NodeId,
        kind: Kind,
        node: Kind,
        delimiters: Delimiters,
        slot: Slot,
        siblings: &mut Siblings<'a>,
    ) -> bool {
        let levels = match delimiters {
            Delimiters::Both(end) | Delimiters::Closing(end) if self.is_script(end) => 3,
            _ => 2,
        };
        let fits = slot == Slot::Item && self.depth + levels < MAX_TREE_DEPTH;
        if fits {
            self.enclose(id, kind, node, delimiters, siblings);
        }
        fits
    }

    /// Writes `node` around the siblings from node `id`, of kind `kind`,
    /// with the delimiters that `delimiters` gives it.
    fn enclose(
        &mut self,
        id: NodeId,
        kind: Kind,
        node: Kind,
        delimiters: Delimiters,
        siblings: &mut Siblings<'a>,
    ) {
        let (end, opened, closed) = match delimiters {
            Delimiters::Both(close) => (close, true, true),
            Delimiters::Opening(until) => (until, true, false),
            Delimiters::Closing(close) => (close, false, true),
        };
        // A closing delimiter that is the base of a script ends the new
        // node, and the script, with its other children, is applied to
        // the new node as a whole.
        let scripted = (closed && self.is_script(end)).then(|| self.from.kind(end));
        let script = scripted.map(|kind| {
            self.depth += 1;
            self.out.open_from(self.from, kind, self.context.texts())
        });
        let enclosing = self.out.open_from(self.from, node, self.context.texts());
        self.depth += 1;
        if opened {
            self.copy(id, kind);
        } else {
            let delimiter = self.delimiter_of(end);
            self.leave(self.from.kind(delimiter), Slot::Delimiter);
        }
        let content = self.out.open(Kind::Row);
        self.depth += 1;
        if !opened {
            self.copy(id, kind);
        }
        while let Some(&(_, next)) = siblings.peek() {
            if next == end {
                break;
            }
            siblings.next();
            self.node(next, Slot::Item, siblings);
        }
        self.depth -= 1;
        self.out.close(content);
        self.out.settle_forms(content, self.context.texts());
        // The fence is one item of the row that holds it, so the
        // operators around it are settled again.
        self.spliced = true;
        if closed && siblings.next_if(|&(_, next)| next == end).is_some() {
            let delimiter = self.delimiter_of(end);
            let close_kind = self.from.kind(delimiter);
            self.copy(delimiter, close_kind);
        } else {
            self.leave(kind, Slot::Delimiter);
        }
        self.depth -= 1;
        self.out.close(enclosing);
        if let (Some(script), Some(kind)) = (script, scripted) {
            let outer = std::mem::replace(&mut self.covered, true);
            let mut children = Siblings::of(self.from, end);
            children.next();
            while let Some((index, child)) = children.next() {
                let last = children.peek().is_none();
                self.node(child, kind.slot(index, last), &mut children);
            }
            self.covered = outer;
            self.depth -= 1;
            self.out.close(script);
        }
    }

    /// The closing delimiter that node `id` is: the node itself, or the
    /// base of the script that it is.
    fn delimiter_of(&self, id: NodeId) -> NodeId {
        if self.is_script(id) {
            self.from.children(id).next().unwrap_or(id)
        } else {
            id
        }
    }

    /// Whether node `id` of the tree being walked is a script.
    fn is_script(&self, id: NodeId) -> bool {
        id < self.from.next_id() && matches!(self.from.kind(id), Kind::Script { .. })
    }

    /// Copies node `id` as `kind` and walks its children. Returns the
    /// copy.
    fn copy(&mut self, id: NodeId, kind: Kind) -> NodeId {
        let copied = self.out.open_from(self.from, kind, self.context.texts());
        let outer = std::mem::take(&mut self.spliced);
        let changes = self.first_changing(id) == Some(id);
        let covered = std::mem::replace(&mut self.covered, changes);
        let mut children = Siblings::of(self.from, id);
        self.depth += 1;
        while let Some((index, child)) = children.next() {
            let last = children.peek().is_none();
            self.node(child, kind.slot(index, last), &mut children);
        }
        self.depth -= 1;
        self.covered = covered;
        self.out.close(copied);
        if self.spliced && matches!(kind, Kind::Row | Kind::Unknown) {
            self.out.settle_forms(copied, self.context.texts());
        }
        self.spliced = outer;
        copied
    }

    /// Marks the characters of node `id`, now of kind `kind`, and of the
    /// nodes inside it as removed by `rule`.
    fn remove(&mut self, rule: &Rule, id: NodeId, kind: Kind) {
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
        if let Some(text) = text_of(kind) {
            ledger.removed(rule.name, text, texts);
        }
        for node in self.from.subtree(id).skip(1) {
            if let Some(text) = text_of(self.from.kind(node)) {
                ledger.removed(rule.name, text, texts);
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
                        stated: Stated::NONE,
                        size: 0,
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
    use crate::tables;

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
        Walk::new(
            std::slice::from_ref(rule),
            tree,
            &mut out,
            &mut context,
            &everything(tree),
            u32::MAX,
        )
        .root(0);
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
            scope: Scope::All,
            reach: Reach::Node,
            needs: Features::NONE,
            kinds: Kinds::PARENTS,
            changes: |_, _, _, _| true,
            visit: |tree, id, _, _| {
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
            scope: Scope::All,
            reach: Reach::Node,
            needs: Features::NONE,
            kinds: Kinds::PARENTS,
            changes: |_, _, _, _| true,
            visit: |_, id, kind, _| match kind {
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
            scope: Scope::All,
            reach: Reach::Row,
            needs: Features::NONE,
            kinds: Kinds::PARENTS,
            changes: |_, _, _, _| true,
            visit: |tree, id, _, _| {
                if named(tree, id, "x") {
                    Action::Enclose {
                        node: Kind::Fence { stretchy: true },
                        close: (0..tree.next_id())
                            .find(|&i| named(tree, i, "z"))
                            .unwrap_or(0),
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
            scope: Scope::All,
            reach: Reach::Row,
            needs: Features::NONE,
            kinds: Kinds::PARENTS,
            changes: |_, _, _, _| true,
            visit: |tree, id, _, _| {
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
            scope: Scope::All,
            reach: Reach::Row,
            needs: Features::NONE,
            kinds: Kinds::PARENTS,
            changes: |_, _, _, _| true,
            visit: |tree, id, _, context| {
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
            scope: Scope::All,
            reach: Reach::Node,
            needs: Features::NONE,
            kinds: Kinds::PARENTS,
            changes: |_, _, _, _| true,
            visit: |_, id, kind, _| match kind {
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
    fn a_later_rule_of_a_pass_sees_the_kind_an_earlier_one_gave() {
        // The first rule turns the script into a row, which the second
        // unwraps in the same walk.
        let rules = [
            Rule {
                name: "replace",
                scope: Scope::All,
                reach: Reach::Node,
                needs: Features::NONE,
                kinds: Kinds::PARENTS,
                changes: |_, _, _, _| true,
                visit: |_, _, kind, _| match kind {
                    Kind::Script { .. } => Action::Replace(Kind::Row),
                    _ => Action::Keep,
                },
            },
            Rule {
                name: "unwrap",
                scope: Scope::All,
                reach: Reach::Node,
                needs: Features::NONE,
                kinds: Kinds::PARENTS,
                changes: |_, _, _, _| true,
                visit: |_, id, kind, _| match kind {
                    Kind::Row if id != 0 => Action::Unwrap,
                    _ => Action::Keep,
                },
            },
        ];
        let tree = sample();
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
        Walk::new(
            &rules,
            &tree,
            &mut out,
            &mut context,
            &everything(&tree),
            u32::MAX,
        )
        .root(0);
        assert_eq!(shape_of(&out), "row(fence(x y z ) y y )");
    }

    #[test]
    fn rules_that_read_rows_run_in_passes_of_their_own() {
        let mut start = 0;
        let mut lengths = Vec::new();
        while start < RULES.len() {
            let pass = pass_at(start, u32::MAX);
            assert!(pass.len() == 1 || pass.iter().all(|rule| rule.reach == Reach::Node));
            lengths.push(pass.len());
            start += pass.len();
        }
        assert_eq!(lengths, [1, 2, 1, 1, 1]);
        assert!(RULES.len() <= 32, "one bit per rule");
    }

    #[test]
    fn scopes_name_declared_formats() {
        for rule in RULES {
            let Scope::Formats { sources, targets } = rule.scope else {
                continue;
            };
            let named = sources
                .iter()
                .map(|name| (name, crate::Role::Source))
                .chain(targets.iter().map(|name| (name, crate::Role::Target)));
            for (name, role) in named {
                assert!(
                    crate::FORMATS
                        .iter()
                        .any(|format| format.role == role && format.name == *name),
                    "{}: no {} format {name}",
                    rule.name,
                    role.name()
                );
            }
        }
    }

    #[test]
    fn rule_names_are_distinct() {
        for (i, a) in RULES.iter().enumerate() {
            assert!(RULES.iter().skip(i + 1).all(|b| b.name != a.name));
        }
    }
}
