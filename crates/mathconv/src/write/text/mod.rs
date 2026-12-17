//! The text writer: readable plain Unicode text on one line. Each family
//! of node kinds has its own file.

mod fence;
mod fraction;
mod root;
mod script;
mod style;
mod table;
mod under_over;

use super::{Emitter, Format, Piece, RunKind, Writer, prime_count};
use crate::ledger::Ledger;
use crate::tables;
use crate::tree::{
    Class, Dimensions, FractionLine, Kind, NodeId, Notations, Operator, Style, TableRole, TextRef,
    Texts, Token, Tree, UnderOver, Variant, Verbatim,
};
use crate::write::under_over::{Shape, shape};
use crate::{Recorded, TextOptions};

/// The narrowest `Space`, in eighteenths of an em, written as a space.
const WIDE_SPACE: i32 = 5;

/// The text target format.
pub struct Text;

impl Emitter for Text {
    type Options = TextOptions;
    const TAG_BREAK: Option<&'static str> = Some(" ");
    const SEPARATES_PAIRS: bool = true;

    fn write(
        _options: TextOptions,
        tree: &Tree,
        texts: Texts<'_>,
        _display: bool,
        out: &mut String,
        fallbacks: &mut Vec<Recorded>,
        ledger: &mut Ledger,
    ) {
        Writer::<Text>::new(tree, texts, out, fallbacks, ledger).write();
    }
}

/// Writes a function name, apart from a letter or digit before it, and a
/// name of two words, such as `lim sup`, with a space between them.
#[inline(never)]
fn function_name(w: &mut Writer<'_, Text>, token: Token, text: &str) {
    if w.after_alphanumeric() {
        w.ask_space();
    }
    if let Some(at) = tables::second_word_at(text) {
        let (first, second) = text.split_at(at);
        styled_chars(w, token.text.slice(0, at), first, token.variant);
        w.char(' ');
        styled_chars(w, token.text.slice(at, text.len()), second, token.variant);
    } else {
        styled_chars(w, token.text, text, token.variant);
    }
}

impl Format for Text {
    #[expect(
        clippy::inline_always,
        reason = "the writer calls it for every token; a call costs a measurable share"
    )]
    #[inline(always)]
    fn token(w: &mut Writer<'_, Self>, id: NodeId, token: Token, text: &str) {
        match text.as_bytes() {
            _ if token.class == Class::FunctionName => function_name(w, token, text),
            [b','] if matches!(token.class, Class::Operator(_)) => comma(w, id, token),
            // Letters that spell a function name read back as one.
            [first, _, ..] if first.is_ascii_alphabetic() => match spelled_name(w, text) {
                Some(run) => spelled(w, token, text, run),
                None => styled_chars(w, token.text, text, token.variant),
            },
            _ => styled_chars(w, token.text, text, token.variant),
        }
    }

    fn text(w: &mut Writer<'_, Self>, text: TextRef, variant: Variant) {
        let characters = w.texts.get(text);
        styled_chars(w, text, characters, variant);
    }

    fn space(w: &mut Writer<'_, Self>, width: i32) {
        if width >= WIDE_SPACE {
            w.ask_space();
        }
    }

    fn letter_style(_token: Token, _text: &str) -> Option<&'static str> {
        None
    }

    fn run(w: &mut Writer<'_, Self>, _kind: RunKind, nodes: impl Iterator<Item = NodeId>) {
        let texts = w.texts;
        for node in nodes {
            let Some(piece) = w.piece(node) else {
                continue;
            };
            match piece {
                Piece::Text(text) => styled_chars(w, text, texts.get(text), Variant::Normal),
                Piece::Composed(composed) => {
                    text_char(w, composed.character);
                    w.ledger.written(composed.letter, 0);
                    w.account(composed.mark);
                }
                Piece::Letter(..) => {}
            }
        }
    }

    /// No operator gets spaces inside a script, except a slash.
    #[inline]
    fn spacing(w: &Writer<'_, Self>, id: NodeId, token: Token, text: &str) -> Option<Operator> {
        match token.class {
            Class::Operator(operator) if !w.is_in_script() => {
                Some(w.relation_spacing(id, text, operator))
            }
            // A slash between items keeps its spaces, which tell it from
            // a fraction.
            Class::Operator(operator) if text == "/" => Some(operator),
            _ => None,
        }
    }

    fn fraction(w: &mut Writer<'_, Self>, id: NodeId, line: FractionLine) {
        fraction::fraction(w, id, line);
    }

    fn script(w: &mut Writer<'_, Self>, id: NodeId, right_pairs: u32, left_pairs: u32) {
        script::script(w, id, right_pairs, left_pairs);
    }

    fn under_over(w: &mut Writer<'_, Self>, id: NodeId, under_over: UnderOver) {
        under_over::under_over(w, id, under_over);
    }

    fn root(w: &mut Writer<'_, Self>, id: NodeId) {
        root::root(w, id);
    }

    fn fence(w: &mut Writer<'_, Self>, id: NodeId, _stretchy: bool) {
        fence::fence(w, id);
    }

    fn table(w: &mut Writer<'_, Self>, id: NodeId, role: TableRole, layout: u32) {
        table::table(w, id, role, layout);
    }

    fn enclosure(w: &mut Writer<'_, Self>, id: NodeId, notations: Notations, names: TextRef) {
        style::enclosure(w, id, notations, names);
    }

    /// Writes a command kept as written as its name applied to its
    /// arguments, as `name(a, b)`, and an environment as its name applied
    /// to its rows, separated by `; `, with `, ` between cells.
    fn verbatim(w: &mut Writer<'_, Self>, id: NodeId, verbatim: Verbatim) {
        let head = w.texts.get(verbatim.head);
        let name = head.strip_prefix('\\').unwrap_or(head);
        let (arguments, body) = w.verbatim_parts(id, verbatim);
        let mut arguments = arguments.peekable();
        if arguments.peek().is_none() && body.is_none() {
            if w.last_char().is_some_and(char::is_alphanumeric) {
                w.ask_space();
            }
            for character in name.chars() {
                text_char(w, character);
            }
            return;
        }
        open_call(w, name);
        let mut first = true;
        for argument in arguments {
            if !first {
                w.char_in_place(',');
                w.ask_space();
            }
            first = false;
            w.node(argument);
        }
        if let Some(body) = body {
            for (index, row) in w.tree.rows(body).enumerate() {
                if !first {
                    w.char_in_place(if index > 0 { ';' } else { ',' });
                    w.ask_space();
                }
                first = false;
                for (column, cell) in row.cells.enumerate() {
                    if column > 0 {
                        w.char_in_place(',');
                        w.ask_space();
                    }
                    w.node(cell);
                }
            }
        }
        w.close_delimiter(')');
    }

    /// Writes the content; plain text has no styles or colours.
    /// A style shows nothing in text: the items of its content stand in
    /// the row around it.
    fn style(w: &mut Writer<'_, Self>, id: NodeId, _style: Style) {
        if let Some(content) = w.tree.children(id).next() {
            w.content_in_place(id, content);
        }
    }

    fn phantom(w: &mut Writer<'_, Self>, id: NodeId, shown: bool, kept: Dimensions) {
        style::phantom(w, id, shown, kept);
    }
}

/// The length of the function name that the letters at the start of
/// `text` spell, when the text reader reads them as that name: the
/// letters before the first other character are a name of one word.
pub(super) fn name_run(text: &str) -> Option<usize> {
    let (shortest, longest) = tables::FUNCTION_NAME_LENGTHS;
    let run = text
        .bytes()
        .take(longest + 1)
        .take_while(u8::is_ascii_alphabetic)
        .count();
    if !(shortest..=longest).contains(&run) {
        return None;
    }
    let (name, rest) = text.split_at(run);
    let letter_follows = rest
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || is_mark(c));
    (!letter_follows && tables::is_function_name(name) && tables::second_word_at(name).is_none())
        .then_some(run)
}

/// The length of the function name that the letters at the start of
/// `text` spell, written after a letter or a digit, where the name needs
/// a space before it to read back as one.
fn spelled_name(w: &Writer<'_, Text>, text: &str) -> Option<usize> {
    // The class of a character beyond ASCII takes longer to look up
    // than the name.
    match w.last_char() {
        Some(last) if !last.is_ascii() => name_run(text).filter(|_| last.is_alphanumeric()),
        _ => w.after_alphanumeric().then(|| name_run(text)).flatten(),
    }
}

/// Writes a token whose first `run` bytes spell a function name: the
/// name as a function name, then the rest of its characters.
#[cold]
fn spelled(w: &mut Writer<'_, Text>, token: Token, text: &str, run: usize) {
    let (name, rest) = text.split_at(run);
    let name_token = Token {
        text: token.text.slice(0, run),
        ..token
    };
    function_name(w, name_token, name);
    if !rest.is_empty() {
        styled_chars(w, token.text.slice(run, text.len()), rest, token.variant);
    }
}

/// Writes the comma operator `id`, with a space after it when digits
/// come on both sides, so that they do not read as one number.
#[cold]
fn comma(w: &mut Writer<'_, Text>, id: NodeId, token: Token) {
    let after_digit = w.last_char().is_some_and(|c| c.is_ascii_digit());
    styled_chars(w, token.text, ",", token.variant);
    let digit = after_digit
        && w.neighbours(id)
            .1
            .is_some_and(|next| match w.tree.kind(next) {
                Kind::Token(Token { text, .. }) => {
                    w.texts.get(text).starts_with(|c: char| c.is_ascii_digit())
                }
                _ => false,
            });
    if digit {
        w.ask_space();
    }
}

/// Whether node `id` writes nothing as text: it writes nothing in any
/// format, it is a space, which at most asks for one between the items
/// around it, or it is a script, a fence or a row of nothing but such
/// nodes.
#[expect(
    clippy::inline_always,
    reason = "scripts and fractions ask it of each part; a call costs a measurable share"
)]
#[inline(always)]
fn is_void(w: &Writer<'_, Text>, id: NodeId) -> bool {
    match w.tree.kind(id) {
        Kind::Token(Token { text, .. }) | Kind::Text { text, .. } => w.texts.get(text).is_empty(),
        Kind::Space { .. } => true,
        Kind::Script { .. } | Kind::Fence { .. } | Kind::Row => has_void_children(w, id),
        _ => w.tree.writes_nothing(id, w.texts),
    }
}

/// Whether every child of node `id` writes nothing as text.
fn has_void_children(w: &Writer<'_, Text>, id: NodeId) -> bool {
    w.tree.children(id).all(|child| is_void(w, child))
}

/// Where an item that may need parentheses stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The base of a script, whose parentheses the reader keeps.
    Base,
    /// A script, whose number may carry its sign.
    Script,
    /// A numerator or a denominator.
    Operand,
}

/// How an operand of a script or a fraction is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// It writes nothing.
    Void,
    /// It reads back as one item without parentheses.
    Simple,
    /// It needs parentheses to read back as one item.
    Compound,
}

/// An operand of a script or a fraction, looked at once: the item it
/// stands for, the kind of that item and how it is written.
#[derive(Clone, Copy)]
struct Operand {
    id: NodeId,
    kind: Kind,
    look: Look,
}

impl Operand {
    /// Looks at node `id` as an operand at `place`. A row of one item
    /// that writes something, among others that write nothing, stands
    /// for that item.
    fn of(w: &Writer<'_, Text>, id: NodeId, place: Place) -> Self {
        let mut id = id;
        loop {
            let kind = w.tree.kind(id);
            let look = if matches!(kind, Kind::Row) {
                let mut items = w.tree.children(id).filter(|&child| !is_void(w, child));
                match (items.next(), items.next()) {
                    (None, _) => Look::Void,
                    (Some(only), None) => {
                        id = only;
                        continue;
                    }
                    _ => look(w, id, kind, place),
                }
            } else {
                look(w, id, kind, place)
            };
            return Self { id, kind, look };
        }
    }

    /// Whether a letter or a digit written directly after the operand
    /// would join it: it is a row, or a token or a text that ends with a
    /// letter, a digit or a sign, which a number after it would carry.
    fn ends_open(self, w: &Writer<'_, Text>) -> bool {
        let text = match self.kind {
            Kind::Row => return true,
            Kind::Token(Token { text, .. }) | Kind::Text { text, .. } => text,
            _ => return false,
        };
        w.texts
            .get(text)
            .chars()
            .next_back()
            .is_none_or(|last| is_letter_or_digit(last) || matches!(last, '+' | '-' | '\u{2212}'))
    }
}

/// How node `id`, of `kind`, is written at `place`. A token or a text is
/// simple when it reads back as one item, signed in a script; a fence is
/// simple as a base, or as `binom(n, k)`; a name applied to arguments in
/// parentheses, such as `sqrt(x)`, is simple. Content in a style or a
/// shown phantom, and a script whose scripts write nothing, look as their
/// content does.
fn look(w: &Writer<'_, Text>, id: NodeId, kind: Kind, place: Place) -> Look {
    let simple = |simple: bool| if simple { Look::Simple } else { Look::Compound };
    let signed = place == Place::Script;
    match kind {
        Kind::Token(token) => {
            let text = w.texts.get(token.text);
            if text.is_empty() {
                return Look::Void;
            }
            // Primes written as apostrophes join the base before them,
            // so only a base is primes alone.
            simple(
                reads_as_one(token, text, signed)
                    && (place == Place::Base
                        || text.chars().next().is_none_or(|c| prime_count(c) == 0)),
            )
        }
        Kind::Text { text, variant } => {
            let characters = w.texts.get(text);
            if characters.is_empty() {
                return Look::Void;
            }
            let token = Token {
                class: Class::Identifier,
                text,
                variant,
            };
            simple(reads_as_one(token, characters, signed))
        }
        // A space at most asks for one; hidden content is not written.
        Kind::Space { .. } | Kind::Phantom { shown: false, .. } => Look::Void,
        Kind::Fence { .. } if has_void_children(w, id) => Look::Void,
        Kind::Fence { .. } => simple(place == Place::Base || fence::is_binomial(w, id)),
        // A row of several items, which is simple as a sign and a number,
        // as `-5`, where a script's number may carry its sign, or as
        // numbers that read as one.
        Kind::Row => simple((signed && is_signed_number(w, id)) || is_one_number(w, id)),
        Kind::Root
        | Kind::Fraction {
            line: FractionLine::None,
        } => Look::Simple,
        Kind::UnderOver(_) => simple(shape(w, id) == Shape::Call),
        Kind::Enclosure { notations, .. } if notations.layers().iter().any(Option::is_some) => {
            Look::Simple
        }
        // Scripts that write nothing leave their base.
        Kind::Script { .. } => {
            let mut children = w.tree.children(id);
            match children.next() {
                Some(base) if children.all(|script| is_void(w, script)) => {
                    Operand::of(w, base, place).look
                }
                _ => Look::Compound,
            }
        }
        Kind::Style(_) | Kind::Phantom { shown: true, .. } => {
            let mut children = w.tree.children(id);
            match (children.next(), children.next()) {
                (Some(only), None) => Operand::of(w, only, place).look,
                _ if has_void_children(w, id) => Look::Void,
                _ => Look::Compound,
            }
        }
        Kind::Enclosure { .. } if has_void_children(w, id) => Look::Void,
        _ if w.tree.writes_nothing(id, w.texts) => Look::Void,
        _ => Look::Compound,
    }
}

/// Whether row `id` is a sign and a number, as `-5`.
fn is_signed_number(w: &Writer<'_, Text>, id: NodeId) -> bool {
    let mut children = w.tree.children(id);
    match (children.next(), children.next(), children.next()) {
        (Some(sign), Some(number), None) => {
            matches!(w.tree.kind(sign), Kind::Token(Token { class: Class::Operator(_), text, .. })
                if matches!(w.texts.get(text), "-" | "+" | "\u{2212}"))
                && matches!(w.tree.kind(number), Kind::Token(token)
                    if token.class == Class::Number && reads_as_one(token, w.texts.get(token.text), false))
        }
        _ => false,
    }
}

/// Whether a token reads back as one operand of a script or of `/`: a
/// character with its marks, a run of letters, a known function name or
/// a number, signed when `signed` allows, as a script's is. Any other
/// token needs parentheses there.
pub(super) fn reads_as_one(token: Token, text: &str, signed: bool) -> bool {
    if let &[byte] = text.as_bytes() {
        return !matches!(byte, b'^' | b'_' | b',' | b';' | b'(' | b'/')
            && !char::from(byte).is_whitespace()
            && !tables::closes(char::from(byte));
    }
    let mut characters = text.chars();
    let Some(first) = characters.next() else {
        return true;
    };
    let rest = characters.as_str();
    if rest.chars().all(is_mark) {
        return !matches!(first, '^' | '_' | ',' | ';' | '(' | '/')
            && !first.is_whitespace()
            && !tables::closes(first)
            && tables::script_character(first).is_none();
    }
    if token.class == Class::FunctionName {
        return true;
    }
    if is_letter(first) {
        return text.chars().all(|c| is_letter(c) || is_mark(c));
    }
    let digits = if signed && matches!(first, '-' | '+' | '\u{2212}') {
        rest
    } else {
        text
    };
    is_number([digits])
}

/// Whether texts written one after the other read as one number: digits
/// with single separators between them.
fn is_number<'t>(texts: impl IntoIterator<Item = &'t str>) -> bool {
    let mut after_digit = false;
    for byte in texts.into_iter().flat_map(str::bytes) {
        if byte.is_ascii_digit() {
            after_digit = true;
        } else if after_digit && matches!(byte, b'.' | b',') {
            after_digit = false;
        } else {
            return false;
        }
    }
    after_digit
}

/// Whether row `id` holds only numbers that, written touching, read as
/// one number, as `1` and `2` read as `12`.
fn is_one_number(w: &Writer<'_, Text>, id: NodeId) -> bool {
    let numbers = w.tree.children(id).map(|child| match w.tree.kind(child) {
        Kind::Token(token) if token.class == Class::Number => Some(w.texts.get(token.text)),
        _ => None,
    });
    numbers.clone().all(|number| number.is_some()) && is_number(numbers.flatten())
}

/// Whether a character is written as a letter or a digit: a
/// superscript or subscript character is written as a script.
fn is_letter_or_digit(c: char) -> bool {
    c.is_alphanumeric() && tables::script_character(c).is_none()
}

/// Whether a character reads as a letter of a word: a letter that is no
/// script character, or a styled letter or digit.
fn is_letter(c: char) -> bool {
    (c.is_alphabetic() && tables::script_character(c).is_none())
        || (!c.is_ascii() && tables::plain_letter(c).is_some())
}

/// Whether a character belongs to the character before it: a combining
/// mark or a variation selector.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}')
}

/// Writes the name of a construct and the parenthesis that opens its
/// arguments, as in `sqrt(`. A name directly after a letter, a digit or
/// a closing bracket gets a space before it, so that it does not run
/// into the item before.
fn open_call(w: &mut Writer<'_, Text>, name: &str) {
    if w.last_char()
        .is_some_and(|last| last.is_alphanumeric() || matches!(last, ')' | ']' | '}'))
    {
        w.ask_space();
    }
    w.command(name);
    w.open_delimiter('(');
}

/// Writes the characters of a token or a text, each letter styled by
/// the variant. Superscript and subscript digits and signs are written
/// as scripts.
#[expect(
    clippy::inline_always,
    reason = "most tokens are one ASCII character, which costs less than the call"
)]
#[inline(always)]
fn styled_chars(w: &mut Writer<'_, Text>, text: TextRef, characters: &str, variant: Variant) {
    if let &[byte] = characters.as_bytes()
        && byte != b'/'
    {
        styled_char(w, text, 0, char::from(byte), variant);
    } else {
        styled_run(w, text, characters, variant);
    }
}

/// Writes the characters of a token or a text that is not one ASCII
/// character, as [`styled_chars`] does.
#[inline(never)]
fn styled_run(w: &mut Writer<'_, Text>, text: TextRef, characters: &str, variant: Variant) {
    for (offset, character) in characters.char_indices() {
        if character == '/' {
            slash(w, text, offset);
        } else if !character.is_ascii() && tables::script_character(character).is_some() {
            scripted_chars(w, text, characters, offset, variant);
            return;
        } else {
            styled_char(w, text, offset, character, variant);
        }
    }
}

/// Writes the slash at `offset` of a token or a text with spaces around
/// it, so that it reads back as the operator: touching the characters
/// around it, it would read as a fraction.
#[cold]
fn slash(w: &mut Writer<'_, Text>, text: TextRef, offset: usize) {
    w.ask_space();
    w.char('/');
    w.ledger.written(text, offset);
    w.ask_space();
}

/// Writes the characters of a token or a text from `start` on, where a
/// superscript or subscript character stands: each run of them as a
/// script, `^` or `_` before it, in parentheses unless it is a number or
/// one sign with no letter or digit after it.
#[cold]
fn scripted_chars(
    w: &mut Writer<'_, Text>,
    text: TextRef,
    characters: &str,
    start: usize,
    variant: Variant,
) {
    let mut rest = characters
        .char_indices()
        .skip_while(|&(at, _)| at < start)
        .peekable();
    while let Some((offset, character)) = rest.next() {
        let Some((_, superscript)) = tables::script_character(character) else {
            styled_char(w, text, offset, character, variant);
            continue;
        };
        let end = characters
            .get(offset..)
            .unwrap_or("")
            .char_indices()
            .find(|&(_, c)| tables::script_character(c).is_none_or(|(_, kind)| kind != superscript))
            .map_or(characters.len(), |(at, _)| offset + at);
        let run = characters.get(offset..end).unwrap_or("");
        let mut buffer = [0_u8; 64];
        let mut len = 0;
        for c in run.chars() {
            if let (Some((plain, _)), Some(byte)) =
                (tables::script_character(c), buffer.get_mut(len))
            {
                *byte = u8::try_from(plain).unwrap_or(b'?');
                len += 1;
            }
        }
        let plain = std::str::from_utf8(buffer.get(..len).unwrap_or_default()).unwrap_or("");
        let followed = match characters.get(end..).and_then(|after| after.chars().next()) {
            Some(after) => is_letter_or_digit(after),
            None => {
                ends_item(w, text)
                    && script::After::of(w, w.item()).is_some_and(|after| after.joins(w))
            }
        };
        let one = plain.len() == 1
            || reads_as_one(
                Token {
                    class: Class::Number,
                    text,
                    variant,
                },
                plain,
                true,
            );
        w.char(if superscript { '^' } else { '_' });
        let grouped = !one || followed;
        if grouped {
            w.char_in_place('(');
        }
        for (at, c) in run.char_indices() {
            if let Some((plain, _)) = tables::script_character(c) {
                w.char_in_place(plain);
            }
            w.ledger.written(text, offset + at);
        }
        if grouped {
            w.char_in_place(')');
        }
        while rest.peek().is_some_and(|&(at, _)| at < end) {
            rest.next();
        }
    }
}

/// Whether the characters of `text` are the whole of the item that the
/// writer is writing, so that what follows them follows the item.
fn ends_item(w: &Writer<'_, Text>, text: TextRef) -> bool {
    matches!(
        w.tree.kind(w.item()),
        Kind::Token(Token { text: own, .. }) | Kind::Text { text: own, .. } if own == text
    )
}

/// The character of `variant` for `character`, as a styled letter or
/// digit, or the character itself.
pub(super) fn styled(character: char, variant: Variant) -> char {
    match variant {
        Variant::Normal | Variant::Italic => character,
        Variant::Roundhand => {
            tables::styled_letter(character, Variant::Script).unwrap_or(character)
        }
        variant => tables::styled_letter(character, variant).unwrap_or(character),
    }
}

/// Writes one character of a token or a text, styled by the variant.
#[expect(
    clippy::inline_always,
    reason = "the character loop calls it for every character; a call costs a measurable share"
)]
#[inline(always)]
fn styled_char(
    w: &mut Writer<'_, Text>,
    text: TextRef,
    offset: usize,
    character: char,
    variant: Variant,
) {
    match prime_count(character) {
        0 => {
            text_char(w, styled(character, variant));
            // Variation selector 2 asks for the roundhand form of a
            // script capital, the only letters that have one.
            if variant == Variant::Roundhand && character.is_ascii_uppercase() {
                text_char(w, tables::ROUNDHAND);
            }
        }
        primes => {
            for _ in 0..primes {
                w.char('\'');
            }
        }
    }
    w.ledger.written(text, offset);
}

/// Writes one character. Spaces are written only between two other
/// characters, and never two in a row.
fn text_char(w: &mut Writer<'_, Text>, character: char) {
    if character.is_whitespace() {
        w.ask_space();
    } else {
        w.char(character);
    }
}
