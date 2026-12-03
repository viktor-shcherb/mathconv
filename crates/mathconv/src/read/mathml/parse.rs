//! The tolerant MathML parser and the MathML tree it produces.
//!
//! The parser reads the input bytes once. It finds the next `<` with a
//! byte search and treats everything before it as text, in which it
//! finds the next `&` the same way. It accepts
//! XML and HTML5 MathML and repairs unclosed and misordered tags.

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

#[derive(Clone, Copy, Debug)]
pub struct Text {
    /// The text with entities and character references replaced.
    pub decoded: TextRef,
    /// The input range the text was read from.
    pub raw: TextRef,
    /// Whether the raw text holds an entity that was kept as literal text.
    pub unknown_entities: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Attribute {
    /// The attribute name as written, prefix included.
    pub name: TextRef,
    pub value: TextRef,
}

/// The element names the reader distinguishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    Math,
    Mrow,
    Mi,
    Mn,
    Mo,
    Mtext,
    Ms,
    Mspace,
    Mglyph,
    Semantics,
    Annotation,
    AnnotationXml,
    /// Any other presentation element.
    Presentation,
    /// A content markup element.
    Content,
    /// An elementary math element.
    ElementaryMath,
    /// A name that MathML does not define.
    Other,
}

impl Name {
    /// Token elements hold only text.
    pub fn is_token(self) -> bool {
        matches!(
            self,
            Name::Mi | Name::Mn | Name::Mo | Name::Mtext | Name::Ms | Name::Mspace | Name::Mglyph
        )
    }

    /// The name of a local element name, compared without regard to case.
    fn of(local_name: &str) -> Self {
        let mut lower = [0_u8; 24];
        let Some(buffer) = lower.get_mut(..local_name.len()) else {
            return Name::Other;
        };
        buffer.copy_from_slice(local_name.as_bytes());
        buffer.make_ascii_lowercase();
        ELEMENT_NAMES
            .binary_search_by(|(known, _)| known.as_bytes().cmp(buffer))
            .ok()
            .and_then(|i| ELEMENT_NAMES.get(i))
            .map_or(Name::Other, |(_, name)| *name)
    }
}

/// Every MathML element name, sorted.
const ELEMENT_NAMES: &[(&str, Name)] = {
    use Name::{
        Annotation, AnnotationXml, Content as C, ElementaryMath as E, Math, Mglyph, Mi, Mn, Mo,
        Mrow, Ms, Mspace, Mtext, Presentation as P, Semantics,
    };
    &[
        ("abs", C),
        ("and", C),
        ("annotation", Annotation),
        ("annotation-xml", AnnotationXml),
        ("apply", C),
        ("approx", C),
        ("arccos", C),
        ("arccosh", C),
        ("arccot", C),
        ("arccoth", C),
        ("arccsc", C),
        ("arccsch", C),
        ("arcsec", C),
        ("arcsech", C),
        ("arcsin", C),
        ("arcsinh", C),
        ("arctan", C),
        ("arctanh", C),
        ("arg", C),
        ("bind", C),
        ("bvar", C),
        ("card", C),
        ("cartesianproduct", C),
        ("cbytes", C),
        ("ceiling", C),
        ("cerror", C),
        ("ci", C),
        ("cn", C),
        ("codomain", C),
        ("complexes", C),
        ("compose", C),
        ("condition", C),
        ("conjugate", C),
        ("cos", C),
        ("cosh", C),
        ("cot", C),
        ("coth", C),
        ("cs", C),
        ("csc", C),
        ("csch", C),
        ("csymbol", C),
        ("curl", C),
        ("declare", C),
        ("degree", C),
        ("determinant", C),
        ("diff", C),
        ("divergence", C),
        ("divide", C),
        ("domain", C),
        ("domainofapplication", C),
        ("emptyset", C),
        ("eq", C),
        ("equivalent", C),
        ("eulergamma", C),
        ("exists", C),
        ("exp", C),
        ("exponentiale", C),
        ("factorial", C),
        ("factorof", C),
        ("false", C),
        ("floor", C),
        ("fn", C),
        ("forall", C),
        ("gcd", C),
        ("geq", C),
        ("grad", C),
        ("gt", C),
        ("ident", C),
        ("image", C),
        ("imaginary", C),
        ("imaginaryi", C),
        ("implies", C),
        ("in", C),
        ("infinity", C),
        ("int", C),
        ("integers", C),
        ("intersect", C),
        ("interval", C),
        ("inverse", C),
        ("lambda", C),
        ("laplacian", C),
        ("lcm", C),
        ("leq", C),
        ("limit", C),
        ("list", C),
        ("ln", C),
        ("log", C),
        ("logbase", C),
        ("lowlimit", C),
        ("lt", C),
        ("maction", P),
        ("maligngroup", P),
        ("malignmark", P),
        ("math", Math),
        ("matrix", C),
        ("matrixrow", C),
        ("max", C),
        ("mean", C),
        ("median", C),
        ("menclose", P),
        ("merror", P),
        ("mfenced", P),
        ("mfrac", P),
        ("mglyph", Mglyph),
        ("mi", Mi),
        ("min", C),
        ("minus", C),
        ("mlabeledtr", P),
        ("mlongdiv", E),
        ("mmultiscripts", P),
        ("mn", Mn),
        ("mo", Mo),
        ("mode", C),
        ("moment", C),
        ("momentabout", C),
        ("mover", P),
        ("mpadded", P),
        ("mphantom", P),
        ("mprescripts", P),
        ("mroot", P),
        ("mrow", Mrow),
        ("ms", Ms),
        ("mscarries", E),
        ("mscarry", E),
        ("msgroup", E),
        ("msline", E),
        ("mspace", Mspace),
        ("msqrt", P),
        ("msrow", E),
        ("mstack", E),
        ("mstyle", P),
        ("msub", P),
        ("msubsup", P),
        ("msup", P),
        ("mtable", P),
        ("mtd", P),
        ("mtext", Mtext),
        ("mtr", P),
        ("munder", P),
        ("munderover", P),
        ("naturalnumbers", C),
        ("neq", C),
        ("none", P),
        ("not", C),
        ("notanumber", C),
        ("notin", C),
        ("notprsubset", C),
        ("notsubset", C),
        ("or", C),
        ("otherwise", C),
        ("outerproduct", C),
        ("partialdiff", C),
        ("pi", C),
        ("piece", C),
        ("piecewise", C),
        ("plus", C),
        ("power", C),
        ("primes", C),
        ("product", C),
        ("prsubset", C),
        ("quotient", C),
        ("rationals", C),
        ("real", C),
        ("reals", C),
        ("reln", C),
        ("rem", C),
        ("root", C),
        ("scalarproduct", C),
        ("sdev", C),
        ("sec", C),
        ("sech", C),
        ("selector", C),
        ("semantics", Semantics),
        ("sep", C),
        ("set", C),
        ("setdiff", C),
        ("share", C),
        ("sin", C),
        ("sinh", C),
        ("subset", C),
        ("sum", C),
        ("tan", C),
        ("tanh", C),
        ("tendsto", C),
        ("times", C),
        ("transpose", C),
        ("true", C),
        ("union", C),
        ("uplimit", C),
        ("variance", C),
        ("vector", C),
        ("vectorproduct", C),
        ("xor", C),
    ]
};

impl Document {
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
        let end = self.get(id).map_or(id, |item| item.end);
        let mut next = id.saturating_add(1);
        std::iter::from_fn(move || {
            if next >= end {
                return None;
            }
            let child = next;
            next = self
                .get(child)
                .map_or(end, |item| item.end)
                .max(child.saturating_add(1));
            Some(child)
        })
    }

    /// The text items anywhere inside an element, in order.
    pub fn texts_inside(&self, id: u32) -> impl Iterator<Item = Text> + '_ {
        let start = usize::try_from(id).map_or(usize::MAX, |i| i.saturating_add(1));
        let end = self
            .get(id)
            .and_then(|item| usize::try_from(item.end).ok())
            .unwrap_or(0);
        self.items
            .get(start..end)
            .unwrap_or(&[])
            .iter()
            .filter_map(|item| match item.data {
                ItemData::Text(text) => Some(text),
                ItemData::Element(_) => None,
            })
    }

    /// The value of an element's attribute, its name compared without
    /// regard to case.
    pub fn attribute<'a>(&self, element: Element, name: &str, texts: Texts<'a>) -> Option<&'a str> {
        self.attribute_ref(element, name, texts)
            .map(|value| texts.get(value))
    }

    /// The reference to the value of an element's attribute.
    pub fn attribute_ref(&self, element: Element, name: &str, texts: Texts) -> Option<TextRef> {
        let start = usize::try_from(element.attributes_start).ok()?;
        let end = start.checked_add(usize::try_from(element.attributes_len).ok()?)?;
        self.attributes
            .get(start..end)?
            .iter()
            .find(|attribute| texts.get(attribute.name).eq_ignore_ascii_case(name))
            .map(|attribute| attribute.value)
    }

    fn get(&self, id: u32) -> Option<&Item> {
        usize::try_from(id).ok().and_then(|i| self.items.get(i))
    }
}

/// Parses the first `math` element of the input into `document`,
/// writing decoded text to `scratch`. Leaves `document` empty when the
/// input has no `math` element.
pub fn parse(input: &str, document: &mut Document, scratch: &mut String) {
    document.items.clear();
    document.attributes.clear();
    document.open.clear();
    let mut parser = Parser {
        input,
        bytes: input.as_bytes(),
        position: 0,
        document,
        scratch,
        merge_target: None,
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
}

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
            let next = self.find_from(start, b"<").unwrap_or(self.bytes.len());
            if next > start {
                self.text(start, next, true);
            }
            self.position = next;
            if next < self.bytes.len() && self.markup() {
                return;
            }
        }
        self.close_all();
    }

    /// Reads the markup at a `<`. Returns true when the root element closed.
    fn markup(&mut self) -> bool {
        let start = self.position;
        if self.starts_with(start, b"<!--") {
            self.position = self
                .find_from(start + 4, b"-->")
                .map_or(self.bytes.len(), |end| end + 3);
        } else if self.starts_with(start, b"<![CDATA[") {
            let end = self
                .find_from(start + 9, b"]]>")
                .unwrap_or(self.bytes.len());
            self.text(start + 9, end, false);
            self.position = (end + 3).min(self.bytes.len());
        } else if self.starts_with(start, b"<!") || self.starts_with(start, b"<?") {
            self.position = self
                .find_from(start + 2, b">")
                .map_or(self.bytes.len(), |end| end + 1);
        } else if let Some(tag) = self.tag() {
            return self.apply(&tag);
        } else {
            // A `<` that starts no markup is text.
            self.text(start, start + 1, false);
            self.position = start + 1;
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
        let name_start = position;
        position = self.skip_while(position, |b| {
            !b.is_ascii_whitespace() && b != b'/' && b != b'>'
        });
        let name = self.input.get(name_start..position).unwrap_or("");
        let local_start = name_start + name.rfind(':').map_or(0, |colon| colon + 1);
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
            local_name: TextRef::input(local_start, name_start + name.len()),
            closing,
            self_closing,
            attributes_start,
        })
    }

    /// Reads one attribute starting at `position` and returns the position
    /// after it. Attributes of closing tags are read and not stored.
    fn attribute(&mut self, position: usize, discard: bool) -> usize {
        let name_start = position;
        let mut position = self.skip_while(position, |b| {
            !b.is_ascii_whitespace() && b != b'=' && b != b'>' && b != b'/'
        });
        if position == name_start {
            // A stray `=` is skipped.
            return position + 1;
        }
        let name = TextRef::input(name_start, position);
        let mut value = TextRef::EMPTY;
        let after_name = self.skip_while(position, |b| b.is_ascii_whitespace());
        if self.byte(after_name) == Some(b'=') {
            position = self.skip_while(after_name + 1, |b| b.is_ascii_whitespace());
            let (value_start, value_end, next) =
                if let Some(quote @ (b'"' | b'\'')) = self.byte(position) {
                    let end = self
                        .find_from(position + 1, &[quote])
                        .unwrap_or(self.bytes.len());
                    (position + 1, end, (end + 1).min(self.bytes.len()))
                } else {
                    let end = self.skip_while(position, |b| !b.is_ascii_whitespace() && b != b'>');
                    (position, end, end)
                };
            if !discard {
                value = decode(self.input, value_start, value_end, self.scratch).0;
            }
            position = next;
        }
        if !discard {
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
        let name = Name::of(local);
        let started = !self.document.items.is_empty();
        if !started && (tag.closing || name != Name::Math) {
            self.document.attributes.truncate(tag.attributes_start);
            return false;
        }
        if self.in_token() && name == Name::Other {
            // Other markup inside a token element only adds its text.
            self.document.attributes.truncate(tag.attributes_start);
            return false;
        }
        if tag.closing {
            return self.close(local);
        }
        if self.in_token() {
            self.close_top();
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

    /// Closes the nearest open element with this local name and every
    /// element opened inside it. Returns true when the root closed.
    fn close(&mut self, local: &str) -> bool {
        let texts = Texts {
            input: self.input,
            scratch: "",
        };
        let matching = self.document.open.iter().rposition(|&id| {
            self.document
                .element(id)
                .is_some_and(|element| texts.get(element.local_name).eq_ignore_ascii_case(local))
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
