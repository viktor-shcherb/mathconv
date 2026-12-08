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
    fn token(w: &mut Writer<'_, Self>, _id: NodeId, token: Token, text: &str) {
        if token.class == Class::FunctionName {
            function_name(w, token, text);
            return;
        }
        styled_chars(w, token.text, text, token.variant);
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

    /// No operator gets spaces inside a script.
    #[inline]
    fn spacing(w: &Writer<'_, Self>, id: NodeId, token: Token, text: &str) -> Option<Operator> {
        match token.class {
            Class::Operator(operator) if !w.is_in_script() => {
                Some(w.relation_spacing(id, text, operator))
            }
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

    fn fence(w: &mut Writer<'_, Self>, id: NodeId, stretchy: bool) {
        fence::fence(w, id, stretchy);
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
            w.command(name);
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

/// Whether an item is simple: a single token, a fence, or a name applied
/// to arguments in parentheses, such as `sqrt(x)`. Any other item is
/// compound.
fn is_simple(w: &Writer<'_, Text>, id: NodeId) -> bool {
    matches!(
        w.tree.kind(id),
        Kind::Token(_)
            | Kind::Fence { .. }
            | Kind::Root
            | Kind::Fraction {
                line: FractionLine::None
            }
    ) || matches!(w.tree.kind(id), Kind::UnderOver(_) if shape(w, id) == Shape::Call)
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
/// the variant.
fn styled_chars(w: &mut Writer<'_, Text>, text: TextRef, characters: &str, variant: Variant) {
    for (offset, character) in characters.char_indices() {
        let styled = match variant {
            Variant::Normal | Variant::Italic => None,
            Variant::Roundhand => tables::styled_letter(character, Variant::Script),
            variant => tables::styled_letter(character, variant),
        };
        match prime_count(character) {
            0 => {
                text_char(w, styled.unwrap_or(character));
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
