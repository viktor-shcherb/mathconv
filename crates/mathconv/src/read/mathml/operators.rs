//! The operator table of content markup: every empty element that names
//! an operator or a constant, such as `plus` or `pi`.

/// The index of a row of the operator table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperatorId(u8);

/// The element names of the operators and constants, sorted.
const NAMES: &[&str] = &[
    "abs",
    "and",
    "approx",
    "arccos",
    "arccosh",
    "arccot",
    "arccoth",
    "arccsc",
    "arccsch",
    "arcsec",
    "arcsech",
    "arcsin",
    "arcsinh",
    "arctan",
    "arctanh",
    "arg",
    "card",
    "cartesianproduct",
    "ceiling",
    "codomain",
    "complexes",
    "compose",
    "conjugate",
    "cos",
    "cosh",
    "cot",
    "coth",
    "csc",
    "csch",
    "curl",
    "determinant",
    "diff",
    "divergence",
    "divide",
    "domain",
    "emptyset",
    "eq",
    "equivalent",
    "eulergamma",
    "exists",
    "exp",
    "exponentiale",
    "factorial",
    "factorof",
    "false",
    "floor",
    "forall",
    "gcd",
    "geq",
    "grad",
    "gt",
    "ident",
    "image",
    "imaginary",
    "imaginaryi",
    "implies",
    "in",
    "infinity",
    "int",
    "integers",
    "intersect",
    "inverse",
    "laplacian",
    "lcm",
    "leq",
    "limit",
    "ln",
    "log",
    "lt",
    "max",
    "mean",
    "median",
    "min",
    "minus",
    "mode",
    "moment",
    "naturalnumbers",
    "neq",
    "not",
    "notanumber",
    "notin",
    "notprsubset",
    "notsubset",
    "or",
    "outerproduct",
    "partialdiff",
    "pi",
    "plus",
    "power",
    "primes",
    "product",
    "prsubset",
    "quotient",
    "rationals",
    "real",
    "reals",
    "rem",
    "root",
    "scalarproduct",
    "sdev",
    "sec",
    "sech",
    "selector",
    "setdiff",
    "sin",
    "sinh",
    "subset",
    "sum",
    "tan",
    "tanh",
    "tendsto",
    "times",
    "transpose",
    "true",
    "union",
    "variance",
    "vectorproduct",
    "xor",
];

/// The operator or constant that an element name, in lowercase, names.
pub fn element(name: &[u8]) -> Option<OperatorId> {
    let index = NAMES
        .binary_search_by(|known| known.as_bytes().cmp(name))
        .ok()?;
    u8::try_from(index).ok().map(OperatorId)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_and_fit_an_id() {
        assert!(NAMES.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(u8::try_from(NAMES.len()).is_ok());
        assert!(element(b"plus").is_some());
        assert!(element(b"mrow").is_none());
    }
}
