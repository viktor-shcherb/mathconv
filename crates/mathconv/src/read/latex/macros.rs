//! Macros: the definitions that a formula or a preamble makes with
//! `\newcommand`, `\renewcommand`, `\providecommand`, `\def`, `\let` and
//! `\DeclareMathOperator`, and the preamble that a converter shares among
//! its formulas.

use super::lex::{LexBuffers, Lexer, Tok, TokKind};
use crate::tree::{TextRef, Texts};

/// Where the text of a definition lies: in the formula, or in the
/// preamble of the converter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Text(TextRef),
    /// A byte range of the preamble.
    Preamble(u32, u32),
    /// Text of the reader's own macros.
    Static(&'static str),
}

/// What a macro stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// Its body, with parameters replaced by arguments.
    Body,
    /// An operator name: `\operatorname` of its body, starred when the
    /// operator takes limits.
    Operator { limits: bool },
    /// The control sequence it was made equal to with `\let`.
    Alias(Span),
    /// The character it was made equal to with `\let`.
    Character(char, Span),
}

/// One definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition {
    pub name: Span,
    /// The number of parameters, the optional one included.
    pub params: u8,
    /// The default of the first parameter, which makes it optional.
    pub default: Option<Span>,
    pub body: Span,
    pub meaning: Meaning,
}

impl Definition {
    /// What expanding the macro costs against the expansion limit: the
    /// bytes of its body.
    pub fn cost(self) -> usize {
        match self.body {
            Span::Text(text) => text.end() - text.start(),
            Span::Preamble(start, end) => end.saturating_sub(start) as usize,
            Span::Static(text) => text.len(),
        }
    }
}

/// The definitions of a preamble, made once for a converter and read by
/// every formula it converts.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Preamble {
    text: String,
    /// The definitions, sorted by name; of several with one name, the
    /// last made.
    definitions: Vec<Definition>,
}

impl Preamble {
    /// Reads the definitions of `text`. Everything else in it, such as
    /// `\usepackage` or text, is skipped.
    pub fn read(text: &str) -> Self {
        let mut scratch = String::new();
        let mut local = Vec::new();
        let mut buffers = LexBuffers::default();
        {
            let macros = Macros {
                local: &mut local,
                preamble: None,
            };
            let body = TextRef::input(0, text.len());
            let mut lexer = Lexer::new(text, body, &mut scratch, macros, &mut buffers);
            loop {
                let tok = lexer.next_raw();
                match tok.kind {
                    TokKind::End => break,
                    TokKind::Control => {
                        if let Some(command) = DefinitionCommand::named(lexer.get(tok.name())) {
                            let star = lexer.takes_char('*');
                            let _ = define(&mut lexer, command, star);
                        }
                    }
                    _ => {}
                }
            }
        }
        // Definitions read from text that the lexer copied, which a
        // preamble never needs, are left out.
        let to_span = |span: Span| match span {
            Span::Text(text) if !text.is_scratch() => Some(Span::Preamble(
                u32::try_from(text.start()).unwrap_or(u32::MAX),
                u32::try_from(text.end()).unwrap_or(u32::MAX),
            )),
            _ => None,
        };
        let mut definitions: Vec<Definition> = local
            .iter()
            .filter_map(|definition| {
                Some(Definition {
                    name: to_span(definition.name)?,
                    params: definition.params,
                    default: match definition.default {
                        Some(default) => Some(to_span(default)?),
                        None => None,
                    },
                    body: to_span(definition.body)?,
                    meaning: match definition.meaning {
                        Meaning::Alias(target) => Meaning::Alias(to_span(target)?),
                        Meaning::Character(character, text) => {
                            Meaning::Character(character, to_span(text)?)
                        }
                        meaning => meaning,
                    },
                })
            })
            .collect();
        let name = |definition: &Definition| match definition.name {
            Span::Preamble(start, end) => text.get(start as usize..end as usize).unwrap_or(""),
            Span::Text(_) | Span::Static(_) => "",
        };
        // A stable sort keeps definitions of one name in the order they
        // were made; the last of them counts.
        definitions.sort_by(|a, b| name(a).cmp(name(b)));
        let mut kept: Vec<Definition> = Vec::with_capacity(definitions.len());
        for definition in definitions {
            match kept.last_mut() {
                Some(last) if name(last) == name(&definition) => *last = definition,
                _ => kept.push(definition),
            }
        }
        Self {
            text: text.to_owned(),
            definitions: kept,
        }
    }

    fn get(&self, start: u32, end: u32) -> &str {
        self.text.get(start as usize..end as usize).unwrap_or("")
    }

    fn find(&self, name: &str) -> Option<Definition> {
        let index = self
            .definitions
            .binary_search_by(|definition| match definition.name {
                Span::Preamble(start, end) => self.get(start, end).cmp(name),
                Span::Text(_) | Span::Static(_) => std::cmp::Ordering::Less,
            })
            .ok()?;
        self.definitions.get(index).copied()
    }
}

/// The macros a formula sees: its own definitions, then those of the
/// preamble.
pub struct Macros<'p> {
    pub local: &'p mut Vec<Definition>,
    pub preamble: Option<&'p Preamble>,
}

impl Macros<'_> {
    /// The definition of the control sequence `name`, without its
    /// backslash; the formula's latest definition first.
    pub fn find(&self, name: &str, texts: Texts) -> Option<Definition> {
        if let Some(definition) = self
            .local
            .iter()
            .rev()
            .find(|definition| self.span_text(definition.name, texts) == name)
        {
            return Some(*definition);
        }
        if let Some(definition) = self.preamble.and_then(|preamble| preamble.find(name)) {
            return Some(definition);
        }
        super::commands::known_macro(name).map(|body| Definition {
            name: Span::Static(""),
            params: u8::from(body.contains("#1")),
            default: None,
            body: Span::Static(body),
            meaning: Meaning::Body,
        })
    }

    fn span_text<'t>(&'t self, span: Span, texts: Texts<'t>) -> &'t str {
        match span {
            Span::Text(text) => texts.get(text),
            Span::Preamble(start, end) => self.preamble.map_or("", |p| p.get(start, end)),
            Span::Static(text) => text,
        }
    }

    /// The text of `span` as a reference into the input or the scratch
    /// buffer: preamble text is copied to the end of the scratch buffer.
    pub fn text_ref(&self, span: Span, scratch: &mut String) -> TextRef {
        match span {
            Span::Text(text) => text,
            Span::Preamble(start, end) => {
                let from = scratch.len();
                if let Some(preamble) = self.preamble {
                    scratch.push_str(preamble.get(start, end));
                }
                TextRef::scratch(from, scratch.len())
            }
            Span::Static(text) => {
                let from = scratch.len();
                scratch.push_str(text);
                TextRef::scratch(from, scratch.len())
            }
        }
    }
}

/// The commands that define macros.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinitionCommand {
    /// `\newcommand` and `\renewcommand`.
    Command,
    /// `\providecommand`, which defines only what is not defined.
    Provide,
    /// `\def` and its kin `\gdef`, `\edef` and `\xdef`.
    Def,
    Let,
    /// `\DeclareMathOperator`.
    Operator,
}

impl DefinitionCommand {
    /// The definition command of a control word, without its backslash.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "newcommand" | "renewcommand" | "DeclareRobustCommand" => Self::Command,
            "providecommand" => Self::Provide,
            "def" | "gdef" | "edef" | "xdef" => Self::Def,
            "let" => Self::Let,
            "DeclareMathOperator" => Self::Operator,
            _ => return None,
        })
    }
}

/// Reads a definition made by `command`, the star after it already read,
/// and adds it to the formula's macros. Returns the name of the
/// definition when it is incomplete, which the reader records; a
/// definition that ends early defines nothing.
pub fn define(lexer: &mut Lexer, command: DefinitionCommand, star: bool) -> Result<(), TextRef> {
    let Some((name, internal)) = read_name(lexer) else {
        return Err(TextRef::EMPTY);
    };
    let definition = match command {
        DefinitionCommand::Command | DefinitionCommand::Provide => {
            let params = lexer
                .read_raw_optional()
                .map_or(0, |count| digit_count(lexer.get(count)));
            let default = if params > 0 {
                lexer.read_raw_optional().map(Span::Text)
            } else {
                None
            };
            let body = lexer.read_body().ok_or(name)?;
            Definition {
                name: Span::Text(name),
                params,
                default,
                body: Span::Text(body),
                meaning: Meaning::Body,
            }
        }
        DefinitionCommand::Def => {
            let mut params = 0;
            loop {
                let tok = lexer.next_raw();
                match tok.kind {
                    TokKind::Open => {
                        lexer.back(tok);
                        break;
                    }
                    TokKind::End => return Err(name),
                    TokKind::Char(digit @ '1'..='9') => {
                        params = u8::try_from(u32::from(digit) - u32::from('0')).unwrap_or(0);
                    }
                    _ => {}
                }
            }
            let body = lexer.read_body().ok_or(name)?;
            Definition {
                name: Span::Text(name),
                params,
                default: None,
                body: Span::Text(body),
                meaning: Meaning::Body,
            }
        }
        DefinitionCommand::Let => {
            let mut target = lexer.next_raw_nonspace();
            if target.kind == TokKind::Char('=') {
                target = lexer.next_raw();
                if target.kind == TokKind::Space {
                    target = lexer.next_raw();
                }
            }
            let meaning = match target.kind {
                TokKind::Control if read_internal_rest(lexer, target) => return Ok(()),
                TokKind::Control => Meaning::Alias(Span::Text(target.text)),
                TokKind::Char(character) => Meaning::Character(character, Span::Text(target.text)),
                _ => return Err(name),
            };
            Definition {
                name: Span::Text(name),
                params: 0,
                default: None,
                body: Span::Text(TextRef::EMPTY),
                meaning,
            }
        }
        DefinitionCommand::Operator => {
            let body = lexer.read_raw_group().ok_or(name)?;
            Definition {
                name: Span::Text(name),
                params: 0,
                default: None,
                body: Span::Text(body),
                meaning: Meaning::Operator { limits: star },
            }
        }
    };
    // A definition among TeX internals needs `@` as a letter, which
    // only a package has; it is left out.
    let body = match (definition.meaning, definition.body) {
        (Meaning::Alias(Span::Text(target)), _) | (_, Span::Text(target)) => lexer.get(target),
        _ => "",
    };
    if internal || uses_internals(body) {
        return Ok(());
    }
    if command == DefinitionCommand::Provide
        && (lexer
            .macros
            .find(lexer.texts().get(name), lexer.texts())
            .is_some()
            || super::commands::is_command(lexer.get(name)))
    {
        return Ok(());
    }
    lexer.macros.local.push(definition);
    Ok(())
}

/// Reads the name of the control sequence that a definition defines,
/// braced or not, and whether it is a name of TeX internals, which goes
/// on with `@` as `\\prd@parens` does where `@` is a letter. The rest
/// of such a name is read too.
fn read_name(lexer: &mut Lexer) -> Option<(TextRef, bool)> {
    let tok = lexer.next_raw_nonspace();
    if tok.kind == TokKind::Open {
        let inner = lexer.next_raw_nonspace();
        let mut internal = false;
        loop {
            let next = lexer.next_raw();
            match next.kind {
                TokKind::Close => break,
                TokKind::End => {
                    lexer.back(next);
                    break;
                }
                _ => internal = true,
            }
        }
        return (inner.kind == TokKind::Control).then(|| (inner.name(), internal));
    }
    if tok.kind != TokKind::Control {
        return None;
    }
    Some((tok.name(), read_internal_rest(lexer, tok)))
}

/// Reads the rest of the name of the control sequence `tok` when it is a
/// name of TeX internals: `\@` and the letters after it, or a name that
/// goes on with `@`; returns whether it is one.
fn read_internal_rest(lexer: &mut Lexer, tok: Tok) -> bool {
    let mut internal = lexer.get(tok.name()) == "@";
    let mut end = tok.text;
    loop {
        let next = lexer.next_raw();
        let continues = matches!(next.kind, TokKind::Char(c) if c == '@' || (internal && c.is_ascii_alphabetic()))
            && next.text.is_scratch() == end.is_scratch()
            && next.text.start() == end.end();
        if !continues {
            lexer.back(next);
            return internal;
        }
        internal = true;
        end = next.text;
    }
}

/// Whether a body uses TeX internals: a control sequence whose name is
/// `@` or goes on with `@`.
fn uses_internals(body: &str) -> bool {
    body.split('\\').skip(1).any(|after| {
        after
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .starts_with('@')
    })
}

/// The number of parameters that `\newcommand` declares, 0 to 9.
fn digit_count(text: &str) -> u8 {
    text.trim()
        .parse::<u8>()
        .ok()
        .filter(|count| *count <= 9)
        .unwrap_or(0)
}

impl Tok {
    /// Whether the token is the control sequence `name`.
    pub fn is_control(self, name: &str, texts: Texts) -> bool {
        self.kind == TokKind::Control && texts.get(self.name()) == name
    }
}
