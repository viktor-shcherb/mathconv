//! Tokens of LaTeX: the lexer over the input and over the bodies of
//! macros, which expands macros as it reads.
//!
//! The lexer reads from a stack of frames. The bottom frame is the body
//! of the formula; each macro in use adds the frame of its body, and each
//! parameter of a body that is read adds the frame of its argument, the
//! tokens that were read for it. Comments and the spaces after a control
//! word are skipped here.

use super::macros::{Definition, Macros, Meaning};
use crate::tree::{TextRef, Texts, append_text};

/// The most frames of macro bodies and arguments in use at once.
pub const MAX_EXPANSION_DEPTH: usize = 64;

/// The most bytes of macro bodies that one formula reads. Expansion
/// stops when they are used up, so a macro that expands to itself, or
/// to more and more of itself, still ends in bounded time.
pub const MAX_EXPANDED_BYTES: usize = 1 << 20;

/// What a token is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokKind {
    /// A character that is neither special nor a space: a letter, a
    /// digit, a symbol or any other character.
    Char(char),
    /// A control sequence: a backslash and a word of letters, or a
    /// backslash and one other character.
    Control,
    /// `{`.
    Open,
    /// `}`.
    Close,
    /// `^`.
    Super,
    /// `_`.
    Sub,
    /// `&`.
    Align,
    /// `$`.
    Shift,
    /// `~`, the active tie.
    Tie,
    /// A run of spaces and at most one line break.
    Space,
    /// The end of the formula.
    End,
}

/// A token and the text it was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tok {
    pub kind: TokKind,
    pub text: TextRef,
}

impl Tok {
    pub const END: Self = Self {
        kind: TokKind::End,
        text: TextRef::EMPTY,
    };

    /// The name of a control sequence, without its backslash.
    pub fn name(self) -> TextRef {
        if self.kind == TokKind::Control {
            self.text.slice(1, usize::MAX)
        } else {
            TextRef::EMPTY
        }
    }
}

/// One source of characters or tokens.
#[derive(Clone, Copy, Debug)]
enum Frame {
    /// Text to lex from `pos` on: the formula or a macro body. `args`
    /// indexes the arguments of the macro, `count` of them.
    Text {
        text: TextRef,
        pos: u32,
        args: u32,
        count: u8,
        /// Whether a `#` and a digit is a parameter here.
        body: bool,
    },
    /// Tokens of an argument, from `pos` to `end` of the token buffer.
    Tokens { pos: u32, end: u32 },
}

/// The buffers of the lexer, kept in the workspace.
#[derive(Debug, Default)]
pub struct LexBuffers {
    frames: Vec<Frame>,
    /// The tokens of the arguments of macros in use.
    tokens: Vec<Tok>,
    /// For each argument, its range in `tokens`.
    args: Vec<(u32, u32)>,
    /// Tokens read ahead and given back.
    back: Vec<Tok>,
    /// The macros whose expansion the limits stopped, in order.
    stopped: Vec<Unexpanded>,
}

/// A macro that could not be expanded, which the reader records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unexpanded {
    pub name: TextRef,
}

/// The lexer.
pub struct Lexer<'a> {
    pub input: &'a str,
    pub scratch: &'a mut String,
    pub macros: Macros<'a>,
    buffers: &'a mut LexBuffers,
    /// Bytes of macro bodies read so far.
    expanded: usize,
}

impl<'a> Lexer<'a> {
    /// A lexer of `body`, a range of the input.
    pub fn new(
        input: &'a str,
        body: TextRef,
        scratch: &'a mut String,
        macros: Macros<'a>,
        buffers: &'a mut LexBuffers,
    ) -> Self {
        buffers.frames.clear();
        buffers.tokens.clear();
        buffers.args.clear();
        buffers.back.clear();
        buffers.stopped.clear();
        buffers.frames.push(Frame::Text {
            text: body,
            pos: 0,
            args: 0,
            count: 0,
            body: false,
        });
        Self {
            input,
            scratch,
            macros,
            buffers,
            expanded: 0,
        }
    }

    /// The macros whose expansion the limits stopped, in order.
    pub fn stopped(&self) -> impl Iterator<Item = TextRef> + '_ {
        self.buffers.stopped.iter().map(|stopped| stopped.name)
    }

    pub fn texts(&self) -> Texts<'_> {
        Texts {
            input: self.input,
            scratch: self.scratch,
        }
    }

    /// The text of a reference.
    pub fn get(&self, text: TextRef) -> &str {
        self.texts().get(text)
    }

    /// Gives a token back, to be read again next.
    pub fn back(&mut self, tok: Tok) {
        self.buffers.back.push(tok);
    }

    /// The next token, with macros expanded.
    pub fn next(&mut self) -> Tok {
        loop {
            let tok = self.next_raw();
            if tok.kind != TokKind::Control || !self.expand(tok) {
                return tok;
            }
        }
    }

    /// The next token that is not a space, with macros expanded.
    pub fn next_nonspace(&mut self) -> Tok {
        loop {
            let tok = self.next();
            if tok.kind != TokKind::Space {
                return tok;
            }
        }
    }

    /// The next token, without expanding macros.
    pub fn next_raw(&mut self) -> Tok {
        if let Some(tok) = self.buffers.back.pop() {
            return tok;
        }
        loop {
            let Some(frame) = self.buffers.frames.last().copied() else {
                return Tok::END;
            };
            match frame {
                Frame::Tokens { pos, end } => {
                    if pos >= end {
                        self.buffers.frames.pop();
                        continue;
                    }
                    if let Some(Frame::Tokens { pos, .. }) = self.buffers.frames.last_mut() {
                        *pos += 1;
                    }
                    let index = usize::try_from(pos).unwrap_or(usize::MAX);
                    return self.buffers.tokens.get(index).copied().unwrap_or(Tok::END);
                }
                Frame::Text {
                    text,
                    pos,
                    args,
                    count,
                    body,
                } => match self.lex(text, pos as usize, body) {
                    Lexed::Token(tok, next) => {
                        self.set_pos(next);
                        return tok;
                    }
                    Lexed::Param(number, next) => {
                        self.set_pos(next);
                        if number == 0 || number > count {
                            // A parameter that no argument replaces reads
                            // as nothing.
                            continue;
                        }
                        let index = args as usize + usize::from(number) - 1;
                        if let Some(&(start, end)) = self.buffers.args.get(index) {
                            self.push_frame(Frame::Tokens { pos: start, end });
                        }
                    }
                    Lexed::Skip(next) => self.set_pos(next),
                    Lexed::End => {
                        if self.buffers.frames.len() == 1 {
                            return Tok::END;
                        }
                        self.buffers.frames.pop();
                    }
                },
            }
        }
    }

    /// Whether the next unread character of the current text frame is
    /// `character`, with no space before it. Used for a star after a
    /// command name.
    pub fn takes_char(&mut self, character: char) -> bool {
        if let Some(&tok) = self.buffers.back.last() {
            if tok.kind == TokKind::Char(character) {
                self.buffers.back.pop();
                return true;
            }
            return false;
        }
        let tok = self.next_raw();
        if tok.kind == TokKind::Char(character) {
            return true;
        }
        self.back(tok);
        false
    }

    fn set_pos(&mut self, next: usize) {
        if let Some(Frame::Text { pos, .. }) = self.buffers.frames.last_mut() {
            *pos = u32::try_from(next).unwrap_or(u32::MAX);
        }
    }

    /// Pushes a frame to be read next. Tokens given back come after it:
    /// they move to a frame of their own beneath it.
    fn push_frame(&mut self, frame: Frame) -> bool {
        if self.buffers.frames.len() + 1 >= MAX_EXPANSION_DEPTH {
            return false;
        }
        if !self.buffers.back.is_empty() {
            let start = self.token_count();
            while let Some(tok) = self.buffers.back.pop() {
                self.buffers.tokens.push(tok);
            }
            let end = self.token_count();
            self.buffers.frames.push(Frame::Tokens { pos: start, end });
        }
        self.buffers.frames.push(frame);
        true
    }

    /// Lexes one token of `text` at byte `pos`.
    fn lex(&self, text: TextRef, pos: usize, body: bool) -> Lexed {
        let source = self.get(text);
        let Some(rest) = source.get(pos..) else {
            return Lexed::End;
        };
        let mut chars = rest.chars();
        let Some(first) = chars.next() else {
            return Lexed::End;
        };
        let here = |len: usize| text.slice(pos, pos + len);
        let simple = |kind: TokKind, len: usize| {
            Lexed::Token(
                Tok {
                    kind,
                    text: here(len),
                },
                pos + len,
            )
        };
        match first {
            '\\' => {
                let after = rest.get(1..).unwrap_or("");
                let letters = after.bytes().take_while(u8::is_ascii_alphabetic).count();
                if letters > 0 {
                    let end = pos + 1 + letters;
                    // Spaces after a control word end it and are skipped,
                    // with at most one line break among them.
                    let skipped = skip_spaces(source.get(end..).unwrap_or(""));
                    return Lexed::Token(
                        Tok {
                            kind: TokKind::Control,
                            text: text.slice(pos, end),
                        },
                        end + skipped,
                    );
                }
                match after.chars().next() {
                    Some(symbol) => simple(TokKind::Control, 1 + symbol.len_utf8()),
                    // A backslash at the end is a character.
                    None => simple(TokKind::Char('\\'), 1),
                }
            }
            '%' => {
                // A comment runs to the end of the line, and the spaces at
                // the start of the next line are skipped.
                let line = rest.find('\n').map_or(rest.len(), |at| at + 1);
                let spaces = rest
                    .get(line..)
                    .unwrap_or("")
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count();
                Lexed::Skip(pos + line + spaces)
            }
            '{' => simple(TokKind::Open, 1),
            '}' => simple(TokKind::Close, 1),
            '^' => {
                // `^^` and two hexadecimal digits, or `^^` and a character,
                // is a character in TeX's notation.
                if let Some((character, len)) = caret_notation(rest) {
                    return Lexed::Token(
                        Tok {
                            kind: TokKind::Char(character),
                            text: here(len),
                        },
                        pos + len,
                    );
                }
                simple(TokKind::Super, 1)
            }
            '_' => simple(TokKind::Sub, 1),
            '&' => simple(TokKind::Align, 1),
            '$' => simple(TokKind::Shift, 1),
            '~' => simple(TokKind::Tie, 1),
            '#' if body => match chars.next() {
                Some('#') => Lexed::Token(
                    Tok {
                        kind: TokKind::Char('#'),
                        text: here(1),
                    },
                    pos + 2,
                ),
                Some(digit @ '1'..='9') => Lexed::Param(
                    u8::try_from(u32::from(digit) - u32::from('0')).unwrap_or(0),
                    pos + 2,
                ),
                _ => simple(TokKind::Char('#'), 1),
            },
            ' ' | '\t' | '\n' | '\r' => {
                let len = skip_spaces(rest).max(1);
                simple(TokKind::Space, len)
            }
            _ => simple(TokKind::Char(first), first.len_utf8()),
        }
    }

    /// Expands the macro that `tok` names, if it is one; returns whether
    /// it did. A macro whose expansion would pass the limits is left out
    /// and recorded, once for each name.
    fn expand(&mut self, tok: Tok) -> bool {
        let name = tok.name();
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        let Some(definition) = self.macros.find(texts.get(name), texts) else {
            return false;
        };
        let cost = definition.cost();
        if self.expanded.saturating_add(cost) > MAX_EXPANDED_BYTES
            || self.buffers.frames.len() + 2 > MAX_EXPANSION_DEPTH
        {
            let text = texts.get(tok.text);
            if !self
                .buffers
                .stopped
                .iter()
                .any(|stopped| texts.get(stopped.name) == text)
            {
                self.buffers.stopped.push(Unexpanded { name: tok.text });
            }
            return true;
        }
        self.expanded += cost.max(1);
        match definition.meaning {
            Meaning::Alias(target) => {
                // A command made equal to another by `\let` reads as that
                // command.
                let text = self.macros.text_ref(target, self.scratch);
                self.back(Tok {
                    kind: TokKind::Control,
                    text,
                });
                true
            }
            Meaning::Character(character, text) => {
                let text = self.macros.text_ref(text, self.scratch);
                self.back(Tok {
                    kind: TokKind::Char(character),
                    text,
                });
                true
            }
            Meaning::Body => self.expand_body(definition),
            Meaning::Operator { limits } => {
                // An operator name reads as `\operatorname` of the name.
                let start = self.scratch.len();
                self.scratch.push_str(if limits {
                    "\\operatorname*{"
                } else {
                    "\\operatorname{"
                });
                let body = self.macros.text_ref(definition.body, self.scratch);
                append_text(self.scratch, self.input, body);
                self.scratch.push('}');
                let text = TextRef::scratch(start, self.scratch.len());
                self.push_frame(Frame::Text {
                    text,
                    pos: 0,
                    args: 0,
                    count: 0,
                    body: false,
                })
            }
        }
    }

    fn expand_body(&mut self, definition: Definition) -> bool {
        let args = u32::try_from(self.buffers.args.len()).unwrap_or(u32::MAX);
        let mut count = 0;
        if let Some(default) = definition.default {
            // The first parameter is optional: an argument in square
            // brackets, or the default.
            let start = self.token_count();
            if !self.read_optional_tokens() {
                let text = self.macros.text_ref(default, self.scratch);
                self.lex_all(text);
            }
            let end = self.token_count();
            self.buffers.args.push((start, end));
            count = 1;
        }
        while count < definition.params {
            let start = self.token_count();
            self.read_argument_tokens();
            let end = self.token_count();
            self.buffers.args.push((start, end));
            count += 1;
        }
        let body = self.macros.text_ref(definition.body, self.scratch);
        self.push_frame(Frame::Text {
            text: body,
            pos: 0,
            args,
            count,
            body: true,
        })
    }

    fn token_count(&self) -> u32 {
        u32::try_from(self.buffers.tokens.len()).unwrap_or(u32::MAX)
    }

    /// Reads one undelimited argument as tokens: a group, whose braces
    /// are left out, or one token.
    fn read_argument_tokens(&mut self) {
        let mut tok = self.next_raw();
        while tok.kind == TokKind::Space {
            tok = self.next_raw();
        }
        match tok.kind {
            TokKind::Open => self.read_group_tokens(),
            TokKind::End | TokKind::Close => self.back(tok),
            _ => self.buffers.tokens.push(tok),
        }
    }

    /// Reads the tokens up to the brace that closes a group already open,
    /// which is left out.
    fn read_group_tokens(&mut self) {
        let mut depth = 0_u32;
        loop {
            let tok = self.next_raw();
            match tok.kind {
                TokKind::End => return,
                TokKind::Open => depth += 1,
                TokKind::Close if depth == 0 => return,
                TokKind::Close => depth -= 1,
                _ => {}
            }
            self.buffers.tokens.push(tok);
        }
    }

    /// Reads an argument in square brackets as tokens, without the
    /// brackets, when one comes next; returns whether it did.
    fn read_optional_tokens(&mut self) -> bool {
        let mut tok = self.next_raw();
        while tok.kind == TokKind::Space {
            tok = self.next_raw();
        }
        if tok.kind != TokKind::Char('[') {
            self.back(tok);
            return false;
        }
        let mut depth = 0_u32;
        loop {
            let tok = self.next_raw();
            match tok.kind {
                TokKind::End => return true,
                TokKind::Open => depth += 1,
                TokKind::Close => depth = depth.saturating_sub(1),
                TokKind::Char(']') if depth == 0 => return true,
                _ => {}
            }
            self.buffers.tokens.push(tok);
        }
    }

    /// Lexes the whole of `text` into the token buffer.
    fn lex_all(&mut self, text: TextRef) {
        let mut pos = 0;
        loop {
            match self.lex(text, pos, false) {
                Lexed::Token(tok, next) => {
                    self.buffers.tokens.push(tok);
                    pos = next;
                }
                Lexed::Skip(next) | Lexed::Param(_, next) => pos = next,
                Lexed::End => return,
            }
        }
    }

    /// Reads the text of a group that starts at the next token as one
    /// range, braces left out, when the group lies in one text frame;
    /// otherwise reads the group and returns its tokens' first and last
    /// texts joined as far as they lie in one buffer. Used for the
    /// arguments that are not formulas: names, lengths, column
    /// specifications, colours and macro bodies.
    pub fn read_raw_group(&mut self) -> Option<TextRef> {
        let tok = self.next_raw_nonspace();
        if tok.kind != TokKind::Open {
            self.back(tok);
            return None;
        }
        let mut depth = 0_u32;
        let mut first: Option<TextRef> = None;
        let mut last = tok.text;
        loop {
            let tok = self.next_raw();
            match tok.kind {
                TokKind::End => break,
                TokKind::Open => depth += 1,
                TokKind::Close if depth == 0 => break,
                TokKind::Close => depth -= 1,
                _ => {}
            }
            first.get_or_insert(tok.text);
            last = tok.text;
        }
        Some(join(first, last, tok.text))
    }

    /// Reads the text of an argument in square brackets as one range,
    /// brackets left out, when one comes next.
    pub fn read_raw_optional(&mut self) -> Option<TextRef> {
        let tok = self.next_raw_nonspace();
        if tok.kind != TokKind::Char('[') {
            self.back(tok);
            return None;
        }
        let mut depth = 0_u32;
        let mut first: Option<TextRef> = None;
        let mut last = tok.text;
        loop {
            let tok = self.next_raw();
            match tok.kind {
                TokKind::End => break,
                TokKind::Open => depth += 1,
                TokKind::Close => depth = depth.saturating_sub(1),
                TokKind::Char(']') if depth == 0 => break,
                _ => {}
            }
            first.get_or_insert(tok.text);
            last = tok.text;
        }
        Some(join(first, last, tok.text))
    }

    /// The next token that is not a space, without expanding macros.
    pub fn next_raw_nonspace(&mut self) -> Tok {
        loop {
            let tok = self.next_raw();
            if tok.kind != TokKind::Space {
                return tok;
            }
        }
    }

    /// The text of the current text frame from the next character to
    /// the end of the next group, and moves past it, for the body of a
    /// definition: the body is read again each time the macro is used.
    /// None when the next token is not an opening brace of the current
    /// text frame.
    pub fn read_body(&mut self) -> Option<TextRef> {
        let tok = self.next_raw_nonspace();
        if tok.kind != TokKind::Open || !self.buffers.back.is_empty() {
            self.back(tok);
            return None;
        }
        let Some(Frame::Text { text, pos, .. }) = self.buffers.frames.last().copied() else {
            self.back(tok);
            return None;
        };
        let start = pos as usize;
        let source = self.get(text);
        let rest = source.get(start..).unwrap_or("");
        let mut depth = 0_u32;
        let mut escaped = false;
        let mut end = rest.len();
        let mut after = rest.len();
        for (offset, byte) in rest.bytes().enumerate() {
            if escaped {
                escaped = false;
                continue;
            }
            match byte {
                b'\\' => escaped = true,
                b'{' => depth += 1,
                b'}' if depth == 0 => {
                    end = offset;
                    after = offset + 1;
                    break;
                }
                b'}' => depth -= 1,
                _ => {}
            }
        }
        self.set_pos(start + after);
        Some(text.slice(start, start + end))
    }
}

/// The range from the start of `first` to the end of `last`, when both
/// lie in one buffer in that order; the empty text after `open`
/// otherwise.
fn join(first: Option<TextRef>, last: TextRef, open: TextRef) -> TextRef {
    match first {
        Some(first) if first.is_scratch() == last.is_scratch() && first.start() <= last.end() => {
            first.extended_to(last.end())
        }
        Some(_) => TextRef::EMPTY,
        None => open.slice(open.end() - open.start(), open.end() - open.start()),
    }
}

/// The result of lexing at one position.
enum Lexed {
    /// A token and the position after it.
    Token(Tok, usize),
    /// A parameter of a macro body and the position after it.
    Param(u8, usize),
    /// Nothing to read up to the position: a comment.
    Skip(usize),
    End,
}

/// The length of the run of spaces and tabs at the start of `text`, with
/// at most one line break among them.
fn skip_spaces(text: &str) -> usize {
    let mut breaks = 0;
    let mut len = 0;
    for byte in text.bytes() {
        match byte {
            b' ' | b'\t' => {}
            b'\n' | b'\r' if breaks == 0 => breaks += 1,
            _ => break,
        }
        len += 1;
    }
    len
}

/// The character that TeX's `^^` notation at the start of `text` stands
/// for, and the length of the notation: two lowercase hexadecimal digits
/// give a code, any other character its code shifted by 64.
fn caret_notation(text: &str) -> Option<(char, usize)> {
    let rest = text.strip_prefix("^^")?;
    let hex = rest.get(..2).filter(|digits| {
        digits
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    });
    if let Some(code) = hex.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
        return Some((char::from(code), 4));
    }
    let next = rest.chars().next().filter(char::is_ascii)?;
    let code = u32::from(next);
    let shifted = if code < 64 { code + 64 } else { code - 64 };
    Some((char::from_u32(shifted)?, 3))
}
