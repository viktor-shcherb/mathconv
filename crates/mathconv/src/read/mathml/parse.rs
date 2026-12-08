//! The tolerant MathML parser and the MathML tree it produces.
//!
//! The shared markup scanner splits the input into text and tags; the
//! parser recognises MathML's names in them and builds the tree, repairing
//! unclosed and misordered tags.

use super::lower::MAX_DEPTH;
use super::names::{Attr, Name};
use crate::markup::{self, Attribute, Markup, Scanner, Tag};
use crate::tree::{TextRef, Texts};

/// The elements of the first `math` element, with their attributes and
/// text, in pre-order: each item comes directly before its children and
/// records the index just past its last descendant.
#[derive(Debug, Default)]
pub struct Document {
    items: Vec<Item>,
    attributes: Vec<Attribute<Attr>>,
    /// Indices of the open elements while parsing.
    open: Vec<u32>,
    /// The number of `math` elements that follow the first one.
    extra_math: u32,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    data: ItemData,
    end: u32,
}

#[derive(Clone, Copy, Debug)]
pub enum ItemData {
    Element(Element),
    Text(Text),
}

#[derive(Clone, Copy, Debug)]
pub struct Element {
    pub name: Name,
    /// The element name as written, without its prefix.
    pub local_name: TextRef,
    attributes_start: u32,
    attributes_len: u32,
}

impl Element {
    /// The same element, with its attributes, read as another kind.
    pub fn named(self, name: Name) -> Self {
        Self { name, ..self }
    }

    /// Whether the element has attributes that the reader uses.
    pub fn has_attributes(self) -> bool {
        self.attributes_len > 0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Text {
    /// The text with entities and character references replaced.
    pub decoded: TextRef,
    /// The input range the text was read from.
    pub raw: TextRef,
    /// Whether the raw text holds an entity that was kept as literal text.
    pub unknown_entities: bool,
}

impl Element {
    /// The element read as an element of another name, with its own
    /// attributes and content, as a `ci` is read as an `mi`.
    pub fn with_name(self, name: Name) -> Self {
        Self { name, ..self }
    }
}

impl Document {
    /// The number of `math` elements after the root, which are ignored.
    pub fn extra_math(&self) -> u32 {
        self.extra_math
    }

    /// The root `math` element, when the input has one.
    pub fn root(&self) -> Option<u32> {
        (!self.items.is_empty()).then_some(0)
    }

    pub fn item(&self, id: u32) -> Option<ItemData> {
        self.get(id).map(|item| item.data)
    }

    /// The last element inside item `id`, at any depth: the element
    /// that the item's last child is or ends in.
    pub fn last_element_inside(&self, id: u32) -> Option<u32> {
        (id.saturating_add(1)..self.end(id))
            .rev()
            .find(|&inside| self.element(inside).is_some())
    }

    pub fn element(&self, id: u32) -> Option<Element> {
        match self.item(id) {
            Some(ItemData::Element(element)) => Some(element),
            _ => None,
        }
    }

    /// The items directly inside an element, in order.
    pub fn children(&self, id: u32) -> impl Iterator<Item = u32> + '_ {
        self.siblings(id.saturating_add(1), self.end(id))
    }

    /// The items that follow one another from item `first` to the item
    /// index `end`, skipping what is inside each.
    pub fn siblings(&self, first: u32, end: u32) -> impl Iterator<Item = u32> + '_ {
        let mut next = first;
        std::iter::from_fn(move || {
            if next >= end {
                return None;
            }
            let item = next;
            next = self.end(item).max(item.saturating_add(1));
            Some(item)
        })
    }

    /// The item index just past the last item inside item `id`.
    pub fn end(&self, id: u32) -> u32 {
        self.get(id).map_or(id, |item| item.end)
    }

    /// Every item inside an element, at any depth, in order.
    pub fn descendants(&self, id: u32) -> impl Iterator<Item = ItemData> + '_ {
        let start = usize::try_from(id).map_or(usize::MAX, |i| i.saturating_add(1));
        let end = usize::try_from(self.end(id)).unwrap_or(0);
        self.items
            .get(start..end)
            .unwrap_or(&[])
            .iter()
            .map(|item| item.data)
    }

    /// The text items anywhere inside an element, in order.
    pub fn texts_inside(&self, id: u32) -> impl Iterator<Item = Text> + '_ {
        self.descendants(id).filter_map(|data| match data {
            ItemData::Text(text) => Some(text),
            ItemData::Element(_) => None,
        })
    }

    /// The value of an element's attribute.
    pub fn attribute<'a>(&self, element: Element, name: Attr, texts: Texts<'a>) -> Option<&'a str> {
        self.attribute_ref(element, name)
            .map(|value| texts.get(value))
    }

    /// The reference to the value of an element's attribute.
    pub fn attribute_ref(&self, element: Element, name: Attr) -> Option<TextRef> {
        self.attributes(element)
            .iter()
            .find(|attribute| attribute.name == name)
            .map(|attribute| attribute.value)
    }

    /// The attributes of an element that the reader uses, in the order
    /// they are written.
    pub fn attributes(&self, element: Element) -> &[Attribute<Attr>] {
        let start = usize::try_from(element.attributes_start).unwrap_or(usize::MAX);
        let end = start.saturating_add(usize::try_from(element.attributes_len).unwrap_or(0));
        self.attributes.get(start..end).unwrap_or_default()
    }

    fn get(&self, id: u32) -> Option<&Item> {
        usize::try_from(id).ok().and_then(|i| self.items.get(i))
    }
}

/// An attribute value without the whitespace around it. Most values
/// have none, which their first and last byte show.
pub fn trimmed(value: &str) -> &str {
    match (value.as_bytes().first(), value.as_bytes().last()) {
        (Some(first), Some(last)) if first.is_ascii_graphic() && last.is_ascii_graphic() => value,
        _ => value.trim(),
    }
}

/// Parses the first `math` element of the input into `document`,
/// writing decoded text to `scratch`, and counts the `math` elements
/// after it. Leaves `document` empty when the input has no `math`
/// element.
pub fn parse(input: &str, document: &mut Document, scratch: &mut String) {
    document.items.clear();
    document.attributes.clear();
    document.open.clear();
    document.extra_math = 0;
    let mut parser = Parser {
        input,
        document,
        scratch,
        merge_target: None,
        ignored: 0,
        closed: false,
    };
    parser.run();
}

struct Parser<'a> {
    input: &'a str,
    document: &'a mut Document,
    scratch: &'a mut String,
    /// The text item that following text joins, while no element has
    /// opened or closed since it was written.
    merge_target: Option<usize>,
    /// The number of open elements nested too deep to be kept.
    ignored: u32,
    /// Whether the root element has closed; the tags that follow only
    /// count further `math` elements.
    closed: bool,
}

/// Elements nested deeper than this many levels below the root are not
/// kept: their text joins the deepest kept element, which lowering
/// replaces by its text. The bound keeps the open elements few, so that
/// matching a closing tag takes bounded time.
const MAX_KEPT_DEPTH: usize = MAX_DEPTH as usize + 1;

impl Parser<'_> {
    fn run(&mut self) {
        let mut scanner = Scanner::new(self.input);
        while !scanner.at_end() {
            let (start, end) = scanner.text();
            if end > start {
                self.text(start, end, true);
            }
            if scanner.at_end() {
                break;
            }
            let attributes_start = self.document.attributes.len();
            match scanner.markup(&mut self.document.attributes, self.scratch, Attr::of) {
                Markup::Tag(tag) => {
                    if self.apply(&tag, attributes_start) {
                        self.closed = true;
                    }
                }
                Markup::Text { start, end } => self.text(start, end, false),
                Markup::Skipped => {}
            }
        }
        self.close_all();
    }

    /// Applies a tag, whose attributes start at `attributes_start`, to
    /// the tree. Returns true when the root element closed.
    fn apply(&mut self, tag: &Tag, attributes_start: usize) -> bool {
        let local = self
            .input
            .get(tag.local_name.start()..tag.local_name.end())
            .unwrap_or("");
        if tag.closing {
            return !self.closed && self.apply_closing(local);
        }
        // Only an opening tag needs its name recognised; a closing tag
        // is matched by its local name.
        let name = Name::of(local);
        if self.closed {
            if name == Name::Math {
                self.document.extra_math = self.document.extra_math.saturating_add(1);
            }
            self.document.attributes.truncate(attributes_start);
            return false;
        }
        let started = !self.document.items.is_empty();
        if !started && name != Name::Math {
            self.document.attributes.truncate(attributes_start);
            return false;
        }
        if self.in_token() {
            if name == Name::Other {
                // Other markup inside a token element only adds its text.
                self.document.attributes.truncate(attributes_start);
                return false;
            }
            if !self.token_becomes_row(name) {
                self.close_top();
            }
        }
        if self.document.open.len() > MAX_KEPT_DEPTH {
            self.document.attributes.truncate(attributes_start);
            if !tag.self_closing {
                self.ignored += 1;
            }
            return false;
        }
        self.merge_target = None;
        let id = count(self.document.items.len());
        self.document.items.push(Item {
            data: ItemData::Element(Element {
                name,
                local_name: tag.local_name,
                attributes_start: count(attributes_start),
                attributes_len: count(self.document.attributes.len() - attributes_start),
            }),
            end: id.saturating_add(1),
        });
        if tag.self_closing {
            return id == 0;
        }
        self.document.open.push(id);
        false
    }

    /// Whether the open token element holds a row: it has no text but
    /// whitespace and an element of MathML, `name`, opens inside it.
    /// Producers write an operator or an identifier around a layout
    /// element, as `<mo><mover>…</mover></mo>`; the element is then read
    /// as an `mrow`, so that the layout element stays its child.
    fn token_becomes_row(&mut self, name: Name) -> bool {
        let Some(&id) = self.document.open.last() else {
            return false;
        };
        let Some(index) = usize::try_from(id).ok() else {
            return false;
        };
        let Some(element) = self.document.element(id) else {
            return false;
        };
        if !matches!(
            element.name,
            Name::Mi | Name::Mn | Name::Mo | Name::Mtext | Name::Ms
        ) || name == Name::Mglyph
        {
            return false;
        }
        let only_whitespace = self.document.items.get(index + 1..).is_some_and(|inside| {
            inside.iter().all(|item| match item.data {
                ItemData::Text(text) => self
                    .input
                    .get(text.raw.start()..text.raw.end())
                    .is_some_and(|raw| raw.trim().is_empty()),
                ItemData::Element(_) => false,
            })
        });
        if !only_whitespace {
            return false;
        }
        if let Some(item) = self.document.items.get_mut(index) {
            item.data = ItemData::Element(element.with_name(Name::Mrow));
        }
        true
    }

    /// Applies a closing tag. Inside a token element, a closing tag of
    /// markup that is not MathML is part of the token's text. Returns true
    /// when the root element closed.
    fn apply_closing(&mut self, local: &str) -> bool {
        if self.document.items.is_empty() {
            return false;
        }
        let closes_token = self
            .document
            .open
            .last()
            .and_then(|&id| self.document.element(id))
            .filter(|element| element.name.is_token())
            .map(|element| self.local_name(element).eq_ignore_ascii_case(local));
        if closes_token == Some(false) && Name::of(local) == Name::Other {
            return false;
        }
        if self.ignored > 0 {
            // The tag closes an element nested too deep to be kept.
            self.ignored -= 1;
            return false;
        }
        self.close(local)
    }

    fn local_name(&self, element: Element) -> &str {
        self.input
            .get(element.local_name.start()..element.local_name.end())
            .unwrap_or("")
    }

    /// Closes the nearest open element with this local name and every
    /// element opened inside it. Returns true when the root closed.
    fn close(&mut self, local: &str) -> bool {
        let matching = self.document.open.iter().rposition(|&id| {
            self.document
                .element(id)
                .is_some_and(|element| self.local_name(element).eq_ignore_ascii_case(local))
        });
        let Some(depth) = matching else {
            return false;
        };
        while self.document.open.len() > depth {
            self.close_top();
        }
        self.document.open.is_empty()
    }

    fn close_top(&mut self) {
        self.merge_target = None;
        let end = count(self.document.items.len());
        if let Some(id) = self.document.open.pop()
            && let Some(item) = usize::try_from(id)
                .ok()
                .and_then(|i| self.document.items.get_mut(i))
        {
            item.end = end;
        }
    }

    fn close_all(&mut self) {
        while !self.document.open.is_empty() {
            self.close_top();
        }
    }

    fn in_token(&self) -> bool {
        self.document
            .open
            .last()
            .and_then(|&id| self.document.element(id))
            .is_some_and(|element| element.name.is_token())
    }

    /// Adds the input range `start..end` as text inside the current
    /// element, joining the text before it when no element opened or
    /// closed in between.
    fn text(&mut self, start: usize, end: usize, decode_entities: bool) {
        if self.document.open.is_empty() {
            return;
        }
        let raw = TextRef::input(start, end);
        let piece_has_entities = decode_entities
            && self
                .input
                .as_bytes()
                .get(start..end)
                .is_some_and(|piece| piece.contains(&b'&'));
        let target = self.merge_target.and_then(|i| {
            match self.document.items.get(i).map(|item| item.data) {
                Some(ItemData::Text(text)) => Some((i, text)),
                _ => None,
            }
        });
        let Some((index, previous)) = target else {
            let (text, unknown_entities) = if piece_has_entities {
                markup::decode(self.input, start, end, self.scratch)
            } else {
                (raw, false)
            };
            self.merge_target = Some(self.document.items.len());
            let id = count(self.document.items.len());
            self.document.items.push(Item {
                data: ItemData::Text(Text {
                    decoded: text,
                    raw,
                    unknown_entities,
                }),
                end: id.saturating_add(1),
            });
            return;
        };
        let mut joined = previous;
        joined.raw = previous.raw.extended_to(end);
        if !previous.decoded.is_scratch() && !piece_has_entities && previous.decoded.end() == start
        {
            joined.decoded = previous.decoded.extended_to(end);
        } else {
            let scratch_start =
                if previous.decoded.is_scratch() && previous.decoded.end() == self.scratch.len() {
                    previous.decoded.start()
                } else if previous.decoded.is_scratch() {
                    // Scratch text that is not at the end cannot be extended;
                    // the piece starts a text item of its own.
                    self.merge_target = None;
                    self.text(start, end, decode_entities);
                    return;
                } else {
                    let begin = self.scratch.len();
                    self.scratch.push_str(
                        self.input
                            .get(previous.decoded.start()..previous.decoded.end())
                            .unwrap_or(""),
                    );
                    begin
                };
            let unknown = if piece_has_entities {
                markup::decode(self.input, start, end, self.scratch).1
            } else {
                self.scratch
                    .push_str(self.input.get(start..end).unwrap_or(""));
                false
            };
            joined.decoded = TextRef::scratch(scratch_start, self.scratch.len());
            joined.unknown_entities |= unknown;
        }
        if let Some(item) = self.document.items.get_mut(index) {
            item.data = ItemData::Text(joined);
        }
    }
}

/// Converts a length of a document array to an index. The arrays stay
/// far below `u32::MAX` because the input is limited to
/// [`crate::MAX_INPUT_LEN`] bytes.
fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}
