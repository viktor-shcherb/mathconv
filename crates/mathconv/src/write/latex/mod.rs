//! The LaTeX writer: the spelling of each kind of node in the fixed
//! style of the LaTeX style rules. Each family of node kinds has its own
//! file.

mod fence;
mod fraction;
mod root;
mod script;
mod style;
mod table;
mod under_over;

use std::ops::Range;
use std::str::CharIndices;

use super::{Emitter, Format, Held, Last, Piece, RunKind, Superscript, Writer, has_raw_tag};
use crate::ledger::Ledger;
use crate::tables;
use crate::tree::Texts;
use crate::tree::{
    Class, Dimensions, Form, FractionLine, Kind, MAX_SPACE, MathStyle, NodeId, Notations, Operator,
    OperatorProperties, Stated, Style, TableRole, TextRef, Token, Tree, UnderOver, Variant,
    Verbatim,
};
use crate::{Delimiters, FallbackCode, LatexOptions, Recorded};

/// The LaTeX target format.
pub struct Latex;

impl Emitter for Latex {
    type Options = LatexOptions;
    const TAG_BREAK: Option<&'static str> = Some("{}");

    /// Writes the body between the delimiters that the options choose.
    fn write(
        options: LatexOptions,
        tree: &Tree,
        texts: Texts<'_>,
        display: bool,
        out: &mut String,
        fallbacks: &mut Vec<Recorded>,
        ledger: &mut Ledger,
    ) {
        delimit(out, options.delimiters, display, |body| {
            let mut writer = Writer::<Latex>::new(tree, texts, body, fallbacks, ledger);
            writer.set_top_style(if display {
                MathStyle::Display
            } else {
                MathStyle::Text
            });
            writer.whole_display = tree.root().filter(|_| display).and_then(|root| {
                if tree.is_row(root) {
                    tree.whole_content(root)
                } else {
                    Some(root)
                }
            });
            writer.write();
        });
    }

    /// Carried TeX is accepted when it is not empty, holds nothing that
    /// looks like a raw tag and no character that never reaches the
    /// output, and keeps the closing delimiter working.
    fn accepts_carried_tex(options: LatexOptions, tex: &str) -> bool {
        !tex.is_empty()
            && !has_raw_tag(tex)
            && !tex.chars().any(tables::is_left_out)
            && fits(tex, options.delimiters)
    }

    fn write_carried_tex(options: LatexOptions, tex: &str, display: bool, out: &mut String) {
        delimit(out, options.delimiters, display, |body| body.push_str(tex));
    }
}

/// Appends the body that `body` writes to `out`, between the markers the
/// `delimiters` option chooses. An empty body gets no markers.
fn delimit(
    out: &mut String,
    delimiters: Delimiters,
    display: bool,
    body: impl FnOnce(&mut String),
) {
    let (open, close) = match (delimiters, display) {
        (Delimiters::None, _) => ("", ""),
        (Delimiters::Dollar, false) => ("$", "$"),
        (Delimiters::Dollar, true) => ("$$", "$$"),
        (Delimiters::Paren, false) => ("\\(", "\\)"),
        (Delimiters::Paren, true) => ("\\[", "\\]"),
    };
    let start = out.len();
    out.push_str(open);
    let body_start = out.len();
    body(out);
    if out.len() == body_start {
        out.truncate(start);
    } else {
        out.push_str(close);
    }
}

/// Whether TeX can stand between the delimiters without breaking the
/// closing one: it may not end in an unpaired backslash, which would
/// escape the delimiter, nor hold an unescaped `%`, which would comment
/// it out, nor, between dollar signs, an odd number of unescaped `$`.
fn fits(body: &str, delimiters: Delimiters) -> bool {
    if delimiters == Delimiters::None {
        return true;
    }
    let mut backslashes = 0;
    let mut dollars = 0;
    for character in body.chars() {
        if character == '\\' {
            backslashes += 1;
            continue;
        }
        let escaped = backslashes % 2 == 1;
        backslashes = 0;
        match character {
            '%' if !escaped => return false,
            '$' if !escaped => dollars += 1,
            _ => {}
        }
    }
    backslashes % 2 == 0 && !(delimiters == Delimiters::Dollar && dollars % 2 == 1)
}

/// How one character of a token is written in math mode.
pub(super) enum Spelling {
    Char(char),
    Command(&'static str),
    /// A character that math mode has no symbol for, written in `\text{}`
    /// as given.
    Text(&'static str),
    /// A character with no command, written in `\text{}`.
    Unmapped,
    /// A character that is left out: one that no renderer can show, or a
    /// combining mark that KaTeX cannot read there, by [`unreadable_mark`].
    Omitted,
}

/// The combining character that strikes the character before it, which
/// LaTeX writes as `\not` before that character.
const NEGATION_OVERLAY: char = '\u{338}';

impl Format for Latex {
    /// Writes a token: its variant command around its characters.
    fn token(w: &mut Writer<'_, Self>, id: NodeId, token: Token, text: &str) {
        if token.class == Class::FunctionName {
            if text == "mod" && id >= w.row.saturating_add(2) && fence::plain_mod(w, id - 1) {
                // Written with the space before it as `\mod`.
                for (offset, _) in text.char_indices() {
                    w.ledger.written(token.text, offset);
                }
                return;
            }
            function_name(w, token, text);
            return;
        }
        if matches!(token.class, Class::Operator(_)) && w.follows_relation(id, text) {
            w.cancel_space();
        }
        if text == "\u{2026}" && before_centring(w, id) {
            // `\dots` there would be `\cdots`.
            w.command("\\ldots");
            w.ledger.written(token.text, 0);
            return;
        }
        if matches!(token.class, Class::Operator(_)) && text == "mod" {
            // The modulo operator between two items.
            w.command("\\bmod");
            for (offset, _) in text.char_indices() {
                w.ledger.written(token.text, offset);
            }
            return;
        }
        if let Class::Operator(operator) = token.class
            && let Some(command) = size_command(operator, text)
        {
            // A delimiter of a fixed size.
            w.command(command);
            characters(w, token, text, 0..text.len());
            if operator.form != Form::Prefix {
                w.ask_space();
            }
            return;
        }
        let relation_bar = matches!(text, "\u{2223}" | "\u{2225}")
            && match token.class {
                Class::Operator(operator) => operator.form != Form::Infix,
                Class::Identifier => true,
                _ => false,
            };
        if relation_bar {
            // Where a delimiter or an ordinary symbol stands the divides
            // sign and the parallel sign are the plain bars, as KaTeX
            // writes `\|` as an identifier of the parallel sign.
            if text == "\u{2223}" {
                w.char('|');
            } else {
                w.command("\\|");
            }
            w.ledger.written(token.text, 0);
            return;
        }
        if let Class::Operator(operator) = token.class
            && let Some(command) = class_written(w, id, operator, text)
        {
            // An operator set in an atom class other than its own.
            if command == "\\colon" {
                w.command(command);
            } else {
                if !command.is_empty() {
                    w.command(command);
                }
                w.open_group();
                characters(w, token, text, 0..text.len());
                w.close_group();
                return;
            }
            for (offset, _) in text.char_indices() {
                w.ledger.written(token.text, offset);
            }
            return;
        }
        let lone_bar = text == "|"
            && matches!(token.class, Class::Operator(operator) if operator.form == Form::Infix && !operator.stated.contains(Stated::ORDINARY));
        if lone_bar {
            // The rewrite stage leaves the infix form to the bar of a set
            // that is a relation, which is `\mid`; any other lone bar has
            // another form or is an ordinary symbol.
            w.command("\\mid");
            w.ledger.written(token.text, 0);
            w.ask_space();
            return;
        }
        // The style command goes around the letters and digits only; a
        // bracket, a sign or a comma at the ends stands outside it.
        let Some((command, start, end)) = style_span(token.variant, text) else {
            characters(w, token, text, 0..text.len());
            return;
        };
        characters(w, token, text, 0..start);
        // The upright, sans-serif and monospace commands leave a Greek
        // letter as it is, so each stands outside them.
        let mut from = start;
        while let Some(greek) = latin_only(token.variant)
            .then(|| text.get(from..end)?.find(tables::is_greek_letter))
            .flatten()
        {
            let at = from + greek;
            styled_run(w, token, text, command, from..at);
            let after = at
                + text
                    .get(at..)
                    .and_then(|rest| rest.chars().next())
                    .map_or(1, char::len_utf8);
            characters(w, token, text, at..after);
            from = after;
        }
        styled_run(w, token, text, command, from..end);
        characters(w, token, text, end..text.len());
    }

    /// Writes text in its text command. Text in a variant that has no
    /// text command is written as math in that variant's command.
    fn text(w: &mut Writer<'_, Self>, text: TextRef, variant: Variant) {
        let characters = w.texts.get(text);
        if characters.is_empty() {
            return;
        }
        let Some(command) = text_command(variant) else {
            let token = Token {
                class: Class::Identifier,
                text,
                variant,
            };
            // An identifier takes no operator form.
            Self::token(w, NodeId::MAX, token, characters);
            return;
        };
        w.command(command);
        w.open_group();
        text_characters(w, text);
        w.close_group();
    }

    /// The command of a token of one character that merges with the
    /// tokens beside it that have the same command. `\boldsymbol` is
    /// left out, alone or around another command: KaTeX builds other
    /// MathML for `\boldsymbol{ab}` than for `\boldsymbol{a}\boldsymbol{b}`.
    fn letter_style(token: Token, text: &str) -> Option<&'static str> {
        let mut chars = text.chars();
        if chars.next().is_none() || chars.next().is_some() || is_bold_form(token.variant) {
            return None;
        }
        variant_command(token.variant, text).filter(|command| MERGING_STYLES.contains(command))
    }

    /// Writes a run: the pieces of one text in one `\text`, or letters
    /// in one style command.
    fn run(w: &mut Writer<'_, Self>, kind: RunKind, nodes: impl Iterator<Item = NodeId>) {
        let texts = w.texts;
        let mut scripted = None;
        match kind {
            RunKind::Text => w.command("\\text"),
            RunKind::Style(command) => w.command(command),
        }
        w.open_group();
        for node in nodes {
            let Some(piece) = w.piece(node) else {
                continue;
            };
            match piece {
                Piece::Text(text) => text_characters(w, text),
                Piece::Composed(composed) => {
                    text_char(w, composed.character);
                    w.ledger.written(composed.letter, 0);
                    w.account(composed.mark);
                }
                Piece::Letter(token, _, script) => {
                    let text = texts.get(token.text);
                    characters(w, token, text, 0..text.len());
                    scripted = scripted.or(script);
                }
            }
        }
        w.close_group();
        if let Some(id) = scripted {
            script::after_run(w, id);
        }
    }

    /// Writes a space as the spacing commands nearest to its width: the
    /// widest command for each full width of it, then the nearest command
    /// for the rest, which is left out when it is narrower than one
    /// eighteenth. A negative space is the negative command, as many times
    /// as comes nearest to its width, and at least once.
    fn space(w: &mut Writer<'_, Self>, width: i32) {
        // The spaces of `\mod` are part of it, written with the space
        // before it.
        if matches!(width, 12 | 18) && fence::plain_mod(w, w.item) {
            w.command("\\mod");
            return;
        }
        if width == 6 && w.item >= w.row.saturating_add(3) && fence::plain_mod(w, w.item - 2) {
            return;
        }
        // The space before the parentheses of `\pmod` belongs to it.
        if matches!(width, 8 | 18)
            && let item = w.item
            && let (_, Some(next)) = w.neighbours(item)
            && fence::pmod(w, item, next).is_some()
        {
            return;
        }
        let commands = tables::latex::spaces();
        let negative = commands.iter().find(|(width, _)| *width < 0);
        let positive = || commands.iter().filter(|(width, _)| *width > 0);
        let mut rest = width.clamp(-MAX_SPACE, MAX_SPACE);
        if rest < 0 {
            if let Some((unit, command)) = negative {
                let unit = -unit;
                for _ in 0..((2 * -rest + unit) / (2 * unit)).max(1) {
                    w.command(command);
                }
            }
            return;
        }
        if let Some((widest, command)) = positive().next_back() {
            while rest > *widest {
                w.command(command);
                rest -= widest;
            }
        }
        if rest < 1 {
            return;
        }
        let nearest = positive().min_by_key(|(command_width, _)| (command_width - rest).abs());
        if let Some((_, command)) = nearest {
            w.command(command);
        }
    }

    /// The spaces of a token are the ones reading the output gives it.
    /// An operator set in another atom class keeps its own. Any other
    /// token that reads back as an operator has the dictionary's spaces
    /// for the form its place in the row gives it, as reading settles
    /// it: an operator in the dictionary, and an identifier that is an
    /// operator symbol other than a fence or a bar. A letter-like
    /// operator, and an operator of one character that reads back as an
    /// identifier, have none. Inside a script, only an operator spelled
    /// with a command keeps its spaces.
    #[inline]
    fn spacing(w: &Writer<'_, Self>, id: NodeId, token: Token, text: &str) -> Option<Operator> {
        let first = *text.as_bytes().first()?;
        if text == ":"
            && w.neighbours(id)
                .1
                .is_some_and(|next| w.starts_relation(next))
        {
            // A colon that another relation character follows is the
            // start of the one relation they read back as, such as `:=`.
            let operator = tables::dictionary_operator(":=", Form::Infix);
            return (!w.is_in_script()).then_some(operator);
        }
        if is_full_stops(text) {
            let operator = tables::dictionary_operator(".", place_form(w, id, tables::forms(".")));
            return (!w.is_in_script()).then_some(operator);
        }
        let operator = match token.class {
            // An operator in the dictionary for its own text, which
            // reads back as itself, needs no second look at the text.
            Class::Operator(operator)
                if operator
                    .properties
                    .contains(OperatorProperties::DICTIONARY_SPACING)
                    && !operator.stated.contains(Stated::FORM)
                    && (first.is_ascii() && first != b'~' || !rereads_as_another(text)) =>
            {
                if tables::is_letter_like_operator(text) {
                    return None;
                }
                // Pairing gives a delimiter its form, and reading the
                // output pairs it the same way. The dictionary spaces an
                // operator that it lists in one form alike in every form.
                let forms = tables::forms(text);
                let form = if operator.properties.contains(OperatorProperties::FENCE)
                    || forms.is_single()
                {
                    operator.form
                } else {
                    place_form(w, id, forms)
                };
                if form == operator.form {
                    operator
                } else {
                    tables::dictionary_operator(text, form)
                }
            }
            // No text in the dictionary starts with an ASCII letter or
            // digit, and letters other than the modulo operator's read
            // back as an identifier.
            Class::Identifier if first.is_ascii_alphanumeric() => return None,
            Class::Operator(_) if first.is_ascii_alphanumeric() && text != "mod" => return None,
            Class::Operator(_) | Class::Identifier => looked_up_spacing(w, id, token, text)?,
            _ => return None,
        };
        (!w.is_in_script() || spelled_with_command(text)).then_some(operator)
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

    fn phantom(w: &mut Writer<'_, Self>, id: NodeId, shown: bool, kept: Dimensions) {
        style::phantom(w, id, shown, kept);
    }

    fn verbatim(w: &mut Writer<'_, Self>, id: NodeId, verbatim: Verbatim) {
        style::verbatim(w, id, verbatim);
    }

    fn style(w: &mut Writer<'_, Self>, id: NodeId, style: Style) {
        style::style(w, id, style);
    }
}

/// The command that sets a delimiter at its fixed size, by the size and
/// the class the operator has: `\bigl` for an opening delimiter, `\bigr`
/// for a closing one, `\bigm` for a relation and `\big` for an ordinary
/// one; none for the natural size or a character that is no delimiter.
fn size_command(operator: crate::tree::Operator, text: &str) -> Option<&'static str> {
    const COMMANDS: [[&str; 4]; 4] = [
        ["\\bigl", "\\bigr", "\\bigm", "\\big"],
        ["\\Bigl", "\\Bigr", "\\Bigm", "\\Big"],
        ["\\biggl", "\\biggr", "\\biggm", "\\bigg"],
        ["\\Biggl", "\\Biggr", "\\Biggm", "\\Bigg"],
    ];
    let sizes = COMMANDS.get(usize::from(operator.size).checked_sub(1)?)?;
    if !is_sizable_delimiter(text) {
        return None;
    }
    let side = match operator.form {
        Form::Prefix => 0,
        Form::Postfix => 1,
        Form::Infix if operator.space_before >= 4 => 2,
        Form::Infix => 3,
    };
    sizes.get(side).copied()
}

/// Whether both renderers take the text after `\big` and its kin and
/// after `\left`: a bracket, a bar or a slash.
pub(super) fn is_sizable_delimiter(text: &str) -> bool {
    matches!(
        text,
        "(" | ")"
            | "["
            | "]"
            | "{"
            | "}"
            | "|"
            | "/"
            | "\u{2016}"
            | "\u{27e8}"
            | "\u{27e9}"
            | "\u{2308}"
            | "\u{2309}"
            | "\u{230a}"
            | "\u{230b}"
    )
}

/// The spaces of a token whose operator spaces are not the dictionary's
/// for its text and form: those of the atom class its command sets, or
/// the dictionary's for what is written.
/// Whether a character of `text` is written as a command.
#[inline(never)]
fn spelled_with_command(text: &str) -> bool {
    text.chars()
        .any(|character| matches!(spelling(character, Class::Identifier), Spelling::Command(_)))
}

#[cold]
#[inline(never)]
fn looked_up_spacing(
    w: &Writer<'_, Latex>,
    id: NodeId,
    token: Token,
    text: &str,
) -> Option<Operator> {
    let mut characters = text.chars();
    let single = match (characters.next(), characters.next()) {
        (Some(character), None) => Some(character),
        _ => None,
    };
    if single.is_some_and(tables::is_letter_like_character) {
        return None;
    }
    if let Class::Operator(operator) = token.class
        && operator.stated.contains(Stated::FORM)
        && class_command(operator, text, reread_form(w, id, operator, text)).is_some()
    {
        return Some(operator);
    }
    let mut buffer = [0; 4];
    let text = match single.and_then(reread) {
        Some(read) => &*read.encode_utf8(&mut buffer),
        None => text,
    };
    if single.is_some_and(|character| {
        matches!(
            spelling(character, token.class),
            Spelling::Text(_) | Spelling::Unmapped | Spelling::Omitted
        )
    }) {
        // What is written as text reads back as text.
        return None;
    }
    let form = match token.class {
        Class::Operator(operator) => reread_form(w, id, operator, text),
        _ => place_form(w, id, tables::forms(text)),
    };
    let entry = tables::operator(text, form);
    if tables::is_letter_like(text) {
        return None;
    }
    let operator = match (token.class, entry) {
        (Class::Operator(operator), Some(entry)) => Operator {
            form,
            space_before: entry.space_before,
            space_after: entry.space_after,
            stated: operator.stated.without(Stated::FORM),
            size: 0,
            ..operator
        },
        // One character outside the dictionary reads back as an
        // identifier, unless TeX sets the command written for it as an
        // operator; a longer text reads back as its characters.
        (Class::Operator(operator), None) if single.is_none() => operator,
        (Class::Operator(_) | Class::Identifier, None) => {
            let class = single.and_then(|character| written_class(character, token.class))?;
            // TeX sets a binary operator that is not between two items
            // as an ordinary symbol.
            if class == tables::latex::TexClass::Bin && form != Form::Infix {
                return None;
            }
            let (before, after) = class.spaces()?;
            Operator {
                form,
                properties: OperatorProperties::NONE,
                space_before: before,
                space_after: after,
                stated: Stated::NONE,
                size: 0,
            }
        }
        (Class::Identifier, Some(entry))
            if !matches!(text, "\u{2223}" | "\u{2225}")
                && !entry.properties.contains(OperatorProperties::FENCE) =>
        {
            Operator {
                form,
                properties: entry.properties,
                space_before: entry.space_before,
                space_after: entry.space_after,
                stated: Stated::NONE,
                size: 0,
            }
        }
        _ => return None,
    };
    Some(operator)
}

/// Whether `text` is one character that reads back as another one.
#[inline(never)]
fn rereads_as_another(text: &str) -> bool {
    let mut characters = text.chars();
    matches!(
        (characters.next().and_then(reread), characters.next()),
        (Some(_), None)
    )
}

/// Whether `text` is a run of several full stops, which reads back as
/// full stops, one token each, and is spaced as one of them.
fn is_full_stops(text: &str) -> bool {
    text.len() > 1 && text.bytes().all(|byte| byte == b'.')
}

/// The character that `character` reads back as where it is written
/// as another one: a tilde written as `\sim`, a fullwidth `＝` written
/// as `=`, a middle dot written as `\cdot`.
fn reread(character: char) -> Option<char> {
    match character {
        '~' => Some('\u{223c}'),
        _ if character.is_ascii() => None,
        _ => tables::latex::reread(character),
    }
}

/// The form that reading the output gives the operator at node `id`,
/// listed in `forms`, by its place in the row, as reading settles it:
/// the only item is infix, the first of several prefix and the last
/// postfix. Any other item is infix, unless it follows an operator, or
/// nothing, and is a sign or listed in prefix form only: then it is
/// prefix. A node written
/// in any other position, such as a script, is the only item of its row.
fn place_form(w: &Writer<'_, Latex>, id: NodeId, forms: tables::Forms) -> Form {
    let Some(place) = w.place(id) else {
        return Form::Infix;
    };
    match (place.first, place.last) {
        (true, true) => Form::Infix,
        (true, false) => Form::Prefix,
        (false, true) => Form::Postfix,
        (false, false) => {
            if place
                .previous
                .is_some_and(|(previous, kind)| ends_operand(w, previous, kind))
            {
                return Form::Infix;
            }
            if forms.is_sign() || !(forms.has(Form::Infix) || forms.has(Form::Postfix)) {
                Form::Prefix
            } else {
                Form::Infix
            }
        }
    }
}

/// Whether node `id` ends an operand when the output is read: anything
/// but an operator that reads back as an operator and ends none, or a
/// script or limits on such an operator.
fn ends_operand(w: &Writer<'_, Latex>, id: NodeId, kind: Kind) -> bool {
    match kind {
        Kind::Token(Token {
            class: Class::Operator(operator),
            text,
            ..
        }) => {
            let text = w.texts.get(text);
            let text = if is_full_stops(text) { "." } else { text };
            if operator
                .properties
                .contains(OperatorProperties::DICTIONARY_SPACING)
                && text
                    .as_bytes()
                    .first()
                    .is_some_and(|&b| b.is_ascii() && b != b'~')
            {
                // In the dictionary, and read back as itself.
                return tables::is_letter_like_operator(text) || tables::forms(text).ends_operand();
            }
            let mut characters = text.chars();
            let read = match (characters.next(), characters.next()) {
                (Some(only), None) => reread(only),
                _ => None,
            };
            let mut buffer = [0; 4];
            let text = read.map_or(text, |read| &*read.encode_utf8(&mut buffer));
            !tables::is_operator_symbol(text) || tables::forms(text).ends_operand()
        }
        Kind::Script { .. } | Kind::UnderOver(_) => {
            let base = id.saturating_add(1);
            ends_operand(w, base, w.tree.kind(base))
        }
        _ => true,
    }
}

/// The form that reading the output gives the operator `text` at node
/// `id`: a delimiter keeps the form that pairing gives it, as reading
/// pairs it the same way, and any other operator takes the form of its
/// place in the row.
pub(super) fn reread_form(
    w: &Writer<'_, Latex>,
    id: NodeId,
    operator: Operator,
    text: &str,
) -> Form {
    let delimiter = operator.properties.contains(OperatorProperties::FENCE)
        || matches!(text, "\u{2223}" | "\u{2225}")
        || tables::operator(text, Form::Infix)
            .is_some_and(|entry| entry.properties.contains(OperatorProperties::FENCE));
    if delimiter {
        operator.form
    } else {
        place_form(w, id, tables::forms(text))
    }
}

/// The class command, or the empty command of a group, that the
/// operator `text` at node `id` is written in: one stated in a form whose
/// space differs from the one reading the output gives it, other than
/// the modulo operator, a delimiter of fixed size and a bar that stands
/// as a delimiter, which are written otherwise.
pub(super) fn class_written(
    w: &Writer<'_, Latex>,
    id: NodeId,
    operator: Operator,
    text: &str,
) -> Option<&'static str> {
    if !operator.stated.contains(Stated::FORM) {
        return None;
    }
    let relation_bar = matches!(text, "\u{2223}" | "\u{2225}") && operator.form != Form::Infix;
    if text == "mod" || relation_bar || size_command(operator, text).is_some() {
        return None;
    }
    class_command(operator, text, reread_form(w, id, operator, text))
}

/// The command that sets an operator in the atom class its space gives
/// it, when that space differs from the one reading the output gives it:
/// that of the operator dictionary in `form`, the form reading gives it,
/// or for a character outside the dictionary, that of the class TeX
/// gives the command written for it, as a binary operator for
/// `\dagger`: `\colon` for a
/// colon spaced as punctuation, `\mathrel`, `\mathbin`, `\mathop` and
/// `\mathpunct` by the space, and the empty command, for a group, for an
/// operator without space. TeX sets a binary operator that is first,
/// last or after another operator as an ordinary symbol, so such an
/// operator takes no `\mathbin`.
pub(super) fn class_command(
    operator: crate::tree::Operator,
    text: &str,
    form: Form,
) -> Option<&'static str> {
    let dictionary = tables::dictionary_operator(text, form);
    let space = (operator.space_before, operator.space_after);
    let mut characters = text.chars();
    let read = match (characters.next(), characters.next()) {
        (Some(character), None) if !tables::is_operator_symbol(text) => {
            tables::latex::symbol(character)
                .and_then(|name| tables::latex::command_class(character, name.get(1..)?).spaces())
        }
        _ => None,
    };
    if space == read.unwrap_or((dictionary.space_before, dictionary.space_after)) {
        return None;
    }
    Some(match space {
        (2, 6) if text == ":" => "\\colon",
        (5, 5) => "\\mathrel",
        (4, 4) if form != Form::Infix => return None,
        (4, 4) => "\\mathbin",
        (3, 3) => "\\mathop",
        (0, 3) => "\\mathpunct",
        _ => "",
    })
}

/// The most accents that a letter of a token takes.
const MAX_LETTER_ACCENTS: usize = 3;

/// The Latin letter that the character is made of when it is that letter
/// with up to [`MAX_LETTER_ACCENTS`] accents that have commands.
fn accent_base(character: char) -> Option<char> {
    let mut base = character;
    for _ in 0..MAX_LETTER_ACCENTS {
        let (next, mark) = tables::decompose(base)?;
        under_over::mark_command(mark)?;
        base = next;
        if base.is_ascii_alphabetic() {
            return Some(base);
        }
    }
    None
}

/// Writes a letter for which [`accent_base`] has a base: the accent
/// applied last outermost, over the letter.
fn accented_letter(w: &mut Writer<'_, Latex>, character: char) {
    match tables::decompose(character) {
        Some((base, mark)) if under_over::mark_command(mark).is_some() => {
            if let Some(command) = under_over::mark_command(mark) {
                w.command(command);
            }
            w.open_group();
            if base.is_ascii_alphabetic() {
                w.char(base);
            } else {
                accented_letter(w, base);
            }
            w.close_group();
        }
        _ => w.char(character),
    }
}

/// Writes the superscript or subscript character `first` at `offset` of
/// `text` and those of its kind that follow it among `rest` as a script
/// of their plain characters, on the item before them when it can carry
/// it, otherwise on an empty group.
#[cold]
fn script_run(
    w: &mut Writer<'_, Latex>,
    text: TextRef,
    offset: usize,
    first: char,
    rest: &mut CharIndices<'_>,
) {
    let Some((plain, superscript)) = tables::script_character(first) else {
        return;
    };
    // The offset in `text` of the start of what `rest` goes through.
    let start = offset + first.len_utf8() - rest.offset();
    let mut held = w.held();
    let taken = if superscript {
        held.superscript != Superscript::None
    } else {
        held.subscript
    };
    let attached = !taken
        && !w.is_space_asked()
        && matches!(w.last, Last::ControlWord | Last::Char(_))
        && !matches!(w.last, Last::Char(c) if c.is_whitespace() || "{&^_".contains(c));
    if !attached {
        w.command("{}");
        held = Held::default();
    }
    w.char_in_place(if superscript { '^' } else { '_' });
    w.open_group();
    w.char(plain);
    w.ledger.written(text, offset);
    while let Some((at, character)) = rest.clone().next()
        && let Some((plain, kind)) = tables::script_character(character)
        && kind == superscript
    {
        rest.next();
        w.char(plain);
        w.ledger.written(text, start + at);
    }
    w.close_group();
    w.hold(Held {
        subscript: held.subscript || !superscript,
        superscript: if superscript {
            Superscript::Other
        } else {
            held.superscript
        },
    });
}

/// Writes the characters of a token in math mode, each as its command
/// or character; a character with no math-mode symbol goes in `\text`.
fn characters(w: &mut Writer<'_, Latex>, token: Token, text: &str, range: Range<usize>) {
    let mut in_text = false;
    let start = range.start;
    let mut characters = text.get(range).unwrap_or("").char_indices();
    while let Some((offset, character)) = characters.next() {
        let offset = start + offset;
        // A space character inside a name is a space of rule S4; inside
        // a number it is the thin space of rule C7.
        if token.class != Class::Number
            && let Some(width) = tables::space_character_width(character)
        {
            if in_text {
                w.close_group();
                in_text = false;
            }
            Latex::space(w, width);
            w.ledger.written(token.text, offset);
            continue;
        }
        if tables::script_character(character).is_some() {
            if in_text {
                w.close_group();
                in_text = false;
            }
            script_run(w, token.text, offset, character, &mut characters);
            continue;
        }
        let mut spelling = spelling(character, token.class);
        if matches!(spelling, Spelling::Unmapped) {
            // A letter that Unicode composes from a Latin letter and
            // accents is the accent command over the letter, as it is
            // alone.
            if accent_base(character).is_some() {
                if in_text {
                    w.close_group();
                    in_text = false;
                }
                accented_letter(w, character);
                w.ledger.written(token.text, offset);
                continue;
            }
            // A combining mark that KaTeX cannot read where the text
            // would hold it is left out before the text opens.
            if unreadable_mark(if in_text { w.out } else { "" }, character) {
                spelling = Spelling::Omitted;
            }
        }
        let textual = matches!(spelling, Spelling::Text(_) | Spelling::Unmapped);
        if in_text != textual && !matches!(spelling, Spelling::Omitted) {
            if textual {
                w.command("\\text");
                w.open_group();
            } else {
                w.close_group();
            }
            in_text = textual;
        }
        // A relation followed by the combining slash is struck by
        // `\not`, which comes before it.
        let struck = matches!(spelling, Spelling::Char(_) | Spelling::Command(_))
            && characters.as_str().starts_with(NEGATION_OVERLAY);
        if struck {
            characters.next();
        }
        if struck {
            w.command("\\not");
        }
        match spelling {
            Spelling::Char(character) => w.char(character),
            Spelling::Command(command) | Spelling::Text(command) => {
                // The degree sign is written as a superscript, on an
                // empty group unless it can attach to the item before it,
                // as a script on an empty base does: one that carries no
                // script yet.
                let attached = character == '\u{b0}'
                    && w.held == Held::default()
                    && matches!(w.last, Last::Char(c) if c.is_alphanumeric() || matches!(c, ')' | ']' | '|'));
                w.command(
                    command
                        .strip_prefix("{}")
                        .filter(|_| attached)
                        .unwrap_or(command),
                );
                if character == '\u{b0}' {
                    w.hold(Held {
                        subscript: false,
                        superscript: Superscript::Other,
                    });
                }
            }
            Spelling::Unmapped => {
                text_char(w, character);
                w.fallbacks.push(Recorded {
                    code: FallbackCode::UnmappedCharacter,
                    detail: token.text.slice(offset, offset + character.len_utf8()),
                });
            }
            Spelling::Omitted => w.fallbacks.push(Recorded {
                code: FallbackCode::UnmappedCharacter,
                detail: token.text.slice(offset, offset + character.len_utf8()),
            }),
        }
        w.ledger.written(token.text, offset);
        if struck {
            w.ledger.written(token.text, offset + character.len_utf8());
        }
    }
    if in_text {
        w.close_group();
    }
}

/// Writes a function name: the control word of a known name, otherwise
/// `\operatorname` with the name in a group.
fn function_name(w: &mut Writer<'_, Latex>, token: Token, text: &str) {
    if tables::is_function_name(text) {
        w.control_word(text);
    } else {
        w.command("\\operatorname");
        w.open_group();
        for character in text.chars() {
            match tables::space_character_width(character) {
                Some(width) => Latex::space(w, width),
                None => w.char(character),
            }
        }
        w.close_group();
    }
    for (offset, _) in text.char_indices() {
        w.ledger.written(token.text, offset);
    }
}

/// Writes node `id` as an optional argument in square brackets, inside
/// a script. A `]` inside it would end it early, and a group at its start
/// followed by a script is not read as one argument, so such an argument
/// is put in braces.
fn square_argument(w: &mut Writer<'_, Latex>, id: NodeId) {
    w.open_delimiter('[');
    let start = w.out.len();
    w.in_script(|w| w.node(id));
    if w.out
        .get(start..)
        .is_some_and(|written| written.contains(']') || written.starts_with('{'))
    {
        w.out.insert(start, '{');
        w.close_group();
    }
    w.close_delimiter(']');
}

/// Writes the characters of `text` in text mode.
fn text_characters(w: &mut Writer<'_, Latex>, text: TextRef) {
    for (offset, character) in w.texts.get(text).char_indices() {
        if text_char(w, character) {
            record_omitted(w, text, offset, character);
        }
        w.ledger.written(text, offset);
    }
}

/// Writes the label `id` of a table row as the argument of `\tag*`, which
/// is text. A label of text, numbers, and brackets and punctuation that
/// look the same in text, such as `(2.1)`, is written as text, with text
/// in a style other than the normal one in its text command; any other
/// label is math between `$` marks.
pub(super) fn label_text(w: &mut Writer<'_, Latex>, id: NodeId) {
    if is_plain(w.tree, w.texts, id) {
        plain(w, id);
    } else {
        w.open_delimiter('$');
        w.node(id);
        w.close_delimiter('$');
    }
}

/// The operator characters that text draws as math does.
const PLAIN_OPERATORS: &str = "()[].,:;/";

/// Whether node `id` is text, numbers or plain operators only, which
/// text mode draws as math mode does.
fn is_plain(tree: &Tree, texts: Texts, id: NodeId) -> bool {
    match tree.kind(id) {
        Kind::Row | Kind::Fence { .. } => {
            tree.children(id).all(|child| is_plain(tree, texts, child))
        }
        Kind::Text { variant, .. } => text_command(variant).is_some(),
        Kind::Token(Token {
            class: Class::Number,
            variant: Variant::Normal,
            ..
        }) => true,
        Kind::Token(Token {
            class: Class::Operator(_),
            text,
            ..
        }) => texts.get(text).chars().all(|c| PLAIN_OPERATORS.contains(c)),
        _ => false,
    }
}

/// Writes the plain node `id` in text mode. Text in a variant other than
/// the normal one is in its text command.
fn plain(w: &mut Writer<'_, Latex>, id: NodeId) {
    match w.tree.kind(id) {
        Kind::Text { text, variant } if variant != Variant::Normal => {
            if let Some(command) = text_command(variant) {
                w.command(command);
                w.open_group();
                text_characters(w, text);
                w.close_group();
            }
        }
        Kind::Token(Token { text, .. }) | Kind::Text { text, .. } => text_characters(w, text),
        _ => {
            for child in w.tree.children(id) {
                plain(w, child);
            }
        }
    }
}

/// Writes one character in text mode. Returns whether it was left out
/// although it is a character that text holds: one that no renderer can
/// show, and a combining mark that KaTeX cannot read there.
fn text_char(w: &mut Writer<'_, Latex>, character: char) -> bool {
    match character {
        _ if tables::latex::is_omitted(character) => return true,
        '\u{300}'..='\u{36f}' if unreadable_mark(w.out, character) => return true,
        '#' => w.command("\\#"),
        '$' => w.command("\\$"),
        '%' => w.command("\\%"),
        '&' => w.command("\\&"),
        '_' => w.command("\\_"),
        '{' => w.command("\\{"),
        '}' => w.command("\\}"),
        '\\' | '~' | '^' | '<' | '>' => math_in_text(w, character),
        _ if character.is_whitespace() => {
            // Spaces side by side are one, as the end of one text and the
            // start of the next are when the texts are written as one.
            if w.out.ends_with(' ') {
                return false;
            }
            // A space directly after a control word would end the word
            // and vanish; an empty group keeps it.
            if w.after_control_word() {
                w.out.push_str("{}");
            }
            w.char_in_place(' ');
        }
        // A Greek letter in text is the letter of math, as authors type it.
        _ if tables::latex::is_math_only(character) || tables::is_greek_letter(character) => {
            math_in_text(w, character);
        }
        _ => w.char(character),
    }
    false
}

/// Whether `character` is a combining mark that KaTeX cannot read when
/// it follows `written`, the output so far. KaTeX reads a mark of the
/// Combining Diacritical Marks block, U+0300 to U+036F, as an accent on
/// the character before it, and knows only the marks of [`TEXT_ACCENTS`];
/// it fails on any other, and on every mark of the block after a space, a
/// brace, a `$` or a control symbol such as `\%`, the only places in text
/// output where `{`, `}`, `$`, `#`, `%`, `&` and `_` occur. Marks of the
/// other combining blocks are characters of their own to KaTeX, and
/// MathJax reads every mark.
fn unreadable_mark(written: &str, character: char) -> bool {
    matches!(character, '\u{300}'..='\u{36f}')
        && (!TEXT_ACCENTS.contains(&character)
            || written.chars().next_back().is_none_or(|before| {
                before.is_whitespace() || matches!(before, '{' | '}' | '$' | '#' | '%' | '&' | '_')
            }))
}

/// The combining marks that KaTeX reads after a character of text: the
/// marks of the LaTeX text accents `` \` ``, `\'`, `\^`, `\"`, `\~`, `\=`,
/// `\.`, `\u`, `\v`, `\H`, `\r` and `\c`.
const TEXT_ACCENTS: [char; 12] = [
    '\u{300}', '\u{301}', '\u{302}', '\u{303}', '\u{304}', '\u{306}', '\u{307}', '\u{308}',
    '\u{30a}', '\u{30b}', '\u{30c}', '\u{327}',
];

/// Records a character of text that is left out.
fn record_omitted(w: &mut Writer<'_, Latex>, text: TextRef, offset: usize, character: char) {
    w.fallbacks.push(Recorded {
        code: FallbackCode::UnmappedCharacter,
        detail: text.slice(offset, offset + character.len_utf8()),
    });
}

/// Writes a character that has no text-mode spelling both renderers
/// accept as its math-mode spelling between `$` marks.
/// Whether the item after node `id` in its row starts with a binary
/// operator, a relation or an integral, before which amsmath sets
/// `\dots` as `\cdots`.
fn before_centring(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    let Some(mut next) = w.neighbours(id).1 else {
        return false;
    };
    // The base of a script or of limits is what follows first.
    while matches!(w.tree.kind(next), Kind::Script { .. } | Kind::UnderOver(_)) {
        match w.tree.children(next).next() {
            Some(base) => next = base,
            None => return false,
        }
    }
    match w.tree.kind(next) {
        Kind::Token(Token { text, .. }) => w
            .texts
            .get(text)
            .chars()
            .next()
            .is_some_and(tables::latex::centres_dots),
        _ => false,
    }
}

fn math_in_text(w: &mut Writer<'_, Latex>, character: char) {
    w.char('$');
    match spelling(character, Class::Identifier) {
        Spelling::Command(command) => w.command(command),
        Spelling::Char(character) => w.char(character),
        Spelling::Text(_) | Spelling::Unmapped | Spelling::Omitted => {}
    }
    w.char('$');
}

/// How a character of a token of this class is written in math mode.
pub(super) fn spelling(character: char, class: Class) -> Spelling {
    match (character, class) {
        // Letters and digits, most of what is written, are themselves.
        _ if character.is_ascii_alphanumeric() => Spelling::Char(character),
        _ if tables::latex::is_omitted(character) => Spelling::Omitted,
        (',', Class::Number) => Spelling::Command("{,}"),
        // A space of any width between digits groups them.
        (space, Class::Number) if space.is_whitespace() => Spelling::Command("\\,"),
        (' ' | '\u{a0}', _) => Spelling::Command("\\ "),
        ('#', _) => Spelling::Command("\\#"),
        ('$', _) => Spelling::Command("\\$"),
        ('%', _) => Spelling::Command("\\%"),
        ('&', _) => Spelling::Command("\\&"),
        ('_', _) => Spelling::Command("\\_"),
        ('{', _) => Spelling::Command("\\{"),
        ('}', _) => Spelling::Command("\\}"),
        ('\\', _) => Spelling::Command("\\backslash"),
        ('^', _) => Spelling::Command("\\hat{}"),
        ('~', _) => Spelling::Command("\\sim"),
        // A prime is written as apostrophes, one for each prime.
        ('\'' | '\u{2019}' | '\u{2032}', _) => Spelling::Command("'"),
        ('\u{2033}', _) => Spelling::Command("''"),
        ('\u{2034}', _) => Spelling::Command("'''"),
        ('\u{2057}', _) => Spelling::Command("''''"),
        ('"', _) => Spelling::Text("\""),
        // The grave accent command takes an argument; the empty group is
        // one.
        ('`', _) => Spelling::Text("\\`{}"),
        _ if character.is_ascii_control() => Spelling::Unmapped,
        _ if character.is_ascii() => Spelling::Char(character),
        _ => symbol(character, class).map_or(Spelling::Unmapped, |command| {
            // A symbol that is one plain character, such as the minus
            // sign's `-`, is written as that character.
            let mut characters = command.chars();
            match (characters.next(), characters.next()) {
                (Some(only), None) => Spelling::Char(only),
                _ => Spelling::Command(command),
            }
        }),
    }
}

/// The table's command for a character outside ASCII: the command of an
/// identifier where the table has one, otherwise the general command.
/// The atom class that TeX gives the command written for `character` in
/// a token of `class`.
fn written_class(character: char, class: Class) -> Option<tables::latex::TexClass> {
    let command = symbol(character, class)?;
    Some(tables::latex::command_class(character, command.get(1..)?))
}

fn symbol(character: char, class: Class) -> Option<&'static str> {
    match class {
        Class::Identifier => tables::latex::identifier_symbol(character),
        _ => None,
    }
    .or_else(|| tables::latex::symbol(character))
}

/// Writes the characters in `range` of the text in the style command,
/// unless there are none.
fn styled_run(
    w: &mut Writer<'_, Latex>,
    token: Token,
    text: &str,
    command: &str,
    range: Range<usize>,
) {
    if range.is_empty() {
        return;
    }
    let bold = is_bold_form(token.variant);
    if bold {
        w.command("\\boldsymbol");
        w.open_group();
    }
    w.command(command);
    w.open_group();
    characters(w, token, text, range);
    w.close_group();
    if bold {
        w.close_group();
    }
}

/// Whether the variant is the bold form of a style with a command of its
/// own, which is written in that command inside `\boldsymbol`, as
/// `\boldsymbol{\mathsf{Y}}`.
fn is_bold_form(variant: Variant) -> bool {
    matches!(
        variant,
        Variant::BoldSansSerif
            | Variant::SansSerifBoldItalic
            | Variant::BoldFraktur
            | Variant::BoldScript
    )
}

/// Whether the variant's command changes Latin letters and digits only.
fn latin_only(variant: Variant) -> bool {
    matches!(
        variant,
        Variant::Normal
            | Variant::SansSerif
            | Variant::BoldSansSerif
            | Variant::SansSerifItalic
            | Variant::SansSerifBoldItalic
            | Variant::Monospace
    )
}

/// The command that sets a token's characters in its variant, if any.
fn variant_command(variant: Variant, text: &str) -> Option<&'static str> {
    style_span(variant, text).map(|(command, _, _)| command)
}

/// The command that sets a token's characters in its variant, with the
/// byte range of the text it covers: from the first to the last letter
/// or digit that the style has a form for. Brackets, signs, commas and
/// other characters are the same in every style, so a text without a
/// letter or digit takes no command and the characters at its ends stay
/// outside it.
fn style_span(variant: Variant, text: &str) -> Option<(&'static str, usize, usize)> {
    let command = style_command(variant, text)?;
    let styled = |c: char| match variant {
        Variant::Script
        | Variant::BoldScript
        | Variant::Roundhand
        | Variant::Fraktur
        | Variant::BoldFraktur => c.is_alphabetic(),
        _ if latin_only(variant) => c.is_ascii_alphanumeric(),
        _ => c.is_alphanumeric(),
    };
    let start = text.find(styled)?;
    let end = text.rfind(styled)?;
    let last = text.get(end..)?.chars().next()?;
    // Primes after the last letter stay with it: a prime outside the
    // command would be the superscript of the item, and a script after
    // it would be a second one.
    let after = end + last.len_utf8();
    let primes = text
        .get(after..)?
        .chars()
        .take_while(|&c| super::prime_count(c) > 0)
        .map(char::len_utf8)
        .sum::<usize>();
    Some((command, start, after + primes))
}

fn style_command(variant: Variant, text: &str) -> Option<&'static str> {
    match variant {
        // Commands and symbols are upright or have no upright form; only
        // Latin letters change.
        Variant::Normal => text
            .chars()
            .any(|c| c.is_ascii_alphabetic())
            .then_some("\\mathrm"),
        Variant::Bold => Some(
            if text.chars().any(|c| c.is_alphabetic() && !c.is_ascii()) {
                "\\boldsymbol"
            } else {
                "\\mathbf"
            },
        ),
        Variant::BoldItalic => Some("\\boldsymbol"),
        Variant::DoubleStruck => Some("\\mathbb"),
        Variant::Script | Variant::BoldScript => Some("\\mathcal"),
        Variant::Roundhand => Some("\\mathscr"),
        Variant::Fraktur | Variant::BoldFraktur => Some("\\mathfrak"),
        // The sans-serif and monospace commands change only Latin letters
        // and digits.
        Variant::SansSerif
        | Variant::BoldSansSerif
        | Variant::SansSerifItalic
        | Variant::SansSerifBoldItalic => has_latin(text).then_some("\\mathsf"),
        Variant::Monospace => has_latin(text).then_some("\\mathtt"),
        // Italic letters are the letters of math mode: the plain letters
        // draw them, one or several.
        Variant::Italic
        | Variant::Initial
        | Variant::Tailed
        | Variant::Looped
        | Variant::Stretched => None,
    }
}

/// Whether text holds a Latin letter or a digit.
fn has_latin(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_alphanumeric())
}

/// The style commands whose runs of single-character tokens are written
/// as one command: KaTeX builds the same MathML for the merged form as
/// for the separate commands.
const MERGING_STYLES: [&str; 8] = [
    "\\mathrm",
    "\\mathbf",
    "\\mathsf",
    "\\mathtt",
    "\\mathcal",
    "\\mathscr",
    "\\mathbb",
    "\\mathfrak",
];

/// The text-mode command for text in a variant, if it has one.
fn text_command(variant: Variant) -> Option<&'static str> {
    match variant {
        Variant::Normal => Some("\\text"),
        Variant::Bold => Some("\\textbf"),
        Variant::Italic => Some("\\textit"),
        Variant::SansSerif => Some("\\textsf"),
        Variant::Monospace => Some("\\texttt"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FormatOptions;

    fn spaces(width: i32) -> String {
        let mut tree = Tree::default();
        tree.leaf(Kind::Space { width });
        let mut out = String::new();
        let texts = Texts {
            input: "",
            scratch: "",
        };
        Latex::write(
            LatexOptions::DEFAULT,
            &tree,
            texts,
            false,
            &mut out,
            &mut Vec::new(),
            &mut Ledger::default(),
        );
        out
    }

    #[test]
    fn spaces_use_the_nearest_commands() {
        assert_eq!(spaces(0), "");
        assert_eq!(spaces(3), "\\,");
        assert_eq!(spaces(4), "\\:");
        assert_eq!(spaces(6), "\\ ");
        assert_eq!(spaces(40), "\\qquad\\:");
        assert_eq!(spaces(-1), "\\!");
        assert_eq!(spaces(-5), "\\!\\!");
        assert_eq!(spaces(i32::MAX), "\\qquad".repeat(16));
        assert_eq!(spaces(i32::MIN), "\\!".repeat(192));
    }

    #[test]
    fn phantoms_keep_the_dimensions_they_keep() {
        let phantom = |shown, width, height, depth| {
            let mut tree = Tree::default();
            let id = tree.open(Kind::Phantom {
                shown,
                kept: Dimensions {
                    width,
                    height,
                    depth,
                },
            });
            tree.leaf(Kind::Row);
            tree.close(id);
            let mut out = String::new();
            let texts = Texts {
                input: "",
                scratch: "",
            };
            Latex::write(
                LatexOptions::DEFAULT,
                &tree,
                texts,
                false,
                &mut out,
                &mut Vec::new(),
                &mut Ledger::default(),
            );
            out
        };
        assert_eq!(phantom(false, true, true, true), "\\phantom{}");
        assert_eq!(phantom(false, true, false, false), "\\hphantom{}");
        assert_eq!(phantom(false, false, true, true), "\\vphantom{}");
        assert_eq!(phantom(true, true, false, false), "\\smash{}");
        assert_eq!(phantom(true, true, true, true), "");
        assert_eq!(phantom(false, false, false, false), "");
    }
}
