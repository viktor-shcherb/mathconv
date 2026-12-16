//! The formats: the one declaration of every source and target format,
//! with the Cargo feature that builds it, its options and the reader or
//! writer that implements it.
//!
//! Everything that lists formats derives from the declaration at the end
//! of this file: the [`Source`] and [`Target`] types, the parsing of names
//! and options in [`Converter::from_names`], the error messages, and
//! [`FORMATS`], from which the documentation tables, the TypeScript
//! declarations, the website and the measurements are generated.

use crate::Converter;
use crate::Recorded;
use crate::ledger::Ledger;
use crate::read::{Build, Parsed, Reader};
use crate::tree::{Texts, Tree};
use crate::write::Emitter;

/// Whether a format is read or written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Source,
    Target,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Source => "source",
            Role::Target => "target",
        }
    }
}

/// A format as the bindings, the documentation and the tools see it.
#[derive(Clone, Copy, Debug)]
pub struct FormatInfo {
    pub name: &'static str,
    pub role: Role,
    /// The Cargo feature that builds the format's reader or writer.
    pub feature: &'static str,
    /// Whether this build has the feature.
    pub built: bool,
    pub options: &'static [OptionInfo],
    /// Whether the target writes the formula's carried TeX in place of a
    /// conversion, when the source offers it.
    pub takes_carried_tex: bool,
}

/// An option of a format.
#[derive(Clone, Copy, Debug)]
pub struct OptionInfo {
    pub name: &'static str,
    pub values: Values,
    /// The name of the default value: `false`, or one of the choices.
    pub default: &'static str,
    /// What the option does, in one sentence without its final stop.
    pub summary: &'static str,
    /// Whether the option needs a target that takes carried TeX.
    pub needs_carried_tex: bool,
}

/// The values an option takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Values {
    Bool,
    /// One of these names.
    Choice(&'static [&'static str]),
    /// Any text.
    Text,
}

impl Values {
    /// The type of value, as an error message names it.
    pub fn type_name(self) -> &'static str {
        match self {
            Values::Bool => "bool",
            Values::Choice(_) | Values::Text => "str",
        }
    }
}

/// The options of one format: their declaration, and how a value given
/// by name sets them.
pub trait FormatOptions: Clone {
    /// The options with their defaults.
    const DEFAULT: Self;
    const INFO: &'static [OptionInfo];
    /// Whether a target takes carried TeX; see [`FormatInfo`].
    const TAKES_CARRIED_TEX: bool = false;

    /// Sets the option `name` of [`Self::INFO`] to `value`, which is
    /// of the type the option takes and, for a choice, one of its names.
    fn set(&mut self, name: &str, value: OptionValue<'_>);
}

/// Options of the `mathml` source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MathMlSourceOptions {
    /// Return the formula's suitable carried TeX, when it has some,
    /// instead of converting the markup. Belongs to the `mathml` source
    /// with a target that takes carried TeX.
    pub prefer_carried_tex: bool,
    /// Leave out the labels of table rows, such as equation numbers,
    /// which are written by default.
    pub drop_labels: bool,
}

impl FormatOptions for MathMlSourceOptions {
    const DEFAULT: Self = Self {
        prefer_carried_tex: false,
        drop_labels: false,
    };
    const INFO: &'static [OptionInfo] = &[
        OptionInfo {
            name: "prefer_carried_tex",
            values: Values::Bool,
            default: "false",
            summary: "Returns the formula's carried TeX, when it has suitable carried TeX, \
                      instead of converting the markup",
            needs_carried_tex: true,
        },
        OptionInfo {
            name: "drop_labels",
            values: Values::Bool,
            default: "false",
            summary: "Leaves out the labels of table rows, such as equation numbers",
            needs_carried_tex: false,
        },
    ];

    fn set(&mut self, name: &str, value: OptionValue<'_>) {
        let on = value == OptionValue::Bool(true);
        match name {
            "prefer_carried_tex" => self.prefer_carried_tex = on,
            "drop_labels" => self.drop_labels = on,
            _ => {}
        }
    }
}

/// Options of the `latex` source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LatexSourceOptions {
    /// Leave out the labels of lines, the equation numbers of `\tag`,
    /// which are written by default.
    pub drop_labels: bool,
    /// Definitions of macros that every formula can use, read once.
    pub preamble: Preamble,
}

impl FormatOptions for LatexSourceOptions {
    const DEFAULT: Self = Self {
        drop_labels: false,
        preamble: Preamble::NONE,
    };
    const INFO: &'static [OptionInfo] = &[
        OptionInfo {
            name: "drop_labels",
            values: Values::Bool,
            default: "false",
            summary: "Leaves out the labels of table rows, such as equation numbers",
            needs_carried_tex: false,
        },
        OptionInfo {
            name: "preamble",
            values: Values::Text,
            default: "",
            summary: "LaTeX macro definitions, such as `\\newcommand`, that every formula \
                      of the converter can use",
            needs_carried_tex: false,
        },
    ];

    fn set(&mut self, name: &str, value: OptionValue<'_>) {
        match (name, value) {
            ("drop_labels", OptionValue::Bool(on)) => self.drop_labels = on,
            ("preamble", OptionValue::Text(text)) => self.preamble = Preamble::read(text),
            _ => {}
        }
    }
}

/// The macro definitions of a preamble, read once and shared by the
/// formulas of a converter and its clones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preamble(Option<std::sync::Arc<PreambleDefinitions>>);

#[cfg(feature = "read-latex")]
type PreambleDefinitions = crate::read::latex::macros::Preamble;
#[cfg(not(feature = "read-latex"))]
type PreambleDefinitions = String;

impl Preamble {
    /// No definitions.
    pub const NONE: Self = Self(None);

    /// Reads the definitions of `text`; text without any is none.
    pub fn read(text: &str) -> Self {
        if text.trim().is_empty() {
            return Self::NONE;
        }
        #[cfg(feature = "read-latex")]
        let definitions = crate::read::latex::macros::Preamble::read(text);
        #[cfg(not(feature = "read-latex"))]
        let definitions = text.to_owned();
        Self(Some(std::sync::Arc::new(definitions)))
    }

    /// The definitions, if there are any.
    #[cfg(feature = "read-latex")]
    pub(crate) fn get(&self) -> Option<&PreambleDefinitions> {
        self.0.as_deref()
    }
}

/// Options of the `text` source, which has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextSourceOptions {}

impl FormatOptions for TextSourceOptions {
    const DEFAULT: Self = Self {};
    const INFO: &'static [OptionInfo] = &[];

    fn set(&mut self, _name: &str, _value: OptionValue<'_>) {}
}

/// Options of the `latex` target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LatexOptions {
    pub delimiters: Delimiters,
}

impl FormatOptions for LatexOptions {
    const DEFAULT: Self = Self {
        delimiters: Delimiters::None,
    };
    const INFO: &'static [OptionInfo] = &[OptionInfo {
        name: "delimiters",
        values: Values::Choice(&Delimiters::NAMES),
        default: "none",
        summary: "The math delimiters around the body",
        needs_carried_tex: false,
    }];
    const TAKES_CARRIED_TEX: bool = true;

    fn set(&mut self, name: &str, value: OptionValue<'_>) {
        if let ("delimiters", OptionValue::Text(chosen)) = (name, value) {
            self.delimiters = Delimiters::from_name(chosen).unwrap_or_default();
        }
    }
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
    const ALL: [Delimiters; 3] = [Delimiters::None, Delimiters::Dollar, Delimiters::Paren];
    const NAMES: [&'static str; 3] = ["none", "dollar", "paren"];

    pub fn name(self) -> &'static str {
        match self {
            Delimiters::None => "none",
            Delimiters::Dollar => "dollar",
            Delimiters::Paren => "paren",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|delimiters| delimiters.name() == name)
    }
}

/// Options of the `mathml` target, which has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MathMlOptions {}

impl FormatOptions for MathMlOptions {
    const DEFAULT: Self = Self {};
    const INFO: &'static [OptionInfo] = &[];

    fn set(&mut self, _name: &str, _value: OptionValue<'_>) {}
}

/// Options of the `text` target, which has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextOptions {}

impl FormatOptions for TextOptions {
    const DEFAULT: Self = Self {};
    const INFO: &'static [OptionInfo] = &[];

    fn set(&mut self, _name: &str, _value: OptionValue<'_>) {}
}

/// The value of an option given by name, as a binding receives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionValue<'a> {
    Bool(bool),
    Text(&'a str),
    /// A value of any other type.
    Other,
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

/// Names of formats and options that do not describe a converter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameError {
    /// No format of this role has the name.
    UnknownFormat { role: Role, name: String },
    /// The format is declared, but this build leaves out the Cargo
    /// feature that builds it.
    NotBuilt {
        role: Role,
        name: &'static str,
        feature: &'static str,
    },
    /// No format has an option of this name.
    UnknownOption(String),
    /// The option takes a value of another type, named by `expected`.
    WrongType {
        option: &'static str,
        expected: &'static str,
    },
    /// The option has no value of this name.
    UnknownValue {
        option: &'static str,
        value: String,
        expected: &'static [&'static str],
    },
    /// The option does not belong to the chosen formats.
    Config(ConfigError),
}

impl std::fmt::Display for NameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NameError::UnknownFormat { role, name } => {
                let known: Vec<&str> = FORMATS
                    .iter()
                    .filter(|format| format.role == *role && format.built)
                    .map(|format| format.name)
                    .collect();
                write!(
                    f,
                    "unknown {} format {name:?}; expected one of {known:?}",
                    role.name()
                )
            }
            NameError::NotBuilt {
                role,
                name,
                feature,
            } => write!(
                f,
                "the {} format {name:?} is not built in; it needs the Cargo feature `{feature}`",
                role.name()
            ),
            NameError::UnknownOption(name) => write!(f, "unknown option `{name}`"),
            NameError::WrongType { option, expected } => {
                write!(f, "the option `{option}` takes a {expected}")
            }
            NameError::UnknownValue {
                option,
                value,
                expected,
            } => {
                write!(
                    f,
                    "unknown value {value:?} for the option `{option}`; expected "
                )?;
                for (index, name) in expected.iter().enumerate() {
                    let separator = match index {
                        0 => "",
                        i if i + 1 == expected.len() => " or ",
                        _ => ", ",
                    };
                    write!(f, "{separator}{name:?}")?;
                }
                Ok(())
            }
            NameError::Config(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for NameError {}

/// Checks `value` against the option `info` declares.
fn check(info: &OptionInfo, value: OptionValue<'_>) -> Result<(), NameError> {
    match (info.values, value) {
        (Values::Bool, OptionValue::Bool(_)) | (Values::Text, OptionValue::Text(_)) => Ok(()),
        (Values::Choice(names), OptionValue::Text(chosen)) if names.contains(&chosen) => Ok(()),
        (Values::Choice(names), OptionValue::Text(chosen)) => Err(NameError::UnknownValue {
            option: info.name,
            value: chosen.to_owned(),
            expected: names,
        }),
        _ => Err(NameError::WrongType {
            option: info.name,
            expected: info.values.type_name(),
        }),
    }
}

/// Sets the option `name` of `options`, to a value already checked,
/// when the format declares it; returns whether it does.
fn set_option<O: FormatOptions>(options: &mut O, name: &str, value: OptionValue<'_>) -> bool {
    let declared = O::INFO.iter().any(|info| info.name == name);
    if declared {
        options.set(name, value);
    }
    declared
}

/// The format of `role` named `name`, with its default options.
fn named<T: Clone>(
    role: Role,
    name: &str,
    built: &[T],
    name_of: impl Fn(&T) -> &'static str,
) -> Result<T, NameError> {
    if let Some(format) = built.iter().find(|format| name_of(format) == name) {
        return Ok(format.clone());
    }
    match FORMATS
        .iter()
        .find(|format| format.role == role && format.name == name)
    {
        Some(format) => Err(NameError::NotBuilt {
            role,
            name: format.name,
            feature: format.feature,
        }),
        None => Err(NameError::UnknownFormat {
            role,
            name: name.to_owned(),
        }),
    }
}

impl Converter {
    /// Makes a converter from the names of its formats and of its
    /// options, as the language bindings receive them. Options left out
    /// keep their defaults.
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
        let mut source = named(Role::Source, source, Source::ALL, Source::name);
        let mut target = named(Role::Target, target, Target::ALL, Target::name);
        // Every option is checked against its declaration before the
        // formats are, and whether it belongs to them after.
        let mut foreign = None;
        for (name, value) in options {
            let declared = FORMATS
                .iter()
                .flat_map(|format| format.options)
                .find(|info| info.name == name)
                .ok_or_else(|| NameError::UnknownOption(name.to_owned()))?;
            check(declared, value)?;
            if let (Ok(source), Ok(target)) = (&mut source, &mut target)
                && !source.set(name, value)
                && !target.set(name, value)
            {
                foreign.get_or_insert(ConfigError {
                    option: declared.name,
                });
            }
        }
        let (source, target) = (source?, target?);
        if let Some(error) = foreign {
            return Err(NameError::Config(error));
        }
        Self::new(source, target).map_err(NameError::Config)
    }
}

/// Declares the formats. Each line names a format, the Cargo feature that
/// builds it, its variant with its options and its reader or writer.
macro_rules! formats {
    (
        sources {
            $( $source:literal, $source_feature:literal: $Source:ident($SourceOptions:ty) => $reader:ty; )+
        }
        targets {
            $( $target:literal, $target_feature:literal: $Target:ident($TargetOptions:ty) => $writer:ty; )+
        }
    ) => {
        /// The source format of a conversion, with its options.
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Source {
            $( #[cfg(feature = $source_feature)] $Source($SourceOptions), )+
        }

        /// The target format of a conversion, with its options.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Target {
            $( #[cfg(feature = $target_feature)] $Target($TargetOptions), )+
        }

        /// Every format declared, built in or not, sources first.
        pub const FORMATS: &[FormatInfo] = &[
            $( FormatInfo {
                name: $source,
                role: Role::Source,
                feature: $source_feature,
                built: cfg!(feature = $source_feature),
                options: <$SourceOptions as FormatOptions>::INFO,
                takes_carried_tex: false,
            }, )+
            $( FormatInfo {
                name: $target,
                role: Role::Target,
                feature: $target_feature,
                built: cfg!(feature = $target_feature),
                options: <$TargetOptions as FormatOptions>::INFO,
                takes_carried_tex: <$TargetOptions as FormatOptions>::TAKES_CARRIED_TEX,
            }, )+
        ];

        impl Source {
            /// Every source format of this build, with its default options.
            pub const ALL: &'static [Source] = &[
                $( #[cfg(feature = $source_feature)] Source::$Source(<$SourceOptions as FormatOptions>::DEFAULT), )+
            ];

            /// The name of the format.
            pub fn name(&self) -> &'static str {
                match self {
                    $( #[cfg(feature = $source_feature)] Source::$Source(_) => $source, )+
                }
            }

            fn set(&mut self, name: &str, value: OptionValue<'_>) -> bool {
                match self {
                    $( #[cfg(feature = $source_feature)] Source::$Source(options) => set_option(options, name, value), )+
                }
            }

            pub(crate) fn prefers_carried_tex(&self) -> bool {
                match self {
                    $( #[cfg(feature = $source_feature)] Source::$Source(options) => <$reader as Reader>::prefers_carried_tex(options), )+
                }
            }

            pub(crate) fn parse(
                &self,
                input: &str,
                buffers: &mut ReaderBuffers,
                scratch: &mut String,
                carried_tex: Option<&dyn Fn(&str) -> bool>,
            ) -> Option<Parsed> {
                match self {
                    $( #[cfg(feature = $source_feature)] Source::$Source(options) => {
                        <$reader as Reader>::parse(options, input, &mut buffers.$Source, scratch, carried_tex)
                    } )+
                }
            }

            pub(crate) fn lower(&self, input: &str, buffers: &mut ReaderBuffers, build: Build<'_>) {
                match self {
                    $( #[cfg(feature = $source_feature)] Source::$Source(options) => {
                        <$reader as Reader>::lower(options, input, &mut buffers.$Source, build);
                    } )+
                }
            }
        }

        /// The buffers of each reader, kept in the workspace.
        #[derive(Debug, Default)]
        #[allow(non_snake_case, reason = "each field is named after its format's variant")]
        pub(crate) struct ReaderBuffers {
            $( #[cfg(feature = $source_feature)] $Source: <$reader as Reader>::Buffers, )+
        }

        impl Target {
            /// Every target format of this build, with its default options.
            pub const ALL: &'static [Target] = &[
                $( #[cfg(feature = $target_feature)] Target::$Target(<$TargetOptions as FormatOptions>::DEFAULT), )+
            ];

            /// The name of the format.
            pub fn name(&self) -> &'static str {
                match self {
                    $( #[cfg(feature = $target_feature)] Target::$Target(_) => $target, )+
                }
            }

            fn set(&mut self, name: &str, value: OptionValue<'_>) -> bool {
                match self {
                    $( #[cfg(feature = $target_feature)] Target::$Target(options) => set_option(options, name, value), )+
                }
            }

            pub(crate) fn takes_carried_tex(self) -> bool {
                match self {
                    $( #[cfg(feature = $target_feature)] Target::$Target(_) => <$TargetOptions as FormatOptions>::TAKES_CARRIED_TEX, )+
                }
            }

            pub(crate) fn no_formula(self) -> &'static str {
                match self {
                    $( #[cfg(feature = $target_feature)] Target::$Target(_) => <$writer as Emitter>::NO_FORMULA, )+
                }
            }

            pub(crate) fn accepts_carried_tex(self, tex: &str) -> bool {
                match self {
                    $( #[cfg(feature = $target_feature)] Target::$Target(options) => <$writer as Emitter>::accepts_carried_tex(options, tex), )+
                }
            }

            pub(crate) fn write_carried_tex(self, tex: &str, display: bool, out: &mut String) {
                match self {
                    $( #[cfg(feature = $target_feature)] Target::$Target(options) => {
                        <$writer as Emitter>::write_carried_tex(options, tex, display, out);
                    } )+
                }
            }

            pub(crate) fn write(
                self,
                tree: &Tree,
                texts: Texts<'_>,
                display: bool,
                out: &mut String,
                fallbacks: &mut Vec<Recorded>,
                ledger: &mut Ledger,
            ) {
                match self {
                    $( #[cfg(feature = $target_feature)] Target::$Target(options) => {
                        let start = out.len();
                        <$writer as Emitter>::write(options, tree, texts, display, out, fallbacks, ledger);
                        // Only text the source gave as it stands can hold
                        // what the guard changes; the writers keep it out
                        // of everything else. A writer of markup escapes
                        // the text it writes itself.
                        if let Some(tag_break) = <$writer as Emitter>::TAG_BREAK
                            && tree.features().meets(crate::tree::Features::SOURCE_TEXT)
                        {
                            crate::write::guard(out, start, tag_break);
                        }
                    } )+
                }
            }
        }
    };
}

formats! {
    sources {
        "mathml", "read-mathml": MathMl(MathMlSourceOptions) => crate::read::mathml::MathMl;
        "latex", "read-latex": Latex(LatexSourceOptions) => crate::read::latex::Latex;
        "text", "read-text": Text(TextSourceOptions) => crate::read::text::Text;
    }
    targets {
        "latex", "write-latex": Latex(LatexOptions) => crate::write::latex::Latex;
        "text", "write-text": Text(TextOptions) => crate::write::text::Text;
        "mathml", "write-mathml": MathMl(MathMlOptions) => crate::write::mathml::MathMl;
    }
}

impl Default for Source {
    /// The first source format of the declaration that this build has.
    fn default() -> Self {
        Self::ALL
            .first()
            .cloned()
            .unwrap_or_else(|| unreachable!("a build has at least one reader"))
    }
}

impl Default for Target {
    /// The first target format of the declaration that this build has.
    fn default() -> Self {
        Self::ALL
            .first()
            .copied()
            .unwrap_or_else(|| unreachable!("a build has at least one writer"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_format_is_listed_once_and_built() {
        let names: Vec<&str> = Source::ALL
            .iter()
            .map(Source::name)
            .chain(Target::ALL.iter().map(Target::name))
            .collect();
        let built: Vec<&str> = FORMATS
            .iter()
            .filter(|format| format.built)
            .map(|format| format.name)
            .collect();
        assert_eq!(names, built);
    }

    #[test]
    fn a_format_left_out_of_the_build_names_its_feature() {
        for format in FORMATS.iter().filter(|format| !format.built) {
            let (source, target) = match format.role {
                Role::Source => (format.name, Target::default().name()),
                Role::Target => (Source::default().name(), format.name),
            };
            assert_eq!(
                Converter::from_names(source, target, []),
                Err(NameError::NotBuilt {
                    role: format.role,
                    name: format.name,
                    feature: format.feature,
                })
            );
        }
    }

    #[test]
    #[cfg(all(feature = "write-latex", feature = "write-text"))]
    fn options_parse_by_name_and_reject_what_does_not_fit() {
        let converter = |options: &[(&str, OptionValue)]| {
            Converter::from_names("mathml", "latex", options.iter().copied())
        };
        assert!(converter(&[("delimiters", OptionValue::Text("dollar"))]).is_ok());
        assert_eq!(
            converter(&[("delimiters", OptionValue::Bool(true))]),
            Err(NameError::WrongType {
                option: "delimiters",
                expected: "str"
            })
        );
        let unknown = converter(&[("delimiters", OptionValue::Text("brackets"))]);
        assert_eq!(
            unknown.map_err(|error| error.to_string()),
            Err("unknown value \"brackets\" for the option `delimiters`; \
                 expected \"none\", \"dollar\" or \"paren\""
                .to_owned())
        );
        assert_eq!(
            converter(&[("colour", OptionValue::Bool(true))]),
            Err(NameError::UnknownOption("colour".to_owned()))
        );
        assert_eq!(
            Converter::from_names(
                "mathml",
                "text",
                [("delimiters", OptionValue::Text("none"))]
            ),
            Err(NameError::Config(ConfigError {
                option: "delimiters"
            }))
        );
        assert_eq!(
            Converter::from_names(
                "mathml",
                "text",
                [("prefer_carried_tex", OptionValue::Bool(true))]
            ),
            Err(NameError::Config(ConfigError {
                option: "prefer_carried_tex"
            }))
        );
    }
}
