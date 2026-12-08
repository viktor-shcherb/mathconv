//! The LaTeX reader: parse into the LaTeX tree, with macros expanded,
//! then lower it into the math tree.

mod commands;
mod lex;
mod lower;
pub mod macros;
mod parse;
mod syntax;

use super::{Build, Parsed, Reader};
use crate::tree::TextRef;
use crate::{FallbackCode, LatexSourceOptions, Recorded};
use lex::{LexBuffers, Lexer};
use macros::{Definition, Macros};
use parse::Parser;
use syntax::Syntax;

/// The reader of the `latex` source.
pub struct Latex;

/// The LaTeX tree, the buffers of the lexer, the formula's definitions
/// and the fallbacks of parsing.
#[derive(Debug, Default)]
pub struct Buffers {
    syntax: Syntax,
    lex: LexBuffers,
    definitions: Vec<Definition>,
    fallbacks: Vec<Recorded>,
    /// Whether the formula is a display formula.
    display: bool,
}

impl Reader for Latex {
    type Options = LatexSourceOptions;
    type Buffers = Buffers;

    /// Finds the body of the formula inside its delimiters, which also
    /// give the display flag, and parses it.
    fn parse(
        options: &LatexSourceOptions,
        input: &str,
        buffers: &mut Buffers,
        scratch: &mut String,
        _carried_tex: Option<&dyn Fn(&str) -> bool>,
    ) -> Option<Parsed> {
        let Buffers {
            syntax,
            lex,
            definitions,
            fallbacks,
            display,
        } = buffers;
        definitions.clear();
        fallbacks.clear();
        let delimited = delimited(input);
        *display = delimited.display;
        let macros = Macros {
            local: definitions,
            preamble: options.preamble.get(),
        };
        let lexer = Lexer::new(input, delimited.body, scratch, macros, lex);
        let mut parser = Parser::new(lexer, syntax, fallbacks, delimited.display);
        let root = parser.formula();
        parser.syntax.root = root;
        for name in parser.lex.stopped() {
            parser.fallbacks.push(Recorded {
                code: FallbackCode::MacroLimit,
                detail: name,
            });
        }
        Some(Parsed {
            display: delimited.display,
            carried_tex: None,
            last: (delimited.extra > 0).then_some((FallbackCode::ExtraMath, delimited.extra)),
        })
    }

    fn lower(options: &LatexSourceOptions, input: &str, buffers: &mut Buffers, build: Build<'_>) {
        build.fallbacks.append(&mut buffers.fallbacks);
        lower::lower(
            input,
            &buffers.syntax,
            build,
            !options.drop_labels,
            buffers.display,
        );
    }
}

/// The body of a formula and what its delimiters say.
struct Delimited {
    body: TextRef,
    display: bool,
    /// The number of formulas after the closing delimiter.
    extra: u32,
}

/// The body of the input: the text between the delimiters that enclose
/// it, `$…$`, `$$…$$`, `\(…\)`, `\[…\]`, or an environment of a display
/// such as `equation`, which stays part of the body; otherwise the whole
/// input. Delimiters around a body that begins and ends with an
/// environment of a display make a display too. Text after the closing delimiter is not converted; the formulas
/// in it are counted.
fn delimited(input: &str) -> Delimited {
    let trimmed_start = input.len() - input.trim_start().len();
    let rest = input.get(trimmed_start..).unwrap_or("");
    let whole = Delimited {
        body: TextRef::input(0, input.len()),
        display: false,
        extra: 0,
    };
    let (open, close, display) = if rest.starts_with("$$") {
        ("$$", "$$", true)
    } else if rest.starts_with('$') {
        ("$", "$", false)
    } else if rest.starts_with("\\[") {
        ("\\[", "\\]", true)
    } else if rest.starts_with("\\(") {
        ("\\(", "\\)", false)
    } else if let Some(name) = environment_name(rest)
        && commands::is_display_environment(name)
    {
        // The environment is part of the body; it is a display.
        return Delimited {
            display: true,
            ..whole
        };
    } else {
        return whole;
    };
    let start = trimmed_start + open.len();
    let Some(length) = closing(input.get(start..).unwrap_or(""), close) else {
        return whole;
    };
    let after = input.get(start + length + close.len()..).unwrap_or("");
    let body = input.get(start..start + length).unwrap_or("");
    Delimited {
        body: TextRef::input(start, start + length),
        display: display || is_one_display_environment(body),
        extra: count_formulas(after),
    }
}

/// Whether `body` begins and ends with an environment of a display, such
/// as `align`, which makes the formula a display whatever delimiters
/// enclose it.
fn is_one_display_environment(body: &str) -> bool {
    let body = body.trim();
    environment_name(body).is_some_and(|name| {
        commands::is_display_environment(name)
            && body
                .strip_suffix('}')
                .and_then(|rest| rest.strip_suffix(name))
                .and_then(|rest| rest.trim_end().strip_suffix('{'))
                .is_some_and(|rest| rest.trim_end().ends_with("\\end"))
    })
}

/// The name of the environment that `text` begins, if it begins with
/// `\begin{name}`.
fn environment_name(text: &str) -> Option<&str> {
    let rest = text
        .strip_prefix("\\begin")?
        .trim_start()
        .strip_prefix('{')?;
    rest.get(..rest.find('}')?).map(str::trim)
}

/// The length of the body before the closing delimiter `close`: the
/// first one that no backslash escapes, outside comments and groups.
fn closing(text: &str, close: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut depth = 0_u32;
    while let Some(&byte) = bytes.get(index) {
        match byte {
            b'{' => {
                depth += 1;
                index += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                index += 1;
            }
            _ if depth > 0 && byte != b'\\' && byte != b'%' => index += 1,
            b'\\'
                if depth == 0
                    && close.starts_with('\\')
                    && text.get(index..)?.starts_with(close) =>
            {
                return Some(index);
            }
            b'\\' => index += 2,
            b'%' => {
                index += text.get(index..)?.find('\n').unwrap_or(text.len() - index);
            }
            b'$' if text.get(index..)?.starts_with(close) => return Some(index),
            _ => index += 1,
        }
    }
    None
}

/// The number of formulas in delimiters in text after a formula.
fn count_formulas(text: &str) -> u32 {
    let mut count = 0;
    let mut rest = text;
    while let Some(at) = rest.find(['$', '\\']) {
        let tail = rest.get(at..).unwrap_or("");
        let (open, close) = if tail.starts_with("$$") {
            ("$$", "$$")
        } else if tail.starts_with('$') {
            ("$", "$")
        } else if tail.starts_with("\\[") {
            ("\\[", "\\]")
        } else if tail.starts_with("\\(") {
            ("\\(", "\\)")
        } else {
            rest = tail.get(2.min(tail.len())..).unwrap_or("");
            continue;
        };
        let inner = tail.get(open.len()..).unwrap_or("");
        match closing(inner, close) {
            Some(length) => {
                count += 1;
                rest = inner.get(length + close.len()..).unwrap_or("");
            }
            None => break,
        }
    }
    count
}
