//! mathconv converts mathematical formulas from one format to another:
//! MathML to LaTeX or to plain Unicode text.
//!
//! ```
//! use mathconv::{Converter, Source, Target, Workspace};
//!
//! let converter = Converter::new(Source::default(), Target::default())?;
//! let mut workspace = Workspace::new();
//! let result = converter.convert("<math><mi>x</mi><mo>+</mo><mn>1</mn></math>", &mut workspace);
//! assert_eq!(result.output, "x + 1");
//! # Ok::<(), mathconv::ConfigError>(())
//! ```

mod ledger;
mod markup;
mod read;
mod rewrite;
mod tables;
mod tree;
mod workspace;
mod write;

pub use workspace::Workspace;

use tree::{TextRef, Texts};

/// Inputs longer than this many bytes are not converted; their result
/// has the fallback code `size-limit`. The bound keeps every text
/// position within 32 bits.
pub const MAX_INPUT_LEN: usize = 1 << 28;

/// The source format of a conversion, with its options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    MathMl(MathMlOptions),
}

impl Source {
    /// Every source format, with its default options.
    pub const ALL: [Source; 1] = [Source::MathMl(MathMlOptions {
        prefer_carried_tex: false,
        drop_labels: false,
    })];

    /// The name of the format.
    pub fn name(self) -> &'static str {
        match self {
            Source::MathMl(_) => "mathml",
        }
    }
}

impl Default for Source {
    fn default() -> Self {
        Source::MathMl(MathMlOptions::default())
    }
}

/// Options of the `mathml` source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MathMlOptions {
    /// Return the formula's suitable carried TeX, when it has some,
    /// instead of converting the markup. Belongs to the `mathml` source
    /// with the `latex` target.
    pub prefer_carried_tex: bool,
    /// Leave out the labels of table rows, such as equation numbers,
    /// which are written by default.
    pub drop_labels: bool,
}

/// The target format of a conversion, with its options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Latex(LatexOptions),
    Text,
}

impl Target {
    /// Every target format, with its default options.
    pub const ALL: [Target; 2] = [
        Target::Latex(LatexOptions {
            delimiters: Delimiters::None,
        }),
        Target::Text,
    ];

    /// The name of the format.
    pub fn name(self) -> &'static str {
        match self {
            Target::Latex(_) => "latex",
            Target::Text => "text",
        }
    }
}

impl Default for Target {
    fn default() -> Self {
        Target::Latex(LatexOptions::default())
    }
}

/// Options of the `latex` target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LatexOptions {
    pub delimiters: Delimiters,
}

/// The math delimiters around the LaTeX body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Delimiters {
    /// The body alone.
    #[default]
    None,
    /// `$…$` inline, `$$…$$` display.
    Dollar,
    /// `\(…\)` inline, `\[…\]` display.
    Paren,
}

impl Delimiters {
    pub fn name(self) -> &'static str {
        match self {
            Delimiters::None => "none",
            Delimiters::Dollar => "dollar",
            Delimiters::Paren => "paren",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Delimiters::None, Delimiters::Dollar, Delimiters::Paren]
            .into_iter()
            .find(|delimiters| delimiters.name() == name)
    }
}

/// Converts formulas from a source format to a target format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Converter {
    source: Source,
    target: Target,
}

/// A converter made with an option that does not belong to its formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConfigError {
    /// The name of the option.
    pub option: &'static str,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the option `{}` does not belong to the chosen formats",
            self.option
        )
    }
}

impl std::error::Error for ConfigError {}

/// The value of an option given by name, as a binding receives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionValue<'a> {
    Bool(bool),
    Text(&'a str),
    /// A value of any other type.
    Other,
}

/// Names of formats and options that do not describe a converter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameError {
    /// No format of this kind, `source` or `target`, has the name.
    UnknownFormat { kind: &'static str, name: String },
    /// No format has an option of this name.
    UnknownOption(String),
    /// The option takes a value of another type, named by `expected`.
    WrongType {
        option: &'static str,
        expected: &'static str,
    },
    /// The option has no value of this name.
    UnknownValue { option: &'static str, value: String },
    /// The option does not belong to the chosen formats.
    Config(ConfigError),
}

impl std::fmt::Display for NameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NameError::UnknownFormat { kind, name } => {
                let known: Vec<&str> = if *kind == "source" {
                    Source::ALL.iter().map(|format| format.name()).collect()
                } else {
                    Target::ALL.iter().map(|format| format.name()).collect()
                };
                write!(
                    f,
                    "unknown {kind} format {name:?}; expected one of {known:?}"
                )
            }
            NameError::UnknownOption(name) => write!(f, "unknown option `{name}`"),
            NameError::WrongType { option, expected } => {
                write!(f, "the option `{option}` takes a {expected}")
            }
            NameError::UnknownValue { option, value } => write!(
                f,
                "unknown value {value:?} for the option `{option}`; \
                 expected \"none\", \"dollar\" or \"paren\""
            ),
            NameError::Config(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for NameError {}

impl Converter {
    /// Makes a converter.
    ///
    /// # Errors
    ///
    /// Fails when an option does not belong to the pair of formats:
    /// `prefer_carried_tex` with the `text` target.
    pub fn new(source: Source, target: Target) -> Result<Self, ConfigError> {
        match (source, target) {
            (
                Source::MathMl(MathMlOptions {
                    prefer_carried_tex: true,
                    ..
                }),
                Target::Text,
            ) => Err(ConfigError {
                option: "prefer_carried_tex",
            }),
            _ => Ok(Self { source, target }),
        }
    }

    /// Makes a converter from the names of its formats and of its
    /// options, as the language bindings receive them: `mathml` and
    /// `latex` or `text`, with the options `prefer_carried_tex`,
    /// `drop_labels` and `delimiters`. Options left out keep their
    /// defaults.
    ///
    /// # Errors
    ///
    /// Fails for an unknown format, option or value, for a value of the
    /// wrong type, and for an option that does not belong to the formats.
    pub fn from_names<'a>(
        source: &str,
        target: &str,
        options: impl IntoIterator<Item = (&'a str, OptionValue<'a>)>,
    ) -> Result<Self, NameError> {
        let wrong_type = |option, expected| NameError::WrongType { option, expected };
        let mut mathml = MathMlOptions::default();
        let mut delimiters = None;
        for (name, value) in options {
            match (name, value) {
                ("prefer_carried_tex", OptionValue::Bool(on)) => mathml.prefer_carried_tex = on,
                ("prefer_carried_tex", _) => return Err(wrong_type("prefer_carried_tex", "bool")),
                ("drop_labels", OptionValue::Bool(on)) => mathml.drop_labels = on,
                ("drop_labels", _) => return Err(wrong_type("drop_labels", "bool")),
                ("delimiters", OptionValue::Text(chosen)) => {
                    delimiters = Some(Delimiters::from_name(chosen).ok_or_else(|| {
                        NameError::UnknownValue {
                            option: "delimiters",
                            value: chosen.to_owned(),
                        }
                    })?);
                }
                ("delimiters", _) => return Err(wrong_type("delimiters", "str")),
                _ => return Err(NameError::UnknownOption(name.to_owned())),
            }
        }
        let unknown = |kind, name: &str| NameError::UnknownFormat {
            kind,
            name: name.to_owned(),
        };
        let source = match Source::ALL
            .into_iter()
            .find(|format| format.name() == source)
        {
            Some(Source::MathMl(_)) => Source::MathMl(mathml),
            None => return Err(unknown("source", source)),
        };
        let target = match Target::ALL
            .into_iter()
            .find(|format| format.name() == target)
        {
            Some(Target::Latex(_)) => Target::Latex(LatexOptions {
                delimiters: delimiters.unwrap_or_default(),
            }),
            Some(Target::Text) if delimiters.is_none() => Target::Text,
            Some(Target::Text) => {
                return Err(NameError::Config(ConfigError {
                    option: "delimiters",
                }));
            }
            None => return Err(unknown("target", target)),
        };
        Self::new(source, target).map_err(NameError::Config)
    }

    /// The target format, with its options.
    pub fn target(&self) -> Target {
        self.target
    }

    /// Converts one formula. The result borrows from the input and from
    /// the workspace, and lives until the next conversion with that
    /// workspace.
    pub fn convert<'a>(&self, input: &'a str, workspace: &'a mut Workspace) -> Conversion<'a> {
        workspace.clear();
        let (display, taken_from) = self.run(input, workspace);
        let workspace: &'a Workspace = workspace;
        Conversion {
            output: &workspace.output,
            display,
            taken_from,
            fallbacks: Fallbacks {
                records: &workspace.fallbacks,
                texts: Texts {
                    input,
                    scratch: &workspace.scratch,
                },
            },
            #[cfg(feature = "ledger")]
            ledger: &workspace.ledger,
        }
    }

    /// Runs the stages of a conversion, leaving the output and the
    /// fallbacks in the workspace. Returns the display flag and where the
    /// output came from.
    fn run(self, input: &str, workspace: &mut Workspace) -> (bool, TakenFrom) {
        let fail = |workspace: &mut Workspace, code| {
            workspace.fallbacks.push(Recorded {
                code,
                detail: TextRef::EMPTY,
            });
            (false, TakenFrom::Markup)
        };
        if input.len() > MAX_INPUT_LEN {
            return fail(workspace, FallbackCode::SizeLimit);
        }
        let Workspace {
            document,
            tree,
            spare,
            scratch,
            marks,
            fallbacks,
            output,
            ledger,
            columns,
        } = workspace;
        let Source::MathMl(source_options) = self.source;
        let wants_carried_tex = match self.target {
            Target::Latex(options) if source_options.prefer_carried_tex => Some(options.delimiters),
            _ => None,
        };
        let Some(parsed) = read::mathml::parse(input, document, scratch, wants_carried_tex) else {
            return fail(workspace, FallbackCode::NoMath);
        };
        if let (Target::Latex(options), Some((tex, taken_from))) = (self.target, parsed.carried_tex)
        {
            let tex = Texts { input, scratch }.get(tex);
            write::latex::delimit(output, options.delimiters, parsed.display, |body| {
                body.push_str(tex);
            });
            return (parsed.display, taken_from);
        }
        let labels = !source_options.drop_labels;
        read::mathml::lower(
            input, document, tree, scratch, fallbacks, ledger, columns, labels,
        );
        rewrite::rewrite(tree, spare, marks, input, scratch, ledger);
        let texts = Texts { input, scratch };
        match self.target {
            Target::Latex(options) => {
                write::latex::delimit(output, options.delimiters, parsed.display, |body| {
                    write::latex::write(tree, texts, parsed.display, body, fallbacks, ledger);
                });
            }
            Target::Text => write::text::write(tree, texts, output, fallbacks, ledger),
        }
        ledger.settle();
        if parsed.extra_math > 0 {
            // The detail is the count of the ignored elements.
            let start = scratch.len();
            push_decimal(scratch, parsed.extra_math);
            fallbacks.push(Recorded {
                code: FallbackCode::ExtraMath,
                detail: TextRef::scratch(start, scratch.len()),
            });
        }
        (parsed.display, TakenFrom::Markup)
    }
}

/// Appends the decimal digits of `number` to `out`.
fn push_decimal(out: &mut String, number: u32) {
    if number >= 10 {
        push_decimal(out, number / 10);
    }
    out.push(char::from(b'0' + u8::try_from(number % 10).unwrap_or(0)));
}

/// The result of one conversion.
#[derive(Clone, Copy, Debug)]
pub struct Conversion<'a> {
    /// The formula in the target format.
    pub output: &'a str,
    /// Whether the formula is a display formula.
    pub display: bool,
    pub taken_from: TakenFrom,
    /// What could not be converted, in the order it was met.
    pub fallbacks: Fallbacks<'a>,
    #[cfg(feature = "ledger")]
    ledger: &'a ledger::Ledger,
}

#[cfg(feature = "ledger")]
impl<'a> Conversion<'a> {
    /// The characters of the math tree that neither reached the output
    /// nor were removed by a named step.
    pub fn unaccounted(&self) -> impl Iterator<Item = &'a str> + 'a {
        let texts = self.fallbacks.texts;
        self.ledger
            .unaccounted()
            .iter()
            .map(move |text| texts.get(*text))
    }

    /// The characters that lowering steps left out of the math tree, with
    /// the names of the steps.
    pub fn left_out(&self) -> &'a [(&'static str, char)] {
        self.ledger.left_out_characters()
    }

    /// The characters that rewrite rules removed from the math tree, with
    /// the names of the rules.
    pub fn removed(&self) -> &'a [(&'static str, char)] {
        self.ledger.removed_characters()
    }
}

/// Where the output of a conversion came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakenFrom {
    /// Converted from the markup.
    Markup,
    /// Carried TeX from a TeX annotation.
    Annotation,
    /// Carried TeX from the `alttext` attribute.
    AltText,
}

impl TakenFrom {
    pub fn name(self) -> &'static str {
        match self {
            TakenFrom::Markup => "markup",
            TakenFrom::Annotation => "annotation",
            TakenFrom::AltText => "alttext",
        }
    }
}

/// The fallbacks of a conversion.
#[derive(Clone, Copy, Debug)]
pub struct Fallbacks<'a> {
    records: &'a [Recorded],
    texts: Texts<'a>,
}

impl<'a> Fallbacks<'a> {
    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = Fallback<'a>> + 'a {
        let texts = self.texts;
        self.records.iter().map(move |record| Fallback {
            code: record.code,
            detail: texts.get(record.detail),
        })
    }
}

/// A part of the input that a conversion could not convert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fallback<'a> {
    pub code: FallbackCode,
    /// The element name, entity, character or notation concerned.
    pub detail: &'a str,
}

/// The kind of a fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallbackCode {
    NoMath,
    ExtraMath,
    UnknownElement,
    ContentMarkup,
    ElementaryMath,
    Glyph,
    ChildCount,
    ErrorElement,
    UnknownEntity,
    UnmappedCharacter,
    UnsupportedNotation,
    DepthLimit,
    SizeLimit,
}

impl FallbackCode {
    pub fn name(self) -> &'static str {
        match self {
            FallbackCode::NoMath => "no-math",
            FallbackCode::ExtraMath => "extra-math",
            FallbackCode::UnknownElement => "unknown-element",
            FallbackCode::ContentMarkup => "content-markup",
            FallbackCode::ElementaryMath => "elementary-math",
            FallbackCode::Glyph => "glyph",
            FallbackCode::ChildCount => "child-count",
            FallbackCode::ErrorElement => "error-element",
            FallbackCode::UnknownEntity => "unknown-entity",
            FallbackCode::UnmappedCharacter => "unmapped-character",
            FallbackCode::UnsupportedNotation => "unsupported-notation",
            FallbackCode::DepthLimit => "depth-limit",
            FallbackCode::SizeLimit => "size-limit",
        }
    }
}

/// A fallback as the stages record it: its code and a reference to its
/// detail.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Recorded {
    pub code: FallbackCode,
    pub detail: TextRef,
}
