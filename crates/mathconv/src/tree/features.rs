//! The features of a math tree: which traits its nodes have, recorded as
//! the nodes are stored, so that the rewrite stage can skip the rules
//! that no node of the tree could bring into play.

use super::{Class, FUNCTION_APPLICATION, Kind, TextRef, Texts, Token, Variant};
use crate::tables;

/// A set of node traits. A tree's set holds the traits of every node it
/// has stored, and may hold more: a trait is never removed when a node
/// changes or goes, and a token stored without its text counts as having
/// every trait that depends on text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features(u16);

impl Features {
    pub const NONE: Self = Self(0);
    /// A `Table` node.
    pub const TABLE: Self = Self(1);
    /// A `Phantom` node.
    pub const PHANTOM: Self = Self(1 << 1);
    /// A `Row` other than the root.
    pub const INNER_ROW: Self = Self(1 << 2);
    /// An upright identifier token of one ASCII letter.
    pub const UPRIGHT_LETTER: Self = Self(1 << 3);
    /// An upright identifier or operator token that spells a known
    /// function name, or that starts with an ASCII letter and holds a
    /// space or a character beyond ASCII, as `arg max` does.
    pub const FUNCTION_WORD: Self = Self(1 << 4);
    /// A token whose text ends in function application.
    pub const FUNCTION_APPLICATION: Self = Self(1 << 5);
    /// An operator token without text, or a token whose text starts with
    /// an invisible operator.
    pub const INVISIBLE: Self = Self(1 << 6);
    /// An operator token whose text starts with a bracket or a vertical
    /// bar.
    pub const DELIMITER: Self = Self(1 << 7);
    /// A `Style` node.
    pub const STYLE: Self = Self(1 << 8);
    /// A node that holds text the source gave as it stands, which a
    /// writer copies: a `Verbatim` node, an `Enclosure` node with names,
    /// or a `Style` node with a colour.
    pub const SOURCE_TEXT: Self = Self(1 << 9);

    /// The traits that depend on the text of a token.
    const TOKEN_TEXT: Self = Self(
        Self::UPRIGHT_LETTER.0
            | Self::FUNCTION_WORD.0
            | Self::FUNCTION_APPLICATION.0
            | Self::INVISIBLE.0
            | Self::DELIMITER.0,
    );

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether the two sets have a trait in common.
    pub const fn meets(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// The traits of a node of `kind`, stored as the root or below it,
    /// whose text lies in `texts` or is unknown when they are `None`.
    pub fn of(kind: Kind, root: bool, texts: Option<Texts>) -> Self {
        match kind {
            Kind::Table { .. } => Self::TABLE,
            Kind::Phantom { .. } => Self::PHANTOM,
            Kind::Style(style) if style.colour != TextRef::EMPTY => {
                Self::STYLE.union(Self::SOURCE_TEXT)
            }
            Kind::Style(_) => Self::STYLE,
            Kind::Verbatim(_) => Self::SOURCE_TEXT,
            Kind::Enclosure { names, .. } if names != TextRef::EMPTY => Self::SOURCE_TEXT,
            Kind::Row if !root => Self::INNER_ROW,
            Kind::Token(token) => texts.map_or(Self::TOKEN_TEXT, |texts| {
                Self::of_token(token, texts.get(token.text))
            }),
            _ => Self::NONE,
        }
    }

    fn of_token(token: Token, text: &str) -> Self {
        let operator = matches!(token.class, Class::Operator(_));
        let mut features = Self::NONE;
        let mut characters = text.chars();
        let Some(first) = characters.next() else {
            return if operator {
                Self::INVISIBLE
            } else {
                Self::NONE
            };
        };
        if first.is_ascii_alphabetic()
            && token.variant == Variant::Normal
            && (operator || token.class == Class::Identifier)
        {
            if text.len() == 1 {
                if !operator {
                    features = features.union(Self::UPRIGHT_LETTER);
                }
            } else if text.bytes().any(|byte| byte == b' ' || !byte.is_ascii())
                || tables::is_function_name(text)
            {
                features = features.union(Self::FUNCTION_WORD);
            }
        }
        if characters.next_back().unwrap_or(first) == FUNCTION_APPLICATION {
            features = features.union(Self::FUNCTION_APPLICATION);
        }
        if matches!(first, '\u{2061}'..='\u{2064}') {
            features = features.union(Self::INVISIBLE);
        }
        if operator && is_delimiter(first) {
            features = features.union(Self::DELIMITER);
        }
        features
    }
}

/// Whether a character is a bracket or a vertical bar that can delimit a
/// fence.
fn is_delimiter(character: char) -> bool {
    matches!(
        character,
        '(' | ')' | '[' | ']' | '{' | '}' | '|' | '\u{2016}' | '\u{2223}' | '\u{2225}' | '\u{2308}'
            ..='\u{230b}'
                | '\u{2329}'
                | '\u{232a}'
                | '\u{27e8}'
                | '\u{27e9}'
                | '\u{3008}'
                | '\u{3009}'
    )
}
