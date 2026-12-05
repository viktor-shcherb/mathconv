//! The scanner: splits XML or HTML input into text and tags in one
//! forward pass over its bytes.
//!
//! It finds the next `<` with a byte search and treats everything before
//! it as text. It accepts what XML and HTML5 producers write and what they
//! get wrong: a prefix before a name is removed, attribute values may be
//! in double, single or no quotes, and a `<` that starts no markup is text.
//! Comments, processing instructions and declarations are skipped, and
//! the content of a `CDATA` section is text.

use super::references::decode;
use crate::tree::TextRef;

/// One attribute that a reader keeps: its name, as the reader names it,
/// and its value with references decoded.
#[derive(Clone, Copy, Debug)]
pub struct Attribute<A> {
    pub name: A,
    pub value: TextRef,
}

/// One tag read from the input.
#[derive(Clone, Copy, Debug)]
pub struct Tag {
    /// The element name as written, without its prefix.
    pub local_name: TextRef,
    pub closing: bool,
    pub self_closing: bool,
}

/// What the scanner found at a `<`.
#[derive(Clone, Copy, Debug)]
pub enum Markup {
    Tag(Tag),
    /// The input range `start..end` as text in which references stand for
    /// themselves: a `<` that starts no markup, or a `CDATA` section.
    Text {
        start: usize,
        end: usize,
    },
    /// A comment, a processing instruction or a declaration.
    Skipped,
}

pub struct Scanner<'a> {
    input: &'a str,
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Scanner<'a> {
    pub fn new(input: &'a str) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            position: 0,
        }
    }

    /// Whether the whole input has been read.
    pub fn at_end(&self) -> bool {
        self.position >= self.bytes.len()
    }

    /// Reads the text up to the next `<` or the end of the input and
    /// returns its range, which is empty at a `<`.
    pub fn text(&mut self) -> (usize, usize) {
        let start = self.position;
        self.position = self.find_byte(start, b'<').unwrap_or(self.bytes.len());
        (start, self.position)
    }

    /// Reads the markup at a `<`. The attributes of an opening tag that
    /// `attribute` names are appended to `attributes`, with their values
    /// decoded into `scratch`; the attributes of a closing tag are
    /// skipped.
    pub fn markup<A>(
        &mut self,
        attributes: &mut Vec<Attribute<A>>,
        scratch: &mut String,
        attribute: impl Fn(&str) -> Option<A>,
    ) -> Markup {
        let start = self.position;
        // Only a tag follows `<` directly by a name; the rest start with
        // `<!` or `<?`.
        if !matches!(self.byte(start + 1), Some(b'!' | b'?')) {
            if let Some(tag) = self.tag(attributes, scratch, &attribute) {
                return Markup::Tag(tag);
            }
            // A `<` that starts no markup is text.
            self.position = start + 1;
            return Markup::Text {
                start,
                end: start + 1,
            };
        }
        if self.starts_with(start, b"<!--") {
            self.position = self
                .find_from(start + 4, b"-->")
                .map_or(self.bytes.len(), |end| end + 3);
        } else if self.starts_with(start, b"<![CDATA[") {
            let end = self
                .find_from(start + 9, b"]]>")
                .unwrap_or(self.bytes.len());
            self.position = (end + 3).min(self.bytes.len());
            return Markup::Text {
                start: start + 9,
                end,
            };
        } else {
            self.position = self
                .find_byte(start + 2, b'>')
                .map_or(self.bytes.len(), |end| end + 1);
        }
        Markup::Skipped
    }

    /// Reads a tag at a `<`, appending the attributes it keeps. Returns
    /// `None`, and reads nothing, when no name follows.
    fn tag<A>(
        &mut self,
        attributes: &mut Vec<Attribute<A>>,
        scratch: &mut String,
        attribute: &impl Fn(&str) -> Option<A>,
    ) -> Option<Tag> {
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
                Some(_) => {
                    let kept = if closing { None } else { Some(attribute) };
                    position = self.attribute(position, attributes, scratch, kept);
                }
            }
        }
        self.position = position;
        Some(Tag {
            local_name: TextRef::input(local_start, position_after_name),
            closing,
            self_closing,
        })
    }

    /// Reads one attribute starting at `position` and returns the position
    /// after it. The attribute is stored when `kept` names it.
    fn attribute<A>(
        &self,
        position: usize,
        attributes: &mut Vec<Attribute<A>>,
        scratch: &mut String,
        kept: Option<&impl Fn(&str) -> Option<A>>,
    ) -> usize {
        let name_start = position;
        let mut position = self.skip_while(position, |b| {
            !b.is_ascii_whitespace() && b != b'=' && b != b'>' && b != b'/'
        });
        if position == name_start {
            // A stray `=` is skipped.
            return position + 1;
        }
        let name = kept.and_then(|kept| kept(self.input.get(name_start..position).unwrap_or("")));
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
                value = decode(self.input, value_start, value_end, scratch).0;
            }
            position = next;
        }
        if let Some(name) = name {
            attributes.push(Attribute { name, value });
        }
        position
    }

    fn byte(&self, position: usize) -> Option<u8> {
        self.bytes.get(position).copied()
    }

    /// Whether `prefix` stands at `position`, compared without regard to
    /// ASCII case.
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
