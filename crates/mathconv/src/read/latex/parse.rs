//! The parser: reads the tokens of a formula into the LaTeX tree.
//!
//! The parser descends through groups, arguments and environments, with
//! macros expanded by the lexer as it reads. It repairs what it cannot
//! read: a missing closing brace is supplied at the end of the formula, a
//! stray one is left out, and an unknown command is kept as written.
//! Each repair is recorded.

use super::commands::{self, Command, Infix, ModKind};
use super::lex::{Lexer, Tok, TokKind};
use super::macros::{self, DefinitionCommand};
use super::syntax::{Builder, Limits, MathStyle, NONE, Syn, SynId, Syntax, TableKind};
use crate::tables;
use crate::tree::{FractionLine, TextRef, Variant};
use crate::{FallbackCode, Recorded};

/// Groups, arguments and environments nested deeper than this are read
/// as the characters of their tokens.
pub const MAX_DEPTH: u32 = 256;

/// What ends a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The end of the formula.
    End,
    /// `}`.
    Close,
    /// `\right`, with the text of the command.
    Right(TextRef),
    /// `\end`, with the text of the command; the name of the environment
    /// follows it unread.
    EndEnvironment(TextRef),
    /// `&`.
    Align,
    /// `\\` or `\cr`, with the text of the command.
    RowBreak(TextRef),
    /// `]` that closes an optional argument.
    Bracket,
    /// `$` that ends math inside text.
    Shift,
    /// `\)` that ends math inside text, with the text of the command.
    Paren(TextRef),
}

/// The stops that a list accepts besides the end of the formula.
#[allow(clippy::struct_excessive_bools, reason = "one flag per kind of stop")]
#[derive(Clone, Copy, Debug, Default)]
struct Stops {
    close: bool,
    right: bool,
    environment: bool,
    cells: bool,
    bracket: bool,
    shift: bool,
    paren: bool,
}

impl Stops {
    /// Every stop: for an argument, which ends where the list around it
    /// ends.
    const ALL: Self = Self {
        close: true,
        right: true,
        environment: true,
        cells: true,
        bracket: true,
        shift: true,
        paren: true,
    };

    fn accepts(self, stop: Stop) -> bool {
        match stop {
            Stop::End => true,
            Stop::Close => self.close,
            Stop::Right(_) => self.right,
            Stop::EndEnvironment(_) => self.environment,
            Stop::Align | Stop::RowBreak(_) => self.cells,
            Stop::Bracket => self.bracket,
            Stop::Shift => self.shift,
            Stop::Paren(_) => self.paren,
        }
    }
}

/// The parser of one formula.
pub struct Parser<'a> {
    pub lex: Lexer<'a>,
    pub syntax: &'a mut Syntax,
    pub fallbacks: &'a mut Vec<Recorded>,
    depth: u32,
    /// A line asked for by `\hline` at the start of a row, solid or
    /// dashed, not yet given to the row before it.
    hline: Option<bool>,
    /// Whether the formula is a display formula.
    display: bool,
}

impl<'a> Parser<'a> {
    pub fn new(
        lex: Lexer<'a>,
        syntax: &'a mut Syntax,
        fallbacks: &'a mut Vec<Recorded>,
        display: bool,
    ) -> Self {
        syntax.clear();
        Self {
            lex,
            syntax,
            fallbacks,
            depth: 0,
            hline: None,
            display,
        }
    }

    fn record(&mut self, code: FallbackCode, detail: TextRef) {
        self.fallbacks.push(Recorded { code, detail });
    }

    fn get(&self, text: TextRef) -> &str {
        self.lex.get(text)
    }

    /// Parses the whole formula, whose top level may be lines and cells
    /// as the body of an `align` environment is.
    pub fn formula(&mut self) -> SynId {
        let stops = Stops {
            cells: true,
            ..Stops::default()
        };
        let (first, stop) = self.list(stops);

        if matches!(stop, Stop::Align | Stop::RowBreak(_)) {
            let kind = if stop == Stop::Align {
                TableKind::Aligned
            } else {
                TableKind::Gathered
            };
            let table = self.rows(first, stop, kind, TextRef::EMPTY, stops, TextRef::EMPTY);
            self.leftover(Stop::End);
            table
        } else {
            self.leftover(stop);
            first
        }
    }

    /// Reads past what is left after the formula ended early: closing
    /// braces and the like with nothing to close, each recorded.
    fn leftover(&mut self, stop: Stop) {
        let mut stop = stop;
        loop {
            match stop {
                Stop::End => return,
                Stop::EndEnvironment(_) => {
                    let name = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
                    self.record(FallbackCode::UnbalancedGroup, name);
                }
                _ => self.record(FallbackCode::UnbalancedGroup, TextRef::EMPTY),
            }
            let (_, next) = self.list(Stops {
                cells: true,
                ..Stops::default()
            });
            stop = next;
        }
    }

    /// Reads items into a list until a stop it accepts, and returns the
    /// list with the stop. A stop it does not accept is recorded and
    /// left out.
    fn list(&mut self, stops: Stops) -> (SynId, Stop) {
        if self.depth >= MAX_DEPTH {
            return self.flat(stops);
        }
        self.depth += 1;
        let result = self.items(stops);
        self.depth -= 1;
        result
    }

    /// Reads the items of a list; see [`Self::list`].
    fn items(&mut self, stops: Stops) -> (SynId, Stop) {
        let mut items = Builder::EMPTY;
        let mut numerator: Option<(SynId, Infix, TextRef)> = None;
        let stop = loop {
            let tok = self.lex.next_nonspace();
            match tok.kind {
                TokKind::End => break Stop::End,
                TokKind::Close if stops.close => break Stop::Close,
                TokKind::Align if stops.cells => break Stop::Align,
                TokKind::Close | TokKind::Align => {
                    self.record(FallbackCode::UnbalancedGroup, tok.text);
                }
                TokKind::Open => {
                    let group = self.group(tok);
                    self.ordinary(group);
                    items.push(self.syntax, group);
                }
                TokKind::Super | TokKind::Sub => self.script(&mut items, tok),
                // A right single quotation mark is a prime, as authors type it.
                TokKind::Char('\'' | '\u{2019}') => self.prime(&mut items, tok),
                TokKind::Shift if stops.shift => break Stop::Shift,
                TokKind::Shift | TokKind::Space => {}
                TokKind::Tie => {
                    let space = self.syntax.add(Syn::Space { width: 6 });
                    items.push(self.syntax, space);
                }
                TokKind::Char(']') if stops.bracket => break Stop::Bracket,
                TokKind::Char(mark)
                    if tables::is_combining(mark) && self.joins_mark(items.last, tok) =>
                {
                    // A combining mark belongs to the character before
                    // it, as in a token of MathML.
                    let last = items.last;
                    let extended = |text: TextRef| text.extended_to(tok.text.end());
                    let kind = match self.syntax.kind(last) {
                        Syn::Letter { text } => Syn::Letter {
                            text: extended(text),
                        },
                        Syn::Symbol { text } => Syn::Symbol {
                            text: extended(text),
                        },
                        kind => kind,
                    };
                    self.syntax.set_kind(last, kind);
                }
                TokKind::Char(character) => {
                    let item = self.character(character, tok, true);
                    items.push(self.syntax, item);
                }
                TokKind::Control => {
                    if let Some(stop) = self.control(tok, &mut items, &mut numerator, stops) {
                        break stop;
                    }
                }
            }
        };
        let list = items.into_list(self.syntax);
        let list = match numerator {
            Some((numerator, infix, thickness)) => self.infix(numerator, list, infix, thickness),
            None => list,
        };
        debug_assert!(stops.accepts(stop), "a list ends only at a stop it accepts");
        (list, stop)
    }

    /// Reads a group after its opening brace.
    fn group(&mut self, open: Tok) -> SynId {
        let (list, stop) = self.list(Stops {
            close: true,
            ..Stops::default()
        });
        if stop != Stop::Close {
            self.record(FallbackCode::UnbalancedGroup, open.text);
            self.lex.back(stop_token(stop));
        }
        list
    }

    /// Reads a list nested too deep as the characters of its tokens, up
    /// to the end of its group or of the formula, and records it.
    fn flat(&mut self, stops: Stops) -> (SynId, Stop) {
        self.record(FallbackCode::DepthLimit, TextRef::EMPTY);
        let mut items = Builder::EMPTY;
        let mut depth = 0_u32;
        let stop = loop {
            let tok = self.lex.next_raw();
            match tok.kind {
                TokKind::End => break Stop::End,
                TokKind::Open => depth += 1,
                TokKind::Close if depth == 0 && stops.close => break Stop::Close,
                TokKind::Close => depth = depth.saturating_sub(1),
                TokKind::Char(character) => {
                    let item = self.character(character, tok, false);
                    items.push(self.syntax, item);
                }
                _ => {}
            }
        };
        (items.into_list(self.syntax), stop)
    }

    /// Makes the item of a character of math.
    fn character(&mut self, character: char, tok: Tok, numbers: bool) -> SynId {
        if character.is_ascii_digit() {
            if numbers {
                return self.number(tok);
            }
            return self.syntax.add(Syn::Number { text: tok.text });
        }
        // A styled letter of Unicode is a letter, also at the places
        // that Unicode leaves free, such as U+1D455 for an italic h.
        if character.is_alphabetic()
            || (!character.is_ascii() && tables::plain_letter(character).is_some())
        {
            return self.syntax.add(Syn::Letter { text: tok.text });
        }
        if character == '.' && numbers {
            // A decimal point before digits starts a number, as in `.5`.
            let next = self.lex.next_raw();
            let digit = matches!(next.kind, TokKind::Char(d) if d.is_ascii_digit());
            self.lex.back(next);
            if digit && adjacent(tok.text, next.text) {
                return self.number(tok);
            }
        }
        if is_relation_character(character) {
            // Relation characters in a row, such as `:=`, `=>` or `: =`,
            // are one relation, as TeX sets them: it ignores the spaces
            // between them and puts no space between relations.
            let mut text = tok.text;
            // Where the joined text starts in the scratch buffer, once
            // spaces part the characters.
            let mut copied: Option<usize> = None;
            loop {
                let next = self.lex.next_raw();
                let (second, spaced) = if next.kind == TokKind::Space {
                    let after = self.lex.next_raw();
                    if let TokKind::Char(second) = after.kind
                        && is_relation_character(second)
                    {
                        (second, true)
                    } else {
                        self.lex.back(after);
                        self.lex.back(next);
                        break;
                    }
                } else if let TokKind::Char(second) = next.kind
                    && is_relation_character(second)
                {
                    (second, !adjacent(text, next.text))
                } else {
                    self.lex.back(next);
                    break;
                };
                if !spaced && copied.is_none() {
                    text = text.extended_to(next.text.end());
                    continue;
                }
                let start = *copied.get_or_insert_with(|| {
                    let start = self.lex.scratch.len();
                    for index in 0..text.end() - text.start() {
                        let byte = self.lex.get(text).as_bytes().get(index).copied();
                        self.lex.scratch.extend(byte.map(char::from));
                    }
                    start
                });
                self.lex.scratch.push(second);
                text = TextRef::scratch(start, self.lex.scratch.len());
            }
            if text != tok.text {
                return self
                    .syntax
                    .add(if tables::is_operator_symbol(self.get(text)) {
                        Syn::Symbol { text }
                    } else {
                        Syn::Operator { text }
                    });
            }
        }
        let drawn = match character {
            // An en dash in math is the minus sign, as a hyphen is.
            '\u{2013}' => '\u{2212}',
            // TeX draws a grave accent in math as a left quotation mark.
            '`' => '\u{2018}',
            _ => return self.syntax.add(Syn::Symbol { text: tok.text }),
        };
        let text = self.scratch_char(drawn);
        self.syntax.add(Syn::Symbol { text })
    }

    /// Reads a number: digits, with the decimal points between them and
    /// the digit group separators `{,}`.
    fn number(&mut self, first: Tok) -> SynId {
        let mut text = first.text;
        let mut copied: Option<usize> = None;
        loop {
            let tok = self.lex.next_raw();
            match tok.kind {
                TokKind::Char(c) if c.is_ascii_digit() && adjacent(text, tok.text) => {
                    text = text.extended_to(tok.text.end());
                }
                TokKind::Char(c) if c.is_ascii_digit() && copied.is_some() => {
                    crate::tree::append_text(self.lex.scratch, self.lex.input, tok.text);
                    text = text.extended_to(self.lex.scratch.len());
                }
                TokKind::Char(c @ ('.' | ',')) => {
                    let next = self.lex.next_raw();
                    let digit = matches!(next.kind, TokKind::Char(d) if d.is_ascii_digit());
                    if digit
                        && c == '.'
                        && adjacent(text, tok.text)
                        && adjacent(tok.text, next.text)
                    {
                        text = text.extended_to(next.text.end());
                        continue;
                    }
                    self.lex.back(next);
                    self.lex.back(tok);
                    break;
                }
                TokKind::Open => {
                    // `{,}` between digits separates digit groups.
                    let comma = self.lex.next_raw();
                    let close = self.lex.next_raw();
                    let digit = self.lex.next_raw();
                    let group = comma.kind == TokKind::Char(',')
                        && close.kind == TokKind::Close
                        && matches!(digit.kind, TokKind::Char(d) if d.is_ascii_digit());
                    if group {
                        let start = *copied.get_or_insert_with(|| {
                            let start = self.lex.scratch.len();
                            crate::tree::append_text(self.lex.scratch, self.lex.input, text);
                            start
                        });
                        self.lex.scratch.push(',');
                        crate::tree::append_text(self.lex.scratch, self.lex.input, digit.text);
                        text = TextRef::scratch(start, self.lex.scratch.len());
                        continue;
                    }
                    self.lex.back(digit);
                    self.lex.back(close);
                    self.lex.back(comma);
                    self.lex.back(tok);
                    break;
                }
                _ => {
                    self.lex.back(tok);
                    break;
                }
            }
        }
        self.syntax.add(Syn::Number { text })
    }

    /// Attaches a subscript or superscript to the last item. A
    /// `\limits`, `\nolimits` or `\displaylimits` between the marker
    /// and its argument applies to the operator, as TeX reads it.
    fn script(&mut self, items: &mut Builder, marker: Tok) {
        let superscript = marker.kind == TokKind::Super;
        let base = self.script_base(items, superscript);
        let next = self.lex.next_nonspace();
        match commands::command(self.get(next.name())) {
            Some(Command::Limits(limits)) if next.kind == TokKind::Control => {
                let limits = match limits {
                    None => Limits::Default,
                    Some(true) => Limits::Stacked,
                    Some(false) => Limits::Beside,
                };
                self.syntax.set_kind(base, Syn::Script { limits });
            }
            _ => self.lex.back(next),
        }
        let argument = self.argument(marker);
        let index = if superscript { 2 } else { 1 };
        self.set_script(base, index, argument);
        items.push(self.syntax, base);
    }

    /// Takes the last item as the base of a script, or the script node it
    /// already is when the script's place is free; a new script on an
    /// empty base otherwise.
    fn script_base(&mut self, items: &mut Builder, superscript: bool) -> SynId {
        let last = items.last;
        if let Syn::Script { .. } = self.syntax.kind(last) {
            let index = if superscript { 2 } else { 1 };
            let place = self.syntax.child(last, index);
            let primes = superscript && self.is_primes(place);
            if self.syntax.is_empty_list(place) || primes {
                items.pop(self.syntax);
                return last;
            }
        }
        let base = if last == NONE || self.ends_scripts(last) {
            self.syntax.add(Syn::List)
        } else {
            items.pop(self.syntax)
        };
        let below = self.syntax.add(Syn::List);
        let above = self.syntax.add(Syn::List);
        self.syntax.node_of(
            Syn::Script {
                limits: Limits::Default,
            },
            &[base, below, above],
        )
    }

    /// Whether an item takes no scripts: one that a script cannot follow
    /// without an empty group, such as a space.
    fn ends_scripts(&self, id: SynId) -> bool {
        matches!(self.syntax.kind(id), Syn::Tag { .. })
    }

    /// Whether a script place holds primes only.
    fn is_primes(&self, id: SynId) -> bool {
        let mut any = false;
        for child in self.syntax.children(id) {
            match self.syntax.kind(child) {
                Syn::Symbol { text, .. } if is_prime_text(self.get(text)) => any = true,
                _ => return false,
            }
        }
        any
    }

    /// Puts `argument` at the place `index` of the script node `script`:
    /// a superscript joins the primes there.
    fn set_script(&mut self, script: SynId, index: usize, argument: SynId) {
        let place = self.syntax.child(script, index);
        if index == 2 && self.is_primes(place) {
            self.syntax.append_child(place, argument);
        } else {
            self.syntax.replace_child(script, index, argument);
        }
    }

    /// Adds a prime to the superscript of the last item.
    fn prime(&mut self, items: &mut Builder, tok: Tok) {
        if items.last == NONE {
            // A prime that follows nothing stands alone.
            let prime = self.syntax.add(Syn::Symbol { text: tok.text });
            items.push(self.syntax, prime);
            return;
        }
        let base = self.script_base(items, true);
        let place = self.syntax.child(base, 2);
        // The primes that follow join this one, so that a run of them is
        // added at once.
        let mut primes = Builder::EMPTY;
        let mut tok = tok;
        loop {
            let prime = self.syntax.add(Syn::Symbol { text: tok.text });
            primes.push(self.syntax, prime);
            tok = self.lex.next();
            if !matches!(tok.kind, TokKind::Char('\'' | '\u{2019}')) {
                self.lex.back(tok);
                break;
            }
        }
        self.syntax.append_child(place, primes.first);
        items.push(self.syntax, base);
    }

    /// Reads one argument: a group, or a single token with the arguments
    /// of a command it starts. A missing one is an empty list, recorded
    /// with the command it belongs to.
    fn argument(&mut self, owner: Tok) -> SynId {
        if self.depth >= MAX_DEPTH {
            let tok = self.lex.next_raw_nonspace();
            return match tok.kind {
                TokKind::Char(character) => self.character(character, tok, false),
                TokKind::Open => {
                    self.flat(Stops {
                        close: true,
                        ..Stops::default()
                    })
                    .0
                }
                _ => self.syntax.add(Syn::List),
            };
        }
        self.depth += 1;
        let argument = self.argument_item(owner);
        self.depth -= 1;
        argument
    }

    fn argument_item(&mut self, owner: Tok) -> SynId {
        let tok = self.lex.next_nonspace();
        match tok.kind {
            TokKind::Open => self.group(tok),
            TokKind::Char(character) => self.character(character, tok, false),
            TokKind::Control => {
                let mut items = Builder::EMPTY;
                let mut numerator = None;
                let stop = self.control(tok, &mut items, &mut numerator, Stops::ALL);
                if let Some(stop) = stop {
                    self.lex.back(stop_token(stop));
                }
                if items.first != NONE && items.first == items.last {
                    items.first
                } else {
                    items.into_list(self.syntax)
                }
            }
            TokKind::Tie => self.syntax.add(Syn::Space { width: 6 }),
            _ => {
                self.lex.back(tok);
                self.record(FallbackCode::ChildCount, owner.text);
                self.syntax.add(Syn::List)
            }
        }
    }

    /// Reads an optional argument in square brackets as a list, when one
    /// comes next.
    fn optional(&mut self) -> Option<SynId> {
        let tok = self.lex.next_nonspace();
        if tok.kind != TokKind::Char('[') {
            self.lex.back(tok);
            return None;
        }
        let (list, stop) = self.list(Stops {
            bracket: true,
            ..Stops::default()
        });
        if stop != Stop::Bracket {
            self.lex.back(stop_token(stop));
        }
        Some(list)
    }

    /// Handles a control sequence in a list: adds what it makes to
    /// `items`, or returns the stop it is.
    #[allow(clippy::too_many_lines, reason = "one arm per kind of control command")]
    fn control(
        &mut self,
        tok: Tok,
        items: &mut Builder,
        numerator: &mut Option<(SynId, Infix, TextRef)>,
        stops: Stops,
    ) -> Option<Stop> {
        let name = self.get(tok.name());
        if name == ")" && stops.paren {
            return Some(Stop::Paren(tok.text));
        }
        let Some(command) = commands::command(name) else {
            let item = self.symbol_or_unknown(tok);
            items.push(self.syntax, item);
            return None;
        };
        match command {
            Command::RowBreak => {
                if stops.cells {
                    // `\\[2pt]` asks for space between the rows.
                    if self.lex.read_raw_optional().is_none() {
                        self.lex.takes_char('*');
                    }
                    return Some(Stop::RowBreak(tok.text));
                }
                self.record(FallbackCode::UnbalancedGroup, tok.text);
            }
            Command::Right => {
                if stops.right {
                    return Some(Stop::Right(tok.text));
                }
                self.record(FallbackCode::UnbalancedGroup, tok.text);
                self.delimiter();
            }
            Command::End => {
                if stops.environment {
                    return Some(Stop::EndEnvironment(tok.text));
                }
                let name = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
                self.record(FallbackCode::UnbalancedGroup, name);
            }
            Command::Infix(infix) => {
                let thickness = if infix.thickness {
                    self.length_text()
                } else {
                    TextRef::EMPTY
                };
                let before = std::mem::replace(items, Builder::EMPTY).into_list(self.syntax);
                let before = match numerator.take() {
                    Some((earlier, infix, thickness)) => {
                        self.infix(earlier, before, infix, thickness)
                    }
                    None => before,
                };
                *numerator = Some((before, infix, thickness));
            }
            Command::FontSwitch(variant) => {
                let (content, stop) = self.list(stops);
                let node = self.syntax.node_of(Syn::Font { variant }, &[content]);
                items.push(self.syntax, node);
                return Some(stop);
            }
            Command::MathStyle(style) => {
                let (content, stop) = self.list(stops);
                // A switch with nothing after it in its group sets nothing.
                if self.syntax.is_empty_list(content) {
                    return Some(stop);
                }
                let node = self.syntax.node_of(
                    Syn::Style {
                        math_style: Some(style),
                        colour: TextRef::EMPTY,
                    },
                    &[content],
                );
                items.push(self.syntax, node);
                return Some(stop);
            }
            Command::Color => {
                let colour = self.colour();
                let (content, stop) = self.list(stops);
                if self.syntax.is_empty_list(content) {
                    return Some(stop);
                }
                let node = self.syntax.node_of(
                    Syn::Style {
                        math_style: None,
                        colour,
                    },
                    &[content],
                );
                items.push(self.syntax, node);
                return Some(stop);
            }
            Command::Limits(limits) => {
                let last = items.last;
                let script = if matches!(self.syntax.kind(last), Syn::Script { .. }) {
                    items.pop(self.syntax)
                } else if last == NONE {
                    return None;
                } else {
                    let base = items.pop(self.syntax);
                    let below = self.syntax.add(Syn::List);
                    let above = self.syntax.add(Syn::List);
                    self.syntax.node_of(
                        Syn::Script {
                            limits: Limits::Default,
                        },
                        &[base, below, above],
                    )
                };
                let limits = match limits {
                    None => Limits::Default,
                    Some(true) => Limits::Stacked,
                    Some(false) => Limits::Beside,
                };
                self.syntax.set_kind(script, Syn::Script { limits });
                items.push(self.syntax, script);
            }
            Command::Hline(solid) => {
                if items.first == NONE {
                    self.hline = Some(solid);
                }
            }
            Command::Define(kind) => self.define(kind, tok),
            Command::Amp if stops.cells => return Some(Stop::Align),
            Command::Amp => self.record(FallbackCode::UnbalancedGroup, tok.text),
            Command::Tag => {
                let starred = self.lex.takes_char('*');
                let content = self.text_argument(Variant::Normal, tok);
                let node = self.syntax.node_of(Syn::Tag { starred }, &[content]);
                items.push(self.syntax, node);
            }
            Command::Ignore(arguments) => {
                for _ in 0..arguments {
                    self.lex.read_raw_group();
                }
            }
            _ => {
                let item = self.command_item(tok, command);
                items.push(self.syntax, item);
            }
        }
        None
    }

    /// Makes the fraction of an infix command.
    fn infix(
        &mut self,
        numerator: SynId,
        denominator: SynId,
        infix: Infix,
        _thickness: TextRef,
    ) -> SynId {
        let fraction = self.syntax.node_of(
            Syn::Fraction { line: infix.line },
            &[numerator, denominator],
        );
        if infix.open == '\0' {
            return fraction;
        }
        let open = self.static_symbol(infix.open);
        let close = self.static_symbol(infix.close);
        let content = self.syntax.node_of(Syn::List, &[fraction]);
        self.syntax.node_of(Syn::Fence, &[open, content, close])
    }

    /// A symbol node of a character written to the scratch buffer.
    fn static_symbol(&mut self, character: char) -> SynId {
        let text = self.scratch_char(character);
        self.syntax.add(Syn::Symbol { text })
    }

    fn scratch_char(&mut self, character: char) -> TextRef {
        let start = self.lex.scratch.len();
        self.lex.scratch.push(character);
        TextRef::scratch(start, self.lex.scratch.len())
    }

    fn scratch_str(&mut self, text: &str) -> TextRef {
        let start = self.lex.scratch.len();
        self.lex.scratch.push_str(text);
        TextRef::scratch(start, self.lex.scratch.len())
    }

    /// The item of a control sequence that is not a command of the
    /// table: a symbol of the LaTeX column, a function name, or an
    /// unknown command kept as written.
    fn symbol_or_unknown(&mut self, tok: Tok) -> SynId {
        let name = self.get(tok.name());
        if name.chars().any(tables::is_left_out) {
            // A backslash before a control character is left out with it.
            return self.syntax.add(Syn::List);
        }
        if let Some(character) = tables::latex::reading(name) {
            // `\dots`, and not `\ldots` or `\dotsc`, chooses its dots.
            let (character, name) = if character == '\u{2026}' && name.len() == 4 {
                (self.dots(), self.get(tok.name()))
            } else {
                (character, name)
            };
            // A command that writes the character only as an operator,
            // such as `\perp` beside the identifier `\bot`, makes it one,
            // and so does a command that TeX sets as an operator, such
            // as `\dagger`, for a character outside the dictionary.
            let mut buffer = [0; 4];
            let operator = tables::latex::identifier_symbol(character)
                .is_some_and(|identifier| identifier.get(1..) != Some(name))
                || (!tables::is_letter_like_character(character)
                    && tables::latex::command_class(character, name)
                        .spaces()
                        .is_some()
                    && !tables::is_operator_symbol(character.encode_utf8(&mut buffer)));
            let text = self.scratch_char(character);
            if operator {
                return self.syntax.add(Syn::Operator { text });
            }
            return self.syntax.add(Syn::Symbol { text });
        }
        if tables::is_function_name(name) {
            return self.syntax.add(Syn::Function { text: tok.name() });
        }
        self.unknown(tok)
    }

    /// The character of `\dots`: U+22EF before a binary operator, a
    /// relation or an integral, where amsmath sets it as `\cdots`, and
    /// U+2026 elsewhere. The next token decides, which is read and put
    /// back.
    #[cold]
    fn dots(&mut self) -> char {
        let next = self.lex.next_raw_nonspace();
        let centred = match next.kind {
            TokKind::Char(character) => tables::latex::centres_dots(character),
            TokKind::Control => {
                let name = self.get(next.name());
                name == "not"
                    || tables::latex::reading(name).is_some_and(tables::latex::centres_dots)
            }
            _ => false,
        };
        self.lex.back(next);
        if centred { '\u{22ef}' } else { '\u{2026}' }
    }

    /// Keeps an unknown command as written, with the groups that follow
    /// it as its arguments, and records it.
    fn unknown(&mut self, tok: Tok) -> SynId {
        self.record(FallbackCode::UnknownCommand, tok.text);
        let mut arguments = Builder::EMPTY;
        let mut square = 0_u16;
        let mut count = 0;
        loop {
            let next = self.lex.next_raw();
            let argument = match next.kind {
                TokKind::Open if count < 16 => self.verbatim_argument(next),
                TokKind::Char('[') if count == 0 && adjacent(tok.text, next.text) => {
                    self.lex.back(next);
                    let Some(list) = self.optional() else { break };
                    square |= 1;
                    list
                }
                _ => {
                    self.lex.back(next);
                    break;
                }
            };
            arguments.push(self.syntax, argument);
            count += 1;
        }
        let node = self.syntax.add(Syn::Verbatim {
            head: tok.text,
            environment: false,
            square_brackets: square,
        });
        self.syntax.set_first(node, arguments.first);
        node
    }

    /// Reads a braced argument of a command kept as written: a list, or
    /// rows of cells when it holds `&` or `\\`, as the argument of
    /// `\xymatrix` does.
    fn verbatim_argument(&mut self, open: Tok) -> SynId {
        let stops = Stops {
            close: true,
            cells: true,
            ..Stops::default()
        };
        let (first, stop) = self.list(stops);
        match stop {
            Stop::Align | Stop::RowBreak(_) => self.rows(
                first,
                stop,
                TableKind::Matrix,
                TextRef::EMPTY,
                stops,
                TextRef::EMPTY,
            ),
            Stop::Close => first,
            stop => {
                self.record(FallbackCode::UnbalancedGroup, open.text);
                self.lex.back(stop_token(stop));
                first
            }
        }
    }

    /// Makes the item of a command of the table that is not handled in
    /// the list.
    #[allow(clippy::too_many_lines, reason = "one arm per kind of command")]
    fn command_item(&mut self, tok: Tok, command: Command) -> SynId {
        match command {
            Command::Symbol(character) => {
                let text = if self.get(tok.text).chars().nth(1) == Some(character) {
                    tok.text.slice(1, tok.text.end() - tok.text.start())
                } else {
                    self.scratch_char(character)
                };
                self.syntax.add(Syn::Symbol { text })
            }
            Command::Wide(character, width) => {
                let before = self.syntax.add(Syn::Space { width });
                let symbol = self.static_symbol(character);
                let after = self.syntax.add(Syn::Space { width });
                self.syntax.node_of(Syn::List, &[before, symbol, after])
            }
            Command::Frac(style) => {
                let numerator = self.argument(tok);
                let denominator = self.argument(tok);
                let fraction = self.syntax.node_of(
                    Syn::Fraction {
                        line: FractionLine::Normal,
                    },
                    &[numerator, denominator],
                );
                self.styled(style, fraction)
            }
            Command::Cfrac => {
                self.lex.read_raw_optional();
                let numerator = self.argument(tok);
                let denominator = self.argument(tok);
                let fraction = self.syntax.node_of(
                    Syn::Fraction {
                        line: FractionLine::Normal,
                    },
                    &[numerator, denominator],
                );
                self.styled(Some(MathStyle::Display), fraction)
            }
            Command::Binom(style) => {
                let numerator = self.argument(tok);
                let denominator = self.argument(tok);
                let fraction = self.syntax.node_of(
                    Syn::Fraction {
                        line: FractionLine::None,
                    },
                    &[numerator, denominator],
                );
                let open = self.static_symbol('(');
                let close = self.static_symbol(')');
                let content = self.syntax.node_of(Syn::List, &[fraction]);
                let fence = self.syntax.node_of(Syn::Fence, &[open, content, close]);
                self.styled(style, fence)
            }
            Command::Genfrac => self.genfrac(tok),
            Command::Sqrt => {
                let index = self.optional();
                let radicand = self.argument(tok);
                let index = index.unwrap_or_else(|| self.syntax.add(Syn::List));
                self.syntax.node_of(Syn::Root, &[radicand, index])
            }
            Command::Root => {
                // `\root n \of x`.
                let mut index = Builder::EMPTY;
                loop {
                    let next = self.lex.next_nonspace();
                    if next.kind == TokKind::End || next.is_control("of", self.lex.texts()) {
                        break;
                    }
                    self.lex.back(next);
                    let item = self.argument(tok);
                    index.push(self.syntax, item);
                }
                let index = index.into_list(self.syntax);
                let radicand = self.argument(tok);
                self.syntax.node_of(Syn::Root, &[radicand, index])
            }
            Command::Accent(mark, stretchy) => {
                let base = self.argument(tok);
                let accent = self.static_symbol(mark);
                let below = self.syntax.add(Syn::List);
                self.syntax.node_of(
                    Syn::UnderOver {
                        accent_below: false,
                        accent_above: true,
                        stretchy: Some(stretchy),
                    },
                    &[base, below, accent],
                )
            }
            Command::AccentBelow(mark) => {
                let base = self.argument(tok);
                let accent = self.static_symbol(mark);
                let above = self.syntax.add(Syn::List);
                self.syntax.node_of(
                    Syn::UnderOver {
                        accent_below: true,
                        accent_above: false,
                        stretchy: None,
                    },
                    &[base, accent, above],
                )
            }
            Command::Brace(mark, below) => {
                let base = self.argument(tok);
                let brace = self.static_symbol(mark);
                let empty = self.syntax.add(Syn::List);
                let (under, over) = if below {
                    (brace, empty)
                } else {
                    (empty, brace)
                };
                self.syntax.node_of(
                    Syn::UnderOver {
                        accent_below: false,
                        accent_above: false,
                        stretchy: None,
                    },
                    &[base, under, over],
                )
            }
            Command::Overset | Command::Stackrel => {
                let above = self.argument(tok);
                let base = self.argument(tok);
                let below = self.syntax.add(Syn::List);
                self.syntax.node_of(
                    Syn::UnderOver {
                        accent_below: false,
                        accent_above: false,
                        stretchy: None,
                    },
                    &[base, below, above],
                )
            }
            Command::Underset => {
                let below = self.argument(tok);
                let base = self.argument(tok);
                let above = self.syntax.add(Syn::List);
                self.syntax.node_of(
                    Syn::UnderOver {
                        accent_below: false,
                        accent_above: false,
                        stretchy: None,
                    },
                    &[base, below, above],
                )
            }
            Command::Arrow(character) => {
                let below = self
                    .optional()
                    .unwrap_or_else(|| self.syntax.add(Syn::List));
                let above = self.argument(tok);
                let text = self.scratch_char(character);
                let base = self.syntax.add(Syn::Stretchy { text });
                self.syntax.node_of(
                    Syn::UnderOver {
                        accent_below: false,
                        accent_above: false,
                        stretchy: None,
                    },
                    &[base, below, above],
                )
            }
            Command::Font(variant) => {
                let content = self.argument(tok);
                self.syntax.node_of(Syn::Font { variant }, &[content])
            }
            Command::BoldSymbol => {
                let content = self.argument(tok);
                self.syntax.node_of(
                    Syn::Font {
                        variant: Variant::BoldItalic,
                    },
                    &[content],
                )
            }
            Command::Operatorname => {
                let limits = self.lex.takes_char('*');
                let text = self.operator_name(tok);
                let function = self.syntax.add(Syn::Function { text });
                if limits {
                    let below = self.syntax.add(Syn::List);
                    let above = self.syntax.add(Syn::List);
                    return self.syntax.node_of(
                        Syn::Script {
                            limits: Limits::Default,
                        },
                        &[function, below, above],
                    );
                }
                function
            }
            Command::Text(variant) => self.text_argument(variant, tok),
            Command::Space(width) => self.syntax.add(Syn::Space { width }),
            Command::Hspace => {
                self.lex.takes_char('*');
                let length = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
                let width = length_width(self.get(length), false);
                self.syntax.add(Syn::Space { width })
            }
            Command::Kern => {
                let mu = matches!(self.get(tok.name()), "mkern" | "mskip");
                let length = self.length_text();
                let width = length_width(self.get(length), mu);
                self.syntax.add(Syn::Space { width })
            }
            Command::Left => self.fence(tok),
            Command::Middle => {
                let delimiter = self.delimiter();
                delimiter.unwrap_or_else(|| self.syntax.add(Syn::List))
            }
            Command::Big(size, placement) => match self.delimiter() {
                Some(delimiter) => {
                    if let Syn::Symbol { text } = self.syntax.kind(delimiter) {
                        self.syntax.set_kind(
                            delimiter,
                            Syn::Sized {
                                text,
                                size,
                                side: placement,
                            },
                        );
                    }
                    delimiter
                }
                None => self.syntax.add(Syn::List),
            },
            Command::TextColor => {
                let colour = self.colour();
                let content = self.argument(tok);
                self.syntax.node_of(
                    Syn::Style {
                        math_style: None,
                        colour,
                    },
                    &[content],
                )
            }
            Command::Phantom(shown, width, height, depth) => {
                let content = if self.get(tok.name()).ends_with("strut") {
                    self.static_symbol('(')
                } else {
                    self.argument(tok)
                };
                self.syntax.node_of(
                    Syn::Phantom {
                        shown,
                        width,
                        height,
                        depth,
                    },
                    &[content],
                )
            }
            Command::Smash => {
                // `[t]` takes away only the height, `[b]` only the depth.
                let (height, depth) = self.lex.read_raw_optional().map_or((false, false), |side| {
                    match self.get(side).trim() {
                        "t" => (false, true),
                        "b" => (true, false),
                        _ => (false, false),
                    }
                });
                let content = self.argument(tok);
                self.syntax.node_of(
                    Syn::Phantom {
                        shown: true,
                        width: true,
                        height,
                        depth,
                    },
                    &[content],
                )
            }
            Command::Enclose(notations) => {
                let content = self.argument(tok);
                self.syntax
                    .node_of(Syn::Enclosure { notations }, &[content])
            }
            Command::EncloseText(notations) => {
                let content = self.text_argument(Variant::Normal, tok);
                self.syntax
                    .node_of(Syn::Enclosure { notations }, &[content])
            }
            Command::Not => self.negation(tok),
            Command::Transparent => self.argument(tok),
            Command::Kept => {
                let mut head = tok.text;
                if let Some(argument) = self.lex.read_raw_group()
                    && argument.is_scratch() == head.is_scratch()
                    && argument.end() >= head.end()
                {
                    let end = argument.end();
                    let after = if head.is_scratch() {
                        TextRef::scratch(end, end + 1)
                    } else {
                        TextRef::input(end, end + 1)
                    };
                    let closed = self.get(after) == "}";
                    head = head.extended_to(end + usize::from(closed));
                }
                self.syntax.add(Syn::Verbatim {
                    head,
                    environment: false,
                    square_brackets: 0,
                })
            }
            Command::Begin => self.environment(),
            Command::Mod(kind) => self.modulo(kind, tok),
            Command::MathChoice => {
                let branches = [
                    self.argument(tok),
                    self.argument(tok),
                    self.argument(tok),
                    self.argument(tok),
                ];
                self.syntax.node_of(Syn::Choice, &branches)
            }
            Command::Char => self.char_command(tok),
            Command::Spaced(character, before, after) => {
                let text = self.scratch_char(character);
                self.syntax.add(Syn::Spaced {
                    text,
                    before,
                    after,
                })
            }
            Command::PlainTable(kind, open, close) => self.plain_table(kind, open, close, tok),
            Command::Class(before, after) => {
                let content = self.argument(tok);
                self.class(content, before, after)
            }
            // The commands handled in the list do not reach here.
            _ => self.syntax.add(Syn::List),
        }
    }

    /// Whether a combining mark joins item `last`: a letter or a symbol
    /// whose text ends where the mark starts.
    fn joins_mark(&self, last: SynId, mark: Tok) -> bool {
        match self.syntax.kind(last) {
            Syn::Letter { text } | Syn::Symbol { text, .. } => adjacent(text, mark.text),
            _ => false,
        }
    }

    /// Makes an operator alone in a group among the items of a list an
    /// ordinary symbol, as `{+}` and `{,}` do.
    fn ordinary(&mut self, list: SynId) {
        let only = self.syntax.first(list);
        if only != NONE
            && self.syntax.next(only) == NONE
            && let Syn::Symbol { text } = self.syntax.kind(only)
            && self.get(text).chars().count() == 1
            && tables::operator(self.get(text), crate::tree::Form::Infix)
                .is_some_and(|entry| entry.space_before > 0 || entry.space_after > 0)
        {
            self.syntax.set_kind(
                only,
                Syn::Spaced {
                    text,
                    before: 0,
                    after: 0,
                },
            );
        }
    }

    /// Reads a table of plain TeX, the argument of `\matrix` and its kin:
    /// cells separated by `&`, rows by `\cr` or `\\`.
    fn plain_table(&mut self, kind: TableKind, open: char, close: char, tok: Tok) -> SynId {
        let brace = self.lex.next_nonspace();
        if brace.kind != TokKind::Open {
            self.lex.back(brace);
            return self.unknown(tok);
        }
        let stops = Stops {
            close: true,
            cells: true,
            ..Stops::default()
        };
        let (first, stop) = self.list(stops);
        let table = self.rows(first, stop, kind, TextRef::EMPTY, stops, TextRef::EMPTY);
        if open == '\0' {
            return table;
        }
        let open = self.static_symbol(open);
        let close = if close == '\0' {
            self.syntax.add(Syn::List)
        } else {
            self.static_symbol(close)
        };
        let content = self.syntax.node_of(Syn::List, &[table]);
        self.syntax.node_of(Syn::Fence, &[open, content, close])
    }

    /// Wraps `node` in the math style, when one is given.
    fn styled(&mut self, style: Option<MathStyle>, node: SynId) -> SynId {
        match style {
            Some(style) => self.syntax.node_of(
                Syn::Style {
                    math_style: Some(style),
                    colour: TextRef::EMPTY,
                },
                &[node],
            ),
            None => node,
        }
    }

    /// `\genfrac{left}{right}{thickness}{style}{numerator}{denominator}`.
    fn genfrac(&mut self, tok: Tok) -> SynId {
        let left = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
        let right = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
        let thickness = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
        let style = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
        let numerator = self.argument(tok);
        let denominator = self.argument(tok);
        let thickness = self.get(thickness).trim();
        let line = if !thickness.is_empty()
            && length_width(thickness, false) == 0
            && thickness
                .trim_start_matches(['0', '.', ' '])
                .chars()
                .next()
                .is_none_or(|c| c.is_ascii_alphabetic())
        {
            FractionLine::None
        } else {
            FractionLine::Normal
        };
        let fraction = self
            .syntax
            .node_of(Syn::Fraction { line }, &[numerator, denominator]);
        let style = match self.get(style).trim() {
            "0" => Some(MathStyle::Display),
            "1" => Some(MathStyle::Text),
            "2" => Some(MathStyle::Script),
            "3" => Some(MathStyle::ScriptScript),
            _ => None,
        };
        let (left, right) = (
            delimiter_character(self.get(left).trim()),
            delimiter_character(self.get(right).trim()),
        );
        let node = if left.is_none() && right.is_none() {
            fraction
        } else {
            let open = self.delimiter_of(left);
            let close = self.delimiter_of(right);
            let content = self.syntax.node_of(Syn::List, &[fraction]);
            self.syntax.node_of(Syn::Fence, &[open, content, close])
        };
        self.styled(style, node)
    }

    /// The delimiter node of a character, or an empty list for none.
    fn delimiter_of(&mut self, character: Option<char>) -> SynId {
        match character {
            Some(character) => self.static_symbol(character),
            None => self.syntax.add(Syn::List),
        }
    }

    /// Reads the delimiter after `\left`, `\right`, `\middle` or `\big`:
    /// a symbol, or none for `.`. As a delimiter, `<` and `>` are angle
    /// brackets.
    fn delimiter(&mut self) -> Option<SynId> {
        let tok = self.lex.next_nonspace();
        match tok.kind {
            TokKind::Char('.') => None,
            TokKind::Char('<') => Some(self.static_symbol('\u{27e8}')),
            TokKind::Char('>') => Some(self.static_symbol('\u{27e9}')),
            TokKind::Char(_) => Some(self.syntax.add(Syn::Symbol { text: tok.text })),
            TokKind::Control => {
                let name = self.get(tok.name());
                if let Some(Command::Symbol(_)) = commands::command(name) {
                    return Some(self.command_item(tok, commands::command(name)?));
                }
                if tables::latex::reading(name).is_some() {
                    return Some(self.symbol_or_unknown(tok));
                }
                self.lex.back(tok);
                None
            }
            _ => {
                self.lex.back(tok);
                None
            }
        }
    }

    /// Reads `\left … \right` after `\left`.
    fn fence(&mut self, tok: Tok) -> SynId {
        let open = self
            .delimiter()
            .unwrap_or_else(|| self.syntax.add(Syn::List));
        let (content, stop) = self.list(Stops {
            right: true,
            ..Stops::default()
        });
        let close = if let Stop::Right(_) = stop {
            self.delimiter()
                .unwrap_or_else(|| self.syntax.add(Syn::List))
        } else {
            self.record(FallbackCode::UnbalancedGroup, tok.text);
            self.lex.back(stop_token(stop));
            self.syntax.add(Syn::List)
        };
        self.syntax.node_of(Syn::Fence, &[open, content, close])
    }

    /// Reads the colour of `\color` or `\textcolor`: a name in braces, or
    /// a model in square brackets and a value. The text kept is the name,
    /// or the model in its brackets and the value in its braces.
    fn colour(&mut self) -> TextRef {
        let model = self.lex.read_raw_optional();
        let value = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
        let Some(model) = model else {
            return value;
        };
        // A colour in the models `rgb`, `RGB`, `HTML` and `gray` is the
        // hexadecimal colour `#RRGGBB`, which both renderers take.
        let start = self.lex.scratch.len();
        let channels = colour_channels(self.get(model).trim(), self.get(value));
        if let Some(channels) = channels {
            self.lex.scratch.push('#');
            for channel in channels {
                for digit in [channel >> 4, channel & 0xF] {
                    self.lex.scratch.push(
                        char::from_digit(u32::from(digit), 16)
                            .map_or('0', |c| c.to_ascii_uppercase()),
                    );
                }
            }
        } else {
            self.lex.scratch.push('[');
            crate::tree::append_text(self.lex.scratch, self.lex.input, model);
            self.lex.scratch.push_str("]{");
            crate::tree::append_text(self.lex.scratch, self.lex.input, value);
            self.lex.scratch.push('}');
        }
        TextRef::scratch(start, self.lex.scratch.len())
    }

    /// Reads a length after `\kern`, `\hskip` and the like, up to its unit.
    fn length_text(&mut self) -> TextRef {
        let mut first: Option<TextRef> = None;
        let mut last = TextRef::EMPTY;
        let mut letters = 0;
        loop {
            let tok = self.lex.next_raw();
            match tok.kind {
                TokKind::Char(c)
                    if c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+') && letters == 0 => {
                }
                TokKind::Char(c) if c.is_ascii_alphabetic() && letters < 2 => letters += 1,
                TokKind::Space if first.is_none() => continue,
                _ => {
                    self.lex.back(tok);
                    break;
                }
            }
            if first.is_some_and(|first| {
                !adjacent(last, tok.text) || first.is_scratch() != tok.text.is_scratch()
            }) {
                self.lex.back(tok);
                break;
            }
            first.get_or_insert(tok.text);
            last = tok.text;
            if letters == 2 {
                break;
            }
        }
        match first {
            Some(first) => first.extended_to(last.end()),
            None => TextRef::EMPTY,
        }
    }

    /// Reads `\not` and what it strikes: a relation with the combining
    /// long solidus, or the composed character when Unicode has one.
    fn negation(&mut self, tok: Tok) -> SynId {
        let next = self.argument(tok);
        let Syn::Symbol { text, .. } = self.syntax.kind(next) else {
            let slash = self.static_symbol('\u{338}');
            return self.syntax.node_of(Syn::List, &[slash, next]);
        };
        let mut characters = self.get(text).chars();
        let base = characters.next();
        let single = characters.next().is_none();
        let text = match base.filter(|_| single) {
            Some(base) => {
                if let Some(composed) = tables::negate(base) {
                    self.scratch_char(composed)
                } else {
                    let start = self.lex.scratch.len();
                    self.lex.scratch.push(base);
                    self.lex.scratch.push('\u{338}');
                    TextRef::scratch(start, self.lex.scratch.len())
                }
            }
            None => text,
        };
        self.syntax.add(Syn::Symbol { text })
    }

    /// Reads the name of `\operatorname` as text: its letters, with the
    /// spacing commands in it as space characters.
    fn operator_name(&mut self, tok: Tok) -> TextRef {
        let open = self.lex.next_nonspace();
        if open.kind != TokKind::Open {
            self.lex.back(open);
            let argument = self.argument(tok);
            return match self.syntax.kind(argument) {
                Syn::Letter { text } | Syn::Symbol { text, .. } | Syn::Number { text } => text,
                _ => TextRef::EMPTY,
            };
        }
        let start = self.lex.scratch.len();
        let mut depth = 0_u32;
        loop {
            let next = self.lex.next();
            match next.kind {
                TokKind::End => break,
                TokKind::Open => depth += 1,
                TokKind::Close if depth == 0 => break,
                TokKind::Close => depth -= 1,
                TokKind::Char(character) => self.lex.scratch.push(character),
                TokKind::Control => {
                    let name = self.get(next.name());
                    let space = match commands::command(name) {
                        Some(Command::Space(3)) => Some('\u{2009}'),
                        Some(Command::Space(4)) => Some('\u{205f}'),
                        Some(Command::Space(5)) => Some('\u{2008}'),
                        Some(Command::Space(_)) => Some(' '),
                        Some(Command::Symbol(character)) => Some(character),
                        _ => tables::latex::reading(name),
                    };
                    if let Some(space) = space {
                        self.lex.scratch.push(space);
                    }
                }
                TokKind::Space | TokKind::Tie
                    if !self.lex.scratch.ends_with(' ') && self.lex.scratch.len() > start =>
                {
                    self.lex.scratch.push(' ');
                }
                _ => {}
            }
        }
        let end = self.lex.scratch.trim_end().len().max(start);
        TextRef::scratch(start, end)
    }

    /// Wraps a node in the space that `\mathrel` and its kin give it. A
    /// single character becomes an operator with that space; anything
    /// else stays as it is.
    fn class(&mut self, content: SynId, before: u8, after: u8) -> SynId {
        let only = match self.syntax.kind(content) {
            Syn::List => {
                let first = self.syntax.first(content);
                (first != NONE && self.syntax.next(first) == NONE).then_some(first)
            }
            _ => Some(content),
        };
        if let Some(only) = only {
            match self.syntax.kind(only) {
                Syn::Symbol { text, .. } | Syn::Letter { text } | Syn::Number { text }
                    if self.get(text).chars().count() == 1 =>
                {
                    return self.syntax.add(Syn::Spaced {
                        text,
                        before,
                        after,
                    });
                }
                Syn::Function { text } if before == 3 => {
                    return self.syntax.add(Syn::Function { text });
                }
                _ => {}
            }
        }
        content
    }

    /// Reads `\bmod`, `\pmod`, `\mod` and `\pod`. The space before the
    /// others is 18 mu in a display formula, and in an inline one 12 mu
    /// before `\mod` and 8 mu before `\pmod` and `\pod`, as amsmath
    /// sets it.
    fn modulo(&mut self, kind: ModKind, tok: Tok) -> SynId {
        let name = self.scratch_str("mod");
        if kind == ModKind::Binary {
            // A binary operator with the 5 mu that `\bmod` sets on each
            // side.
            return self.syntax.add(Syn::Spaced {
                text: name,
                before: 5,
                after: 5,
            });
        }
        let function = self.syntax.add(Syn::Function { text: name });
        let argument = self.argument(tok);
        let width = match (self.display, kind) {
            (true, _) => 18,
            (false, ModKind::Plain) => 12,
            (false, _) => 8,
        };
        let quad = self.syntax.add(Syn::Space { width });
        let space = self.syntax.add(Syn::Space { width: 6 });
        let content = match kind {
            ModKind::Plain => {
                return self
                    .syntax
                    .node_of(Syn::List, &[quad, function, space, argument]);
            }
            ModKind::Pod => self.syntax.node_of(Syn::List, &[argument]),
            _ => self.syntax.node_of(Syn::List, &[function, space, argument]),
        };
        let open = self.static_symbol('(');
        let close = self.static_symbol(')');
        let fence = self.syntax.node_of(Syn::Fence, &[open, content, close]);
        self.syntax.node_of(Syn::List, &[quad, fence])
    }

    /// Reads `\char` and its number: decimal, `"` hexadecimal, `'` octal
    /// or `` ` `` and a character.
    fn char_command(&mut self, tok: Tok) -> SynId {
        let first = self.lex.next_raw_nonspace();
        let (radix, mut value, mut digits) = match first.kind {
            TokKind::Char('"') => (16, 0_u32, 0),
            TokKind::Char('\'') => (8, 0, 0),
            TokKind::Char('`') => {
                let next = self.lex.next_raw();
                let character = match next.kind {
                    TokKind::Char(c) => Some(c),
                    TokKind::Control => self.get(next.name()).chars().next(),
                    _ => None,
                };
                return match character {
                    Some(c) => self.static_symbol(c),
                    None => self.unknown(tok),
                };
            }
            TokKind::Char(c) if c.is_ascii_digit() => (10, c.to_digit(10).unwrap_or(0), 1),
            _ => {
                self.lex.back(first);
                return self.unknown(tok);
            }
        };
        loop {
            let next = self.lex.next_raw();
            match next.kind {
                TokKind::Char(c) if c.is_digit(radix) && value < 0x11_0000 => {
                    value = value * radix + c.to_digit(radix).unwrap_or(0);
                    digits += 1;
                }
                _ => {
                    self.lex.back(next);
                    break;
                }
            }
        }
        match char::from_u32(value).filter(|_| digits > 0) {
            Some(character) if character.is_alphabetic() => {
                let text = self.scratch_char(character);
                self.syntax.add(Syn::Letter { text })
            }
            Some(character) if !character.is_control() => self.static_symbol(character),
            _ => self.syntax.add(Syn::List),
        }
    }

    /// Reads a definition and adds it to the formula's macros.
    fn define(&mut self, kind: DefinitionCommand, tok: Tok) {
        let star = self.lex.takes_char('*');
        if let Err(name) = macros::define(&mut self.lex, kind, star) {
            let detail = if name == TextRef::EMPTY {
                tok.text
            } else {
                name
            };
            self.record(FallbackCode::UnbalancedGroup, detail);
        }
    }

    /// Reads an environment after `\begin`.
    fn environment(&mut self) -> SynId {
        let name_text = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
        let (single, table, delimiters, count) = {
            let name = self.get(name_text).trim();
            (
                matches!(name, "equation" | "equation*" | "displaymath" | "math"),
                commands::environment(name),
                commands::matrix_delimiters(name),
                matches!(name, "alignat" | "alignat*" | "alignedat"),
            )
        };
        let stops = Stops {
            environment: true,
            cells: true,
            ..Stops::default()
        };

        if single {
            let (content, stop) = self.list(stops);
            if matches!(stop, Stop::Align | Stop::RowBreak(_)) {
                self.rows(
                    content,
                    stop,
                    TableKind::Gathered,
                    TextRef::EMPTY,
                    stops,
                    name_text,
                )
            } else {
                self.end_environment(stop, name_text);
                content
            }
        } else if let Some(kind) = table {
            let columns = match kind {
                TableKind::Array => {
                    self.lex.read_raw_optional();
                    self.lex.read_raw_group().unwrap_or(TextRef::EMPTY)
                }
                _ => TextRef::EMPTY,
            };
            if count {
                self.lex.read_raw_group();
            }
            let (first, stop) = self.list(stops);
            let table = self.rows(first, stop, kind, columns, stops, name_text);
            match delimiters {
                Some((open, close)) => {
                    let open = self.static_symbol(open);
                    let close = self.static_symbol(close);
                    let content = self.syntax.node_of(Syn::List, &[table]);
                    self.syntax.node_of(Syn::Fence, &[open, content, close])
                }
                None if kind == TableKind::Cases => {
                    let open = self.static_symbol('{');
                    let close = self.syntax.add(Syn::List);
                    let content = self.syntax.node_of(Syn::List, &[table]);
                    self.syntax.node_of(Syn::Fence, &[open, content, close])
                }
                None => table,
            }
        } else {
            self.record(FallbackCode::UnknownEnvironment, name_text);
            // The column count of `alignat` and `alignedat` is an
            // argument, kept in its braces.
            let mut parts = Builder::EMPTY;
            if count {
                let next = self.lex.next_raw_nonspace();
                if next.kind == TokKind::Open {
                    let argument = self.verbatim_argument(next);
                    parts.push(self.syntax, argument);
                } else {
                    self.lex.back(next);
                }
            }
            let (first, stop) = self.list(stops);
            let table = self.rows(
                first,
                stop,
                TableKind::Matrix,
                TextRef::EMPTY,
                stops,
                name_text,
            );
            parts.push(self.syntax, table);
            let node = self.syntax.add(Syn::Verbatim {
                head: name_text,
                environment: true,
                square_brackets: 0,
            });
            self.syntax.set_first(node, parts.first);
            node
        }
    }

    /// Checks that `stop` ends the environment `name`, and records it
    /// when it does not.
    fn end_environment(&mut self, stop: Stop, name: TextRef) {
        match stop {
            Stop::EndEnvironment(_) => {
                let found = self.lex.read_raw_group().unwrap_or(TextRef::EMPTY);
                if self.get(found).trim() != self.get(name).trim() {
                    self.record(FallbackCode::UnbalancedGroup, found);
                }
            }
            _ => self.record(FallbackCode::UnbalancedGroup, name),
        }
    }

    /// Reads the rows of a table whose first cell `first` ended with
    /// `stop`, up to the end of the environment `name`, or of the formula
    /// when `name` is empty.
    fn rows(
        &mut self,
        first: SynId,
        stop: Stop,
        kind: TableKind,
        columns: TextRef,
        stops: Stops,
        name: TextRef,
    ) -> SynId {
        let mut rows = Builder::EMPTY;
        let mut cells = Builder::EMPTY;
        let mut cell = first;
        let mut stop = stop;
        // A line before the first row is a frame, which is not written.
        self.hline = None;
        loop {
            cells.push(self.syntax, cell);
            if stop != Stop::Align {
                let row = self.syntax.add(Syn::TableRow {
                    labelled: false,
                    line_after: 0,
                });
                self.syntax.set_first(row, cells.first);
                rows.push(self.syntax, row);
                cells = Builder::EMPTY;
                if !matches!(stop, Stop::RowBreak(_)) {
                    break;
                }
            }
            let (next, next_stop) = self.list(stops);
            // A line asked for at the start of a row follows the row
            // before it.
            if let Some(solid) = self.hline.take()
                && cells.first == NONE
                && rows.last != NONE
            {
                self.syntax.set_kind(
                    rows.last,
                    Syn::TableRow {
                        labelled: false,
                        line_after: if solid { 1 } else { 2 },
                    },
                );
            }
            cell = next;
            stop = next_stop;
        }
        if stops.environment {
            self.end_environment(stop, name);
        }
        let table = self.syntax.add(Syn::Table { kind, columns });
        self.syntax.set_first(table, rows.first);
        table
    }

    /// Reads the argument of a text command as text.
    fn text_argument(&mut self, variant: Variant, owner: Tok) -> SynId {
        let open = self.lex.next_nonspace();
        let mut pieces = Builder::EMPTY;
        if open.kind == TokKind::Open {
            self.text_pieces(&mut pieces, variant, true);
        } else {
            self.lex.back(open);
            let tok = self.lex.next_nonspace();
            if let TokKind::Char(_) = tok.kind {
                let run = self.syntax.add(Syn::TextRun { text: tok.text });
                pieces.push(self.syntax, run);
            } else {
                self.lex.back(tok);
                self.record(FallbackCode::ChildCount, owner.text);
            }
        }
        let node = self.syntax.add(Syn::Text { variant });
        self.syntax.set_first(node, pieces.first);
        node
    }

    /// Reads text up to the brace that closes its group, or to the end
    /// when `braced` is false.
    fn text_pieces(&mut self, pieces: &mut Builder, variant: Variant, braced: bool) {
        if self.depth >= MAX_DEPTH {
            let (deep, _) = self.flat(Stops {
                close: braced,
                ..Stops::default()
            });
            pieces.push(self.syntax, deep);
            return;
        }
        self.depth += 1;
        let mut run: Option<TextRef> = None;
        loop {
            let tok = self.lex.next();
            match tok.kind {
                TokKind::End => {
                    if braced {
                        self.record(FallbackCode::UnbalancedGroup, TextRef::EMPTY);
                    }
                    break;
                }
                TokKind::Close if braced => break,
                TokKind::Close => {
                    // A switch in text ends with the group around it.
                    self.lex.back(tok);
                    break;
                }
                TokKind::Open => {
                    self.flush(pieces, &mut run);
                    self.text_pieces(pieces, variant, true);
                }
                TokKind::Char(_) | TokKind::Space => self.extend_run(&mut run, tok.text),
                TokKind::Tie => {
                    let text = self.scratch_char(' ');
                    self.extend_run(&mut run, text);
                }
                TokKind::Shift => {
                    self.flush(pieces, &mut run);
                    let (math, stop) = self.list(Stops {
                        shift: true,
                        close: braced,
                        ..Stops::default()
                    });
                    if stop != Stop::Shift {
                        self.lex.back(stop_token(stop));
                    }
                    pieces.push(self.syntax, math);
                }
                TokKind::Control => {
                    if let Some(text) = self.text_control(tok, pieces, &mut run, variant) {
                        self.extend_run(&mut run, text);
                    }
                }
                TokKind::Super | TokKind::Sub | TokKind::Align => {
                    self.extend_run(&mut run, tok.text);
                }
            }
        }
        self.flush(pieces, &mut run);
        self.depth -= 1;
    }

    /// Handles a control sequence in text: returns the text it stands
    /// for, or adds what it makes to the pieces.
    fn text_control(
        &mut self,
        tok: Tok,
        pieces: &mut Builder,
        run: &mut Option<TextRef>,
        variant: Variant,
    ) -> Option<TextRef> {
        let name = self.get(tok.name());
        if let Some(mark) = text_accent(name) {
            let argument = self.lex.next_raw_nonspace();
            let base = match argument.kind {
                TokKind::Char(c) => Some(c),
                TokKind::Open => {
                    let inner = self.lex.next_raw_nonspace();
                    if inner.kind == TokKind::Close {
                        None
                    } else {
                        let close = self.lex.next_raw_nonspace();
                        if close.kind != TokKind::Close {
                            self.lex.back(close);
                        }
                        match inner.kind {
                            TokKind::Char(c) => Some(c),
                            TokKind::Control => match self.get(inner.name()) {
                                "i" => Some('\u{131}'),
                                "j" => Some('\u{237}'),
                                _ => None,
                            },
                            _ => None,
                        }
                    }
                }
                _ => {
                    self.lex.back(argument);
                    None
                }
            };
            let start = self.lex.scratch.len();
            match base {
                Some(base) => {
                    if let Some(composed) = tables::compose(base, mark) {
                        self.lex.scratch.push(composed);
                    } else {
                        self.lex.scratch.push(base);
                        self.lex.scratch.push(mark);
                    }
                }
                // An accent over nothing is its spacing form.
                None => self.lex.scratch.push(spacing_accent(mark)),
            }
            return Some(TextRef::scratch(start, self.lex.scratch.len()));
        }
        if let Some(text) = text_symbol(name) {
            return Some(self.scratch_str(text));
        }
        match commands::command(name) {
            Some(Command::Symbol(character)) => return Some(self.scratch_char(character)),
            Some(Command::Space(width)) => {
                self.flush(pieces, run);
                let space = self.syntax.add(Syn::Space { width });
                pieces.push(self.syntax, space);
            }
            Some(Command::Text(inner)) => {
                self.flush(pieces, run);
                let variant = if inner == Variant::Normal {
                    variant
                } else {
                    inner
                };
                let text = self.text_argument(variant, tok);
                pieces.push(self.syntax, text);
            }
            Some(Command::FontSwitch(inner)) => {
                self.flush(pieces, run);
                let mut inner_pieces = Builder::EMPTY;
                self.text_pieces(&mut inner_pieces, inner, false);
                let node = self.syntax.add(Syn::Text { variant: inner });
                self.syntax.set_first(node, inner_pieces.first);
                pieces.push(self.syntax, node);
            }
            Some(Command::RowBreak | Command::Ignore(0)) => {}
            Some(Command::Ignore(arguments)) => {
                for _ in 0..arguments {
                    self.lex.read_raw_group();
                }
            }
            Some(Command::Define(kind)) => self.define(kind, tok),
            _ if name == "(" => {
                self.flush(pieces, run);
                let math = self.math_in_parens();
                pieces.push(self.syntax, math);
            }
            _ if name == " " => return Some(self.scratch_char(' ')),
            _ => {
                self.flush(pieces, run);
                let mut items = Builder::EMPTY;
                let mut numerator = None;
                if let Some(stop) = self.control(tok, &mut items, &mut numerator, Stops::default())
                {
                    self.lex.back(stop_token(stop));
                }
                let math = items.into_list(self.syntax);
                pieces.push(self.syntax, math);
            }
        }
        None
    }

    /// Reads math inside text up to `\)`, or up to the end of the group
    /// or formula, which is left to the text around it.
    fn math_in_parens(&mut self) -> SynId {
        let (math, stop) = self.list(Stops {
            close: true,
            paren: true,
            ..Stops::default()
        });
        if !matches!(stop, Stop::Paren(_)) {
            self.lex.back(stop_token(stop));
        }
        math
    }

    /// Extends the run of text by `text`: in place when it follows the
    /// run in its buffer, by copying otherwise.
    fn extend_run(&mut self, run: &mut Option<TextRef>, text: TextRef) {
        *run = Some(match *run {
            None => text,
            Some(current) if adjacent(current, text) => current.extended_to(text.end()),
            Some(current) => {
                let start = self.lex.scratch.len();
                crate::tree::append_text(self.lex.scratch, self.lex.input, current);
                crate::tree::append_text(self.lex.scratch, self.lex.input, text);
                TextRef::scratch(start, self.lex.scratch.len())
            }
        });
    }

    fn flush(&mut self, pieces: &mut Builder, run: &mut Option<TextRef>) {
        if let Some(text) = run.take() {
            let node = self.syntax.add(Syn::TextRun { text });
            pieces.push(self.syntax, node);
        }
    }
}

/// The delimiter that a `\genfrac` argument names.
fn delimiter_character(name: &str) -> Option<char> {
    match name {
        "" | "." => None,
        "\\{" | "\\lbrace" => Some('{'),
        "\\}" | "\\rbrace" => Some('}'),
        "\\|" | "\\Vert" => Some('\u{2016}'),
        "\\langle" | "<" => Some('\u{27e8}'),
        "\\rangle" | ">" => Some('\u{27e9}'),
        "\\vert" => Some('|'),
        _ => name
            .strip_prefix('\\')
            .map_or_else(|| name.chars().next(), tables::latex::reading),
    }
}

/// The token that a stop was read from, to give back to an outer list.
fn stop_token(stop: Stop) -> Tok {
    let control = |text| Tok {
        kind: TokKind::Control,
        text,
    };
    match stop {
        Stop::End => Tok::END,
        Stop::Close => Tok {
            kind: TokKind::Close,
            text: TextRef::EMPTY,
        },
        Stop::Align => Tok {
            kind: TokKind::Align,
            text: TextRef::EMPTY,
        },
        Stop::Shift => Tok {
            kind: TokKind::Shift,
            text: TextRef::EMPTY,
        },
        Stop::Bracket => Tok {
            kind: TokKind::Char(']'),
            text: TextRef::EMPTY,
        },
        Stop::Right(text)
        | Stop::EndEnvironment(text)
        | Stop::RowBreak(text)
        | Stop::Paren(text) => control(text),
    }
}

/// Combining accents with their spacing forms, as an accent over nothing
/// draws them and as the math accent commands name them.
const ACCENT_FORMS: [(char, char); 13] = [
    ('\u{300}', '`'),
    ('\u{301}', '\u{b4}'),
    ('\u{302}', '^'),
    ('\u{303}', '~'),
    ('\u{304}', '\u{af}'),
    ('\u{306}', '\u{2d8}'),
    ('\u{307}', '\u{2d9}'),
    ('\u{308}', '\u{a8}'),
    ('\u{30a}', '\u{2da}'),
    ('\u{30b}', '\u{2dd}'),
    ('\u{30c}', '\u{2c7}'),
    ('\u{327}', '\u{b8}'),
    ('\u{328}', '\u{2db}'),
];

/// The spacing form of a combining accent.
fn spacing_accent(mark: char) -> char {
    ACCENT_FORMS
        .iter()
        .find(|(combining, _)| *combining == mark)
        .map_or(mark, |(_, spacing)| *spacing)
}

/// The combining accent of a spacing form.
pub(super) fn combining_accent(spacing: char) -> Option<char> {
    ACCENT_FORMS
        .iter()
        .find(|(_, form)| *form == spacing)
        .map(|(combining, _)| *combining)
}

/// The red, green and blue channels of a colour in the model `model`:
/// `rgb` and `gray` with values from 0 to 1, `RGB` with values to 255,
/// `HTML` with six hexadecimal digits; none for another model or a value
/// that does not fit it.
fn colour_channels(model: &str, value: &str) -> Option<[u8; 3]> {
    let unit = |text: &str| -> Option<u8> {
        let number = decimal(text.trim());
        (0.0..=1.0)
            .contains(&number)
            .then(|| (number * 255.0).round().clamp(0.0, 255.0))
            .and_then(byte_of)
    };
    let mut parts = value.split(',');
    let mut three = |convert: &dyn Fn(&str) -> Option<u8>| -> Option<[u8; 3]> {
        let channels = [
            convert(parts.next()?)?,
            convert(parts.next()?)?,
            convert(parts.next()?)?,
        ];
        parts.next().is_none().then_some(channels)
    };
    match model {
        "rgb" => three(&unit),
        "RGB" => three(&|text: &str| text.trim().parse::<u8>().ok()),
        "gray" => {
            let level = unit(value)?;
            Some([level; 3])
        }
        "HTML" => {
            let digits = value.trim();
            if digits.len() != 6 {
                return None;
            }
            let channel = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
            Some([channel(0)?, channel(2)?, channel(4)?])
        }
        _ => None,
    }
}

/// A whole number from 0 to 255 held in a float, as a byte.
fn byte_of(value: f64) -> Option<u8> {
    (0..=255_u8).find(|&byte| (f64::from(byte) - value).abs() < 0.5)
}

/// Whether text `b` starts where text `a` ends, in the same buffer.
/// Whether TeX sets the ASCII character as a relation.
fn is_relation_character(character: char) -> bool {
    matches!(character, ':' | '<' | '=' | '>')
}

fn adjacent(a: TextRef, b: TextRef) -> bool {
    a.is_scratch() == b.is_scratch() && a.end() == b.start() && a.end() > 0
}

/// Whether text is primes only: apostrophes or prime characters.
fn is_prime_text(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| matches!(c, '\'' | '\u{2019}' | '\u{2032}'..='\u{2034}' | '\u{2057}'))
}

/// The combining mark of a text accent command, such as `\'`.
fn text_accent(name: &str) -> Option<char> {
    Some(match name {
        "`" => '\u{300}',
        "'" => '\u{301}',
        "^" => '\u{302}',
        "~" => '\u{303}',
        "=" => '\u{304}',
        "u" => '\u{306}',
        "." => '\u{307}',
        "\"" => '\u{308}',
        "r" => '\u{30a}',
        "H" => '\u{30b}',
        "v" => '\u{30c}',
        "c" => '\u{327}',
        "k" => '\u{328}',
        _ => return None,
    })
}

/// The text of a command that stands for characters in text.
fn text_symbol(name: &str) -> Option<&'static str> {
    Some(match name {
        "textbackslash" => "\\",
        "textasciitilde" => "~",
        "textasciicircum" => "^",
        "textbar" => "|",
        "textless" => "<",
        "textgreater" => ">",
        "textendash" => "\u{2013}",
        "textemdash" => "\u{2014}",
        "textdegree" => "\u{b0}",
        "textquoteleft" => "\u{2018}",
        "textquoteright" => "\u{2019}",
        "ldots" | "dots" | "textellipsis" => "\u{2026}",
        "ss" => "\u{df}",
        "o" => "\u{f8}",
        "O" => "\u{d8}",
        "ae" => "\u{e6}",
        "AE" => "\u{c6}",
        "oe" => "\u{153}",
        "OE" => "\u{152}",
        "aa" => "\u{e5}",
        "AA" => "\u{c5}",
        "l" => "\u{142}",
        "L" => "\u{141}",
        "i" => "\u{131}",
        "j" => "\u{237}",
        "S" => "\u{a7}",
        "P" => "\u{b6}",
        "dag" => "\u{2020}",
        "ddag" => "\u{2021}",
        "copyright" => "\u{a9}",
        "pounds" => "\u{a3}",
        "TeX" => "TeX",
        "LaTeX" => "LaTeX",
        _ => return None,
    })
}

/// The value of a decimal number such as `-1.5` or `0,5`, or zero when
/// the text is not one.
fn decimal(text: &str) -> f64 {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let mut value = 0.0_f64;
    let mut scale = 0.0_f64;
    for character in digits.chars() {
        match character {
            '0'..='9' => {
                let digit = f64::from(u32::from(character) - u32::from('0'));
                if scale == 0.0 {
                    value = value * 10.0 + digit;
                } else {
                    value += digit * scale;
                    scale /= 10.0;
                }
            }
            '.' | ',' if scale == 0.0 => scale = 0.1,
            ' ' => {}
            _ => return 0.0,
        }
    }
    if negative { -value } else { value }
}

/// The width of a length such as `2pt`, `0.5em` or `3mu`, in eighteenths
/// of an em, taking an em as 10 points and a number without a unit as
/// `mu` when `mu` is set and points otherwise.
pub fn length_width(text: &str, mu: bool) -> i32 {
    let text = text.trim();
    let split = text
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number = decimal(number.trim());
    let per_unit = match unit.trim().get(..2).unwrap_or(unit.trim()) {
        "em" => 18.0,
        "ex" => 9.0,
        "mu" => 1.0,
        "pc" => 21.6,
        "in" => 130.09,
        "cm" => 51.22,
        "mm" => 5.122,
        "bp" => 1.807,
        "px" => 1.35,
        "" if mu => 1.0,
        _ => 1.8,
    };
    let width = (number * per_unit).round();
    // The width fits a node, within the bound of the math tree.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the value is clamped first"
    )]
    let width = width.clamp(-1e6, 1e6) as i32;
    width.clamp(-crate::tree::MAX_SPACE, crate::tree::MAX_SPACE)
}
