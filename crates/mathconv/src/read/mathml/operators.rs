//! The operator table of content markup.
//!
//! Each row names an operator or a constant of content markup, such as
//! `plus` or `pi`, and says how lowering writes it: its notation, the
//! number of arguments it takes and, through the notation, how tightly
//! it binds its arguments. A row is found by the name of an empty
//! element, such as `<plus/>`, or by the name of a `csymbol`, such as
//! `<csymbol cd="arith1">plus</csymbol>`. Adding an operator is adding a
//! row.

/// How tightly an expression holds together, from loosest to tightest.
/// An argument that binds more loosely than its place requires is put in
/// parentheses: the sum in `a(b + c)` binds more loosely than a factor
/// of a product.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Binding(u8);

impl Binding {
    /// What extends as far as it can: a lambda, a quantifier, a sequence.
    pub const LOWEST: Self = Self(0);
    /// `⇒`, `≡`, `↦`
    pub const IMPLICATION: Self = Self(10);
    /// `∨`, `⊻`
    pub const OR: Self = Self(20);
    /// `∧`
    pub const AND: Self = Self(30);
    /// `=`, `<`, `∈`, `⊆`, `→`
    pub const RELATION: Self = Self(50);
    /// `¬`: it negates a relation only in parentheses, `¬(a = b)`.
    pub const NOT: Self = Self(55);
    /// `∪`, `∩`, `∖`
    pub const SET: Self = Self(60);
    /// `+`, `-` between two terms, `⊕`
    pub const ADDITIVE: Self = Self(70);
    /// `-` before one term
    pub const SIGN: Self = Self(75);
    /// a product, `×`, `∘`, `mod`
    pub const MULTIPLICATIVE: Self = Self(80);
    /// What runs on to the right after its operator: `\sin x`, a sum
    /// with its limits, an integral.
    pub const EXTENDS: Self = Self(85);
    /// A fraction or a root: complete in itself, but not a base.
    pub const FRACTION: Self = Self(90);
    /// A power, a script, a factorial.
    pub const SCRIPT: Self = Self(95);
    /// A token, or anything between delimiters.
    pub const ATOM: Self = Self(100);

    /// The binding just tighter than this one, which an argument needs
    /// where the same binding would read wrongly, as on the right of a
    /// difference.
    pub const fn tighter(self) -> Self {
        Self(self.0 + 1)
    }
}

/// How an operator between its arguments treats an argument of its own
/// binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chain {
    /// Without parentheses: `a + b + c`, `a ∧ b ∧ c`.
    Associative,
    /// In parentheses: `(a = b) = c`, `(A ∖ B) ∖ C`.
    Strict,
}

/// What a bound variable with lower and upper limits reads as below a
/// large operator or a function name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limits {
    /// `\sum_{i=1}^{n}`: the variable equals the lower limit.
    Equals,
    /// `\int_a^b f\,dx`: the limits alone, and the variable in a
    /// differential after the body.
    Bounds,
    /// `\lim_{x \to 0}`: the variable tends to the lower limit.
    Tends,
}

/// How an operator is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notation {
    /// A constant, written alone as an identifier: `π`, `∞`, `ℕ`.
    Constant(&'static str),
    /// The symbol between the arguments. With bound variables and
    /// limits, `big` is the large operator written instead, as `⋃` for
    /// `∪`.
    Infix {
        symbol: &'static str,
        binding: Binding,
        chain: Chain,
        big: Option<&'static str>,
    },
    /// A product: its factors side by side, or between `⋅` where side by
    /// side they would run together.
    Product,
    /// A sign before one argument, or a difference of two.
    Minus,
    /// The symbol before the one argument: `¬a`.
    Prefix {
        symbol: &'static str,
        binding: Binding,
    },
    /// The symbol after the one argument: `n!`.
    Postfix(&'static str),
    /// A function name before its arguments: `\sin x`, `\gcd(a, b)`.
    /// With bound variables and limits, they are written below the name.
    Function { name: &'static str, limits: Limits },
    /// A fraction of two arguments.
    Fraction,
    /// The first argument with the second as its superscript.
    Power,
    /// The one argument with a fixed superscript: `A^T`, `f^{-1}`.
    Mark(&'static str),
    /// A root; the index is a `degree` qualifier or a second argument.
    Root,
    /// `e` with the argument as its superscript.
    Exp,
    /// `\log` with a `logbase` qualifier as its subscript.
    Log,
    /// The arguments between two delimiters: `|x|`, `⌊x⌋`.
    Fenced(&'static str, &'static str),
    /// A line over the argument: `\overline{z}`.
    Overline,
    /// A large operator with its limits, then the body: `\sum_{i=1}^{n}`,
    /// `\int_0^1 f\,dx`.
    BigOperator {
        symbol: &'static str,
        limits: Limits,
    },
    /// `\frac{df}{dx}`, or `f'` without a bound variable.
    Derivative,
    /// `\frac{\partial^2 f}{\partial x \partial y}`, or `D_{1,2} f` with
    /// a list of indices.
    PartialDerivative,
    /// `\forall x: P`
    Quantifier(&'static str),
    /// The first argument with the second as its subscript.
    Subscript,
    /// The first argument with the second as its superscript, for a
    /// `csymbol` that is not exponentiation.
    Superscript,
    /// The first argument with the others as its subscript: `A_{i,j}`.
    Selector,
    /// `\lfloor a/b \rfloor`
    Quotient,
    /// `\binom{n}{k}`
    Binomial,
    /// `d` before the argument: the differential `dx`.
    Differential,
    /// The arguments in turn, with the symbol between them, or side by
    /// side when the symbol is empty.
    Sequence(&'static str),
    /// `\{a \mid b\}`
    SetBuilder,
    /// Nothing: a placeholder for an absent expression.
    Absent,
}

/// The number of arguments an operator takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arity {
    /// None: a constant.
    Constant,
    Unary,
    Binary,
    /// One or two, as `minus` takes.
    UnaryOrBinary,
    /// Any number.
    Any,
}

impl Arity {
    pub fn accepts(self, count: usize) -> bool {
        match self {
            Arity::Constant => count == 0,
            Arity::Unary => count == 1,
            Arity::Binary => count == 2,
            Arity::UnaryOrBinary => matches!(count, 1 | 2),
            Arity::Any => true,
        }
    }
}

/// Where a name of the table is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    /// As the name of an empty element and of a `csymbol`.
    Both,
    /// As the name of a `csymbol` only.
    Symbol,
}

/// One row of the operator table.
#[derive(Clone, Copy, Debug)]
pub struct Operator {
    pub name: &'static str,
    use_as: Use,
    pub notation: Notation,
    pub arity: Arity,
}

/// The index of a row of the operator table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperatorId(u8);

impl OperatorId {
    /// The row of the operator.
    pub fn get(self) -> Option<&'static Operator> {
        OPERATORS.get(usize::from(self.0))
    }
}

/// The operator or constant that an element name, in lowercase, names.
pub fn element(name: &[u8]) -> Option<OperatorId> {
    find(name).filter(|id| id.get().is_some_and(|row| row.use_as == Use::Both))
}

/// The operator or constant that the name of a `csymbol` names.
pub fn symbol(name: &str) -> Option<OperatorId> {
    find(name.as_bytes())
}

fn find(name: &[u8]) -> Option<OperatorId> {
    let index = OPERATORS
        .binary_search_by(|row| row.name.as_bytes().cmp(name))
        .ok()?;
    u8::try_from(index).ok().map(OperatorId)
}

const fn row(name: &'static str, notation: Notation, arity: Arity) -> Operator {
    Operator {
        name,
        use_as: Use::Both,
        notation,
        arity,
    }
}

/// A row whose name is only the name of a `csymbol`.
const fn symbol_row(name: &'static str, notation: Notation, arity: Arity) -> Operator {
    Operator {
        name,
        use_as: Use::Symbol,
        notation,
        arity,
    }
}

const fn as_symbol(operator: Operator) -> Operator {
    symbol_row(operator.name, operator.notation, operator.arity)
}

const fn constant(name: &'static str, text: &'static str) -> Operator {
    row(name, Notation::Constant(text), Arity::Constant)
}

const fn infix(
    name: &'static str,
    symbol: &'static str,
    binding: Binding,
    chain: Chain,
) -> Operator {
    row(
        name,
        Notation::Infix {
            symbol,
            binding,
            chain,
            big: None,
        },
        Arity::Any,
    )
}

/// An infix operator with a large form under bound variables.
const fn infix_big(
    name: &'static str,
    symbol: &'static str,
    binding: Binding,
    big: &'static str,
) -> Operator {
    row(
        name,
        Notation::Infix {
            symbol,
            binding,
            chain: Chain::Associative,
            big: Some(big),
        },
        Arity::Any,
    )
}

const fn relation(name: &'static str, symbol: &'static str) -> Operator {
    infix(name, symbol, Binding::RELATION, Chain::Strict)
}

const fn function(name: &'static str, text: &'static str, arity: Arity) -> Operator {
    row(
        name,
        Notation::Function {
            name: text,
            limits: Limits::Equals,
        },
        arity,
    )
}

/// A function of one argument, written with its own name.
const fn elementary(name: &'static str) -> Operator {
    function(name, name, Arity::Unary)
}

const fn fenced(name: &'static str, open: &'static str, close: &'static str) -> Operator {
    row(name, Notation::Fenced(open, close), Arity::Unary)
}

const fn big(name: &'static str, symbol: &'static str, limits: Limits) -> Operator {
    row(name, Notation::BigOperator { symbol, limits }, Arity::Any)
}

/// The table, sorted by name.
const OPERATORS: &[Operator] = &[
    fenced("abs", "|", "|"),
    symbol_row("absent", Notation::Absent, Arity::Any),
    infix_big("and", "\u{2227}", Binding::AND, "\u{22c0}"),
    relation("approx", "\u{2248}"),
    elementary("arccos"),
    elementary("arccosh"),
    elementary("arccot"),
    elementary("arccoth"),
    elementary("arccsc"),
    elementary("arccsch"),
    elementary("arcsec"),
    elementary("arcsech"),
    elementary("arcsin"),
    elementary("arcsinh"),
    elementary("arctan"),
    elementary("arctanh"),
    elementary("arg"),
    as_symbol(function("argument", "arg", Arity::Unary)),
    symbol_row("binomial", Notation::Binomial, Arity::Binary),
    as_symbol(fenced("bra", "\u{27e8}", "|")),
    fenced("card", "|", "|"),
    as_symbol(infix(
        "cartesian_product",
        "\u{d7}",
        Binding::MULTIPLICATIVE,
        Chain::Associative,
    )),
    infix(
        "cartesianproduct",
        "\u{d7}",
        Binding::MULTIPLICATIVE,
        Chain::Associative,
    ),
    symbol_row("cases", Notation::Sequence(""), Arity::Any),
    fenced("ceiling", "\u{2308}", "\u{2309}"),
    function("codomain", "codomain", Arity::Unary),
    constant("complexes", "\u{2102}"),
    infix(
        "compose",
        "\u{2218}",
        Binding::MULTIPLICATIVE,
        Chain::Associative,
    ),
    as_symbol(relation("conditional", "|")),
    symbol_row("conditional-set", Notation::SetBuilder, Arity::Binary),
    row("conjugate", Notation::Overline, Arity::Unary),
    as_symbol(big("contour-integral", "\u{222e}", Limits::Bounds)),
    elementary("cos"),
    elementary("cosh"),
    elementary("cot"),
    elementary("coth"),
    elementary("csc"),
    elementary("csch"),
    elementary("curl"),
    as_symbol(function("delay", "delay", Arity::Binary)),
    as_symbol(fenced("delimited-()", "(", ")")),
    as_symbol(fenced("delimited-[]", "[", "]")),
    as_symbol(fenced("delimited-{}", "{", "}")),
    as_symbol(fenced("delimited-\u{27e8}\u{27e9}", "\u{27e8}", "\u{27e9}")),
    function("determinant", "det", Arity::Unary),
    row("diff", Notation::Derivative, Arity::Unary),
    symbol_row("differential-d", Notation::Differential, Arity::Unary),
    as_symbol(infix(
        "direct-sum",
        "\u{2295}",
        Binding::ADDITIVE,
        Chain::Associative,
    )),
    function("divergence", "div", Arity::Unary),
    row("divide", Notation::Fraction, Arity::Binary),
    function("domain", "domain", Arity::Unary),
    as_symbol(big("double-integral", "\u{222c}", Limits::Bounds)),
    constant("emptyset", "\u{2205}"),
    relation("eq", "="),
    infix(
        "equivalent",
        "\u{2261}",
        Binding::IMPLICATION,
        Chain::Strict,
    ),
    constant("eulergamma", "\u{3b3}"),
    row("exists", Notation::Quantifier("\u{2203}"), Arity::Unary),
    row("exp", Notation::Exp, Arity::Unary),
    constant("exponentiale", "e"),
    row("factorial", Notation::Postfix("!"), Arity::Unary),
    relation("factorof", "|"),
    constant("false", "false"),
    fenced("floor", "\u{230a}", "\u{230b}"),
    as_symbol(row(
        "for-all",
        Notation::Prefix {
            symbol: "\u{2200}",
            binding: Binding::NOT,
        },
        Arity::Any,
    )),
    row("forall", Notation::Quantifier("\u{2200}"), Arity::Unary),
    symbol_row("formulae-sequence", Notation::Sequence(","), Arity::Any),
    symbol_row("fragments", Notation::Sequence(""), Arity::Any),
    function("gcd", "gcd", Arity::Any),
    relation("geq", "\u{2265}"),
    elementary("grad"),
    relation("gt", ">"),
    constant("ident", "id"),
    function("image", "image", Arity::Unary),
    function("imaginary", "\u{2111}", Arity::Unary),
    constant("imaginaryi", "i"),
    infix("implies", "\u{21d2}", Binding::IMPLICATION, Chain::Strict),
    relation("in", "\u{2208}"),
    constant("infinity", "\u{221e}"),
    big("int", "\u{222b}", Limits::Bounds),
    constant("integers", "\u{2124}"),
    infix_big("intersect", "\u{2229}", Binding::SET, "\u{22c2}"),
    row("inverse", Notation::Mark("-1"), Arity::Unary),
    as_symbol(fenced("ket", "|", "\u{27e9}")),
    function("laplacian", "\u{394}", Arity::Unary),
    function("lcm", "lcm", Arity::Any),
    relation("leq", "\u{2264}"),
    row(
        "limit",
        Notation::Function {
            name: "lim",
            limits: Limits::Tends,
        },
        Arity::Unary,
    ),
    elementary("ln"),
    row("log", Notation::Log, Arity::Unary),
    relation("lt", "<"),
    as_symbol(infix(
        "maps-to",
        "\u{21a6}",
        Binding::IMPLICATION,
        Chain::Strict,
    )),
    symbol_row("matrix", Notation::Sequence(""), Arity::Any),
    function("max", "max", Arity::Any),
    row("mean", Notation::Fenced("\u{27e8}", "\u{27e9}"), Arity::Any),
    function("median", "median", Arity::Any),
    function("min", "min", Arity::Any),
    row("minus", Notation::Minus, Arity::UnaryOrBinary),
    function("mode", "mode", Arity::Any),
    function("moment", "moment", Arity::Any),
    as_symbol(relation("much-greater-than", "\u{226b}")),
    as_symbol(relation("much-less-than", "\u{226a}")),
    constant("naturalnumbers", "\u{2115}"),
    relation("neq", "\u{2260}"),
    as_symbol(fenced("norm", "\u{2016}", "\u{2016}")),
    row(
        "not",
        Notation::Prefix {
            symbol: "\u{ac}",
            binding: Binding::NOT,
        },
        Arity::Unary,
    ),
    constant("notanumber", "NaN"),
    relation("notin", "\u{2209}"),
    relation("notprsubset", "\u{2284}"),
    relation("notsubset", "\u{2288}"),
    infix_big("or", "\u{2228}", Binding::OR, "\u{22c1}"),
    infix(
        "outerproduct",
        "\u{2297}",
        Binding::MULTIPLICATIVE,
        Chain::Associative,
    ),
    row("partialdiff", Notation::PartialDerivative, Arity::Unary),
    symbol_row("percent", Notation::Postfix("%"), Arity::Unary),
    constant("pi", "\u{3c0}"),
    infix("plus", "+", Binding::ADDITIVE, Chain::Associative),
    as_symbol(infix(
        "plus-or-minus",
        "\u{b1}",
        Binding::ADDITIVE,
        Chain::Associative,
    )),
    row("power", Notation::Power, Arity::Binary),
    constant("primes", "\u{2119}"),
    big("product", "\u{220f}", Limits::Equals),
    as_symbol(relation("proportional-to", "\u{221d}")),
    relation("prsubset", "\u{2282}"),
    row("quotient", Notation::Quotient, Arity::Binary),
    constant("rationals", "\u{211a}"),
    function("real", "\u{211c}", Arity::Unary),
    constant("reals", "\u{211d}"),
    infix("rem", "mod", Binding::MULTIPLICATIVE, Chain::Strict),
    as_symbol(infix(
        "remainder",
        "mod",
        Binding::MULTIPLICATIVE,
        Chain::Strict,
    )),
    row("root", Notation::Root, Arity::Unary),
    infix(
        "scalarproduct",
        "\u{22c5}",
        Binding::MULTIPLICATIVE,
        Chain::Associative,
    ),
    function("sdev", "\u{3c3}", Arity::Any),
    elementary("sec"),
    elementary("sech"),
    row("selector", Notation::Selector, Arity::Any),
    infix("setdiff", "\u{2216}", Binding::SET, Chain::Strict),
    as_symbol(relation("similar-to", "\u{223c}")),
    elementary("sin"),
    elementary("sinh"),
    as_symbol(fenced("size", "|", "|")),
    symbol_row("subscript", Notation::Subscript, Arity::Binary),
    relation("subset", "\u{2286}"),
    big("sum", "\u{2211}", Limits::Equals),
    symbol_row("superscript", Notation::Superscript, Arity::Binary),
    as_symbol(function("supremum", "sup", Arity::Any)),
    elementary("tan"),
    elementary("tanh"),
    relation("tendsto", "\u{2192}"),
    as_symbol(infix(
        "tensor-product",
        "\u{2297}",
        Binding::MULTIPLICATIVE,
        Chain::Associative,
    )),
    as_symbol(constant("time", "t")),
    row("times", Notation::Product, Arity::Any),
    row("transpose", Notation::Mark("T"), Arity::Unary),
    as_symbol(big("triple-integral", "\u{222d}", Limits::Bounds)),
    constant("true", "true"),
    symbol_row("unary_minus", Notation::Minus, Arity::Unary),
    infix_big("union", "\u{222a}", Binding::SET, "\u{22c3}"),
    function("variance", "Var", Arity::Any),
    infix(
        "vectorproduct",
        "\u{d7}",
        Binding::MULTIPLICATIVE,
        Chain::Associative,
    ),
    infix("xor", "\u{22bb}", Binding::OR, Chain::Associative),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_sorted_by_name_and_fit_an_id() {
        assert!(
            OPERATORS
                .windows(2)
                .all(|pair| matches!(pair, [a, b] if a.name.as_bytes() < b.name.as_bytes()))
        );
        assert!(u8::try_from(OPERATORS.len()).is_ok());
    }

    #[test]
    fn element_names_and_symbol_names_are_looked_up_apart() {
        assert!(element(b"plus").is_some());
        assert!(element(b"mrow").is_none());
        assert!(element(b"subscript").is_none());
        assert!(symbol("subscript").is_some());
        assert!(symbol("plus").is_some());
        let time = symbol("time").and_then(OperatorId::get);
        assert_eq!(time.map(|row| row.notation), Some(Notation::Constant("t")));
    }
}
