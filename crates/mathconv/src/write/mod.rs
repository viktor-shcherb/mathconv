//! Writers: each turns a math tree into one target format.

pub mod latex;
pub mod text;

/// Whether a character after `<` would make the pair look like a markup
/// tag: a letter, `/`, `!` or `?`.
pub fn starts_tag(next: char) -> bool {
    next.is_alphabetic() || matches!(next, '/' | '!' | '?')
}

/// Whether text contains a sequence that looks like a raw tag.
pub fn has_raw_tag(text: &str) -> bool {
    text.chars()
        .zip(text.chars().skip(1))
        .any(|(first, next)| first == '<' && starts_tag(next))
}
