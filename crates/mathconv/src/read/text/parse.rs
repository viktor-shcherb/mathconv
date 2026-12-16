//! Parses a line of text into the text tree, in one pass forward.
//!
//! The items of the list being read wait on a stack, so that `/`, a
//! script or a prime can take the item before it. White space is dropped
//! except where it decides how the text reads: between two items that
//! would otherwise touch, where it becomes a space; before a script,
//! which then takes no base; around `/`; and between scripts on the left
//! and their base.

use super::syntax::{NONE, Syn, SynId, Syntax};
use crate::tables::{self, script_character};
use crate::tree::{FractionLine, TextRef};

/// The deepest nesting of groups, brackets and arguments that the
/// parser follows; deeper brackets stay single symbols.
const MAX_DEPTH: u32 = 100;

/// Parses `input` into `syntax`, using `items` as the stack of waiting
/// items and writing the symbols of typed pairs and scripts to the end
/// of `scratch`.
pub fn parse(input: &str, syntax: &mut Syntax, items: &mut Vec<SynId>, scratch: &mut String) {
    syntax.clear();
    items.clear();
    let mut parser = Parser {
        input,
        pos: 0,
        syntax,
        items,
        scratch,
        depth: 0,
    };
    parser.items_until(Stop::End);
    let root = parser.list(0);
    parser.syntax.root = root;
}

/// Where a list of items ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// At the end of the input: the whole formula.
    End,
    /// Before any closing bracket: the content of a bracket.
    Bracket,
    /// Before `)`: a group in parentheses.
    Group,
    /// Before `,` or `)`: an argument of a name.
    Argument,
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
    syntax: &'a mut Syntax,
    items: &'a mut Vec<SynId>,
    scratch: &'a mut String,
    depth: u32,
}

/// The names applied to arguments in parentheses, with their number of
/// arguments.
fn arity(name: &str) -> Option<usize> {
    match name {
        "sqrt" | "hat" | "tilde" | "bar" | "vec" | "dot" | "ddot" | "check" | "breve" | "acute"
        | "grave" | "underline" | "overline" | "overbrace" | "underbrace" | "box" | "cancel" => {
            Some(1)
        }
        "root" | "binom" | "stack" | "over" | "under" => Some(2),
        "underover" => Some(3),
        _ => None,
    }
}

/// The mark of an accent name.
fn accent(name: &str) -> Option<char> {
    Some(match name {
        "hat" => '^',
        "tilde" => '~',
        "bar" => '\u{af}',
        "vec" => '\u{2192}',
        "dot" => '\u{2d9}',
        "ddot" => '\u{a8}',
        "check" => '\u{2c7}',
        "breve" => '\u{2d8}',
        "acute" => '\u{b4}',
        "grave" => '`',
        _ => return None,
    })
}

/// The notations of an enclosure name, by bit of
/// [`crate::tree::Notations`]: box, top, bottom and the upward diagonal
/// strike.
fn enclosure(name: &str) -> Option<u32> {
    Some(match name {
        "box" => 1,
        "overline" => 1 << 5,
        "underline" => 1 << 6,
        "cancel" => 1 << 7,
        _ => return None,
    })
}

/// The typed pairs and the symbols they stand for, longest first.
const PAIRS: [(&str, char); 8] = [
    ("<->", '\u{2194}'),
    ("<=", '\u{2264}'),
    (">=", '\u{2265}'),
    ("!=", '\u{2260}'),
    ("->", '\u{2192}'),
    ("<-", '\u{2190}'),
    ("=>", '\u{21d2}'),
    ("+-", '\u{b1}'),
];

/// The function names of two words, the second after one space, and the
/// name each stands for.
const TWO_WORDS: [(&str, &str, &str); 4] = [
    ("lim", " sup", "limsup"),
    ("lim", " inf", "liminf"),
    ("arg", " min", "arg min"),
    ("arg", " max", "arg max"),
];

/// Whether a character starts the operand of a script or of `/`.
fn starts_operand(c: char) -> bool {
    !(c.is_whitespace() || matches!(c, '^' | '_' | ',' | ';') || tables::closes(c))
}

/// Whether a character belongs to the character before it: a combining
/// mark or a variation selector.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}')
}

fn is_letter(c: char) -> bool {
    (c.is_alphabetic() && script_character(c).is_none())
        || (!c.is_ascii() && tables::plain_letter(c).is_some())
}

/// Whether letters spell a function name written as one word. The names
/// of two words, such as `lim sup`, take their space.
fn is_one_word_name(run: &str) -> bool {
    tables::is_function_name(run) && tables::second_word_at(run).is_none()
}

/// The prime characters for one to four apostrophes.
const PRIMES: [&str; 4] = ["\u{2032}", "\u{2033}", "\u{2034}", "\u{2057}"];

/// What the item before a script or a prime is to it.
#[derive(Clone, Copy)]
enum Before {
    /// Nothing, or white space: the script has no base.
    Nothing,
    /// An item that takes the script as its base.
    Base(SynId),
    /// A group in brackets, from the item at this index of the stack on,
    /// that takes the script as its base.
    Group(usize),
    /// An item that carries scripts of its own, or punctuation: the
    /// script follows it on an empty base.
    Scripted(SynId),
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.input.get(self.pos..)?.chars().next()
    }

    fn peek_at(&self, pos: usize) -> Option<char> {
        self.input.get(pos..)?.chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    /// Skips white space and left-out characters; whether there was
    /// white space.
    fn skip_spaces(&mut self) -> bool {
        let mut spaced = false;
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                spaced = true;
            } else if !tables::is_left_out(c) {
                break;
            }
            self.pos += c.len_utf8();
        }
        spaced
    }

    fn scratch_char(&mut self, c: char) -> TextRef {
        let start = self.scratch.len();
        self.scratch.push(c);
        TextRef::scratch(start, self.scratch.len())
    }

    fn scratch_str(&mut self, text: &str) -> TextRef {
        let start = self.scratch.len();
        self.scratch.push_str(text);
        TextRef::scratch(start, self.scratch.len())
    }

    /// The items from `start` on, taken off the stack as one list.
    fn list(&mut self, start: usize) -> SynId {
        self.node_of_items(Syn::List, start)
    }

    /// A node of `kind` whose children are the items from `start` on,
    /// taken off the stack.
    fn node_of_items(&mut self, kind: Syn, start: usize) -> SynId {
        let id = self
            .syntax
            .node_of(kind, self.items.get(start..).unwrap_or_default());
        self.items.truncate(start);
        id
    }

    fn empty(&mut self) -> SynId {
        self.syntax.add(Syn::List)
    }

    fn text(&self, text: TextRef) -> &str {
        let source = if text.is_scratch() {
            self.scratch.as_str()
        } else {
            self.input
        };
        source.get(text.start()..text.end()).unwrap_or("")
    }

    /// Whether an item touches what stands before it and after it in
    /// the text output when no space is written between them.
    fn touches(&self, id: SynId) -> (bool, bool) {
        match self.syntax.kind(id) {
            Syn::Symbol { text } => {
                let text = self.text(text);
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if tables::opens(c) => (true, false),
                    (Some(c), None) if tables::closes(c) => (false, true),
                    _ if tables::is_operator_symbol(text) => (false, false),
                    _ => (true, true),
                }
            }
            Syn::Function { .. } | Syn::Space | Syn::Prescript => (false, false),
            Syn::Script => (self.touches(self.syntax.first(id)).0, true),
            Syn::Binomial
            | Syn::Root
            | Syn::Accent { .. }
            | Syn::UnderOver
            | Syn::Brace { .. }
            | Syn::Enclosure { .. } => (false, true),
            _ => (true, true),
        }
    }

    /// Pushes an item, after a space when white space stands between it
    /// and an item it would touch.
    fn push(&mut self, id: SynId, spaced: bool, touching: &mut bool) {
        let (left, right) = self.touches(id);
        if spaced && *touching && left {
            let space = self.syntax.add(Syn::Space);
            self.items.push(space);
        }
        self.items.push(id);
        *touching = right;
    }

    /// What the last item of the list that starts at `start` is to a
    /// script or a prime that follows it, `spaced` after white space.
    fn before(&self, start: usize, spaced: bool, group: Option<usize>) -> Before {
        if spaced {
            return Before::Nothing;
        }
        if let Some(open) = group {
            return Before::Group(open);
        }
        let Some(&last) = self.items.last().filter(|_| self.items.len() > start) else {
            return Before::Nothing;
        };
        match self.syntax.kind(last) {
            Syn::Space => Before::Nothing,
            Syn::Script | Syn::Prescript | Syn::Degree { .. } => Before::Scripted(last),
            // Punctuation is no base: the text output writes a comma or
            // a semicolon base in parentheses.
            Syn::Symbol { .. }
                if self
                    .input
                    .get(..self.pos)
                    .is_some_and(|read| read.ends_with([',', ';'])) =>
            {
                Before::Scripted(last)
            }
            _ => Before::Base(last),
        }
    }

    /// Reads items onto the stack until `stop`; returns the character it
    /// stopped before, or none at the end of the input.
    fn items_until(&mut self, stop: Stop) -> Option<char> {
        let start = self.items.len();
        let mut touching = false;
        // The index of the opening bracket of the last group in
        // brackets, while its closing bracket is the last item, and
        // whether the brackets are parentheses.
        let mut group: Option<(usize, bool)> = None;
        loop {
            let spaced = self.skip_spaces();
            let c = self.peek()?;
            match stop {
                Stop::Bracket if tables::closes(c) => return Some(c),
                Stop::Group if c == ')' => return Some(c),
                Stop::Argument if c == ')' || c == ',' => return Some(c),
                _ => {}
            }
            let closed = group.take();
            let before = self.before(start, spaced, closed.map(|(open, _)| open));
            match c {
                // A marker that starts no script is a symbol.
                '^' | '_'
                    if self.peek_at(self.pos + 1).is_some_and(|next| {
                        starts_operand(next) || matches!((c, next), ('_', '^'))
                    }) =>
                {
                    self.scripts(before, spaced, &mut touching);
                }
                '\'' => {
                    let primes = self.primes();
                    self.attach_primes(before, primes, spaced, &mut touching);
                }
                '\u{b0}' => {
                    let at = self.pos;
                    self.bump();
                    let degree = self.syntax.add(Syn::Degree {
                        text: TextRef::input(at, self.pos),
                    });
                    self.push(degree, spaced, &mut touching);
                }
                '/' if (self.items.len() == start
                    || (!spaced
                        && self.items.last().is_some_and(|&last| self.touches(last).1)))
                    && !self.peek_at(self.pos + 1).is_some_and(char::is_whitespace) =>
                {
                    self.bump();
                    let numerator = match closed {
                        _ if self.items.len() == start => self.empty(),
                        // Parentheses before `/` only group.
                        Some((open, true)) => {
                            self.items.pop();
                            let numerator = self.list(open + 1);
                            self.items.pop();
                            numerator
                        }
                        Some((open, false)) => self.list(open),
                        None => self.items.pop().unwrap_or(NONE),
                    };
                    let denominator = self.operand(true);
                    let fraction = self.syntax.node_of(
                        Syn::Fraction {
                            line: FractionLine::Normal,
                        },
                        &[numerator, denominator],
                    );
                    self.items.push(fraction);
                    touching = true;
                }
                _ if script_character(c).is_some() => {
                    let base = self.base(before);
                    let at = self.items.len();
                    self.items.push(base);
                    self.unicode_scripts();
                    let script = self.node_of_items(Syn::Script, at);
                    self.push(script, spaced, &mut touching);
                }
                _ if c.is_ascii_digit() => {
                    let number = self.number();
                    self.push(number, spaced, &mut touching);
                }
                _ if is_letter(c) => self.letters(spaced, &mut touching),
                _ if tables::opens(c) && self.depth < MAX_DEPTH => {
                    group = self.bracket(spaced, &mut touching);
                }
                _ => {
                    let symbol = self.symbol();
                    self.push(symbol, spaced, &mut touching);
                }
            }
        }
    }

    /// The base of a script or a prime, taken off the stack: the item or
    /// the group before it, or an empty list.
    fn base(&mut self, before: Before) -> SynId {
        match before {
            Before::Base(_) => self.items.pop().unwrap_or(NONE),
            Before::Group(open) => self.list(open),
            Before::Nothing | Before::Scripted(_) => self.empty(),
        }
    }

    /// Reads one pair of scripts and its base: the item or group before
    /// it, or an empty base after an item that carries scripts. Scripts
    /// with no item before them are on the left of the item after them
    /// when white space or the end of the input follows them.
    fn scripts(&mut self, before: Before, spaced: bool, touching: &mut bool) {
        if matches!(before, Before::Nothing) {
            let at = self.items.len();
            self.pair();
            if self.peek().is_none_or(char::is_whitespace) {
                let prescript = self.node_of_items(Syn::Prescript, at);
                self.push(prescript, spaced, touching);
                return;
            }
            let base = self.empty();
            self.items.insert(at, base);
            let script = self.node_of_items(Syn::Script, at);
            self.push(script, spaced, touching);
            return;
        }
        let base = self.base(before);
        let at = self.items.len();
        self.items.push(base);
        self.pair();
        let script = self.node_of_items(Syn::Script, at);
        self.items.push(script);
        *touching = true;
    }

    /// Reads one pair of scripts onto the stack: `_` and its operand,
    /// then `^` and its operand if it follows, or `^` and its operand
    /// alone. A missing script is an empty list.
    fn pair(&mut self) {
        let sub = if self.peek() == Some('_') {
            self.pos += 1;
            self.operand(false)
        } else {
            self.empty()
        };
        let sup = if self.peek() == Some('^') {
            self.pos += 1;
            self.operand(false)
        } else {
            self.empty()
        };
        self.items.push(sub);
        self.items.push(sup);
    }

    /// Reads the operand of a script or of `/`: a group in parentheses,
    /// whose parentheses only group, a number, with a sign in a script,
    /// a name, a run of letters or one symbol. The operand of `/` takes
    /// its own scripts and primes.
    fn operand(&mut self, scripted: bool) -> SynId {
        let Some(c) = self.peek() else {
            return self.empty();
        };
        let item = if c == '(' && self.depth < MAX_DEPTH {
            self.group()
        } else if c.is_ascii_digit()
            || (!scripted
                && matches!(c, '-' | '+' | '\u{2212}')
                && self
                    .peek_at(self.pos + c.len_utf8())
                    .is_some_and(|next| next.is_ascii_digit()))
        {
            self.number()
        } else if is_letter(c) {
            let (start, end) = self.letter_run();
            if let Some(call) = self.call(start, end) {
                call
            } else if let Some(function) = self.function(start, end) {
                function
            } else {
                self.pos = end;
                self.word(start, end)
            }
        } else if !starts_operand(c) {
            return self.empty();
        } else {
            self.symbol()
        };
        if !scripted {
            return item;
        }
        match self.peek() {
            Some('^' | '_') if self.peek_at(self.pos + 1).is_some_and(starts_operand) => {
                let at = self.items.len();
                self.items.push(item);
                self.pair();
                self.node_of_items(Syn::Script, at)
            }
            Some('\'') => {
                let primes = self.primes();
                let empty = self.empty();
                self.syntax.node_of(Syn::Script, &[item, empty, primes])
            }
            _ => item,
        }
    }

    /// Reads a group in parentheses as a list. A group that holds only
    /// the letters of a function name holds those letters: the name alone
    /// would need no parentheses.
    fn group(&mut self) -> SynId {
        self.pos += 1;
        let (start, end) = self.letter_run();
        if end > start
            && self.peek_at(end) == Some(')')
            && is_one_word_name(self.input.get(start..end).unwrap_or(""))
        {
            let at = self.items.len();
            self.push_letters(start, end, false, &mut false);
            self.pos = end + 1;
            return self.list(at);
        }
        self.depth += 1;
        let at = self.items.len();
        if self.items_until(Stop::Group) == Some(')') {
            self.pos += 1;
        }
        self.depth -= 1;
        self.list(at)
    }

    /// An identifier of the letters from `start` to `end`: one letter, or
    /// a word of several.
    fn word(&mut self, start: usize, end: usize) -> SynId {
        let text = TextRef::input(start, end);
        let several = self
            .input
            .get(start..end)
            .unwrap_or("")
            .chars()
            .filter(|&c| !is_mark(c))
            .nth(1)
            .is_some();
        if several {
            self.syntax.add(Syn::Word { text })
        } else {
            self.syntax.add(Syn::Letter { text })
        }
    }

    /// Attaches primes to what comes before them: the empty superscript
    /// of a script before them, or an item that touches them, which
    /// becomes their base. Other primes stand alone.
    fn attach_primes(&mut self, before: Before, primes: SynId, spaced: bool, touching: &mut bool) {
        match before {
            Before::Scripted(last)
                if self.syntax.kind(last) == Syn::Script && self.has_empty_superscript(last) =>
            {
                self.items.pop();
                let at = self.items.len();
                let count = self.syntax.children(last).count();
                let mut child = self.syntax.first(last);
                for _ in 1..count {
                    self.items.push(child);
                    child = self.syntax.next(child);
                }
                self.items.push(primes);
                let script = self.node_of_items(Syn::Script, at);
                self.items.push(script);
            }
            Before::Base(last) if self.touches(last).1 => {
                self.items.pop();
                let empty = self.empty();
                let script = self.syntax.node_of(Syn::Script, &[last, empty, primes]);
                self.items.push(script);
                *touching = true;
            }
            Before::Group(open) => {
                let base = self.list(open);
                let empty = self.empty();
                let script = self.syntax.node_of(Syn::Script, &[base, empty, primes]);
                self.items.push(script);
                *touching = true;
            }
            _ => self.push(primes, spaced, touching),
        }
    }

    /// Whether the superscript of script `id`, its last child, is empty.
    fn has_empty_superscript(&self, id: SynId) -> bool {
        let last = self.syntax.children(id).last().unwrap_or(NONE);
        self.syntax.kind(last) == Syn::List && self.syntax.first(last) == NONE
    }

    /// Reads runs of Unicode superscript and subscript characters onto
    /// the stack as one pair of scripts, each kind at most once.
    fn unicode_scripts(&mut self) {
        let (mut sub, mut sup) = (NONE, NONE);
        while let Some((_, superscript)) = self.peek().and_then(script_character) {
            if (superscript && sup != NONE) || (!superscript && sub != NONE) {
                break;
            }
            let start = self.items.len();
            while let Some((c, kind)) = self.peek().and_then(script_character) {
                if kind != superscript {
                    break;
                }
                if c.is_ascii_digit() {
                    let text_start = self.scratch.len();
                    while let Some((digit, kind)) = self.peek().and_then(script_character) {
                        if kind != superscript || !digit.is_ascii_digit() {
                            break;
                        }
                        self.bump();
                        self.scratch.push(digit);
                    }
                    let text = TextRef::scratch(text_start, self.scratch.len());
                    let number = self.syntax.add(Syn::Number { text });
                    self.items.push(number);
                } else {
                    self.bump();
                    let text = self.scratch_char(c);
                    let symbol = self.syntax.add(Syn::Symbol { text });
                    self.items.push(symbol);
                }
            }
            let list = self.list(start);
            if superscript {
                sup = list;
            } else {
                sub = list;
            }
        }
        let sub = if sub == NONE { self.empty() } else { sub };
        let sup = if sup == NONE { self.empty() } else { sup };
        self.items.push(sub);
        self.items.push(sup);
    }

    /// Reads apostrophes as the prime symbol of their count.
    fn primes(&mut self) -> SynId {
        let mut count = 0;
        while self.peek() == Some('\'') {
            self.pos += 1;
            count += 1;
        }
        let text = if let Some(primes) = PRIMES.get(count - 1) {
            self.scratch_str(primes)
        } else {
            let start = self.scratch.len();
            for _ in 0..count {
                self.scratch.push('\u{2032}');
            }
            TextRef::scratch(start, self.scratch.len())
        };
        self.syntax.add(Syn::Symbol { text })
    }

    /// The bounds of the run of letters, with their marks, that starts
    /// here.
    fn letter_run(&self) -> (usize, usize) {
        let start = self.pos;
        let rest = self.input.get(start..).unwrap_or("");
        let end = rest
            .char_indices()
            .find(|&(_, c)| !is_letter(c) && !is_mark(c))
            .map_or(self.input.len(), |(offset, _)| start + offset);
        (start, end)
    }

    /// Reads a run of letters: a name applied to its arguments, a known
    /// function name, a run of letters directly before `/`, which is one
    /// identifier, or letters each of their own.
    fn letters(&mut self, spaced: bool, touching: &mut bool) {
        let (start, end) = self.letter_run();
        if let Some(call) = self.call(start, end) {
            self.push(call, spaced, touching);
            return;
        }
        if let Some(function) = self.function(start, end) {
            self.push(function, spaced, touching);
            return;
        }
        self.pos = end;
        if self.peek() == Some('/')
            && self
                .peek_at(end + 1)
                .is_some_and(|next| !next.is_whitespace())
        {
            let word = self.word(start, end);
            self.push(word, spaced, touching);
            return;
        }
        self.push_letters(start, end, spaced, touching);
    }

    /// Pushes the letters from `start` to `end`, each with its marks, as
    /// items of their own.
    fn push_letters(&mut self, start: usize, end: usize, spaced: bool, touching: &mut bool) {
        let run = self.input.get(start..end).unwrap_or("");
        let mut letter_start = start;
        let mut spaced = spaced;
        for (offset, c) in run.char_indices().skip(1) {
            if !is_mark(c) {
                let letter = self.syntax.add(Syn::Letter {
                    text: TextRef::input(letter_start, start + offset),
                });
                self.push(letter, spaced, touching);
                spaced = false;
                letter_start = start + offset;
            }
        }
        let letter = self.syntax.add(Syn::Letter {
            text: TextRef::input(letter_start, end),
        });
        self.push(letter, spaced, touching);
    }

    /// A known function name of the whole run of letters from `start` to
    /// `end`, read past it, or a name of two words that it starts.
    fn function(&mut self, start: usize, end: usize) -> Option<SynId> {
        let run = self.input.get(start..end)?;
        for (first, second, name) in TWO_WORDS {
            let after = end + second.len();
            if run == first
                && self.input.get(end..after) == Some(second)
                && !self
                    .peek_at(after)
                    .is_some_and(|c| is_letter(c) || is_mark(c))
            {
                self.pos = after;
                let text = if name.len() == after - start {
                    TextRef::input(start, after)
                } else {
                    self.scratch_str(name)
                };
                return Some(self.syntax.add(Syn::Function { text }));
            }
        }
        if !is_one_word_name(run) {
            return None;
        }
        self.pos = end;
        Some(self.syntax.add(Syn::Function {
            text: TextRef::input(start, end),
        }))
    }

    /// A name from `start` to `end` applied to its arguments in the
    /// parentheses that follow it, read past them. With another number of
    /// arguments, the name is its letters and the parentheses a bracket,
    /// as read.
    fn call(&mut self, start: usize, end: usize) -> Option<SynId> {
        let name = self.input.get(start..end)?;
        let arity = arity(name)?;
        if self.peek_at(end) != Some('(') || self.depth >= MAX_DEPTH {
            return None;
        }
        self.pos = end + 1;
        self.depth += 1;
        let first = self.items.len();
        let mut closed = false;
        loop {
            let at = self.items.len();
            let stopped = self.items_until(Stop::Argument);
            let argument = self.list(at);
            self.items.push(argument);
            match stopped {
                Some(',') => self.pos += 1,
                Some(_) => {
                    self.pos += 1;
                    closed = true;
                    break;
                }
                None => break,
            }
        }
        self.depth -= 1;
        if closed && self.items.len() - first == arity {
            return Some(self.applied(name, first));
        }
        Some(self.unapplied(start, end, first, closed))
    }

    /// The node of name `name` applied to the arguments on the stack from
    /// `first` on.
    fn applied(&mut self, name: &str, first: usize) -> SynId {
        if let Some(mark) = accent(name) {
            return self.node_of_items(Syn::Accent { mark }, first);
        }
        if let Some(notations) = enclosure(name) {
            return self.node_of_items(Syn::Enclosure { notations }, first);
        }
        match name {
            "sqrt" => {
                let index = self.empty();
                self.items.push(index);
                self.node_of_items(Syn::Root, first)
            }
            "root" => {
                // The index comes first in the text and last in the node.
                self.items.swap(first, first + 1);
                self.node_of_items(Syn::Root, first)
            }
            "binom" => self.node_of_items(Syn::Binomial, first),
            "stack" => self.node_of_items(
                Syn::Fraction {
                    line: FractionLine::None,
                },
                first,
            ),
            "overbrace" | "underbrace" => self.node_of_items(
                Syn::Brace {
                    below: name == "underbrace",
                },
                first,
            ),
            "over" => {
                let below = self.empty();
                self.items.insert(first + 1, below);
                self.node_of_items(Syn::UnderOver, first)
            }
            "under" => {
                let above = self.empty();
                self.items.push(above);
                self.node_of_items(Syn::UnderOver, first)
            }
            _ => self.node_of_items(Syn::UnderOver, first),
        }
    }

    /// The letters of a name whose arguments do not fit it, followed by
    /// the parentheses, the arguments and the commas between them as
    /// items, as one list.
    fn unapplied(&mut self, start: usize, end: usize, first: usize, closed: bool) -> SynId {
        // The arguments wait on the stack; the list is built after them.
        let arguments = self.items.len() - first;
        let at = self.items.len();
        let mut touching = false;
        self.push_letters(start, end, false, &mut touching);
        let open = self.syntax.add(Syn::Symbol {
            text: TextRef::input(end, end + 1),
        });
        self.items.push(open);
        for index in 0..arguments {
            if index > 0 {
                let comma = self.scratch_char(',');
                let comma = self.syntax.add(Syn::Symbol { text: comma });
                self.items.push(comma);
            }
            let argument = self.items.get(first + index).copied().unwrap_or(NONE);
            let mut child = self.syntax.first(argument);
            while child != NONE {
                let next = self.syntax.next(child);
                self.items.push(child);
                child = next;
            }
        }
        if closed {
            let close = self.scratch_char(')');
            let symbol = self.syntax.add(Syn::Symbol { text: close });
            self.items.push(symbol);
        }
        let list = self.list(at);
        self.items.truncate(first);
        list
    }

    /// Reads a bracket and what it holds onto the stack: the symbols of
    /// the brackets around their items, or a table when `;` stands among
    /// the items. When the bracket closed with its items standing as they
    /// are, returns the index of its opening bracket on the stack and
    /// whether the brackets are parentheses.
    fn bracket(&mut self, spaced: bool, touching: &mut bool) -> Option<(usize, bool)> {
        let open_start = self.pos;
        let open_char = self.bump()?;
        let open_text = TextRef::input(open_start, self.pos);
        let open = self.syntax.add(Syn::Symbol { text: open_text });
        self.push(open, spaced, touching);
        let content = self.items.len();
        self.depth += 1;
        let stopped = self.items_until(Stop::Bracket);
        self.depth -= 1;
        let close_start = self.pos;
        let close_text = stopped.map(|c| {
            self.pos += c.len_utf8();
            TextRef::input(close_start, self.pos)
        });
        if (close_text.is_some() || open_char == '{')
            && let Some(columns) = self.columns(content)
            && (close_text.is_some() || columns <= 2)
        {
            let close = close_text.unwrap_or(TextRef::EMPTY);
            let table = self.table(content, open_text, close);
            self.items.pop();
            self.items.push(table);
            *touching = true;
            return None;
        }
        let close = self.syntax.add(Syn::Symbol { text: close_text? });
        self.items.push(close);
        *touching = true;
        Some((content - 1, open_char == '(' && stopped == Some(')')))
    }

    /// The separator that item `id` is in a table, `;` between rows or
    /// `,` between cells, at bracket depth `depth`, which the brackets
    /// among the items change.
    fn separator(&self, id: SynId, depth: &mut u32) -> Option<char> {
        let Syn::Symbol { text } = self.syntax.kind(id) else {
            return None;
        };
        let mut chars = self.text(text).chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return None;
        };
        match c {
            ';' | ',' if *depth == 0 => Some(c),
            _ if tables::opens(c) => {
                *depth += 1;
                None
            }
            _ if tables::closes(c) => {
                *depth = depth.saturating_sub(1);
                None
            }
            _ => None,
        }
    }

    /// The number of cells in each row of the items from `content` on,
    /// split at `;` into rows and at `,` into cells outside the brackets
    /// among them: none unless there are several rows, each with
    /// something in it and the same number of cells.
    fn columns(&self, content: usize) -> Option<usize> {
        let mut depth = 0;
        let (mut rows, mut cells, mut columns, mut filled) = (1, 1, None, false);
        for &item in self.items.get(content..).unwrap_or_default() {
            match self.separator(item, &mut depth) {
                Some(';') => {
                    if !filled || columns.is_some_and(|columns| columns != cells) {
                        return None;
                    }
                    columns = Some(cells);
                    rows += 1;
                    cells = 1;
                    filled = false;
                }
                Some(_) => cells += 1,
                None => filled |= self.syntax.kind(item) != Syn::Space,
            }
        }
        (filled && rows > 1 && columns == Some(cells)).then_some(cells)
    }

    /// The items from `content` on as a table: rows split at `;` and
    /// cells at `,`, outside the brackets among them. Each row is a list
    /// of cells, each cell a list of items.
    fn table(&mut self, content: usize, open: TextRef, close: TextRef) -> SynId {
        let end = self.items.len();
        // The cells are built after the items, and each row of cells
        // after the rows before it.
        let mut depth = 0;
        let mut cell_start = content;
        let mut row_cells = end;
        for index in content..=end {
            let separator = match self.items.get(index) {
                Some(&item) if index < end => self.separator(item, &mut depth),
                _ => Some(';'),
            };
            let Some(separator) = separator else {
                continue;
            };
            let cell = self.syntax.node_of(
                Syn::List,
                self.items.get(cell_start..index).unwrap_or_default(),
            );
            self.items.push(cell);
            cell_start = index + 1;
            if separator == ';' {
                let row = self.list(row_cells);
                self.items.push(row);
                row_cells = self.items.len();
            }
        }
        let table = self.syntax.node_of(
            Syn::Table { open, close },
            self.items.get(end..).unwrap_or_default(),
        );
        self.items.truncate(content);
        table
    }

    /// Reads a run of digits with the `.` and `,` between two of them,
    /// and the sign before them, when one stands first, as a list of the
    /// sign and the number.
    fn number(&mut self) -> SynId {
        if self.peek().is_some_and(|c| !c.is_ascii_digit()) {
            let sign = self.symbol();
            let number = self.number();
            return self.syntax.node_of(Syn::List, &[sign, number]);
        }
        let start = self.pos;
        let mut end = start;
        let bytes = self.input.as_bytes();
        let digits = end;
        while let Some(&byte) = bytes.get(end) {
            let separator = matches!(byte, b'.' | b',')
                && end > digits
                && bytes.get(end + 1).is_some_and(u8::is_ascii_digit);
            if !byte.is_ascii_digit() && !separator {
                break;
            }
            end += 1;
        }
        self.pos = end;
        self.syntax.add(Syn::Number {
            text: TextRef::input(start, end),
        })
    }

    /// Reads one character with its marks, or a typed pair, as a symbol.
    fn symbol(&mut self) -> SynId {
        let rest = self.input.get(self.pos..).unwrap_or("");
        if let Some(&(pair, symbol)) = PAIRS.iter().find(|(pair, _)| rest.starts_with(pair)) {
            self.pos += pair.len();
            let text = self.scratch_char(symbol);
            return self.syntax.add(Syn::Symbol { text });
        }
        let start = self.pos;
        self.bump();
        while self.peek().is_some_and(is_mark) {
            self.bump();
        }
        self.syntax.add(Syn::Symbol {
            text: TextRef::input(start, self.pos),
        })
    }
}
