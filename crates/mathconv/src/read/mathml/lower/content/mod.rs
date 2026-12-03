//! Content markup: `apply` with the operators of the operator table, the
//! tokens `ci`, `cn`, `csymbol` and `cs`, and the constructors such as
//! `interval`, `piecewise` and `lambda`.
//!
//! Content markup says what a formula means; lowering writes it in the
//! notation of hand-written mathematics, out of the node kinds that
//! presentation markup lowers to, so that the later stages need no
//! knowledge of it. The operator table in `operators.rs` gives each
//! operator its notation and its binding. Lowering puts an argument in
//! parentheses where it binds more loosely than its place requires, and
//! nowhere else.
//!
//! Lowering an argument nests it [`OPERAND_LEVELS`] levels deeper than
//! its `apply`, because an argument may sit in a fence in a script of the
//! node of its operator. The depth limit thus also bounds the math tree.

mod apply;
mod binding;
mod calculus;
mod constructors;
mod tokens;

use super::{At, Lowering, OpenRow};
use crate::read::mathml::names::{Content, Name};
use crate::read::mathml::operators::Binding;
use crate::read::mathml::parse::{Document, Element, ItemData};
use crate::tables;
use crate::tree::{Class, Form, Kind, Slot, TextRef, Texts, Token, Variant};
use crate::{FallbackCode, Recorded};

/// The depth an argument of content markup is lowered at, below the
/// depth of the element it belongs to.
const OPERAND_LEVELS: u32 = 3;

/// Where an argument stands: how tightly it must bind to stand there
/// without parentheses.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// The loosest binding that stands here without parentheses.
    binding: Binding,
    /// Whether an argument that starts with a sign stands here, as the
    /// first term of a sum does, and a later term does not.
    sign: bool,
    /// What follows in a product, which an argument that extends to the
    /// right would run into.
    trailing: Trailing,
}

impl Place {
    /// A place where anything stands: a fraction, a script, a cell.
    const OPEN: Place = Place::at(Binding::LOWEST);

    const fn at(binding: Binding) -> Place {
        Place {
            binding,
            sign: true,
            trailing: Trailing::Nothing,
        }
    }

    const fn without_sign(binding: Binding) -> Place {
        Place {
            binding,
            sign: false,
            trailing: Trailing::Nothing,
        }
    }
}

/// What follows an argument in a product.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Trailing {
    /// Nothing: it is the last factor, or no factor at all.
    #[default]
    Nothing,
    /// A factor that starts with a function name or another command,
    /// which a function written without parentheses does not run into:
    /// `\sin x \cos x`.
    Command,
    /// Any other factor.
    Factor,
}

impl Lowering<'_> {
    /// Lowers a content markup element.
    pub(super) fn content(&mut self, at: At, content: Content) {
        match content {
            Content::Apply | Content::Bind | Content::Reln => self.apply(at),
            Content::Ci => self.identifier(at),
            Content::Cn => self.number(at),
            Content::Csymbol => self.symbol(at),
            Content::Cs => self.token(At {
                element: at.element.with_name(Name::Ms),
                ..at
            }),
            Content::Operator(operator) => self.bare_operator(at, operator),
            Content::Fn => match self.first_operand(at.id) {
                Some(inner) => self.argument(inner, at.depth + 1, at.slot, Place::OPEN),
                None => self.empty_row(at.slot),
            },
            Content::Cerror => self.content_error(at),
            Content::Interval => self.interval(at),
            Content::Set => self.collection(at, "{", "}"),
            Content::List => self.collection(at, "(", ")"),
            Content::Vector => self.vector(at),
            Content::Matrix | Content::MatrixRow => self.matrix(at),
            Content::Piecewise => self.piecewise(at),
            Content::Lambda => self.lambda(at),
            Content::Bvar
            | Content::LowLimit
            | Content::UpLimit
            | Content::Degree
            | Content::LogBase
            | Content::MomentAbout
            | Content::Condition
            | Content::DomainOfApplication
            | Content::Piece
            | Content::Otherwise
            | Content::Sep
            | Content::Share
            | Content::Declare
            | Content::Cbytes => self.unknown(at, FallbackCode::ContentMarkup),
        }
    }

    /// Lowers an argument into `slot`, in parentheses when it binds more
    /// loosely than `place` requires. Loose text is a row of tokens.
    fn argument(&mut self, id: u32, depth: u32, slot: Slot, place: Place) {
        if !matches!(self.document.item(id), Some(ItemData::Element(_))) {
            self.operand(id, depth, slot);
            return;
        }
        if self.needs_parentheses(id, place) {
            self.fenced_by(slot, "(", ")", |this| {
                this.element(id, depth, crate::tree::Position::ALONE, Slot::Item);
            });
        } else {
            self.trailing = place.trailing;
            self.element(id, depth, crate::tree::Position::ALONE, slot);
            self.trailing = Trailing::Nothing;
        }
    }

    /// Lowers `content` between two delimiters into `slot`.
    fn fenced_by(&mut self, slot: Slot, open: &str, close: &str, content: impl FnOnce(&mut Self)) {
        let row = (slot == Slot::Item).then(|| self.open_row(Kind::Row, slot));
        let fence = self.tree.open(Kind::Fence { stretchy: true });
        let open = self.scratch_text(open);
        self.delimiter(open, Form::Prefix);
        let inner = self.open_row(Kind::Row, Slot::Row);
        content(self);
        self.close_content_row(inner);
        let close = self.scratch_text(close);
        self.delimiter(close, Form::Postfix);
        self.tree.close(fence);
        if let Some(row) = row {
            self.close_row(row);
        }
    }

    /// Lowers `items` between delimiters, separated by commas.
    fn fenced_list(&mut self, slot: Slot, open: &str, close: &str, items: Operands, depth: u32) {
        self.fenced_by(slot, open, close, |this| {
            this.list(items, depth, ",");
        });
    }

    /// Lowers `items` as items of the row being built, with `separator`
    /// between them; none when it is empty.
    fn list(&mut self, mut items: Operands, depth: u32, separator: &str) {
        let mut first = true;
        while let Some(item) = items.next(self) {
            if !first && !separator.is_empty() {
                self.put_operator(separator);
            }
            first = false;
            self.argument(item, depth, Slot::Item, Place::OPEN);
        }
    }

    /// Starts a row of content markup in `slot`.
    fn open_content_row(&mut self, slot: Slot) -> OpenRow {
        self.open_row(Kind::Row, slot)
    }

    /// Ends a row of content markup. Its operators were made in infix
    /// form; they take the forms of their positions as the row closes,
    /// as in a row that other rows joined.
    fn close_content_row(&mut self, row: OpenRow) {
        self.spliced = true;
        self.close_row(row);
    }

    /// Text that lowering writes, copied to the scratch buffer.
    fn scratch_text(&mut self, text: &str) -> TextRef {
        let start = self.scratch.len();
        self.scratch.push_str(text);
        TextRef::scratch(start, self.scratch.len())
    }

    /// Appends an operator token. A symbol of letters, such as `mod`, is
    /// a function name.
    fn put_operator(&mut self, symbol: &str) {
        if symbol.bytes().all(|b| b.is_ascii_alphabetic()) {
            self.put_function_name(symbol);
            return;
        }
        let operator = tables::dictionary_operator(symbol, Form::Infix);
        let text = self.scratch_text(symbol);
        self.leaf(Kind::Token(Token {
            class: Class::Operator(operator),
            text,
            variant: Variant::Normal,
        }));
    }

    /// Appends an identifier: italic when it is one character, upright
    /// otherwise. A styled letter, such as `ℝ`, is its plain letter in
    /// its variant.
    fn put_identifier(&mut self, name: &str) {
        let mut characters = name.chars();
        let single = characters.next().filter(|_| characters.next().is_none());
        let (text, variant) = match single.and_then(tables::plain_letter) {
            Some((plain, variant)) => {
                let mut buffer = [0; 4];
                (self.scratch_text(plain.encode_utf8(&mut buffer)), variant)
            }
            None if single.is_some() => (self.scratch_text(name), Variant::Italic),
            None => (self.scratch_text(name), Variant::Normal),
        };
        self.leaf(Kind::Token(Token {
            class: Class::Identifier,
            text,
            variant,
        }));
    }

    /// Appends a function name. A name that is not a word of ASCII
    /// letters, such as `σ`, is an identifier.
    fn put_function_name(&mut self, name: &str) {
        if name.len() < 2 || !name.bytes().all(|b| b.is_ascii_alphabetic()) {
            self.put_identifier(name);
            return;
        }
        let text = self.scratch_text(name);
        self.leaf(Kind::Token(Token {
            class: Class::FunctionName,
            text,
            variant: Variant::Normal,
        }));
    }

    fn put_number(&mut self, digits: &str) {
        let text = self.scratch_text(digits);
        self.leaf(Kind::Token(Token {
            class: Class::Number,
            text,
            variant: Variant::Normal,
        }));
    }

    fn put_text(&mut self, words: &str) {
        let text = self.scratch_text(words);
        self.leaf(Kind::Text {
            text,
            variant: Variant::Normal,
        });
    }

    /// Records that a content element has too few or too many arguments,
    /// or content where it takes none.
    fn child_count(&mut self, element: Element) {
        self.fallbacks.push(Recorded {
            code: FallbackCode::ChildCount,
            detail: element.local_name,
        });
    }

    /// The arguments of an element: its elements and its text that is
    /// not whitespace, without qualifiers.
    fn operands_of(&self, id: u32) -> Operands {
        Operands {
            next: id.saturating_add(1),
            end: self.document.end(id),
        }
    }

    fn first_operand(&self, id: u32) -> Option<u32> {
        self.operands_of(id).next(self)
    }

    /// Lowers the expression a qualifier holds, its first argument, into
    /// `slot`; an empty row when it holds none.
    fn qualifier_content(&mut self, qualifier: Option<u32>, depth: u32, slot: Slot) {
        match qualifier.and_then(|q| self.first_operand(q)) {
            Some(held) => self.argument(held, depth, slot, Place::OPEN),
            None => self.empty_row(slot),
        }
    }

    /// Lowers a `cerror`: the arguments after the symbol that names the
    /// error, as the content of an error.
    fn content_error(&mut self, at: At) {
        self.fallbacks.push(Recorded {
            code: FallbackCode::ErrorElement,
            detail: at.element.local_name,
        });
        let mut rest = self.operands_of(at.id);
        let mut peek = rest;
        if let Some(first) = peek.next(self)
            && content_of(self.document, first) == Some(Content::Csymbol)
        {
            rest = peek;
            self.leave_out(first, "error-symbol");
        }
        let row = self.open_content_row(at.slot);
        self.list(rest, at.depth + OPERAND_LEVELS, "");
        self.close_content_row(row);
    }

    /// Records the characters of an element that lowering leaves out,
    /// such as the text of a `csymbol` that is written as a symbol.
    fn leave_out(&mut self, id: u32, step: &'static str) {
        let document = self.document;
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        for text in document.texts_inside(id) {
            for character in texts.get(text.decoded).chars() {
                if !character.is_whitespace() {
                    self.ledger.left_out(step, character);
                }
            }
        }
    }
}

/// A cursor over the arguments of an element. It borrows the lowering
/// only while it finds the next one, so that each can be lowered in turn.
#[derive(Clone, Copy, Debug)]
struct Operands {
    next: u32,
    end: u32,
}

impl Operands {
    fn next(&mut self, lowering: &Lowering) -> Option<u32> {
        while self.next < self.end {
            let item = self.next;
            self.next = lowering.document.end(item).max(item.saturating_add(1));
            if lowering.is_operand(item) && !is_qualifier(lowering.document, item) {
                return Some(item);
            }
        }
        None
    }

    fn count(mut self, lowering: &Lowering) -> usize {
        let mut count = 0;
        while self.next(lowering).is_some() {
            count += 1;
        }
        count
    }

    /// The last argument.
    fn last(mut self, lowering: &Lowering) -> Option<u32> {
        let mut last = None;
        while let Some(item) = self.next(lowering) {
            last = Some(item);
        }
        last
    }
}

/// The content element of an item, if it is one.
fn content_of(document: &Document, id: u32) -> Option<Content> {
    match document.element(id)?.name {
        Name::Content(content) => Some(content),
        _ => None,
    }
}

/// Whether an item is a qualifier, such as `bvar` or `lowlimit`.
fn is_qualifier(document: &Document, id: u32) -> bool {
    matches!(
        content_of(document, id),
        Some(
            Content::Bvar
                | Content::LowLimit
                | Content::UpLimit
                | Content::Degree
                | Content::LogBase
                | Content::MomentAbout
                | Content::Condition
                | Content::DomainOfApplication
        )
    )
}

/// The first child of `id` that is the qualifier or element `which`.
fn child_of_kind(document: &Document, id: u32, which: Content) -> Option<u32> {
    document
        .children(id)
        .find(|&child| content_of(document, child) == Some(which))
}

/// The bound variables of an element: its `bvar` children.
fn bound_variables(document: &Document, id: u32) -> impl Iterator<Item = u32> + '_ {
    document
        .children(id)
        .filter(move |&child| content_of(document, child) == Some(Content::Bvar))
}
