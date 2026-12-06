//! What the writers of every format know about under and over
//! constructs: which marks are accents and braces, and which bases take
//! their items as limits. Each format spells the result in its own
//! `under_over` function.

use super::{Format, Writer};
use crate::tables;
use crate::tree::{Class, Form, Kind, NodeId, OperatorProperties, TextRef, Token, Variant};

/// The base, the item below and the item above of an `UnderOver` node.
#[derive(Clone, Copy)]
pub struct Items {
    pub base: NodeId,
    pub below: NodeId,
    pub above: NodeId,
}

/// The children of an `UnderOver` node. A row of one item, such as the
/// one that a function name and its application leave, stands for the
/// item.
pub fn items<F: Format>(w: &Writer<'_, F>, id: NodeId) -> Option<Items> {
    let mut children = w.tree.children(id);
    Some(Items {
        base: w.sole(children.next()?),
        below: w.sole(children.next()?),
        above: w.sole(children.next()?),
    })
}

/// The accents that LaTeX has a command for, by the mark that draws
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    Hat,
    Tilde,
    /// A line: over or under the base.
    Bar,
    /// An arrow pointing right, left, or both ways.
    Right,
    Left,
    Both,
    Dot,
    Ddot,
    Dddot,
    Ddddot,
    Check,
    Breve,
    Acute,
    Grave,
    Ring,
}

impl Accent {
    /// The accent a character draws when it is set above a base.
    fn of(character: char) -> Option<Self> {
        Some(match character {
            '^' | '\u{2c6}' | '\u{302}' => Accent::Hat,
            '~' | '\u{2dc}' | '\u{303}' => Accent::Tilde,
            '_' | '\u{af}' | '\u{2c9}' | '\u{304}' | '\u{305}' | '\u{331}' | '\u{332}'
            | '\u{203e}' | '\u{2015}' => Accent::Bar,
            '\u{2192}' | '\u{20d7}' => Accent::Right,
            '\u{2190}' | '\u{20d6}' => Accent::Left,
            '\u{2194}' | '\u{20e1}' => Accent::Both,
            '\u{2d9}' | '\u{307}' => Accent::Dot,
            '\u{a8}' | '\u{308}' => Accent::Ddot,
            '\u{20db}' => Accent::Dddot,
            '\u{20dc}' => Accent::Ddddot,
            '\u{2c7}' | '\u{30c}' => Accent::Check,
            '\u{2d8}' | '\u{306}' => Accent::Breve,
            '\u{b4}' | '\u{2ca}' | '\u{301}' => Accent::Acute,
            '`' | '\u{2cb}' | '\u{300}' => Accent::Grave,
            '\u{2da}' | '\u{30a}' => Accent::Ring,
            _ => return None,
        })
    }

    /// The combining mark that draws this accent, when there is one.
    fn combining(self) -> Option<char> {
        Some(match self {
            Accent::Hat => '\u{302}',
            Accent::Tilde => '\u{303}',
            Accent::Bar => '\u{304}',
            Accent::Dot => '\u{307}',
            Accent::Ddot => '\u{308}',
            Accent::Check => '\u{30c}',
            Accent::Breve => '\u{306}',
            Accent::Acute => '\u{301}',
            Accent::Grave => '\u{300}',
            Accent::Ring => '\u{30a}',
            Accent::Right | Accent::Left | Accent::Both | Accent::Dddot | Accent::Ddddot => {
                return None;
            }
        })
    }

    /// Whether this accent can be set below a base.
    pub fn below_base(self) -> bool {
        matches!(
            self,
            Accent::Bar | Accent::Right | Accent::Left | Accent::Both
        )
    }
}

/// The accent that item `id` draws, when it is flagged as an accent and
/// is one token of one character that draws one. An accent below a base
/// is limited to the ones that can be set there.
pub fn accent<F: Format>(
    w: &Writer<'_, F>,
    id: NodeId,
    flagged: bool,
    below: bool,
) -> Option<Accent> {
    let accent = flagged.then(|| Accent::of(mark(w, id)?)).flatten()?;
    (!below || accent.below_base()).then_some(accent)
}

/// The accent that a combining mark draws over a base.
pub fn accent_of_mark(mark: char) -> Option<Accent> {
    Accent::of(mark)
}

/// An accent over one letter of text that Unicode has a character for.
#[derive(Clone, Copy)]
pub struct Composed {
    /// The text of the letter.
    pub letter: TextRef,
    /// The character that the letter and the accent make.
    pub character: char,
    /// The token of the accent.
    pub mark: NodeId,
}

/// What `UnderOver` node `id` composes to: an accent over text of one
/// letter, when the letter and the accent's combining mark have a
/// composed character.
pub fn composed<F: Format>(w: &Writer<'_, F>, id: NodeId) -> Option<Composed> {
    let Kind::UnderOver(flags) = w.tree.kind(id) else {
        return None;
    };
    let items = items(w, id)?;
    if !flags.accent_above || !w.is_blank(items.below) {
        return None;
    }
    let Kind::Text {
        text: letter,
        variant: Variant::Normal,
    } = w.tree.kind(items.base)
    else {
        return None;
    };
    let mut characters = w.texts.get(letter).chars();
    let base = characters.next().filter(|c| c.is_alphabetic())?;
    characters.next().is_none().then_some(())?;
    let mark = accent(w, items.above, true, false)?.combining()?;
    Some(Composed {
        letter,
        character: tables::compose(base, mark)?,
        mark: items.above,
    })
}

/// Whether item `id` is a horizontal brace: a mark of one character.
pub fn is_brace<F: Format>(w: &Writer<'_, F>, id: NodeId) -> bool {
    matches!(
        mark(w, id),
        Some('\u{23de}' | '\u{23df}' | '\u{fe37}' | '\u{fe38}')
    )
}

/// The character of node `id` when it is a token of one character.
pub fn mark<F: Format>(w: &Writer<'_, F>, id: NodeId) -> Option<char> {
    let Kind::Token(Token { text, .. }) = w.tree.kind(id) else {
        return None;
    };
    let mut characters = w.texts.get(text).chars();
    let first = characters.next()?;
    characters.next().is_none().then_some(first)
}

/// Whether the line that item `id` draws is the long line of
/// `\overline`, even over one character, and not the short line of
/// `\bar`. The horizontal bar is long, the modifier macron short, and the
/// macron and the overline character are long when the markup lets them
/// stretch, as MathJax and KaTeX do for `\overline` and not for `\bar`.
pub fn is_long_line<F: Format>(w: &Writer<'_, F>, id: NodeId) -> bool {
    match mark(w, id) {
        Some('\u{2015}') => true,
        Some('\u{af}' | '\u{203e}') => matches!(
            w.tree.kind(id),
            Kind::Token(Token {
                class: Class::Operator(operator),
                ..
            }) if operator.properties.contains(OperatorProperties::STRETCHY)
        ),
        _ => false,
    }
}

/// Whether the content of node `id` is as narrow as one character, so
/// that a narrow accent fits over it: nothing, one token of one
/// character, or such content under an accent of its own.
pub fn is_narrow<F: Format>(w: &Writer<'_, F>, id: NodeId) -> bool {
    let mut id = id;
    loop {
        match w.tree.kind(id) {
            Kind::Token(Token { class, text, .. }) => {
                return class != Class::FunctionName && w.texts.get(text).chars().count() <= 1;
            }
            Kind::Row => return w.is_blank(id),
            Kind::UnderOver(under_over) if under_over.accent_above || under_over.accent_below => {
                match w.tree.children(id).next() {
                    Some(base) => id = base,
                    None => return true,
                }
            }
            _ => return false,
        }
    }
}

/// How the items of a base that takes limits are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limits {
    /// As plain scripts: LaTeX sets them as limits by default in
    /// display style.
    Plain,
    /// As scripts after `\limits`: LaTeX sets them beside the base by
    /// default, and the source set them below and above.
    Explicit,
}

/// How the base takes what is set below and above it as limits, by the
/// operator dictionary and the known function names, and whatever the
/// formula says about movable limits. An operator with movable limits
/// that the formula keeps, as a sum has, and a function name that takes
/// limits, as `lim` does, take them plain. A large operator without movable limits, as an
/// integral is, takes them explicitly. Any other base does not.
pub fn limits<F: Format>(w: &Writer<'_, F>, base: NodeId) -> Option<Limits> {
    let Kind::Token(Token { class, text, .. }) = w.tree.kind(base) else {
        return None;
    };
    let text = w.texts.get(text);
    match class {
        Class::FunctionName => tables::takes_limits(text).then_some(Limits::Plain),
        Class::Operator(operator) => {
            let properties = tables::operator(text, Form::Prefix)?.properties;
            if properties.contains(OperatorProperties::MOVABLE_LIMITS)
                && operator
                    .properties
                    .contains(OperatorProperties::MOVABLE_LIMITS)
            {
                Some(Limits::Plain)
            } else {
                properties
                    .contains(OperatorProperties::LARGE_OPERATOR)
                    .then_some(Limits::Explicit)
            }
        }
        _ => None,
    }
}

/// How an `UnderOver` node is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// As a base with limits.
    Limits(Limits),
    /// As a horizontal brace with its label as a script.
    Label,
    /// As a command or name that takes the base as an argument: an
    /// accent, a brace, an arrow with labels or anything else set below
    /// or above.
    Call,
}

/// The shape of `UnderOver` node `id`.
pub fn shape<F: Format>(w: &Writer<'_, F>, id: NodeId) -> Shape {
    let Some(items) = items(w, id) else {
        return Shape::Call;
    };
    if let Some(limits) = limits(w, items.base) {
        return Shape::Limits(limits);
    }
    let (below, above) = (!w.is_blank(items.below), !w.is_blank(items.above));
    let labelled = match (below, above) {
        (true, false) => has_brace(w, items.base, true),
        (false, true) => has_brace(w, items.base, false),
        _ => false,
    };
    if labelled { Shape::Label } else { Shape::Call }
}

/// Whether node `id` is an `UnderOver` node that sets a horizontal
/// brace on the side `below` and nothing on the other, written as a
/// brace command: a base that takes limits has the brace as a limit.
fn has_brace<F: Format>(w: &Writer<'_, F>, id: NodeId, below: bool) -> bool {
    let Kind::UnderOver(_) = w.tree.kind(id) else {
        return false;
    };
    let Some(items) = items(w, id) else {
        return false;
    };
    if limits(w, items.base).is_some() {
        return false;
    }
    let (brace, other) = if below {
        (items.below, items.above)
    } else {
        (items.above, items.below)
    };
    is_brace(w, brace) && w.is_blank(other)
}
