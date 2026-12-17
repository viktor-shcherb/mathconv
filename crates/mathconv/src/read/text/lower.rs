//! Lowering: the text tree into the math tree.
//!
//! Rows come out flat, as the rule that flattens rows leaves them. The
//! brackets stay single operators, which the rule that pairs fences
//! pairs; only the brackets of a matrix, of cases and of `binom` make
//! fences here.

use super::syntax::{NONE, Syn, SynId, Syntax};
use crate::ledger::Ledger;
use crate::read::Build;
use crate::tables;
use crate::tree::{
    Align, Class, Column, Form, FractionLine, Kind, Line, NodeId, Notations, Operator,
    OperatorProperties, Slot, Stated, TableRole, TextRef, Texts, Token, Tree, UnderOver, Variant,
    append_text,
};

/// The width of the space between two items that would touch, in
/// eighteenths of an em: a space that the text output writes.
const SPACE: i32 = 6;

/// Lowers the text tree through `build`.
pub fn lower(input: &str, syntax: &Syntax, build: Build<'_>) {
    let Build {
        tree,
        scratch,
        fallbacks: _,
        ledger,
    } = build;
    let mut lowering = Lowering {
        input,
        syntax,
        tree,
        scratch,
        ledger,
    };
    lowering.node(syntax.root, Slot::Row);
}

struct Lowering<'a> {
    input: &'a str,
    syntax: &'a Syntax,
    tree: &'a mut Tree,
    scratch: &'a mut String,
    ledger: &'a mut Ledger,
}

impl crate::read::Accents for Lowering<'_> {
    fn tree(&mut self) -> &mut Tree {
        self.tree
    }

    fn text(&self, text: TextRef) -> &str {
        Lowering::text(self, text)
    }

    fn accent_mark(&mut self, text: TextRef) {
        self.mark(text, Form::Postfix);
    }
}

impl Lowering<'_> {
    fn text(&self, text: TextRef) -> &str {
        Texts {
            input: self.input,
            scratch: self.scratch,
        }
        .get(text)
    }

    /// Appends a node without children, entering the characters of a
    /// token in the ledger.
    fn leaf(&mut self, kind: Kind) -> NodeId {
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        if let Kind::Token(Token { text, .. }) = kind {
            self.ledger.enter(text, texts);
        }
        self.tree.text_leaf(kind, texts)
    }

    fn token(&mut self, class: Class, text: TextRef, variant: Variant) {
        self.leaf(Kind::Token(Token {
            class,
            text,
            variant,
        }));
    }

    fn scratch_text(&mut self, text: &str) -> TextRef {
        let start = self.scratch.len();
        self.scratch.push_str(text);
        TextRef::scratch(start, self.scratch.len())
    }

    /// Lowers node `id` into `slot`.
    fn node(&mut self, id: SynId, slot: Slot) {
        match self.syntax.kind(id) {
            Syn::List => self.list(id, slot),
            Syn::Letter { text } => crate::read::marked(self, text, slot, Self::letter),
            Syn::Word { text } => self.token(Class::Identifier, text, Variant::Normal),
            Syn::Number { text } => self.token(Class::Number, text, Variant::Normal),
            Syn::Symbol { text } => crate::read::marked(self, text, slot, Self::symbol),
            Syn::Function { text } => self.token(Class::FunctionName, text, Variant::Normal),
            Syn::Space => {
                self.leaf(Kind::Space { width: SPACE });
            }
            Syn::Degree { .. } => {
                crate::read::degree_sign(self.tree, self.input, self.scratch, self.ledger);
            }
            Syn::Script => {
                let script = self.tree.open(Kind::Script {
                    right_pairs: 1,
                    left_pairs: 0,
                });
                for child in self.syntax.children(id) {
                    self.node(child, Slot::Fixed);
                }
                self.tree.close(script);
            }
            Syn::Prescript => self.prescripted(id, 1, NONE),
            Syn::Fraction { line } => self.fixed(id, Kind::Fraction { line }),
            Syn::Binomial => {
                let fence = self.tree.open(Kind::Fence { stretchy: true });
                let open = self.scratch_text("(");
                self.delimiter(open, Form::Prefix);
                let row = self.tree.open(Kind::Row);
                self.fixed(
                    id,
                    Kind::Fraction {
                        line: FractionLine::None,
                    },
                );
                self.tree.close(row);
                let close = self.scratch_text(")");
                self.delimiter(close, Form::Postfix);
                self.tree.close(fence);
            }
            Syn::Root => self.fixed(id, Kind::Root),
            Syn::Accent { mark } => {
                let node = self.tree.open(Kind::UnderOver(UnderOver {
                    accent_below: false,
                    accent_above: true,
                }));
                self.node(self.syntax.first(id), Slot::Fixed);
                self.tree.leaf(Kind::Row);
                let mut buffer = [0; 4];
                let mark = self.scratch_text(mark.encode_utf8(&mut buffer));
                self.mark(mark, Form::Postfix);
                self.tree.close(node);
            }
            Syn::UnderOver => self.fixed(
                id,
                Kind::UnderOver(UnderOver {
                    accent_below: false,
                    accent_above: false,
                }),
            ),
            Syn::Brace { below } => {
                let node = self.tree.open(Kind::UnderOver(UnderOver {
                    accent_below: false,
                    accent_above: false,
                }));
                self.node(self.syntax.first(id), Slot::Fixed);
                let brace = self.scratch_text(if below { "\u{23df}" } else { "\u{23de}" });
                if below {
                    self.mark(brace, Form::Postfix);
                    self.tree.leaf(Kind::Row);
                } else {
                    self.tree.leaf(Kind::Row);
                    self.mark(brace, Form::Postfix);
                }
                self.tree.close(node);
            }
            Syn::Enclosure { notations } => {
                let node = self.tree.open(Kind::Enclosure {
                    notations: Notations::from_bits(notations),
                    names: TextRef::EMPTY,
                });
                self.node(self.syntax.first(id), Slot::Fixed);
                self.tree.close(node);
            }
            Syn::Table { open, close } => self.table(id, open, close),
        }
    }

    /// Lowers the children of `id` in the fixed places of a node of
    /// `kind`.
    fn fixed(&mut self, id: SynId, kind: Kind) {
        let node = self.tree.open(kind);
        for child in self.syntax.children(id) {
            self.node(child, Slot::Fixed);
        }
        self.tree.close(node);
    }

    /// Lowers a list: its items join the row around it in an item slot;
    /// elsewhere it is a row, or its one item in a fixed slot.
    fn list(&mut self, id: SynId, slot: Slot) {
        if slot == Slot::Item {
            self.items(id);
            return;
        }
        let row = self.tree.open(Kind::Row);
        self.items(id);
        self.tree.close(row);
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        self.tree.settle_forms(row, texts);
        if slot == Slot::Fixed && self.tree.has_one_child(row) {
            self.tree.unwrap(row);
        }
    }

    /// Lowers the items of a list as items of the node being built.
    /// Scripts on the left of an item and the scripts of that item make
    /// one script node.
    fn items(&mut self, id: SynId) {
        let mut child = self.syntax.first(id);
        while child != NONE {
            if self.syntax.kind(child) == Syn::Prescript {
                let mut count = 1;
                let mut base = self.syntax.next(child);
                while self.syntax.kind(base) == Syn::Prescript && base != NONE {
                    count += 1;
                    base = self.syntax.next(base);
                }
                if base != NONE && self.takes_prescripts(base) {
                    self.prescripted(child, count, base);
                    child = self.syntax.next(base);
                } else {
                    self.prescripted(child, count, NONE);
                    child = base;
                }
                continue;
            }
            self.node(child, Slot::Item);
            child = self.syntax.next(child);
        }
    }

    /// Whether an item takes scripts on its left: not an operator symbol,
    /// a space or scripts on an empty base.
    fn takes_prescripts(&self, id: SynId) -> bool {
        match self.syntax.kind(id) {
            Syn::Symbol { text } => !tables::is_operator_symbol(self.text(text)),
            Syn::Space | Syn::Prescript | Syn::Degree { .. } => false,
            Syn::Script => self.takes_prescripts(self.syntax.first(id)),
            Syn::List => self.syntax.first(id) != NONE,
            _ => true,
        }
    }

    /// Lowers the `count` pairs of scripts from `first` on as the scripts
    /// on the left of `base`, or of an empty base when `base` is none,
    /// with the scripts of `base` on its right.
    fn prescripted(&mut self, first: SynId, count: u32, base: SynId) {
        let node = self.tree.open(Kind::Script {
            right_pairs: 1,
            left_pairs: count,
        });
        if base == NONE {
            self.tree.leaf(Kind::Row);
            self.tree.leaf(Kind::Row);
            self.tree.leaf(Kind::Row);
        } else if self.syntax.kind(base) == Syn::Script {
            for child in self.syntax.children(base) {
                self.node(child, Slot::Fixed);
            }
        } else {
            self.node(base, Slot::Fixed);
            self.tree.leaf(Kind::Row);
            self.tree.leaf(Kind::Row);
        }
        let mut prescript = first;
        for _ in 0..count {
            for child in self.syntax.children(prescript) {
                self.node(child, Slot::Fixed);
            }
            prescript = self.syntax.next(prescript);
        }
        self.tree.close(node);
    }

    /// Lowers a letter: an identifier in italic, or in the style of a
    /// styled letter of Unicode, such as U+1D431 for a bold x.
    fn letter(&mut self, text: TextRef, _slot: Slot) {
        // A variation selector that picks the style of a script capital
        // stays with it; other invisible format characters are left out.
        let text = if self.text(text).chars().any(tables::is_left_out) {
            self.without_left_out(text, |previous, c| {
                tables::is_left_out(c)
                    && !previous.is_some_and(|letter| tables::is_script_style_selector(letter, c))
            })
        } else {
            text
        };
        let mut characters = self.text(text).chars();
        if let Some(styled) = characters.next()
            && let Some((plain, variant)) = tables::plain_letter(styled)
        {
            // Variation selector 2 after a script capital picks the
            // roundhand style.
            let selector = characters
                .clone()
                .next()
                .filter(|&c| tables::is_script_style_selector(styled, c));
            if selector.is_some() {
                characters.next();
            }
            if !characters.all(tables::is_combining) {
                self.token(Class::Identifier, text, Variant::Italic);
                return;
            }
            let variant = if selector == Some(tables::ROUNDHAND) {
                Variant::Roundhand
            } else {
                variant
            };
            let start = self.scratch.len();
            self.scratch.push(plain);
            let skipped = styled.len_utf8() + selector.map_or(0, char::len_utf8);
            let rest = text.slice(skipped, text.end() - text.start());
            append_text(self.scratch, self.input, rest);
            let text = TextRef::scratch(start, self.scratch.len());
            self.token(Class::Identifier, text, variant);
            return;
        }
        self.token(Class::Identifier, text, Variant::Italic);
    }

    /// Lowers a symbol: a character of the operator dictionary or a prime
    /// is an operator, anything else an identifier. Control characters
    /// and invisible format characters are left out.
    fn symbol(&mut self, text: TextRef, slot: Slot) {
        let characters = self.text(text);
        // Invisible operators among other characters are noise, as the
        // other readers read them.
        let noise = characters.chars().nth(1).is_some()
            && !tables::is_invisible_operator(characters)
            && characters
                .chars()
                .any(|c| matches!(c, '\u{2061}'..='\u{2064}'));
        if noise || characters.chars().any(tables::is_left_out) {
            let left_out = if noise {
                tables::is_left_out_of_text
            } else {
                tables::is_left_out
            };
            let kept = self.without_left_out(text, |_, c| left_out(c));
            if kept.start() == kept.end() {
                if slot != Slot::Item {
                    self.tree.leaf(Kind::Row);
                }
                return;
            }
            self.symbol(kept, slot);
            return;
        }
        let prime = characters
            .chars()
            .all(|character| crate::write::prime_count(character) > 0);
        if !tables::is_operator_symbol(characters) && !prime {
            let variant = if characters.chars().nth(1).is_none() {
                Variant::Italic
            } else {
                Variant::Normal
            };
            self.token(Class::Identifier, text, variant);
            return;
        }
        let mut operator = tables::dictionary_operator(characters, Form::Infix);
        operator.properties.set(OperatorProperties::STRETCHY, false);
        self.token(Class::Operator(operator), text, Variant::Normal);
    }

    /// Copies the characters of `text` that reach the output to the
    /// scratch buffer and records those that are `left_out`, given the
    /// character before them, as left out.
    fn without_left_out(
        &mut self,
        text: TextRef,
        left_out: impl Fn(Option<char>, char) -> bool,
    ) -> TextRef {
        let start = self.scratch.len();
        let mut offset = 0;
        let mut previous = None;
        while let Some(character) = self
            .text(text)
            .get(offset..)
            .and_then(|rest| rest.chars().next())
        {
            offset += character.len_utf8();
            if left_out(previous, character) {
                self.ledger.left_out("dropped-characters", character);
            } else {
                self.scratch.push(character);
            }
            previous = Some(character);
        }
        TextRef::scratch(start, self.scratch.len())
    }

    /// Lowers the mark of an accent or a brace: an operator with the
    /// accent property.
    fn mark(&mut self, text: TextRef, form: Form) {
        let mut operator = tables::dictionary_operator(self.text(text), form);
        operator.properties.set(OperatorProperties::ACCENT, true);
        self.token(Class::Operator(operator), text, Variant::Normal);
    }

    /// Lowers a delimiter of a fence that this reader makes.
    fn delimiter(&mut self, text: TextRef, form: Form) {
        let operator = Operator {
            form,
            properties: OperatorProperties::STRETCHY.union(OperatorProperties::FENCE),
            space_before: 0,
            space_after: 0,
            stated: Stated::NONE,
            size: 0,
        };
        self.token(Class::Operator(operator), text, Variant::Normal);
    }

    /// Lowers a matrix in its brackets, or cases after an opening brace
    /// with no closing one: a fence around a table whose rows have the
    /// same number of cells, the missing ones empty.
    fn table(&mut self, id: SynId, open: TextRef, close: TextRef) {
        let syntax = self.syntax;
        let width = syntax
            .children(id)
            .map(|row| syntax.children(row).count())
            .max()
            .unwrap_or(0);
        let cases = close.start() == close.end();
        let fence = self.tree.open(Kind::Fence { stretchy: true });
        self.delimiter(open, Form::Prefix);
        let content = self.tree.open(Kind::Row);
        let align = if cases { Align::Left } else { Align::Center };
        let layout = self.tree.add_layout(
            (0..width).map(|_| Column {
                align,
                line_after: Line::None,
            }),
            [],
        );
        let table = self.tree.open(Kind::Table {
            role: TableRole::Matrix,
            layout,
            labelled: false,
        });
        for row in syntax.children(id) {
            let mut cells = syntax.children(row);
            for _ in 0..width {
                let cell = self.tree.open(Kind::Row);
                if let Some(content) = cells.next() {
                    self.items(content);
                }
                self.tree.close(cell);
                let texts = Texts {
                    input: self.input,
                    scratch: self.scratch,
                };
                self.tree.settle_forms(cell, texts);
            }
        }
        self.tree.close(table);
        self.tree.close(content);
        self.delimiter(close, Form::Postfix);
        self.tree.close(fence);
    }
}
