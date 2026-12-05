//! Entities and character references: `&alpha;`, `&#945;` and `&#x3B1;`.

use crate::tables;
use crate::tree::TextRef;

/// Decodes the input range `start..end`, replacing entities and character
/// references. Text with references is written to the end of `scratch`.
/// Returns the decoded text and whether a reference was kept as literal
/// text because it names no character.
pub fn decode(input: &str, start: usize, end: usize, scratch: &mut String) -> (TextRef, bool) {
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
