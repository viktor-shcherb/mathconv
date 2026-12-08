//! Rewrites of reference TeX before it is compared with an output.
//!
//! The engine writes one canonical spelling, and an author's TeX often
//! asks for something else: an old font switch, a forced size, a sizing
//! command that the markup never records. Each rule here rewrites such a
//! choice into the spelling the style rules of the engine write, or
//! removes it where the engine writes nothing for it, so that the
//! comparison measures the engine against what the author meant. The
//! rules apply to the reference and never to an output. Each rule names
//! the style rule that justifies it.

use super::reference::{Token, emit, tokens};

/// A rewrite rule, with the style rule of the engine that justifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// `{\rm x}` is `\mathrm{x}`, and likewise `\bf`, `\it`, `\cal`,
    /// `\sf` and `\tt` (L1: variants map to fixed commands).
    FontSwitches,
    /// `{a \over b}` is `\frac{a}{b}`, `\choose` is `\binom` and `\atop`
    /// is `\genfrac` (F1, F2).
    InfixFractions,
    /// `\dfrac` and `\tfrac` are `\frac`, `\dbinom` and `\tbinom` are
    /// `\binom`: the markup records no request for a fraction style (F1,
    /// F2).
    FractionStyles,
    /// `\displaystyle`, `\textstyle`, `\scriptstyle` and
    /// `\scriptscriptstyle` are removed: no rule of the engine writes a
    /// style switch.
    StyleSwitches,
    /// `\nolimits` and `\limits` are removed except after an integral,
    /// where the engine writes `\limits` for under and over items (U1).
    Limits,
    /// `\left` and `\right` are removed around content that is not tall
    /// (B1, B2).
    LeftRight,
    /// `\big`, `\Big`, `\bigg`, `\Bigg` and their `l`, `r` and `m` forms
    /// are removed: the engine writes no manual size (B1).
    Sizes,
    /// `align`, `gather`, `multline`, `alignat` and `flalign` become the
    /// `aligned`, `gathered` or `alignedat` the engine writes, and
    /// `equation` leaves its content (M1: the environment follows from
    /// role, fences and alignment).
    Environments,
    /// `\tag` and `\tag*` are removed with their argument: the comparison
    /// leaves the labels of lines out (M4).
    Tags,
    /// A control space `\ ` and a tie `~` are `\:`, for MathML sources
    /// only: pandoc writes both as a space of 4 eighteenths, the width
    /// of `\:` (S4).
    ControlSpaces,
    /// `\ldots` is `\dots`, which the engine writes for U+2026, and
    /// `\dots` is `\cdots` where amsmath draws it so, before a binary
    /// operator, a relation or an integral, where the engine writes
    /// U+2026 as `\ldots` (C1).
    Dots,
    /// An operator name that the document defines, `\def\Tr{\operatorname{Tr}}`
    /// as the preamble for the renderers has it, is `\operatorname{Tr}`
    /// where it is used, and its definition is left out (L3).
    DefinedOperatorNames,
}

impl Rule {
    /// The rules for a LaTeX source, whose reference is the input: the
    /// choices that the engine writes in its one documented form.
    pub const LATEX: [Rule; 4] = [
        Rule::Tags,
        Rule::DefinedOperatorNames,
        Rule::Dots,
        Rule::LeftRight,
    ];

    /// Every rule, in the order they apply.
    pub const ALL: [Rule; 12] = [
        Rule::Tags,
        Rule::DefinedOperatorNames,
        Rule::Dots,
        Rule::ControlSpaces,
        Rule::Environments,
        Rule::FontSwitches,
        Rule::InfixFractions,
        Rule::FractionStyles,
        Rule::StyleSwitches,
        Rule::Limits,
        Rule::Sizes,
        Rule::LeftRight,
    ];

    /// The rules that apply when comparing drawings. Every rule except
    /// the font switches: MathJax draws `{\rm x}` as it draws
    /// `\mathrm{x}`, so rewriting the switch never changes a verdict.
    /// The other rules rewrite choices that change what is drawn: the
    /// size of a fraction or of a delimiter, the placement of limits, the
    /// style of a formula, the space around a fence and the layout of an
    /// environment.
    pub const DRAWING: [Rule; 11] = [
        Rule::Tags,
        Rule::DefinedOperatorNames,
        Rule::Dots,
        Rule::ControlSpaces,
        Rule::Environments,
        Rule::InfixFractions,
        Rule::FractionStyles,
        Rule::StyleSwitches,
        Rule::Limits,
        Rule::Sizes,
        Rule::LeftRight,
    ];

    /// The name of the rule in the scorecard.
    pub fn name(self) -> &'static str {
        match self {
            Rule::FontSwitches => "old font switches",
            Rule::InfixFractions => "infix fractions",
            Rule::FractionStyles => "fraction styles",
            Rule::StyleSwitches => "style switches",
            Rule::Limits => "limits placement",
            Rule::LeftRight => "left and right",
            Rule::Sizes => "manual sizes",
            Rule::Environments => "display environments",
            Rule::Tags => "tags",
            Rule::ControlSpaces => "control spaces",
            Rule::Dots => "dots",
            Rule::DefinedOperatorNames => "defined operator names",
        }
    }
}

/// A reference after the rules, and the rules that changed it.
pub struct Rewritten {
    pub tex: String,
    pub changed: Vec<Rule>,
}

impl Rewritten {
    /// A copy.
    pub fn clone_tex(&self) -> Self {
        Self {
            tex: self.tex.clone(),
            changed: self.changed.clone(),
        }
    }
}

/// Applies every rule to the reference, for comparing its spelling. A
/// reference that no rule changes is returned as it is.
pub fn apply(tex: &str) -> Rewritten {
    apply_rules(tex, &Rule::ALL)
}

/// Applies the rules that change what the reference draws, for comparing
/// its drawing with the output's.
pub fn apply_for_drawing(tex: &str) -> Rewritten {
    apply_rules(tex, &Rule::DRAWING)
}

/// Applies only the given rules.
pub fn apply_only(tex: &str, rules: &[Rule]) -> Rewritten {
    apply_rules(tex, rules)
}

fn apply_rules(tex: &str, rules: &[Rule]) -> Rewritten {
    let original = tokens(tex);
    let mut current = original.clone();
    let mut changed = Vec::new();
    for &rule in rules {
        let next = rewrite(rule, &current);
        if next != current {
            changed.push(rule);
            current = next;
        }
    }
    let tex = if changed.is_empty() {
        tex.to_owned()
    } else {
        emit(&current)
    };
    Rewritten { tex, changed }
}

fn rewrite(rule: Rule, tokens: &[Token]) -> Vec<Token> {
    match rule {
        Rule::Environments => environments(tokens),
        Rule::Tags => tags(tokens),
        Rule::FontSwitches => within(tokens, font_switches),
        Rule::InfixFractions => within(tokens, infix_fractions),
        Rule::FractionStyles => renamed(tokens, FRACTION_STYLES),
        Rule::StyleSwitches => removed(tokens, |_, word| STYLE_SWITCHES.contains(&word)),
        Rule::Limits => limits(tokens),
        Rule::Sizes => removed(tokens, |_, word| SIZES.contains(&word)),
        Rule::LeftRight => within(tokens, left_right),
        Rule::Dots => dots(tokens),
        Rule::DefinedOperatorNames => defined_operator_names(tokens),
        Rule::ControlSpaces => tokens
            .iter()
            .map(|token| match token {
                Token::Symbol(' ') | Token::Char('~') => Token::Symbol(':'),
                other => other.clone(),
            })
            .collect(),
    }
}

fn word(name: &str) -> Token {
    Token::Word(name.to_owned())
}

fn chars(text: &str) -> impl Iterator<Item = Token> + '_ {
    text.chars().map(Token::Char)
}

// ---------------------------------------------------------------------
// Rules that rename or remove single commands.

const FRACTION_STYLES: &[(&str, &str)] = &[
    ("dfrac", "frac"),
    ("tfrac", "frac"),
    ("dbinom", "binom"),
    ("tbinom", "binom"),
];

const STYLE_SWITCHES: &[&str] = &[
    "displaystyle",
    "textstyle",
    "scriptstyle",
    "scriptscriptstyle",
];

const SIZES: &[&str] = &[
    "big", "Big", "bigg", "Bigg", "bigl", "Bigl", "biggl", "Biggl", "bigr", "Bigr", "biggr",
    "Biggr", "bigm", "Bigm", "biggm", "Biggm",
];

/// Operators that LaTeX sets with their scripts beside them even in
/// display style, so that the engine writes `\limits` for their under
/// and over items.
const INTEGRALS: &[&str] = &[
    "int", "iint", "iiint", "iiiint", "idotsint", "oint", "oiint", "oiiint",
];

/// The tokens with `\ldots` and `\dots` in the spelling the engine
/// writes for what they draw: `\ldots` before a token where `\dots` is
/// centred, `\cdots` for `\dots` there, and `\dots` elsewhere.
fn dots(tokens: &[Token]) -> Vec<Token> {
    tokens
        .iter()
        .enumerate()
        .map(|(i, token)| match token {
            Token::Word(word) if word == "ldots" || word == "dots" => {
                let centred = tokens.get(i + 1).is_some_and(centres_dots);
                Token::Word(
                    match (word.as_str(), centred) {
                        ("ldots", true) => "ldots",
                        (_, true) => "cdots",
                        (_, false) => "dots",
                    }
                    .to_owned(),
                )
            }
            other => other.clone(),
        })
        .collect()
}

/// Whether `\dots` before `next` draws `⋯`, as the engine reads it.
fn centres_dots(next: &Token) -> bool {
    let Ok(converter) = mathconv::Converter::from_names("latex", "text", []) else {
        return false;
    };
    let input = format!("\\dots {}", next.text());
    converter
        .convert(&input, &mut mathconv::Workspace::new())
        .output
        .starts_with('\u{22ef}')
}

fn renamed(tokens: &[Token], names: &[(&str, &str)]) -> Vec<Token> {
    tokens
        .iter()
        .map(|token| match token {
            Token::Word(word) => names
                .iter()
                .find(|(from, _)| from == word)
                .map_or_else(|| token.clone(), |(_, to)| Token::Word((*to).to_owned())),
            other => other.clone(),
        })
        .collect()
}

/// The tokens without the control words that `remove` selects; it
/// receives the token before and the word.
fn removed(tokens: &[Token], remove: impl Fn(Option<&Token>, &str) -> bool) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    for token in tokens {
        if let Token::Word(word) = token
            && remove(out.last(), word)
        {
            continue;
        }
        out.push(token.clone());
    }
    out
}

fn limits(tokens: &[Token]) -> Vec<Token> {
    removed(tokens, |before, word| {
        word == "nolimits"
            || (word == "limits"
                && !matches!(before, Some(Token::Word(w)) if INTEGRALS.contains(&w.as_str())))
    })
}

// ---------------------------------------------------------------------
// Defined operator names.

/// The tokens with each `\def\name{\operatorname{…}}` left out and each
/// later use of `\name` replaced by the body of its definition.
fn defined_operator_names(tokens: &[Token]) -> Vec<Token> {
    let mut names: Vec<(String, Vec<Token>)> = Vec::new();
    let mut out = Vec::with_capacity(tokens.len());
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        if let Some((name, body, end)) = operator_definition(tokens, index) {
            names.push((name, body));
            index = end;
            continue;
        }
        index += 1;
        match token {
            Token::Word(word) => match names.iter().find(|(name, _)| name == word) {
                Some((_, body)) => out.extend(body.iter().cloned()),
                None => out.push(token.clone()),
            },
            other => out.push(other.clone()),
        }
    }
    out
}

/// The definition `\def\name{\operatorname{…}}` or with
/// `\operatorname*` at `at`: the name, the body without its outer
/// braces and the index after the definition.
fn operator_definition(tokens: &[Token], at: usize) -> Option<(String, Vec<Token>, usize)> {
    let [
        Token::Word(def),
        Token::Word(name),
        Token::Char('{'),
        Token::Word(command),
        ..,
    ] = tokens.get(at..)?
    else {
        return None;
    };
    if def != "def" || command != "operatorname" {
        return None;
    }
    let start = at + 2;
    let mut depth = 0usize;
    for (offset, token) in tokens.get(start..)?.iter().enumerate() {
        match token {
            Token::Char('{') => depth += 1,
            Token::Char('}') => {
                depth -= 1;
                if depth == 0 {
                    let end = start + offset;
                    let body = tokens.get(start + 1..end)?.to_vec();
                    return Some((name.clone(), body, end + 1));
                }
            }
            _ => {}
        }
    }
    None
}

// ---------------------------------------------------------------------
// Tags.

/// The tokens without each `\tag` and `\tag*` and its braced argument.
fn tags(tokens: &[Token]) -> Vec<Token> {
    let mut out = Vec::with_capacity(tokens.len());
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        index += 1;
        if *token != Token::Word("tag".to_owned()) {
            out.push(token.clone());
            continue;
        }
        if tokens.get(index) == Some(&Token::Char('*')) {
            index += 1;
        }
        if tokens.get(index) == Some(&Token::Char('{')) {
            let mut depth = 0_usize;
            while let Some(token) = tokens.get(index) {
                index += 1;
                match token {
                    Token::Char('{') => depth += 1,
                    Token::Char('}') => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------
// Environments.

/// The environments that only display mode accepts, with the
/// environment the engine writes for them; none for `equation`, whose
/// content is written alone.
const ENVIRONMENTS: &[(&str, Option<&str>)] = &[
    ("align", Some("aligned")),
    ("align*", Some("aligned")),
    ("flalign", Some("aligned")),
    ("flalign*", Some("aligned")),
    ("alignat", Some("alignedat")),
    ("alignat*", Some("alignedat")),
    ("gather", Some("gathered")),
    ("gather*", Some("gathered")),
    ("multline", Some("gathered")),
    ("multline*", Some("gathered")),
    ("equation", None),
    ("equation*", None),
];

fn environments(tokens: &[Token]) -> Vec<Token> {
    let mut out = Vec::with_capacity(tokens.len());
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        index += 1;
        let Token::Word(command) = token else {
            out.push(token.clone());
            continue;
        };
        if command != "begin" && command != "end" {
            out.push(token.clone());
            continue;
        }
        // The name of the environment, in braces.
        let Some((name, after)) = braced_name(tokens, index) else {
            out.push(token.clone());
            continue;
        };
        match ENVIRONMENTS.iter().find(|(from, _)| *from == name) {
            Some((_, Some(inner))) => {
                out.push(token.clone());
                out.push(Token::Char('{'));
                out.extend(chars(inner));
                out.push(Token::Char('}'));
                index = after;
            }
            Some((_, None)) => index = after,
            None => out.push(token.clone()),
        }
    }
    out
}

/// The text of a braced name that starts at `at`, and the index after
/// it.
fn braced_name(tokens: &[Token], at: usize) -> Option<(String, usize)> {
    if tokens.get(at) != Some(&Token::Char('{')) {
        return None;
    }
    let mut name = String::new();
    for (offset, token) in tokens.iter().enumerate().skip(at + 1) {
        match token {
            Token::Char('}') => return Some((name, offset + 1)),
            Token::Char(c) => name.push(*c),
            _ => return None,
        }
    }
    None
}

// ---------------------------------------------------------------------
// Rules that need the groups of the TeX.

/// A piece of TeX with its groups made explicit.
#[derive(Clone, Debug, PartialEq)]
enum Node {
    Token(Token),
    /// The items between `{` and `}`.
    Group(Vec<Node>),
    /// `\left`, its delimiter, the items, `\right` and its delimiter.
    Fence(Token, Vec<Node>, Token),
    /// A group that a rule rewrote into one command with its arguments,
    /// such as `{a \over b}` into `{\frac{a}{b}}`. It loses its braces
    /// where they are not needed.
    Unit(Vec<Node>),
}

/// Reads tokens into nodes. A `\left` without its `\right` is a token.
fn parse(tokens: &[Token]) -> Vec<Node> {
    let mut index = 0;
    items(tokens, &mut index, 0)
}

/// The items up to the `}` or `\right` that ends the list, which is left
/// for the caller.
fn items(tokens: &[Token], index: &mut usize, depth: usize) -> Vec<Node> {
    let mut out = Vec::new();
    while let Some(token) = tokens.get(*index) {
        match token {
            Token::Char('}') if depth > 0 => break,
            Token::Word(w) if w == "right" && depth > 0 => break,
            Token::Char('{') => {
                *index += 1;
                let body = items(tokens, index, depth + 1);
                if tokens.get(*index) == Some(&Token::Char('}')) {
                    *index += 1;
                    out.push(Node::Group(body));
                } else {
                    out.push(Node::Token(Token::Char('{')));
                    out.extend(body);
                }
            }
            Token::Word(w) if w == "left" => {
                let open = tokens.get(*index + 1).cloned();
                let start = *index;
                *index += 2;
                let body = items(tokens, index, depth + 1);
                let close = match (tokens.get(*index), tokens.get(*index + 1)) {
                    (Some(Token::Word(r)), Some(close)) if r == "right" => Some(close.clone()),
                    _ => None,
                };
                if let (Some(open), Some(close)) = (open, close) {
                    *index += 2;
                    out.push(Node::Fence(open, body, close));
                } else {
                    // Unpaired: the tokens stay as they are.
                    *index = start + 1;
                    out.push(Node::Token(token.clone()));
                }
            }
            other => {
                *index += 1;
                out.push(Node::Token(other.clone()));
            }
        }
    }
    out
}

fn flatten(nodes: &[Node], out: &mut Vec<Token>) {
    for node in nodes {
        match node {
            Node::Token(token) => out.push(token.clone()),
            Node::Group(body) | Node::Unit(body) => {
                out.push(Token::Char('{'));
                flatten(body, out);
                out.push(Token::Char('}'));
            }
            Node::Fence(open, body, close) => {
                out.push(word("left"));
                out.push(open.clone());
                flatten(body, out);
                out.push(word("right"));
                out.push(close.clone());
            }
        }
    }
}

/// Parses the tokens, rewrites each list of items, innermost first, and
/// writes the tokens again.
fn within(tokens: &[Token], rewrite: fn(Vec<Node>) -> Vec<Node>) -> Vec<Token> {
    let mut out = Vec::with_capacity(tokens.len());
    flatten(&rewrite_lists(parse(tokens), rewrite), &mut out);
    out
}

fn rewrite_lists(nodes: Vec<Node>, rewrite: fn(Vec<Node>) -> Vec<Node>) -> Vec<Node> {
    let nodes = nodes
        .into_iter()
        .map(|node| match node {
            Node::Group(body) => {
                let rewritten = rewrite_lists(body.clone(), rewrite);
                if rewritten != body && is_command_with_arguments(&rewritten) {
                    Node::Unit(rewritten)
                } else {
                    Node::Group(rewritten)
                }
            }
            Node::Fence(open, body, close) => {
                Node::Fence(open, rewrite_lists(body, rewrite), close)
            }
            other => other,
        })
        .collect();
    unwrap_units(rewrite(nodes))
}

/// Whether the items are one font or fraction command with all of its
/// arguments, which stands for one item without braces.
fn is_command_with_arguments(nodes: &[Node]) -> bool {
    let Some((Node::Token(Token::Word(name)), arguments)) = nodes.split_first() else {
        return false;
    };
    let expected = match name.as_str() {
        "frac" | "binom" => 2,
        "genfrac" => 6,
        name if FONT_SWITCHES.iter().any(|(_, command)| *command == name) => 1,
        _ => return false,
    };
    arguments.len() == expected && arguments.iter().all(|node| matches!(node, Node::Group(_)))
}

/// Replaces each [`Node::Unit`] by its items, except where the braces
/// bind it: after a command or a script mark, which would take only its
/// first token, and before a script mark, which would take only its
/// last.
fn unwrap_units(nodes: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(nodes.len());
    let mut iter = nodes.into_iter().peekable();
    while let Some(node) = iter.next() {
        let Node::Unit(body) = node else {
            out.push(node);
            continue;
        };
        let binds_before = matches!(
            out.last(),
            Some(Node::Token(Token::Word(_) | Token::Char('^' | '_')))
        );
        let binds_after = matches!(
            iter.peek(),
            Some(Node::Token(Token::Char('^' | '_' | '\'')))
        );
        if binds_before || binds_after {
            out.push(Node::Group(body));
        } else {
            out.extend(body);
        }
    }
    out
}

/// Whether the node is the token `\name`.
fn is_word(node: &Node, name: &str) -> bool {
    matches!(node, Node::Token(Token::Word(w)) if w == name)
}

/// Whether the node separates the cells or rows of a table.
fn separates(node: &Node) -> bool {
    matches!(node, Node::Token(Token::Char('&') | Token::Symbol('\\')))
}

/// Applies `change` to each stretch of items between the separators of
/// cells and rows: a font switch or an infix fraction reaches only to
/// the end of its cell.
fn per_cell(nodes: Vec<Node>, change: fn(Vec<Node>) -> Vec<Node>) -> Vec<Node> {
    let mut out = Vec::new();
    let mut cell = Vec::new();
    for node in nodes {
        if separates(&node) {
            out.extend(change(std::mem::take(&mut cell)));
            out.push(node);
        } else {
            cell.push(node);
        }
    }
    out.extend(change(cell));
    out
}

const FONT_SWITCHES: &[(&str, &str)] = &[
    ("rm", "mathrm"),
    ("bf", "mathbf"),
    ("it", "mathit"),
    ("cal", "mathcal"),
    ("sf", "mathsf"),
    ("tt", "mathtt"),
];

/// Turns a font switch and everything after it in the list into the
/// font command with that as its argument.
fn font_switches(nodes: Vec<Node>) -> Vec<Node> {
    per_cell(nodes, switch_fonts)
}

fn switch_fonts(nodes: Vec<Node>) -> Vec<Node> {
    let position = nodes.iter().position(|node| {
        FONT_SWITCHES
            .iter()
            .any(|(switch, _)| is_word(node, switch))
    });
    let Some(position) = position else {
        return nodes;
    };
    let mut head = nodes;
    let mut tail = head.split_off(position);
    let switch = tail.remove(0);
    let command = FONT_SWITCHES
        .iter()
        .find(|(name, _)| is_word(&switch, name))
        .map_or("mathrm", |(_, command)| command);
    head.push(Node::Token(word(command)));
    head.push(Node::Group(switch_fonts(tail)));
    head
}

/// Turns the items on both sides of `\over`, `\choose` or `\atop` into
/// the arguments of the command that the engine writes.
fn infix_fractions(nodes: Vec<Node>) -> Vec<Node> {
    per_cell(nodes, |cell| {
        let position = cell.iter().position(|node| {
            ["over", "choose", "atop"]
                .iter()
                .any(|name| is_word(node, name))
        });
        let Some(position) = position else {
            return cell;
        };
        let mut numerator = cell;
        let mut rest = numerator.split_off(position);
        let infix = rest.remove(0);
        let mut out = Vec::new();
        out.push(Node::Token(word(if is_word(&infix, "over") {
            "frac"
        } else if is_word(&infix, "choose") {
            "binom"
        } else {
            "genfrac"
        })));
        if is_word(&infix, "atop") {
            out.push(Node::Group(Vec::new()));
            out.push(Node::Group(Vec::new()));
            out.push(Node::Group(chars("0pt").map(Node::Token).collect()));
            out.push(Node::Group(Vec::new()));
        }
        out.push(Node::Group(numerator));
        out.push(Node::Group(rest));
        out
    })
}

/// Control words whose presence in a fence makes it tall, where the
/// engine writes `\left` and `\right` (B1): fractions, roots, tables,
/// under and over constructs that are not accents, and large operators.
/// The names that take limits only in display style are included, since
/// the tree of the engine, not the TeX, says whether they are set
/// below.
const TALL: &[&str] = &[
    "frac",
    "cfrac",
    "binom",
    "genfrac",
    "sqrt",
    "begin",
    "substack",
    "sum",
    "prod",
    "coprod",
    "int",
    "iint",
    "iiint",
    "iiiint",
    "idotsint",
    "oint",
    "oiint",
    "oiiint",
    "bigcup",
    "bigcap",
    "bigoplus",
    "bigotimes",
    "bigodot",
    "bigvee",
    "bigwedge",
    "biguplus",
    "bigsqcup",
    "lim",
    "limsup",
    "liminf",
    "max",
    "min",
    "sup",
    "inf",
    "det",
    "gcd",
    "Pr",
    "underset",
    "overset",
    "stackrel",
    "underbrace",
    "overbrace",
    "xrightarrow",
    "xleftarrow",
    "xmapsto",
    "xRightarrow",
    "xLeftarrow",
    "xleftrightarrow",
    "xhookrightarrow",
    "xhookleftarrow",
    "xrightharpoonup",
    "xleftharpoonup",
    "middle",
    "over",
    "choose",
    "atop",
    "above",
];

fn is_tall(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Token(Token::Word(word)) => TALL.contains(&word.as_str()),
        Node::Token(_) => false,
        Node::Group(body) | Node::Unit(body) | Node::Fence(_, body, _) => is_tall(body),
    })
}

/// Replaces each `\left … \right` pair around content that is not tall
/// by its delimiters, and leaves out a delimiter that is `.`.
fn left_right(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        match node {
            Node::Fence(open, body, close) if !is_tall(&body) => {
                let delimiter =
                    |token: Token| (token != Token::Char('.')).then_some(Node::Token(token));
                out.extend(delimiter(open));
                out.extend(body);
                out.extend(delimiter(close));
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Rule, apply, apply_for_drawing, apply_only};
    use crate::eval::reference::normalise;

    /// The normalised rewrite of a reference, so that the tests are not
    /// about white space.
    fn rewritten(tex: &str) -> String {
        normalise(&apply(tex).tex)
    }

    fn rules(tex: &str) -> Vec<Rule> {
        apply(tex).changed
    }

    #[test]
    fn a_reference_that_no_rule_changes_is_returned_as_it_is() {
        let result = apply(r"x ^ 2  +  \frac{a}{b}");
        assert_eq!(result.tex, r"x ^ 2  +  \frac{a}{b}");
        assert_eq!(result.changed, Vec::<Rule>::new());
    }

    #[test]
    fn latex_references_take_the_latex_rules() {
        let rewritten = |tex| normalise(&apply_only(tex, &Rule::LATEX).tex);
        assert_eq!(rewritten(r"a, \ldots, z"), r"a,\dots,z");
        assert_eq!(rewritten(r"a + \dots + z"), r"a+\cdots+z");
        assert_eq!(rewritten(r"a + \ldots + z"), r"a+\ldots+z");
        assert_eq!(
            rewritten(r"\def\Tr{\operatorname{Tr}}\Tr A + \Trace"),
            r"\operatorname{Tr}A+\Trace"
        );
        assert_eq!(rewritten(r"\left(x\right)\tag{1}"), r"(x)");
        assert_eq!(rewritten(r"a\ b"), r"a\ b");
    }

    #[test]
    fn control_spaces_and_ties_become_medium_spaces() {
        assert_eq!(rewritten(r"a\ b~c\,d"), r"a\:b\:c\,d");
    }

    #[test]
    fn font_switches_become_font_commands_over_their_group() {
        assert_eq!(rewritten(r"{\rm x}"), r"\mathrm{x}");
        assert_eq!(rewritten(r"a{\bf bc}d"), r"a\mathbf{bc}d");
        assert_eq!(rewritten(r"\cal L"), r"\mathcal{L}");
        assert_eq!(rewritten(r"{\it x}"), r"\mathit{x}");
        assert_eq!(rewritten(r"{\sf a}{\tt b}"), r"\mathsf{a}\mathtt{b}");
        assert_eq!(rules(r"{\rm x}"), vec![Rule::FontSwitches]);
    }

    #[test]
    fn a_font_switch_reaches_to_the_end_of_its_cell() {
        assert_eq!(
            rewritten(r"\begin{array}{cc}\bf a & b\end{array}"),
            r"\begin{array}{cc}\mathbf{a}&b\end{array}"
        );
    }

    #[test]
    fn a_later_font_switch_nests_in_the_earlier() {
        assert_eq!(rewritten(r"{\rm a \bf b}"), r"\mathrm{a\mathbf{b}}");
    }

    #[test]
    fn words_that_only_start_with_a_switch_are_kept() {
        assert_eq!(rewritten(r"\rmx \bfseries"), r"\rmx\bfseries");
        assert_eq!(rules(r"\rmx"), Vec::<Rule>::new());
    }

    #[test]
    fn infix_fractions_become_commands() {
        assert_eq!(rewritten(r"{a \over b}"), r"\frac{a}{b}");
        assert_eq!(rewritten(r"a + b \over c"), r"\frac{a+b}{c}");
        assert_eq!(rewritten(r"{n \choose k}"), r"\binom{n}{k}");
        assert_eq!(rewritten(r"{n \atop k}"), r"\genfrac{}{}{0pt}{}{n}{k}");
        assert_eq!(rules(r"{a \over b}"), vec![Rule::InfixFractions]);
    }

    #[test]
    fn an_infix_fraction_reaches_the_end_of_its_group_or_fence() {
        assert_eq!(
            rewritten(r"x \left( a \over b \right) y"),
            r"x\left(\frac{a}{b}\right)y"
        );
        assert_eq!(rewritten(r"x^{a \over b} c"), r"x^{\frac{a}{b}}c");
    }

    #[test]
    fn the_braces_of_a_rewritten_group_stay_only_where_they_bind() {
        assert_eq!(rewritten(r"a + {b \over c} + d"), r"a+\frac{b}{c}+d");
        assert_eq!(rewritten(r"{a \over b}"), r"\frac{a}{b}");
        assert_eq!(rewritten(r"{\rm x}"), r"\mathrm{x}");
        assert_eq!(rewritten(r"x^{a \over b}"), r"x^{\frac{a}{b}}");
        assert_eq!(rewritten(r"{a \over b}^2"), r"{\frac{a}{b}}^2");
        assert_eq!(rewritten(r"\sqrt{a \over b}"), r"\sqrt{\frac{a}{b}}");
        assert_eq!(rewritten(r"x^{{a \over b}}"), r"x^{\frac{a}{b}}");
        assert_eq!(rewritten(r"{\frac{a}{b}}"), r"{\frac{a}{b}}");
    }

    #[test]
    fn fraction_styles_become_plain_fractions() {
        assert_eq!(rewritten(r"\dfrac{a}{b}"), r"\frac{a}{b}");
        assert_eq!(rewritten(r"\tfrac{a}{b}"), r"\frac{a}{b}");
        assert_eq!(
            rewritten(r"\dbinom{n}{k}\tbinom{n}{k}"),
            r"\binom{n}{k}\binom{n}{k}"
        );
        assert_eq!(rules(r"\tfrac{a}{b}"), vec![Rule::FractionStyles]);
    }

    #[test]
    fn style_switches_are_removed() {
        assert_eq!(rewritten(r"\displaystyle \sum_a"), r"\sum_a");
        assert_eq!(rewritten(r"{\textstyle a}{\scriptstyle b}"), r"{a}{b}");
        assert_eq!(rewritten(r"\scriptscriptstyle c"), "c");
        assert_eq!(rules(r"\displaystyle a"), vec![Rule::StyleSwitches]);
    }

    #[test]
    fn limits_stay_only_after_an_integral() {
        assert_eq!(rewritten(r"\sum\limits_a^b"), r"\sum_a^b");
        assert_eq!(rewritten(r"\lim\limits_x"), r"\lim_x");
        assert_eq!(rewritten(r"\sum\nolimits_a"), r"\sum_a");
        assert_eq!(rewritten(r"\int\limits_a^b"), r"\int\limits_a^b");
        assert_eq!(rewritten(r"\oint\nolimits_a"), r"\oint_a");
        assert_eq!(rules(r"\int\limits_a"), Vec::<Rule>::new());
        assert_eq!(rules(r"\sum\limits_a"), vec![Rule::Limits]);
    }

    #[test]
    fn manual_sizes_are_removed_with_their_delimiter_kept() {
        assert_eq!(rewritten(r"\bigl( x \bigr)"), "(x)");
        assert_eq!(rewritten(r"\Big| x \Bigm| y \Bigg\}"), r"|x|y\}");
        assert_eq!(rewritten(r"\bigcup_i"), r"\bigcup_i");
        assert_eq!(rules(r"\big( x"), vec![Rule::Sizes]);
    }

    #[test]
    fn tags_are_removed_with_their_argument() {
        assert_eq!(rewritten(r"E=mc^2 \tag{1}"), "E=mc^2");
        assert_eq!(
            rewritten(r"\begin{align}a&=b\tag*{(2{a})}\\c&=d\end{align}"),
            r"\begin{aligned}a&=b\\c&=d\end{aligned}"
        );
        assert_eq!(rules(r"a \tag{1}"), vec![Rule::Tags]);
    }

    #[test]
    fn display_environments_become_the_inner_environments() {
        assert_eq!(
            rewritten(r"\begin{align}a&=b\\c&=d\end{align}"),
            r"\begin{aligned}a&=b\\c&=d\end{aligned}"
        );
        assert_eq!(
            rewritten(r"\begin{align*}a&=b\end{align*}"),
            r"\begin{aligned}a&=b\end{aligned}"
        );
        assert_eq!(
            rewritten(r"\begin{gather}a\\b\end{gather}"),
            r"\begin{gathered}a\\b\end{gathered}"
        );
        assert_eq!(
            rewritten(r"\begin{multline*}a\\b\end{multline*}"),
            r"\begin{gathered}a\\b\end{gathered}"
        );
        assert_eq!(
            rewritten(r"\begin{alignat}{2}a&=b&c&=d\end{alignat}"),
            r"\begin{alignedat}{2}a&=b&c&=d\end{alignedat}"
        );
        assert_eq!(rewritten(r"\begin{equation}a=b\end{equation}"), "a=b");
        assert_eq!(
            rewritten(r"\begin{aligned}a\end{aligned}"),
            r"\begin{aligned}a\end{aligned}"
        );
        assert_eq!(
            rules(r"\begin{equation*}a\end{equation*}"),
            vec![Rule::Environments]
        );
    }

    #[test]
    fn left_and_right_stay_around_tall_content_only() {
        assert_eq!(rewritten(r"\left( a + b \right)"), "(a+b)");
        assert_eq!(rewritten(r"\left\{ x \right."), r"\{x");
        assert_eq!(rewritten(r"\left. x \right|"), "x|");
        assert_eq!(
            rewritten(r"\left( \frac{a}{b} \right)"),
            r"\left(\frac{a}{b}\right)"
        );
        assert_eq!(
            rewritten(r"\left[ \sqrt{x} \right]"),
            r"\left[\sqrt{x}\right]"
        );
        assert_eq!(
            rewritten(r"\left( \begin{matrix} a \end{matrix} \right)"),
            r"\left(\begin{matrix}a\end{matrix}\right)"
        );
        assert_eq!(
            rewritten(r"\left( \lim_{x} f \right)"),
            r"\left(\lim_xf\right)"
        );
        assert_eq!(rewritten(r"\left( \left( a \right) \right)"), "((a))");
        assert_eq!(rules(r"\left( a \right)"), vec![Rule::LeftRight]);
    }

    #[test]
    fn a_fraction_written_with_over_makes_its_fence_tall() {
        assert_eq!(
            rewritten(r"\left( a \over b \right)"),
            r"\left(\frac{a}{b}\right)"
        );
    }

    #[test]
    fn an_unpaired_left_is_kept() {
        assert_eq!(rewritten(r"\left( a"), r"\left(a");
        assert_eq!(rewritten(r"a \right)"), r"a\right)");
    }

    #[test]
    fn text_is_left_alone() {
        assert_eq!(
            rewritten(r"\text{\rm a \over b}\,"),
            r"\text{\rm a \over b}\,"
        );
    }

    #[test]
    fn the_rules_for_drawing_leave_font_switches_alone() {
        assert_eq!(apply(r"{\rm x}").changed, [Rule::FontSwitches]);
        assert_eq!(apply_for_drawing(r"{\rm x}").tex, r"{\rm x}");
        assert_eq!(
            apply_for_drawing(r"\dfrac{a}{b}").changed,
            [Rule::FractionStyles]
        );
    }
}
