//! The element and attribute names the MathML reader distinguishes,
//! recognised once while parsing.
//!
//! Names are compared without regard to case. Each lookup lowercases the
//! name into a small buffer and matches it against the known names.

/// The element names the reader distinguishes: one variant per
/// presentation element, and one for each other group of names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    /// `math`
    Math,
    /// `mrow`
    Mrow,
    /// `mi`
    Mi,
    /// `mn`
    Mn,
    /// `mo`
    Mo,
    /// `mtext`
    Mtext,
    /// `ms`
    Ms,
    /// `mspace`
    Mspace,
    /// `mglyph`
    Mglyph,
    /// `semantics`
    Semantics,
    /// `annotation`
    Annotation,
    /// `annotation-xml`
    AnnotationXml,
    /// `mfrac`
    Mfrac,
    /// `msqrt`
    Msqrt,
    /// `mroot`
    Mroot,
    /// `msub`
    Msub,
    /// `msup`
    Msup,
    /// `msubsup`
    Msubsup,
    /// `mmultiscripts`
    Mmultiscripts,
    /// `mprescripts`
    Mprescripts,
    /// `none`
    None,
    /// `munder`
    Munder,
    /// `mover`
    Mover,
    /// `munderover`
    Munderover,
    /// `mfenced`
    Mfenced,
    /// `menclose`
    Menclose,
    /// `mtable`
    Mtable,
    /// `mtr`
    Mtr,
    /// `mlabeledtr`
    Mlabeledtr,
    /// `mtd`
    Mtd,
    /// `maligngroup`
    Maligngroup,
    /// `malignmark`
    Malignmark,
    /// `mstyle`
    Mstyle,
    /// `mpadded`
    Mpadded,
    /// `mphantom`
    Mphantom,
    /// `merror`
    Merror,
    /// `maction`
    Maction,
    /// A content markup element.
    Content,
    /// An elementary math element.
    ElementaryMath,
    /// A name that MathML does not define.
    Other,
}

impl Name {
    /// Token elements hold only text.
    pub fn is_token(self) -> bool {
        matches!(
            self,
            Name::Mi | Name::Mn | Name::Mo | Name::Mtext | Name::Ms | Name::Mspace | Name::Mglyph
        )
    }

    /// The name of an element from its local name, as written.
    #[allow(clippy::too_many_lines, reason = "one arm per known name")]
    pub fn of(local_name: &str) -> Self {
        let mut buffer = [0_u8; 24];
        let Some(lower) = lowercase(local_name, &mut buffer) else {
            return Name::Other;
        };
        match lower {
            b"annotation" => Name::Annotation,
            b"annotation-xml" => Name::AnnotationXml,
            b"maction" => Name::Maction,
            b"maligngroup" => Name::Maligngroup,
            b"malignmark" => Name::Malignmark,
            b"math" => Name::Math,
            b"menclose" => Name::Menclose,
            b"merror" => Name::Merror,
            b"mfenced" => Name::Mfenced,
            b"mfrac" => Name::Mfrac,
            b"mglyph" => Name::Mglyph,
            b"mi" => Name::Mi,
            b"mlabeledtr" => Name::Mlabeledtr,
            b"mmultiscripts" => Name::Mmultiscripts,
            b"mn" => Name::Mn,
            b"mo" => Name::Mo,
            b"mover" => Name::Mover,
            b"mpadded" => Name::Mpadded,
            b"mphantom" => Name::Mphantom,
            b"mprescripts" => Name::Mprescripts,
            b"mroot" => Name::Mroot,
            b"mrow" => Name::Mrow,
            b"ms" => Name::Ms,
            b"mspace" => Name::Mspace,
            b"msqrt" => Name::Msqrt,
            b"mstyle" => Name::Mstyle,
            b"msub" => Name::Msub,
            b"msubsup" => Name::Msubsup,
            b"msup" => Name::Msup,
            b"mtable" => Name::Mtable,
            b"mtd" => Name::Mtd,
            b"mtext" => Name::Mtext,
            b"mtr" => Name::Mtr,
            b"munder" => Name::Munder,
            b"munderover" => Name::Munderover,
            b"none" => Name::None,
            b"semantics" => Name::Semantics,
            b"mlongdiv" | b"mscarries" | b"mscarry" | b"msgroup" | b"msline" | b"msrow"
            | b"mstack" => Name::ElementaryMath,
            b"abs"
            | b"and"
            | b"apply"
            | b"approx"
            | b"arccos"
            | b"arccosh"
            | b"arccot"
            | b"arccoth"
            | b"arccsc"
            | b"arccsch"
            | b"arcsec"
            | b"arcsech"
            | b"arcsin"
            | b"arcsinh"
            | b"arctan"
            | b"arctanh"
            | b"arg"
            | b"bind"
            | b"bvar"
            | b"card"
            | b"cartesianproduct"
            | b"cbytes"
            | b"ceiling"
            | b"cerror"
            | b"ci"
            | b"cn"
            | b"codomain"
            | b"complexes"
            | b"compose"
            | b"condition"
            | b"conjugate"
            | b"cos"
            | b"cosh"
            | b"cot"
            | b"coth"
            | b"cs"
            | b"csc"
            | b"csch"
            | b"csymbol"
            | b"curl"
            | b"declare"
            | b"degree"
            | b"determinant"
            | b"diff"
            | b"divergence"
            | b"divide"
            | b"domain"
            | b"domainofapplication"
            | b"emptyset"
            | b"eq"
            | b"equivalent"
            | b"eulergamma"
            | b"exists"
            | b"exp"
            | b"exponentiale"
            | b"factorial"
            | b"factorof"
            | b"false"
            | b"floor"
            | b"fn"
            | b"forall"
            | b"gcd"
            | b"geq"
            | b"grad"
            | b"gt"
            | b"ident"
            | b"image"
            | b"imaginary"
            | b"imaginaryi"
            | b"implies"
            | b"in"
            | b"infinity"
            | b"int"
            | b"integers"
            | b"intersect"
            | b"interval"
            | b"inverse"
            | b"lambda"
            | b"laplacian"
            | b"lcm"
            | b"leq"
            | b"limit"
            | b"list"
            | b"ln"
            | b"log"
            | b"logbase"
            | b"lowlimit"
            | b"lt"
            | b"matrix"
            | b"matrixrow"
            | b"max"
            | b"mean"
            | b"median"
            | b"min"
            | b"minus"
            | b"mode"
            | b"moment"
            | b"momentabout"
            | b"naturalnumbers"
            | b"neq"
            | b"not"
            | b"notanumber"
            | b"notin"
            | b"notprsubset"
            | b"notsubset"
            | b"or"
            | b"otherwise"
            | b"outerproduct"
            | b"partialdiff"
            | b"pi"
            | b"piece"
            | b"piecewise"
            | b"plus"
            | b"power"
            | b"primes"
            | b"product"
            | b"prsubset"
            | b"quotient"
            | b"rationals"
            | b"real"
            | b"reals"
            | b"reln"
            | b"rem"
            | b"root"
            | b"scalarproduct"
            | b"sdev"
            | b"sec"
            | b"sech"
            | b"selector"
            | b"sep"
            | b"set"
            | b"setdiff"
            | b"share"
            | b"sin"
            | b"sinh"
            | b"subset"
            | b"sum"
            | b"tan"
            | b"tanh"
            | b"tendsto"
            | b"times"
            | b"transpose"
            | b"true"
            | b"union"
            | b"uplimit"
            | b"variance"
            | b"vector"
            | b"vectorproduct"
            | b"xor" => Name::Content,
            _ => Name::Other,
        }
    }
}

/// The attribute names the reader uses. Attributes with other names are
/// not kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attr {
    /// `accent`
    Accent,
    /// `accentunder`
    AccentUnder,
    /// `actiontype`
    ActionType,
    /// `align`
    Align,
    /// `alt`
    Alt,
    /// `alttext`
    AltText,
    /// `background`
    Background,
    /// `bevelled`
    Bevelled,
    /// `close`
    Close,
    /// `color`
    Color,
    /// `columnalign`
    ColumnAlign,
    /// `columnlines`
    ColumnLines,
    /// `columnspacing`
    ColumnSpacing,
    /// `columnspan`
    ColumnSpan,
    /// `columnwidth`
    ColumnWidth,
    /// `crossout`
    CrossOut,
    /// `denomalign`
    DenomAlign,
    /// `depth`
    Depth,
    /// `dir`
    Dir,
    /// `display`
    Display,
    /// `displaystyle`
    DisplayStyle,
    /// `encoding`
    Encoding,
    /// `equalcolumns`
    EqualColumns,
    /// `equalrows`
    EqualRows,
    /// `fence`
    Fence,
    /// `fontfamily`
    FontFamily,
    /// `fontsize`
    FontSize,
    /// `fontstyle`
    FontStyle,
    /// `fontweight`
    FontWeight,
    /// `form`
    Form,
    /// `frame`
    Frame,
    /// `framespacing`
    FrameSpacing,
    /// `height`
    Height,
    /// `largeop`
    LargeOp,
    /// `linebreak`
    LineBreak,
    /// `linethickness`
    LineThickness,
    /// `lquote`
    LQuote,
    /// `lspace`
    LSpace,
    /// `mathbackground`
    MathBackground,
    /// `mathcolor`
    MathColor,
    /// `mathsize`
    MathSize,
    /// `mathvariant`
    MathVariant,
    /// `maxsize`
    MaxSize,
    /// `minsize`
    MinSize,
    /// `mode`
    Mode,
    /// `movablelimits`
    MovableLimits,
    /// `notation`
    Notation,
    /// `numalign`
    NumAlign,
    /// `open`
    Open,
    /// `rowalign`
    RowAlign,
    /// `rowlines`
    RowLines,
    /// `rowspacing`
    RowSpacing,
    /// `rowspan`
    RowSpan,
    /// `rquote`
    RQuote,
    /// `rspace`
    RSpace,
    /// `scriptlevel`
    ScriptLevel,
    /// `selection`
    Selection,
    /// `separator`
    Separator,
    /// `separators`
    Separators,
    /// `side`
    Side,
    /// `stretchy`
    Stretchy,
    /// `subscriptshift`
    SubscriptShift,
    /// `superscriptshift`
    SuperscriptShift,
    /// `symmetric`
    Symmetric,
    /// `voffset`
    Voffset,
    /// `width`
    Width,
}

impl Attr {
    /// The attribute of a name as written, prefix included.
    pub fn of(name: &str) -> Option<Self> {
        let mut buffer = [0_u8; 24];
        let lower = lowercase(name, &mut buffer)?;
        Some(match lower {
            b"accent" => Attr::Accent,
            b"accentunder" => Attr::AccentUnder,
            b"actiontype" => Attr::ActionType,
            b"align" => Attr::Align,
            b"alt" => Attr::Alt,
            b"alttext" => Attr::AltText,
            b"background" => Attr::Background,
            b"bevelled" => Attr::Bevelled,
            b"close" => Attr::Close,
            b"color" => Attr::Color,
            b"columnalign" => Attr::ColumnAlign,
            b"columnlines" => Attr::ColumnLines,
            b"columnspacing" => Attr::ColumnSpacing,
            b"columnspan" => Attr::ColumnSpan,
            b"columnwidth" => Attr::ColumnWidth,
            b"crossout" => Attr::CrossOut,
            b"denomalign" => Attr::DenomAlign,
            b"depth" => Attr::Depth,
            b"dir" => Attr::Dir,
            b"display" => Attr::Display,
            b"displaystyle" => Attr::DisplayStyle,
            b"encoding" => Attr::Encoding,
            b"equalcolumns" => Attr::EqualColumns,
            b"equalrows" => Attr::EqualRows,
            b"fence" => Attr::Fence,
            b"fontfamily" => Attr::FontFamily,
            b"fontsize" => Attr::FontSize,
            b"fontstyle" => Attr::FontStyle,
            b"fontweight" => Attr::FontWeight,
            b"form" => Attr::Form,
            b"frame" => Attr::Frame,
            b"framespacing" => Attr::FrameSpacing,
            b"height" => Attr::Height,
            b"largeop" => Attr::LargeOp,
            b"linebreak" => Attr::LineBreak,
            b"linethickness" => Attr::LineThickness,
            b"lquote" => Attr::LQuote,
            b"lspace" => Attr::LSpace,
            b"mathbackground" => Attr::MathBackground,
            b"mathcolor" => Attr::MathColor,
            b"mathsize" => Attr::MathSize,
            b"mathvariant" => Attr::MathVariant,
            b"maxsize" => Attr::MaxSize,
            b"minsize" => Attr::MinSize,
            b"mode" => Attr::Mode,
            b"movablelimits" => Attr::MovableLimits,
            b"notation" => Attr::Notation,
            b"numalign" => Attr::NumAlign,
            b"open" => Attr::Open,
            b"rowalign" => Attr::RowAlign,
            b"rowlines" => Attr::RowLines,
            b"rowspacing" => Attr::RowSpacing,
            b"rowspan" => Attr::RowSpan,
            b"rquote" => Attr::RQuote,
            b"rspace" => Attr::RSpace,
            b"scriptlevel" => Attr::ScriptLevel,
            b"selection" => Attr::Selection,
            b"separator" => Attr::Separator,
            b"separators" => Attr::Separators,
            b"side" => Attr::Side,
            b"stretchy" => Attr::Stretchy,
            b"subscriptshift" => Attr::SubscriptShift,
            b"superscriptshift" => Attr::SuperscriptShift,
            b"symmetric" => Attr::Symmetric,
            b"voffset" => Attr::Voffset,
            b"width" => Attr::Width,
            _ => return None,
        })
    }
}

/// Writes `name` in lowercase into `buffer` and returns that part of
/// it, or `None` when the name is longer than any known name.
fn lowercase<'a>(name: &str, buffer: &'a mut [u8; 24]) -> Option<&'a [u8]> {
    let lower = buffer.get_mut(..name.len())?;
    for (slot, byte) in lower.iter_mut().zip(name.bytes()) {
        *slot = byte.to_ascii_lowercase();
    }
    Some(lower)
}
