//! Lookups in the static tables generated from `unicode.xml`.
//!
//! The tables are sorted arrays in the files beside this one, written by
//! `cargo xtask tables`. Each lookup is a binary search.
//!
//! The tables here describe characters, names and operators for every
//! format: the operator dictionary, the styled letters, the known
//! function names and the classes of characters. What a single format
//! spells differently sits in a side table keyed the same way, such as
//! [`latex`], the LaTeX command of each character.

mod characters;
mod compositions;
// The names of entities, for the readers of formats written in XML.
#[cfg(feature = "read-mathml")]
mod entities;
mod functions;
#[cfg(any(feature = "read-latex", feature = "write-latex"))]
pub mod latex;
mod letters;
mod operators;

use crate::tree::{Form, Operator, OperatorProperties, Stated, Variant};

/// Compares two keys of a table by their bytes, as `str` orders them.
/// The keys are a few bytes long, which a loop compares faster than a
/// call to compare memory.
fn compare(known: &str, text: &str) -> std::cmp::Ordering {
    known.bytes().cmp(text.bytes())
}

/// The characters an HTML entity name stands for.
#[cfg(feature = "read-mathml")]
pub fn entity(name: &str) -> Option<&'static str> {
    entities::ENTITIES
        .binary_search_by(|(known, _)| compare(known, name))
        .ok()
        .and_then(|i| entities::ENTITIES.get(i))
        .map(|(_, text)| *text)
}

/// Space characters with their widths in eighteenths of an em. The
/// space and the no-break space are the interword space of text, a third
/// of an em, and the four-per-em space is the medium space that KaTeX
/// writes. The en quad, the em quad and the ideographic space have the
/// width of the en space, the em space and the em; the figure space and
/// the punctuation space take the width of a digit and of a full stop
/// in a typical font, and the narrow no-break space that of a thin space.
const SPACE_CHARACTERS: [(char, i32); 16] = [
    (' ', 6),
    ('\u{a0}', 6),
    ('\u{2000}', 9),
    ('\u{2001}', 18),
    ('\u{2002}', 9),
    ('\u{2003}', 18),
    ('\u{2004}', 6),
    ('\u{2005}', 4),
    ('\u{2006}', 3),
    ('\u{2007}', 9),
    ('\u{2008}', 5),
    ('\u{2009}', 3),
    ('\u{200a}', 1),
    ('\u{202f}', 3),
    ('\u{205f}', 4),
    ('\u{3000}', 18),
];

/// The width of a space character in eighteenths of an em, when the
/// character is one.
pub fn space_character_width(character: char) -> Option<i32> {
    // Every character from the exclamation mark to the last of ASCII and
    // the Latin-1 controls is no space; most text is of these.
    if ('!'..'\u{a0}').contains(&character) {
        return None;
    }
    SPACE_CHARACTERS
        .iter()
        .find(|(space, _)| *space == character)
        .map(|(_, width)| *width)
}

/// The lengths of the shortest and the longest known function name.
pub const FUNCTION_NAME_LENGTHS: (usize, usize) = name_lengths(functions::FUNCTIONS);

const fn name_lengths(names: &[&str]) -> (usize, usize) {
    match names {
        [] => (usize::MAX, 0),
        [first, rest @ ..] => {
            let (shortest, longest) = name_lengths(rest);
            let length = first.len();
            (
                if length < shortest { length } else { shortest },
                if length > longest { length } else { longest },
            )
        }
    }
}

/// Whether a name is a known function name, such as `sin`.
pub fn is_function_name(name: &str) -> bool {
    functions::FUNCTIONS
        .binary_search_by(|known| compare(known, name))
        .is_ok()
}

/// The length of the first word of a known function name that TeX sets
/// as two words with a thin space between them: `lim` of `limsup`,
/// which is `lim\,sup`.
pub fn second_word_at(name: &str) -> Option<usize> {
    matches!(name, "liminf" | "limsup").then_some(3)
}

/// Whether LaTeX sets the items below and above a known function name
/// as limits, as it does for `lim`.
pub fn takes_limits(name: &str) -> bool {
    functions::LIMITS.binary_search(&name).is_ok()
}

/// Whether a character is a horizontal brace, as `\overbrace` and
/// `\underbrace` set above and below an item.
pub fn is_horizontal_brace(text: &str) -> bool {
    matches!(text, "\u{23de}" | "\u{23df}" | "\u{fe37}" | "\u{fe38}")
}

/// Whether a known function name is also a common unit or abbreviation.
pub fn is_unit_name(name: &str) -> bool {
    functions::UNITS.binary_search(&name).is_ok()
}

/// Whether the character is a Greek letter of mathematics, such as `π`.
pub fn is_greek_letter(character: char) -> bool {
    ('\u{370}'..='\u{3ff}').contains(&character) && in_ranges(characters::GREEK_LETTERS, character)
}

/// Whether the character is a symbol of mathematics that has a name of
/// its own, such as `≤`, as opposed to a letter or to a character that
/// math writes as an ASCII one, such as the minus sign.
pub fn is_math_symbol(character: char) -> bool {
    in_ranges(characters::MATH_SYMBOLS, character)
}

/// Whether text of this character alone is math that an author typed as
/// text: a punctuation mark, a Greek letter or a symbol with a name of
/// its own. The MathML reader reads an `mtext` of it as an `mo` or `mi`.
#[cfg(any(feature = "read-mathml", feature = "write-mathml"))]
pub fn is_math_as_text(character: char) -> bool {
    matches!(character, '.' | ',' | ';' | ':' | '!' | '?')
        || is_greek_letter(character)
        || is_math_symbol(character)
}

/// Whether the character changes nothing of what is drawn, so that
/// lowering leaves it out of every token and text.
pub fn is_dropped(character: char) -> bool {
    in_ranges(characters::DROPPED, character)
}

/// Whether a character never reaches the output: a C0 or C1 control
/// other than the whitespace characters tab, line feed and carriage
/// return, or one of the invisible format characters that
/// `command-choices.txt` lists, such as the zero width space and the
/// byte order mark.
pub fn is_left_out(character: char) -> bool {
    (character.is_control() && !matches!(character, '\t' | '\n' | '\r')) || is_dropped(character)
}

/// The character that a Unicode superscript or subscript digit or sign
/// stands for, and whether it is a superscript.
pub fn script_character(c: char) -> Option<(char, bool)> {
    // Every character below the superscript two is none.
    if c < '\u{b2}' {
        return None;
    }
    Some(match c {
        '\u{2070}' => ('0', true),
        '\u{b9}' => ('1', true),
        '\u{b2}' => ('2', true),
        '\u{b3}' => ('3', true),
        '\u{2074}'..='\u{2079}' => (
            char::from_u32(u32::from(c) - 0x2074 + u32::from('4'))?,
            true,
        ),
        '\u{207a}' => ('+', true),
        '\u{207b}' => ('-', true),
        '\u{207c}' => ('=', true),
        '\u{2080}'..='\u{2089}' => (
            char::from_u32(u32::from(c) - 0x2080 + u32::from('0'))?,
            false,
        ),
        '\u{208a}' => ('+', false),
        '\u{208b}' => ('-', false),
        '\u{208c}' => ('=', false),
        _ => return None,
    })
}

/// Whether a character of text, or of a token among other characters,
/// is left out: a control character or an invisible operator.
pub fn is_left_out_of_text(character: char) -> bool {
    is_left_out(character) || matches!(character, '\u{2061}'..='\u{2064}')
}

/// Whether a character is an opening bracket that pairs with a closing
/// one of its own, as `(` and `⟨` do.
pub fn opens(c: char) -> bool {
    matches!(
        c,
        '(' | '[' | '{' | '\u{27e8}' | '\u{230a}' | '\u{2308}' | '\u{27e6}'
    )
}

/// Whether a character is a closing bracket that pairs with an opening
/// one of its own, as `)` and `⟩` do.
pub fn closes(c: char) -> bool {
    matches!(
        c,
        ')' | ']' | '}' | '\u{27e9}' | '\u{230b}' | '\u{2309}' | '\u{27e7}'
    )
}

/// Whether two characters touching read as one symbol in typed text,
/// such as `<=` for `≤`: the first two characters of each pair that
/// the text reader reads as a symbol.
pub fn forms_pair(first: char, second: char) -> bool {
    matches!(
        (first, second),
        ('<', '=' | '-') | ('>' | '!', '=') | ('-' | '=', '>') | ('+', '-')
    )
}

/// Whether the character lies in one of the sorted ranges. Most
/// characters a formula holds lie below the first range, and the test
/// ends there for them.
pub(super) fn in_ranges(ranges: &[(char, char)], character: char) -> bool {
    if ranges.first().is_none_or(|(first, _)| character < *first) {
        return false;
    }
    let end = ranges.partition_point(|(first, _)| *first <= character);
    end.checked_sub(1)
        .and_then(|i| ranges.get(i))
        .is_some_and(|(_, last)| character <= *last)
}

/// The character that Unicode composes from a base character and a
/// combining mark, such as `é` from `e` and U+0301.
pub fn compose(base: char, mark: char) -> Option<char> {
    compositions::COMPOSITIONS
        .binary_search_by(|(known_base, known_mark, _)| {
            (*known_base, *known_mark).cmp(&(base, mark))
        })
        .ok()
        .and_then(|i| compositions::COMPOSITIONS.get(i))
        .map(|(_, _, composed)| *composed)
}

/// The most combining accents at the end of one token that become
/// nested `UnderOver` nodes. The bound keeps the math tree within the
/// depth that later stages expect.
#[cfg(any(feature = "read-mathml", feature = "read-latex", feature = "read-text"))]
pub const MAX_ACCENTS: usize = 4;

/// Whether a character is a combining mark.
#[cfg(any(feature = "read-mathml", feature = "read-latex", feature = "read-text"))]
pub fn is_combining(character: char) -> bool {
    matches!(character, '\u{300}'..='\u{36f}' | '\u{20d0}'..='\u{20ff}')
}

/// Whether a character is a combining mark that the operator dictionary
/// lists as an accent.
#[cfg(any(feature = "read-mathml", feature = "read-latex", feature = "read-text"))]
pub fn is_combining_accent(character: char) -> bool {
    let mut buffer = [0; 4];
    is_combining(character)
        && operator(character.encode_utf8(&mut buffer), Form::Postfix)
            .is_some_and(|entry| entry.properties.contains(OperatorProperties::ACCENT))
}

/// Whether a combining accent is set below its base.
#[cfg(any(feature = "read-mathml", feature = "read-latex", feature = "read-text"))]
pub fn is_accent_below(accent: char) -> bool {
    matches!(accent, '\u{331}' | '\u{332}')
}

/// The FNV-1a hash of a name, from byte `skip` on, which the indexes of
/// [`name_index`] and of the operator dictionary use.
pub const fn name_hash(name: &[u8], skip: usize) -> usize {
    let mut hash: u32 = 0x811c_9dc5;
    let mut at = skip;
    while at < name.len() {
        // The loop bound keeps the index in range.
        #[allow(clippy::indexing_slicing, reason = "at < name.len()")]
        let byte = name[at];
        hash = (hash ^ byte as u32).wrapping_mul(0x0100_0193);
        at += 1;
    }
    hash as usize
}

/// An open-addressing index of a table of `(name, value)` pairs, built
/// at compile time: `$slots` slots, a power of two, each the position of
/// an entry or `u16::MAX`. A name is hashed from byte `$skip` on, so that
/// a table of commands can keep their backslash.
#[cfg(feature = "read-latex")]
macro_rules! name_index {
    ($table:expr, $slots:expr, $skip:expr) => {{
        assert!($table.len() < u16::MAX as usize && $table.len() * 2 <= $slots);
        let mut index = [u16::MAX; $slots];
        let mut entry = 0;
        while entry < $table.len() {
            let mut slot =
                $crate::tables::name_hash($table[entry].0.as_bytes(), $skip) & ($slots - 1);
            while index[slot] != u16::MAX {
                slot = (slot + 1) & ($slots - 1);
            }
            // Tables hold fewer entries than `u16::MAX`.
            #[allow(clippy::cast_possible_truncation, reason = "a table is small")]
            let position = entry as u16;
            index[slot] = position;
            entry += 1;
        }
        index
    }};
}
#[cfg(feature = "read-latex")]
pub(crate) use name_index;

/// The value of `name` in a table indexed by [`name_index`], whose names
/// carry `skip` bytes before the name looked up.
#[cfg(feature = "read-latex")]
pub fn find_by_name<'t, T>(
    table: &'t [(&str, T)],
    index: &[u16],
    skip: usize,
    name: &str,
) -> Option<&'t T> {
    let mask = index.len().wrapping_sub(1);
    let mut slot = name_hash(name.as_bytes(), 0) & mask;
    loop {
        let entry = *index.get(slot)?;
        let (known, value) = table.get(usize::from(entry))?;
        if known.get(skip..) == Some(name) {
            return Some(value);
        }
        slot = (slot + 1) & mask;
    }
}

/// The character that negates a relation, as `\not` does, such as U+2260
/// for `=`.
#[cfg(feature = "read-latex")]
pub fn negate(relation: char) -> Option<char> {
    compositions::NEGATIONS
        .binary_search_by(|(known, _)| known.cmp(&relation))
        .ok()
        .and_then(|i| compositions::NEGATIONS.get(i))
        .map(|(_, negated)| *negated)
}

/// The base character and combining mark of a character that Unicode
/// composes from them, such as `e` and U+0301 for `é`.
pub fn decompose(composed: char) -> Option<(char, char)> {
    compositions::DECOMPOSITIONS
        .binary_search_by(|(known, _, _)| known.cmp(&composed))
        .ok()
        .and_then(|i| compositions::DECOMPOSITIONS.get(i))
        .map(|(_, base, mark)| (*base, *mark))
}

/// The plain letter and variant of a styled letter, such as `x` and bold
/// for U+1D431.
pub fn plain_letter(styled: char) -> Option<(char, Variant)> {
    // Most characters lie below the first styled letter, so most lookups
    // end here.
    if letters::STYLED
        .first()
        .is_none_or(|(first, ..)| styled < *first)
    {
        return None;
    }
    letters::STYLED
        .binary_search_by(|(known, _, _)| known.cmp(&styled))
        .ok()
        .and_then(|i| letters::STYLED.get(i))
        .map(|(_, plain, variant)| (*plain, *variant))
}

/// Variation selector 2, which after a script capital asks for its
/// roundhand style, the style of `\mathscr`.
pub const ROUNDHAND: char = '\u{fe01}';

/// Whether `selector` after `letter` picks a style of a script capital:
/// variation selector 1 the chancery style of `\mathcal`, variation
/// selector 2 the roundhand style of `\mathscr`. Unicode defines the two
/// sequences for the script capitals only.
pub fn is_script_style_selector(letter: char, selector: char) -> bool {
    matches!(selector, '\u{fe00}' | ROUNDHAND)
        && matches!(plain_letter(letter), Some((plain, Variant::Script)) if plain.is_ascii_uppercase())
}

/// The styled letter for a plain letter in a variant.
pub fn styled_letter(plain: char, variant: Variant) -> Option<char> {
    letters::PLAIN
        .binary_search_by(|(known, known_variant, _)| {
            (*known, *known_variant).cmp(&(plain, variant))
        })
        .ok()
        .and_then(|i| letters::PLAIN.get(i))
        .map(|(_, _, styled)| *styled)
}

/// An entry of the operator dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperatorEntry {
    pub space_before: u8,
    pub space_after: u8,
    pub properties: OperatorProperties,
}

/// The dictionary entry of an operator in a form. When the dictionary
/// lists the operator only in other forms, the entry of the first of
/// infix, postfix and prefix that it lists applies.
pub fn operator(text: &str, form: Form) -> Option<OperatorEntry> {
    let mut chosen = None;
    for (_, known_form, before, after, properties) in entries(text) {
        let rank = if *known_form == form {
            0
        } else {
            match known_form {
                Form::Infix => 1,
                Form::Postfix => 2,
                Form::Prefix => 3,
            }
        };
        if chosen.is_none_or(|(best, _)| rank < best) {
            chosen = Some((
                rank,
                OperatorEntry {
                    space_before: *before,
                    space_after: *after,
                    properties: *properties,
                },
            ));
        }
    }
    chosen.map(|(_, entry)| entry)
}

/// Space on each side of an infix operator that the dictionary does not
/// list, in eighteenths of an em: the space of a relation. Such an
/// operator gets no space in prefix or postfix form.
const DEFAULT_OPERATOR_SPACE: u8 = 5;

/// Whether an operator with this text is invisible: it is empty, or
/// made of invisible operators only (function application, invisible
/// times, invisible separator and invisible plus).
pub fn is_invisible_operator(text: &str) -> bool {
    text.chars().all(|c| matches!(c, '\u{2061}'..='\u{2064}'))
}

/// The forms in which the dictionary lists an operator, as a set of bits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Forms(u8);

impl Forms {
    const fn bit(form: Form) -> u8 {
        match form {
            Form::Prefix => 1,
            Form::Infix => 2,
            Form::Postfix => 4,
        }
    }

    /// Whether the dictionary lists the operator in exactly this form.
    pub fn has(self, form: Form) -> bool {
        self.0 & Self::bit(form) != 0
    }

    /// Whether the dictionary lists the operator in at most one form.
    pub fn is_single(self) -> bool {
        self.0 & self.0.wrapping_sub(1) == 0
    }

    /// Whether the operator is a sign: the dictionary lists it in prefix
    /// and in infix form and never as a postfix operator, as it does `+`,
    /// `-`, `±` and `∓`. A sign that follows an operator is a prefix
    /// operator.
    pub fn is_sign(self) -> bool {
        self.has(Form::Prefix) && self.has(Form::Infix) && !self.has(Form::Postfix)
    }

    /// Whether the operator can end an operand: the dictionary lists it
    /// in postfix form, as it does a closing bracket and `!`, or does not
    /// list it. An operator that the dictionary lists only in other forms,
    /// such as `=`, `,` or an opening bracket, cannot.
    pub fn ends_operand(self) -> bool {
        self.0 == 0 || self.has(Form::Postfix)
    }
}

/// The forms in which the dictionary lists an operator.
pub fn forms(text: &str) -> Forms {
    Forms(
        entries(text)
            .iter()
            .fold(0, |forms, (_, form, ..)| forms | Forms::bit(*form)),
    )
}

/// The slots of [`OPERATOR_INDEX`], a power of two.
const OPERATOR_SLOTS: usize = 2048;

/// The bits of a slot of [`OPERATOR_INDEX`] that hold the position of
/// an entry; the bits above them hold the number of entries.
const POSITION_BITS: u32 = 13;

/// An open-addressing index of the operator dictionary: for each text,
/// the position of its first entry and the number of its entries, in the
/// slot of its hash or after it. An empty slot is `u16::MAX`. The first
/// 128 slots hold the texts of one ASCII character, each in the slot of
/// its byte, since most operators are one; the other texts hash to the
/// slots after them.
#[allow(
    clippy::indexing_slicing,
    reason = "the loops stay within their bounds"
)]
const OPERATOR_INDEX: [u16; OPERATOR_SLOTS] = {
    let table = operators::OPERATORS;
    assert!(table.len() < (1 << POSITION_BITS) - 1 && table.len() < OPERATOR_SLOTS);
    let mut index = [u16::MAX; OPERATOR_SLOTS];
    let mut entry = 0;
    while entry < table.len() {
        let text = table[entry].0.as_bytes();
        let mut count = 1;
        while entry + count < table.len() && same_bytes(table[entry + count].0.as_bytes(), text) {
            count += 1;
        }
        assert!(count < 1 << (16 - POSITION_BITS));
        let mut slot = match text {
            [byte] if byte.is_ascii() => *byte as usize,
            _ => hashed_slot(text),
        };
        while index[slot] != u16::MAX {
            slot = next_slot(slot);
        }
        // The assertions above keep the position and count in range.
        #[allow(clippy::cast_possible_truncation, reason = "the table is small")]
        let packed = (count << POSITION_BITS | entry) as u16;
        index[slot] = packed;
        entry += count;
    }
    index
};

/// The number of slots of [`OPERATOR_INDEX`] that hold the texts of one
/// ASCII character.
const ASCII_SLOTS: usize = 128;

/// The slot of [`OPERATOR_INDEX`] where the search for a text that is
/// not one ASCII character starts.
const fn hashed_slot(text: &[u8]) -> usize {
    ASCII_SLOTS + name_hash(text, 0) % (OPERATOR_SLOTS - ASCII_SLOTS)
}

/// The slot of [`OPERATOR_INDEX`] after `slot` among the hashed slots.
const fn next_slot(slot: usize) -> usize {
    if slot + 1 == OPERATOR_SLOTS {
        ASCII_SLOTS
    } else {
        slot + 1
    }
}

/// Whether two byte strings are equal, at compile time.
#[allow(
    clippy::indexing_slicing,
    reason = "the loop stays within both lengths"
)]
const fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut at = 0;
    while at < a.len() {
        if a[at] != b[at] {
            return false;
        }
        at += 1;
    }
    true
}

/// The entries of the operator dictionary for an operator, one for each
/// form that it lists.
fn entries(text: &str) -> &'static [(&'static str, Form, u8, u8, OperatorProperties)] {
    let table = operators::OPERATORS;
    let found = |packed: u16| {
        let start = usize::from(packed & ((1 << POSITION_BITS) - 1));
        let count = usize::from(packed >> POSITION_BITS);
        table.get(start..start + count).unwrap_or(&[])
    };
    if let [byte] = text.as_bytes() {
        // An empty slot holds no entries: its count bits are all set and
        // its position lies beyond the table.
        return OPERATOR_INDEX
            .get(usize::from(*byte))
            .map_or(&[], |&packed| found(packed));
    }
    let mut slot = hashed_slot(text.as_bytes());
    loop {
        let Some(&packed) = OPERATOR_INDEX.get(slot) else {
            return &[];
        };
        let start = usize::from(packed & ((1 << POSITION_BITS) - 1));
        let Some((known, ..)) = table.get(start) else {
            return &[];
        };
        if *known == text {
            return found(packed);
        }
        slot = next_slot(slot);
    }
}

/// Whether `text` is one letter-like character: a letter, or one of
/// the symbols that stand for quantities, such as infinity and the
/// partial differential.
#[inline]
pub fn is_letter_like(text: &str) -> bool {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => is_letter_like_character(c),
        _ => false,
    }
}

/// Whether `c` is a letter, or one of the symbols that stand for
/// quantities, such as infinity and the partial differential.
#[inline]
pub fn is_letter_like_character(c: char) -> bool {
    match c {
        // The quantity symbols and the Greek letters, without a table
        // search.
        '\u{221e}'
        | '\u{2202}'
        | '\u{2207}'
        | '\u{2205}'
        | '\u{2300}'
        | '\u{391}'..='\u{3a1}'
        | '\u{3a3}'..='\u{3a9}'
        | '\u{3b1}'..='\u{3c9}' => true,
        // Punctuation and the invisible operators, arrows, mathematical
        // operators, technical symbols, shapes and the supplemental
        // mathematical blocks hold no letters, and most operators lie
        // there.
        '\u{2000}'..='\u{2070}' | '\u{2190}'..='\u{23ff}' | '\u{25a0}'..='\u{2bff}' => false,
        // The letters of Latin-1, without a table search.
        '\0'..='\u{ff}' => {
            c.is_ascii_alphabetic()
                || matches!(c, '\u{aa}' | '\u{b5}' | '\u{ba}' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{ff}')
        }
        _ => c.is_alphabetic(),
    }
}

/// Whether `text`, a text that the operator dictionary lists, is
/// letter-like: one of the modifier letters, the double-struck
/// differentials, the partial differential and nabla. It agrees with
/// [`is_letter_like`] on the dictionary and reads only bytes.
#[inline]
pub fn is_letter_like_operator(text: &str) -> bool {
    matches!(
        text.as_bytes(),
        [0xcb, 0x86..=0x8d] | [0xe2, 0x85, 0x85 | 0x86] | [0xe2, 0x88, 0x82 | 0x87]
    )
}

/// Whether a symbol written as `text` is an operator: it is in the
/// operator dictionary and is not letter-like.
pub fn is_operator_symbol(text: &str) -> bool {
    !is_letter_like(text) && operator(text, Form::Infix).is_some()
}

/// The operator dictionary entry for an operator in a form.
pub fn dictionary_operator(text: &str, form: Form) -> Operator {
    let entry = operator(text, form);
    let default_space = if form == Form::Infix {
        DEFAULT_OPERATOR_SPACE
    } else {
        0
    };
    Operator {
        form,
        properties: entry.map_or(OperatorProperties::NONE, |e| {
            e.properties.union(OperatorProperties::DICTIONARY_SPACING)
        }),
        space_before: entry.map_or(default_space, |e| e.space_before),
        space_after: entry.map_or(default_space, |e| e.space_after),
        stated: Stated::NONE,
        size: 0,
    }
}

/// An operator moved to another form: the dictionary entry of the new
/// form, with the property attributes that set the operator's properties
/// away from the entry of its old form kept.
pub fn operator_in_form(operator: Operator, text: &str, form: Form) -> Operator {
    let before = dictionary_operator(text, operator.form);
    let after = dictionary_operator(text, form);
    let set_by_markup = operator
        .properties
        .differing(before.properties)
        .without(OperatorProperties::DICTIONARY_SPACING);
    Operator {
        properties: after.properties.differing(set_by_markup),
        size: operator.size,
        stated: operator.stated,
        ..after
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_operator_starts_with_an_ascii_letter_or_digit() {
        assert!(
            operators::OPERATORS
                .iter()
                .all(|(text, ..)| !text.starts_with(|c: char| c.is_ascii_alphanumeric()))
        );
    }

    #[test]
    fn letter_like_operators_are_known() {
        for (text, ..) in operators::OPERATORS {
            assert_eq!(
                is_letter_like_operator(text),
                is_letter_like(text),
                "{text:?}"
            );
        }
    }

    #[test]
    fn letter_like_agrees_with_alphabetic() {
        let quantities = ['\u{221e}', '\u{2202}', '\u{2207}', '\u{2205}', '\u{2300}'];
        for character in (0..=0x10_ffff).filter_map(char::from_u32) {
            let expected = character.is_alphabetic() || quantities.contains(&character);
            assert_eq!(
                is_letter_like(character.encode_utf8(&mut [0; 4])),
                expected,
                "{character:?}"
            );
        }
    }

    fn sorted<T, K: Ord>(items: &[T], key: impl Fn(&T) -> K) -> bool {
        items.windows(2).all(|pair| match pair {
            [a, b] => key(a) < key(b),
            _ => true,
        })
    }

    #[test]
    fn tables_are_sorted_by_their_search_keys() {
        #[cfg(feature = "read-mathml")]
        assert!(sorted(entities::ENTITIES, |(name, _)| *name));
        for ranges in [
            characters::DROPPED,
            characters::GREEK_LETTERS,
            characters::MATH_SYMBOLS,
        ] {
            assert!(sorted(ranges, |(first, _)| *first));
        }
        assert!(sorted(compositions::DECOMPOSITIONS, |(composed, ..)| {
            *composed
        }));
        assert!(sorted(letters::STYLED, |(styled, ..)| *styled));
        assert!(sorted(letters::PLAIN, |(plain, variant, _)| (
            *plain, *variant
        )));
        assert!(sorted(functions::FUNCTIONS, |name| *name));
        assert!(sorted(functions::UNITS, |name| *name));
        assert!(sorted(operators::OPERATORS, |(text, form, ..)| (
            *text, *form
        )));
    }

    #[test]
    fn lookups_find_known_entries() {
        #[cfg(feature = "read-mathml")]
        {
            assert_eq!(entity("alpha"), Some("\u{3b1}"));
            assert_eq!(entity("nosuchname"), None);
        }
        assert!(is_math_symbol('\u{2264}'));
        assert!(
            !is_math_symbol('\u{2212}'),
            "the minus sign is written as `-`"
        );
        assert!(!is_math_symbol('\u{131}'), "the dotless i is a letter");
        assert!(is_greek_letter('\u{3c0}'));
        assert!(!is_greek_letter('p'));
        assert_eq!(plain_letter('\u{1d431}'), Some(('x', Variant::Bold)));
        assert_eq!(plain_letter('\u{211d}'), Some(('R', Variant::DoubleStruck)));
        assert_eq!(styled_letter('x', Variant::Bold), Some('\u{1d431}'));
        assert_eq!(
            operator("+", Form::Infix).map(|e| (e.space_before, e.space_after)),
            Some((4, 4))
        );
        assert_eq!(
            operator("=", Form::Prefix).map(|e| (e.space_before, e.space_after)),
            Some((5, 5)),
            "an operator listed only in infix form takes its infix entry"
        );
        assert_eq!(operator("nosuchoperator", Form::Infix), None);
        assert!(forms("+").has(Form::Prefix));
        assert!(!forms("+").has(Form::Postfix));
        assert!(!forms("nosuchoperator").has(Form::Infix));
        for sign in ["+", "-", "\u{b1}", "\u{2213}", "\u{2212}"] {
            assert!(forms(sign).is_sign(), "{sign} is a sign");
        }
        for other in [
            "=",
            ",",
            "(",
            "!",
            "|",
            "\u{2211}",
            "\u{ac}",
            "nosuchoperator",
        ] {
            assert!(!forms(other).is_sign(), "{other} is no sign");
        }
        for ends in [")", "]", "!", "\u{2032}", "|", "\u{221e}", "nosuchoperator"] {
            assert!(forms(ends).ends_operand(), "{ends} can end an operand");
        }
        for cannot in ["=", ",", "(", "+", "\u{2192}", "\u{2211}", "\u{2061}"] {
            assert!(
                !forms(cannot).ends_operand(),
                "{cannot} cannot end an operand"
            );
        }
        assert!(is_function_name("sin"));
        assert!(is_function_name("Pr"));
        assert!(!is_function_name("sgn"));
        assert!(is_unit_name("min"));
        assert!(!is_unit_name("sin"));
        assert_eq!(compose('e', '\u{301}'), Some('\u{e9}'));
        assert_eq!(compose('x', '\u{301}'), None);
        assert_eq!(decompose('\u{e9}'), Some(('e', '\u{301}')));
        assert_eq!(decompose('e'), None);
        assert!(takes_limits("lim"));
        assert!(!takes_limits("sin"));
    }
}
