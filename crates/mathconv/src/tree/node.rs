//! Node kinds of the math tree and their packing into 16-byte records.
//!
//! The typed [`Kind`] is what readers, rules and writers see. A [`Node`]
//! stores it as a head word (the kind number in the low 4 bits and the
//! small fields above it), two data words and the end index.

/// A byte range of the input string or of the workspace scratch buffer.
///
/// The top bit of `start` selects the scratch buffer. Both buffers are
/// limited to `2^31` bytes by [`crate::MAX_INPUT_LEN`] and the bounded
/// growth of the scratch buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextRef {
    start: u32,
    len: u32,
}

const SCRATCH_BIT: u32 = 1 << 31;

impl TextRef {
    pub const EMPTY: Self = Self { start: 0, len: 0 };

    /// A range of the input. Out-of-range positions give the empty text.
    pub fn input(start: usize, end: usize) -> Self {
        Self::make(start, end, 0)
    }

    /// A range of the scratch buffer. Out-of-range positions give the
    /// empty text.
    pub fn scratch(start: usize, end: usize) -> Self {
        Self::make(start, end, SCRATCH_BIT)
    }

    fn make(start: usize, end: usize, bit: u32) -> Self {
        match (
            u32::try_from(start),
            u32::try_from(end.saturating_sub(start)),
        ) {
            (Ok(start), Ok(len)) if start < SCRATCH_BIT && len < SCRATCH_BIT => Self {
                start: start | bit,
                len,
            },
            _ => Self::EMPTY,
        }
    }

    /// The start of this text in its buffer, with the buffer it lies in:
    /// equal for two references exactly when they start at the same byte
    /// of the same buffer.
    #[cfg(feature = "ledger")]
    pub fn position(self) -> u32 {
        self.start
    }

    pub fn is_scratch(self) -> bool {
        self.start & SCRATCH_BIT != 0
    }

    pub fn start(self) -> usize {
        (self.start & !SCRATCH_BIT) as usize
    }

    pub fn end(self) -> usize {
        self.start() + self.len as usize
    }

    /// The part of this text from byte `from` to byte `to`, both relative
    /// to its start.
    pub fn slice(self, from: usize, to: usize) -> Self {
        let to = to.min(self.len as usize);
        let from = from.min(to);
        let bit = self.start & SCRATCH_BIT;
        Self::make(self.start() + from, self.start() + to, bit)
    }

    /// This text extended to end at `end`, in the same buffer.
    pub fn extended_to(self, end: usize) -> Self {
        Self::make(self.start(), end, self.start & SCRATCH_BIT)
    }
}

/// The two buffers that text references point into.
#[derive(Clone, Copy, Debug)]
pub struct Texts<'a> {
    pub input: &'a str,
    pub scratch: &'a str,
}

impl<'a> Texts<'a> {
    /// The text of a reference, or the empty string when the reference
    /// does not fall on character boundaries of its buffer.
    pub fn get(self, text: TextRef) -> &'a str {
        let buffer = if text.is_scratch() {
            self.scratch
        } else {
            self.input
        };
        buffer.get(text.start()..text.end()).unwrap_or("")
    }
}

/// Appends the text of a reference to the end of the scratch buffer.
pub fn append_text(scratch: &mut String, input: &str, text: TextRef) {
    if !text.is_scratch() {
        scratch.push_str(input.get(text.start()..text.end()).unwrap_or(""));
        return;
    }
    let mut position = text.start();
    while let Some(character) = scratch
        .get(position..text.end())
        .and_then(|rest| rest.chars().next())
    {
        scratch.push(character);
        position += character.len_utf8();
    }
}

/// Index of a node in a [`super::Tree`].
pub type NodeId = u32;

/// The widest `Space`, in eighteenths of an em: 32 em, wider than any
/// space a formula needs.
pub const MAX_SPACE: i32 = 576;

/// The kind of a node with its fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One symbol, name or number. No children.
    Token(Token),
    /// Ordinary text. No children.
    Text { text: TextRef, variant: Variant },
    /// Any number of children placed left to right. Empty, it means
    /// "nothing here".
    Row,
    /// Children: numerator, denominator.
    Fraction { line: FractionLine },
    /// Children: base, then each right pair (subscript, superscript),
    /// then each left pair.
    Script { right_pairs: u32, left_pairs: u32 },
    /// Children: base, below, above.
    UnderOver(UnderOver),
    /// Children: radicand, index.
    Root,
    /// Children: opening `Token`, content `Row`, closing `Token`.
    Fence { stretchy: bool },
    /// Children: the rows one after another, each its label when the
    /// table is `labelled`, then its cells; a label and a cell are each a
    /// `Row`. `layout` indexes the table layouts of the tree.
    Table {
        role: TableRole,
        layout: u32,
        labelled: bool,
    },
    /// Children: content. `names` is the text that lists the notations, as
    /// the source wrote it, which names the ones a writer cannot draw.
    Enclosure {
        notations: Notations,
        names: TextRef,
    },
    /// Blank space, in eighteenths of an em, at most [`MAX_SPACE`] wide in
    /// either direction. No children.
    Space { width: i32 },
    /// Children: content.
    Phantom { shown: bool, kept: Dimensions },
    /// Children: the arguments, then the body of an environment.
    Verbatim(Verbatim),
    /// Content that could not be converted, written like a row.
    Unknown,
    /// Children: content, in a math style or a colour that the source
    /// sets on it.
    Style(Style),
}

/// What a `Style` node sets on its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// The math style, or none to keep the style the content has.
    pub math_style: Option<MathStyle>,
    /// The colour as the source names it, such as `red`, or empty for
    /// none.
    pub colour: TextRef,
}

/// The four styles of TeX, from the largest: display style, text style,
/// and the styles of scripts and of scripts of scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MathStyle {
    Display,
    Text,
    Script,
    ScriptScript,
}

impl MathStyle {
    /// The style of a fraction's parts in this style.
    pub fn fraction(self) -> Self {
        match self {
            Self::Display => Self::Text,
            Self::Text => Self::Script,
            Self::Script | Self::ScriptScript => Self::ScriptScript,
        }
    }

    /// The style of scripts and limits in this style.
    pub fn script(self) -> Self {
        match self {
            Self::Display | Self::Text => Self::Script,
            Self::Script | Self::ScriptScript => Self::ScriptScript,
        }
    }

    fn number(self) -> u32 {
        match self {
            Self::Display => 1,
            Self::Text => 2,
            Self::Script => 3,
            Self::ScriptScript => 4,
        }
    }

    fn from_number(number: u32) -> Option<Self> {
        match number {
            1 => Some(Self::Display),
            2 => Some(Self::Text),
            3 => Some(Self::Script),
            4 => Some(Self::ScriptScript),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub class: Class,
    pub text: TextRef,
    pub variant: Variant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Identifier,
    Number,
    Operator(Operator),
    FunctionName,
}

/// The resolved form and properties of an operator token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operator {
    pub form: Form,
    pub properties: OperatorProperties,
    /// Space before the operator, in eighteenths of an em, at most 7.
    pub space_before: u8,
    /// Space after the operator, in eighteenths of an em, at most 7.
    pub space_after: u8,
    /// What the source states about the operator beyond its properties.
    pub stated: Stated,
    /// The fixed size of a delimiter, as `\big` to `\Bigg` set it: 0 for
    /// the natural size, 1 to [`MAX_DELIMITER_SIZE`] for the sizes from
    /// the smallest.
    pub size: u8,
}

/// The largest fixed size of a delimiter, that of `\Bigg`.
pub const MAX_DELIMITER_SIZE: u8 = 4;

/// The form of an operator. The order is the order of the operator
/// table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Form {
    Prefix,
    Infix,
    Postfix,
}

/// Where an item stands among the items of its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub index: usize,
    pub count: usize,
    /// The item before it that is not invisible: the nearest one that is
    /// neither an invisible operator nor a space. None when nothing is
    /// before it.
    pub previous: Option<NodeId>,
}

impl Position {
    /// The only item of a row.
    pub const ALONE: Self = Self {
        index: 0,
        count: 1,
        previous: None,
    };
}

impl Form {
    /// The form that the index of an operator among the items of its row
    /// gives it: the only item is infix, the first of several prefix, the
    /// last postfix, any other infix.
    pub(super) fn at(position: Position) -> Self {
        match (position.index, position.count) {
            (_, 1) => Form::Infix,
            (0, _) => Form::Prefix,
            (i, n) if i + 1 == n => Form::Postfix,
            _ => Form::Infix,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "prefix" => Some(Form::Prefix),
            "infix" => Some(Form::Infix),
            "postfix" => Some(Form::Postfix),
            _ => None,
        }
    }
}

/// What the source of an operator states about it, which its position
/// and the dictionary do not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stated(u8);

impl Stated {
    pub const NONE: Self = Self(0);
    /// The form, as the MathML `form` attribute states it. It stays when
    /// the operator's position in its row changes.
    pub const FORM: Self = Self(1);
    /// Whether the operator stretches, as LaTeX's `\hat` and `\widehat`
    /// state it. Writers keep it instead of choosing a stretch by the
    /// width of the base.
    pub const STRETCH: Self = Self(1 << 1);
    /// That the operator is an ordinary symbol, as TeX sets the vertical
    /// bar `|`. Such a bar may still pair as a delimiter, but never
    /// takes the form of a relation between items.
    pub const ORDINARY: Self = Self(1 << 2);

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The statements of this set that are not in `other`.
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub const fn contains(self, statement: Self) -> bool {
        self.0 & statement.0 == statement.0
    }

    pub fn set(&mut self, statement: Self, on: bool) {
        if on {
            self.0 |= statement.0;
        } else {
            self.0 &= !statement.0;
        }
    }
}

/// A set of operator properties.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OperatorProperties(u8);

impl OperatorProperties {
    pub const NONE: Self = Self(0);
    pub const STRETCHY: Self = Self(1);
    pub const LARGE_OPERATOR: Self = Self(1 << 1);
    pub const MOVABLE_LIMITS: Self = Self(1 << 2);
    pub const FENCE: Self = Self(1 << 3);
    pub const SEPARATOR: Self = Self(1 << 4);
    pub const ACCENT: Self = Self(1 << 5);
    /// The spaces are the operator dictionary's for the token's text in
    /// its form, so that a writer that spaces operators by the
    /// dictionary can take them as they are. Spaces that the source
    /// sets, or that belong to another text than the token's, leave it
    /// unset.
    pub const DICTIONARY_SPACING: Self = Self(1 << 6);

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The properties of this set that are not in `other`.
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// The properties in which the two sets differ.
    pub const fn differing(self, other: Self) -> Self {
        Self(self.0 ^ other.0)
    }

    pub const fn contains(self, property: Self) -> bool {
        self.0 & property.0 == property.0
    }

    pub fn set(&mut self, property: Self, on: bool) {
        if on {
            self.0 |= property.0;
        } else {
            self.0 &= !property.0;
        }
    }
}

/// A letter style, named as by the MathML `mathvariant` attribute, and
/// the roundhand script that `\mathscr` sets beside the chancery script
/// of `\mathcal`, which MathML has no name for. The order is the order
/// of the table of plain letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Variant {
    Normal,
    Bold,
    Italic,
    BoldItalic,
    DoubleStruck,
    BoldFraktur,
    Script,
    BoldScript,
    Fraktur,
    SansSerif,
    BoldSansSerif,
    SansSerifItalic,
    SansSerifBoldItalic,
    Monospace,
    Initial,
    Tailed,
    Looped,
    Stretched,
    /// Script letters in the roundhand style; Unicode writes them as the
    /// script letter followed by variation selector 2.
    Roundhand,
}

/// Every variant with its MathML name, in declaration order.
const VARIANTS: [(Variant, Option<&str>); 19] = [
    (Variant::Normal, Some("normal")),
    (Variant::Bold, Some("bold")),
    (Variant::Italic, Some("italic")),
    (Variant::BoldItalic, Some("bold-italic")),
    (Variant::DoubleStruck, Some("double-struck")),
    (Variant::BoldFraktur, Some("bold-fraktur")),
    (Variant::Script, Some("script")),
    (Variant::BoldScript, Some("bold-script")),
    (Variant::Fraktur, Some("fraktur")),
    (Variant::SansSerif, Some("sans-serif")),
    (Variant::BoldSansSerif, Some("bold-sans-serif")),
    (Variant::SansSerifItalic, Some("sans-serif-italic")),
    (Variant::SansSerifBoldItalic, Some("sans-serif-bold-italic")),
    (Variant::Monospace, Some("monospace")),
    (Variant::Initial, Some("initial")),
    (Variant::Tailed, Some("tailed")),
    (Variant::Looped, Some("looped")),
    (Variant::Stretched, Some("stretched")),
    (Variant::Roundhand, None),
];

impl Variant {
    pub fn from_name(name: &str) -> Option<Self> {
        VARIANTS
            .iter()
            .find(|(_, known)| *known == Some(name))
            .map(|(variant, _)| *variant)
    }

    /// The MathML name of the variant; none for the roundhand script.
    pub fn name(self) -> Option<&'static str> {
        VARIANTS
            .iter()
            .find(|(variant, _)| *variant == self)
            .and_then(|(_, name)| *name)
    }

    fn number(self) -> u32 {
        self as u32
    }

    fn from_number(number: u32) -> Self {
        usize::try_from(number)
            .ok()
            .and_then(|n| VARIANTS.get(n))
            .map_or(Variant::Normal, |(variant, _)| *variant)
    }
}

/// What an `UnderOver` node sets below and above its base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnderOver {
    /// Whether the item below is an accent.
    pub accent_below: bool,
    /// Whether the item above is an accent.
    pub accent_above: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FractionLine {
    Normal,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableRole {
    Matrix,
    Equations,
}

/// A set of `menclose` notations. Bit `n` stands for notation `n` of
/// [`NOTATIONS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Notations(u32);

/// Every notation with its name, in bit order.
const NOTATIONS: [&str; 18] = [
    "box",
    "roundedbox",
    "circle",
    "left",
    "right",
    "top",
    "bottom",
    "updiagonalstrike",
    "downdiagonalstrike",
    "verticalstrike",
    "horizontalstrike",
    "radical",
    "longdiv",
    "actuarial",
    "phasorangle",
    "madruwb",
    "updiagonalarrow",
    "northeastarrow",
];

/// What a writer draws of the notations, from the outermost: a box, a
/// diagonal strike, a line above, a line below and a radical.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Box,
    /// A strike up, down or both.
    UpStrike,
    DownStrike,
    CrossStrike,
    Top,
    Bottom,
    Radical,
}

impl Notations {
    pub const EMPTY: Self = Self(0);

    /// The notations of a set of bits, bit `n` standing for notation `n`
    /// of the list of names.
    pub fn from_bits(bits: u32) -> Self {
        Self(bits & ((1 << NOTATIONS.len()) - 1))
    }

    /// The notation of a name, if it is one.
    pub fn from_name(name: &str) -> Option<Self> {
        NOTATIONS
            .iter()
            .position(|known| *known == name)
            .map(|bit| Self(1 << bit))
    }

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// The names of the notations, in the order of the list of names.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        NOTATIONS
            .iter()
            .enumerate()
            .filter(move |&(bit, _)| self.0 & 1 << bit != 0)
            .map(|(_, name)| *name)
    }

    /// The layers a writer draws, outermost first, up to five.
    pub fn layers(self) -> [Option<Layer>; 5] {
        let has = |name: &str| Self::from_name(name).is_some_and(|n| self.contains(n));
        let strike = match (has("updiagonalstrike"), has("downdiagonalstrike")) {
            (true, true) => Some(Layer::CrossStrike),
            (true, false) => Some(Layer::UpStrike),
            (false, true) => Some(Layer::DownStrike),
            (false, false) => None,
        };
        [
            (has("box") || has("roundedbox")).then_some(Layer::Box),
            strike,
            has("top").then_some(Layer::Top),
            has("bottom").then_some(Layer::Bottom),
            has("radical").then_some(Layer::Radical),
        ]
    }

    /// Whether the notation of this name is one the writers draw.
    pub fn is_drawn(name: &str) -> bool {
        matches!(
            name,
            "box"
                | "roundedbox"
                | "updiagonalstrike"
                | "downdiagonalstrike"
                | "top"
                | "bottom"
                | "radical"
        )
    }
}

/// Which dimensions of phantom content take up space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dimensions {
    pub width: bool,
    pub height: bool,
    pub depth: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verbatim {
    pub notation: Notation,
    pub form: VerbatimForm,
    pub head: TextRef,
    /// Bit `n` is set when argument `n` is in square brackets, clear when
    /// it is in braces. Up to 16 arguments are recorded.
    pub square_brackets: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notation {
    Latex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerbatimForm {
    Command,
    Environment,
}

/// Column alignment of a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// A line between table rows or columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    None,
    Solid,
    Dashed,
}

/// One column of a table: its alignment and the line after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub align: Align,
    pub line_after: Line,
}

/// The stored record of one node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Node {
    head: u32,
    a: u32,
    b: u32,
    pub(super) end: u32,
}

const _: () = assert!(size_of::<Node>() == 16);

// Kind numbers in the low 4 bits of the head word.
const TOKEN: u32 = 0;
const TEXT: u32 = 1;
const ROW: u32 = 2;
const FRACTION: u32 = 3;
const SCRIPT: u32 = 4;
const UNDER_OVER: u32 = 5;
const ROOT: u32 = 6;
const FENCE: u32 = 7;
const TABLE: u32 = 8;
const ENCLOSURE: u32 = 9;
const SPACE: u32 = 10;
const PHANTOM: u32 = 11;
const VERBATIM: u32 = 12;
const UNKNOWN: u32 = 13;
const STYLE: u32 = 14;

/// A set of node kinds, told apart by the kind alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kinds(u16);

impl Kinds {
    /// The number of kinds, which [`Kinds::index`] counts below.
    pub const COUNT: usize = 15;
    pub const TOKEN: Self = Self(1 << TOKEN);
    pub const TABLE: Self = Self(1 << TABLE);
    pub const PHANTOM: Self = Self(1 << PHANTOM);
    /// The kinds that may have children.
    pub const PARENTS: Self =
        Self(((1 << Self::COUNT) - 1) & !(1 << TOKEN | 1 << TEXT | 1 << SPACE));

    /// Whether the kind numbered `index` is in the set.
    pub const fn has_index(self, index: usize) -> bool {
        index < Self::COUNT && self.0 & 1 << index != 0
    }
}

/// The bits an operator's properties take in the head word.
const PROPERTY_BITS: u32 = 7;

/// The bits of what the source states about an operator.
const STATED_BITS: u32 = 3;

/// Packs small fields into the head word, each at the next free bit.
struct Packer(u32, u32);

impl Packer {
    fn new(kind: u32) -> Self {
        Self(kind, 4)
    }

    fn put(mut self, value: u32, bits: u32) -> Self {
        self.0 |= (value & ((1 << bits) - 1)) << self.1;
        self.1 += bits;
        self
    }

    fn flag(self, value: bool) -> Self {
        self.put(u32::from(value), 1)
    }
}

/// Reads small fields back in the order they were packed.
struct Unpacker(u32);

impl Unpacker {
    fn new(head: u32) -> Self {
        Self(head >> 4)
    }

    fn take(&mut self, bits: u32) -> u32 {
        let value = self.0 & ((1 << bits) - 1);
        self.0 >>= bits;
        value
    }

    fn flag(&mut self) -> bool {
        self.take(1) == 1
    }
}

fn text_words(text: TextRef) -> (u32, u32) {
    (text.start, text.len)
}

fn text_from(a: u32, b: u32) -> TextRef {
    TextRef { start: a, len: b }
}

fn form_number(form: Form) -> u32 {
    match form {
        Form::Prefix => 0,
        Form::Infix => 1,
        Form::Postfix => 2,
    }
}

fn form_from(number: u32) -> Form {
    match number {
        0 => Form::Prefix,
        2 => Form::Postfix,
        _ => Form::Infix,
    }
}

impl Node {
    pub(super) fn encode(kind: Kind) -> Self {
        let (head, a, b) = match kind {
            Kind::Token(token) => {
                let (a, b) = text_words(token.text);
                let packer = Packer::new(TOKEN).put(token.variant.number(), 5);
                let head = match token.class {
                    Class::Identifier => packer.put(0, 2),
                    Class::Number => packer.put(1, 2),
                    Class::FunctionName => packer.put(3, 2),
                    Class::Operator(operator) => packer
                        .put(2, 2)
                        .put(form_number(operator.form), 2)
                        .put(u32::from(operator.properties.0), PROPERTY_BITS)
                        .put(u32::from(operator.space_before), 3)
                        .put(u32::from(operator.space_after), 3)
                        .put(u32::from(operator.stated.0), STATED_BITS)
                        .put(u32::from(operator.size.min(MAX_DELIMITER_SIZE)), 3),
                };
                (head.0, a, b)
            }
            Kind::Text { text, variant } => {
                let (a, b) = text_words(text);
                (Packer::new(TEXT).put(variant.number(), 5).0, a, b)
            }
            Kind::Row => (ROW, 0, 0),
            Kind::Fraction { line } => (
                Packer::new(FRACTION).flag(line == FractionLine::None).0,
                0,
                0,
            ),
            Kind::Script {
                right_pairs,
                left_pairs,
            } => (SCRIPT, right_pairs, left_pairs),
            Kind::UnderOver(under_over) => (
                Packer::new(UNDER_OVER)
                    .flag(under_over.accent_below)
                    .flag(under_over.accent_above)
                    .0,
                0,
                0,
            ),
            Kind::Root => (ROOT, 0, 0),
            Kind::Fence { stretchy } => (Packer::new(FENCE).flag(stretchy).0, 0, 0),
            Kind::Table {
                role,
                layout,
                labelled,
            } => (
                Packer::new(TABLE)
                    .flag(role == TableRole::Equations)
                    .flag(labelled)
                    .0,
                layout,
                0,
            ),
            Kind::Enclosure { notations, names } => {
                let (a, b) = text_words(names);
                (Packer::new(ENCLOSURE).put(notations.0, 18).0, a, b)
            }
            Kind::Space { width } => (SPACE, width.cast_unsigned(), 0),
            Kind::Phantom { shown, kept } => (
                Packer::new(PHANTOM)
                    .flag(shown)
                    .flag(kept.width)
                    .flag(kept.height)
                    .flag(kept.depth)
                    .0,
                0,
                0,
            ),
            Kind::Verbatim(verbatim) => {
                let (a, b) = text_words(verbatim.head);
                let head = Packer::new(VERBATIM)
                    .put(0, 4)
                    .flag(verbatim.form == VerbatimForm::Environment)
                    .put(u32::from(verbatim.square_brackets), 16);
                (head.0, a, b)
            }
            Kind::Unknown => (UNKNOWN, 0, 0),
            Kind::Style(style) => {
                let (a, b) = text_words(style.colour);
                let number = style.math_style.map_or(0, MathStyle::number);
                (Packer::new(STYLE).put(number, 3).0, a, b)
            }
        };
        Node { head, a, b, end: 0 }
    }

    /// Whether the node is a row, which costs less than decoding its kind.
    /// The number of the node's kind, below [`Kinds::COUNT`].
    pub(super) fn kind_index(self) -> usize {
        usize::try_from(self.head & 0xF).unwrap_or(0)
    }

    pub(super) fn is_row(self) -> bool {
        self.head & 0xF == ROW
    }

    pub(super) fn kind(self) -> Kind {
        let mut fields = Unpacker::new(self.head);
        match self.head & 0xF {
            TOKEN => {
                let variant = Variant::from_number(fields.take(5));
                let class = match fields.take(2) {
                    0 => Class::Identifier,
                    1 => Class::Number,
                    3 => Class::FunctionName,
                    _ => Class::Operator(Operator {
                        form: form_from(fields.take(2)),
                        properties: OperatorProperties(
                            u8::try_from(fields.take(PROPERTY_BITS)).unwrap_or(0),
                        ),
                        space_before: u8::try_from(fields.take(3)).unwrap_or(0),
                        space_after: u8::try_from(fields.take(3)).unwrap_or(0),
                        stated: Stated(u8::try_from(fields.take(STATED_BITS)).unwrap_or(0)),
                        size: u8::try_from(fields.take(3)).unwrap_or(0),
                    }),
                };
                Kind::Token(Token {
                    class,
                    text: text_from(self.a, self.b),
                    variant,
                })
            }
            TEXT => Kind::Text {
                text: text_from(self.a, self.b),
                variant: Variant::from_number(fields.take(5)),
            },
            FRACTION => Kind::Fraction {
                line: if fields.flag() {
                    FractionLine::None
                } else {
                    FractionLine::Normal
                },
            },
            SCRIPT => Kind::Script {
                right_pairs: self.a,
                left_pairs: self.b,
            },
            UNDER_OVER => Kind::UnderOver(UnderOver {
                accent_below: fields.flag(),
                accent_above: fields.flag(),
            }),
            ROOT => Kind::Root,
            FENCE => Kind::Fence {
                stretchy: fields.flag(),
            },
            TABLE => Kind::Table {
                role: if fields.flag() {
                    TableRole::Equations
                } else {
                    TableRole::Matrix
                },
                layout: self.a,
                labelled: fields.flag(),
            },
            ENCLOSURE => Kind::Enclosure {
                notations: Notations(fields.take(18)),
                names: text_from(self.a, self.b),
            },
            SPACE => Kind::Space {
                width: self.a.cast_signed(),
            },
            PHANTOM => Kind::Phantom {
                shown: fields.flag(),
                kept: Dimensions {
                    width: fields.flag(),
                    height: fields.flag(),
                    depth: fields.flag(),
                },
            },
            VERBATIM => {
                fields.take(4);
                Kind::Verbatim(Verbatim {
                    notation: Notation::Latex,
                    form: if fields.flag() {
                        VerbatimForm::Environment
                    } else {
                        VerbatimForm::Command
                    },
                    head: text_from(self.a, self.b),
                    square_brackets: u16::try_from(fields.take(16)).unwrap_or(0),
                })
            }
            UNKNOWN => Kind::Unknown,
            STYLE => Kind::Style(Style {
                math_style: MathStyle::from_number(fields.take(3)),
                colour: text_from(self.a, self.b),
            }),
            _ => Kind::Row,
        }
    }

    /// The table layout index of a `Table` node.
    pub(super) fn layout(self) -> Option<u32> {
        (self.head & 0xF == TABLE).then_some(self.a)
    }

    /// The same node with its table layout index replaced.
    pub(super) fn with_layout(mut self, layout: u32) -> Self {
        if self.head & 0xF == TABLE {
            self.a = layout;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_survives_packing() {
        let text = TextRef::scratch(5, 9);
        let kinds = [
            Kind::Token(Token {
                class: Class::Operator(Operator {
                    form: Form::Postfix,
                    properties: OperatorProperties::STRETCHY
                        .union(OperatorProperties::SEPARATOR)
                        .union(OperatorProperties::ACCENT)
                        .union(OperatorProperties::DICTIONARY_SPACING),
                    space_before: 7,
                    space_after: 3,
                    stated: Stated::FORM.union(Stated::STRETCH.union(Stated::ORDINARY)),
                    size: 3,
                }),
                text,
                variant: Variant::Stretched,
            }),
            Kind::Token(Token {
                class: Class::FunctionName,
                text,
                variant: Variant::Normal,
            }),
            Kind::Text {
                text,
                variant: Variant::Monospace,
            },
            Kind::Row,
            Kind::Fraction {
                line: FractionLine::None,
            },
            Kind::Script {
                right_pairs: 3,
                left_pairs: 70_000,
            },
            Kind::UnderOver(UnderOver {
                accent_below: true,
                accent_above: false,
            }),
            Kind::Root,
            Kind::Fence { stretchy: true },
            Kind::Table {
                role: TableRole::Equations,
                layout: 12,
                labelled: true,
            },
            Kind::Enclosure {
                notations: Notations(0b10_1000_0000_0000_0001),
                names: text,
            },
            Kind::Space { width: -3 },
            Kind::Phantom {
                shown: false,
                kept: Dimensions {
                    width: true,
                    height: false,
                    depth: true,
                },
            },
            Kind::Verbatim(Verbatim {
                notation: Notation::Latex,
                form: VerbatimForm::Environment,
                head: text,
                square_brackets: 0b1000_0000_0000_0010,
            }),
            Kind::Unknown,
            Kind::Style(Style {
                math_style: Some(MathStyle::ScriptScript),
                colour: text,
            }),
            Kind::Style(Style {
                math_style: None,
                colour: TextRef::EMPTY,
            }),
        ];
        for kind in kinds {
            assert_eq!(Node::encode(kind).kind(), kind);
        }
    }

    #[test]
    fn variants_are_listed_in_declaration_order() {
        for (number, (variant, _)) in VARIANTS.iter().enumerate() {
            assert_eq!(variant.number() as usize, number);
        }
    }

    #[test]
    fn text_refs_outside_the_limit_are_empty() {
        assert_eq!(TextRef::input(0, 1 << 31), TextRef::EMPTY);
        assert_eq!(TextRef::input(5, 3), TextRef::input(5, 5));
        assert!(TextRef::scratch(2, 4).is_scratch());
        assert_eq!(TextRef::input(10, 20).slice(2, 4), TextRef::input(12, 14));
    }
}
