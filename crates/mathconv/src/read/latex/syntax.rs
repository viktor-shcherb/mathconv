//! The LaTeX tree: the structure of a formula as the parser reads it,
//! with macros expanded, infix commands and switches resolved and every
//! command resolved to what it means.
//!
//! The nodes sit in one array and link to their first child and to their
//! next sibling, so that the parser can wrap items it has already read,
//! as a script wraps its base and `\over` wraps the items before it.

pub use crate::tree::MathStyle;
use crate::tree::{FractionLine, TextRef, Variant};

/// Index of a node of the LaTeX tree.
pub type SynId = u32;

/// The index that links to no node.
pub const NONE: SynId = u32::MAX;

/// How a script node sets the scripts of a large operator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Limits {
    /// As the operator sets them by default.
    #[default]
    Default,
    /// Below and above, as `\limits` asks.
    Stacked,
    /// Beside, as `\nolimits` asks.
    Beside,
}

/// The size of a delimiter that `\big` and its kin set: 1 for `\big` to
/// 4 for `\Bigg`.
pub type DelimiterSize = u8;

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syn {
    /// A group, an argument or the formula: its children in a row.
    List,
    /// A letter: an identifier of one character. `text` is its
    /// character.
    Letter { text: TextRef },
    /// A run of digits, with the decimal points and digit group
    /// separators between them.
    Number { text: TextRef },
    /// A character that is not a letter or a digit, written as itself or
    /// as a command: an operator or a symbol that stands for something.
    Symbol { text: TextRef },
    /// A character that stretches over what is set above or below it, as
    /// the arrow of `\xrightarrow` does.
    Stretchy { text: TextRef },
    /// A delimiter of a fixed size, as `\bigl(` sets it, on its side.
    Sized {
        text: TextRef,
        size: DelimiterSize,
        side: super::commands::Side,
    },
    /// A character that the formula sets in an atom class of its own, as
    /// `{,}`, `\mathrel{x}` or `\colon` do: an operator with the space
    /// before and after it, in eighteenths of an em.
    Spaced {
        text: TextRef,
        before: u8,
        after: u8,
    },
    /// A character that is an operator whatever the operator dictionary
    /// says, as the command it was written with makes it.
    Operator { text: TextRef },
    /// A function name such as `sin`, or the name of `\operatorname`.
    Function { text: TextRef },
    /// Children: base, subscript, superscript; an empty list where a
    /// script is missing.
    Script { limits: Limits },
    /// Children: numerator, denominator.
    Fraction { line: FractionLine },
    /// Children: radicand, index.
    Root,
    /// Children: base, below, above. `stretchy` says whether an accent
    /// stretches over its base, as `\overline` does and `\bar` does not;
    /// none takes it from the operator dictionary.
    UnderOver {
        accent_below: bool,
        accent_above: bool,
        stretchy: Option<bool>,
    },
    /// Children: the opening delimiter (a symbol, or an empty list for
    /// none), the content and the closing delimiter.
    Fence,
    /// Children: the pieces of text and the formulas inside it.
    Text { variant: Variant },
    /// Characters of text, as written or with escapes replaced.
    TextRun { text: TextRef },
    /// Space of a width in eighteenths of an em.
    Space { width: i32 },
    /// Children: the content in a style.
    Style {
        math_style: Option<MathStyle>,
        colour: TextRef,
    },
    /// Children: the content in a letter style.
    Font { variant: Variant },
    /// Children: the four branches of `\mathchoice`, for display, text,
    /// script and scriptscript style.
    Choice,
    /// Children: the content, hidden or shown, keeping the dimensions it
    /// keeps.
    Phantom {
        shown: bool,
        width: bool,
        height: bool,
        depth: bool,
    },
    /// Children: the content with notations drawn around or across it.
    Enclosure { notations: u32 },
    /// Children: the rows. `columns` is the column specification of an
    /// `array`, or empty.
    Table { kind: TableKind, columns: TextRef },
    /// Children: the cells, each a list, after the label when `labelled`.
    TableRow { labelled: bool, line_after: u8 },
    /// A label of a row, from `\tag`: its children are its content.
    Tag { starred: bool },
    /// A command or environment kept as written. Children: its arguments,
    /// then the body of an environment.
    Verbatim {
        head: TextRef,
        environment: bool,
        square_brackets: u16,
    },
}

/// The kinds of table the environments make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    /// A grid with centred columns.
    Matrix,
    /// A grid with the columns of its specification.
    Array,
    /// Lines aligned at their relations, in pairs of columns aligned
    /// right and left.
    Aligned,
    /// Lines with three columns aligned right, centre and left, the
    /// middle one holding the relation.
    Eqnarray,
    /// Centred lines.
    Gathered,
    /// The values and conditions of `cases`, aligned left.
    Cases,
}

/// One node of the LaTeX tree.
#[derive(Clone, Copy, Debug)]
pub struct SynNode {
    pub kind: Syn,
    pub first: SynId,
    pub next: SynId,
}

/// The LaTeX tree.
#[derive(Debug, Default)]
pub struct Syntax {
    nodes: Vec<SynNode>,
    pub root: SynId,
}

impl Syntax {
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.root = NONE;
    }

    /// Adds a node without children.
    pub fn add(&mut self, kind: Syn) -> SynId {
        let id = SynId::try_from(self.nodes.len()).unwrap_or(NONE);
        self.nodes.push(SynNode {
            kind,
            first: NONE,
            next: NONE,
        });
        id
    }

    pub fn kind(&self, id: SynId) -> Syn {
        self.node(id).map_or(Syn::List, |node| node.kind)
    }

    pub fn set_kind(&mut self, id: SynId, kind: Syn) {
        if let Some(node) = self.node_mut(id) {
            node.kind = kind;
        }
    }

    fn node(&self, id: SynId) -> Option<&SynNode> {
        usize::try_from(id).ok().and_then(|i| self.nodes.get(i))
    }

    fn node_mut(&mut self, id: SynId) -> Option<&mut SynNode> {
        usize::try_from(id).ok().and_then(|i| self.nodes.get_mut(i))
    }

    pub fn first(&self, id: SynId) -> SynId {
        self.node(id).map_or(NONE, |node| node.first)
    }

    pub fn next(&self, id: SynId) -> SynId {
        self.node(id).map_or(NONE, |node| node.next)
    }

    pub fn set_first(&mut self, id: SynId, first: SynId) {
        if let Some(node) = self.node_mut(id) {
            node.first = first;
        }
    }

    pub fn set_next(&mut self, id: SynId, next: SynId) {
        if let Some(node) = self.node_mut(id) {
            node.next = next;
        }
    }

    /// The children of a node, in order.
    pub fn children(&self, id: SynId) -> SynChildren<'_> {
        SynChildren {
            syntax: self,
            next: self.first(id),
        }
    }

    /// The child at `index`, or none.
    pub fn child(&self, id: SynId, index: usize) -> SynId {
        self.children(id).nth(index).unwrap_or(NONE)
    }

    /// Adds a node whose children are `children`, given in order.
    pub fn node_of(&mut self, kind: Syn, children: &[SynId]) -> SynId {
        let id = self.add(kind);
        let mut last = NONE;
        for &child in children {
            if child == NONE {
                continue;
            }
            self.set_next(child, NONE);
            if last == NONE {
                self.set_first(id, child);
            } else {
                self.set_next(last, child);
            }
            last = child;
        }
        id
    }

    /// Appends `child`, with the siblings that follow it, to the children
    /// of `parent`.
    pub fn append_child(&mut self, parent: SynId, child: SynId) {
        let mut last = self.first(parent);
        if last == NONE {
            self.set_first(parent, child);
            return;
        }
        while self.next(last) != NONE {
            last = self.next(last);
        }
        self.set_next(last, child);
    }

    /// Puts `value` in the place of child `index` of `parent`.
    pub fn replace_child(&mut self, parent: SynId, index: usize, value: SynId) {
        let mut previous = NONE;
        let mut current = self.first(parent);
        for _ in 0..index {
            if current == NONE {
                return;
            }
            previous = current;
            current = self.next(current);
        }
        if current == NONE {
            return;
        }
        self.set_next(value, self.next(current));
        if previous == NONE {
            self.set_first(parent, value);
        } else {
            self.set_next(previous, value);
        }
    }

    /// Whether node `id` is a list without children.
    pub fn is_empty_list(&self, id: SynId) -> bool {
        self.kind(id) == Syn::List && self.first(id) == NONE
    }
}

/// The children of a node of the LaTeX tree.
pub struct SynChildren<'a> {
    syntax: &'a Syntax,
    next: SynId,
}

impl Iterator for SynChildren<'_> {
    type Item = SynId;

    fn next(&mut self) -> Option<SynId> {
        if self.next == NONE {
            return None;
        }
        let id = self.next;
        self.next = self.syntax.next(id);
        Some(id)
    }
}

/// The children of a list being built: its first and last child.
#[derive(Clone, Copy, Debug)]
pub struct Builder {
    pub first: SynId,
    pub last: SynId,
    /// The child before the last one.
    pub before_last: SynId,
}

impl Builder {
    pub const EMPTY: Self = Self {
        first: NONE,
        last: NONE,
        before_last: NONE,
    };

    /// Appends `id` as the last child.
    pub fn push(&mut self, syntax: &mut Syntax, id: SynId) {
        if id == NONE {
            return;
        }
        syntax.set_next(id, NONE);
        if self.last == NONE {
            self.first = id;
        } else {
            syntax.set_next(self.last, id);
        }
        self.before_last = self.last;
        self.last = id;
    }

    /// Removes the last child and returns it. The child before it, if
    /// known, becomes the last; a list of more children forgets which
    /// child came before that.
    pub fn pop(&mut self, syntax: &mut Syntax) -> SynId {
        let last = self.last;
        if last == NONE {
            return NONE;
        }
        if self.before_last == NONE {
            if self.first == last {
                *self = Self::EMPTY;
                return last;
            }
            // Find the child before the last.
            let mut id = self.first;
            while syntax.next(id) != last && syntax.next(id) != NONE {
                id = syntax.next(id);
            }
            self.before_last = id;
        }
        syntax.set_next(self.before_last, NONE);
        self.last = self.before_last;
        self.before_last = NONE;
        last
    }

    /// Makes a list node of the children.
    pub fn into_list(self, syntax: &mut Syntax) -> SynId {
        let id = syntax.add(Syn::List);
        syntax.set_first(id, self.first);
        id
    }
}
