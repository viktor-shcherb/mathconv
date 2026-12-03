//! Lowering: the MathML tree into the math tree, with every MathML
//! default settled.
//!
//! `element` dispatches each element name to the function of its family,
//! one file per family. A family function lowers the element into one
//! node of the math tree, or into the rows and unknown content of this
//! module.

mod fence;
mod fraction;
mod root;
mod script;
mod style;
mod table;
mod token;
mod under_over;

use super::annotation::{self, Formula};
use super::is_control;
use super::names::Name;
use super::parse::{Document, Element, ItemData, Text, unknown_references};
use crate::ledger::Ledger;
use crate::tables;
use crate::tree::{Class, Form, Kind, NodeId, TextRef, Texts, Token, Tree, Variant};
use crate::{FallbackCode, Recorded};
use fence::Separators;

/// Elements nested deeper than this are replaced by their text. The bound
/// keeps every later stage within a known amount of stack.
pub const MAX_DEPTH: u32 = 256;

/// Lowers the root `math` element of `document` into `tree`.
pub fn lower(
    input: &str,
    document: &Document,
    tree: &mut Tree,
    scratch: &mut String,
    fallbacks: &mut Vec<Recorded>,
    ledger: &mut Ledger,
) {
    let mut lowering = Lowering {
        input,
        document,
        tree,
        scratch,
        fallbacks,
        ledger,
        unknown_depth: 0,
        inherited: Inherited::default(),
    };
    match document.root() {
        Some(root) => lowering.element(root, 0, Form::Infix),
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
}

/// One element to lower, with where it stands.
#[derive(Clone, Copy)]
struct At {
    id: u32,
    element: Element,
    /// The nesting depth of the element.
    depth: u32,
    /// The operator form its position in a row gives it.
    form: Form,
}

struct Lowering<'a> {
    input: &'a str,
    document: &'a Document,
    tree: &'a mut Tree,
    scratch: &'a mut String,
    fallbacks: &'a mut Vec<Recorded>,
    ledger: &'a mut Ledger,
    /// The number of `Unknown` nodes open around the current element.
    unknown_depth: u32,
    inherited: Inherited,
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
        match kind {
            Kind::Token(Token { text, .. }) | Kind::Text { text, .. } => {
                let texts = Texts {
                    input: self.input,
                    scratch: self.scratch,
                };
                self.ledger.enter(text, texts);
            }
            _ => {}
        }
        self.tree.leaf(kind)
    }

    /// Lowers one element at nesting `depth`. `form` is the operator form
    /// its position in a row gives it.
    fn element(&mut self, id: u32, depth: u32, form: Form) {
        let Some(element) = self.document.element(id) else {
            self.tree.leaf(Kind::Row);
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
            form,
        };
        match element.name {
            Name::Math | Name::Mrow => self.row_node(id, depth),
            Name::Semantics => match annotation::formula(self.document, id, self.texts()) {
                Formula::Element(child) => self.element(child, depth + 1, form),
                Formula::ChildrenOf(annotation) => self.row_node(annotation, depth + 1),
                Formula::Nothing => {
                    self.tree.leaf(Kind::Row);
                }
            },
            Name::Annotation | Name::AnnotationXml => {
                self.tree.leaf(Kind::Row);
            }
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
            Name::Content => self.unknown(at, FallbackCode::ContentMarkup),
            Name::ElementaryMath => self.unknown(at, FallbackCode::ElementaryMath),
            Name::Other => self.unknown(at, FallbackCode::UnknownElement),
        }
    }

    /// Lowers the items inside an element as a `Row` node.
    fn row_node(&mut self, parent: u32, depth: u32) {
        let row = self.tree.open(Kind::Row);
        self.row(parent, depth, None);
        self.tree.close(row);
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
        for child in ids {
            match self.document.item(child) {
                Some(ItemData::Element(element)) if !is_dropped(element.name) => {
                    if items.count > 0
                        && let Some(separators) = separators.as_mut()
                    {
                        self.separator(separators, &mut items);
                    }
                    let start = self.tree.next_id();
                    self.element(child, depth + 1, items.form());
                    let operator = self
                        .operator_element(child)
                        .and_then(|mo| self.operator_item(start, Some(mo)));
                    items.add(operator);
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

    /// Lowers loose text as one token per character: digits are numbers,
    /// letters are identifiers, other characters are operators, and
    /// whitespace is dropped. A styled letter becomes its plain letter in
    /// its variant.
    fn char_tokens(&mut self, text: TextRef, items: &mut RowItems) {
        let mut position = text.start();
        while let Some(character) = self.char_at(text, position) {
            let offset = position - text.start();
            let piece = text.slice(offset, offset + character.len_utf8());
            position += character.len_utf8();
            if is_whitespace(character) {
                continue;
            }
            if is_control(character) {
                self.ledger.left_out("control-characters", character);
                continue;
            }
            let (piece, class, variant) = if let Some((plain, variant)) =
                tables::plain_letter(character)
            {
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
                let operator =
                    tables::dictionary_operator(character.encode_utf8(&mut buffer), items.form());
                (piece, Class::Operator(operator), Variant::Normal)
            };
            let id = self.leaf(Kind::Token(Token {
                class,
                text: piece,
                variant,
            }));
            items.add(
                matches!(class, Class::Operator(_)).then_some(OperatorItem { id, element: None }),
            );
        }
    }

    /// The `mo` element that an element lowers to: the element itself, or
    /// the formula of a `semantics` element.
    fn operator_element(&self, mut id: u32) -> Option<Element> {
        loop {
            let element = self.document.element(id)?;
            match element.name {
                Name::Mo => return Some(element),
                Name::Semantics => match annotation::formula(self.document, id, self.texts()) {
                    Formula::Element(child) => id = child,
                    _ => return None,
                },
                Name::Maction => id = self.selected_child(id)?,
                _ => return None,
            }
        }
    }

    /// The operator token at node `id`, when the item lowered there is
    /// one.
    fn operator_item(&self, id: NodeId, element: Option<Element>) -> Option<OperatorItem> {
        match self.tree.kind(id) {
            Kind::Token(Token {
                class: Class::Operator(_),
                ..
            }) => Some(OperatorItem { id, element }),
            _ => None,
        }
    }

    /// Gives the operators at the ends of a finished row their forms: the
    /// only item of a row is infix, and the last of several postfix.
    fn settle_forms(&mut self, items: &RowItems) {
        let (item, form) = match items.count {
            1 => (items.first, Form::Infix),
            _ => (items.last, Form::Postfix),
        };
        let Some(item) = item else {
            return;
        };
        let Kind::Token(token) = self.tree.kind(item.id) else {
            return;
        };
        let operator = match item.element {
            Some(element) => self.operator(element, token.text, form),
            None => tables::dictionary_operator(self.texts().get(token.text), form),
        };
        self.tree.replace(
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
    /// node in a row of their own, and either case records `child-count`.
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
        if found != expected {
            self.fallbacks.push(Recorded {
                code: FallbackCode::ChildCount,
                detail: at.element.local_name,
            });
        }
        let wrapper = (found > expected).then(|| self.tree.open(Kind::Row));
        let node = self.tree.open(kind);
        let mut children = document.children(at.id);
        for index in 0..count {
            let child = if index == empty {
                None
            } else {
                self.next_operand(&mut children)
            };
            match child {
                Some(child) => self.operand(child, at.depth + 1),
                None => {
                    self.tree.leaf(Kind::Row);
                }
            }
        }
        self.tree.close(node);
        while let Some(child) = self.next_operand(&mut children) {
            self.operand(child, at.depth + 1);
        }
        if let Some(wrapper) = wrapper {
            self.tree.close(wrapper);
        }
        node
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

    /// Lowers one operand of a layout element as one node. Loose text
    /// becomes a row of tokens.
    fn operand(&mut self, child: u32, depth: u32) {
        match self.document.item(child) {
            Some(ItemData::Text(text)) => {
                self.record_unknown_entities(text);
                let row = self.tree.open(Kind::Row);
                let mut items = RowItems::default();
                self.char_tokens(text.decoded, &mut items);
                self.settle_forms(&items);
                self.tree.close(row);
            }
            _ => self.element(child, depth, Form::Infix),
        }
    }

    fn unknown(&mut self, at: At, code: FallbackCode) {
        let unknown = self.open_unknown(code, at.element);
        self.row(at.id, at.depth, None);
        self.close_unknown(unknown);
    }

    /// Opens an `Unknown` node. Only the outermost `Unknown` of a nested
    /// group records a fallback.
    fn open_unknown(&mut self, code: FallbackCode, element: Element) -> u32 {
        if self.unknown_depth == 0 {
            self.fallbacks.push(Recorded {
                code,
                detail: element.local_name,
            });
        }
        self.unknown_depth += 1;
        self.tree.open(Kind::Unknown)
    }

    fn close_unknown(&mut self, unknown: u32) {
        self.unknown_depth -= 1;
        self.tree.close(unknown);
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
    first: Option<OperatorItem>,
    last: Option<OperatorItem>,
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
    fn form(&self) -> Form {
        if self.count == 0 {
            Form::Prefix
        } else {
            Form::Infix
        }
    }

    fn add(&mut self, operator: Option<OperatorItem>) {
        if self.count == 0 {
            self.first = operator;
        }
        self.last = operator;
        self.count += 1;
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
