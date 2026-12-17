//! The math tree: a flat array of 16-byte nodes in pre-order.
//!
//! Each node comes directly before its children and records the index
//! just past its last descendant. The first child of node `i` is node
//! `i + 1`; the next sibling of a child is the node at the child's end
//! index. Table layouts sit in side arrays and the table node holds the
//! index of its layout.

mod features;
mod node;

/// The deepest a math tree is: a node has at most this many ancestors.
/// Lowering stays well within it, since an element adds at most a few
/// levels and elements nest at most 256 deep; a rewrite rule that would
/// nest nodes beyond it leaves them as they are. Every stage that walks
/// the tree recursively relies on this bound for its stack.
pub const MAX_TREE_DEPTH: u32 = 1024;

/// The invisible operator that says a function is applied to its
/// argument.
pub const FUNCTION_APPLICATION: char = '\u{2061}';

pub use features::Features;
#[cfg(any(feature = "write-latex", feature = "write-text"))]
pub use node::Layer;
#[cfg(feature = "write-mathml")]
pub use node::MAX_DELIMITER_SIZE;
#[cfg(any(
    feature = "read-latex",
    feature = "read-mathml",
    feature = "write-latex"
))]
pub use node::MAX_SPACE;
#[cfg(any(feature = "read-latex", feature = "read-mathml"))]
pub use node::Notation;
pub use node::{
    Align, Class, Column, Dimensions, Form, FractionLine, Kind, Kinds, Line, MathStyle, NodeId,
    Notations, Operator, OperatorProperties, Position, Stated, Style, TableRole, TextRef, Texts,
    Token, UnderOver, Variant, Verbatim, VerbatimForm, append_text,
};

use crate::tables;
use node::Node;

/// What may stand at a position among the children of a node, which
/// decides what is left when the node there is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// An item of a row or of unknown content: removing it leaves
    /// nothing.
    Item,
    /// A delimiter of a fence: removing it leaves an empty delimiter.
    Delimiter,
    /// Any other position where any node may stand: removing the node
    /// leaves an empty row.
    Fixed,
    /// A position that needs a row, such as the root, the content of a
    /// fence and a table cell: removing the node leaves an empty row.
    Row,
}

impl Slot {
    /// Whether a row standing here may be replaced by its children, given
    /// whether it has exactly one.
    pub fn can_unwrap(self, single_child: bool) -> bool {
        self == Slot::Item || (self == Slot::Fixed && single_child)
    }
}

impl Kind {
    /// The slot of child `index` of a node of this kind; `last` says
    /// whether it is the last child.
    pub fn slot(self, index: usize, last: bool) -> Slot {
        match self {
            Kind::Row | Kind::Unknown => Slot::Item,
            Kind::Fence { .. } if index == 0 || last => Slot::Delimiter,
            Kind::Fence { .. } | Kind::Table { .. } => Slot::Row,
            _ => Slot::Fixed,
        }
    }
}

/// The delimiters and the content of a `Fence` node.
#[derive(Clone, Copy, Debug)]
pub struct FenceParts {
    pub open: NodeId,
    pub content: NodeId,
    pub close: NodeId,
}

/// Column specifications and row lines of one table, as ranges of the
/// side arrays of the tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TableLayout {
    columns_start: u32,
    columns_len: u32,
    row_lines_start: u32,
    row_lines_len: u32,
}

#[derive(Debug, Default)]
pub struct Tree {
    nodes: Vec<Node>,
    layouts: Vec<TableLayout>,
    columns: Vec<Column>,
    row_lines: Vec<Line>,
    features: Features,
}

impl Tree {
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.layouts.clear();
        self.columns.clear();
        self.row_lines.clear();
        self.features = Features::NONE;
    }

    /// Grows the arrays to at least the capacities of `other`'s. Rewriting
    /// swaps two trees, so either may receive the next lowered formula;
    /// keeping their capacities equal lets a reused workspace stop
    /// allocating once it fits the largest formula.
    pub fn reserve_like(&mut self, other: &Tree) {
        fn grow<T>(items: &mut Vec<T>, capacity: usize) {
            items.reserve(capacity.saturating_sub(items.len()));
        }
        grow(&mut self.nodes, other.nodes.capacity());
        grow(&mut self.layouts, other.layouts.capacity());
        grow(&mut self.columns, other.columns.capacity());
        grow(&mut self.row_lines, other.row_lines.capacity());
    }

    /// The root node, when the tree is not empty.
    pub fn root(&self) -> Option<NodeId> {
        (!self.nodes.is_empty()).then_some(0)
    }

    /// The kind of a node. A missing node reads as an empty row.
    pub fn kind(&self, id: NodeId) -> Kind {
        self.node(id).map_or(Kind::Row, Node::kind)
    }

    /// The number of a node's kind, as [`Kinds::has_index`] takes it. A
    /// missing node reads as an empty row.
    pub fn kind_index(&self, id: NodeId) -> usize {
        self.node(id)
            .map_or(Node::encode(Kind::Row).kind_index(), Node::kind_index)
    }

    /// Whether a node is a row. A missing node reads as an empty row.
    pub fn is_row(&self, id: NodeId) -> bool {
        self.node(id).is_none_or(Node::is_row)
    }

    /// The children of a node, in order.
    pub fn children(&self, id: NodeId) -> Children<'_> {
        Children {
            tree: self,
            next: id.saturating_add(1),
            end: self.end(id),
        }
    }

    /// The parts of a `Fence` node: its delimiters and its content.
    pub fn fence_parts(&self, id: NodeId) -> Option<FenceParts> {
        let mut children = self.children(id);
        Some(FenceParts {
            open: children.next()?,
            content: children.next()?,
            close: children.next()?,
        })
    }

    /// The one node that makes up the content of a fence or another row:
    /// the row's only child, looking through rows that hold only one
    /// child, and none when the content holds more or nothing.
    pub fn whole_content(&self, id: NodeId) -> Option<NodeId> {
        let mut node = id;
        loop {
            let mut children = self.children(node);
            let only = children.next()?;
            if children.next().is_some() {
                return None;
            }
            if !matches!(self.kind(only), Kind::Row) {
                return Some(only);
            }
            node = only;
        }
    }

    /// Whether a node holds nothing: an empty row, or a row or unknown
    /// content of nothing but such nodes.
    pub fn is_empty(&self, id: NodeId) -> bool {
        matches!(self.kind(id), Kind::Row | Kind::Unknown)
            && self.children(id).all(|child| self.is_empty(child))
    }

    /// Whether a node writes nothing in any format: a token or text
    /// without characters, a space without width, or a row, unknown
    /// content, table or phantom of nothing but such nodes.
    pub fn writes_nothing(&self, id: NodeId, texts: Texts) -> bool {
        match self.kind(id) {
            Kind::Row | Kind::Unknown | Kind::Table { .. } => self
                .children(id)
                .all(|child| self.writes_nothing(child, texts)),
            Kind::Token(Token { text, .. }) | Kind::Text { text, .. } => texts.get(text).is_empty(),
            Kind::Space { width } => width == 0,
            Kind::Phantom { .. } => self
                .children(id)
                .all(|child| self.writes_nothing(child, texts)),
            _ => false,
        }
    }

    /// Whether a node shows nothing: it writes nothing but spaces. A
    /// token or text of space characters still writes them.
    pub fn shows_nothing(&self, id: NodeId, texts: Texts) -> bool {
        match self.kind(id) {
            Kind::Row | Kind::Unknown => self
                .children(id)
                .all(|child| self.shows_nothing(child, texts)),
            Kind::Space { .. } => true,
            _ => self.writes_nothing(id, texts),
        }
    }

    /// Whether a node is tall: it holds, at any depth, a fraction, a
    /// root, a table, an under or over construct that is more than
    /// accents, or a large operator. A fence around tall content grows
    /// with it.
    pub fn is_tall(&self, id: NodeId) -> bool {
        self.subtree(id).any(|node| match self.kind(node) {
            Kind::Fraction { .. } | Kind::Root | Kind::Table { .. } => true,
            Kind::UnderOver(under_over) => {
                let mut items = self.children(node).skip(1);
                let below = items.next().is_some_and(|below| !self.is_empty(below));
                let above = items.next().is_some_and(|above| !self.is_empty(above));
                (below && !under_over.accent_below) || (above && !under_over.accent_above)
            }
            Kind::Token(Token {
                class: Class::Operator(operator),
                ..
            }) => operator
                .properties
                .contains(OperatorProperties::LARGE_OPERATOR),
            _ => false,
        })
    }

    /// The columns of a table layout.
    pub fn columns(&self, layout: u32) -> &[Column] {
        self.layout(layout)
            .and_then(|l| range(&self.columns, l.columns_start, l.columns_len))
            .unwrap_or(&[])
    }

    /// The rows of a `Table` node `id`; none for any other node, and for a
    /// table without columns.
    pub fn rows(&self, id: NodeId) -> Rows<'_> {
        let (width, labelled) = match self.kind(id) {
            Kind::Table {
                layout, labelled, ..
            } => (self.columns(layout).len(), labelled),
            _ => (0, false),
        };
        Rows {
            children: self.children(id),
            width,
            labelled,
        }
    }

    /// The lines after each row of a table layout but the last.
    pub fn row_lines(&self, layout: u32) -> &[Line] {
        self.layout(layout)
            .and_then(|l| range(&self.row_lines, l.row_lines_start, l.row_lines_len))
            .unwrap_or(&[])
    }

    /// The traits of the nodes stored in the tree; see [`Features`].
    pub fn features(&self) -> Features {
        self.features
    }

    /// Appends a node whose children follow; [`Tree::close`] ends it.
    pub fn open(&mut self, kind: Kind) -> NodeId {
        self.record(kind, None);
        self.push(Node::encode(kind))
    }

    /// Ends a node opened with [`Tree::open`] after its last child.
    pub fn close(&mut self, id: NodeId) {
        let end = self.next_id();
        if let Some(node) = usize::try_from(id).ok().and_then(|i| self.nodes.get_mut(i)) {
            node.end = end;
        }
    }

    /// Appends a node without children. The text of a token is unknown
    /// here, so it adds every feature that a text may give.
    pub fn leaf(&mut self, kind: Kind) -> NodeId {
        self.record(kind, None);
        self.push(Node::encode(kind))
    }

    /// Appends a node without children whose text, if it has any, lies
    /// in `texts`.
    pub fn text_leaf(&mut self, kind: Kind, texts: Texts) -> NodeId {
        self.record(kind, Some(texts));
        self.push(Node::encode(kind))
    }

    /// Adds the features of a node of `kind` about to be appended, whose
    /// text lies in `texts` when they are given.
    fn record(&mut self, kind: Kind, texts: Option<Texts>) {
        let root = self.nodes.is_empty();
        self.features = self.features.union(Features::of(kind, root, texts));
    }

    /// Replaces the kind of node `id`; its children stay, so the new
    /// kind must take the same ones. The text of the new kind lies in
    /// `texts`.
    pub fn replace(&mut self, id: NodeId, kind: Kind, texts: Texts) {
        self.features = self
            .features
            .union(Features::of(kind, id == 0, Some(texts)));
        if let Some(node) = usize::try_from(id).ok().and_then(|i| self.nodes.get_mut(i)) {
            let end = node.end;
            *node = Node::encode(kind);
            node.end = end;
        }
    }

    /// Whether node `id` has exactly one child.
    pub fn has_one_child(&self, id: NodeId) -> bool {
        let mut children = self.children(id);
        children.next().is_some() && children.next().is_none()
    }

    /// Makes the labelled table `id`, the last node opened and closed, a
    /// table without labels when none of its labels shows anything, as
    /// an empty `\tag*{}` or an empty label cell: the table then shows
    /// the same as one without labels, and every format writes it so. A
    /// table whose cells write nothing either becomes an empty row, as
    /// the readers make such a table without labels.
    pub fn drop_blank_labels(&mut self, id: NodeId, texts: Texts) {
        let Kind::Table {
            role,
            layout,
            labelled: true,
        } = self.kind(id)
        else {
            return;
        };
        let mut removed = Vec::new();
        for row in self.rows(id) {
            match row.label {
                Some(label) if self.shows_nothing(label, texts) => {
                    removed.push(label..self.end(label));
                }
                Some(_) => return,
                None => {}
            }
        }
        let blank = self
            .rows(id)
            .all(|mut row| row.cells.all(|cell| self.writes_nothing(cell, texts)));
        let kind = if blank {
            removed.clear();
            removed.push(id + 1..self.end(id));
            Kind::Row
        } else {
            Kind::Table {
                role,
                layout,
                labelled: false,
            }
        };
        // The ranges are in order. Each kept node moves back by the nodes
        // removed before it, and its end by those removed before the end.
        let mut total: NodeId = 0;
        let removed: Vec<(std::ops::Range<NodeId>, NodeId)> = removed
            .into_iter()
            .map(|nodes| {
                total += nodes.end - nodes.start;
                (nodes, total)
            })
            .collect();
        let removed_before = |at: NodeId| -> NodeId {
            let count = removed.partition_point(|(nodes, _)| nodes.end <= at);
            count
                .checked_sub(1)
                .and_then(|last| removed.get(last))
                .map_or(0, |&(_, before)| before)
        };
        let start = usize::try_from(id).unwrap_or(usize::MAX);
        let mut next = removed.iter().map(|(nodes, _)| nodes).peekable();
        let mut kept = start;
        for index in start..self.nodes.len() {
            let at = count(index);
            while next.peek().is_some_and(|nodes| nodes.end <= at) {
                next.next();
            }
            if next.peek().is_some_and(|nodes| nodes.contains(&at)) {
                continue;
            }
            if let Some(mut node) = self.nodes.get(index).copied() {
                node.end -= removed_before(node.end);
                if let Some(slot) = self.nodes.get_mut(kept) {
                    *slot = node;
                }
                kept += 1;
            }
        }
        self.nodes.truncate(kept);
        self.replace(id, kind, texts);
    }

    /// Replaces node `id`, the last node opened and closed, by its only
    /// child.
    pub fn unwrap(&mut self, id: NodeId) {
        let Some(index) = usize::try_from(id).ok().filter(|&i| i < self.nodes.len()) else {
            return;
        };
        self.nodes.remove(index);
        for node in self.nodes.iter_mut().skip(index) {
            node.end = node.end.saturating_sub(1);
        }
    }

    /// Whether node `id`, an item of a row, can end an operand. An
    /// operator cannot when the dictionary lists it in no postfix form,
    /// as it does a relation, a binary operator, a comma, an opening
    /// bracket and a sign; an operator the dictionary does not list can.
    /// Limits or scripts set on an operator do not change that. Every
    /// other item can.
    fn ends_operand(&self, id: NodeId, texts: Texts) -> bool {
        match self.kind(id) {
            Kind::Token(Token {
                class: Class::Operator(_),
                text,
                ..
            }) => tables::forms(texts.get(text)).ends_operand(),
            Kind::Script { .. } | Kind::UnderOver(_) => {
                self.ends_operand(id.saturating_add(1), texts)
            }
            _ => true,
        }
    }

    /// Whether node `id`, an item of a row, is invisible: an invisible
    /// operator, which the rewrite stage drops, or a space. The forms of
    /// the operators around it follow from the items beside it.
    pub fn is_invisible(&self, id: NodeId, texts: Texts) -> bool {
        match self.kind(id) {
            Kind::Token(Token {
                class: Class::Operator(_),
                text,
                ..
            }) => tables::is_invisible_operator(texts.get(text)),
            Kind::Space { .. } => true,
            _ => false,
        }
    }

    /// The form that the position of the operator `text` among the items
    /// of its row gives it: the only item is infix, the first of several
    /// prefix, the last postfix, any other infix. An operator that has no
    /// infix form to take is prefix instead of infix when the item before
    /// it cannot end an operand, as in `a = -b`, `(a, -b)` and `-\nabla b`:
    /// a sign, which the dictionary lists in prefix and infix form and
    /// not in postfix form, and an operator that the dictionary does not
    /// list or lists only in prefix form.
    pub fn form_at(&self, position: Position, text: &str, texts: Texts) -> Form {
        let form = Form::at(position);
        let among_items = position.index > 0 && position.count > 1;
        let after_operator = || {
            position
                .previous
                .is_none_or(|previous| !self.ends_operand(previous, texts))
        };
        if form == Form::Infix && among_items && after_operator() {
            let forms = tables::forms(text);
            if forms.is_sign() || !(forms.has(Form::Infix) || forms.has(Form::Postfix)) {
                return Form::Prefix;
            }
        }
        form
    }

    /// Gives the operators among the items of a row the forms their
    /// positions give them. An operator whose form the markup states
    /// keeps it.
    pub fn settle_forms(&mut self, row: NodeId, texts: Texts) {
        let count = self.children(row).count();
        let mut index = 0_usize;
        let mut previous = None;
        let mut id = row.saturating_add(1);
        let end = self.end(row);
        while id < end {
            let kind = self.kind(id);
            let mut visible = !matches!(kind, Kind::Space { .. });
            if let Kind::Token(token) = kind
                && let Class::Operator(operator) = token.class
            {
                let text = texts.get(token.text);
                visible = !tables::is_invisible_operator(text);
                let position = Position {
                    index,
                    count,
                    previous,
                };
                let form = self.form_at(position, text, texts);
                if !operator.stated.contains(Stated::FORM) && form != operator.form {
                    let operator = tables::operator_in_form(operator, text, form);
                    self.replace(
                        id,
                        Kind::Token(Token {
                            class: Class::Operator(operator),
                            ..token
                        }),
                        texts,
                    );
                }
            }
            index += 1;
            if visible {
                previous = Some(id);
            }
            id = self.end(id).max(id.saturating_add(1));
        }
    }

    /// Stores a table layout and returns its index for a `Table` node.
    pub fn add_layout(
        &mut self,
        columns: impl IntoIterator<Item = Column>,
        row_lines: impl IntoIterator<Item = Line>,
    ) -> u32 {
        let columns_start = self.columns.len();
        self.columns.extend(columns);
        let row_lines_start = self.row_lines.len();
        self.row_lines.extend(row_lines);
        self.layouts.push(TableLayout {
            columns_start: count(columns_start),
            columns_len: count(self.columns.len() - columns_start),
            row_lines_start: count(row_lines_start),
            row_lines_len: count(self.row_lines.len() - row_lines_start),
        });
        count(self.layouts.len() - 1)
    }

    /// Opens a node of `kind`, whose side data lies in `from` and whose
    /// text lies in `texts`; [`Tree::close`] ends it. Rules use it to
    /// copy what they keep.
    pub fn open_from(&mut self, from: &Tree, kind: Kind, texts: Texts) -> NodeId {
        let node = Node::encode(kind);
        let node = match kind {
            Kind::Table { layout, .. } => {
                let layout = self.add_layout(
                    from.columns(layout).iter().copied(),
                    from.row_lines(layout).iter().copied(),
                );
                node.with_layout(layout)
            }
            _ => node,
        };
        self.record(kind, Some(texts));
        self.push(node)
    }

    /// Appends node `id` of `from` with everything inside it, as they
    /// are, and returns the copy. The tree takes all of `from`'s
    /// features, which hold those of the copied nodes.
    pub fn copy_subtree(&mut self, from: &Tree, id: NodeId) -> NodeId {
        let copy = self.next_id();
        let range = from.subtree(id);
        let nodes = usize::try_from(range.start)
            .ok()
            .zip(usize::try_from(range.end).ok())
            .and_then(|(start, end)| from.nodes.get(start..end))
            .unwrap_or(&[]);
        for &node in nodes {
            let mut node = node;
            node.end = node.end - id + copy;
            if let Some(layout) = node.layout() {
                let layout = self.add_layout(
                    from.columns(layout).iter().copied(),
                    from.row_lines(layout).iter().copied(),
                );
                node = node.with_layout(layout);
            }
            self.nodes.push(node);
        }
        self.features = self.features.union(from.features);
        copy
    }

    /// Whether the two trees hold the same nodes with the same table
    /// layouts; their features may differ.
    #[cfg(debug_assertions)]
    pub fn same_nodes(&self, other: &Tree) -> bool {
        self.nodes == other.nodes
            && self.layouts == other.layouts
            && self.columns == other.columns
            && self.row_lines == other.row_lines
    }

    /// The indices of node `id` and of every node inside it, in
    /// pre-order.
    pub fn subtree(&self, id: NodeId) -> std::ops::Range<NodeId> {
        id..self.end(id).max(id.saturating_add(1))
    }

    fn push(&mut self, mut node: Node) -> NodeId {
        let id = self.next_id();
        node.end = id.saturating_add(1);
        self.nodes.push(node);
        id
    }

    /// The index the next appended node gets.
    pub fn next_id(&self) -> NodeId {
        count(self.nodes.len())
    }

    fn node(&self, id: NodeId) -> Option<Node> {
        usize::try_from(id)
            .ok()
            .and_then(|i| self.nodes.get(i))
            .copied()
    }

    /// The index just past the last descendant of node `id`.
    pub fn end(&self, id: NodeId) -> NodeId {
        self.node(id).map_or(id, |node| node.end)
    }

    fn layout(&self, layout: u32) -> Option<TableLayout> {
        usize::try_from(layout)
            .ok()
            .and_then(|i| self.layouts.get(i))
            .copied()
    }
}

/// Converts a length of a tree array to an index. The arrays stay far
/// below `u32::MAX` because the input is limited to
/// [`crate::MAX_INPUT_LEN`] bytes.
fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

fn range<T>(items: &[T], start: u32, len: u32) -> Option<&[T]> {
    let start = usize::try_from(start).ok()?;
    let end = start.checked_add(usize::try_from(len).ok()?)?;
    items.get(start..end)
}

/// The children of a node; see [`Tree::children`].
#[derive(Clone)]
pub struct Children<'a> {
    tree: &'a Tree,
    next: NodeId,
    end: NodeId,
}

impl<'a> Children<'a> {
    /// The children of node `id` that come before its child `end`.
    pub fn until(tree: &'a Tree, id: NodeId, end: NodeId) -> Self {
        Children {
            tree,
            next: id.saturating_add(1),
            end,
        }
    }
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        if self.next >= self.end {
            return None;
        }
        let id = self.next;
        // A node always ends after itself, so the walk moves forward.
        self.next = self.tree.end(id).max(id.saturating_add(1));
        Some(id)
    }
}

/// One row of a table: its label, when the table is labelled, and its
/// cells.
#[derive(Clone)]
pub struct TableRow<'a> {
    pub label: Option<NodeId>,
    pub cells: Children<'a>,
}

/// The rows of a table; see [`Tree::rows`].
#[derive(Clone)]
pub struct Rows<'a> {
    children: Children<'a>,
    width: usize,
    labelled: bool,
}

impl<'a> Iterator for Rows<'a> {
    type Item = TableRow<'a>;

    fn next(&mut self) -> Option<TableRow<'a>> {
        if self.width == 0 {
            return None;
        }
        let label = if self.labelled {
            Some(self.children.next()?)
        } else {
            None
        };
        let start = self.children.next;
        let cells = self.children.by_ref().take(self.width).count();
        if cells == 0 && label.is_none() {
            return None;
        }
        Some(TableRow {
            label,
            cells: Children {
                tree: self.children.tree,
                next: start,
                end: self.children.next,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn children_follow_end_indices() {
        let mut tree = Tree::default();
        let row = tree.open(Kind::Row);
        let inner = tree.open(Kind::Row);
        tree.leaf(Kind::Unknown);
        tree.close(inner);
        let last = tree.leaf(Kind::Root);
        tree.close(row);
        assert_eq!(tree.children(row).collect::<Vec<_>>(), [inner, last]);
        assert_eq!(tree.children(last).count(), 0);
        assert_eq!(tree.children(99).count(), 0);
    }

    #[test]
    fn tall_nodes_hold_fractions_roots_tables_under_overs_or_large_operators() {
        let mut tree = Tree::default();
        let row = tree.open(Kind::Row);
        let plain = tree.leaf(Kind::Row);
        let inner = tree.open(Kind::Row);
        tree.leaf(Kind::Root);
        tree.close(inner);
        tree.close(row);
        assert!(!tree.is_tall(plain));
        assert!(tree.is_tall(inner));
        assert!(tree.is_tall(row));
        assert!(!tree.is_tall(99));
    }

    #[test]
    fn an_under_over_is_tall_unless_its_items_are_accents() {
        let under_over = |accent_above: bool| {
            let mut tree = Tree::default();
            let node = tree.open(Kind::UnderOver(UnderOver {
                accent_below: false,
                accent_above,
            }));
            tree.leaf(Kind::Row);
            tree.leaf(Kind::Row);
            tree.leaf(Kind::Space { width: 1 });
            tree.close(node);
            tree.is_tall(node)
        };
        assert!(under_over(false));
        assert!(!under_over(true));
    }

    #[test]
    fn copies_carry_their_table_layout() {
        let column = Column {
            align: Align::Right,
            line_after: Line::Dashed,
        };
        let mut from = Tree::default();
        from.add_layout([], []);
        let layout = from.add_layout([column], [Line::Solid]);
        let table = from.leaf(Kind::Table {
            role: TableRole::Matrix,
            layout,
            labelled: false,
        });
        let mut to = Tree::default();
        let texts = Texts {
            input: "",
            scratch: "",
        };
        let copy = to.open_from(&from, from.kind(table), texts);
        to.close(copy);
        let Kind::Table { layout, .. } = to.kind(copy) else {
            panic!("the copy is a table");
        };
        assert_eq!(to.columns(layout), [column]);
        assert_eq!(to.row_lines(layout), [Line::Solid]);
    }
}
