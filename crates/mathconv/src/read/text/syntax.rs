//! The text tree: the structure of a line of text as the parser reads
//! it, with scripts, fractions and names applied to their arguments.
//! Brackets stay single symbols, which the rewrite stage pairs, except
//! around a matrix or after the opening brace of cases.
//!
//! The nodes sit in one array and link to their first child and to their
//! next sibling.

use crate::tree::{FractionLine, TextRef};

/// Index of a node of the text tree.
pub type SynId = u32;

/// The index that links to no node.
pub const NONE: SynId = u32::MAX;

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syn {
    /// A group, an argument or the formula: its children in a row.
    List,
    /// A letter: an identifier of one character.
    Letter { text: TextRef },
    /// A run of letters in a script or beside `/`: one identifier.
    Word { text: TextRef },
    /// A run of digits with the `.` and `,` between them.
    Number { text: TextRef },
    /// Any other character, or the symbol of a typed pair such as `<=`:
    /// an operator when the dictionary lists it, otherwise an identifier.
    Symbol { text: TextRef },
    /// A known function name, such as `sin`.
    Function { text: TextRef },
    /// A space between two items that would otherwise touch.
    Space,
    /// The degree sign after an item.
    Degree { text: TextRef },
    /// Children: base, subscript, superscript; an empty list where a
    /// script or the base is missing.
    Script,
    /// Scripts on the left of the item after them. Children: subscript,
    /// superscript.
    Prescript,
    /// Children: numerator, denominator.
    Fraction { line: FractionLine },
    /// `binom`: a fraction without a line in parentheses. Children: the
    /// two parts.
    Binomial,
    /// Children: radicand, index.
    Root,
    /// An accent over its base. Child: the base.
    Accent { mark: char },
    /// Children: base, below, above.
    UnderOver,
    /// A brace over or under its base. Child: the base.
    Brace { below: bool },
    /// Notations drawn around or across the content, by bit of
    /// [`crate::tree::Notations`]. Child: the content.
    Enclosure { notations: u32 },
    /// A matrix in brackets, or cases after a lone `{` when `close` is
    /// empty. Children: the rows, each a list of cells.
    Table { open: TextRef, close: TextRef },
}

#[derive(Clone, Copy, Debug)]
struct Node {
    kind: Syn,
    first: SynId,
    next: SynId,
}

/// The text tree of one formula.
#[derive(Debug, Default)]
pub struct Syntax {
    nodes: Vec<Node>,
    pub root: SynId,
}

impl Syntax {
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.root = NONE;
    }

    pub fn add(&mut self, kind: Syn) -> SynId {
        let id = SynId::try_from(self.nodes.len()).unwrap_or(NONE);
        self.nodes.push(Node {
            kind,
            first: NONE,
            next: NONE,
        });
        id
    }

    /// Adds a node of `kind` with `children`, in order, as its children.
    pub fn node_of(&mut self, kind: Syn, children: &[SynId]) -> SynId {
        let id = self.add(kind);
        let mut previous = NONE;
        for &child in children {
            if previous == NONE {
                self.set_first(id, child);
            } else {
                self.set_next(previous, child);
            }
            previous = child;
        }
        if let Some(node) = self.node_mut(previous) {
            node.next = NONE;
        }
        id
    }

    fn node(&self, id: SynId) -> Option<&Node> {
        self.nodes.get(usize::try_from(id).ok()?)
    }

    fn node_mut(&mut self, id: SynId) -> Option<&mut Node> {
        self.nodes.get_mut(usize::try_from(id).ok()?)
    }

    fn set_first(&mut self, id: SynId, child: SynId) {
        if let Some(node) = self.node_mut(id) {
            node.first = child;
        }
    }

    fn set_next(&mut self, id: SynId, next: SynId) {
        if let Some(node) = self.node_mut(id) {
            node.next = next;
        }
    }

    pub fn kind(&self, id: SynId) -> Syn {
        self.node(id).map_or(Syn::List, |node| node.kind)
    }

    pub fn first(&self, id: SynId) -> SynId {
        self.node(id).map_or(NONE, |node| node.first)
    }

    pub fn next(&self, id: SynId) -> SynId {
        self.node(id).map_or(NONE, |node| node.next)
    }

    pub fn children(&self, id: SynId) -> impl Iterator<Item = SynId> + '_ {
        std::iter::successors(Some(self.first(id)), |&child| Some(self.next(child)))
            .take_while(|&child| child != NONE)
    }
}
