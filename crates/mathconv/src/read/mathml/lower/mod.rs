//! Lowering: the MathML tree into the math tree, with every MathML
//! default settled.
//!
//! `element` dispatches each element name to the function of its family,
//! one file per family. A family function lowers the element into one
//! node of the math tree, or into the rows and unknown content of this
//! module.
//!
//! Rows come out flat: a row that stands as an item of another row adds
//! its items to that row, and a row of one item in a place where any node
//! may stand is that item. The forms of the operators are then those the
//! flattened markup gives them.

mod content;
mod fence;
mod fraction;
mod root;
mod script;
mod style;
mod table;
mod token;
mod under_over;
mod verbatim;

use super::annotation::{self, Formula};
use super::names::Name;
use super::parse::{Document, Element, ItemData, Text};
use crate::ledger::Ledger;
use crate::markup::unknown_references;
use crate::read::Build;
use crate::tables;
use crate::tables::is_left_out;
use crate::tree::{
    Class, Kind, NodeId, Position, Slot, Style, TextRef, Texts, Token, Tree, Variant,
};
use crate::{FallbackCode, Recorded};
use fence::Separators;
pub use style::{RootStyle, root_style};
pub use table::ColumnFacts;

/// Elements nested deeper than this are replaced by their text. The bound
/// keeps every later stage within a known amount of stack.
pub const MAX_DEPTH: u32 = 256;

/// Lowers the root `math` element of `document` through `build`. Tables
/// keep the labels of their rows when `labels` says so.
pub fn lower(
    input: &str,
    document: &Document,
    build: Build<'_>,
    columns: &mut Vec<ColumnFacts>,
    whole_display: &mut Vec<u32>,
    root_style: RootStyle,
    labels: bool,
) {
    let Build {
        tree,
        scratch,
        fallbacks,
        ledger,
    } = build;
    let mut lowering = Lowering {
        input,
        document,
        tree,
        scratch,
        fallbacks,
        ledger,
        columns,
        whole_display,
        labels,
        unknown_depth: 0,
        inherited: Inherited::default(),
        spliced: false,
        joined: false,
        trailing: content::Trailing::Nothing,
    };
    match document.root() {
        Some(root) => {
            lowering.find_whole_display(root, root_style.block);
            match root_style.math_style {
                // A math style on the `math` element is the whole formula's.
                Some(math_style) => {
                    let row = lowering.open_row(Kind::Row, Slot::Row);
                    let style = lowering.tree.open(Kind::Style(Style {
                        math_style: Some(math_style),
                        colour: TextRef::EMPTY,
                    }));
                    lowering.element(root, 0, Position::ALONE, Slot::Fixed);
                    lowering.tree.close(style);
                    lowering.close_row(row);
                }
                None => lowering.element(root, 0, Position::ALONE, Slot::Row),
            }
        }
        None => {
            lowering.tree.leaf(Kind::Row);
        }
    }
}

/// Settings that an element passes down to the elements inside it.
#[derive(Clone, Copy, Debug, Default)]
struct Inherited {
    /// The letter style of tokens without a `mathvariant` of their own.
    variant: Option<Variant>,
    /// Whether an `mstyle` that sets the whole formula in display style,
    /// read without that style, holds the element. Its operators'
    /// `movablelimits="false"` only restates what display style does.
    whole_display: bool,
}

/// One element to lower, with where it stands.
#[derive(Clone, Copy)]
struct At {
    id: u32,
    element: Element,
    /// The nesting depth of the element.
    depth: u32,
    /// Where it stands among the items of its row.
    position: Position,
    /// The slot its node stands in.
    slot: Slot,
}

struct Lowering<'a> {
    input: &'a str,
    document: &'a Document,
    tree: &'a mut Tree,
    scratch: &'a mut String,
    fallbacks: &'a mut Vec<Recorded>,
    ledger: &'a mut Ledger,
    /// The measures of the columns of the table being lowered.
    columns: &'a mut Vec<ColumnFacts>,
    /// The `mstyle` elements that set the whole inline formula in display
    /// style, which it is read without.
    whole_display: &'a mut Vec<u32>,
    /// Whether tables keep the labels of their rows.
    labels: bool,
    /// The number of `Unknown` nodes open around the current element.
    unknown_depth: u32,
    inherited: Inherited,
    /// Whether a row has added its items to the row being built.
    spliced: bool,
    /// Whether the element lowered last was a row that added its items
    /// to the row around it.
    joined: bool,
    /// Whether factors of a product follow the content element being
    /// lowered, which decides whether a function writes its argument
    /// without parentheses.
    trailing: content::Trailing,
}

/// A row or unknown content being lowered: its node, or none when it is
/// a row that adds its items to the row around it.
#[derive(Clone, Copy)]
struct OpenRow {
    node: Option<NodeId>,
    slot: Slot,
    /// Whether rows were spliced into the row around this one.
    outer_spliced: bool,
}

impl Lowering<'_> {
    fn texts(&self) -> Texts<'_> {
        Texts {
            input: self.input,
            scratch: self.scratch,
        }
    }

    /// Appends a node without children, entering the characters of a
    /// token or text in the ledger.
    fn leaf(&mut self, kind: Kind) -> NodeId {
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        if let Kind::Token(Token { text, .. }) | Kind::Text { text, .. } = kind {
            self.ledger.enter(text, texts);
        }
        self.tree.text_leaf(kind, texts)
    }

    /// Replaces the kind of node `id`, whose children stay.
    fn replace(&mut self, id: NodeId, kind: Kind) {
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        self.tree.replace(id, kind, texts);
    }

    /// Lowers one element at nesting `depth` into `slot`. `position` is where
    /// it stands among the items of its row.
    fn element(&mut self, id: u32, depth: u32, position: Position, slot: Slot) {
        let Some(element) = self.document.element(id) else {
            self.empty_row(slot);
            return;
        };
        if depth > MAX_DEPTH {
            self.depth_limited(id, element);
            return;
        }
        let at = At {
            id,
            element,
            depth,
            position,
            slot,
        };
        match element.name {
            Name::Mrow | Name::Mtext
                if element.has_attributes()
                    && self.is_latex_class(element)
                    && self.verbatim(at) => {}
            Name::Mfrac
            | Name::Msub
            | Name::Msup
            | Name::Msubsup
            | Name::Mmultiscripts
            | Name::Munder
            | Name::Mover
            | Name::Munderover
            | Name::Msqrt
            | Name::Mroot
                if element.has_attributes() && self.styled_element(at) => {}
            Name::Mrow
                if let Some((first, tail)) = self.operator_ends(id)
                    && self.delimited_row(at, first, tail) => {}
            Name::Math | Name::Mrow => self.row_node(id, depth, slot),
            Name::Semantics => match annotation::formula(self.document, id, self.texts()) {
                Formula::Element(child) => self.element(child, depth + 1, position, slot),
                Formula::ChildrenOf(annotation) => self.row_node(annotation, depth + 1, slot),
                Formula::Nothing => self.empty_row(slot),
            },
            Name::Annotation | Name::AnnotationXml => self.empty_row(slot),
            Name::Mi | Name::Mn | Name::Mo | Name::Mtext | Name::Ms => self.token(at),
            Name::Msub
            | Name::Msup
            | Name::Msubsup
            | Name::Mmultiscripts
            | Name::Mprescripts
            | Name::None => self.script(at),
            Name::Munder | Name::Mover | Name::Munderover => self.under_over(at),
            Name::Mfrac => self.fraction(at),
            Name::Msqrt | Name::Mroot => self.root(at),
            Name::Mfenced => self.fence(at),
            Name::Mtable
            | Name::Mtr
            | Name::Mlabeledtr
            | Name::Mtd
            | Name::Maligngroup
            | Name::Malignmark => self.table(at),
            Name::Mstyle
            | Name::Mpadded
            | Name::Mphantom
            | Name::Merror
            | Name::Maction
            | Name::Menclose
            | Name::Mspace
            | Name::Mglyph => self.style(at),
            Name::Content(content) => self.content(at, content),
            Name::ElementaryMath => self.unknown(at, FallbackCode::ElementaryMath),
            Name::Other => self.unknown(at, FallbackCode::UnknownElement),
        }
    }

    /// Lowers the items inside an element as a row in `slot`.
    fn row_node(&mut self, parent: u32, depth: u32, slot: Slot) {
        let row = self.open_row(Kind::Row, slot);
        self.row(parent, depth, None);
        self.close_row(row);
    }

    /// Lowers an empty row in `slot`.
    fn empty_row(&mut self, slot: Slot) {
        let row = self.open_row(Kind::Row, slot);
        self.close_row(row);
    }

    /// Starts a row-like node of `kind`, a `Row` or `Unknown`, in `slot`.
    /// A row that is an item of another row gets no node: its items join
    /// that row.
    fn open_row(&mut self, kind: Kind, slot: Slot) -> OpenRow {
        if kind == Kind::Row && slot == Slot::Item {
            return OpenRow {
                node: None,
                slot,
                outer_spliced: self.spliced,
            };
        }
        OpenRow {
            node: Some(self.tree.open(kind)),
            slot,
            outer_spliced: std::mem::take(&mut self.spliced),
        }
    }

    /// Ends a row started with [`Self::open_row`]. The operators of a row
    /// that other rows added their items to take the forms of their new
    /// positions. A row of one item in a fixed slot is replaced by that
    /// item, which then stands at the row's index; returns that index.
    fn close_row(&mut self, row: OpenRow) -> Option<NodeId> {
        let Some(node) = row.node else {
            self.spliced = true;
            self.joined = true;
            return None;
        };
        self.joined = false;
        self.tree.close(node);
        if std::mem::replace(&mut self.spliced, row.outer_spliced) {
            let texts = Texts {
                input: self.input,
                scratch: self.scratch,
            };
            self.tree.settle_forms(node, texts);
        }
        if row.slot == Slot::Fixed && self.tree.is_row(node) && self.tree.has_one_child(node) {
            self.tree.unwrap(node);
            return Some(node);
        }
        None
    }

    /// Lowers the items inside an element as the children of the node
    /// being built, with a separator token between each element and the
    /// ones before it when `separators` is given.
    fn row(&mut self, parent: u32, depth: u32, separators: Option<Separators>) {
        let document = self.document;
        self.items(document.children(parent), depth, separators);
    }

    /// Lowers items, given by their indices, as the children of the node
    /// being built, `depth` being the depth of the element they stand in.
    fn items(
        &mut self,
        ids: impl Iterator<Item = u32>,
        depth: u32,
        mut separators: Option<Separators>,
    ) {
        let mut items = RowItems::default();
        let mut after_operator = false;
        let mut ids = ids.peekable();
        while let Some(child) = ids.next() {
            match self.document.item(child) {
                Some(ItemData::Element(element))
                    if element.name == Name::Mtext
                        && self.is_digit_group_comma(child, &items, ids.peek().copied()) =>
                {
                    // A comma that text sets between two numbers is the
                    // separator of their digits, as inside one number.
                    let start = self.scratch.len();
                    self.scratch.push(',');
                    let text = TextRef::scratch(start, self.scratch.len());
                    let id = self.leaf(Kind::Token(Token {
                        class: Class::Number,
                        text,
                        variant: Variant::Normal,
                    }));
                    items.add(None, Some(id));
                }
                Some(ItemData::Element(element))
                    if element.name == Name::Mo && self.join_assignment(&items, child) => {}
                Some(ItemData::Element(element)) if !is_dropped(element.name) => {
                    // An operator that takes operands already separates
                    // them from the items next to it.
                    let (closes_before, closes_after) = if separators.is_some() {
                        self.operator_binds(child)
                    } else {
                        (false, false)
                    };
                    if items.count > 0
                        && !closes_before
                        && !after_operator
                        && let Some(separators) = separators.as_mut()
                    {
                        self.separator(separators, &mut items);
                    }
                    after_operator = closes_after;
                    let start = self.tree.next_id();
                    self.element(child, depth + 1, items.position(), Slot::Item);
                    // The items of a row that joined this one are not
                    // operators of this row before it is settled.
                    let joined = std::mem::take(&mut self.joined);
                    let operator = if joined || !self.is_operator(start) {
                        None
                    } else {
                        self.operator_element(child).map(|(_, mo)| OperatorItem {
                            id: start,
                            element: Some(mo),
                        })
                    };
                    // The items of a row that joined this one are settled
                    // with the row.
                    let visible = self.tree.next_id() > start
                        && (joined
                            || !matches!(
                                element.name,
                                Name::Mo | Name::Mspace | Name::Semantics | Name::Maction
                            )
                            || !self.tree.is_invisible(start, self.texts()));
                    items.add(operator, visible.then_some(start));
                }
                Some(ItemData::Text(text)) => {
                    self.record_unknown_entities(text);
                    self.char_tokens(text.decoded, &mut items);
                }
                _ => {}
            }
        }
        self.settle_forms(&items);
    }

    /// Joins the `mo` element `child` to the operator before it when they
    /// are a colon and an equals sign, in either order, which the
    /// dictionary lists as the one operator `:=` (and `=:` by the same
    /// rule). The operator before it becomes the joined one and `child`
    /// is not lowered. Returns whether it did.
    fn join_assignment(&mut self, items: &RowItems, child: u32) -> bool {
        let Some(last) = items.last else {
            return false;
        };
        let Kind::Token(token) = self.tree.kind(last.id) else {
            return false;
        };
        let wanted = match self.texts().get(token.text) {
            ":" => "=",
            "=" => ":",
            _ => return false,
        };
        let text = self.joined_text(child);
        if self.texts().get(text).trim_matches(is_whitespace) != wanted {
            return false;
        }
        let Class::Operator(operator) = token.class else {
            return false;
        };
        let first = self.texts().get(token.text) == ":";
        let start = self.scratch.len();
        self.scratch.push_str(if first { ":=" } else { "=:" });
        let joined = TextRef::scratch(start, self.scratch.len());
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        self.ledger
            .removed("joined-assignment-signs", token.text, texts);
        self.ledger.enter(joined, texts);
        let operator = tables::dictionary_operator(self.texts().get(joined), operator.form);
        self.replace(
            last.id,
            Kind::Token(Token {
                class: Class::Operator(operator),
                text: joined,
                ..token
            }),
        );
        true
    }

    /// Whether the `mtext` element `child` is a comma between a number
    /// before it and an `mn` element `next` after it.
    fn is_digit_group_comma(&mut self, child: u32, items: &RowItems, next: Option<u32>) -> bool {
        let text = self.joined_text(child);
        self.texts().get(text).trim_matches(is_whitespace) == ","
            && items.previous.is_some_and(|previous| {
                matches!(
                    self.tree.kind(previous),
                    Kind::Token(Token {
                        class: Class::Number,
                        ..
                    })
                )
            })
            && next
                .and_then(|next| self.document.element(next))
                .is_some_and(|next| next.name == Name::Mn)
    }

    /// Lowers loose text as one token per character: digits are numbers,
    /// letters are identifiers, space characters are spaces, other
    /// characters are operators, and whitespace is dropped. A styled letter becomes its plain letter in
    /// its variant.
    fn char_tokens(&mut self, text: TextRef, items: &mut RowItems) {
        // Most loose text is the whitespace that indents markup.
        if self.texts().get(text).chars().all(is_whitespace) {
            return;
        }
        let mut position = text.start();
        while let Some(character) = self.char_at(text, position) {
            let offset = position - text.start();
            let piece = text.slice(offset, offset + character.len_utf8());
            position += character.len_utf8();
            if is_whitespace(character) {
                continue;
            }
            if is_left_out(character) {
                self.ledger.left_out("dropped-characters", character);
                continue;
            }
            // A space character is the space it stands for, and a degree
            // sign a script, as in an `mo`.
            if let Some(width) = tables::space_character_width(character) {
                self.ledger.left_out("space-characters", character);
                self.tree.leaf(Kind::Space { width });
                items.add(None, None);
                continue;
            }
            if character == '\u{b0}' {
                let id = self.tree.next_id();
                crate::read::degree_sign(self.tree, self.input, self.scratch, self.ledger);
                items.add(None, Some(id));
                continue;
            }
            let (piece, class, variant) =
                if let Some((plain, variant)) = tables::plain_letter(character) {
                    let start = self.scratch.len();
                    self.scratch.push(plain);
                    let class = if plain.is_numeric() {
                        Class::Number
                    } else {
                        Class::Identifier
                    };
                    (TextRef::scratch(start, self.scratch.len()), class, variant)
                } else if character.is_numeric() {
                    (piece, Class::Number, Variant::Normal)
                } else if character.is_alphabetic() {
                    (piece, Class::Identifier, Variant::Italic)
                } else {
                    let mut buffer = [0; 4];
                    let text = character.encode_utf8(&mut buffer);
                    let form = self.tree.form_at(items.position(), text, self.texts());
                    let operator = tables::dictionary_operator(text, form);
                    (piece, Class::Operator(operator), Variant::Normal)
                };
            let id = self.leaf(Kind::Token(Token {
                class,
                text: piece,
                variant,
            }));
            let operator =
                matches!(class, Class::Operator(_)).then_some(OperatorItem { id, element: None });
            let visible = operator.is_none() || !self.tree.is_invisible(id, self.texts());
            items.add(operator, visible.then_some(id));
        }
    }

    /// The `mo` element that an element lowers to: the element itself, or
    /// the formula of a `semantics` element.
    fn operator_element(&self, mut id: u32) -> Option<(u32, Element)> {
        loop {
            let element = self.document.element(id)?;
            match self.reinterpreted(id, element).name {
                Name::Mo => return Some((id, element)),
                Name::Semantics => match annotation::formula(self.document, id, self.texts()) {
                    Formula::Element(child) => id = child,
                    _ => return None,
                },
                Name::Maction => id = self.selected_child(id)?,
                _ => return None,
            }
        }
    }

    /// Whether the item lowered at node `id` is an operator token.
    fn is_operator(&self, id: NodeId) -> bool {
        matches!(
            self.tree.kind(id),
            Kind::Token(Token {
                class: Class::Operator(_),
                ..
            })
        )
    }

    /// Gives the operators at the ends of a finished row their forms: the
    /// only item of a row is infix, and the last of several postfix.
    fn settle_forms(&mut self, items: &RowItems) {
        let Some(item) = items.last else {
            return;
        };
        let Kind::Token(token) = self.tree.kind(item.id) else {
            return;
        };
        let position = Position {
            index: items.count.saturating_sub(1),
            count: items.count,
            previous: items.previous,
        };
        let operator = match item.element {
            Some(element) => self.operator(element, token.text, position),
            None => tables::dictionary_operator(
                self.texts().get(token.text),
                self.tree
                    .form_at(position, self.texts().get(token.text), self.texts()),
            ),
        };
        self.replace(
            item.id,
            Kind::Token(Token {
                class: Class::Operator(operator),
                ..token
            }),
        );
    }

    /// Lowers a layout element whose node has exactly `count` children,
    /// one per operand of the element: a node of `kind` holding them.
    ///
    /// Missing operands are empty rows. Operands beyond `count` follow the
    /// node as items of a row, and either case records `child-count`.
    fn operands(&mut self, at: At, kind: Kind, count: usize) -> NodeId {
        self.operands_with_empty(at, kind, count, count)
    }

    /// Like [`Self::operands`], with an empty row at child index `empty`
    /// that takes no operand, as the missing script of `msub` is.
    /// Returns the node of `kind`.
    fn operands_with_empty(&mut self, at: At, kind: Kind, count: usize, empty: usize) -> NodeId {
        let expected = count - usize::from(empty < count);
        let document = self.document;
        let found = document
            .children(at.id)
            .filter(|&child| self.is_operand(child))
            .count();
        // Beside the operands of an under or over, space and invisible
        // operators, which some producers write there, only widen or
        // separate: they are no operands.
        let skips_spacing = found > expected
            && matches!(
                at.element.name,
                Name::Munder | Name::Mover | Name::Munderover
            );
        let is_operand = |lowering: &Self, child| {
            lowering.is_operand(child) && !(skips_spacing && lowering.is_spacing(child))
        };
        let found = if skips_spacing {
            document
                .children(at.id)
                .filter(|&child| is_operand(self, child))
                .count()
        } else {
            found
        };
        if found != expected {
            self.fallbacks.push(Recorded {
                code: FallbackCode::ChildCount,
                detail: at.element.local_name,
            });
        }
        let wrapper = (found > expected).then(|| self.open_row(Kind::Row, at.slot));
        let node = self.tree.open(kind);
        let mut children = document.children(at.id);
        for index in 0..count {
            let child = if index == empty {
                None
            } else {
                children.find(|&child| is_operand(self, child))
            };
            match child {
                Some(child) => self.operand(child, at.depth + 1, Slot::Fixed),
                None => {
                    self.tree.leaf(Kind::Row);
                }
            }
        }
        self.tree.close(node);
        while let Some(child) = children.find(|&child| is_operand(self, child)) {
            self.operand(child, at.depth + 1, Slot::Item);
            self.joined = false;
        }
        // Extra operands that hold nothing leave the node alone in the
        // row, which it then replaces.
        wrapper
            .and_then(|wrapper| self.close_row(wrapper))
            .unwrap_or(node)
    }

    fn next_operand(&self, children: &mut impl Iterator<Item = u32>) -> Option<u32> {
        children.find(|&child| self.is_operand(child))
    }

    /// Whether a child of a layout element is an operand: an element, or
    /// text that is not only whitespace. Annotations outside `semantics`
    /// are not.
    fn is_operand(&self, child: u32) -> bool {
        match self.document.item(child) {
            Some(ItemData::Element(element)) => !is_dropped(element.name),
            Some(ItemData::Text(text)) => self
                .texts()
                .get(text.decoded)
                .chars()
                .any(|character| !is_whitespace(character)),
            None => false,
        }
    }

    /// Whether a child is an `mspace`, or an `mo` that holds invisible
    /// operators only.
    fn is_spacing(&self, child: u32) -> bool {
        match self.document.element(child).map(|element| element.name) {
            Some(Name::Mspace) => true,
            Some(Name::Mo) => {
                let mut texts = self.document.texts_inside(child).peekable();
                texts.peek().is_some()
                    && texts
                        .all(|text| tables::is_invisible_operator(self.texts().get(text.decoded)))
            }
            _ => false,
        }
    }

    /// Lowers one operand of a layout element as one node in `slot`.
    /// Loose text becomes a row of tokens.
    fn operand(&mut self, child: u32, depth: u32, slot: Slot) {
        match self.document.item(child) {
            Some(ItemData::Text(text)) => {
                self.record_unknown_entities(text);
                let row = self.open_row(Kind::Row, slot);
                let mut items = RowItems::default();
                self.char_tokens(text.decoded, &mut items);
                self.settle_forms(&items);
                self.close_row(row);
            }
            _ => self.element(child, depth, Position::ALONE, slot),
        }
    }

    fn unknown(&mut self, at: At, code: FallbackCode) {
        let unknown = self.open_unknown(code, at.element);
        self.row(at.id, at.depth, None);
        self.close_unknown(unknown);
    }

    /// Opens an `Unknown` node. Only the outermost `Unknown` of a nested
    /// group records a fallback.
    fn open_unknown(&mut self, code: FallbackCode, element: Element) -> OpenRow {
        if self.unknown_depth == 0 {
            self.fallbacks.push(Recorded {
                code,
                detail: element.local_name,
            });
        }
        self.unknown_depth += 1;
        self.open_row(Kind::Unknown, Slot::Item)
    }

    fn close_unknown(&mut self, unknown: OpenRow) {
        self.unknown_depth -= 1;
        self.close_row(unknown);
    }

    /// Replaces an element nested too deep by one `Unknown` node holding
    /// the characters of its text.
    fn depth_limited(&mut self, id: u32, element: Element) {
        let unknown = self.open_unknown(FallbackCode::DepthLimit, element);
        let mut items = RowItems::default();
        for text in self.document.texts_inside(id) {
            self.record_unknown_entities(text);
            self.char_tokens(text.decoded, &mut items);
        }
        self.settle_forms(&items);
        self.close_unknown(unknown);
    }

    /// Records each reference in the text that names no character.
    fn record_unknown_entities(&mut self, text: Text) {
        if !text.unknown_entities {
            return;
        }
        let raw = self
            .input
            .get(text.raw.start()..text.raw.end())
            .unwrap_or("");
        let fallbacks = &mut *self.fallbacks;
        unknown_references(raw, |start, end| {
            fallbacks.push(Recorded {
                code: FallbackCode::UnknownEntity,
                detail: text.raw.slice(start, end),
            });
        });
    }
}

/// The items of a row while it is lowered. The form of an operator
/// follows from its position: the first of several items is prefix, the
/// last postfix, any other infix. The last item and the number of items
/// are known only at the end of the row, so the operators at the ends
/// are settled then.
#[derive(Default)]
struct RowItems {
    count: usize,
    last: Option<OperatorItem>,
    /// The last item that is not invisible.
    previous: Option<NodeId>,
}

/// An operator token that is an item of a row.
#[derive(Clone, Copy)]
struct OperatorItem {
    id: NodeId,
    /// The `mo` element it was lowered from; none for loose text.
    element: Option<Element>,
}

impl RowItems {
    /// The form of the next item until the row is settled.
    fn position(&self) -> Position {
        Position {
            index: self.count,
            count: usize::MAX,
            previous: self.previous,
        }
    }

    /// Adds an item. `visible` is its node, or none for an item that is
    /// invisible.
    fn add(&mut self, operator: Option<OperatorItem>, visible: Option<NodeId>) {
        self.last = operator;
        self.count += 1;
        if visible.is_some() {
            self.previous = visible;
        }
    }
}

/// Elements that never reach the output where they stand: annotations
/// outside the `semantics` element that chooses among them.
pub(super) fn is_dropped(name: Name) -> bool {
    matches!(
        name,
        Name::Annotation | Name::AnnotationXml | Name::Maligngroup | Name::Malignmark
    )
}

/// Whitespace as MathML defines it: space, tab, line feed and carriage
/// return.
fn is_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r')
}
