//! The conversion checks that hold for every input and need no renderer:
//! the case runner, the arbitrary input test and the fuzz targets run
//! them.

use std::iter::Peekable;
use std::str::CharIndices;
use std::time::{Duration, Instant};

use mathconv::{
    Converter, FORMATS, OptionInfo, OptionValue, Role, Source, TakenFrom, Target, Values, Workspace,
};

use crate::Outcome;

/// The longest any one conversion may take.
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    pub fixed: Duration,
    pub per_byte: Duration,
}

impl Limit {
    fn of(self, input_len: usize) -> Duration {
        self.fixed
            + self
                .per_byte
                .saturating_mul(u32::try_from(input_len).unwrap_or(u32::MAX))
    }
}

/// A converter for every pair of formats of this build and every set of
/// options in which at most one option of each format differs from its
/// default, with its target format. The options come from the formats'
/// declaration, so a new format or option is covered as it is declared.
pub fn converters() -> Vec<(Converter, Target)> {
    Source::ALL.iter().flat_map(converters_from).collect()
}

/// The converters of [`converters`] that read `source`.
pub fn converters_from(source: &Source) -> Vec<(Converter, Target)> {
    let mut converters = Vec::new();
    for target in Target::ALL {
        for source_option in variations(source.name(), Role::Source) {
            for target_option in variations(target.name(), Role::Target) {
                let options = source_option.into_iter().chain(target_option);
                if let Ok(converter) = Converter::from_names(source.name(), target.name(), options)
                {
                    converters.push((converter, *target));
                }
            }
        }
    }
    converters
}

/// A value of an option that takes any text: a preamble that defines
/// macros with and without arguments.
const SAMPLE_TEXT: &str = "\\newcommand{\\R}{\\mathbb{R}}\\def\\pair#1#2{(#1, #2)}";

/// The defaults of a format's options, then each option set to each of
/// its other values in turn.
fn variations(format: &str, role: Role) -> Vec<Option<(&'static str, OptionValue<'static>)>> {
    let options: &[OptionInfo] = FORMATS
        .iter()
        .find(|info| info.name == format && info.role == role)
        .map_or(&[], |info| info.options);
    let mut variations = vec![None];
    for option in options {
        match option.values {
            Values::Bool => {
                variations.push(Some((
                    option.name,
                    OptionValue::Bool(option.default != "true"),
                )));
            }
            Values::Choice(names) => variations.extend(
                names
                    .iter()
                    .filter(|name| **name != option.default)
                    .map(|name| Some((option.name, OptionValue::Text(name)))),
            ),
            Values::Text => variations.push(Some((option.name, OptionValue::Text(SAMPLE_TEXT)))),
        }
    }
    variations
}

/// The superscript of an item.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Superscript {
    #[default]
    None,
    Power,
    /// A run of primes, which more primes extend.
    Primes,
}

/// The scripts that the latest item at one brace depth has.
#[derive(Clone, Copy, Default)]
struct Scripts {
    sup: Superscript,
    sub: bool,
    /// A script waits for its argument, which is the next item and takes
    /// no scripts of the item before it.
    argument: bool,
}

/// The byte offset of the first script in LaTeX math that TeX rejects
/// as a second superscript or a second subscript of one item, such as
/// the second `^` in `x^2^3` or the prime in `x^2'`, which is a
/// superscript. A superscript directly after primes joins them, as in
/// `f'^2`. An item is a character, a control sequence or a braced
/// group; spaces are ignored, and the argument of a `\text` command is
/// not math.
pub fn double_script(tex: &str) -> Option<usize> {
    let mut stack = vec![Scripts::default()];
    let mut characters = tex.char_indices().peekable();
    // Whether a prime came last, which a superscript may follow and join.
    let mut after_prime = false;
    while let Some((at, character)) = characters.next() {
        let primes_end = std::mem::replace(&mut after_prime, character == '\'');
        let mut is_item = true;
        match character {
            '\\' => {
                let word = control_word(&mut characters);
                if word.starts_with("text") {
                    skip_group(&mut characters);
                }
                is_item = !matches!(word.as_str(), "limits" | "nolimits" | "displaylimits");
            }
            '{' => {
                stack.push(Scripts::default());
                is_item = false;
            }
            '}' if stack.len() > 1 => {
                stack.pop();
            }
            '^' | '_' | '\'' => {
                let top = stack.last_mut()?;
                let second = match character {
                    '^' => {
                        top.sup == Superscript::Power
                            || (top.sup == Superscript::Primes && !primes_end)
                    }
                    '_' => top.sub,
                    _ => top.sup == Superscript::Power,
                };
                if second {
                    return Some(at);
                }
                match character {
                    '^' => top.sup = Superscript::Power,
                    // A subscript between primes ends the run of primes.
                    '_' => {
                        top.sub = true;
                        if top.sup == Superscript::Primes {
                            top.sup = Superscript::Power;
                        }
                    }
                    _ => top.sup = Superscript::Primes,
                }
                top.argument = character != '\'';
                is_item = false;
            }
            _ => is_item = !character.is_whitespace(),
        }
        if is_item {
            let top = stack.last_mut()?;
            if top.argument {
                top.argument = false;
            } else {
                *top = Scripts::default();
            }
        }
    }
    None
}

/// Reads the name of the control word after a backslash, or an empty
/// name when one other character follows it.
fn control_word(characters: &mut Peekable<CharIndices<'_>>) -> String {
    let mut word = String::new();
    if characters
        .next_if(|(_, c)| !c.is_ascii_alphabetic())
        .is_none()
    {
        while let Some((_, letter)) = characters.next_if(|(_, c)| c.is_ascii_alphabetic()) {
            word.push(letter);
        }
    }
    word
}

/// Skips the braced group that follows, with the escapes inside it.
fn skip_group(characters: &mut Peekable<CharIndices<'_>>) {
    while characters.next_if(|(_, c)| c.is_whitespace()).is_some() {}
    if characters.next_if(|(_, c)| *c == '{').is_none() {
        return;
    }
    let mut depth = 1;
    while depth > 0 {
        match characters.next() {
            Some((_, '\\')) => {
                characters.next();
            }
            Some((_, '{')) => depth += 1,
            Some((_, '}')) => depth -= 1,
            Some(_) => {}
            None => return,
        }
    }
}

/// Checks the markup of output in the target format `target`: MathML
/// is a well-formed document with a `math` element at its root, and the
/// other formats hold no raw tag that a page would take for markup.
///
/// # Errors
///
/// Returns a message that describes what is wrong.
pub fn markup(target: &str, output: &str) -> Result<(), String> {
    if target == "mathml" {
        well_formed_math(output).map_err(|error| format!("{error} in {:?}", head(output)))
    } else if has_raw_tag(output) {
        Err(format!("raw tag in {:?}", head(output)))
    } else {
        Ok(())
    }
}

fn has_raw_tag(text: &str) -> bool {
    text.chars().zip(text.chars().skip(1)).any(|(first, next)| {
        first == '<' && (next.is_alphabetic() || matches!(next, '/' | '!' | '?'))
    })
}

/// Whether MathML output is a well-formed XML document whose root is a
/// `math` element.
fn well_formed_math(output: &str) -> Result<(), String> {
    let document = roxmltree::Document::parse(output).map_err(|error| format!("{error}"))?;
    let root = document.root_element().tag_name().name();
    if root == "math" {
        Ok(())
    } else {
        Err(format!("root element {root}"))
    }
}

/// Whether MathML output that is read and written again stays as it is.
///
/// # Errors
///
/// Returns the context of the first difference.
pub fn rereads_alike(output: &str) -> Result<(), String> {
    let Ok(converter) = Converter::from_names("mathml", "mathml", []) else {
        return Ok(());
    };
    let mut workspace = Workspace::new();
    let again = converter.convert(output, &mut workspace).output;
    if again == output {
        Ok(())
    } else {
        let at = output
            .bytes()
            .zip(again.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or(output.len().min(again.len()));
        let around = |text: &str| {
            let start = (0..=at.saturating_sub(60))
                .rev()
                .find(|&i| text.is_char_boundary(i))
                .unwrap_or(0);
            head(text.get(start..).unwrap_or_default())
                .chars()
                .take(140)
                .collect::<String>()
        };
        Err(format!(
            "MathML output changes when read again at byte {at}: {:?} became {:?}",
            around(output),
            around(again)
        ))
    }
}

/// A kind of output that does not come out the same when it is read
/// again in its own format: the format, a name and the test of whether
/// the output is of the kind.
pub type Exclusion = (&'static str, &'static str, fn(&str) -> bool);

/// The kinds of output that [`idempotent`] does not check: each reads
/// back as a slightly different formula, which writes differently.
pub const NOT_IDEMPOTENT: &[Exclusion] = &[
    ("latex", "a vertical bar, which pairs by context", |tex| {
        tex.contains('|') || tex.contains("\\mid") || tex.contains("\\parallel")
    }),
    ("latex", "an empty group", |tex| tex.contains("{}")),
    (
        "latex",
        "a style command around a symbol, or one after another",
        |tex| {
            style_arguments(tex)
                .any(|argument| argument.contains(|character: char| !character.is_alphanumeric()))
                || STYLE_COMMANDS
                    .iter()
                    .any(|command| tex.contains(&format!("}}{command}")))
        },
    ),
    ("latex", "a negated relation spelled with \\not", |tex| {
        tex.contains("\\not\\")
    }),
    (
        "latex",
        "a large operator under \\overset or \\underset",
        |tex| tex.contains("\\overset{") || tex.contains("\\underset{"),
    ),
    ("latex", "a script or prime on a space", |tex| {
        [r"\ _", r"\ ^", r"\ '", r"\,'", r"\,^", r"\,_"]
            .iter()
            .any(|base| tex.contains(base))
    }),
    ("latex", "text that holds a command or math", |tex| {
        tex.split("\\text{").skip(1).any(|text| {
            text.split('}')
                .next()
                .is_some_and(|text| text.contains(['\\', '$']))
        })
    }),
    (
        "latex",
        "text commands in a row, which read back as one",
        |tex| tex.contains("}\\text{"),
    ),
    ("latex", "an array, whose columns are re-derived", |tex| {
        tex.contains("\\begin{array}")
    }),
    ("latex", "a prime without the item it marks", |tex| {
        tex.starts_with('\'') || tex.contains("{'")
    }),
    ("latex", "a braced number with a script", |tex| {
        tex.split('{').skip(1).any(|rest| {
            let number = rest.trim_start_matches(|character: char| {
                character.is_ascii_digit() || character == '.'
            });
            number.len() < rest.len() && (number.starts_with("}_") || number.starts_with("}^"))
        })
    }),
    (
        "latex",
        "a stretched delimiter around an operator with limits",
        |tex| {
            tex.contains("\\left")
                && [
                    "\\max_", "\\min_", "\\sup_", "\\inf_", "\\lim_", "\\sum_", "\\prod_",
                ]
                .iter()
                .any(|operator| tex.contains(operator))
        },
    ),
    ("latex", "a relation braced as an ordinary symbol", |tex| {
        ["{<", "{>", "{=", "{:"]
            .iter()
            .any(|relation| tex.contains(relation))
    }),
    ("latex", "\\limits or \\nolimits without scripts", |tex| {
        ["\\limits", "\\nolimits"].iter().any(|command| {
            tex.split(command)
                .skip(1)
                .any(|rest| !rest.trim_start().starts_with(['_', '^']))
        })
    }),
    ("latex", "brackets that do not pair or nest deep", |tex| {
        !brackets_pair(tex_tokens(tex))
    }),
    ("text", "brackets that do not pair or nest deep", |text| {
        !brackets_pair(text.matches(|_: char| true))
    }),
    (
        "text",
        "vertical bars that pair by context: beside a fraction, or an odd number within brackets",
        |text| {
            (text.contains('/') && (text.contains(")|") || text.contains("|(")))
                || has_odd_bars(text)
        },
    ),
    (
        "text",
        "a caret or an underscore that starts no script",
        |text| {
            text.match_indices(['^', '_']).any(|(at, _)| {
                text.get(at + 1..)
                    .and_then(|rest| rest.chars().next())
                    .is_none_or(|next| next.is_whitespace() || ",;)]}^_".contains(next))
            })
        },
    ),
    (
        "text",
        "an apostrophe with a combining mark or after a symbol, which marks no item",
        |text| {
            text.match_indices('\'').any(|(at, _)| {
                let before = text.get(..at).and_then(|before| before.chars().next_back());
                let after = text.get(at + 1..).and_then(|rest| rest.chars().next());
                after.is_some_and(|next| ('\u{300}'..='\u{36f}').contains(&next))
                    || before.is_some_and(|before| {
                        !before.is_alphanumeric() && !"')]}|".contains(before)
                    })
            })
        },
    ),
    (
        "text",
        "separate letters that spell a function name after a digit",
        |text| {
            text.match_indices(|c: char| c.is_ascii_digit())
                .any(|(at, _)| {
                    let rest = text.get(at + 1..).unwrap_or_default();
                    let run = rest
                        .find(|c: char| !c.is_alphabetic())
                        .map_or(rest, |end| rest.get(..end).unwrap_or_default());
                    FUNCTION_NAMES.contains(&run)
                })
        },
    ),
    (
        "text",
        "a large operator set as an ordinary symbol, which reads as an operator",
        |text| {
            text.match_indices(LARGE_OPERATORS).any(|(at, operator)| {
                let scripts = text
                    .get(at + operator.len()..)
                    .unwrap_or_default()
                    .split(char::is_whitespace)
                    .next()
                    .unwrap_or_default();
                scripts.starts_with(['_', '^'])
                    && scripts
                        .chars()
                        .zip(scripts.chars().skip(1))
                        .any(|(close, next)| close == ')' && next.is_alphanumeric())
            })
        },
    ),
    (
        "text",
        "a slash after a tag break, which reads as an operator",
        |text| text.contains("< /"),
    ),
    (
        "text",
        "a script marker in source text: before a brace, or with a script that runs into letters or digits",
        |text| text.contains("_{") || text.contains("^{") || has_script_running_on(text),
    ),
    (
        "mathml",
        "a vertical bar, which pairs by context",
        |mathml| {
            ["|</mo>", "‖</mo>", "∣</mo>", "∥</mo>"]
                .iter()
                .any(|bar| mathml.contains(bar))
        },
    ),
    ("mathml", "a display or text style switch", |mathml| {
        mathml.contains("<mstyle displaystyle=")
    }),
    (
        "mathml",
        "a table of several columns, whose alignment is re-derived",
        |mathml| mathml.contains("<mtable") && mathml.contains("</mtd><mtd"),
    ),
    (
        "mathml",
        "an upright name that is not applied as a function",
        |mathml| mathml.matches("\u{2061}").count() < multi_letter_identifiers(mathml),
    ),
    ("mathml", "an italic partial differential", |mathml| {
        mathml.contains('𝜕')
    }),
    (
        "mathml",
        "text of spaces only or with a run of spaces",
        |mathml| {
            mathml.contains("  ")
                || mathml.split("<mtext>").skip(1).any(|rest| {
                    rest.split("</mtext>")
                        .next()
                        .is_some_and(|text| text.trim().is_empty())
                })
        },
    ),
    (
        "mathml",
        "relation characters in separate operators",
        |mathml| {
            mathml.match_indices("</mo><mo>").any(|(at, pair)| {
                mathml[..at].ends_with([':', '=', ';'])
                    && mathml[at + pair.len()..].starts_with([':', '=', '&'])
            })
        },
    ),
    (
        "mathml",
        "brackets that do not pair or nest deep",
        |mathml| {
            [
                "form=\"postfix\">(",
                "form=\"postfix\">[",
                "form=\"prefix\">)",
                "form=\"prefix\">]",
            ]
            .iter()
            .any(|reversed| mathml.contains(reversed))
                || !brackets_pair(
                    mathml
                        .split("<mo")
                        .skip(1)
                        .filter_map(|rest| rest.split_once('>'))
                        .filter_map(|(_, rest)| rest.split("</mo>").next()),
                )
        },
    ),
    (
        "mathml",
        "a LaTeX colour expression or a default attribute, which the reader drops",
        |mathml| {
            ["accentunder=\"false\"", "fence=\"false\""]
                .iter()
                .any(|attribute| mathml.contains(attribute))
                || mathml.split("color=\"").skip(1).any(|rest| {
                    let value = rest.split('"').next().unwrap_or_default();
                    let hex = value.strip_prefix('#').unwrap_or(value);
                    hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
        },
    ),
    (
        "mathml",
        "loose text with a precomposed accented letter",
        |mathml| {
            mathml.split("<mi>").skip(1).any(|rest| {
                let mut letter = rest.chars();
                matches!(
                    (letter.next(), letter.next()),
                    (
                        Some(
                            '\u{c0}'..='\u{24f}' | '\u{370}'..='\u{52f}' | '\u{1e00}'..='\u{1fff}',
                        ),
                        Some('<'),
                    )
                )
            })
        },
    ),
    (
        "mathml",
        "a fence of characters that are not delimiters",
        |mathml| {
            mathml.split("<mo ").skip(1).any(|rest| {
                rest.split_once('>').is_some_and(|(attributes, text)| {
                    attributes.contains("fence=\"true\"")
                        && !text.starts_with("</mo>")
                        && !text
                            .starts_with(|character| "()[]{}⟨⟩⟦⟧⌊⌋⌈⌉|‖∣∥/\\".contains(character))
                })
            })
        },
    ),
    (
        "mathml",
        "an operator of several invisible operators",
        |mathml| {
            mathml.split("<mo").skip(1).any(|rest| {
                let text = rest
                    .split_once('>')
                    .and_then(|(_, rest)| rest.split("</mo>").next())
                    .unwrap_or_default();
                text.chars().nth(1).is_some()
                    && text.chars().all(|c| ('\u{2061}'..='\u{2064}').contains(&c))
            })
        },
    ),
    (
        "mathml",
        "a token with combining accents in a row, beyond those set over it",
        |mathml| {
            let accent = |character: char| ('\u{300}'..='\u{36f}').contains(&character);
            mathml
                .chars()
                .zip(mathml.chars().skip(1))
                .any(|(first, second)| accent(first) && accent(second))
        },
    ),
];

/// The large operators, which take their limits as scripts in text.
const LARGE_OPERATORS: [char; 14] = [
    '∑', '∏', '∐', '∫', '∬', '∭', '∮', '⋀', '⋁', '⋂', '⋃', '⨀', '⨁', '⨂',
];

/// Whether `text` holds an odd number of vertical bars directly inside a
/// pair of brackets or outside all of them.
fn has_odd_bars(text: &str) -> bool {
    let mut counts = vec![0_usize];
    for c in text.chars() {
        match c {
            '(' | '[' | '{' => counts.push(0),
            ')' | ']' | '}' if counts.len() > 1 => {
                if counts.pop().is_some_and(|count| count % 2 == 1) {
                    return true;
                }
            }
            '|' => {
                if let Some(count) = counts.last_mut() {
                    *count += 1;
                }
            }
            _ => {}
        }
    }
    counts.iter().any(|count| count % 2 == 1)
}

/// Whether `text` holds a `^` or `_` whose script, a letter, a digit
/// or an ASCII number, runs directly into a letter or a digit, which the
/// text output would put in parentheses.
fn has_script_running_on(text: &str) -> bool {
    text.match_indices(['^', '_']).any(|(at, _)| {
        let mut rest = text.get(at + 1..).unwrap_or_default().chars().peekable();
        match rest.next() {
            Some(first) if first.is_ascii_digit() => {
                while rest
                    .peek()
                    .is_some_and(|&c| c.is_ascii_digit() || c == '.' || c == ',')
                {
                    rest.next();
                }
            }
            Some(first) if first.is_alphanumeric() => {}
            _ => return false,
        }
        rest.next().is_some_and(char::is_alphanumeric)
    })
}

/// The function names that the text reader knows.
const FUNCTION_NAMES: [&str; 32] = [
    "Pr", "arccos", "arcsin", "arctan", "arg", "cos", "cosh", "cot", "coth", "csc", "deg", "det",
    "dim", "exp", "gcd", "hom", "inf", "ker", "lg", "lim", "liminf", "limsup", "ln", "log", "max",
    "min", "sec", "sin", "sinh", "sup", "tan", "tanh",
];

/// The LaTeX commands that set the letter style of their argument.
const STYLE_COMMANDS: [&str; 9] = [
    "\\mathrm{",
    "\\mathbf{",
    "\\mathit{",
    "\\mathsf{",
    "\\mathtt{",
    "\\mathcal{",
    "\\boldsymbol{",
    "\\textbf{",
    "\\textit{",
];

/// The arguments of the LaTeX style commands in `tex`, as far as their
/// first closing brace.
fn style_arguments(tex: &str) -> impl Iterator<Item = &str> {
    STYLE_COMMANDS
        .into_iter()
        .flat_map(move |command| tex.split(command).skip(1))
        .filter_map(|rest| rest.split('}').next())
}

/// Whether every opening bracket among `symbols` is closed by the
/// matching closing bracket, in order, nested at most 16 deep. A
/// self-closing element splits into no symbol, so `\left.` and
/// `\right.` pair with anything.
fn brackets_pair<'a>(symbols: impl Iterator<Item = &'a str>) -> bool {
    const PAIRS: [(&str, &str); 8] = [
        ("(", ")"),
        ("[", "]"),
        ("{", "}"),
        ("\\{", "\\}"),
        ("⟨", "⟩"),
        ("\\langle", "\\rangle"),
        ("\\lfloor", "\\rfloor"),
        ("\\lceil", "\\rceil"),
    ];
    let mut open = Vec::new();
    for symbol in symbols {
        if PAIRS.iter().any(|(opening, _)| *opening == symbol) {
            open.push(symbol);
            if open.len() > 16 {
                return false;
            }
        } else if let Some((opening, _)) = PAIRS.iter().find(|(_, closing)| *closing == symbol)
            && open.pop() != Some(opening)
        {
            return false;
        }
    }
    open.is_empty()
}

/// The number of identifiers of more than one character in MathML.
fn multi_letter_identifiers(mathml: &str) -> usize {
    mathml
        .split("<mi>")
        .skip(1)
        .filter(|rest| {
            rest.split("</mi>")
                .next()
                .is_some_and(|name| name.chars().nth(1).is_some())
        })
        .count()
}

/// The longest output that [`idempotent`] checks. Reading it again takes
/// up to three conversions more, which inputs that make long output
/// would take past the fuzzer's timeout; the classes it finds show in
/// short output.
const IDEMPOTENT_MAX_LEN: usize = 4096;

/// Whether output that is read again in its own format comes out the
/// same: MathML byte for byte, text but for the spaces beside operators,
/// which the reader spaces as their places give them, and LaTeX as the
/// same tokens, so that only the spaces between tokens may differ, or as
/// LaTeX that reads as the same MathML, so that only braces that group
/// nothing may differ; a build without MathML output compares the tokens
/// without their braces. Display LaTeX is read again in display
/// delimiters. Only output of the converters with default options is
/// checked, none longer than [`IDEMPOTENT_MAX_LEN`] and none of a kind in
/// [`NOT_IDEMPOTENT`].
///
/// # Errors
///
/// Returns the context of the first difference.
pub fn idempotent(converter: &Converter, output: &str, display: bool) -> Result<(), String> {
    let target = converter.target();
    let format = target.name();
    if !matches!(format, "latex" | "mathml" | "text")
        || output.len() > IDEMPOTENT_MAX_LEN
        || !Source::ALL
            .iter()
            .any(|source| Converter::new(source.clone(), target).as_ref() == Ok(converter))
        || !Target::ALL.contains(&target)
    {
        return Ok(());
    }
    let Some(again) = Source::ALL
        .iter()
        .find(|source| source.name() == format)
        .and_then(|source| Converter::new(source.clone(), target).ok())
    else {
        return Ok(());
    };
    let latex = format == "latex";
    let delimit = |tex: &str| {
        if display {
            format!("$${tex}$$")
        } else {
            tex.to_owned()
        }
    };
    let input = if latex {
        delimit(output)
    } else {
        output.to_owned()
    };
    let mut workspace = Workspace::new();
    let second = again.convert(&input, &mut workspace).output.to_owned();
    let same = if latex {
        tex_tokens(output).eq(tex_tokens(&second))
            || if let Ok(to_mathml) = Converter::from_names("latex", "mathml", []) {
                let first = to_mathml.convert(&input, &mut workspace).output.to_owned();
                first == to_mathml.convert(&delimit(&second), &mut workspace).output
            } else {
                // A build without MathML output compares the tokens
                // without the braces.
                let unbraced = |token: &&str| !matches!(*token, "{" | "}");
                tex_tokens(output)
                    .filter(unbraced)
                    .eq(tex_tokens(&second).filter(unbraced))
            }
    } else if format == "text" {
        spaced_alike(output, &second)
    } else {
        second == output
    };
    // The exclusions are tested only on a difference, which is rare, so
    // that the check costs the fuzz targets little.
    if same
        || NOT_IDEMPOTENT
            .iter()
            .any(|(of, _, applies)| *of == format && applies(output))
    {
        Ok(())
    } else {
        Err(format!(
            "{format} output changes when read again: {} became {}",
            around_difference(output, &second),
            around_difference(&second, output)
        ))
    }
}

/// Whether two texts are the same but for the spaces beside an operator
/// or inside brackets: the spaces that the text reader does not read.
fn spaced_alike(text: &str, other: &str) -> bool {
    text == other || without_unread_spaces(text).eq(without_unread_spaces(other))
}

/// The characters of text without the spaces that the text reader does
/// not read: those beside a character that is not alphanumeric, except
/// the slash, the script markers, the prime, the degree sign and the
/// outer sides of brackets.
fn without_unread_spaces(text: &str) -> impl Iterator<Item = char> + '_ {
    let read_before = |c: char| c.is_alphanumeric() || "/^_')]}".contains(c);
    let read_after = |c: char| c.is_alphanumeric() || "/^_'([{".contains(c);
    let mut before = None;
    let mut characters = text.chars().peekable();
    std::iter::from_fn(move || {
        loop {
            let character = characters.next()?;
            if character.is_whitespace() {
                let after = characters.peek().copied();
                // After a closing bracket, only a space before what
                // attaches to the bracket is read.
                let closing = before.is_some_and(|c: char| ")]}".contains(c));
                if !before.is_some_and(read_before)
                    || !after.is_some_and(read_after)
                    || (closing && !after.is_some_and(|c: char| "/^_'".contains(c)))
                {
                    continue;
                }
            }
            before = Some(character);
            return Some(character);
        }
    })
}

/// The tokens of LaTeX as TeX reads them, without the spaces between
/// them: control words, control symbols and other characters.
fn tex_tokens(tex: &str) -> impl Iterator<Item = &str> {
    let mut rest = tex;
    std::iter::from_fn(move || {
        rest = rest.trim_start();
        let mut characters = rest.char_indices();
        let (_, first) = characters.next()?;
        let end = match (first, characters.next()) {
            ('\\', Some((at, next))) if next.is_ascii_alphabetic() => rest[at..]
                .find(|character: char| !character.is_ascii_alphabetic())
                .map_or(rest.len(), |len| at + len),
            ('\\', Some((at, next))) => at + next.len_utf8(),
            _ => first.len_utf8(),
        };
        let (token, after) = rest.split_at(end);
        rest = after;
        Some(token)
    })
}

/// The text around the first byte at which `text` and `other` differ.
fn around_difference(text: &str, other: &str) -> String {
    let at = text
        .bytes()
        .zip(other.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or(text.len().min(other.len()));
    let start = (0..=at.saturating_sub(60))
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0);
    format!(
        "{:?}",
        head(text.get(start..).unwrap_or_default())
            .chars()
            .take(140)
            .collect::<String>()
    )
}

/// A control character other than tab, line feed and carriage return,
/// or the byte order mark.
fn is_control(character: char) -> bool {
    (character.is_control() && !matches!(character, '\t' | '\n' | '\r')) || character == '\u{feff}'
}

/// The start of `input`, for failure messages.
fn head(input: &str) -> &str {
    let end = (0..=input.len().min(500))
        .rev()
        .find(|&end| input.is_char_boundary(end))
        .unwrap_or(0);
    input.get(..end).unwrap_or_default()
}

/// Converts `input` with every converter and checks each result. A
/// second conversion with the same workspace and a conversion with a
/// fresh one must give the same result as the first.
///
/// # Errors
///
/// Returns a message that describes the first check that fails.
pub fn check(input: &str, workspace: &mut Workspace, limit: Limit) -> Result<(), String> {
    check_with(&converters(), input, workspace, limit)
}

/// Runs the checks of [`check`] with the given converters only.
///
/// # Errors
///
/// Returns a message that describes the first check that fails.
pub fn check_with(
    converters: &[(Converter, Target)],
    input: &str,
    workspace: &mut Workspace,
    limit: Limit,
) -> Result<(), String> {
    for (converter, target) in converters {
        let (converter, target) = (converter, *target);
        let fail = |what: String| {
            format!(
                "{what}\n{converter:?}, {} bytes, starting {:?}",
                input.len(),
                head(input)
            )
        };
        let start = Instant::now();
        let result = converter.convert(input, workspace);
        let elapsed = start.elapsed();
        if elapsed >= limit.of(input.len()) {
            return Err(fail(format!("took {elapsed:?}")));
        }
        if let Err(error) = markup(target.name(), result.output) {
            return Err(fail(error));
        }
        if target.name() == "latex"
            && result.taken_from == TakenFrom::Markup
            && let Some(at) = double_script(result.output)
        {
            return Err(fail(format!(
                "a second script on one item at byte {at} of {:?}",
                head(result.output)
            )));
        }
        if result.output.chars().any(is_control) {
            return Err(fail(format!(
                "control character in {:?}",
                head(result.output)
            )));
        }
        let unaccounted: Vec<&str> = result.unaccounted().collect();
        if !unaccounted.is_empty() {
            let shown = unaccounted.get(..unaccounted.len().min(20));
            return Err(fail(format!("characters unaccounted for: {shown:?}")));
        }
        if result.fallbacks.iter().count() != result.fallbacks.len() {
            return Err(fail("the fallback count differs from the fallbacks".into()));
        }
        if result.taken_from == TakenFrom::Markup
            && result.fallbacks.is_empty()
            && result.left_out().is_empty()
            && let Err(error) = idempotent(converter, result.output, result.display)
        {
            return Err(fail(error));
        }
        let outcome = Outcome::of(&result);
        if Outcome::of(&converter.convert(input, workspace)) != outcome {
            return Err(fail(
                "converting again in the same workspace differs".into(),
            ));
        }
        if Outcome::of(&converter.convert(input, &mut Workspace::new())) != outcome {
            return Err(fail("converting in a fresh workspace differs".into()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{double_script, markup, rereads_alike};

    #[test]
    fn mathml_output_is_a_math_document() {
        assert!(markup("mathml", "<math><mi>x</mi></math>").is_ok());
        for output in [
            "",
            "<math><mi>x</math>",
            "<mrow/>",
            "<math/><math/>",
            "<math>&x;</math>",
        ] {
            assert!(markup("mathml", output).is_err(), "{output}");
        }
    }

    #[test]
    fn other_output_has_no_raw_tag() {
        assert!(markup("latex", "a < b").is_ok());
        assert!(markup("latex", "a <b").is_err());
        assert!(markup("text", "</x>").is_err());
    }

    #[test]
    fn mathml_output_rereads_as_itself() {
        // Builds without MathML on both sides have nothing to read back.
        if mathconv::Converter::from_names("mathml", "mathml", []).is_err() {
            return;
        }
        assert!(rereads_alike("<math><mi>x</mi><mo>+</mo><mn>1</mn></math>").is_ok());
        assert!(rereads_alike("<math><mrow><mi>x</mi></mrow></math>").is_err());
    }

    #[test]
    fn finds_a_second_script_on_one_item() {
        for tex in [
            "s^2'",
            "x^2^3",
            "x_1_2",
            "f'_a^b",
            "x^{a}'",
            "\\hat{x}^2'",
            "(x)^2 '",
            "x^{a^2'}",
            "\\text{a}^2'",
            "x'_1'",
            "x'_1''",
            "x^\\circ'",
            "\\sum_a^b^c",
            "\\left(x\\right)^2'",
            "\\mathrm{a}{}^{\\circ}^{\\circ}",
            "\\overbrace{x}^a^b",
            "f' ^2",
            "f'_1^2",
        ] {
            assert!(double_script(tex).is_some(), "{tex}");
        }
    }

    #[test]
    fn accepts_scripts_on_different_items() {
        for tex in [
            "s^2{}'",
            "s^2{}''",
            "x^{a'}",
            "x_a'",
            "f''",
            "W{'}_i^{\\mu}",
            "{}_6^{14}C",
            "x_a^b{}_c^d",
            "\\sum\\limits_a^b",
            "\\text{don't}'",
            "\\text{'}s\\text{'}^2\\text{'}\\mathrm{ft}\\text{'}",
            "x^2\\,'",
            "x^{2}3",
            "a'b^2",
            "\\frac{a^2}{b}^3",
            "x'_1",
            "x\\prime'",
            "x^\\alpha{}^2",
            "\\overbrace{x}^a_b",
            "{}^{\\circ}{}^{\\circ}",
            "x\\mathrm{^2}^3",
            "f'^2",
            "f_1''^{ab}",
        ] {
            assert_eq!(double_script(tex), None, "{tex}");
        }
    }
}
