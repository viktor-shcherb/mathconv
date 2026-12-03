//! The LaTeX writer: walks the math tree once and appends LaTeX in the
//! fixed style of the output style rules.

use super::starts_tag;
use crate::tables;
use crate::tree::{Class, Form, Kind, NodeId, Texts, Token, Tree, Variant};
use crate::{Delimiters, FallbackCode, Recorded};

/// Appends the body that `body` writes to `out`, between the markers the
/// `delimiters` option chooses. An empty body gets no markers.
pub fn delimit(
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

/// Appends the LaTeX body of `tree` to `out`.
pub fn write(tree: &Tree, texts: Texts, out: &mut String, fallbacks: &mut Vec<Recorded>) {
    let mut writer = Writer {
        tree,
        texts,
        out,
        fallbacks,
        pending_space: false,
        last: Last::GroupStart,
    };
    if let Some(root) = tree.root() {
        writer.node(root);
    }
}

/// What the output ends with, as far as spacing decisions need to know.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Last {
    /// The start of the output or of a group.
    GroupStart,
    /// A control word such as `\alpha`.
    ControlWord,
    Char(char),
}

/// How one character of a token is written in math mode.
enum Spelling {
    Char(char),
    Command(&'static str),
    /// A character with no command, written in `\text{}`.
    Unmapped,
}

struct Writer<'a> {
    tree: &'a Tree,
    texts: Texts<'a>,
    out: &'a mut String,
    fallbacks: &'a mut Vec<Recorded>,
    /// A space between items has been asked for and not yet written.
    pending_space: bool,
    last: Last,
}

impl Writer<'_> {
    fn node(&mut self, id: NodeId) {
        match self.tree.kind(id) {
            Kind::Token(token) => self.token(token),
            Kind::Text { text, variant } => {
                let text = self.texts.get(text);
                if !text.is_empty() {
                    self.command(text_command(variant));
                    self.open_group();
                    for character in text.chars() {
                        self.text_char(character);
                    }
                    self.close_group();
                }
            }
            Kind::Space { width } => self.space(width),
            // The kinds the MathML reader does not produce are written as
            // a row of their children.
            Kind::Row
            | Kind::Unknown
            | Kind::Fraction { .. }
            | Kind::Script { .. }
            | Kind::UnderOver { .. }
            | Kind::Root
            | Kind::Fence { .. }
            | Kind::Table { .. }
            | Kind::Enclosure { .. }
            | Kind::Phantom { .. }
            | Kind::Verbatim(_) => {
                for child in self.tree.children(id) {
                    self.node(child);
                }
            }
        }
    }

    /// Writes a token: its variant command around its characters, and the
    /// space the operator dictionary gives an operator.
    fn token(&mut self, token: Token) {
        let text = self.texts.get(token.text);
        if text.is_empty() {
            return;
        }
        let operator = match token.class {
            Class::Operator(operator) => Some(operator),
            _ => None,
        };
        if operator.is_some_and(|o| o.space_before > 0) {
            self.pending_space = true;
        }
        let lone_bar = text == "|" && operator.is_some_and(|o| o.form == Form::Infix);
        if lone_bar {
            // The rewrite stage leaves a bar without a partner as a lone
            // bar; between items it is `\mid`.
            self.command("\\mid");
            self.pending_space = true;
            return;
        }
        let variant = variant_command(token.variant, text);
        if let Some(command) = variant {
            self.command(command);
            self.open_group();
        }
        let mut in_text = false;
        for (offset, character) in text.char_indices() {
            let spelling = spelling(character, token.class);
            if in_text && !matches!(spelling, Spelling::Unmapped) {
                self.close_group();
                in_text = false;
            }
            match spelling {
                Spelling::Char(character) => self.char(character),
                Spelling::Command(command) => self.command(command),
                Spelling::Unmapped => {
                    if !in_text {
                        self.command("\\text");
                        self.open_group();
                        in_text = true;
                    }
                    self.text_char(character);
                    self.fallbacks.push(Recorded {
                        code: FallbackCode::UnmappedCharacter,
                        detail: token.text.slice(offset, offset + character.len_utf8()),
                    });
                }
            }
        }
        if in_text {
            self.close_group();
        }
        if variant.is_some() {
            self.close_group();
        }
        if operator.is_some_and(|o| o.space_after > 0) {
            self.pending_space = true;
        }
    }

    /// Writes a space as the spacing commands nearest to its width:
    /// `\qquad` for each full 36 eighteenths of an em, then the nearest
    /// command for the rest, which is left out when it is narrower than
    /// one eighteenth.
    fn space(&mut self, width: i32) {
        const COMMANDS: [(i32, &str); 6] = [
            (-3, "\\!"),
            (3, "\\,"),
            (4, "\\:"),
            (5, "\\;"),
            (18, "\\quad"),
            (36, "\\qquad"),
        ];
        let mut rest = width;
        while rest > 36 {
            self.command("\\qquad");
            rest -= 36;
        }
        if rest.abs() < 1 {
            return;
        }
        let nearest = COMMANDS
            .iter()
            .min_by_key(|(command_width, _)| (command_width - rest).abs());
        if let Some((_, command)) = nearest {
            self.command(command);
        }
    }

    /// Writes one character in text mode.
    fn text_char(&mut self, character: char) {
        match character {
            '#' => self.command("\\#"),
            '$' => self.command("\\$"),
            '%' => self.command("\\%"),
            '&' => self.command("\\&"),
            '_' => self.command("\\_"),
            '{' => self.command("\\{"),
            '}' => self.command("\\}"),
            '\\' | '~' | '^' | '<' | '>' => self.math_in_text(character),
            ' ' | '\u{a0}' => {
                // A space directly after a control word would end the
                // word and vanish; an empty group keeps it.
                if self.last == Last::ControlWord {
                    self.out.push_str("{}");
                }
                self.out.push(' ');
                self.last = Last::Char(' ');
            }
            _ => self.char(character),
        }
    }

    /// Writes a character that has no text-mode spelling both renderers
    /// accept as its math-mode spelling between `$` marks.
    fn math_in_text(&mut self, character: char) {
        self.char('$');
        match spelling(character, Class::Identifier) {
            Spelling::Command(command) => self.command(command),
            Spelling::Char(character) => self.char(character),
            Spelling::Unmapped => {}
        }
        self.char('$');
    }

    /// Writes the space asked for between items, and the spaces that keep
    /// a control word from running into a letter or digit and `<` from
    /// looking like the start of a tag.
    fn separate(&mut self, next: char) {
        let space = match self.last {
            Last::GroupStart => false,
            Last::ControlWord => self.pending_space || next.is_ascii_alphanumeric(),
            Last::Char('<') => self.pending_space || starts_tag(next),
            Last::Char(_) => self.pending_space,
        };
        if space {
            self.out.push(' ');
        }
        self.pending_space = false;
    }

    fn char(&mut self, character: char) {
        self.separate(character);
        self.out.push(character);
        self.last = Last::Char(character);
    }

    /// Writes a command: a control word such as `\alpha`, a control
    /// symbol such as `\%`, or a short fixed sequence such as `{,}`.
    fn command(&mut self, command: &str) {
        let Some(first) = command.chars().next() else {
            return;
        };
        self.separate(first);
        self.out.push_str(command);
        let word = command
            .strip_prefix('\\')
            .is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphabetic()));
        self.last = if word {
            Last::ControlWord
        } else {
            command.chars().next_back().map_or(self.last, Last::Char)
        };
    }

    fn open_group(&mut self) {
        self.out.push('{');
        self.pending_space = false;
        self.last = Last::GroupStart;
    }

    fn close_group(&mut self) {
        self.pending_space = false;
        self.out.push('}');
        self.last = Last::Char('}');
    }
}

/// How a character of a token of this class is written in math mode.
fn spelling(character: char, class: Class) -> Spelling {
    match (character, class) {
        (',', Class::Number) => Spelling::Command("{,}"),
        (' ', Class::Number) => Spelling::Command("\\,"),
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
        ('"' | '`', _) => Spelling::Unmapped,
        _ if character.is_ascii_control() => Spelling::Unmapped,
        _ if character.is_ascii() => Spelling::Char(character),
        _ => tables::symbol(character).map_or(Spelling::Unmapped, Spelling::Command),
    }
}

/// The command that sets a token's characters in its variant, if any.
fn variant_command(variant: Variant, text: &str) -> Option<&'static str> {
    let has_letter = text.chars().any(char::is_alphabetic);
    match variant {
        Variant::Italic => (text.chars().nth(1).is_some()).then_some("\\mathit"),
        Variant::Normal => has_letter.then_some("\\mathrm"),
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
        Variant::Fraktur | Variant::BoldFraktur => Some("\\mathfrak"),
        Variant::SansSerif
        | Variant::BoldSansSerif
        | Variant::SansSerifItalic
        | Variant::SansSerifBoldItalic => Some("\\mathsf"),
        Variant::Monospace => Some("\\mathtt"),
        Variant::Initial | Variant::Tailed | Variant::Looped | Variant::Stretched => None,
    }
}

/// The text-mode command for text in a variant.
fn text_command(variant: Variant) -> &'static str {
    match variant {
        Variant::Bold => "\\textbf",
        Variant::Italic => "\\textit",
        Variant::SansSerif => "\\textsf",
        Variant::Monospace => "\\texttt",
        _ => "\\text",
    }
}
