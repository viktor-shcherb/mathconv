//! The LaTeX column of the character tables: the command of each
//! character, the character of each command, and what LaTeX renderers
//! can draw.

mod commands;

use super::in_ranges;

/// The character that a control word reads as, by its name without the
/// backslash, such as `≤` for `le`.
#[cfg(feature = "read-latex")]
pub fn reading(name: &str) -> Option<char> {
    super::find_by_name(commands::READINGS, &READING_INDEX, 1, name).copied()
}

/// The index of [`commands::READINGS`] by name without the backslash.
#[cfg(feature = "read-latex")]
#[allow(
    clippy::indexing_slicing,
    reason = "the index is built at compile time"
)]
static READING_INDEX: [u16; 1024] = super::name_index!(commands::READINGS, 1024, 1);

/// The LaTeX command of a character outside ASCII.
pub fn symbol(character: char) -> Option<&'static str> {
    commands::SYMBOLS
        .binary_search_by(|(known, _)| known.cmp(&character))
        .ok()
        .and_then(|i| commands::SYMBOLS.get(i))
        .map(|(_, command)| *command)
}

/// The character that a character outside ASCII reads back as from
/// what [`symbol`] writes for it, where that is another one, such as `⋅`
/// for the middle dot written as `\cdot`.
pub fn reread(character: char) -> Option<char> {
    commands::reread(character)
}

/// The LaTeX command of a character outside ASCII that is an
/// identifier, where it differs from [`symbol`]: the bottom element
/// `\bot` is an identifier, and the relation `\perp` is not.
pub fn identifier_symbol(character: char) -> Option<&'static str> {
    commands::IDENTIFIER_SYMBOLS
        .binary_search_by(|(known, _)| known.cmp(&character))
        .ok()
        .and_then(|i| commands::IDENTIFIER_SYMBOLS.get(i))
        .map(|(_, command)| *command)
}

/// Whether a renderer rejects the character of the symbol table
/// inside `\text`, so that only math mode draws it.
pub fn is_math_only(character: char) -> bool {
    // Text is mostly of characters below the first of them.
    commands::MATH_ONLY
        .first()
        .is_some_and(|first| character >= *first)
        && commands::MATH_ONLY.binary_search(&character).is_ok()
}

/// Whether no renderer can show the character, so that the output
/// leaves it out and records it.
pub fn is_omitted(character: char) -> bool {
    in_ranges(commands::OMITTED, character)
}

/// The spacing commands with their widths in eighteenths of an em,
/// by width: the command for negative space first, then the others
/// from the narrowest.
pub fn spaces() -> &'static [(i32, &'static str)] {
    commands::SPACES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sorted_by_their_search_keys() {
        for table in [commands::SYMBOLS, commands::IDENTIFIER_SYMBOLS] {
            assert!(table.windows(2).all(|pair| match pair {
                [a, b] => a.0 < b.0,
                _ => true,
            }));
        }
    }

    #[test]
    #[cfg(feature = "read-latex")]
    fn readings_are_sorted_and_found() {
        assert!(commands::READINGS.windows(2).all(|pair| match pair {
            [a, b] => a.0.get(1..) < b.0.get(1..),
            _ => true,
        }));
        assert_eq!(reading("le"), Some('\u{2264}'));
        assert_eq!(reading("leq"), Some('\u{2264}'));
        assert_eq!(reading("alpha"), Some('\u{3b1}'));
        assert_eq!(reading("frac"), None);
    }

    #[test]
    fn lookups_find_known_entries() {
        assert_eq!(symbol('\u{2264}'), Some("\\leq"));
        assert_eq!(symbol('\u{22a5}'), Some("\\perp"));
        assert_eq!(identifier_symbol('\u{22a5}'), Some("\\bot"));
        assert_eq!(identifier_symbol('\u{2264}'), None);
    }
}
