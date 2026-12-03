//! Operators with bound variables: large operators with limits, such as
//! sums and integrals, derivatives and quantifiers.

use super::apply::Takes;
use super::{Operands, Place, bound_variables, child_of_kind, content_of};
use crate::read::mathml::lower::Lowering;
use crate::read::mathml::names::Content;
use crate::read::mathml::operators::{Binding, Limits};
use crate::tree::{FractionLine, Kind, Slot};

/// The width of the thin space before a differential, in eighteenths of
/// an em: `\,`.
const THIN_SPACE: i32 = 3;

impl Lowering<'_> {
    /// Writes a large operator, written by `symbol`, with its limits as
    /// scripts, then the arguments as its body, then for an integral the
    /// differential of each bound variable: `\sum_{i=1}^{n} x_i`,
    /// `\int_0^1 f\,dx`, `\lim_{x \to 0} f`.
    pub(super) fn large_operator(
        &mut self,
        apply: u32,
        depth: u32,
        limits: Limits,
        arguments: Operands,
        symbol: impl FnOnce(&mut Self),
    ) {
        let document = self.document;
        // An integral over an interval has it as its first argument.
        let mut body = arguments;
        let interval = if limits == Limits::Bounds && arguments.count(self) >= 2 {
            let mut peek = arguments;
            peek.next(self)
                .filter(|&first| content_of(document, first) == Some(Content::Interval))
                .inspect(|_| body = peek)
        } else {
            None
        };
        let has_limits = interval.is_some()
            || document.children(apply).any(|child| {
                matches!(
                    content_of(document, child),
                    Some(
                        Content::LowLimit
                            | Content::UpLimit
                            | Content::Condition
                            | Content::DomainOfApplication
                    )
                )
            })
            || (limits != Limits::Bounds && bound_variables(document, apply).next().is_some());
        if has_limits {
            self.scripted(
                symbol,
                |this| this.lower_limit(apply, depth, limits, interval),
                |this| this.upper_limit(apply, depth, interval),
            );
        } else {
            let row = self.open_content_row(Slot::Item);
            symbol(self);
            self.close_content_row(row);
        }
        self.juxtaposed(
            body,
            depth,
            Place {
                binding: Binding::MULTIPLICATIVE,
                sign: true,
                trailing: super::Trailing::Nothing,
            },
        );
        if limits == Limits::Bounds {
            for variable in bound_variables(document, apply) {
                self.tree.leaf(Kind::Space { width: THIN_SPACE });
                self.differential(variable, depth, "d");
            }
        }
    }

    /// Writes `d` before the variable of a `bvar`, with the degree of the
    /// `bvar` as its superscript.
    fn differential(&mut self, variable: u32, depth: u32, symbol: &str) {
        let degree = child_of_kind(self.document, variable, Content::Degree);
        match degree {
            Some(degree) => self.scripted(
                |this| this.put_identifier(symbol),
                |this| this.empty_row(Slot::Fixed),
                |this| this.qualifier_content(Some(degree), depth, Slot::Fixed),
            ),
            None => self.put_identifier(symbol),
        }
        let held = self.first_operand(variable);
        if let Some(held) = held {
            self.argument(held, depth, Slot::Item, Place::at(Binding::ATOM));
        }
    }

    /// Writes the lower limit: the bound variables equal to or tending
    /// to the `lowlimit`, the `lowlimit` alone for an integral, or the
    /// `condition` or `domainofapplication`; any of these that come
    /// together are separated by commas.
    fn lower_limit(&mut self, apply: u32, depth: u32, limits: Limits, interval: Option<u32>) {
        let document = self.document;
        let low = child_of_kind(document, apply, Content::LowLimit);
        let condition = child_of_kind(document, apply, Content::Condition);
        let domain = child_of_kind(document, apply, Content::DomainOfApplication);
        let row = self.open_content_row(Slot::Fixed);
        let mut written = false;
        let low_value = low.and_then(|low| self.first_operand(low)).or_else(|| {
            let mut items = self.operands_of(interval?);
            items.next(self)
        });
        let variables = limits != Limits::Bounds;
        if variables && (low_value.is_some() || (condition.is_none() && domain.is_none())) {
            for (index, variable) in bound_variables(document, apply).enumerate() {
                if index > 0 {
                    self.put_operator(",");
                }
                let held = self.first_operand(variable);
                if let Some(held) = held {
                    self.argument(held, depth, Slot::Item, Place::OPEN);
                }
                written = true;
            }
        }
        if let Some(value) = low_value {
            if written {
                self.put_operator(if limits == Limits::Tends {
                    "\u{2192}"
                } else {
                    "="
                });
            }
            self.argument(value, depth, Slot::Item, Place::OPEN);
            written = true;
        }
        for qualifier in [condition, domain].into_iter().flatten() {
            if written {
                self.put_operator(",");
            }
            let held = self.first_operand(qualifier);
            if let Some(held) = held {
                self.argument(held, depth, Slot::Item, Place::OPEN);
            }
            written = true;
        }
        self.close_content_row(row);
    }

    fn upper_limit(&mut self, apply: u32, depth: u32, interval: Option<u32>) {
        let up = child_of_kind(self.document, apply, Content::UpLimit)
            .and_then(|up| self.first_operand(up))
            .or_else(|| {
                let mut items = self.operands_of(interval?);
                items.next(self);
                items.next(self)
            });
        self.optional_argument(up, depth, Place::OPEN);
    }

    /// Writes a derivative: `f'` without a bound variable, `\frac{dy}{dx}`
    /// of a token, and `\frac{d}{dx}` before any other expression.
    pub(super) fn derivative(&mut self, apply: u32, arguments: Operands, depth: u32) -> Takes {
        let variable = child_of_kind(self.document, apply, Content::Bvar);
        let Some(variable) = variable else {
            let mut rest = arguments;
            let function = rest.next(self);
            self.scripted(
                |this| this.optional_argument_item(function, depth),
                |this| this.empty_row(Slot::Fixed),
                |this| this.put_operator("\u{2032}"),
            );
            self.juxtaposed(rest, depth, Place::OPEN);
            return Takes::Bounds;
        };
        let degree = child_of_kind(self.document, variable, Content::Degree);
        let expression = arguments.last(self);
        let inside = expression.filter(|&e| self.is_simple(e));
        let fraction = self.tree.open(Kind::Fraction {
            line: FractionLine::Normal,
        });
        let numerator = self.open_content_row(Slot::Fixed);
        self.powered("d", degree, depth);
        if let Some(inside) = inside {
            self.argument(inside, depth, Slot::Item, Place::OPEN);
        }
        self.close_content_row(numerator);
        let denominator = self.open_content_row(Slot::Fixed);
        self.put_identifier("d");
        self.powered_variable(variable, degree, depth);
        self.close_content_row(denominator);
        self.tree.close(fraction);
        let mut rest = arguments;
        while let Some(argument) = rest.next(self) {
            if Some(argument) != inside {
                self.argument(
                    argument,
                    depth,
                    Slot::Item,
                    Place::at(Binding::MULTIPLICATIVE),
                );
            }
        }
        Takes::Bounds
    }

    /// Writes a partial derivative: `\frac{\partial^2 f}{\partial x
    /// \partial y}` with bound variables, `D_{1,2} f` with a list of
    /// indices, and `\partial f` with neither.
    pub(super) fn partial_derivative(
        &mut self,
        apply: u32,
        arguments: Operands,
        depth: u32,
    ) -> Takes {
        let document = self.document;
        if bound_variables(document, apply).next().is_none() {
            if let Some(indices) = self.index_list(arguments) {
                let mut rest = arguments;
                rest.next(self);
                self.scripted(
                    |this| this.put_identifier("D"),
                    |this| {
                        let row = this.open_content_row(Slot::Fixed);
                        let items = this.operands_of(indices);
                        this.list(items, depth, ",");
                        this.close_content_row(row);
                    },
                    |this| this.empty_row(Slot::Fixed),
                );
                self.juxtaposed(rest, depth, Place::at(Binding::ATOM));
            } else {
                self.put_identifier("\u{2202}");
                self.juxtaposed(arguments, depth, Place::at(Binding::ATOM));
            }
            return Takes::Degree;
        }
        let expression = arguments.last(self);
        let inside = expression.filter(|&e| self.is_simple(e));
        let fraction = self.tree.open(Kind::Fraction {
            line: FractionLine::Normal,
        });
        let numerator = self.open_content_row(Slot::Fixed);
        self.total_degree(apply, depth);
        if let Some(inside) = inside {
            self.argument(inside, depth, Slot::Item, Place::OPEN);
        }
        self.close_content_row(numerator);
        let denominator = self.open_content_row(Slot::Fixed);
        for variable in bound_variables(document, apply) {
            let degree = child_of_kind(document, variable, Content::Degree);
            self.put_identifier("\u{2202}");
            self.powered_variable(variable, degree, depth);
        }
        self.close_content_row(denominator);
        self.tree.close(fraction);
        let mut rest = arguments;
        while let Some(argument) = rest.next(self) {
            if Some(argument) != inside {
                self.argument(
                    argument,
                    depth,
                    Slot::Item,
                    Place::at(Binding::MULTIPLICATIVE),
                );
            }
        }
        Takes::Degree
    }

    /// Writes `∂` with the total degree of a partial derivative as its
    /// superscript: the `degree` qualifier, or else the sum of the
    /// degrees of the bound variables, each one by default. Degrees that
    /// are not integers are written as a sum.
    fn total_degree(&mut self, apply: u32, depth: u32) {
        let document = self.document;
        if let Some(degree) = child_of_kind(document, apply, Content::Degree) {
            self.scripted(
                |this| this.put_identifier("\u{2202}"),
                |this| this.empty_row(Slot::Fixed),
                |this| this.qualifier_content(Some(degree), depth, Slot::Fixed),
            );
            return;
        }
        let mut total: u32 = 0;
        let mut symbolic = 0;
        for variable in bound_variables(document, apply) {
            match child_of_kind(document, variable, Content::Degree) {
                None => total = total.saturating_add(1),
                Some(degree) => match self.integer_degree(degree) {
                    Some(value) => total = total.saturating_add(value),
                    None => symbolic += 1,
                },
            }
        }
        if total <= 1 && symbolic == 0 {
            self.put_identifier("\u{2202}");
            return;
        }
        self.scripted(
            |this| this.put_identifier("\u{2202}"),
            |this| this.empty_row(Slot::Fixed),
            |this| {
                let row = this.open_content_row(Slot::Fixed);
                let mut first = true;
                for variable in bound_variables(document, apply) {
                    let Some(degree) = child_of_kind(document, variable, Content::Degree) else {
                        continue;
                    };
                    if this.integer_degree(degree).is_some() {
                        continue;
                    }
                    if !first {
                        this.put_operator("+");
                    }
                    first = false;
                    this.qualifier_content(Some(degree), depth, Slot::Item);
                }
                if total > 0 {
                    if !first {
                        this.put_operator("+");
                    }
                    let start = this.scratch.len();
                    crate::push_decimal(this.scratch, total);
                    let digits = crate::tree::TextRef::scratch(start, this.scratch.len());
                    this.leaf(Kind::Token(crate::tree::Token {
                        class: crate::tree::Class::Number,
                        text: digits,
                        variant: crate::tree::Variant::Normal,
                    }));
                }
                this.close_content_row(row);
            },
        );
    }

    /// The value of a `degree` that holds a whole number.
    fn integer_degree(&self, degree: u32) -> Option<u32> {
        let number = self.first_operand(degree)?;
        if content_of(self.document, number) != Some(Content::Cn) {
            return None;
        }
        self.plain_text(number)?.parse().ok()
    }

    /// Writes `symbol`, with the content of `degree` as its superscript
    /// when there is one.
    fn powered(&mut self, symbol: &str, degree: Option<u32>, depth: u32) {
        match degree {
            Some(degree) => self.scripted(
                |this| this.put_identifier(symbol),
                |this| this.empty_row(Slot::Fixed),
                |this| this.qualifier_content(Some(degree), depth, Slot::Fixed),
            ),
            None => self.put_identifier(symbol),
        }
    }

    /// Writes the variable of a `bvar`, with `degree` as its superscript
    /// when there is one.
    fn powered_variable(&mut self, variable: u32, degree: Option<u32>, depth: u32) {
        let held = self.first_operand(variable);
        match degree {
            Some(degree) => self.scripted(
                |this| this.optional_argument_item(held, depth),
                |this| this.empty_row(Slot::Fixed),
                |this| this.qualifier_content(Some(degree), depth, Slot::Fixed),
            ),
            None => {
                if let Some(held) = held {
                    self.argument(held, depth, Slot::Item, Place::at(Binding::ATOM));
                }
            }
        }
    }

    /// Lowers an argument that may be missing as an item of the row
    /// being built, in parentheses unless it is an atom.
    fn optional_argument_item(&mut self, argument: Option<u32>, depth: u32) {
        if let Some(argument) = argument {
            self.argument(argument, depth, Slot::Item, Place::at(Binding::ATOM));
        }
    }

    /// Writes a quantifier: `\forall x \in D, C: P`.
    pub(super) fn quantifier(&mut self, apply: u32, symbol: &str, arguments: Operands, depth: u32) {
        let document = self.document;
        self.put_operator(symbol);
        for (index, variable) in bound_variables(document, apply).enumerate() {
            if index > 0 {
                self.put_operator(",");
            }
            let held = self.first_operand(variable);
            if let Some(held) = held {
                self.argument(held, depth, Slot::Item, Place::OPEN);
            }
        }
        if let Some(domain) = child_of_kind(document, apply, Content::DomainOfApplication) {
            self.put_operator("\u{2208}");
            self.qualifier_content(Some(domain), depth, Slot::Item);
        }
        if let Some(condition) = child_of_kind(document, apply, Content::Condition) {
            self.put_operator(",");
            self.qualifier_content(Some(condition), depth, Slot::Item);
        }
        if arguments.count(self) > 0 {
            self.put_operator(":");
            self.list(arguments, depth, ",");
        }
    }
}
