//! How tightly a content expression binds, which decides its
//! parentheses, and what it starts and ends with, which decides whether
//! the factors of a product stand side by side.

use super::{Operands, Place, Trailing, child_of_kind, content_of};
use crate::read::mathml::annotation::{self, Formula};
use crate::read::mathml::lower::Lowering;
use crate::read::mathml::names::{Attr, Content, Name};
use crate::read::mathml::operators::{self, Binding, Notation, Operator};
use crate::read::mathml::parse::ItemData;
use crate::tables;
use crate::tree::{Form, OperatorProperties};

/// What an `apply` applies.
#[derive(Clone, Copy, Debug)]
pub(super) enum Head {
    /// An operator of the table, named by the element `id`: an empty
    /// element or a `csymbol`.
    Operator(u32, &'static Operator),
    /// A `ci` holding one operator character, such as `→`, which is
    /// written between or before the arguments.
    Symbol(u32),
    /// Any other expression, applied to the arguments as a function.
    Expression(u32),
    /// Nothing: the `apply` is empty.
    Missing,
}

/// What a function applied as a head is, looking through its scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HeadKind {
    /// A large operator, such as `∑` with its limits: the arguments follow
    /// as its body.
    Large,
    /// A function name, such as `\sin^2`: the arguments follow as for
    /// that function.
    Function,
    /// Anything else: `f(x)`.
    Plain,
}

/// What an expression starts or ends with, as far as its neighbours in
/// a product see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edge {
    /// One letter or symbol: `x`, `α`.
    Letter,
    /// A name of several characters: `\mathrm{kcat}`.
    Name,
    Number,
    /// A sign before a term.
    Sign,
    /// A delimiter.
    Fence,
    Fraction,
    /// A command that stands apart from its neighbours: `\sin`, `\sqrt`.
    Command,
    /// A script.
    Script,
}

/// Whether two neighbouring factors of a product, the first ending and
/// the second starting with these edges, would run together side by
/// side: a name next to anything, a number after anything, and a
/// fraction after a number, which would read as a mixed number.
pub(super) fn runs_together(left: Edge, right: Edge) -> bool {
    left == Edge::Name
        || matches!(right, Edge::Name | Edge::Number | Edge::Sign)
        || (left == Edge::Number && right == Edge::Fraction)
}

/// One step of finding an edge: the edge, or the argument that has it.
enum Step {
    Done(Edge),
    Next(u32, Place),
}

impl Lowering<'_> {
    /// The head of an `apply` and a cursor over its arguments.
    pub(super) fn head(&self, apply: u32) -> (Head, Operands) {
        let mut arguments = self.operands_of(apply);
        let Some(first) = arguments.next(self) else {
            return (Head::Missing, arguments);
        };
        let head = match content_of(self.document, first) {
            Some(Content::Operator(id)) => id.get().map_or(Head::Expression(first), |operator| {
                Head::Operator(first, operator)
            }),
            Some(Content::Csymbol) => self
                .symbol_operator(first)
                .map_or(Head::Expression(first), |operator| {
                    Head::Operator(first, operator)
                }),
            Some(Content::Ci) if self.is_operator_character(first) => Head::Symbol(first),
            _ => Head::Expression(first),
        };
        (head, arguments)
    }

    /// The operator a `csymbol` names: the last part of its
    /// `definitionURL`, or else its text, looked up in the operator
    /// table.
    pub(super) fn symbol_operator(&self, id: u32) -> Option<&'static Operator> {
        let element = self.document.element(id)?;
        let texts = self.texts();
        let from_url = self
            .document
            .attribute(element, Attr::DefinitionUrl, texts)
            .and_then(|url| url.trim().rsplit(['/', '#']).next())
            .filter(|name| !name.is_empty());
        let name = match from_url {
            Some(name) => name,
            None => self.plain_text(id)?,
        };
        operators::symbol(name).and_then(operators::OperatorId::get)
    }

    /// The text of an element that holds only text, without surrounding
    /// whitespace.
    pub(super) fn plain_text(&self, id: u32) -> Option<&str> {
        let mut text = None;
        for child in self.document.children(id) {
            match self.document.item(child)? {
                ItemData::Text(piece) if text.is_none() => text = Some(piece.decoded),
                _ => return None,
            }
        }
        Some(self.texts().get(text?).trim())
    }

    /// Whether a `ci` holds one character that the operator dictionary
    /// lists and that is no letter or digit, such as `→` or `⋅`.
    fn is_operator_character(&self, id: u32) -> bool {
        let Some(text) = self.plain_text(id) else {
            return false;
        };
        let mut characters = text.chars();
        characters.next().is_some_and(|c| !c.is_alphanumeric())
            && characters.next().is_none()
            && tables::operator(text, Form::Infix).is_some()
    }

    /// Whether an argument needs parentheses where it stands.
    pub(super) fn needs_parentheses(&self, id: u32, place: Place) -> bool {
        let binding = self.binding(id, place.trailing);
        if binding == Binding::SIGN {
            // A leading sign reads the same before a product: `-ab`.
            !place.sign || place.binding > Binding::MULTIPLICATIVE
        } else {
            binding < place.binding
        }
    }

    /// How tightly an expression binds. An expression that extends to
    /// the right binds like a sum where more factors follow it.
    #[allow(
        clippy::too_many_lines,
        reason = "one arm per notation of the operator table"
    )]
    pub(super) fn binding(&self, mut id: u32, trailing: Trailing) -> Binding {
        let extends = if trailing == Trailing::Nothing {
            Binding::EXTENDS
        } else {
            Binding::ADDITIVE
        };
        loop {
            let Some(element) = self.document.element(id) else {
                return Binding::ATOM;
            };
            let content = match element.name {
                Name::Content(content) => content,
                Name::Semantics => match annotation::formula(self.document, id, self.texts()) {
                    Formula::Element(child) => {
                        id = child;
                        continue;
                    }
                    _ => return Binding::ATOM,
                },
                _ => return Binding::ATOM,
            };
            return match content {
                Content::Apply | Content::Bind | Content::Reln => {
                    let (head, arguments) = self.head(id);
                    let count = arguments.count(self);
                    match head {
                        Head::Operator(_, operator) => {
                            if self.has_bounds(id) && !takes_bounds(operator.notation) {
                                return extends;
                            }
                            match operator.notation {
                                Notation::Product if count == 1 => {
                                    let mut only = arguments;
                                    match only.next(self) {
                                        Some(argument) => {
                                            id = argument;
                                            continue;
                                        }
                                        None => Binding::ATOM,
                                    }
                                }
                                Notation::Product => {
                                    if count == 0 {
                                        Binding::ATOM
                                    } else {
                                        Binding::MULTIPLICATIVE
                                    }
                                }
                                Notation::Infix { binding, big, .. } => {
                                    if big.is_some() && self.has_bounds(id) {
                                        extends
                                    } else if count == 0 {
                                        Binding::ATOM
                                    } else if self.is_shared_chain(arguments) {
                                        Binding::RELATION
                                    } else {
                                        binding
                                    }
                                }
                                Notation::Minus => match count {
                                    0 => Binding::ATOM,
                                    1 => Binding::SIGN,
                                    _ => Binding::ADDITIVE,
                                },
                                Notation::Prefix { binding, .. } => binding,
                                Notation::Function { .. } | Notation::Log => {
                                    if self.has_bounds(id) {
                                        extends
                                    } else if self.bare_argument(operator, arguments, trailing) {
                                        Binding::EXTENDS
                                    } else {
                                        Binding::ATOM
                                    }
                                }
                                Notation::BigOperator { .. } => extends,
                                Notation::Derivative | Notation::PartialDerivative => {
                                    self.derivative_binding(id, operator, arguments, extends)
                                }
                                Notation::Fraction | Notation::Root => Binding::FRACTION,
                                Notation::Power
                                | Notation::Mark(_)
                                | Notation::Exp
                                | Notation::Postfix(_)
                                | Notation::Subscript
                                | Notation::Superscript
                                | Notation::Selector => Binding::SCRIPT,
                                Notation::Quantifier(_) | Notation::Sequence(",") => {
                                    Binding::LOWEST
                                }
                                Notation::Differential | Notation::Sequence(_) => {
                                    Binding::MULTIPLICATIVE
                                }
                                Notation::Constant(_)
                                | Notation::Fenced(..)
                                | Notation::Overline
                                | Notation::Quotient
                                | Notation::Binomial
                                | Notation::SetBuilder
                                | Notation::Absent => Binding::ATOM,
                            }
                        }
                        Head::Symbol(_) => match count {
                            0 | 1 => Binding::ATOM,
                            _ => self.symbol_binding(id),
                        },
                        Head::Expression(head) => match self.head_kind(head) {
                            HeadKind::Large => extends,
                            HeadKind::Function if count == 1 && trailing != Trailing::Factor => {
                                let mut only = arguments;
                                if only.next(self).is_some_and(|a| self.is_simple(a)) {
                                    Binding::EXTENDS
                                } else {
                                    Binding::ATOM
                                }
                            }
                            _ => Binding::ATOM,
                        },
                        Head::Missing => Binding::ATOM,
                    }
                }
                Content::Cn => self.number_binding(id),
                Content::Lambda => Binding::LOWEST,
                Content::Fn => match self.first_operand(id) {
                    Some(inner) => {
                        id = inner;
                        continue;
                    }
                    None => Binding::ATOM,
                },
                _ => Binding::ATOM,
            };
        }
    }

    /// The binding of an `apply` whose head is an operator character: its
    /// spacing in the operator dictionary tells a relation, which has a
    /// wide space, from an additive and a multiplicative operator.
    pub(super) fn symbol_binding(&self, apply: u32) -> Binding {
        let (head, _) = self.head(apply);
        let Head::Symbol(symbol) = head else {
            return Binding::ATOM;
        };
        let space = self
            .plain_text(symbol)
            .and_then(|text| tables::operator(text, Form::Infix))
            .map_or(0, |entry| entry.space_before);
        match space {
            5.. => Binding::RELATION,
            4 => Binding::ADDITIVE,
            _ => Binding::MULTIPLICATIVE,
        }
    }

    fn derivative_binding(
        &self,
        apply: u32,
        operator: &Operator,
        arguments: Operands,
        extends: Binding,
    ) -> Binding {
        let has_variable = child_of_kind(self.document, apply, Content::Bvar).is_some();
        if !has_variable {
            return match operator.notation {
                Notation::Derivative => Binding::SCRIPT,
                _ if self.index_list(arguments).is_some() => extends,
                _ => Binding::MULTIPLICATIVE,
            };
        }
        match arguments.last(self) {
            Some(expression) if self.is_simple(expression) => Binding::FRACTION,
            _ => extends,
        }
    }

    /// The binding of a number: a sign, a fraction, a product or a sum,
    /// by its type and text.
    fn number_binding(&self, id: u32) -> Binding {
        if child_of_kind(self.document, id, Content::Sep).is_some() {
            return match self.number_type(id).as_str() {
                "rational" => Binding::FRACTION,
                "e-notation" | "complex-polar" => Binding::MULTIPLICATIVE,
                "complex-cartesian" => Binding::ADDITIVE,
                _ => Binding::LOWEST,
            };
        }
        if self.number_base(id).is_some() {
            return Binding::SCRIPT;
        }
        match self.plain_text(id) {
            Some(text) if text.starts_with(['-', '\u{2212}']) => Binding::SIGN,
            _ => Binding::ATOM,
        }
    }

    /// Whether an `apply` has bound variables or limits: a `bvar`,
    /// `lowlimit`, `uplimit`, `condition` or `domainofapplication`.
    pub(super) fn has_bounds(&self, apply: u32) -> bool {
        self.document.children(apply).any(|child| {
            matches!(
                content_of(self.document, child),
                Some(
                    Content::Bvar
                        | Content::LowLimit
                        | Content::UpLimit
                        | Content::Condition
                        | Content::DomainOfApplication
                )
            )
        })
    }

    /// Whether a function of one argument is written without
    /// parentheses, as `\sin x`: its argument is a single token, and no
    /// factor follows that would read as part of the argument.
    pub(super) fn bare_argument(
        &self,
        operator: &Operator,
        mut arguments: Operands,
        trailing: Trailing,
    ) -> bool {
        let unary = operator.arity == operators::Arity::Unary;
        let only = arguments.next(self);
        unary
            && trailing != Trailing::Factor
            && arguments.next(self).is_none()
            && only.is_some_and(|argument| self.is_simple(argument))
    }

    /// Whether an expression is a single token: an identifier, a number
    /// without a sign, or a constant.
    pub(super) fn is_simple(&self, id: u32) -> bool {
        let Some(element) = self.document.element(id) else {
            return false;
        };
        match element.name {
            Name::Mi | Name::Mn => true,
            Name::Content(Content::Ci | Content::Csymbol) => self.plain_text(id).is_some(),
            Name::Content(Content::Cn) => self.number_binding(id) == Binding::ATOM,
            Name::Content(Content::Operator(operator)) => {
                matches!(
                    operator.get().map(|row| row.notation),
                    Some(Notation::Constant(_))
                )
            }
            _ => false,
        }
    }

    /// The `list` of indices that a partial derivative may take as its
    /// first argument.
    pub(super) fn index_list(&self, mut arguments: Operands) -> Option<u32> {
        let first = arguments.next(self)?;
        let second = arguments.next(self);
        (second.is_some() && content_of(self.document, first) == Some(Content::List))
            .then_some(first)
    }

    /// Whether every argument after the first is an `apply` whose first
    /// argument is a `share`: a chain of relations such as `a = b = c`
    /// in which each relation shares its left side with the right side
    /// of the one before.
    pub(super) fn is_shared_chain(&self, mut arguments: Operands) -> bool {
        if arguments.next(self).is_none() {
            return false;
        }
        let mut any = false;
        while let Some(argument) = arguments.next(self) {
            if !self.starts_with_share(argument) {
                return false;
            }
            any = true;
        }
        any
    }

    pub(super) fn starts_with_share(&self, id: u32) -> bool {
        matches!(
            content_of(self.document, id),
            Some(Content::Apply | Content::Bind | Content::Reln)
        ) && {
            let (_, mut arguments) = self.head(id);
            arguments
                .next(self)
                .is_some_and(|first| content_of(self.document, first) == Some(Content::Share))
        }
    }

    /// What a function used as the head of an `apply` is, looking
    /// through the scripts on it: `\int_a^b` is a large operator,
    /// `\sin^2` a function name.
    pub(super) fn head_kind(&self, mut id: u32) -> HeadKind {
        loop {
            let Some(element) = self.document.element(id) else {
                return HeadKind::Plain;
            };
            let notation = match element.name {
                Name::Content(Content::Operator(operator)) => {
                    operator.get().map(|row| row.notation)
                }
                Name::Content(Content::Csymbol) => self.symbol_operator(id).map(|row| row.notation),
                Name::Content(Content::Apply) => {
                    let (head, mut arguments) = self.head(id);
                    let scripted = matches!(
                        head,
                        Head::Operator(_, operator) if matches!(
                            operator.notation,
                            Notation::Subscript | Notation::Superscript | Notation::Power
                        )
                    );
                    match arguments.next(self) {
                        Some(base) if scripted => {
                            id = base;
                            continue;
                        }
                        _ => return HeadKind::Plain,
                    }
                }
                Name::Msub
                | Name::Msup
                | Name::Msubsup
                | Name::Munder
                | Name::Mover
                | Name::Munderover => {
                    match self
                        .document
                        .children(id)
                        .find(|&c| self.document.element(c).is_some())
                    {
                        Some(base) => {
                            id = base;
                            continue;
                        }
                        None => return HeadKind::Plain,
                    }
                }
                Name::Mo => {
                    let large = self.plain_text(id).is_some_and(|text| {
                        tables::operator(text, Form::Prefix).is_some_and(|entry| {
                            entry
                                .properties
                                .contains(OperatorProperties::LARGE_OPERATOR)
                        })
                    });
                    return if large {
                        HeadKind::Large
                    } else {
                        HeadKind::Plain
                    };
                }
                _ => None,
            };
            return match notation {
                Some(Notation::BigOperator { .. }) => HeadKind::Large,
                Some(Notation::Function { .. } | Notation::Log) => HeadKind::Function,
                _ => HeadKind::Plain,
            };
        }
    }

    /// What an argument starts or ends with where it stands, taking its
    /// parentheses into account.
    pub(super) fn edge(&self, mut id: u32, end: bool, mut place: Place) -> Edge {
        loop {
            if self.needs_parentheses(id, place) {
                return Edge::Fence;
            }
            match self.edge_step(id, end) {
                Step::Done(edge) => return edge,
                Step::Next(next, next_place) => {
                    id = next;
                    place = next_place;
                }
            }
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one arm per element and per notation of the operator table"
    )]
    fn edge_step(&self, id: u32, end: bool) -> Step {
        let Some(element) = self.document.element(id) else {
            return Step::Done(Edge::Letter);
        };
        let first_element = || {
            let mut children = self
                .document
                .children(id)
                .filter(|&child| self.document.element(child).is_some());
            if end {
                children.last()
            } else {
                children.next()
            }
        };
        let content = match element.name {
            Name::Mi => return Step::Done(self.name_edge(id)),
            Name::Mn => return Step::Done(Edge::Number),
            Name::Mo | Name::Msqrt | Name::Mroot => return Step::Done(Edge::Command),
            Name::Mtext | Name::Ms => return Step::Done(Edge::Name),
            Name::Mfrac => return Step::Done(Edge::Fraction),
            Name::Mfenced => return Step::Done(Edge::Fence),
            Name::Msub
            | Name::Msup
            | Name::Msubsup
            | Name::Munder
            | Name::Mover
            | Name::Munderover
            | Name::Mmultiscripts => {
                if end {
                    return Step::Done(Edge::Script);
                }
                return first_element().map_or(Step::Done(Edge::Letter), |base| {
                    Step::Next(base, Place::OPEN)
                });
            }
            Name::Mrow | Name::Mstyle | Name::Mpadded | Name::Merror => {
                return first_element().map_or(Step::Done(Edge::Letter), |child| {
                    Step::Next(child, Place::OPEN)
                });
            }
            Name::Semantics => {
                return match annotation::formula(self.document, id, self.texts()) {
                    Formula::Element(child) => Step::Next(child, Place::OPEN),
                    _ => Step::Done(Edge::Letter),
                };
            }
            Name::Content(content) => content,
            _ => return Step::Done(Edge::Letter),
        };
        let edge = match content {
            Content::Ci | Content::Cs => {
                if self.plain_text(id).is_some() {
                    self.name_edge(id)
                } else {
                    Edge::Letter
                }
            }
            Content::Csymbol => match self.symbol_operator(id).map(|row| row.notation) {
                Some(Notation::Constant(text)) => text_edge(text),
                Some(_) => Edge::Command,
                None => self.name_edge(id),
            },
            Content::Cn => match self.number_binding(id) {
                Binding::SIGN if !end => Edge::Sign,
                Binding::FRACTION => Edge::Fraction,
                Binding::SCRIPT | Binding::MULTIPLICATIVE if end => Edge::Script,
                _ => Edge::Number,
            },
            Content::Operator(operator) => match operator.get().map(|row| row.notation) {
                Some(Notation::Constant(text)) => text_edge(text),
                _ => Edge::Command,
            },
            Content::Fn => {
                return self
                    .first_operand(id)
                    .map_or(Step::Done(Edge::Letter), |inner| {
                        Step::Next(inner, Place::OPEN)
                    });
            }
            Content::Apply | Content::Bind | Content::Reln => return self.apply_edge(id, end),
            Content::Lambda => Edge::Command,
            Content::Interval
            | Content::Set
            | Content::List
            | Content::Vector
            | Content::Matrix
            | Content::MatrixRow
            | Content::Piecewise => Edge::Fence,
            _ => Edge::Letter,
        };
        Step::Done(edge)
    }

    /// The edge of an identifier or a name, by the length of its text.
    fn name_edge(&self, id: u32) -> Edge {
        self.plain_text(id).map_or(Edge::Letter, text_edge)
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one arm per notation of the operator table"
    )]
    fn apply_edge(&self, apply: u32, end: bool) -> Step {
        let (head, arguments) = self.head(apply);
        let count = arguments.count(self);
        let mut cursor = arguments;
        let first = cursor.next(self);
        let last = arguments.last(self);
        let at = |argument: Option<u32>, place: Place, otherwise: Edge| {
            argument.map_or(Step::Done(otherwise), |id| Step::Next(id, place))
        };
        match head {
            Head::Operator(_, operator) => {
                if self.has_bounds(apply) && !takes_bounds(operator.notation) {
                    return if end {
                        at(last, Place::at(Binding::MULTIPLICATIVE), Edge::Command)
                    } else {
                        Step::Done(Edge::Command)
                    };
                }
                match operator.notation {
                    Notation::Product => {
                        let place = Place {
                            binding: Binding::MULTIPLICATIVE,
                            sign: !end || count == 1,
                            trailing: if !end && count > 1 {
                                Trailing::Factor
                            } else {
                                Trailing::Nothing
                            },
                        };
                        at(if end { last } else { first }, place, Edge::Command)
                    }
                    Notation::Infix {
                        binding,
                        chain,
                        big,
                        ..
                    } => {
                        if big.is_some() && self.has_bounds(apply) {
                            return if end {
                                at(last, Place::at(Binding::MULTIPLICATIVE), Edge::Command)
                            } else {
                                Step::Done(Edge::Command)
                            };
                        }
                        let tight = match chain {
                            operators::Chain::Associative => binding,
                            operators::Chain::Strict => binding.tighter(),
                        };
                        match (count, end) {
                            (0, _) | (1, false) => Step::Done(Edge::Command),
                            (1, true) => at(last, Place::at(binding.tighter()), Edge::Command),
                            (_, false) => at(first, Place::at(tight), Edge::Command),
                            (_, true) => at(
                                last,
                                Place {
                                    binding: tight,
                                    sign: binding <= Binding::RELATION,
                                    trailing: Trailing::Nothing,
                                },
                                Edge::Command,
                            ),
                        }
                    }
                    Notation::Minus => match (count, end) {
                        (0, _) => Step::Done(Edge::Command),
                        (1, false) => Step::Done(Edge::Sign),
                        (1, true) => at(
                            last,
                            Place::without_sign(Binding::SIGN.tighter()),
                            Edge::Command,
                        ),
                        (_, false) => at(first, Place::at(Binding::ADDITIVE), Edge::Command),
                        (_, true) => at(
                            last,
                            Place::without_sign(Binding::ADDITIVE.tighter()),
                            Edge::Command,
                        ),
                    },
                    Notation::Prefix { binding, .. } => {
                        if end {
                            at(last, Place::without_sign(binding.tighter()), Edge::Command)
                        } else {
                            Step::Done(Edge::Command)
                        }
                    }
                    Notation::Postfix(_) => {
                        if end {
                            Step::Done(Edge::Command)
                        } else {
                            at(first, Place::at(Binding::ATOM), Edge::Command)
                        }
                    }
                    Notation::Function { .. } | Notation::Log => {
                        if !end {
                            Step::Done(Edge::Command)
                        } else if self.bare_argument(operator, arguments, Trailing::Nothing) {
                            at(last, Place::at(Binding::ATOM), Edge::Command)
                        } else {
                            Step::Done(Edge::Fence)
                        }
                    }
                    Notation::Power
                    | Notation::Mark(_)
                    | Notation::Subscript
                    | Notation::Superscript
                    | Notation::Selector => {
                        if end {
                            Step::Done(Edge::Script)
                        } else {
                            at(first, Place::at(Binding::ATOM), Edge::Letter)
                        }
                    }
                    Notation::Exp => Step::Done(if end { Edge::Script } else { Edge::Letter }),
                    Notation::Fraction => Step::Done(Edge::Fraction),
                    Notation::Fenced(..)
                    | Notation::Quotient
                    | Notation::Binomial
                    | Notation::SetBuilder => Step::Done(Edge::Fence),
                    Notation::Overline => Step::Done(Edge::Letter),
                    Notation::Constant(text) => {
                        Step::Done(if end { Edge::Fence } else { text_edge(text) })
                    }
                    Notation::BigOperator { limits, .. } => {
                        if !end {
                            Step::Done(Edge::Command)
                        } else if limits == operators::Limits::Bounds
                            && child_of_kind(self.document, apply, Content::Bvar).is_some()
                        {
                            Step::Done(Edge::Letter)
                        } else {
                            at(last, Place::at(Binding::MULTIPLICATIVE), Edge::Command)
                        }
                    }
                    Notation::Derivative | Notation::PartialDerivative => {
                        let binding =
                            self.derivative_binding(apply, operator, arguments, Binding::EXTENDS);
                        match binding {
                            Binding::FRACTION => Step::Done(Edge::Fraction),
                            Binding::SCRIPT if end => Step::Done(Edge::Script),
                            Binding::SCRIPT => at(first, Place::at(Binding::ATOM), Edge::Letter),
                            _ if !end => Step::Done(Edge::Command),
                            _ => at(last, Place::at(Binding::MULTIPLICATIVE), Edge::Command),
                        }
                    }
                    Notation::Quantifier(_) => {
                        if end {
                            at(last, Place::OPEN, Edge::Command)
                        } else {
                            Step::Done(Edge::Command)
                        }
                    }
                    Notation::Differential => {
                        if end {
                            at(last, Place::at(Binding::ATOM), Edge::Letter)
                        } else {
                            Step::Done(Edge::Letter)
                        }
                    }
                    Notation::Sequence(_) => {
                        at(if end { last } else { first }, Place::OPEN, Edge::Command)
                    }
                    Notation::Root | Notation::Absent => Step::Done(Edge::Command),
                }
            }
            Head::Symbol(symbol) => match count {
                1 if self.is_accent_symbol(symbol) => Step::Done(Edge::Letter),
                1 if end => at(last, Place::at(Binding::ATOM), Edge::Command),
                0 | 1 => Step::Done(Edge::Command),
                _ => {
                    let binding = self.symbol_binding(apply);
                    if end {
                        at(last, Place::without_sign(binding), Edge::Command)
                    } else {
                        at(first, Place::at(binding), Edge::Command)
                    }
                }
            },
            Head::Expression(head) => {
                if !end {
                    return Step::Next(head, Place::at(Binding::SCRIPT));
                }
                match self.head_kind(head) {
                    HeadKind::Large => at(last, Place::at(Binding::MULTIPLICATIVE), Edge::Command),
                    HeadKind::Function if count == 1 && last.is_some_and(|a| self.is_simple(a)) => {
                        at(last, Place::at(Binding::ATOM), Edge::Command)
                    }
                    _ => Step::Done(Edge::Fence),
                }
            }
            Head::Missing => Step::Done(Edge::Command),
        }
    }

    /// Whether the operator character of a `ci` is an accent, such as
    /// `→` over a vector.
    pub(super) fn is_accent_symbol(&self, symbol: u32) -> bool {
        self.plain_text(symbol).is_some_and(|text| {
            tables::operator(text, Form::Postfix)
                .is_some_and(|entry| entry.properties.contains(OperatorProperties::ACCENT))
        })
    }

    /// The `type` attribute of a number, trimmed and in lowercase; empty
    /// when it has none.
    pub(super) fn number_type(&self, id: u32) -> NumberType {
        let mut buffer = [0_u8; 20];
        let Some(value) = self
            .document
            .element(id)
            .and_then(|element| self.document.attribute(element, Attr::Type, self.texts()))
        else {
            return NumberType { buffer, len: 0 };
        };
        let value = value.trim();
        let len = value.len().min(buffer.len());
        for (slot, byte) in buffer.iter_mut().zip(value.bytes()) {
            *slot = byte.to_ascii_lowercase();
        }
        NumberType { buffer, len }
    }

    /// The `base` attribute of a number, when it names a base other than
    /// ten.
    pub(super) fn number_base(&self, id: u32) -> Option<crate::tree::TextRef> {
        let element = self.document.element(id)?;
        let base = self.document.attribute_ref(element, Attr::Base)?;
        let text = self.texts().get(base).trim();
        (!text.is_empty() && text != "10").then_some(base)
    }
}

/// The `type` of a number in lowercase, held without allocating.
pub(super) struct NumberType {
    buffer: [u8; 20],
    len: usize,
}

impl NumberType {
    pub(super) fn as_str(&self) -> &str {
        self.buffer
            .get(..self.len)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or("")
    }
}

/// The edge of a name written with `text`: a letter when it is one
/// character, a name otherwise.
fn text_edge(text: &str) -> Edge {
    let mut characters = text.chars();
    match (characters.next(), characters.next()) {
        (Some(_), None) | (None, _) => Edge::Letter,
        _ => Edge::Name,
    }
}

/// Whether a notation takes bound variables and limits of its own.
/// Under any other notation, they make the operator a large operator.
pub(super) fn takes_bounds(notation: Notation) -> bool {
    matches!(
        notation,
        Notation::BigOperator { .. }
            | Notation::Function { .. }
            | Notation::Infix { big: Some(_), .. }
            | Notation::Derivative
            | Notation::PartialDerivative
            | Notation::Quantifier(_)
    )
}
