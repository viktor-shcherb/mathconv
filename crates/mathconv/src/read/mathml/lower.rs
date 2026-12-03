//! Lowering: the MathML tree into the math tree, with every MathML
//! default settled.

use super::annotation::{self, Formula};
use super::parse::{Document, Element, ItemData, Name, Text, unknown_references};
use crate::tables;
use crate::tree::{
    Class, Form, Kind, Operator, OperatorProperties, TextRef, Texts, Token, Tree, Variant,
    append_text,
};
use crate::{FallbackCode, Recorded};

/// Elements nested deeper than this are replaced by their text. The bound
/// keeps every later stage within a known amount of stack.
const MAX_DEPTH: u32 = 256;

/// Space around an operator that the dictionary does not list, in
/// eighteenths of an em.
const DEFAULT_OPERATOR_SPACE: u8 = 5;

/// Lowers the root `math` element of `document` into `tree`.
pub fn lower(
    input: &str,
    document: &Document,
    tree: &mut Tree,
    scratch: &mut String,
    fallbacks: &mut Vec<Recorded>,
) {
    let mut lowering = Lowering {
        input,
        document,
        tree,
        scratch,
        fallbacks,
        unknown_depth: 0,
    };
    match document.root() {
        Some(root) => lowering.element(root, 0, Form::Infix),
        None => {
            lowering.tree.leaf(Kind::Row);
        }
    }
}

struct Lowering<'a> {
    input: &'a str,
    document: &'a Document,
    tree: &'a mut Tree,
    scratch: &'a mut String,
    fallbacks: &'a mut Vec<Recorded>,
    /// The number of `Unknown` nodes open around the current element.
    unknown_depth: u32,
}

impl Lowering<'_> {
    fn texts(&self) -> Texts<'_> {
        Texts {
            input: self.input,
            scratch: self.scratch,
        }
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
        match element.name {
            Name::Math | Name::Mrow => {
                let row = self.tree.open(Kind::Row);
                self.row(id, depth);
                self.tree.close(row);
            }
            Name::Mi | Name::Mn | Name::Mo | Name::Mtext => self.token(id, element, form),
            Name::Semantics => match annotation::formula(self.document, id, self.texts()) {
                Formula::Element(child) => self.element(child, depth + 1, form),
                Formula::ChildrenOf(annotation) => {
                    let row = self.tree.open(Kind::Row);
                    self.row(annotation, depth + 1);
                    self.tree.close(row);
                }
                Formula::Nothing => {
                    self.tree.leaf(Kind::Row);
                }
            },
            Name::Annotation | Name::AnnotationXml => {
                self.tree.leaf(Kind::Row);
            }
            Name::Mglyph => {
                let unknown = self.open_unknown(FallbackCode::Glyph, element);
                let alt = self
                    .document
                    .attribute_ref(element, "alt", self.texts())
                    .unwrap_or(TextRef::EMPTY);
                let count = self.visible_chars(alt);
                self.char_tokens(alt, 0, count);
                self.close_unknown(unknown);
            }
            Name::Content => self.unknown(id, depth, element, FallbackCode::ContentMarkup),
            Name::ElementaryMath => self.unknown(id, depth, element, FallbackCode::ElementaryMath),
            Name::Ms | Name::Mspace | Name::Presentation | Name::Other => {
                self.unknown(id, depth, element, FallbackCode::UnknownElement);
            }
        }
    }

    /// Lowers the items inside an element as the children of a row. Each
    /// operator gets its form from its position: the first of several
    /// items is prefix, the last postfix, any other infix.
    fn row(&mut self, parent: u32, depth: u32) {
        let count = self.row_len(parent);
        let mut position = 0;
        for child in self.document.children(parent) {
            match self.document.item(child) {
                Some(ItemData::Element(element)) if !is_dropped(element.name) => {
                    self.element(child, depth + 1, form_at(position, count));
                    position += 1;
                }
                Some(ItemData::Text(text)) => {
                    self.record_unknown_entities(text);
                    position = self.char_tokens(text.decoded, position, count);
                }
                _ => {}
            }
        }
    }

    /// The number of row items inside an element: lowered elements and
    /// characters of loose text other than whitespace.
    fn row_len(&self, parent: u32) -> usize {
        self.document
            .children(parent)
            .map(|child| match self.document.item(child) {
                Some(ItemData::Element(element)) => usize::from(!is_dropped(element.name)),
                Some(ItemData::Text(text)) => self.visible_chars(text.decoded),
                None => 0,
            })
            .sum()
    }

    fn visible_chars(&self, text: TextRef) -> usize {
        self.texts()
            .get(text)
            .chars()
            .filter(|&c| !is_whitespace(c))
            .count()
    }

    /// Lowers loose text as one token per character, starting at row
    /// position `position` of `count`: digits are numbers, letters are
    /// identifiers, other characters are operators, and whitespace is
    /// dropped. Returns the position after the last token.
    fn char_tokens(&mut self, text: TextRef, mut position: usize, count: usize) -> usize {
        let full = Texts {
            input: self.input,
            scratch: self.scratch,
        }
        .get(text);
        for (offset, character) in full.char_indices() {
            if is_whitespace(character) {
                continue;
            }
            let piece = text.slice(offset, offset + character.len_utf8());
            let kind = if character.is_numeric() {
                token(Class::Number, piece, Variant::Normal)
            } else if character.is_alphabetic() {
                token(Class::Identifier, piece, Variant::Italic)
            } else {
                let mut buffer = [0; 4];
                let operator = dictionary_operator(
                    character.encode_utf8(&mut buffer),
                    form_at(position, count),
                );
                token(Class::Operator(operator), piece, Variant::Normal)
            };
            self.tree.leaf(kind);
            position += 1;
        }
        position
    }

    /// Lowers `mi`, `mn`, `mo` and `mtext`. An `mo` or `mtext` holding
    /// only space characters becomes a `Space` of their total width.
    fn token(&mut self, id: u32, element: Element, form: Form) {
        let text = self.token_text(id);
        if matches!(element.name, Name::Mo | Name::Mtext)
            && let Some(width) = space_width(self.texts().get(text))
        {
            self.tree.leaf(Kind::Space { width });
            return;
        }
        let text = self.collapse_whitespace(text);
        let variant = self
            .document
            .attribute(element, "mathvariant", self.texts())
            .and_then(|name| Variant::from_name(name.trim()));
        let kind = match element.name {
            Name::Mi => {
                let (text, variant) = match variant {
                    Some(variant) => (text, variant),
                    None => self.plain_letters(text).unwrap_or_else(|| {
                        let one_char = self.texts().get(text).chars().count() == 1;
                        (
                            text,
                            if one_char {
                                Variant::Italic
                            } else {
                                Variant::Normal
                            },
                        )
                    }),
                };
                token(Class::Identifier, text, variant)
            }
            Name::Mn => token(Class::Number, text, variant.unwrap_or(Variant::Normal)),
            Name::Mo => {
                let operator = self.operator(element, text, form);
                token(
                    Class::Operator(operator),
                    text,
                    variant.unwrap_or(Variant::Normal),
                )
            }
            _ => Kind::Text {
                text,
                variant: variant.unwrap_or(Variant::Normal),
            },
        };
        self.tree.leaf(kind);
    }

    /// The text of a token element. Text the parser could not keep in one
    /// piece is joined in the scratch buffer.
    fn token_text(&mut self, id: u32) -> TextRef {
        let mut pieces = self.document.texts_inside(id);
        let Some(first) = pieces.next() else {
            return TextRef::EMPTY;
        };
        self.record_unknown_entities(first);
        if pieces.next().is_none() {
            return first.decoded;
        }
        let start = self.scratch.len();
        for piece in self.document.texts_inside(id) {
            if piece.raw != first.raw {
                self.record_unknown_entities(piece);
            }
            append_text(self.scratch, self.input, piece.decoded);
        }
        TextRef::scratch(start, self.scratch.len())
    }

    /// Removes whitespace at the start and end of token text and turns
    /// each run of whitespace inside it into one space.
    fn collapse_whitespace(&mut self, text: TextRef) -> TextRef {
        let full = self.texts().get(text);
        let start = full.len() - full.trim_start_matches(is_whitespace).len();
        let end = full.trim_end_matches(is_whitespace).len().max(start);
        let trimmed = text.slice(start, end);
        let inner = full.get(start..end).unwrap_or("");
        let needs_copy = inner
            .chars()
            .zip(inner.chars().skip(1))
            .any(|(a, b)| is_whitespace(a) && (a != ' ' || is_whitespace(b)));
        if !needs_copy {
            return trimmed;
        }
        let copy_start = self.scratch.len();
        let mut position = trimmed.start();
        let mut previous_space = false;
        while let Some(character) = self.char_at(trimmed, position) {
            position += character.len_utf8();
            let space = is_whitespace(character);
            if !(space && previous_space) {
                self.scratch.push(if space { ' ' } else { character });
            }
            previous_space = space;
        }
        TextRef::scratch(copy_start, self.scratch.len())
    }

    /// Identifier text made only of styled letters of one variant, such
    /// as 𝐱, becomes the plain letters with that variant.
    fn plain_letters(&mut self, text: TextRef) -> Option<(TextRef, Variant)> {
        let full = self.texts().get(text);
        let mut variant = None;
        for character in full.chars() {
            let (_, styled) = tables::plain_letter(character)?;
            if variant.is_some_and(|v| v != styled) {
                return None;
            }
            variant = Some(styled);
        }
        let variant = variant?;
        let start = self.scratch.len();
        let mut position = text.start();
        while let Some(character) = self.char_at(text, position) {
            let plain = tables::plain_letter(character).map_or(character, |(plain, _)| plain);
            self.scratch.push(plain);
            position += character.len_utf8();
        }
        Some((TextRef::scratch(start, self.scratch.len()), variant))
    }

    /// The character of `text` at byte `position` of its buffer.
    fn char_at(&self, text: TextRef, position: usize) -> Option<char> {
        let buffer = if text.is_scratch() {
            self.scratch.as_str()
        } else {
            self.input
        };
        buffer.get(position..text.end())?.chars().next()
    }

    /// The form and properties of an `mo`: its form attribute or row
    /// position, the operator dictionary, and the property attributes.
    fn operator(&self, element: Element, text: TextRef, form: Form) -> Operator {
        let texts = self.texts();
        let form = self
            .document
            .attribute(element, "form", texts)
            .and_then(|name| Form::from_name(name.trim()))
            .unwrap_or(form);
        let mut operator = dictionary_operator(texts.get(text), form);
        for (name, property) in [
            ("stretchy", OperatorProperties::STRETCHY),
            ("largeop", OperatorProperties::LARGE_OPERATOR),
            ("movablelimits", OperatorProperties::MOVABLE_LIMITS),
            ("fence", OperatorProperties::FENCE),
            ("separator", OperatorProperties::SEPARATOR),
        ] {
            match self.document.attribute(element, name, texts).map(str::trim) {
                Some("true") => operator.properties.set(property, true),
                Some("false") => operator.properties.set(property, false),
                _ => {}
            }
        }
        operator
    }

    fn unknown(&mut self, id: u32, depth: u32, element: Element, code: FallbackCode) {
        let unknown = self.open_unknown(code, element);
        self.row(id, depth);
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
        let count: usize = self
            .document
            .texts_inside(id)
            .map(|text| self.visible_chars(text.decoded))
            .sum();
        let mut position = 0;
        for text in self.document.texts_inside(id) {
            self.record_unknown_entities(text);
            position = self.char_tokens(text.decoded, position, count);
        }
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

/// Elements that never reach the output where they stand: annotations
/// outside the `semantics` element that chooses among them.
fn is_dropped(name: Name) -> bool {
    matches!(name, Name::Annotation | Name::AnnotationXml)
}

/// The operator form that position `position` of a row of `count` items
/// gives.
fn form_at(position: usize, count: usize) -> Form {
    if count > 1 && position == 0 {
        Form::Prefix
    } else if count > 1 && position + 1 == count {
        Form::Postfix
    } else {
        Form::Infix
    }
}

/// The operator dictionary entry for an operator in a form. An operator
/// without an entry for its form takes the entry of the first form that
/// has one, in the order infix, postfix, prefix.
fn dictionary_operator(text: &str, form: Form) -> Operator {
    let entry = [form, Form::Infix, Form::Postfix, Form::Prefix]
        .into_iter()
        .find_map(|candidate| tables::operator(text, candidate));
    Operator {
        form,
        properties: entry.map_or(OperatorProperties::NONE, |e| e.properties),
        space_before: entry.map_or(DEFAULT_OPERATOR_SPACE, |e| e.space_before),
        space_after: entry.map_or(DEFAULT_OPERATOR_SPACE, |e| e.space_after),
    }
}

fn token(class: Class, text: TextRef, variant: Variant) -> Kind {
    Kind::Token(Token {
        class,
        text,
        variant,
    })
}

/// Space characters with their widths in eighteenths of an em.
const SPACE_CHARACTERS: [(char, i32); 7] = [
    ('\u{2002}', 9),
    ('\u{2003}', 18),
    ('\u{2004}', 6),
    ('\u{2006}', 3),
    ('\u{2009}', 3),
    ('\u{200a}', 1),
    ('\u{205f}', 4),
];

/// The total width of text made only of space characters.
fn space_width(text: &str) -> Option<i32> {
    let mut total = 0_i32;
    for character in text.chars() {
        let (_, width) = SPACE_CHARACTERS
            .iter()
            .find(|(space, _)| *space == character)?;
        total = total.saturating_add(*width);
    }
    (!text.is_empty()).then_some(total)
}

/// Whitespace as MathML defines it: space, tab, line feed and carriage
/// return.
fn is_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r')
}
