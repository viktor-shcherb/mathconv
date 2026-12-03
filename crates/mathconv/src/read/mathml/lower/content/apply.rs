//! `apply`: an operator of the operator table, an operator character or
//! any other function, applied to its arguments.

use super::binding::{Edge, Head, HeadKind, runs_together, takes_bounds};
use super::{OPERAND_LEVELS, Operands, Place, Trailing, child_of_kind, content_of};
use crate::read::mathml::lower::{At, Lowering};
use crate::read::mathml::names::Content;
use crate::read::mathml::operators::{Binding, Chain, Limits, Notation, Operator};
use crate::tree::{Class, FractionLine, Kind, Slot, TextRef, Token, UnderOver, Variant};

impl Lowering<'_> {
    /// Lowers an `apply`, a `bind` or a `reln`.
    pub(super) fn apply(&mut self, at: At) {
        let trailing = std::mem::take(&mut self.trailing);
        let (head, arguments) = self.head(at.id);
        let depth = at.depth + OPERAND_LEVELS;
        let row = self.open_content_row(at.slot);
        let mut takes = Takes::Bounds;
        match head {
            Head::Missing => {
                self.child_count(at.element);
                takes = Takes::Nothing;
            }
            Head::Operator(head, operator) => {
                takes = self.operation(at, head, operator, arguments, depth, trailing);
            }
            Head::Symbol(symbol) => {
                takes = Takes::Nothing;
                self.symbol_application(at.id, symbol, arguments, depth);
            }
            Head::Expression(head) => {
                if self.has_bounds(at.id) {
                    self.large_operator(at.id, depth, Limits::Equals, arguments, |this| {
                        this.argument(head, depth, Slot::Fixed, Place::at(Binding::SCRIPT));
                    });
                } else {
                    takes = Takes::Nothing;
                    self.application(head, arguments, depth, trailing);
                }
            }
        }
        self.stray_qualifiers(at.id, depth, takes);
        self.close_content_row(row);
    }

    /// Lowers the qualifiers of an `apply` that its notation does not
    /// take, as unknown content.
    fn stray_qualifiers(&mut self, apply: u32, depth: u32, takes: Takes) {
        let document = self.document;
        for child in document.children(apply) {
            let stray = match content_of(document, child) {
                Some(
                    Content::Bvar
                    | Content::LowLimit
                    | Content::UpLimit
                    | Content::Condition
                    | Content::DomainOfApplication,
                ) => takes == Takes::Nothing,
                Some(Content::Degree) => takes != Takes::Degree,
                Some(Content::LogBase) => takes != Takes::LogBase,
                Some(Content::MomentAbout) => true,
                _ => false,
            };
            if stray {
                self.element(child, depth, crate::tree::Position::ALONE, Slot::Item);
            }
        }
    }

    /// Lowers an operator of the table applied to its arguments, into
    /// the row being built. Returns the qualifiers it takes.
    #[allow(
        clippy::too_many_lines,
        reason = "one arm per notation of the operator table"
    )]
    fn operation(
        &mut self,
        at: At,
        head: u32,
        operator: &'static Operator,
        arguments: Operands,
        depth: u32,
        trailing: Trailing,
    ) -> Takes {
        let count = arguments.count(self);
        let notation = operator.notation;
        let head_element = self.document.element(head).unwrap_or(at.element);
        if self.has_bounds(at.id) && !takes_bounds(notation) {
            let symbol = bare_symbol(operator);
            self.large_operator(at.id, depth, Limits::Equals, arguments, |this| {
                this.put_operator(symbol);
            });
            return Takes::Bounds;
        }
        // A root may take its index as a second argument, and a partial
        // derivative its list of indices as a first.
        let second_argument = match notation {
            Notation::Root => count == 2,
            Notation::PartialDerivative => self.index_list(arguments).is_some(),
            _ => false,
        };
        if !operator.arity.accepts(count) && !second_argument && notation != Notation::Minus {
            self.child_count(head_element);
        }
        match notation {
            Notation::Constant(text) => {
                self.put_identifier(text);
                if count > 0 {
                    self.fenced_list(Slot::Item, "(", ")", arguments, depth);
                }
            }
            Notation::Infix {
                symbol,
                binding,
                chain,
                big,
            } => {
                if let Some(big) = big
                    && self.has_bounds(at.id)
                {
                    self.large_operator(at.id, depth, Limits::Equals, arguments, |this| {
                        this.put_operator(big);
                    });
                } else if self.is_shared_chain(arguments) {
                    self.shared_chain(arguments, depth);
                } else {
                    self.infix(symbol, binding, chain, arguments, depth, false);
                }
            }
            Notation::Product => self.product(arguments, depth),
            Notation::Minus => {
                if !operator.arity.accepts(count) {
                    self.child_count(head_element);
                }
                if count == 1 {
                    self.put_operator("-");
                    let mut only = arguments;
                    if let Some(argument) = only.next(self) {
                        self.argument(
                            argument,
                            depth,
                            Slot::Item,
                            Place::without_sign(Binding::SIGN.tighter()),
                        );
                    }
                } else {
                    self.difference(arguments, depth);
                }
            }
            Notation::Prefix { symbol, binding } => {
                self.put_operator(symbol);
                self.juxtaposed(arguments, depth, Place::without_sign(binding.tighter()));
            }
            Notation::Postfix(symbol) => {
                self.juxtaposed(arguments, depth, Place::at(Binding::ATOM));
                self.put_operator(symbol);
            }
            Notation::Function { name, limits } => {
                if self.has_bounds(at.id) {
                    self.large_operator(at.id, depth, limits, arguments, |this| {
                        this.put_function_name(name);
                    });
                } else {
                    self.put_function_name(name);
                    self.function_arguments(operator, arguments, depth, trailing);
                }
            }
            Notation::Log => {
                let base = child_of_kind(self.document, at.id, Content::LogBase);
                if base.is_some() {
                    self.scripted(
                        |this| this.put_function_name("log"),
                        |this| this.qualifier_content(base, depth, Slot::Fixed),
                        |this| this.empty_row(Slot::Fixed),
                    );
                } else {
                    self.put_function_name("log");
                }
                self.function_arguments(operator, arguments, depth, trailing);
                return Takes::LogBase;
            }
            Notation::Fraction => {
                let mut rest = arguments;
                let numerator = rest.next(self);
                let denominator = rest.next(self);
                let fraction = self.tree.open(Kind::Fraction {
                    line: FractionLine::Normal,
                });
                self.optional_argument(numerator, depth, Place::OPEN);
                self.optional_argument(denominator, depth, Place::OPEN);
                self.tree.close(fraction);
                self.juxtaposed(rest, depth, Place::OPEN);
            }
            Notation::Power | Notation::Superscript => {
                let mut rest = arguments;
                let base = rest.next(self);
                let exponent = rest.next(self);
                self.scripted_base(base, None, exponent, depth);
                self.juxtaposed(rest, depth, Place::OPEN);
            }
            Notation::Subscript => {
                let mut rest = arguments;
                let base = rest.next(self);
                let script = rest.next(self);
                self.scripted_base(base, script, None, depth);
                self.juxtaposed(rest, depth, Place::OPEN);
            }
            Notation::Mark(mark) => {
                let mut rest = arguments;
                let base = rest.next(self);
                self.scripted(
                    |this| this.optional_argument(base, depth, Place::at(Binding::ATOM)),
                    |this| this.empty_row(Slot::Fixed),
                    |this| {
                        let row = this.open_content_row(Slot::Fixed);
                        match mark.strip_prefix('-') {
                            Some(digits) => {
                                this.put_operator("-");
                                this.put_number(digits);
                            }
                            None => this.put_identifier(mark),
                        }
                        this.close_content_row(row);
                    },
                );
                self.juxtaposed(rest, depth, Place::OPEN);
            }
            Notation::Selector => {
                let mut rest = arguments;
                let base = rest.next(self);
                self.scripted(
                    |this| this.optional_argument(base, depth, Place::at(Binding::ATOM)),
                    |this| {
                        let row = this.open_content_row(Slot::Fixed);
                        this.list(rest, depth, ",");
                        this.close_content_row(row);
                    },
                    |this| this.empty_row(Slot::Fixed),
                );
            }
            Notation::Root => {
                let mut rest = arguments;
                let radicand = rest.next(self);
                let degree = child_of_kind(self.document, at.id, Content::Degree)
                    .and_then(|degree| self.first_operand(degree))
                    .or_else(|| rest.next(self));
                let root = self.tree.open(Kind::Root);
                self.optional_argument(radicand, depth, Place::OPEN);
                match degree {
                    Some(index) if self.plain_text(index) != Some("2") => {
                        self.argument(index, depth, Slot::Fixed, Place::OPEN);
                    }
                    _ => self.empty_row(Slot::Fixed),
                }
                self.tree.close(root);
                self.juxtaposed(rest, depth, Place::OPEN);
                return Takes::Degree;
            }
            Notation::Exp => {
                let mut rest = arguments;
                let exponent = rest.next(self);
                self.scripted(
                    |this| this.put_identifier("e"),
                    |this| this.empty_row(Slot::Fixed),
                    |this| this.optional_argument(exponent, depth, Place::OPEN),
                );
                self.juxtaposed(rest, depth, Place::OPEN);
            }
            Notation::Fenced(open, close) => {
                self.fenced_list(Slot::Item, open, close, arguments, depth);
            }
            Notation::Overline => {
                let node = self.tree.open(Kind::UnderOver(UnderOver {
                    accent_below: false,
                    accent_above: true,
                }));
                let content = self.open_content_row(Slot::Fixed);
                self.list(arguments, depth, ",");
                self.close_content_row(content);
                self.empty_row(Slot::Fixed);
                self.put_operator("\u{af}");
                self.tree.close(node);
            }
            Notation::Quotient => {
                let mut rest = arguments;
                let numerator = rest.next(self);
                let denominator = rest.next(self);
                self.fenced_by(Slot::Item, "\u{230a}", "\u{230b}", |this| {
                    let fraction = this.tree.open(Kind::Fraction {
                        line: FractionLine::Normal,
                    });
                    this.optional_argument(numerator, depth, Place::OPEN);
                    this.optional_argument(denominator, depth, Place::OPEN);
                    this.tree.close(fraction);
                    this.juxtaposed(rest, depth, Place::OPEN);
                });
            }
            Notation::Binomial => {
                let mut rest = arguments;
                let top = rest.next(self);
                let bottom = rest.next(self);
                self.fenced_by(Slot::Item, "(", ")", |this| {
                    let fraction = this.tree.open(Kind::Fraction {
                        line: FractionLine::None,
                    });
                    this.optional_argument(top, depth, Place::OPEN);
                    this.optional_argument(bottom, depth, Place::OPEN);
                    this.tree.close(fraction);
                    this.juxtaposed(rest, depth, Place::OPEN);
                });
            }
            Notation::SetBuilder => {
                let mut rest = arguments;
                let element = rest.next(self);
                let condition = rest.next(self);
                self.fenced_by(Slot::Item, "{", "}", |this| {
                    this.optional_item(element, depth);
                    this.put_operator("|");
                    this.optional_item(condition, depth);
                    this.juxtaposed(rest, depth, Place::OPEN);
                });
            }
            Notation::Differential => {
                self.put_identifier("d");
                self.juxtaposed(arguments, depth, Place::at(Binding::ATOM));
            }
            Notation::Sequence(separator) => self.list(arguments, depth, separator),
            Notation::Absent => self.juxtaposed(arguments, depth, Place::OPEN),
            Notation::BigOperator { symbol, limits } => {
                self.large_operator(at.id, depth, limits, arguments, |this| {
                    this.put_operator(symbol);
                });
            }
            Notation::Derivative => return self.derivative(at.id, arguments, depth),
            Notation::PartialDerivative => {
                return self.partial_derivative(at.id, arguments, depth);
            }
            Notation::Quantifier(symbol) => self.quantifier(at.id, symbol, arguments, depth),
        }
        Takes::Bounds
    }

    /// Writes the arguments between `symbol`. One argument follows the
    /// symbol; with `skip_first`, the first argument is left out and each
    /// other one follows the symbol, which continues a chain.
    fn infix(
        &mut self,
        symbol: &str,
        binding: Binding,
        chain: Chain,
        mut arguments: Operands,
        depth: u32,
        skip_first: bool,
    ) {
        let count = arguments.count(self);
        let tight = match chain {
            Chain::Associative => binding,
            Chain::Strict => binding.tighter(),
        };
        if count <= 1 {
            self.put_operator(symbol);
            self.juxtaposed(arguments, depth, Place::without_sign(binding.tighter()));
            return;
        }
        let later = Place {
            binding: tight,
            sign: binding <= Binding::RELATION,
            trailing: Trailing::Nothing,
        };
        let mut index = 0;
        while let Some(argument) = arguments.next(self) {
            if index > 0 {
                self.put_operator(symbol);
            }
            if index > 0 || !skip_first {
                let place = if index == 0 { Place::at(tight) } else { later };
                self.argument(argument, depth, Slot::Item, place);
            }
            index += 1;
        }
    }

    /// Writes a difference: the first term as in a sum, each later one
    /// in parentheses when it is a sum, a difference or a signed term:
    /// `a + b - (c - d)`.
    fn difference(&mut self, mut arguments: Operands, depth: u32) {
        let mut first = true;
        while let Some(argument) = arguments.next(self) {
            let place = if first {
                Place::at(Binding::ADDITIVE)
            } else {
                self.put_operator("-");
                Place::without_sign(Binding::ADDITIVE.tighter())
            };
            first = false;
            self.argument(argument, depth, Slot::Item, place);
        }
        if first {
            self.put_operator("-");
        }
    }

    /// Writes a chain of relations, each after the first sharing its
    /// left side with the one before: `a = b = c`.
    fn shared_chain(&mut self, mut arguments: Operands, depth: u32) {
        let mut first = true;
        while let Some(argument) = arguments.next(self) {
            if first {
                self.argument(argument, depth, Slot::Item, Place::at(Binding::RELATION));
                first = false;
                continue;
            }
            let (head, rest) = self.head(argument);
            let inner = depth + OPERAND_LEVELS;
            match head {
                Head::Operator(_, operator) => match operator.notation {
                    Notation::Infix {
                        symbol,
                        binding,
                        chain,
                        ..
                    } => self.infix(symbol, binding, chain, rest, inner, true),
                    _ => self.argument(argument, depth, Slot::Item, Place::OPEN),
                },
                Head::Symbol(symbol) => {
                    let binding = self.symbol_binding(argument);
                    self.symbol_infix(symbol, binding, rest, inner, true);
                }
                _ => self.argument(argument, depth, Slot::Item, Place::OPEN),
            }
        }
    }

    /// Writes a product: its factors, nested products included, side by
    /// side, or all separated by `⋅` when any two neighbours would run
    /// together side by side.
    fn product(&mut self, arguments: Operands, depth: u32) {
        let mut count = 0;
        self.each_factor(arguments, &mut |_, _| count += 1);
        // Each factor is placed once the start of the next one is known.
        let mut index = 0;
        let mut previous: Option<(u32, usize)> = None;
        let mut dots = false;
        self.each_factor(arguments, &mut |this, factor| {
            let start = this.edge(factor, false, factor_place(index, count, Edge::Letter));
            if let Some((before, at)) = previous {
                let end = this.edge(before, true, factor_place(at, count, start));
                dots |= runs_together(end, start);
            }
            previous = Some((factor, index));
            index += 1;
        });
        let mut index = 0;
        let mut pending: Option<(u32, usize)> = None;
        self.each_factor_mut(arguments, depth, &mut |this, factor, depth| {
            if let Some((before, at)) = pending {
                let start = this.edge(factor, false, factor_place(index, count, Edge::Letter));
                this.place_factor(before, at, factor_place(at, count, start), dots, depth);
            }
            pending = Some((factor, index));
            index += 1;
        });
        if let Some((last, at)) = pending {
            self.place_factor(last, at, factor_place(at, count, Edge::Letter), dots, depth);
        }
    }

    /// Writes factor `index` of a product, after `⋅` when the product
    /// takes dots, or after a thin space when it is a differential.
    fn place_factor(&mut self, factor: u32, index: usize, place: Place, dots: bool, depth: u32) {
        if index > 0 && self.is_differential(factor) {
            self.tree.leaf(Kind::Space { width: 3 });
        } else if index > 0 && dots {
            self.put_operator("\u{22c5}");
        }
        self.argument(factor, depth, Slot::Item, place);
    }

    /// Calls `visit` with each factor of a product, looking into the
    /// factors that are products themselves.
    fn each_factor(&self, mut arguments: Operands, visit: &mut impl FnMut(&Self, u32)) {
        while let Some(argument) = arguments.next(self) {
            match self.nested_product(argument) {
                Some(inner) => self.each_factor(inner, visit),
                None => visit(self, argument),
            }
        }
    }

    /// Like [`Self::each_factor`], with the lowering free to change.
    fn each_factor_mut(
        &mut self,
        mut arguments: Operands,
        depth: u32,
        visit: &mut impl FnMut(&mut Self, u32, u32),
    ) {
        while let Some(argument) = arguments.next(self) {
            match self.nested_product(argument) {
                Some(inner) => self.each_factor_mut(inner, depth, visit),
                None => visit(self, argument, depth),
            }
        }
    }

    /// Whether a factor is a differential, such as `dx`, which follows
    /// the other factors after a thin space.
    fn is_differential(&self, id: u32) -> bool {
        content_of(self.document, id) == Some(Content::Apply)
            && matches!(
                self.head(id).0,
                Head::Operator(_, operator) if operator.notation == Notation::Differential
            )
    }

    /// The arguments of a factor that is itself a product without
    /// qualifiers.
    fn nested_product(&self, id: u32) -> Option<Operands> {
        if content_of(self.document, id) != Some(Content::Apply) || self.has_bounds(id) {
            return None;
        }
        match self.head(id) {
            (Head::Operator(_, operator), arguments) if operator.notation == Notation::Product => {
                Some(arguments)
            }
            _ => None,
        }
    }

    /// Writes the arguments of a function after its name: one token
    /// alone, as in `\sin x`, any others in parentheses.
    fn function_arguments(
        &mut self,
        operator: &Operator,
        arguments: Operands,
        depth: u32,
        trailing: Trailing,
    ) {
        if arguments.count(self) == 0 {
            return;
        }
        if self.bare_argument(operator, arguments, trailing) {
            self.juxtaposed(arguments, depth, Place::at(Binding::ATOM));
        } else {
            self.fenced_list(Slot::Item, "(", ")", arguments, depth);
        }
    }

    /// Writes a function that is not an operator of the table applied to
    /// its arguments: `f(x, y)`, `\sin^2 x`, or a large operator with
    /// limits followed by its body.
    fn application(&mut self, head: u32, arguments: Operands, depth: u32, trailing: Trailing) {
        let name = self.function_name_text(head);
        match name {
            // A name applied as a function is a function name.
            Some(name) => {
                self.leaf(Kind::Token(Token {
                    class: Class::FunctionName,
                    text: name,
                    variant: Variant::Normal,
                }));
            }
            None => self.argument(head, depth, Slot::Item, Place::at(Binding::SCRIPT)),
        }
        let count = arguments.count(self);
        match self.head_kind(head) {
            HeadKind::Large => {
                self.juxtaposed(arguments, depth, Place::at(Binding::MULTIPLICATIVE));
            }
            HeadKind::Function if count == 1 && trailing != Trailing::Factor => {
                let mut only = arguments;
                if only.next(self).is_some_and(|a| self.is_simple(a)) {
                    self.juxtaposed(arguments, depth, Place::at(Binding::ATOM));
                } else {
                    self.fenced_list(Slot::Item, "(", ")", arguments, depth);
                }
            }
            _ => self.fenced_list(Slot::Item, "(", ")", arguments, depth),
        }
    }

    /// The text of a `ci` that is a word of ASCII letters, without the
    /// whitespace around it.
    fn function_name_text(&self, head: u32) -> Option<TextRef> {
        if content_of(self.document, head) != Some(Content::Ci) {
            return None;
        }
        let name = self.plain_text(head)?;
        if name.len() < 2 || !name.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let text = self.document.texts_inside(head).next()?;
        Some(self.trimmed(text.decoded))
    }

    /// Writes an operator character applied to its arguments: an accent
    /// over one argument, the character before one argument, or between
    /// several.
    fn symbol_application(&mut self, apply: u32, symbol: u32, arguments: Operands, depth: u32) {
        let count = arguments.count(self);
        if count == 0 {
            self.argument(symbol, depth, Slot::Item, Place::OPEN);
        } else if count == 1 && self.is_accent_symbol(symbol) {
            let node = self.tree.open(Kind::UnderOver(UnderOver {
                accent_below: false,
                accent_above: true,
            }));
            let content = self.open_content_row(Slot::Fixed);
            self.juxtaposed(arguments, depth, Place::OPEN);
            self.close_content_row(content);
            self.empty_row(Slot::Fixed);
            self.symbol_token(symbol);
            self.tree.close(node);
        } else if count == 1 {
            self.symbol_token(symbol);
            self.juxtaposed(arguments, depth, Place::at(Binding::ATOM));
        } else {
            let binding = self.symbol_binding(apply);
            self.symbol_infix(symbol, binding, arguments, depth, false);
        }
    }

    fn symbol_infix(
        &mut self,
        symbol: u32,
        binding: Binding,
        mut arguments: Operands,
        depth: u32,
        skip_first: bool,
    ) {
        let mut index = 0;
        while let Some(argument) = arguments.next(self) {
            if index > 0 {
                self.symbol_token(symbol);
            }
            if index > 0 || !skip_first {
                let place = if index == 0 {
                    Place::at(binding)
                } else {
                    Place::without_sign(binding)
                };
                self.argument(argument, depth, Slot::Item, place);
            }
            index += 1;
        }
    }

    /// Writes the character of an operator `ci` as an operator token.
    fn symbol_token(&mut self, symbol: u32) {
        let mut buffer = [0_u8; 4];
        let character = self.plain_text(symbol).and_then(|text| text.chars().next());
        if let Some(character) = character {
            self.put_operator(character.encode_utf8(&mut buffer));
        }
    }

    /// Writes the arguments side by side, each in `place`.
    pub(super) fn juxtaposed(&mut self, mut arguments: Operands, depth: u32, place: Place) {
        while let Some(argument) = arguments.next(self) {
            self.argument(argument, depth, Slot::Item, place);
        }
    }

    /// Lowers an argument that may be missing into a fixed position; an
    /// empty row when it is.
    pub(super) fn optional_argument(&mut self, argument: Option<u32>, depth: u32, place: Place) {
        match argument {
            Some(argument) => self.argument(argument, depth, Slot::Fixed, place),
            None => self.empty_row(Slot::Fixed),
        }
    }

    fn optional_item(&mut self, argument: Option<u32>, depth: u32) {
        if let Some(argument) = argument {
            self.argument(argument, depth, Slot::Item, Place::OPEN);
        }
    }

    /// Writes a `Script` node of a base with a subscript and a
    /// superscript, each written by its function into a fixed position.
    pub(super) fn scripted(
        &mut self,
        base: impl FnOnce(&mut Self),
        subscript: impl FnOnce(&mut Self),
        superscript: impl FnOnce(&mut Self),
    ) {
        let node = self.tree.open(Kind::Script {
            right_pairs: 1,
            left_pairs: 0,
        });
        let base_row = self.open_content_row(Slot::Fixed);
        base(self);
        self.close_content_row(base_row);
        subscript(self);
        superscript(self);
        self.tree.close(node);
    }

    /// Writes a base with a subscript or a superscript. A base that has
    /// a script of the other kind takes both, as in `x_i^2`.
    fn scripted_base(
        &mut self,
        base: Option<u32>,
        subscript: Option<u32>,
        superscript: Option<u32>,
        depth: u32,
    ) {
        let other = if subscript.is_none() {
            Notation::Subscript
        } else {
            Notation::Superscript
        };
        if let Some(inner) = base
            && let Some((inner_base, inner_script)) = self.script_of(inner, other)
        {
            let inner_depth = depth + OPERAND_LEVELS;
            let (lower, upper, lower_depth, upper_depth) = if subscript.is_none() {
                (inner_script, superscript, inner_depth, depth)
            } else {
                (subscript, inner_script, depth, inner_depth)
            };
            self.scripted(
                |this| {
                    this.argument(
                        inner_base,
                        inner_depth,
                        Slot::Item,
                        Place::at(Binding::ATOM),
                    );
                },
                |this| this.optional_argument(lower, lower_depth, Place::OPEN),
                |this| this.optional_argument(upper, upper_depth, Place::OPEN),
            );
            return;
        }
        self.scripted(
            |this| {
                if let Some(base) = base {
                    this.argument(base, depth, Slot::Item, Place::at(Binding::ATOM));
                }
            },
            |this| this.optional_argument(subscript, depth, Place::OPEN),
            |this| this.optional_argument(superscript, depth, Place::OPEN),
        );
    }

    /// The base and the script of an `apply` of a subscript, or of a
    /// superscript when `kind` is a superscript.
    fn script_of(&self, id: u32, kind: Notation) -> Option<(u32, Option<u32>)> {
        if content_of(self.document, id) != Some(Content::Apply) || self.has_bounds(id) {
            return None;
        }
        let (head, mut arguments) = self.head(id);
        let Head::Operator(_, operator) = head else {
            return None;
        };
        let matches = match kind {
            Notation::Subscript => operator.notation == Notation::Subscript,
            _ => operator.notation == Notation::Superscript,
        };
        if !matches || arguments.count(self) != 2 {
            return None;
        }
        let base = arguments.next(self)?;
        Some((base, arguments.next(self)))
    }
}

/// The qualifiers a notation takes; the others are written as unknown
/// content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Takes {
    /// None.
    Nothing,
    /// Bound variables and limits.
    Bounds,
    /// Bound variables, limits and a `degree`.
    Degree,
    /// Bound variables, limits and a `logbase`.
    LogBase,
}

/// The place of factor `index` of `count`, the next factor starting
/// with `next`: only the first may start with a sign.
fn factor_place(index: usize, count: usize, next: Edge) -> Place {
    let trailing = if index + 1 >= count {
        Trailing::Nothing
    } else if next == Edge::Command {
        Trailing::Command
    } else {
        Trailing::Factor
    };
    Place {
        binding: Binding::MULTIPLICATIVE,
        sign: index == 0,
        trailing,
    }
}

/// The symbol an operator is written with where it stands alone or
/// takes limits: its symbol, or its name.
pub(super) fn bare_symbol(operator: &Operator) -> &'static str {
    match operator.notation {
        Notation::Constant(text)
        | Notation::Infix { symbol: text, .. }
        | Notation::Prefix { symbol: text, .. }
        | Notation::Postfix(text)
        | Notation::Quantifier(text)
        | Notation::Function { name: text, .. }
        | Notation::BigOperator { symbol: text, .. }
        | Notation::Fenced(text, _) => text,
        Notation::Product => "\u{d7}",
        Notation::Minus => "-",
        Notation::Fraction => "/",
        Notation::Root => "\u{221a}",
        Notation::Exp => "exp",
        Notation::Log => "log",
        Notation::Derivative | Notation::Differential => "d",
        Notation::PartialDerivative => "\u{2202}",
        Notation::Power
        | Notation::Mark(_)
        | Notation::Overline
        | Notation::Subscript
        | Notation::Superscript
        | Notation::Selector
        | Notation::Quotient
        | Notation::Binomial
        | Notation::Sequence(_)
        | Notation::SetBuilder
        | Notation::Absent => operator_name(operator),
    }
}

/// The name of an operator where it is a word, such as `power`; empty
/// otherwise.
fn operator_name(operator: &Operator) -> &'static str {
    if operator.name.bytes().all(|b| b.is_ascii_alphabetic()) {
        operator.name
    } else {
        ""
    }
}
