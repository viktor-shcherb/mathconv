//! Comparison of LaTeX output with the reference TeX of a corpus row.
//!
//! [`normalise`] writes both strings in one conservative spelling, so
//! that string equality means the same TeX up to white space and
//! redundant braces. [`first_difference`] finds where two strings that
//! still differ part ways, which clusters disagreements.

/// Text-mode commands: white space inside their argument counts.
const TEXT_COMMANDS: &[&str] = &[
    "text", "textrm", "textbf", "textit", "textsf", "texttt", "mbox", "hbox",
];

/// What the end of a string is called in a difference.
const END: &str = "(end)";

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Token {
    /// A control word such as `\alpha`, without the backslash.
    Word(String),
    /// A control symbol such as `\,`, without the backslash.
    Symbol(char),
    /// Any other character that is not white space.
    Char(char),
    /// The braced argument of a text command, with its braces and its
    /// white space collapsed.
    Text(String),
}

impl Token {
    pub(super) fn text(&self) -> String {
        match self {
            Token::Word(word) => format!("\\{word}"),
            Token::Symbol(symbol) => format!("\\{symbol}"),
            Token::Char(character) => character.to_string(),
            Token::Text(_) => "{text}".to_owned(),
        }
    }

    fn starts_with_letter(&self) -> bool {
        matches!(self, Token::Char(c) if c.is_ascii_alphabetic())
    }

    /// Whether the token can stand alone as a script without braces.
    fn is_single(&self) -> bool {
        match self {
            Token::Word(_) | Token::Symbol(_) => true,
            Token::Char(c) => !"{}^_&#".contains(*c),
            Token::Text(_) => false,
        }
    }
}

pub(super) fn tokens(tex: &str) -> Vec<Token> {
    let chars: Vec<char> = tex.chars().collect();
    let mut out = Vec::new();
    let mut index = 0;
    let mut text_command = false;
    while let Some(&c) = chars.get(index) {
        if c.is_whitespace() {
            index += 1;
        } else if c == '\\' {
            index += 1;
            let start = index;
            while chars.get(index).is_some_and(char::is_ascii_alphabetic) {
                index += 1;
            }
            if index > start {
                let word: String = chars.get(start..index).unwrap_or_default().iter().collect();
                text_command = TEXT_COMMANDS.contains(&word.as_str());
                out.push(Token::Word(word));
            } else {
                text_command = false;
                match chars.get(index) {
                    Some(&symbol) => {
                        out.push(Token::Symbol(symbol));
                        index += 1;
                    }
                    None => out.push(Token::Char('\\')),
                }
            }
        } else if c == '{' && text_command {
            text_command = false;
            let (group, next) = text_group(&chars, index);
            out.push(Token::Text(group));
            index = next;
        } else {
            text_command = false;
            out.push(Token::Char(c));
            index += 1;
        }
    }
    out
}

/// The braced group that starts at `start`, with runs of white space
/// reduced to one space, and the index after it.
fn text_group(chars: &[char], start: usize) -> (String, usize) {
    let mut group = String::new();
    let mut depth = 0_usize;
    let mut index = start;
    while let Some(&c) = chars.get(index) {
        index += 1;
        match c {
            '\\' => {
                group.push(c);
                if let Some(&next) = chars.get(index) {
                    group.push(next);
                    index += 1;
                }
                continue;
            }
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if c.is_whitespace() {
            if !group.ends_with(' ') {
                group.push(' ');
            }
        } else {
            group.push(c);
        }
        if depth == 0 {
            break;
        }
    }
    (group, index)
}

/// Commands that take exactly one argument and no optional argument:
/// the font and accent commands. A script that is one of them with its
/// argument needs no braces.
const ONE_ARGUMENT: &[&str] = &[
    "mathrm",
    "mathbf",
    "mathit",
    "mathsf",
    "mathtt",
    "mathbb",
    "mathcal",
    "mathfrak",
    "mathscr",
    "boldsymbol",
    "operatorname",
    "hat",
    "bar",
    "vec",
    "tilde",
    "dot",
    "ddot",
    "overline",
    "underline",
];

/// Whether the tokens are one token, or a one-argument command with its
/// braced argument.
fn is_one_unit(tokens: &[Token]) -> bool {
    match tokens {
        [single] => single.is_single(),
        [Token::Word(word), Token::Text(_)] => TEXT_COMMANDS.contains(&word.as_str()),
        [Token::Word(word), Token::Char('{'), .., Token::Char('}')] => {
            ONE_ARGUMENT.contains(&word.as_str())
                && is_one_group(tokens.get(1..).unwrap_or_default())
        }
        _ => false,
    }
}

/// Whether the tokens are one braced group: the first brace closes at
/// the last token.
fn is_one_group(tokens: &[Token]) -> bool {
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate() {
        match token {
            Token::Char('{') => depth += 1,
            Token::Char('}') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index + 1 == tokens.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// The index of the brace that closes the one that opens at `open`.
fn closing(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        match token {
            Token::Char('{') => depth += 1,
            Token::Char('}') => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// Drops the braces of a script that is one unit: `x^{2}` becomes `x^2`
/// and `x_{\text{a}}` becomes `x_\text{a}`.
fn unbrace_scripts(tokens: &[Token]) -> Vec<Token> {
    let mut out = Vec::with_capacity(tokens.len());
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        out.push(token.clone());
        index += 1;
        if !matches!(token, Token::Char('^' | '_')) || tokens.get(index) != Some(&Token::Char('{'))
        {
            continue;
        }
        if let Some(close) = closing(tokens, index)
            && let Some(inside) = tokens.get(index + 1..close)
            && is_one_unit(inside)
        {
            out.extend_from_slice(inside);
            index = close + 1;
        }
    }
    out
}

fn normalised_tokens(tex: &str) -> Vec<Token> {
    unbrace_scripts(&tokens(tex))
}

/// The TeX written in one spelling that keeps its meaning:
///
/// - white space is removed, except one space after a control word that
///   a letter follows, and inside the argument of a text command, where
///   runs of white space become one space;
/// - the braces of a script that is one token, or one font or accent
///   command with its argument, are removed, so `x^{2}` becomes `x^2`.
pub fn normalise(tex: &str) -> String {
    emit(&normalised_tokens(tex))
}

/// The TeX that the tokens spell: no white space except one space after
/// a control word that a letter follows.
pub(super) fn emit(tokens: &[Token]) -> String {
    let mut out = String::new();
    let mut word = false;
    for token in tokens {
        if word && token.starts_with_letter() {
            out.push(' ');
        }
        word = matches!(token, Token::Word(_));
        match token {
            Token::Text(group) => out.push_str(group),
            other => out.push_str(&other.text()),
        }
    }
    out
}

/// The first token at which the normalised strings differ, as the
/// output's token and the reference's token. A string that ends first
/// gives `(end)`.
pub fn first_difference(output: &str, reference: &str) -> (String, String) {
    let output = normalised_tokens(output);
    let reference = normalised_tokens(reference);
    let at = output
        .iter()
        .zip(&reference)
        .take_while(|(a, b)| a == b)
        .count();
    let show = |tokens: &[Token]| tokens.get(at).map_or_else(|| END.to_owned(), Token::text);
    (show(&output), show(&reference))
}

#[cfg(test)]
mod tests {
    use super::{first_difference, normalise};

    #[test]
    fn white_space_is_removed_except_after_a_control_word_before_a_letter() {
        assert_eq!(normalise(r" a + b "), "a+b");
        assert_eq!(normalise(r"\alpha  x"), r"\alpha x");
        assert_eq!(normalise(r"\alpha 2"), r"\alpha2");
        assert_eq!(normalise(r"\alpha \beta"), r"\alpha\beta");
    }

    #[test]
    fn text_keeps_one_space_per_run() {
        assert_eq!(normalise(r"\text{if   x}"), r"\text{if x}");
        assert_eq!(normalise(r"\text {a { b } c}"), r"\text{a { b } c}");
    }

    #[test]
    fn braces_of_a_single_token_script_are_removed() {
        assert_eq!(normalise("x^{2}"), "x^2");
        assert_eq!(normalise("x_{ i }^{ n }"), "x_i^n");
        assert_eq!(normalise(r"x^{\alpha}y"), r"x^\alpha y");
        assert_eq!(normalise("x^{23}"), "x^{23}");
        assert_eq!(normalise(r"K_{\text{p}}"), r"K_\text{p}");
        assert_eq!(normalise(r"x_{\mathrm{res}}"), r"x_\mathrm{res}");
        assert_eq!(normalise(r"x_{\alpha{y}}"), r"x_{\alpha{y}}");
        assert_eq!(normalise(r"x_{\mathrm{a}{y}}"), r"x_{\mathrm{a}{y}}");
        assert_eq!(normalise(r"\frac{a}{b}"), r"\frac{a}{b}");
        assert_eq!(normalise("{x}_1"), "{x}_1");
    }

    #[test]
    fn difference_names_the_first_differing_tokens() {
        assert_eq!(
            first_difference(r"\sum\limits_{i}", r"\sum_{i}"),
            (r"\limits".to_owned(), "_".to_owned())
        );
        assert_eq!(
            first_difference(r"a + \mathrm{d} x", "a+dx"),
            (r"\mathrm".to_owned(), "d".to_owned())
        );
        assert_eq!(
            first_difference("a", "a b"),
            ("(end)".to_owned(), "b".to_owned())
        );
    }
}
