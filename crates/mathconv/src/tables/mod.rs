//! Lookups in the static tables generated from `unicode.xml`.
//!
//! The tables are sorted arrays in the files beside this one, written by
//! `cargo xtask tables`. Each lookup is a binary search.

mod entities;
mod letters;
mod operators;
mod symbols;

use crate::tree::{Form, OperatorProperties, Variant};

/// The characters an HTML entity name stands for.
pub fn entity(name: &str) -> Option<&'static str> {
    entities::ENTITIES
        .binary_search_by(|(known, _)| (*known).cmp(name))
        .ok()
        .and_then(|i| entities::ENTITIES.get(i))
        .map(|(_, text)| *text)
}

/// The LaTeX command of a character outside ASCII.
pub fn symbol(character: char) -> Option<&'static str> {
    symbols::SYMBOLS
        .binary_search_by(|(known, _)| known.cmp(&character))
        .ok()
        .and_then(|i| symbols::SYMBOLS.get(i))
        .map(|(_, command)| *command)
}

/// The plain letter and variant of a styled letter, such as `x` and bold
/// for U+1D431.
pub fn plain_letter(styled: char) -> Option<(char, Variant)> {
    letters::STYLED
        .binary_search_by(|(known, _, _)| known.cmp(&styled))
        .ok()
        .and_then(|i| letters::STYLED.get(i))
        .map(|(_, plain, variant)| (*plain, *variant))
}

/// The styled letter for a plain letter in a variant.
pub fn styled_letter(plain: char, variant: Variant) -> Option<char> {
    letters::PLAIN
        .binary_search_by(|(known, known_variant, _)| {
            (*known, known_variant.name()).cmp(&(plain, variant.name()))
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

/// The dictionary entry of an operator in a form.
pub fn operator(text: &str, form: Form) -> Option<OperatorEntry> {
    operators::OPERATORS
        .binary_search_by(|(known, known_form, ..)| {
            (*known, known_form.name()).cmp(&(text, form.name()))
        })
        .ok()
        .and_then(|i| operators::OPERATORS.get(i))
        .map(|(_, _, before, after, properties)| OperatorEntry {
            space_before: *before,
            space_after: *after,
            properties: *properties,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted<T, K: Ord>(items: &[T], key: impl Fn(&T) -> K) -> bool {
        items.windows(2).all(|pair| match pair {
            [a, b] => key(a) < key(b),
            _ => true,
        })
    }

    #[test]
    fn tables_are_sorted_by_their_search_keys() {
        assert!(sorted(entities::ENTITIES, |(name, _)| *name));
        assert!(sorted(symbols::SYMBOLS, |(character, _)| *character));
        assert!(sorted(letters::STYLED, |(styled, ..)| *styled));
        assert!(sorted(letters::PLAIN, |(plain, variant, _)| (
            *plain,
            variant.name()
        )));
        assert!(sorted(operators::OPERATORS, |(text, form, ..)| (
            *text,
            form.name()
        )));
    }

    #[test]
    fn lookups_find_known_entries() {
        assert_eq!(entity("alpha"), Some("\u{3b1}"));
        assert_eq!(entity("nosuchname"), None);
        assert_eq!(symbol('\u{2264}'), Some("\\leq"));
        assert_eq!(plain_letter('\u{1d431}'), Some(('x', Variant::Bold)));
        assert_eq!(plain_letter('\u{211d}'), Some(('R', Variant::DoubleStruck)));
        assert_eq!(styled_letter('x', Variant::Bold), Some('\u{1d431}'));
        assert_eq!(
            operator("+", Form::Infix).map(|e| (e.space_before, e.space_after)),
            Some((4, 4))
        );
    }
}
