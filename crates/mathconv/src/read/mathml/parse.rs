//! The tolerant MathML parser and the MathML tree it produces.
//!
//! The parser reads the input bytes once. It finds the next `<` with a
//! byte search and treats everything before it as text, in which it
//! finds the next `&` the same way. It accepts
//! XML and HTML5 MathML and repairs unclosed and misordered tags.

use super::lower::MAX_DEPTH;
use super::names::{Attr, Name};
use crate::tables;
use crate::tree::{TextRef, Texts};

/// The elements of the first `math` element, with their attributes and
/// text, in pre-order: each item comes directly before its children and
/// records the index just past its last descendant.
#[derive(Debug, Default)]
pub struct Document {
    items: Vec<Item>,
    attributes: Vec<Attribute>,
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

#[derive(Clone, Copy, Debug)]
struct Attribute {
    name: Attr,
    value: TextRef,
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
        let start = usize::try_from(element.attributes_start).ok()?;
        let end = start.checked_add(usize::try_from(element.attributes_len).ok()?)?;
        self.attributes
            .get(start..end)?
            .iter()
            .find(|attribute| attribute.name == name)
            .map(|attribute| attribute.value)
    }

    fn get(&self, id: u32) -> Option<&Item> {
        usize::try_from(id).ok().and_then(|i| self.items.get(i))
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
        bytes: input.as_bytes(),
        position: 0,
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
    bytes: &'a [u8],
    position: usize,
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

/// One tag read from the input.
struct Tag {
    local_name: TextRef,
    closing: bool,
    self_closing: bool,
    attributes_start: usize,
}

impl Parser<'_> {
    fn run(&mut self) {
        while self.position < self.bytes.len() {
            let start = self.position;
            let next = self.find_byte(start, b'<').unwrap_or(self.bytes.len());
            if next > start {
                self.text(start, next, true);
            }
            self.position = next;
            if next < self.bytes.len() && self.markup() {
                self.closed = true;
            }
        }
        self.close_all();
    }

    /// Reads the markup at a `<`. Returns true when the root element closed.
    fn markup(&mut self) -> bool {
        let start = self.position;
        // Only a tag follows `<` directly by a name; the rest start with
        // `<!` or `<?`.
        if !matches!(self.byte(start + 1), Some(b'!' | b'?')) {
            if let Some(tag) = self.tag() {
                return self.apply(&tag);
            }
            // A `<` that starts no markup is text.
            self.text(start, start + 1, false);
            self.position = start + 1;
        } else if self.starts_with(start, b"<!--") {
            self.position = self
                .find_from(start + 4, b"-->")
                .map_or(self.bytes.len(), |end| end + 3);
        } else if self.starts_with(start, b"<![CDATA[") {
            let end = self
                .find_from(start + 9, b"]]>")
                .unwrap_or(self.bytes.len());
            self.text(start + 9, end, false);
            self.position = (end + 3).min(self.bytes.len());
        } else {
            self.position = self
                .find_byte(start + 2, b'>')
                .map_or(self.bytes.len(), |end| end + 1);
        }
        false
    }

    /// Reads a tag at a `<`, storing its attributes at the end of the
    /// attribute array. Returns `None` when no name follows.
    fn tag(&mut self) -> Option<Tag> {
        let mut position = self.position + 1;
        let closing = self.byte(position) == Some(b'/');
        if closing {
            position += 1;
        }
        if !self.byte(position).is_some_and(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let mut local_start = position;
        while let Some(b) = self.byte(position)
            && !b.is_ascii_whitespace()
            && b != b'/'
            && b != b'>'
        {
            position += 1;
            if b == b':' {
                local_start = position;
            }
        }
        let position_after_name = position;
        let attributes_start = self.document.attributes.len();
        let mut self_closing = false;
        loop {
            position = self.skip_while(position, |b| b.is_ascii_whitespace());
            match self.byte(position) {
                None => break,
                Some(b'>') => {
                    position += 1;
                    break;
                }
                Some(b'/') => {
                    self_closing = self.byte(position + 1) == Some(b'>');
                    position += 1;
                }
                Some(_) => position = self.attribute(position, closing),
            }
        }
        self.position = position;
        Some(Tag {
            local_name: TextRef::input(local_start, position_after_name),
            closing,
            self_closing,
            attributes_start,
        })
    }

    /// Reads one attribute starting at `position` and returns the position
    /// after it. Attributes of closing tags, and attributes the reader
    /// does not use, are read and not stored.
    fn attribute(&mut self, position: usize, discard: bool) -> usize {
        let name_start = position;
        let mut position = self.skip_while(position, |b| {
            !b.is_ascii_whitespace() && b != b'=' && b != b'>' && b != b'/'
        });
        if position == name_start {
            // A stray `=` is skipped.
            return position + 1;
        }
        let name = if discard {
            None
        } else {
            Attr::of(self.input.get(name_start..position).unwrap_or(""))
        };
        let mut value = TextRef::EMPTY;
        let after_name = self.skip_while(position, |b| b.is_ascii_whitespace());
        if self.byte(after_name) == Some(b'=') {
            position = self.skip_while(after_name + 1, |b| b.is_ascii_whitespace());
            let (value_start, value_end, next) =
                if let Some(quote @ (b'"' | b'\'')) = self.byte(position) {
                    let end = self
                        .find_byte(position + 1, quote)
                        .unwrap_or(self.bytes.len());
                    (position + 1, end, (end + 1).min(self.bytes.len()))
                } else {
                    let end = self.skip_while(position, |b| !b.is_ascii_whitespace() && b != b'>');
                    (position, end, end)
                };
            if name.is_some() {
                value = decode(self.input, value_start, value_end, self.scratch).0;
            }
            position = next;
        }
        if let Some(name) = name {
            self.document.attributes.push(Attribute { name, value });
        }
        position
    }

    /// Applies a tag to the tree. Returns true when the root element closed.
    fn apply(&mut self, tag: &Tag) -> bool {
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
            self.document.attributes.truncate(tag.attributes_start);
            return false;
        }
        let started = !self.document.items.is_empty();
        if !started && name != Name::Math {
            self.document.attributes.truncate(tag.attributes_start);
            return false;
        }
        if self.in_token() {
            if name == Name::Other {
                // Other markup inside a token element only adds its text.
                self.document.attributes.truncate(tag.attributes_start);
                return false;
            }
            if !self.token_becomes_row(name) {
                self.close_top();
            }
        }
        if self.document.open.len() > MAX_KEPT_DEPTH {
            self.document.attributes.truncate(tag.attributes_start);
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
                attributes_start: count(tag.attributes_start),
                attributes_len: count(self.document.attributes.len() - tag.attributes_start),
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
                .bytes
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
                decode(self.input, start, end, self.scratch)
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
                decode(self.input, start, end, self.scratch).1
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

    fn byte(&self, position: usize) -> Option<u8> {
        self.bytes.get(position).copied()
    }

    fn starts_with(&self, position: usize, prefix: &[u8]) -> bool {
        self.bytes.get(position..).is_some_and(|rest| {
            rest.len() >= prefix.len()
                && rest
                    .iter()
                    .zip(prefix)
                    .all(|(a, b)| a.eq_ignore_ascii_case(b))
        })
    }

    /// The position of the next `byte` at or after `from`.
    fn find_byte(&self, from: usize, byte: u8) -> Option<usize> {
        let found = self.bytes.get(from..)?.iter().position(|&b| b == byte)?;
        Some(from + found)
    }

    /// The position of the next occurrence of `needle` at or after `from`.
    fn find_from(&self, from: usize, needle: &[u8]) -> Option<usize> {
        let rest = self.bytes.get(from..)?;
        let first = *needle.first()?;
        let mut offset = 0;
        while let Some(found) = rest.get(offset..)?.iter().position(|&b| b == first) {
            let at = offset + found;
            if rest.get(at..)?.starts_with(needle) {
                return Some(from + at);
            }
            offset = at + 1;
        }
        None
    }

    fn skip_while(&self, mut position: usize, keep: impl Fn(u8) -> bool) -> usize {
        while self.byte(position).is_some_and(&keep) {
            position += 1;
        }
        position
    }
}

/// Converts a length of a document array to an index. The arrays stay
/// far below `u32::MAX` because the input is limited to
/// [`crate::MAX_INPUT_LEN`] bytes.
fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// Decodes the input range `start..end`, replacing entities and character
/// references. Text with references is written to the end of `scratch`.
/// Returns the decoded text and whether a reference was kept as literal
/// text because it names no character.
fn decode(input: &str, start: usize, end: usize, scratch: &mut String) -> (TextRef, bool) {
    let Some(raw) = input.get(start..end) else {
        return (TextRef::EMPTY, false);
    };
    if !raw.contains('&') {
        return (TextRef::input(start, end), false);
    }
    let scratch_start = scratch.len();
    let mut unknown = false;
    for_each_reference(raw, |written, meaning| match meaning {
        Meaning::Literal => scratch.push_str(written),
        Meaning::Unknown => {
            unknown = true;
            scratch.push_str(written);
        }
        Meaning::Character(character) => scratch.push(character),
        Meaning::Entity(text) => scratch.push_str(text),
    });
    (TextRef::scratch(scratch_start, scratch.len()), unknown)
}

/// Calls `found` with the range of each reference in `raw` that names
/// no character.
pub fn unknown_references(raw: &str, mut found: impl FnMut(usize, usize)) {
    let mut offset = 0;
    for_each_reference(raw, |written, meaning| {
        if let Meaning::Unknown = meaning {
            found(offset, offset + written.len());
        }
        offset += written.len();
    });
}

/// What a piece of text between references, or a reference, stands for.
enum Meaning {
    /// Itself: text without references, or an `&` that starts none.
    Literal,
    /// A reference that names no character; it stays as written.
    Unknown,
    Character(char),
    Entity(&'static str),
}

/// Splits `raw` into pieces, each as written with its meaning.
fn for_each_reference<'a>(raw: &'a str, mut piece: impl FnMut(&'a str, Meaning)) {
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        piece(rest.get(..amp).unwrap_or(""), Meaning::Literal);
        let after = rest.get(amp + 1..).unwrap_or("");
        let name_len = after
            .bytes()
            .position(|b| !(b.is_ascii_alphanumeric() || b == b'#'))
            .unwrap_or(after.len());
        let name = after.get(..name_len).unwrap_or("");
        if name.is_empty() || after.as_bytes().get(name_len) != Some(&b';') {
            piece("&", Meaning::Literal);
            rest = after;
            continue;
        }
        let meaning = match name.strip_prefix('#') {
            Some(number) => character_reference(number).map(Meaning::Character),
            None => tables::entity(name).map(Meaning::Entity),
        };
        piece(
            rest.get(amp..amp + name_len + 2).unwrap_or(""),
            meaning.unwrap_or(Meaning::Unknown),
        );
        rest = after.get(name_len + 1..).unwrap_or("");
    }
    piece(rest, Meaning::Literal);
}

/// The character of a numeric reference body such as `#945` or `#x3B1`
/// without its `#`.
fn character_reference(number: &str) -> Option<char> {
    let value = match number.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => number.parse().ok()?,
    };
    char::from_u32(value).filter(|&c| c != '\0')
}
