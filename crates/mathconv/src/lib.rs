//! mathconv converts mathematical formulas from one format to another:
//! MathML or LaTeX to LaTeX or to plain Unicode text.
//!
//! Each reader and each writer is built by a Cargo feature of its own,
//! named `read-<format>` or `write-<format>`, and the default features
//! build all of them. A build needs at least one reader and one writer.
//!
//! ```
//! use mathconv::{Converter, Source, Target, Workspace};
//!
//! # #[cfg(all(feature = "read-mathml", feature = "write-latex"))]
//! # {
//! let converter = Converter::new(Source::default(), Target::default())?;
//! let mut workspace = Workspace::new();
//! let result = converter.convert("<math><mi>x</mi><mo>+</mo><mn>1</mn></math>", &mut workspace);
//! assert_eq!(result.output, "x + 1");
//! # }
//! # Ok::<(), mathconv::ConfigError>(())
//! ```

// A build without the default features may leave out the formats that
// some shared code serves; the default build still reports dead code.
#![cfg_attr(not(feature = "default"), allow(dead_code))]

#[cfg(not(any(feature = "read-mathml", feature = "read-latex", feature = "read-text")))]
compile_error!("mathconv needs a reader: enable a `read-<format>` feature, such as `read-mathml`");
#[cfg(not(any(
    feature = "write-latex",
    feature = "write-text",
    feature = "write-mathml"
)))]
compile_error!("mathconv needs a writer: enable a `write-<format>` feature, such as `write-latex`");

mod formats;
mod ledger;
// The scanner of the readers of formats written in XML.
#[cfg(feature = "read-mathml")]
mod markup;
mod read;
mod rewrite;
mod tables;
mod tree;
mod workspace;
mod write;

pub use formats::{
    ConfigError, Delimiters, FORMATS, FormatInfo, FormatOptions, LatexOptions, LatexSourceOptions,
    MathMlOptions, MathMlSourceOptions, NameError, OptionInfo, OptionValue, Preamble, Role, Source,
    Target, TextOptions, TextSourceOptions, Values,
};
pub use workspace::Workspace;

use tree::{TextRef, Texts};

/// Inputs longer than this many bytes are not converted; their result
/// has the fallback code `size-limit`. The bound keeps every text
/// position within 32 bits.
pub const MAX_INPUT_LEN: usize = 1 << 28;

/// Converts formulas from a source format to a target format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Converter {
    source: Source,
    target: Target,
    /// The rewrite rules that belong to the pair of formats, one bit per
    /// rule.
    rules: u32,
}

impl Default for Converter {
    fn default() -> Self {
        Self::of(Source::default(), Target::default())
    }
}

impl Converter {
    /// Makes a converter.
    ///
    /// # Errors
    ///
    /// Fails when an option does not belong to the pair of formats:
    /// `prefer_carried_tex` with a target that does not take carried TeX,
    /// such as `text`.
    pub fn new(source: Source, target: Target) -> Result<Self, ConfigError> {
        if source.prefers_carried_tex() && !target.takes_carried_tex() {
            return Err(ConfigError {
                option: "prefer_carried_tex",
            });
        }
        Ok(Self::of(source, target))
    }

    fn of(source: Source, target: Target) -> Self {
        let rules = rewrite::rules_for(source.name(), target.name());
        Self {
            source,
            target,
            rules,
        }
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
    fn run(&self, input: &str, workspace: &mut Workspace) -> (bool, TakenFrom) {
        let fail = |workspace: &mut Workspace, code| {
            workspace.output.push_str(self.target.no_formula());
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
            readers,
            tree,
            spare,
            scratch,
            rewrite,
            fallbacks,
            output,
            ledger,
        } = workspace;
        let target = self.target;
        let accepts = |tex: &str| target.accepts_carried_tex(tex);
        let carried_tex: Option<&dyn Fn(&str) -> bool> =
            self.source.prefers_carried_tex().then_some(&accepts);
        let Some(parsed) = self.source.parse(input, readers, scratch, carried_tex) else {
            return fail(workspace, FallbackCode::NoMath);
        };
        if let Some((tex, taken_from)) = parsed.carried_tex {
            let tex = Texts { input, scratch }.get(tex);
            target.write_carried_tex(tex, parsed.display, output);
            return (parsed.display, taken_from);
        }
        self.source.lower(
            input,
            readers,
            read::Build {
                tree,
                scratch,
                fallbacks,
                ledger,
            },
        );
        rewrite::rewrite(tree, spare, rewrite, input, scratch, ledger, self.rules);
        let texts = Texts { input, scratch };
        target.write(tree, texts, parsed.display, output, fallbacks, ledger);
        ledger.settle();
        if let Some((code, count)) = parsed.last {
            let start = scratch.len();
            push_decimal(scratch, count);
            fallbacks.push(Recorded {
                code,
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
    UnknownCommand,
    UnknownEnvironment,
    UnbalancedGroup,
    MacroLimit,
    UnmappedCharacter,
    UnsupportedNotation,
    DepthLimit,
    SizeLimit,
}

impl FallbackCode {
    /// Every code, in the order of the documentation.
    pub const ALL: [FallbackCode; 17] = [
        FallbackCode::NoMath,
        FallbackCode::ExtraMath,
        FallbackCode::UnknownElement,
        FallbackCode::ContentMarkup,
        FallbackCode::ElementaryMath,
        FallbackCode::Glyph,
        FallbackCode::ChildCount,
        FallbackCode::ErrorElement,
        FallbackCode::UnknownEntity,
        FallbackCode::UnknownCommand,
        FallbackCode::UnknownEnvironment,
        FallbackCode::UnbalancedGroup,
        FallbackCode::MacroLimit,
        FallbackCode::UnmappedCharacter,
        FallbackCode::UnsupportedNotation,
        FallbackCode::DepthLimit,
        FallbackCode::SizeLimit,
    ];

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
            FallbackCode::UnknownCommand => "unknown-command",
            FallbackCode::UnknownEnvironment => "unknown-environment",
            FallbackCode::UnbalancedGroup => "unbalanced-group",
            FallbackCode::MacroLimit => "macro-limit",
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
