//! The commands and environments that the reader knows, besides the
//! symbols of the LaTeX column of the character tables and the known
//! function names.

use super::macros::DefinitionCommand;
use super::syntax::{MathStyle, TableKind};
use crate::tables;
use crate::tree::{FractionLine, Variant};

/// The side of a delimiter of a manual size: as `\bigl`, `\bigr`, `\bigm`
/// or `\big` set it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Open,
    Close,
    Middle,
    Plain,
}

/// The infix commands that make a fraction of the items around them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Infix {
    pub line: FractionLine,
    /// The delimiters around the fraction, as `\choose` sets parentheses.
    pub open: char,
    pub close: char,
    /// Whether the command takes a thickness after it, as `\above` does.
    pub thickness: bool,
}

/// What a command does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// A control symbol that stands for a character, such as `\{`.
    Symbol(char),
    /// A relation set apart by more space than its own, as `\implies`
    /// is: the character and the extra space on each side.
    Wide(char, i32),
    /// `\frac` and its kin, in a math style when given.
    Frac(Option<MathStyle>),
    /// `\cfrac`: a fraction in display style, for continued fractions.
    Cfrac,
    Binom(Option<MathStyle>),
    Genfrac,
    Infix(Infix),
    Sqrt,
    /// `\root … \of …`.
    Root,
    /// An accent above, with the mark that draws it and whether it
    /// stretches over its base.
    Accent(char, bool),
    /// An accent below.
    AccentBelow(char),
    /// `\overbrace` and `\underbrace`.
    Brace(char, bool),
    Overset,
    Underset,
    Stackrel,
    /// An arrow that stretches over its label, such as `\xrightarrow`.
    Arrow(char),
    /// A letter style for its argument, such as `\mathbf`.
    Font(Variant),
    /// A letter style for the rest of the group, such as `\bf`.
    FontSwitch(Variant),
    Operatorname,
    /// Text in a letter style, such as `\text` or `\textbf`.
    Text(Variant),
    /// Space of a fixed width in eighteenths of an em.
    Space(i32),
    /// Space of a width given as an argument, as `\hspace` takes it.
    Hspace,
    /// Space of a width given after the command, as `\kern` and
    /// `\hskip` take it, in units of TeX (`mu` for `\mkern` and
    /// `\mskip`).
    Kern,
    Left,
    Middle,
    Right,
    /// A delimiter of manual size.
    Big(u8, Side),
    MathStyle(MathStyle),
    Color,
    TextColor,
    /// `\phantom` and its kin: whether the content is shown, and which
    /// of its width, height and depth are kept.
    Phantom(bool, bool, bool, bool),
    /// An enclosure by the bit of its notation.
    Enclose(u32),
    /// Text in an enclosure by the bit of its notation, as `\fbox`
    /// frames it.
    EncloseText(u32),
    Not,
    /// `\limits`, `\nolimits`; `\displaylimits` restores the default.
    Limits(Option<bool>),
    Tag,
    /// A command that draws nothing and whose argument, when it takes
    /// one, is left out too: `\label`, `\nonumber`, `\relax`, `\@`, and
    /// the size switches such as `\small`, which LaTeX ignores in math.
    Ignore(u8),
    /// A command that stands for its argument, as `\ensuremath` does.
    Transparent,
    /// A command kept as written with its argument, whose argument is
    /// not math: `\ce` and `\pu` of mhchem.
    Kept,
    Begin,
    End,
    /// `\\` and `\cr`: the end of a row of a table.
    RowBreak,
    /// A line between table rows: solid or dashed.
    Hline(bool),
    Define(DefinitionCommand),
    /// `\bmod`, `\pmod`, `\mod` and `\pod`.
    Mod(ModKind),
    /// A character in an atom class of its own: the space before and
    /// after it, as `\colon` sets its colon.
    Spaced(char, u8, u8),
    /// `\char` and a number.
    Char,
    /// `\mathrel`, `\mathbin` and their kin: the space around the
    /// argument, before and after.
    Class(u8, u8),
    /// `\boldsymbol` and `\bm`.
    BoldSymbol,
    /// `\smash`.
    Smash,
    /// `\mathchoice` and its four branches.
    MathChoice,
    /// `\amp`, which stands for `&`.
    Amp,
    /// A table written as the argument of a command of plain TeX, such
    /// as `\matrix{a & b \cr c & d}`.
    PlainTable(TableKind, char, char),
}

/// The kinds of `\bmod` and its kin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModKind {
    /// `\bmod`: a binary operator.
    Binary,
    /// `\pmod{n}`: `(mod n)` after a quad.
    Parenthesized,
    /// `\mod{n}`: `mod n` after a quad.
    Plain,
    /// `\pod{n}`: `(n)` after a quad.
    Pod,
}

const fn infix(line: FractionLine, open: char, close: char, thickness: bool) -> Command {
    Command::Infix(Infix {
        line,
        open,
        close,
        thickness,
    })
}

/// The bit of an enclosure notation, by the order of the math tree's
/// notations.
const BOX: u32 = 1;
const UP_STRIKE: u32 = 1 << 7;
const DOWN_STRIKE: u32 = 1 << 8;
const BOTTOM: u32 = 1 << 6;

use Command as C;
use FractionLine as L;

/// The commands by name, without the backslash, sorted by name.
const COMMANDS: &[(&str, Command)] = &[
    ("\t", C::Space(6)),
    ("\n", C::Space(6)),
    (" ", C::Space(6)),
    ("!", C::Space(-3)),
    ("#", C::Symbol('#')),
    ("$", C::Symbol('$')),
    ("%", C::Symbol('%')),
    ("&", C::Symbol('&')),
    (",", C::Space(3)),
    (":", C::Space(4)),
    (";", C::Space(5)),
    (">", C::Space(4)),
    ("@", C::Ignore(0)),
    ("Bbb", C::Font(Variant::DoubleStruck)),
    ("Big", C::Big(2, Side::Plain)),
    ("Bigg", C::Big(4, Side::Plain)),
    ("Biggl", C::Big(4, Side::Open)),
    ("Biggm", C::Big(4, Side::Middle)),
    ("Biggr", C::Big(4, Side::Close)),
    ("Bigl", C::Big(2, Side::Open)),
    ("Bigm", C::Big(2, Side::Middle)),
    ("Bigr", C::Big(2, Side::Close)),
    (
        "DeclareMathOperator",
        C::Define(DefinitionCommand::Operator),
    ),
    (
        "DeclareRobustCommand",
        C::Define(DefinitionCommand::Command),
    ),
    ("Huge", C::Ignore(0)),
    ("LARGE", C::Ignore(0)),
    ("Large", C::Ignore(0)),
    ("\\", C::RowBreak),
    ("_", C::Symbol('_')),
    ("above", infix(L::Normal, '\0', '\0', true)),
    ("acute", C::Accent('\u{b4}', false)),
    ("amp", C::Amp),
    ("array", C::PlainTable(TableKind::Array, '\0', '\0')),
    ("atop", infix(L::None, '\0', '\0', false)),
    ("bar", C::Accent('\u{af}', false)),
    ("bcancel", C::Enclose(DOWN_STRIKE)),
    ("begin", C::Begin),
    ("bf", C::FontSwitch(Variant::Bold)),
    ("big", C::Big(1, Side::Plain)),
    ("bigg", C::Big(3, Side::Plain)),
    ("biggl", C::Big(3, Side::Open)),
    ("biggm", C::Big(3, Side::Middle)),
    ("biggr", C::Big(3, Side::Close)),
    ("bigl", C::Big(1, Side::Open)),
    ("bigm", C::Big(1, Side::Middle)),
    ("bigr", C::Big(1, Side::Close)),
    ("binom", C::Binom(None)),
    ("bm", C::BoldSymbol),
    ("bmod", C::Mod(ModKind::Binary)),
    ("bold", C::Font(Variant::Bold)),
    ("boldsymbol", C::BoldSymbol),
    ("boxed", C::Enclose(BOX)),
    ("brace", infix(L::None, '{', '}', false)),
    ("brack", infix(L::None, '[', ']', false)),
    ("breve", C::Accent('\u{2d8}', false)),
    ("cal", C::FontSwitch(Variant::Script)),
    ("cancel", C::Enclose(UP_STRIKE)),
    ("cases", C::PlainTable(TableKind::Cases, '{', '\0')),
    ("ce", C::Kept),
    ("cfrac", C::Cfrac),
    ("char", C::Char),
    ("check", C::Accent('\u{2c7}', false)),
    ("choose", infix(L::None, '(', ')', false)),
    ("colon", C::Spaced(':', 2, 6)),
    ("coloneqq", C::Symbol('\u{2254}')),
    ("color", C::Color),
    ("cr", C::RowBreak),
    ("dbinom", C::Binom(Some(MathStyle::Display))),
    ("ddddot", C::Accent('\u{20dc}', false)),
    ("dddot", C::Accent('\u{20db}', false)),
    ("ddot", C::Accent('\u{a8}', false)),
    ("def", C::Define(DefinitionCommand::Def)),
    ("dfrac", C::Frac(Some(MathStyle::Display))),
    ("displaylimits", C::Limits(None)),
    ("displaystyle", C::MathStyle(MathStyle::Display)),
    ("dot", C::Accent('\u{2d9}', false)),
    ("edef", C::Define(DefinitionCommand::Def)),
    ("emph", C::Text(Variant::Italic)),
    ("end", C::End),
    ("enspace", C::Space(9)),
    ("ensuremath", C::Transparent),
    ("eqalign", C::PlainTable(TableKind::Aligned, '\0', '\0')),
    ("eqqcolon", C::Symbol('\u{2255}')),
    ("fbox", C::EncloseText(BOX)),
    ("footnotesize", C::Ignore(0)),
    ("frac", C::Frac(None)),
    ("frak", C::Font(Variant::Fraktur)),
    ("gdef", C::Define(DefinitionCommand::Def)),
    ("genfrac", C::Genfrac),
    ("grave", C::Accent('`', false)),
    ("hat", C::Accent('^', false)),
    ("hbox", C::Text(Variant::Normal)),
    ("hdashline", C::Hline(false)),
    ("hline", C::Hline(true)),
    ("hphantom", C::Phantom(false, true, false, false)),
    ("hskip", C::Kern),
    ("hspace", C::Hspace),
    ("huge", C::Ignore(0)),
    ("iff", C::Wide('\u{27fa}', 5)),
    ("impliedby", C::Wide('\u{27f8}', 5)),
    ("implies", C::Wide('\u{27f9}', 5)),
    ("it", C::FontSwitch(Variant::Italic)),
    ("kern", C::Kern),
    ("label", C::Ignore(1)),
    ("large", C::Ignore(0)),
    ("left", C::Left),
    ("let", C::Define(DefinitionCommand::Let)),
    ("limits", C::Limits(Some(true))),
    ("mathbb", C::Font(Variant::DoubleStruck)),
    ("mathbf", C::Font(Variant::Bold)),
    ("mathbin", C::Class(4, 4)),
    ("mathcal", C::Font(Variant::Script)),
    ("mathchoice", C::MathChoice),
    ("mathclose", C::Class(0, 0)),
    ("mathfrak", C::Font(Variant::Fraktur)),
    ("mathinner", C::Class(0, 0)),
    ("mathit", C::Font(Variant::Italic)),
    ("mathnormal", C::Font(Variant::Italic)),
    ("mathop", C::Class(3, 3)),
    ("mathopen", C::Class(0, 0)),
    ("mathord", C::Class(0, 0)),
    ("mathpunct", C::Class(0, 3)),
    ("mathrel", C::Class(5, 5)),
    ("mathring", C::Accent('\u{2da}', false)),
    ("mathrm", C::Font(Variant::Normal)),
    ("mathscr", C::Font(Variant::Roundhand)),
    ("mathsf", C::Font(Variant::SansSerif)),
    ("mathstrut", C::Phantom(false, false, true, true)),
    ("mathtt", C::Font(Variant::Monospace)),
    ("matrix", C::PlainTable(TableKind::Matrix, '\0', '\0')),
    ("mbox", C::Text(Variant::Normal)),
    ("medspace", C::Space(4)),
    ("middle", C::Middle),
    ("mkern", C::Kern),
    ("mod", C::Mod(ModKind::Plain)),
    ("mskip", C::Kern),
    ("negmedspace", C::Space(-4)),
    ("negthickspace", C::Space(-5)),
    ("negthinspace", C::Space(-3)),
    ("newcommand", C::Define(DefinitionCommand::Command)),
    ("newline", C::RowBreak),
    ("nobreak", C::Ignore(0)),
    ("nolimits", C::Limits(Some(false))),
    ("nonumber", C::Ignore(0)),
    ("normalsize", C::Ignore(0)),
    ("not", C::Not),
    ("notag", C::Ignore(0)),
    ("operatorname", C::Operatorname),
    ("operatornamewithlimits", C::Operatorname),
    ("over", infix(L::Normal, '\0', '\0', false)),
    ("overbrace", C::Brace('\u{23de}', false)),
    ("overleftarrow", C::Accent('\u{2190}', true)),
    ("overleftrightarrow", C::Accent('\u{2194}', true)),
    ("overline", C::Accent('\u{af}', true)),
    ("overrightarrow", C::Accent('\u{2192}', true)),
    ("overset", C::Overset),
    ("phantom", C::Phantom(false, true, true, true)),
    ("pmatrix", C::PlainTable(TableKind::Matrix, '(', ')')),
    ("pmb", C::BoldSymbol),
    ("pmod", C::Mod(ModKind::Parenthesized)),
    ("pod", C::Mod(ModKind::Pod)),
    ("providecommand", C::Define(DefinitionCommand::Provide)),
    ("pu", C::Kept),
    ("qquad", C::Space(36)),
    ("quad", C::Space(18)),
    ("relax", C::Ignore(0)),
    ("renewcommand", C::Define(DefinitionCommand::Command)),
    ("require", C::Ignore(1)),
    ("right", C::Right),
    ("rm", C::FontSwitch(Variant::Normal)),
    ("root", C::Root),
    ("scriptscriptstyle", C::MathStyle(MathStyle::ScriptScript)),
    ("scriptsize", C::Ignore(0)),
    ("scriptstyle", C::MathStyle(MathStyle::Script)),
    ("sf", C::FontSwitch(Variant::SansSerif)),
    ("small", C::Ignore(0)),
    ("smash", C::Smash),
    ("space", C::Space(6)),
    ("sqrt", C::Sqrt),
    ("stackrel", C::Stackrel),
    ("strut", C::Phantom(false, false, true, true)),
    ("tag", C::Tag),
    ("tbinom", C::Binom(Some(MathStyle::Text))),
    ("text", C::Text(Variant::Normal)),
    ("textbf", C::Text(Variant::Bold)),
    ("textcolor", C::TextColor),
    ("textit", C::Text(Variant::Italic)),
    ("textnormal", C::Text(Variant::Normal)),
    ("textrm", C::Text(Variant::Normal)),
    ("textsc", C::Text(Variant::Normal)),
    ("textsf", C::Text(Variant::SansSerif)),
    ("textstyle", C::MathStyle(MathStyle::Text)),
    ("texttt", C::Text(Variant::Monospace)),
    ("textup", C::Text(Variant::Normal)),
    ("tfrac", C::Frac(Some(MathStyle::Text))),
    ("thickspace", C::Space(5)),
    ("thinspace", C::Space(3)),
    ("tilde", C::Accent('~', false)),
    ("tiny", C::Ignore(0)),
    ("tt", C::FontSwitch(Variant::Monospace)),
    ("underbrace", C::Brace('\u{23df}', true)),
    ("underleftarrow", C::AccentBelow('\u{2190}')),
    ("underleftrightarrow", C::AccentBelow('\u{2194}')),
    ("underline", C::Enclose(BOTTOM)),
    ("underrightarrow", C::AccentBelow('\u{2192}')),
    ("underset", C::Underset),
    ("vec", C::Accent('\u{2192}', false)),
    ("vphantom", C::Phantom(false, false, true, true)),
    ("widehat", C::Accent('^', true)),
    ("widetilde", C::Accent('~', true)),
    ("xcancel", C::Enclose(UP_STRIKE | DOWN_STRIKE)),
    ("xdef", C::Define(DefinitionCommand::Def)),
    ("xleftarrow", C::Arrow('\u{2190}')),
    ("xmapsto", C::Arrow('\u{21a6}')),
    ("xrightarrow", C::Arrow('\u{2192}')),
    ("xspace", C::Ignore(0)),
    ("{", C::Symbol('{')),
    ("|", C::Symbol('\u{2016}')),
    ("}", C::Symbol('}')),
];

/// The command of a name, without its backslash.
pub fn command(name: &str) -> Option<Command> {
    tables::find_by_name(COMMANDS, &COMMAND_INDEX, 0, name).copied()
}

#[allow(
    clippy::indexing_slicing,
    reason = "the index is built at compile time"
)]
static COMMAND_INDEX: [u16; 1024] = tables::name_index!(COMMANDS, 1024, 0);

/// Whether the reader knows a control sequence of this name, without
/// its backslash: a command, a symbol or a function name.
pub fn is_command(name: &str) -> bool {
    command(name).is_some()
        || crate::tables::latex::reading(name).is_some()
        || crate::tables::is_function_name(name)
}

/// Macros that the reader knows as their bodies: the aliases of
/// Wikipedia's texvc and other commands that stand for a spelling of the
/// reader's vocabulary, by name, sorted. A `#1` in a body is the macro's
/// one argument.
const MACROS: &[(&str, &str)] = &[
    ("Alpha", "\\mathrm{A}"),
    ("Beta", "\\mathrm{B}"),
    ("C", "\\mathbb{C}"),
    ("Chi", "\\mathrm{X}"),
    ("Complex", "\\mathbb{C}"),
    ("Dagger", "\\ddagger"),
    ("Epsilon", "\\mathrm{E}"),
    ("Eta", "\\mathrm{H}"),
    ("Iota", "\\mathrm{I}"),
    ("Kappa", "\\mathrm{K}"),
    ("Larr", "\\Leftarrow"),
    ("Lrarr", "\\Leftrightarrow"),
    ("Mu", "\\mathrm{M}"),
    ("N", "\\mathbb{N}"),
    ("Nu", "\\mathrm{N}"),
    ("Omicron", "\\mathrm{O}"),
    ("Q", "\\mathbb{Q}"),
    ("R", "\\mathbb{R}"),
    ("Rarr", "\\Rightarrow"),
    ("Reals", "\\mathbb{R}"),
    ("Rho", "\\mathrm{P}"),
    ("Tau", "\\mathrm{T}"),
    ("Z", "\\mathbb{Z}"),
    ("Zeta", "\\mathrm{Z}"),
    ("alef", "\\aleph"),
    ("alefsym", "\\aleph"),
    ("and", "\\land"),
    ("ang", "\\angle"),
    ("bull", "\\bullet"),
    ("clubs", "\\clubsuit"),
    ("cnums", "\\mathbb{C}"),
    ("darr", "\\downarrow"),
    ("diamonds", "\\diamondsuit"),
    ("empty", "\\emptyset"),
    ("exist", "\\exists"),
    ("harr", "\\leftrightarrow"),
    ("hearts", "\\heartsuit"),
    ("image", "\\Im"),
    ("infin", "\\infty"),
    ("isin", "\\in"),
    ("larr", "\\leftarrow"),
    ("lrarr", "\\leftrightarrow"),
    ("mathds", "\\mathbb{#1}"),
    ("natnums", "\\mathbb{N}"),
    ("or", "\\lor"),
    ("part", "\\partial"),
    ("plusmn", "\\pm"),
    ("rarr", "\\rightarrow"),
    ("real", "\\Re"),
    ("reals", "\\mathbb{R}"),
    ("sdot", "\\cdot"),
    ("spades", "\\spadesuit"),
    ("sub", "\\subset"),
    ("sube", "\\subseteq"),
    ("supe", "\\supseteq"),
    ("thetasym", "\\vartheta"),
    ("uarr", "\\uparrow"),
    ("vcentcolon", "\u{2236}"),
    ("weierp", "\\wp"),
];

/// The body of a macro that the reader knows, by its name.
pub fn known_macro(name: &str) -> Option<&'static str> {
    tables::find_by_name(MACROS, &MACRO_INDEX, 0, name).copied()
}

#[allow(
    clippy::indexing_slicing,
    reason = "the index is built at compile time"
)]
static MACRO_INDEX: [u16; 256] = tables::name_index!(MACROS, 256, 0);

/// The environments and the tables they make, by name.
const ENVIRONMENTS: &[(&str, TableKind)] = &[
    ("Bmatrix", TableKind::Matrix),
    ("Vmatrix", TableKind::Matrix),
    ("align", TableKind::Aligned),
    ("align*", TableKind::Aligned),
    ("aligned", TableKind::Aligned),
    ("array", TableKind::Array),
    ("bmatrix", TableKind::Matrix),
    ("cases", TableKind::Cases),
    ("eqnarray", TableKind::Eqnarray),
    ("eqnarray*", TableKind::Eqnarray),
    ("gather", TableKind::Gathered),
    ("gather*", TableKind::Gathered),
    ("gathered", TableKind::Gathered),
    ("matrix", TableKind::Matrix),
    ("multline", TableKind::Gathered),
    ("multline*", TableKind::Gathered),
    ("pmatrix", TableKind::Matrix),
    ("split", TableKind::Aligned),
    ("vmatrix", TableKind::Matrix),
];

/// The table an environment makes.
pub fn environment(name: &str) -> Option<TableKind> {
    tables::find_by_name(ENVIRONMENTS, &ENVIRONMENT_INDEX, 0, name).copied()
}

#[allow(
    clippy::indexing_slicing,
    reason = "the index is built at compile time"
)]
static ENVIRONMENT_INDEX: [u16; 128] = tables::name_index!(ENVIRONMENTS, 128, 0);

/// The delimiters that a matrix environment draws around its table.
pub fn matrix_delimiters(name: &str) -> Option<(char, char)> {
    Some(match name {
        "pmatrix" => ('(', ')'),
        "bmatrix" => ('[', ']'),
        "Bmatrix" => ('{', '}'),
        "vmatrix" => ('|', '|'),
        "Vmatrix" => ('\u{2016}', '\u{2016}'),
        _ => return None,
    })
}

/// The environments that hold one formula and set it as a display:
/// the delimiters of a whole display formula.
pub fn is_display_environment(name: &str) -> bool {
    matches!(
        name,
        "equation"
            | "equation*"
            | "displaymath"
            | "align"
            | "align*"
            | "gather"
            | "gather*"
            | "multline"
            | "multline*"
            | "eqnarray"
            | "eqnarray*"
            | "flalign"
            | "flalign*"
            | "alignat"
            | "alignat*"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sorted_by_name() {
        assert!(COMMANDS.windows(2).all(|pair| match pair {
            [a, b] => a.0 < b.0,
            _ => true,
        }));
        assert!(MACROS.windows(2).all(|pair| match pair {
            [a, b] => a.0 < b.0,
            _ => true,
        }));
        assert!(ENVIRONMENTS.windows(2).all(|pair| match pair {
            [a, b] => a.0 < b.0,
            _ => true,
        }));
    }
}
