//! Build-time syntax highlighting of the code blocks of the documentation
//! and the pages: comments, strings, keywords, numbers, and the tags and
//! attributes of markup, as `span` elements whose classes the stylesheet
//! colours. A language it does not know is written plain.

use super::template::escape;

/// The lexical rules of a programming language.
struct Language {
    comments: &'static [&'static str],
    quotes: &'static [char],
    keywords: &'static [&'static str],
}

const PYTHON: Language = Language {
    comments: &["#"],
    quotes: &['"', '\''],
    keywords: &[
        "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
        "continue", "def", "elif", "else", "except", "finally", "for", "from", "if", "import",
        "in", "is", "lambda", "not", "or", "pass", "raise", "return", "try", "while", "with",
        "yield",
    ],
};

const RUST: Language = Language {
    comments: &["//"],
    quotes: &['"'],
    keywords: &[
        "as", "break", "const", "continue", "crate", "else", "enum", "false", "fn", "for", "if",
        "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self",
        "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
        "while",
    ],
};

const JAVASCRIPT: Language = Language {
    comments: &["//"],
    quotes: &['"', '\'', '`'],
    keywords: &[
        "async",
        "await",
        "break",
        "const",
        "continue",
        "else",
        "export",
        "false",
        "for",
        "from",
        "function",
        "if",
        "import",
        "let",
        "new",
        "null",
        "return",
        "true",
        "undefined",
        "while",
    ],
};

const SHELL: Language = Language {
    comments: &["#"],
    quotes: &['"', '\''],
    keywords: &[],
};

const DATA: Language = Language {
    comments: &["#"],
    quotes: &['"', '\''],
    keywords: &["true", "false", "null"],
};

const TEX: Language = Language {
    comments: &["%"],
    quotes: &[],
    keywords: &[],
};

/// The code highlighted as `language`, escaped for HTML.
pub fn highlight(code: &str, language: &str) -> String {
    match language {
        "python" | "py" | "pycon" => program(code, &PYTHON),
        "rust" | "rs" => program(code, &RUST),
        "js" | "javascript" | "mjs" => program(code, &JAVASCRIPT),
        "sh" | "bash" | "shell" | "console" => program(code, &SHELL),
        "toml" | "json" | "yaml" | "yml" => program(code, &DATA),
        "tex" | "latex" => program(code, &TEX),
        "xml" | "html" | "mathml" => markup(code),
        _ => escape(code),
    }
}

fn span(out: &mut String, class: &str, text: &str) {
    out.push_str("<span class=\"");
    out.push_str(class);
    out.push_str("\">");
    out.push_str(&escape(text));
    out.push_str("</span>");
}

fn identifier(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Highlights a programming language: comments to the end of the line,
/// quoted strings with backslash escapes, keywords, numbers, and in TeX
/// the control sequences.
fn program(code: &str, language: &Language) -> String {
    let mut out = String::with_capacity(code.len() * 2);
    let mut rest = code;
    while let Some(character) = rest.chars().next() {
        if let Some(comment) = language.comments.iter().find(|c| rest.starts_with(**c))
            && (*comment != "#" || !out.ends_with(|c: char| identifier(c)))
        {
            let end = rest.find('\n').unwrap_or(rest.len());
            span(&mut out, "hl-c", rest.get(..end).unwrap_or_default());
            rest = rest.get(end..).unwrap_or_default();
        } else if language.quotes.contains(&character) {
            let end = string_end(rest, character);
            span(&mut out, "hl-s", rest.get(..end).unwrap_or_default());
            rest = rest.get(end..).unwrap_or_default();
        } else if character == '\\' && language.quotes.is_empty() {
            let name = rest
                .char_indices()
                .skip(1)
                .find(|(_, c)| !c.is_ascii_alphabetic())
                .map_or(rest.len(), |(index, _)| index);
            let end = if name == 1 {
                rest.chars().nth(1).map_or(1, |c| 1 + c.len_utf8())
            } else {
                name
            };
            span(&mut out, "hl-k", rest.get(..end).unwrap_or_default());
            rest = rest.get(end..).unwrap_or_default();
        } else if identifier(character) {
            let end = rest
                .char_indices()
                .find(|(_, c)| !identifier(*c))
                .map_or(rest.len(), |(index, _)| index);
            let word = rest.get(..end).unwrap_or_default();
            if language.keywords.contains(&word) {
                span(&mut out, "hl-k", word);
            } else if character.is_ascii_digit() {
                span(&mut out, "hl-n", word);
            } else {
                out.push_str(&escape(word));
            }
            rest = rest.get(end..).unwrap_or_default();
        } else {
            out.push_str(&escape(
                rest.get(..character.len_utf8()).unwrap_or_default(),
            ));
            rest = rest.get(character.len_utf8()..).unwrap_or_default();
        }
    }
    out
}

/// The length of the string that starts `text` with `quote`, through its
/// closing quote or the end of the line.
fn string_end(text: &str, quote: char) -> usize {
    let mut escaped = false;
    for (index, character) in text.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == quote {
            return index + character.len_utf8();
        } else if character == '\n' && quote != '`' {
            return index;
        }
    }
    text.len()
}

/// Highlights XML: comments, tag names, attribute names and values, and
/// entity references.
fn markup(code: &str) -> String {
    let mut out = String::with_capacity(code.len() * 2);
    let mut rest = code;
    while !rest.is_empty() {
        if rest.starts_with("<!--") {
            let end = rest.find("-->").map_or(rest.len(), |index| index + 3);
            span(&mut out, "hl-c", rest.get(..end).unwrap_or_default());
            rest = rest.get(end..).unwrap_or_default();
        } else if rest.starts_with('<') {
            let end = rest.find('>').map_or(rest.len(), |index| index + 1);
            tag(&mut out, rest.get(..end).unwrap_or_default());
            rest = rest.get(end..).unwrap_or_default();
        } else if rest.starts_with('&') {
            let end = rest
                .find(';')
                .filter(|index| {
                    *index < 40
                        && !rest
                            .get(..*index)
                            .unwrap_or_default()
                            .contains(char::is_whitespace)
                })
                .map_or(1, |index| index + 1);
            if end > 1 {
                span(&mut out, "hl-n", rest.get(..end).unwrap_or_default());
            } else {
                out.push_str("&amp;");
            }
            rest = rest.get(end..).unwrap_or_default();
        } else {
            let end = rest.find(['<', '&']).unwrap_or(rest.len());
            out.push_str(&escape(rest.get(..end).unwrap_or_default()));
            rest = rest.get(end..).unwrap_or_default();
        }
    }
    out
}

/// One tag: its name, then attribute names and quoted values.
fn tag(out: &mut String, text: &str) {
    let name_end = text
        .char_indices()
        .skip(1)
        .find(|(index, c)| c.is_whitespace() || *c == '>' || (*c == '/' && *index > 1))
        .map_or(text.len(), |(index, _)| index);
    span(out, "hl-t", text.get(..name_end).unwrap_or_default());
    let mut rest = text.get(name_end..).unwrap_or_default();
    while let Some(character) = rest.chars().next() {
        if character == '"' || character == '\'' {
            let end = rest
                .get(1..)
                .and_then(|after| after.find(character))
                .map_or(rest.len(), |index| index + 2);
            span(out, "hl-s", rest.get(..end).unwrap_or_default());
            rest = rest.get(end..).unwrap_or_default();
        } else if character == '>' || character == '/' {
            let end = rest.len();
            span(out, "hl-t", rest.get(..end).unwrap_or_default());
            rest = "";
        } else if character.is_whitespace() || character == '=' {
            out.push_str(&escape(rest.get(..1).unwrap_or_default()));
            rest = rest.get(1..).unwrap_or_default();
        } else {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '=' || c == '>' || c == '/')
                .unwrap_or(rest.len());
            span(out, "hl-a", rest.get(..end).unwrap_or_default());
            rest = rest.get(end..).unwrap_or_default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_keywords_strings_and_comments_are_marked() {
        assert_eq!(
            highlight("import x  # c\ny = 'a\"<'", "python"),
            "<span class=\"hl-k\">import</span> x  <span class=\"hl-c\"># c</span>\n\
             y = <span class=\"hl-s\">'a&quot;&lt;'</span>"
        );
    }

    #[test]
    fn markup_tags_attributes_and_entities_are_marked() {
        assert_eq!(
            highlight("<mo stretchy=\"false\">&minus;</mo>", "xml"),
            "<span class=\"hl-t\">&lt;mo</span> <span class=\"hl-a\">stretchy</span>=\
             <span class=\"hl-s\">&quot;false&quot;</span><span class=\"hl-t\">&gt;</span>\
             <span class=\"hl-n\">&amp;minus;</span><span class=\"hl-t\">&lt;/mo</span>\
             <span class=\"hl-t\">&gt;</span>"
        );
    }

    #[test]
    fn unknown_languages_are_only_escaped() {
        assert_eq!(highlight("a < b", "text"), "a &lt; b");
        assert_eq!(
            highlight("\\frac{a}{b} % c", "latex"),
            "<span class=\"hl-k\">\\frac</span>{a}{b} <span class=\"hl-c\">% c</span>"
        );
    }
}
