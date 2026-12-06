//! The tokens of content markup: `ci`, `cn` and `csymbol`, and the empty
//! elements of operators and constants written on their own.

use super::apply::bare_symbol;
use super::{OPERAND_LEVELS, child_of_kind};
use crate::read::mathml::lower::{At, Lowering, is_whitespace};
use crate::read::mathml::names::{Content, Name};
use crate::read::mathml::operators::{Notation, Operator, OperatorId};
use crate::read::mathml::parse::ItemData;
use crate::tables::is_left_out;
use crate::tree::{Class, FractionLine, Kind, Slot, TextRef, Token, Variant};
use crate::{FallbackCode, Recorded};

impl Lowering<'_> {
    /// A `ci` is read as an `mi`; presentation markup inside it is
    /// lowered as it stands.
    pub(super) fn identifier(&mut self, at: At) {
        if self.holds_elements(at.id) {
            self.row_node(at.id, at.depth, at.slot);
        } else {
            self.token(At {
                element: at.element.with_name(Name::Mi),
                ..at
            });
        }
    }

    /// A `csymbol` that names an operator of the table is written as
    /// that operator, and its own text is left out; any other is read as
    /// a `ci`.
    pub(super) fn symbol(&mut self, at: At) {
        match self.symbol_operator(at.id) {
            Some(operator) => {
                self.leave_out(at.id, "content-symbol");
                let row = self.open_content_row(at.slot);
                self.operator_alone(operator);
                self.close_content_row(row);
            }
            None => self.identifier(at),
        }
    }

    /// An empty element of an operator or a constant on its own, such as
    /// `<pi/>`, or `<sum/>` with limits as scripts. Content inside it is
    /// written after it.
    pub(super) fn bare_operator(&mut self, at: At, operator: OperatorId) {
        let row = self.open_content_row(at.slot);
        if let Some(operator) = operator.get() {
            self.operator_alone(operator);
        }
        let stray = self.operands_of(at.id);
        if stray.count(self) > 0 {
            self.child_count(at.element);
            self.list(stray, at.depth + OPERAND_LEVELS, "");
        }
        self.close_content_row(row);
    }

    /// Writes an operator without arguments: a constant as its
    /// identifier, a function as its name, any other as its symbol.
    fn operator_alone(&mut self, operator: &Operator) {
        match operator.notation {
            Notation::Constant(text) => self.put_identifier(text),
            Notation::Function { name, .. } => self.put_function_name(name),
            Notation::Exp | Notation::Log => self.put_function_name(bare_symbol(operator)),
            Notation::Derivative | Notation::Differential | Notation::PartialDerivative => {
                self.put_identifier(bare_symbol(operator));
            }
            Notation::Absent => {}
            Notation::Fenced(open, close) => {
                self.put_operator(open);
                self.put_operator(close);
            }
            _ => {
                let symbol = bare_symbol(operator);
                if !symbol.is_empty() {
                    self.put_operator(symbol);
                }
            }
        }
    }

    /// A `cn`: by its `type`, a number, a constant, a number in another
    /// base with the base as its subscript, or, with `sep` between its
    /// parts, a number in scientific notation, a fraction or a complex
    /// number.
    pub(super) fn number(&mut self, at: At) {
        if child_of_kind(self.document, at.id, Content::Sep).is_some() {
            self.number_parts(at);
            return;
        }
        if self.holds_elements(at.id) {
            self.row_node(at.id, at.depth, at.slot);
            return;
        }
        let kind = self.number_type(at.id);
        let as_token = if kind.as_str() == "constant" {
            Name::Mi
        } else {
            Name::Mn
        };
        let token = At {
            element: at.element.with_name(as_token),
            ..at
        };
        let Some(base) = self.number_base(at.id) else {
            self.token(token);
            return;
        };
        let script = self.tree.open(Kind::Script {
            right_pairs: 1,
            left_pairs: 0,
        });
        self.token(At {
            slot: Slot::Fixed,
            ..token
        });
        let digits = self.trimmed(base);
        let digits = self.drop_characters(digits, "dropped-characters", |_, c, _| is_left_out(c));
        self.leaf(Kind::Token(Token {
            class: Class::Number,
            text: digits,
            variant: Variant::Normal,
        }));
        self.tree.leaf(Kind::Row);
        self.tree.close(script);
    }

    /// A `cn` with parts separated by `sep`.
    fn number_parts(&mut self, at: At) {
        let first = self.number_part(at.id, 0);
        let second = self.number_part(at.id, 1);
        let extra = self.number_part(at.id, 2).is_some();
        let (Some(first), Some(second)) = (first, second) else {
            self.unknown(at, FallbackCode::ContentMarkup);
            return;
        };
        if extra || self.holds_elements_besides_sep(at.id) {
            self.unknown(at, FallbackCode::ContentMarkup);
            return;
        }
        let kind = self.number_type(at.id);
        let row = self.open_content_row(at.slot);
        match kind.as_str() {
            "e-notation" => {
                self.number_leaf(first);
                self.put_operator("\u{d7}");
                let script = self.tree.open(Kind::Script {
                    right_pairs: 1,
                    left_pairs: 0,
                });
                self.put_number("10");
                self.tree.leaf(Kind::Row);
                self.number_leaf(second);
                self.tree.close(script);
            }
            "rational" => {
                let fraction = self.tree.open(Kind::Fraction {
                    line: FractionLine::Normal,
                });
                self.number_leaf(first);
                self.number_leaf(second);
                self.tree.close(fraction);
            }
            "complex-cartesian" => {
                self.number_leaf(first);
                // A negative imaginary part is written after a minus.
                let text = self.texts().get(second);
                let magnitude = text
                    .strip_prefix('-')
                    .map(|rest| second.slice(text.len() - rest.len(), text.len()));
                if let Some(magnitude) = magnitude {
                    self.ledger.left_out("number-sign", '-');
                    self.put_operator("-");
                    self.number_leaf(magnitude);
                } else {
                    self.put_operator("+");
                    self.number_leaf(second);
                }
                self.put_identifier("i");
            }
            "complex-polar" => {
                self.number_leaf(first);
                let script = self.tree.open(Kind::Script {
                    right_pairs: 1,
                    left_pairs: 0,
                });
                self.put_identifier("e");
                self.tree.leaf(Kind::Row);
                let exponent = self.open_content_row(Slot::Fixed);
                self.put_identifier("i");
                self.number_leaf(second);
                self.close_content_row(exponent);
                self.tree.close(script);
            }
            _ => {
                self.fallbacks.push(Recorded {
                    code: FallbackCode::ContentMarkup,
                    detail: at.element.local_name,
                });
                self.number_leaf(first);
                self.put_operator(",");
                self.number_leaf(second);
            }
        }
        self.close_content_row(row);
    }

    fn number_leaf(&mut self, text: TextRef) {
        self.leaf(Kind::Token(Token {
            class: Class::Number,
            text,
            variant: Variant::Normal,
        }));
    }

    /// The text of part `index` of a `cn` whose parts `sep` separates,
    /// without surrounding whitespace, when that part is one piece of
    /// text that is not empty.
    fn number_part(&mut self, cn: u32, index: usize) -> Option<TextRef> {
        let document = self.document;
        let mut part = 0;
        let mut found = None;
        for child in document.children(cn) {
            match document.item(child) {
                Some(ItemData::Element(element)) if element.name == Name::Content(Content::Sep) => {
                    part += 1;
                }
                Some(ItemData::Text(text)) if part == index => {
                    let trimmed = self.trimmed(text.decoded);
                    if trimmed.start() == trimmed.end() {
                        continue;
                    }
                    if found.is_some() {
                        return None;
                    }
                    self.record_unknown_entities(text);
                    found = Some(
                        self.drop_characters(trimmed, "dropped-characters", |_, c, _| {
                            is_left_out(c)
                        }),
                    );
                }
                _ => {}
            }
        }
        found
    }

    /// Text without the whitespace around it.
    pub(super) fn trimmed(&self, text: TextRef) -> TextRef {
        let full = self.texts().get(text);
        let start = full.len() - full.trim_start_matches(is_whitespace).len();
        let end = full.trim_end_matches(is_whitespace).len().max(start);
        text.slice(start, end)
    }

    /// Whether an element holds other elements, as a `ci` with
    /// presentation markup does.
    fn holds_elements(&self, id: u32) -> bool {
        self.document
            .children(id)
            .any(|child| self.document.element(child).is_some())
    }

    fn holds_elements_besides_sep(&self, id: u32) -> bool {
        self.document.children(id).any(|child| {
            self.document
                .element(child)
                .is_some_and(|element| element.name != Name::Content(Content::Sep))
        })
    }
}
