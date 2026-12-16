//! Writers: each turns a math tree into one target format.
//!
//! A writer implements [`Emitter`] in a module of its own and depends on
//! no other writer. The MathML writer walks the tree itself. The writers
//! of linear notations, LaTeX and plain text, share the walk over the tree, the spacing between items and the
//! output buffer: [`Writer`] visits each node and asks the target format,
//! a [`Format`], how to spell it. Each format has one function per kind
//! of node, in the file of that kind's family. What they read off the
//! tree in the same way, such as the shape of an under and over
//! construct, is in [`under_over`].

#[cfg(feature = "write-latex")]
pub mod latex;
#[cfg(feature = "write-mathml")]
pub mod mathml;
#[cfg(feature = "write-text")]
pub mod text;
mod under_over;

pub use under_over::Composed;

use std::cell::Cell;

use crate::ledger::Ledger;
use crate::tables;
use crate::tree::{
    Children, Class, Dimensions, Features, Form, FractionLine, Kind, Line, MathStyle, NodeId,
    Notations, Operator, OperatorProperties, Style, TableRole, TextRef, Texts, Token, Tree,
    UnderOver, Variant, Verbatim,
};
use crate::{FallbackCode, Recorded};

/// A target format's writer.
pub trait Emitter {
    /// The options of the format, as declared in [`crate::formats`].
    type Options: Copy;

    /// What follows a `<` that would start a raw tag in the output, which
    /// [`guard`] adds: text that changes nothing of what the format shows.
    /// None for a format written as markup, whose writer escapes every
    /// text it writes and leaves out the characters that never reach the
    /// output.
    const TAG_BREAK: Option<&'static str>;

    /// Whether a space keeps two characters apart that a reader of the
    /// format takes for one symbol when they touch, as text reads `<=`.
    const SEPARATES_PAIRS: bool = false;

    /// The output of a conversion that finds no formula to convert.
    const NO_FORMULA: &'static str = "";

    /// Appends the formula `tree`, a display formula when `display` says
    /// so, to `out`. Each character of a token or text node that is
    /// written is marked in `ledger`, and what cannot be written is
    /// recorded in `fallbacks`.
    fn write(
        options: Self::Options,
        tree: &Tree,
        texts: Texts<'_>,
        display: bool,
        out: &mut String,
        fallbacks: &mut Vec<Recorded>,
        ledger: &mut Ledger,
    );

    /// Whether carried TeX can be written as the output. Only a format
    /// whose options declare that it takes carried TeX is asked.
    fn accepts_carried_tex(_options: Self::Options, _tex: &str) -> bool {
        false
    }

    /// Appends carried TeX that [`Emitter::accepts_carried_tex`] accepted
    /// as the output.
    fn write_carried_tex(_options: Self::Options, _tex: &str, _display: bool, _out: &mut String) {}
}

/// How a target format spells each kind of node. A function receives the
/// writer, positioned where the node goes, and the node's fields. The
/// functions for tokens and text mark each character they write in the
/// writer's ledger.
pub trait Format: Emitter + Sized {
    /// Writes the characters of a token that is not empty. The spaces an
    /// operator asks for around it are the writer's.
    fn token(w: &mut Writer<'_, Self>, id: NodeId, token: Token, text: &str);
    fn text(w: &mut Writer<'_, Self>, text: TextRef, variant: Variant);
    fn space(w: &mut Writer<'_, Self>, width: i32);
    /// The command that sets a token in its letter style, when the
    /// format writes consecutive tokens in the same command as one
    /// run. A format without such commands has none.
    fn letter_style(token: Token, text: &str) -> Option<&'static str>;
    /// Writes a run of nodes that are pieces of one kind: of one text,
    /// or letters in one style.
    fn run(w: &mut Writer<'_, Self>, kind: RunKind, nodes: impl Iterator<Item = NodeId>);
    /// The operator whose spaces the format writes around a token that
    /// is not primes, or none for a token without spaces; `in_script`
    /// tells whether the token stands in a script, a limit or a root
    /// index.
    fn spacing(w: &Writer<'_, Self>, id: NodeId, token: Token, text: &str) -> Option<Operator>;
    fn fraction(w: &mut Writer<'_, Self>, id: NodeId, line: FractionLine);
    fn script(w: &mut Writer<'_, Self>, id: NodeId, right_pairs: u32, left_pairs: u32);
    fn under_over(w: &mut Writer<'_, Self>, id: NodeId, under_over: UnderOver);
    fn root(w: &mut Writer<'_, Self>, id: NodeId);
    fn fence(w: &mut Writer<'_, Self>, id: NodeId, stretchy: bool);
    fn table(w: &mut Writer<'_, Self>, id: NodeId, role: TableRole, layout: u32);
    fn enclosure(w: &mut Writer<'_, Self>, id: NodeId, notations: Notations, names: TextRef);
    fn phantom(w: &mut Writer<'_, Self>, id: NodeId, shown: bool, kept: Dimensions);
    /// Writes a command or environment kept as its source wrote it.
    fn verbatim(w: &mut Writer<'_, Self>, id: NodeId, verbatim: Verbatim);
    /// Writes content in a math style or a colour.
    fn style(w: &mut Writer<'_, Self>, id: NodeId, style: Style);
}

/// A node that is written as part of a run: pieces of one text, or
/// letters set in one style command.
#[derive(Clone, Copy)]
pub enum Piece {
    Text(TextRef),
    Composed(Composed),
    /// A token of one character with the command of its style, and the
    /// `Script` node that carries a script on it, if any. Such a letter
    /// ends a run, and its script follows the run's command.
    Letter(Token, &'static str, Option<NodeId>),
}

/// What the pieces of a run have in common: they are written in one
/// text, or inside one style command.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    Text,
    Style(&'static str),
}

impl Piece {
    fn kind(self) -> RunKind {
        match self {
            Piece::Text(_) | Piece::Composed(_) => RunKind::Text,
            Piece::Letter(_, command, _) => RunKind::Style(command),
        }
    }
}

/// What the items of a row before an item show.
#[derive(Clone, Copy)]
enum Shown {
    Nothing,
    /// Space and nothing else.
    Space,
    /// The nearest item that shows more than space, with its kind.
    Item(NodeId, Kind),
}

/// How far [`Writer::place`] has looked through the items of a row:
/// what the items before item `next` show. `next` is zero before it
/// looks.
#[derive(Clone, Copy)]
struct Scan {
    next: NodeId,
    shown: Shown,
}

impl Scan {
    const START: Self = Self {
        next: 0,
        shown: Shown::Nothing,
    };
}

/// Whether a look that stopped at item `next` belongs to `row` and has
/// not passed item `id`.
fn next_in_row(next: NodeId, row: NodeId, id: NodeId) -> bool {
    next > row && next <= id
}

/// What one node shows between the items around it.
enum Shows {
    Nothing,
    Space,
    Item,
}

/// Where an item stands among the items of its row as the output shows
/// them: whether something is written before it and after it, and the
/// nearest item before it that shows something, with its kind.
#[derive(Clone, Copy)]
pub struct Place {
    pub first: bool,
    pub last: bool,
    pub previous: Option<(NodeId, Kind)>,
}

/// What the output ends with, as far as spacing decisions need to know.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Last {
    /// The start of the output or of a group.
    GroupStart,
    /// A control word such as `\alpha`.
    ControlWord,
    /// A function name: letters, or `\operatorname` with its group.
    FunctionName,
    /// The end of `\\` or of `\begin{…}`, where LaTeX looks for an optional
    /// argument in square brackets.
    RowStart,
    Char(char),
}

/// The scripts that the last item of the output carries. A script or a
/// prime written directly after the item would join them.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Held {
    pub subscript: bool,
    pub superscript: Superscript,
}

/// The kind of superscript that an item carries.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Superscript {
    #[default]
    None,
    /// Primes written as apostrophes, which more primes extend.
    Primes,
    /// Any other superscript, which a prime may not join.
    Other,
}

/// The walk over a math tree and the output it appends to.
pub struct Writer<'a, F> {
    pub tree: &'a Tree,
    pub texts: Texts<'a>,
    pub out: &'a mut String,
    pub fallbacks: &'a mut Vec<Recorded>,
    pub ledger: &'a mut Ledger,
    /// The node that is the whole of a display formula, whose lines take
    /// tags.
    pub whole_display: Option<NodeId>,
    /// The math style of the whole formula: display style for a display
    /// formula, text style for an inline one.
    top_style: MathStyle,
    /// The innermost node being written that sets the math style of its
    /// children, and the math style of the node being written. The writer follows math styles only in a
    /// display formula and in a tree with a `Style` node, where the
    /// output depends on them; elsewhere the style is `None`.
    parent: NodeId,
    style: Option<MathStyle>,
    /// A space between items has been asked for and not yet written.
    pending_space: bool,
    last: Last,
    /// Whether the writer is inside a script, a limit or a root index,
    /// where operators get fewer spaces.
    in_script: bool,
    /// The row whose items are being written, the item being written
    /// and the item before it; see [`Writer::neighbours`].
    row: NodeId,
    item: NodeId,
    before: Option<NodeId>,
    /// How far [`Writer::place`] has looked through the items of the row
    /// being written.
    scan: Cell<Scan>,
    /// Whether the last item written is a prefix sign or an opening
    /// bracket, which stands tight against what follows.
    tight: bool,
    /// The scripts that the last item of the output carries; see
    /// [`Writer::hold`].
    held: Held,
    format: std::marker::PhantomData<F>,
}

impl<'a, F: Format> Writer<'a, F> {
    pub fn new(
        tree: &'a Tree,
        texts: Texts<'a>,
        out: &'a mut String,
        fallbacks: &'a mut Vec<Recorded>,
        ledger: &'a mut Ledger,
    ) -> Self {
        Self {
            tree,
            texts,
            out,
            fallbacks,
            ledger,
            whole_display: None,
            top_style: MathStyle::Text,
            parent: NodeId::MAX,
            style: None,
            pending_space: false,
            last: Last::GroupStart,
            in_script: false,
            row: NodeId::MAX,
            item: NodeId::MAX,
            before: None,
            scan: Cell::new(Scan::START),
            tight: false,
            held: Held::default(),
            format: std::marker::PhantomData,
        }
    }

    /// Whether the formula is a display formula.
    pub fn is_display(&self) -> bool {
        self.top_style == MathStyle::Display
    }

    /// Sets the math style of the whole formula.
    pub fn set_top_style(&mut self, style: MathStyle) {
        self.top_style = style;
        let follows = style == MathStyle::Display || self.tree.features().meets(Features::STYLE);
        self.style = follows.then_some(style);
    }

    /// The math style in which the node being written is set: display
    /// style in a display formula and text style in an inline one, a
    /// smaller style in the parts of fractions, in scripts, limits and
    /// root indexes, and text style in the cells of tables that the
    /// format sets so (see [`Self::cells`]), as LaTeX sets them, unless a
    /// `Style` node sets one. Where the writer does
    /// not follow math styles, the style of the whole formula.
    pub fn math_style(&self) -> MathStyle {
        self.style.unwrap_or(self.top_style)
    }

    /// Writes the cells of the table `id` with `write`, in the style of
    /// the table, or with `text_style` in text style or a smaller style
    /// in force, as LaTeX sets those of matrices, arrays and cases.
    pub fn cells(&mut self, id: NodeId, text_style: bool, write: impl FnOnce(&mut Self)) {
        let Some(style) = self.style else {
            write(self);
            return;
        };
        let outer = (self.parent, self.style);
        let style = if self.parent == id {
            style
        } else {
            self.style_of(id, style)
        };
        self.style = Some(if text_style {
            style.max(MathStyle::Text)
        } else {
            style
        });
        self.parent = id;
        write(self);
        (self.parent, self.style) = outer;
    }

    /// Writes node `id`, a node whose kind sets the math style of its
    /// children, with `write`, following its math style where the writer
    /// follows math styles. Nodes of other kinds keep the style around
    /// them and are not followed.
    fn styled(&mut self, id: NodeId, write: impl FnOnce(&mut Self)) {
        let Some(style) = self.style else {
            write(self);
            return;
        };
        let outer = (self.parent, self.style);
        self.style = Some(self.style_of(id, style));
        self.parent = id;
        write(self);
        (self.parent, self.style) = outer;
    }

    /// The math style of node `id`, a descendant of the node whose
    /// children are being written, which is set in `style`.
    fn style_of(&self, id: NodeId, style: MathStyle) -> MathStyle {
        let parent = self.parent;
        if parent == NodeId::MAX {
            return self.top_style;
        }
        let tree = self.tree;
        // Whether `id` lies in the first child of the parent.
        let in_first = id < tree.end(parent.saturating_add(1));
        match tree.kind(parent) {
            Kind::Fraction { .. } => style.fraction(),
            Kind::Root if !in_first => MathStyle::ScriptScript,
            Kind::Script { .. } | Kind::UnderOver(_) if !in_first => style.script(),
            Kind::Style(Style {
                math_style: Some(set),
                ..
            }) => set,
            _ => style,
        }
    }

    /// Writes the whole tree.
    pub fn write(&mut self) {
        if let Some(root) = self.tree.root() {
            self.node(root);
        }
    }

    /// Writes one node by its kind.
    pub fn node(&mut self, id: NodeId) {
        self.node_of(id, self.tree.kind(id));
    }

    /// Writes node `id`, whose kind is `kind`.
    fn node_of(&mut self, id: NodeId, kind: Kind) {
        // Only the first token after a sign sees it; a node that does
        // not lead to one ends it.
        if !matches!(
            kind,
            Kind::Token(_) | Kind::Row | Kind::Unknown | Kind::Script { .. } | Kind::UnderOver(_)
        ) {
            self.tight = false;
        }
        match kind {
            Kind::Token(token) => self.token(id, token),
            Kind::Text { text, variant } => F::text(self, text, variant),
            Kind::Space { width } => F::space(self, width),
            Kind::Row | Kind::Unknown => self.children(id),
            Kind::Verbatim(verbatim) => F::verbatim(self, id, verbatim),
            Kind::Style(style) => self.styled(id, |w| F::style(w, id, style)),
            Kind::Fraction { line } => self.styled(id, |w| F::fraction(w, id, line)),
            Kind::Script {
                right_pairs,
                left_pairs,
            } => self.styled(id, |w| F::script(w, id, right_pairs, left_pairs)),
            Kind::UnderOver(under_over) => self.styled(id, |w| F::under_over(w, id, under_over)),
            Kind::Root => self.styled(id, |w| F::root(w, id)),
            Kind::Fence { stretchy } => F::fence(self, id, stretchy),
            Kind::Table { role, layout, .. } => {
                self.styled(id, |w| F::table(w, id, role, layout));
            }
            Kind::Enclosure { notations, names } => F::enclosure(self, id, notations, names),
            Kind::Phantom { shown, kept } => F::phantom(self, id, shown, kept),
        }
    }

    /// Writes the children of a node one after another, as a row.
    ///
    /// Consecutive items that are pieces of the same kind are written
    /// as one run: adjacent text, and text with an accent over one of
    /// its letters, as in a word whose accented letter is a node of its
    /// own, are one text with the composed character, and
    /// single-character tokens in one style are written in one style
    /// command.
    pub fn children(&mut self, id: NodeId) {
        let outer = self.scan.replace(Scan::START);
        self.items(id, id, None);
        self.scan.set(outer);
    }

    /// Writes `content`, the content of node `id`: when `id` is an item
    /// of the row being written, in its place, as items of that row, so
    /// that the items around `id` are its neighbours; otherwise as a node
    /// of its own.
    pub fn content_in_place(&mut self, id: NodeId, content: NodeId) {
        if self.item != id {
            self.node(content);
        } else if matches!(self.tree.kind(content), Kind::Row) {
            self.items(content, self.row, self.before);
        } else {
            self.item = content;
            self.node(content);
        }
    }

    /// Writes the children of node `id` as items of `row`, after the item
    /// `before`.
    fn items(&mut self, id: NodeId, row: NodeId, mut before: Option<NodeId>) {
        let tree = self.tree;
        let mut items = tree.children(id);
        // The items of a run that is written item by item.
        let mut plain = 0;
        while let Some(child) = items.next() {
            self.row = row;
            self.item = child;
            self.before = before.replace(child);
            let kind = tree.kind(child);
            if plain > 0 {
                plain -= 1;
            } else if let Some((len, run)) = self.run(child, kind, items.clone()) {
                if let Some(run) = run {
                    F::run(
                        self,
                        run,
                        std::iter::once(child).chain(items.clone().take(len - 1)),
                    );
                    for _ in 1..len {
                        before = items.next().or(before);
                    }
                    continue;
                }
                plain = len - 1;
            }
            self.node_of(child, kind);
        }
    }

    /// The length of the run of pieces that starts at `first`, of kind
    /// `kind`, with the items `rest` after it, and the kind of the run
    /// when it is written as one: a run of several pieces, or a lone
    /// composed character. A node that is no piece starts no run.
    #[expect(
        clippy::inline_always,
        reason = "the row loop calls it for every item; a call costs a measurable share"
    )]
    #[inline(always)]
    fn run(
        &self,
        first: NodeId,
        kind: Kind,
        mut rest: Children<'_>,
    ) -> Option<(usize, Option<RunKind>)> {
        let piece = self.piece_of(first, kind)?;
        let run = piece.kind();
        let mut composed = matches!(piece, Piece::Composed(_));
        let mut len = 1;
        let mut ended = matches!(piece, Piece::Letter(_, _, Some(_)));
        while !ended && let Some(piece) = rest.next().and_then(|next| self.piece(next)) {
            if piece.kind() != run {
                break;
            }
            composed |= matches!(piece, Piece::Composed(_));
            ended = matches!(piece, Piece::Letter(_, _, Some(_)));
            len += 1;
        }
        let merged = composed || len > 1;
        Some((len, merged.then_some(run)))
    }

    /// The piece that node `id` is: text, an accent over a letter of
    /// text that composes to one character, or a letter in a style.
    pub fn piece(&self, id: NodeId) -> Option<Piece> {
        self.piece_of(id, self.tree.kind(id))
    }

    /// The piece that node `id`, of kind `kind`, is.
    #[expect(
        clippy::inline_always,
        reason = "the row loop calls it for every item; a call costs a measurable share"
    )]
    #[inline(always)]
    fn piece_of(&self, id: NodeId, kind: Kind) -> Option<Piece> {
        match kind {
            Kind::Text {
                text,
                variant: Variant::Normal,
            } => Some(Piece::Text(text)),
            Kind::Token(
                token @ Token {
                    class: Class::Identifier | Class::Number,
                    text,
                    ..
                },
            ) => {
                let command = F::letter_style(token, self.texts.get(text))?;
                Some(Piece::Letter(token, command, None))
            }
            Kind::Script {
                right_pairs: 1,
                left_pairs: 0,
            } => self.scripted_letter(id),
            Kind::UnderOver(_) => under_over::composed(self, id).map(Piece::Composed),
            _ => None,
        }
    }

    /// The letter that a `Script` node `id` carries a script on, when its
    /// base is a single-character token that a style command can share
    /// with the letters before it.
    fn scripted_letter(&self, id: NodeId) -> Option<Piece> {
        let mut parts = self.tree.children(id);
        let (base, below, above) = (parts.next()?, parts.next()?, parts.next()?);
        if self.is_blank(below) && self.is_blank(above) {
            return None;
        }
        let Kind::Token(
            token @ Token {
                class: Class::Identifier | Class::Number,
                text,
                ..
            },
        ) = self.tree.kind(base)
        else {
            return None;
        };
        let command = F::letter_style(token, self.texts.get(text))?;
        Some(Piece::Letter(token, command, Some(id)))
    }

    /// The item of its row that the writer is writing.
    pub fn item(&self) -> NodeId {
        self.item
    }

    /// The nodes directly before and after node `id` in its row, when
    /// the writer is writing it as an item of that row; none for a node
    /// written in any other position, such as a script, or at an end of
    /// its row.
    pub fn neighbours(&self, id: NodeId) -> (Option<NodeId>, Option<NodeId>) {
        if self.item != id {
            return (None, None);
        }
        let next = self.tree.end(id).max(id.saturating_add(1));
        (
            self.before,
            (next < self.tree.end(self.row)).then_some(next),
        )
    }

    /// Where node `id` stands among the items of its row as the output
    /// shows them, when the writer is writing it as an item of that row;
    /// none for a node written in any other position, such as a script.
    pub fn place(&self, id: NodeId) -> Option<Place> {
        if self.item != id {
            return None;
        }
        let last = self.tree.end(id) >= self.tree.end(self.row);
        if let Some(before) = self.before {
            let kind = self.tree.kind(before);
            if matches!(self.shows(kind), Shows::Item) {
                return Some(Place {
                    first: false,
                    last,
                    previous: Some((before, kind)),
                });
            }
        }
        // The item before shows nothing or space: the items before that
        // decide. The look carries on where the last one stopped.
        let scan = self.scan.get();
        let Scan {
            mut next,
            mut shown,
        } = if next_in_row(scan.next, self.row, id) {
            scan
        } else {
            Scan {
                next: self.row.saturating_add(1),
                shown: Shown::Nothing,
            }
        };
        while next < id {
            let kind = self.tree.kind(next);
            shown = match self.shows(kind) {
                Shows::Item => Shown::Item(next, kind),
                Shows::Space if matches!(shown, Shown::Nothing) => Shown::Space,
                Shows::Nothing | Shows::Space => shown,
            };
            next = self.tree.end(next).max(next.saturating_add(1));
        }
        self.scan.set(Scan { next, shown });
        Some(Place {
            first: matches!(shown, Shown::Nothing),
            last,
            previous: match shown {
                Shown::Item(previous, kind) => Some((previous, kind)),
                Shown::Nothing | Shown::Space => None,
            },
        })
    }

    /// What a node of `kind` shows between the items around it: nothing
    /// for an empty token, space for a space, a blank token or an
    /// invisible operator, and an item for anything else.
    fn shows(&self, kind: Kind) -> Shows {
        match kind {
            Kind::Token(Token { text, .. }) => {
                let text = self.texts.get(text);
                match text.as_bytes().first() {
                    None => Shows::Nothing,
                    Some(byte) if byte.is_ascii_graphic() => Shows::Item,
                    Some(_) => {
                        if text
                            .chars()
                            .all(|c| c.is_whitespace() || matches!(c, '\u{2061}'..='\u{2064}'))
                        {
                            Shows::Space
                        } else {
                            Shows::Item
                        }
                    }
                }
            }
            Kind::Space { .. } => Shows::Space,
            _ => Shows::Item,
        }
    }

    /// The arguments of a `Verbatim` node and the body of an environment:
    /// the table of rows that is its last child.
    pub fn verbatim_parts(&self, id: NodeId, verbatim: Verbatim) -> (Children<'a>, Option<NodeId>) {
        let tree = self.tree;
        let mut arguments = tree.children(id);
        let body = match verbatim.form {
            crate::tree::VerbatimForm::Environment => {
                let body = tree.children(id).last();
                if let Some(body) = body {
                    arguments = Children::until(tree, id, body);
                }
                body
            }
            crate::tree::VerbatimForm::Command => None,
        };
        (arguments, body)
    }

    /// Whether a table of this layout can be written as `cases`: at
    /// most two columns and no lines.
    pub fn is_cases_layout(&self, layout: u32) -> bool {
        let columns = self.tree.columns(layout);
        (1..=2).contains(&columns.len())
            && columns.iter().all(|column| column.line_after == Line::None)
            && self
                .tree
                .row_lines(layout)
                .iter()
                .all(|&line| line == Line::None)
    }

    /// The text of the delimiter token `id`: empty for a delimiter that a
    /// fence does not have.
    pub fn delimiter_text(&self, id: NodeId) -> &'a str {
        match self.tree.kind(id) {
            Kind::Token(token) => match self.texts.get(token.text) {
                // A fence is delimited by a vertical bar whichever
                // character the source used.
                "\u{2223}" => "|",
                "\u{2225}" => "\u{2016}",
                text => text,
            },
            _ => "",
        }
    }

    /// Accounts for the characters of the token `id` as written by a
    /// construct that has them built in, such as the parentheses of
    /// `\binom`.
    pub fn absorb(&mut self, id: NodeId) {
        if let Kind::Token(token) = self.tree.kind(id) {
            for (offset, _) in self.texts.get(token.text).char_indices() {
                self.ledger.written(token.text, offset);
            }
        }
    }

    /// Whether node `id` holds nothing to write: an empty row, or a token
    /// or text without characters.
    pub fn is_blank(&self, id: NodeId) -> bool {
        match self.tree.kind(id) {
            Kind::Row => self.tree.children(id).next().is_none(),
            Kind::Token(Token { text, .. }) | Kind::Text { text, .. } => {
                self.texts.get(text).is_empty()
            }
            _ => false,
        }
    }

    /// Whether the row `id` is written as one run of pieces, such as
    /// letters in one style command.
    pub fn is_one_run(&self, id: NodeId) -> bool {
        if !matches!(self.tree.kind(id), Kind::Row) {
            return false;
        }
        let mut items = self.tree.children(id);
        let Some(first) = items.next() else {
            return false;
        };
        self.run(first, self.tree.kind(first), items.clone())
            .is_some_and(|(len, run)| run.is_some() && items.nth(len - 1).is_none())
    }

    /// The item that node `id` stands for: itself, or the only item of a
    /// row that has no other that holds something, such as the one a
    /// function name and its application leave.
    #[inline]
    pub fn sole(&self, id: NodeId) -> NodeId {
        if self.tree.is_row(id) {
            self.sole_in_row(id)
        } else {
            id
        }
    }

    /// The item that row `id` stands for, as [`Writer::sole`] finds it.
    fn sole_in_row(&self, id: NodeId) -> NodeId {
        let mut id = id;
        while self.tree.is_row(id) {
            let tree = self.tree;
            let mut children = tree.children(id);
            let (Some(first), second) = (children.next(), children.next()) else {
                break;
            };
            if second.is_some() {
                let mut items = tree
                    .children(id)
                    .filter(|&item| !tree.writes_nothing(item, self.texts));
                let (Some(only), None) = (items.next(), items.next()) else {
                    break;
                };
                id = only;
            } else {
                id = first;
            }
        }
        id
    }

    /// Whether node `id` is a prime token, or a row of prime tokens: a
    /// script that is written as apostrophes.
    pub fn is_primes(&self, id: NodeId) -> bool {
        let is_prime = |id| match self.tree.kind(id) {
            Kind::Token(Token { text, .. }) => {
                let text = self.texts.get(text);
                !text.is_empty() && text.chars().all(|c| prime_count(c) > 0)
            }
            _ => false,
        };
        match self.tree.kind(id) {
            Kind::Row => {
                self.tree.children(id).next().is_some() && self.tree.children(id).all(is_prime)
            }
            _ => is_prime(id),
        }
    }

    /// Writes token `id` between the spaces that the format gives it.
    fn token(&mut self, id: NodeId, token: Token) {
        let text = self.texts.get(token.text);
        if text.is_empty() {
            return;
        }
        // Primes touch what they follow, however many one token holds.
        let primes = text.chars().all(|c| prime_count(c) > 0);
        let spacing = if primes {
            None
        } else {
            F::spacing(self, id, token, text)
        };
        let after_tight = std::mem::take(&mut self.tight);
        if let Some(operator) = spacing {
            if operator.space_before > 0 {
                if !after_tight {
                    self.pending_space = true;
                }
            } else if operator.properties.contains(OperatorProperties::SEPARATOR)
                && !self.starts_number(id, text)
            {
                // Punctuation touches the item before it, whatever space
                // that item asked for: `\dots,`.
                self.pending_space = false;
            }
        }
        F::token(self, id, token, text);
        self.tight = match token.class {
            Class::Operator(operator) => {
                let form = spacing.map_or(operator.form, |spaced| spaced.form);
                let prefix = form == Form::Prefix;
                let fence = operator.properties.contains(OperatorProperties::FENCE);
                (prefix || fence) && {
                    let forms = tables::forms(text);
                    (prefix && forms.is_sign())
                        || (fence && forms.has(Form::Prefix) && !forms.has(Form::Postfix))
                }
            }
            _ => false,
        };
        if token.class == Class::FunctionName && self.last != Last::ControlWord {
            self.last = Last::FunctionName;
        }
        if spacing.is_some_and(|o| o.space_after > 0) {
            self.pending_space = true;
        }
    }

    /// Whether the token `id`, of text `text`, is a decimal point that
    /// the digits of the number after it join, as `.5` is read.
    fn starts_number(&self, id: NodeId, text: &str) -> bool {
        text == "."
            && self
                .neighbours(id)
                .1
                .is_some_and(|next| match self.tree.kind(next) {
                    Kind::Token(Token {
                        class: Class::Number,
                        text,
                        ..
                    }) => self
                        .texts
                        .get(text)
                        .starts_with(|c: char| c.is_ascii_digit()),
                    _ => false,
                })
    }

    /// Writes the delimiter token at `id` of a fence on the side `side`
    /// (prefix for the opening one, postfix for the closing one), with no
    /// spaces of its own. An empty delimiter is not written.
    pub fn delimiter(&mut self, id: NodeId, side: Form) {
        let Kind::Token(mut token) = self.tree.kind(id) else {
            return;
        };
        let text = self.texts.get(token.text);
        if text.is_empty() {
            return;
        }
        if let Class::Operator(operator) = &mut token.class {
            operator.form = side;
        }
        if side == Form::Postfix {
            self.pending_space = false;
        }
        if text.chars().any(|c| prime_count(c) > 0) {
            // An apostrophe or a prime in a delimiter is a quotation mark,
            // which no item before it takes as a superscript.
            F::text(self, token.text, Variant::Normal);
        } else {
            F::token(self, id, token, text);
        }
        if side == Form::Prefix && matches!(self.last, Last::Char(character) if character != '<') {
            // No space follows an opening delimiter. A control word
            // still separates itself from a letter after it, and `<`
            // from a character that would make it a tag.
            self.last = Last::GroupStart;
        }
    }

    /// Drops the space asked for before the next item.
    pub fn no_space(&mut self) {
        self.pending_space = false;
    }

    /// Writes what `write` writes as a script, a limit or a root index.
    pub fn in_script(&mut self, write: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.in_script, true);
        write(self);
        self.in_script = outer;
    }

    /// Whether the writer is inside a script, a limit or a root index.
    pub fn is_in_script(&self) -> bool {
        self.in_script
    }

    /// Whether a space has been asked for and not yet written.
    pub fn is_space_asked(&self) -> bool {
        self.pending_space
    }

    /// Takes back the space asked for and not yet written, returning
    /// whether there was one. A script that attaches to its base takes
    /// the space the base's operator asked for, and asks for it again
    /// after the script.
    pub fn take_space(&mut self) -> bool {
        std::mem::take(&mut self.pending_space)
    }

    /// Says that the item the output ends with carries the scripts
    /// `held`, which the scripts just written gave it.
    pub fn hold(&mut self, held: Held) {
        self.held = held;
    }

    /// The scripts that the item the output ends with carries.
    pub fn held(&self) -> Held {
        self.held
    }

    /// Leaves the content of a node unwritten, and accounts for the
    /// characters of its tokens and text as hidden.
    pub fn hide(&mut self, id: NodeId) {
        for node in self.tree.subtree(id) {
            if let Kind::Token(Token { text, .. }) | Kind::Text { text, .. } = self.tree.kind(node)
            {
                self.ledger.removed("hidden-phantom", text, self.texts);
            }
        }
    }

    /// Accounts for the characters of the token or text at `id` as
    /// written, for a node that a command stands for as a whole.
    pub fn account(&mut self, id: NodeId) {
        if let Kind::Token(Token { text, .. }) | Kind::Text { text, .. } = self.tree.kind(id) {
            for (offset, _) in self.texts.get(text).char_indices() {
                self.ledger.written(text, offset);
            }
        }
    }

    /// Records the fallback `unsupported-notation` for each notation of
    /// the list `names` that no writer draws.
    pub fn record_undrawn(&mut self, names: TextRef) {
        let text = self.texts.get(names);
        let mut start = 0;
        for word in text.split(|c: char| c.is_ascii_whitespace()) {
            let end = start + word.len();
            if Notations::from_name(word).is_some() && !Notations::is_drawn(word) {
                self.fallbacks.push(Recorded {
                    code: FallbackCode::UnsupportedNotation,
                    detail: names.slice(start, end),
                });
            }
            start = end + 1;
        }
    }

    /// Asks for a space before the next item.
    pub fn ask_space(&mut self) {
        self.pending_space = true;
    }

    /// Whether node `id` is an operator token that starts with a
    /// relation character.
    pub fn starts_relation(&self, id: NodeId) -> bool {
        matches!(self.tree.kind(id), Kind::Token(Token { class: Class::Operator(_), text, .. })
            if self.texts.get(text).as_bytes().first().is_some_and(|&byte| is_relation_character(byte)))
    }

    /// Whether operator text that starts with a relation character
    /// follows a token that ends in one, node `id` being the operator.
    /// Relation characters in a row read as one relation, as TeX sets
    /// them, so they are written as one, as `:=`.
    pub fn follows_relation(&self, id: NodeId, text: &str) -> bool {
        text.as_bytes()
            .first()
            .is_some_and(|&byte| is_relation_character(byte))
            && self.after_relation(id)
    }

    /// Whether the item before node `id` is a token that ends in a
    /// relation character.
    fn after_relation(&self, id: NodeId) -> bool {
        self.neighbours(id).0.is_some_and(|before| {
            matches!(self.tree.kind(before), Kind::Token(Token { text, .. })
                if self.texts.get(text).as_bytes().last().is_some_and(|&byte| is_relation_character(byte)))
        })
    }

    /// The spacing of operator `operator`, of text `text`, at node `id`.
    /// Relation characters in a row are written as one relation, as
    /// `:=`: no space between them, and a colon that starts them takes
    /// the spacing of `:=`.
    #[inline]
    pub fn relation_spacing(&self, id: NodeId, text: &str, operator: Operator) -> Operator {
        if text
            .as_bytes()
            .first()
            .is_some_and(|&byte| is_relation_character(byte))
        {
            self.relation_run_spacing(id, text, operator)
        } else {
            operator
        }
    }

    #[cold]
    fn relation_run_spacing(&self, id: NodeId, text: &str, operator: Operator) -> Operator {
        let before = self.after_relation(id);
        let after = self
            .neighbours(id)
            .1
            .is_some_and(|next| self.starts_relation(next));
        let mut spaced = if text == ":" && after {
            tables::dictionary_operator(":=", Form::Infix)
        } else {
            operator
        };
        if before {
            spaced.space_before = 0;
        }
        if after {
            spaced.space_after = 0;
        }
        spaced
    }

    /// The last character written, unless the output is empty or at the
    /// start of a group, or ends with a control word or a function name.
    pub fn last_char(&self) -> Option<char> {
        match self.last {
            Last::Char(character) => Some(character),
            Last::GroupStart | Last::ControlWord | Last::FunctionName | Last::RowStart => None,
        }
    }

    /// Whether the output so far ends with a letter, a digit or a function
    /// name.
    pub fn after_alphanumeric(&self) -> bool {
        match self.last {
            Last::FunctionName => true,
            Last::Char(character) => character.is_alphanumeric(),
            Last::GroupStart | Last::ControlWord | Last::RowStart => false,
        }
    }

    /// Withdraws the space asked for, so that the next item touches the
    /// output so far.
    pub fn cancel_space(&mut self) {
        self.pending_space = false;
    }

    /// Whether the output so far ends with a control word.
    pub fn after_control_word(&self) -> bool {
        self.last == Last::ControlWord
    }

    /// Writes the space asked for between items, and the spaces that keep
    /// a control word from running into a letter or digit and `<` from
    /// looking like the start of a tag.
    ///
    /// Whatever comes next starts a new item, which carries no scripts,
    /// except an apostrophe: TeX reads it as a prime, a superscript of
    /// the item before it, so it keeps that item's subscript. After an
    /// item with another superscript it follows an empty group, which
    /// carries it instead.
    fn separate(&mut self, next: char) {
        let held = std::mem::take(&mut self.held);
        let space = match self.last {
            // A control space is a space already.
            Last::GroupStart | Last::Char(' ') => false,
            Last::ControlWord => self.pending_space || next.is_ascii_alphanumeric(),
            Last::FunctionName => self.pending_space || next.is_alphanumeric(),
            Last::Char('<') => self.pending_space || starts_tag(next),
            Last::Char(_) | Last::RowStart => self.pending_space,
        } || (F::SEPARATES_PAIRS
            && matches!(next, '=' | '>' | '-')
            && matches!(self.last, Last::Char(last) if tables::forms_pair(last, next)));
        if space {
            self.out.push(' ');
        }
        self.pending_space = false;
        if next == '\'' {
            if held.superscript == Superscript::Other {
                self.out.push_str("{}");
            } else {
                self.held.subscript = held.subscript;
            }
        }
    }

    /// Says that the output ends with the row separator `\\` or with
    /// `\begin{…}`, where LaTeX reads an optional argument and `\\` a
    /// star. A `[` or `*` that comes next is written in braces, so that it
    /// is not taken for the start of that argument or for the star.
    pub fn row_start(&mut self) {
        self.last = Last::RowStart;
    }

    /// Writes one character as an item.
    pub fn char(&mut self, character: char) {
        let guarded = self.last == Last::RowStart && matches!(character, '[' | '*');
        self.separate(character);
        if guarded {
            self.out.push('{');
            self.out.push(character);
            self.out.push('}');
            self.last = Last::Char('}');
        } else {
            self.out.push(character);
            self.last = Last::Char(character);
        }
        if character == '\'' {
            self.held.superscript = Superscript::Primes;
        }
    }

    /// Writes a character exactly where the output stands, with no space
    /// before it.
    pub fn char_in_place(&mut self, character: char) {
        self.held = Held::default();
        self.out.push(character);
        self.last = Last::Char(character);
    }

    /// Writes a command: a control word such as `\alpha`, a control
    /// symbol such as `\%`, or a short fixed sequence such as `{,}`.
    pub fn command(&mut self, command: &str) {
        let Some(first) = command.chars().next() else {
            return;
        };
        self.separate(first);
        self.out.push_str(command);
        self.last = if ends_with_control_word(command) {
            Last::ControlWord
        } else {
            command.chars().next_back().map_or(self.last, Last::Char)
        };
        if command.ends_with('\'') {
            self.held.superscript = Superscript::Primes;
        }
    }

    /// Writes the control word `\\name`.
    pub fn control_word(&mut self, name: &str) {
        self.separate('\\');
        self.out.push('\\');
        self.out.push_str(name);
        self.last = Last::ControlWord;
    }

    pub fn open_group(&mut self) {
        self.separate('{');
        self.out.push('{');
        self.pending_space = false;
        self.last = Last::GroupStart;
    }

    pub fn close_group(&mut self) {
        self.close_delimiter('}');
    }

    /// Writes an opening delimiter that starts a group of its own: no
    /// space follows it.
    pub fn open_delimiter(&mut self, delimiter: char) {
        self.separate(delimiter);
        self.out.push(delimiter);
        self.pending_space = false;
        self.last = Last::GroupStart;
    }

    /// Writes a closing delimiter with no space before it.
    pub fn close_delimiter(&mut self, delimiter: char) {
        self.held = Held::default();
        self.pending_space = false;
        self.out.push(delimiter);
        self.last = Last::Char(delimiter);
    }
}

/// The number of apostrophes that write a prime character, or 0 for any
/// other character. The apostrophe and the right single quotation mark
/// are a prime as well: authors and producers type them for one.
pub fn prime_count(character: char) -> usize {
    match character {
        '\'' | '\u{2019}' | '\u{2032}' => 1,
        '\u{2033}' => 2,
        '\u{2034}' => 3,
        '\u{2057}' => 4,
        _ => 0,
    }
}

/// Whether a command ends with a control word, such as `\\alpha` or
/// `{}^\\circ`, which a following letter would extend.
fn ends_with_control_word(command: &str) -> bool {
    let name = command.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    name.len() < command.len() && name.ends_with('\\')
}

/// Whether a character after `<` would make the pair look like a markup
/// tag: a letter, `/`, `!` or `?`.
pub fn starts_tag(next: char) -> bool {
    next.is_alphabetic() || matches!(next, '/' | '!' | '?')
}

/// Whether text contains a sequence that looks like a raw tag.
pub fn has_raw_tag(text: &str) -> bool {
    text.chars()
        .zip(text.chars().skip(1))
        .any(|(first, next)| first == '<' && starts_tag(next))
}

/// Makes the output from `start` on safe to place in markup, whatever
/// the source gave: `separator` follows each `<` that would start a raw
/// tag, and characters that never reach the output are removed. Text
/// that a writer copies from the source as it stands, such as the name
/// of an environment the reader does not know, can hold either. Output
/// without them is left as it is, without a copy.
pub fn guard(out: &mut String, start: usize, separator: &str) {
    let Some(tail) = out.get(start..) else {
        return;
    };
    let bytes = tail.as_bytes();
    let mut at = 0;
    let first = loop {
        let Some(found) = bytes
            .get(at..)
            .and_then(|rest| rest.iter().position(|byte| is_lead(*byte)))
        else {
            return;
        };
        at += found;
        if needs_guard(tail, at) {
            break at;
        }
        at += 1;
    };
    let rest = out.split_off(start + first);
    for character in rest.chars() {
        if tables::is_left_out(character) {
            continue;
        }
        if starts_tag(character) && out.ends_with('<') {
            out.push_str(separator);
        }
        out.push(character);
    }
}

/// Whether a byte may begin a character that [`guard`] changes: `<`, a
/// C0 control, and the first byte of each UTF-8 sequence whose range
/// holds a control or a character left out of the output. The bytes of
/// most output, including mathematical symbols and letters, are not.
const fn is_lead(byte: u8) -> bool {
    // U+0080–U+00BF, U+0340–U+037F, U+0600–U+063F, U+1000–U+1FFF,
    // U+2000–U+2FFF, U+E000–U+FFFF, U+10000–U+3FFFF and
    // U+C0000–U+10FFFF.
    matches!(
        byte,
        0x00..=0x1f
            | b'<'
            | 0x7f
            | 0xc2
            | 0xcd
            | 0xd8
            | 0xe1
            | 0xe2
            | 0xee
            | 0xef
            | 0xf0
            | 0xf3
            | 0xf4
    )
}

/// Whether the character at byte `at` of `text` is one that [`guard`]
/// changes: a character left out of the output, or a `<` that would
/// start a raw tag.
fn needs_guard(text: &str, at: usize) -> bool {
    let mut characters = text.get(at..).unwrap_or_default().chars();
    characters.next().is_some_and(|character| {
        tables::is_left_out(character)
            || (character == '<' && characters.next().is_some_and(starts_tag))
    })
}

/// Whether a byte is a character that joins the relation characters
/// beside it into one relation.
fn is_relation_character(byte: u8) -> bool {
    matches!(byte, b':' | b'<' | b'=' | b'>')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guard_looks_at_every_character_it_changes() {
        let mut buffer = [0; 4];
        for character in (0..=0x10_ffff).filter_map(char::from_u32) {
            if character == '<' || tables::is_left_out(character) {
                let bytes = character.encode_utf8(&mut buffer).as_bytes();
                assert!(bytes.first().copied().is_some_and(is_lead), "{character:?}");
            }
        }
    }

    #[test]
    fn the_guard_breaks_tags_and_removes_left_out_characters() {
        let mut out = String::from("<b>x");
        guard(&mut out, 1, "{}");
        assert_eq!(out, "<b>x");
        guard(&mut out, 0, "{}");
        assert_eq!(out, "<{}b>x");
        let mut out = String::from("a\u{1}<\u{feff}/c\u{2264}<");
        guard(&mut out, 0, " ");
        assert_eq!(out, "a< /c\u{2264}<");
    }
}
