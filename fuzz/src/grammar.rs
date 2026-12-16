//! A grammar of MathML, driven by the fuzzer's bytes.
//!
//! The grammar produces mostly well-formed formulas out of every element
//! the reader knows, and breaks a few of them on purpose: a missing or
//! wrong closing tag, an unquoted attribute, an entity cut short. Counts
//! such as the length of a run of combining marks come from the bytes as
//! numbers, so a few bytes describe an input of hundreds of kilobytes.

use arbitrary::Unstructured;

/// The generator stops opening new elements and long runs once the
/// output is this long. Each input runs through every MathML converter
/// three times, so the longest one takes about 7 s in a fuzz build on a
/// laptop, which leaves room under the fuzzer's timeout of 30 s on a
/// slower CI runner.
const MAX_LEN: usize = 1 << 18;

/// Nesting of the ordinary productions; the deep chains go further.
const MAX_DEPTH: usize = 7;

/// Prefixes of element names: none, a namespace prefix, and the case and
/// shape variants the reader has to tolerate.
const PREFIXES: &[&str] = &["", "", "", "mml:", "m:", "MML:", "math:", ":"];

/// Token elements: they hold text.
const TOKENS: &[&str] = &["mi", "mn", "mo", "mtext", "ms", "mspace", "mglyph"];

/// Elements with children: the name, and the usual number of children.
const CONTAINERS: &[(&str, usize)] = &[
    ("mrow", 3),
    ("mstyle", 2),
    ("mpadded", 1),
    ("mphantom", 1),
    ("merror", 1),
    ("menclose", 1),
    ("mfrac", 2),
    ("msqrt", 1),
    ("mroot", 2),
    ("msub", 2),
    ("msup", 2),
    ("msubsup", 3),
    ("munder", 2),
    ("mover", 2),
    ("munderover", 3),
    ("mfenced", 3),
    ("maction", 2),
    ("annotation-xml", 1),
    ("maligngroup", 0),
    ("malignmark", 0),
    ("none", 0),
    ("mprescripts", 0),
];

/// Elements of content markup, elementary math and names MathML does not
/// define.
const FOREIGN: &[&str] = &[
    "apply",
    "ci",
    "cn",
    "plus",
    "times",
    "csymbol",
    "bvar",
    "lambda",
    "piecewise",
    "mstack",
    "msgroup",
    "msline",
    "mlongdiv",
    "mscarries",
    "mscarry",
    "msrow",
    "foo",
    "b",
    "span",
    "svg",
    "annotation",
    "semantics",
    "mtable",
    "mtr",
    "mtd",
    "mlabeledtr",
    "math",
    "",
];

const ATTRIBUTES: &[&str] = &[
    "accent",
    "accentunder",
    "actiontype",
    "align",
    "alt",
    "alttext",
    "background",
    "bevelled",
    "close",
    "color",
    "columnalign",
    "columnlines",
    "columnspacing",
    "columnspan",
    "columnwidth",
    "crossout",
    "denomalign",
    "depth",
    "dir",
    "display",
    "displaystyle",
    "encoding",
    "equalcolumns",
    "equalrows",
    "fence",
    "fontfamily",
    "fontsize",
    "fontstyle",
    "fontweight",
    "form",
    "frame",
    "framespacing",
    "height",
    "largeop",
    "linebreak",
    "linethickness",
    "lquote",
    "lspace",
    "mathbackground",
    "mathcolor",
    "mathsize",
    "mathvariant",
    "maxsize",
    "minsize",
    "mode",
    "movablelimits",
    "notation",
    "numalign",
    "open",
    "rowalign",
    "rowlines",
    "rowspacing",
    "rowspan",
    "rquote",
    "rspace",
    "scriptlevel",
    "selection",
    "separator",
    "separators",
    "side",
    "stretchy",
    "subscriptshift",
    "superscriptshift",
    "symmetric",
    "voffset",
    "width",
    "type",
    "base",
    "closure",
    "cd",
    "definitionURL",
    // Names the reader does not keep.
    "class",
    "id",
    "href",
    "style",
    "xmlns",
    "xmlns:mml",
    "xml:lang",
    "xlink:href",
    "data-x",
    "DISPLAY",
    "MathVariant",
    "",
];

/// Empty content elements that name operators and constants, and
/// `csymbol` names, some of which take qualifiers or bound variables.
const CONTENT_OPERATORS: &[&str] = &[
    "plus",
    "minus",
    "times",
    "divide",
    "power",
    "root",
    "exp",
    "ln",
    "log",
    "sin",
    "abs",
    "factorial",
    "eq",
    "lt",
    "geq",
    "and",
    "or",
    "not",
    "implies",
    "in",
    "union",
    "setdiff",
    "sum",
    "product",
    "int",
    "diff",
    "partialdiff",
    "limit",
    "forall",
    "exists",
    "max",
    "gcd",
    "compose",
    "inverse",
    "transpose",
    "selector",
    "conjugate",
    "quotient",
    "rem",
    "floor",
    "tendsto",
    "pi",
    "infinity",
    "exponentiale",
    "naturalnumbers",
    "true",
    "plus-or-minus",
    "foo",
];

/// Names of `csymbol` content: operators of the table, symbols of
/// systems-biology models and of TeX conversions, and unknown names.
const CONTENT_SYMBOLS: &[&str] = &[
    "plus",
    "subscript",
    "superscript",
    "time",
    "delay",
    "fragments",
    "formulae-sequence",
    "differential-d",
    "delimited-[]",
    "absent",
    "conditional-set",
    "binomial",
    "x",
    "RCH",
    "",
];

/// Content elements that hold arguments, with their usual number.
const CONTENT_CONTAINERS: &[(&str, usize)] = &[
    ("set", 2),
    ("list", 3),
    ("vector", 2),
    ("interval", 2),
    ("lambda", 2),
    ("piecewise", 2),
    ("piece", 2),
    ("otherwise", 1),
    ("matrix", 2),
    ("matrixrow", 2),
    ("cerror", 2),
    ("fn", 1),
    ("bind", 3),
    ("reln", 3),
    ("declare", 1),
];

/// Qualifiers of content markup.
const QUALIFIERS: &[&str] = &[
    "bvar",
    "lowlimit",
    "uplimit",
    "degree",
    "logbase",
    "condition",
    "domainofapplication",
    "momentabout",
];

/// Attribute values, plausible and not.
const VALUES: &[&str] = &[
    "true",
    "false",
    "TRUE",
    "1",
    "0",
    "-1",
    "2",
    "3",
    "99999999999999999999",
    "-0",
    "NaN",
    "1e9",
    "0.5",
    "1em",
    "0pt",
    "-1ex",
    "2px",
    "3.5mm",
    "5%",
    "thin",
    "medium",
    "thick",
    "thinmathspace",
    "veryverythickmathspace",
    "negativethinmathspace",
    "auto",
    "fit",
    "left",
    "right",
    "center",
    "top",
    "bottom",
    "baseline",
    "axis",
    "solid",
    "dashed",
    "none",
    "block",
    "inline",
    "prefix",
    "infix",
    "postfix",
    "normal",
    "bold",
    "italic",
    "bold-italic",
    "double-struck",
    "script",
    "fraktur",
    "sans-serif",
    "monospace",
    "initial",
    "tailed",
    "stretched",
    "box",
    "circle",
    "longdiv",
    "actuarial",
    "radical",
    "updiagonalstrike",
    "updiagonalstrike downdiagonalstrike horizontalstrike",
    "toggle",
    "statusline",
    "(",
    ")",
    "[",
    "|",
    "||",
    "\u{2016}",
    "{",
    ",",
    ";",
    ", ; |",
    "left right center",
    "left right",
    "1 2 3",
    "a b c d",
    " x ",
    "x",
    "",
    " ",
    "&lt;",
    "&#x3B1;",
    "&foo;",
    "\u{0}",
    "\u{3b1}",
    "\u{302}",
    "\u{2061}",
    "\\",
    "'",
    "application/x-tex",
    "TeX",
    "MathML-Presentation",
    "integer",
    "real",
    "e-notation",
    "rational",
    "complex-cartesian",
    "complex-polar",
    "constant",
    "16",
    "open",
    "closed",
    "open-closed",
    "closed-open",
    "arith1",
    "ambiguous",
    "http://www.sbml.org/sbml/symbols/time",
    "http://www.sbml.org/sbml/symbols/delay",
    "#",
];

/// Encodings of annotations.
const ENCODINGS: &[&str] = &[
    "application/x-tex",
    "application/x-latex",
    "application/tex",
    "text/x-tex",
    "text/tex",
    "TeX",
    "LaTeX",
    " tex ",
    "tex",
    "MathML-Presentation",
    "application/mathml-presentation+xml",
    "MathML-Content",
    "MathML",
    "application/mathml+xml",
    "text/html",
    "application/x-maple",
    "",
];

/// Text of annotations and of the `alttext` attribute: TeX that is usable,
/// unusable and hostile.
const TEX: &[&str] = &[
    "x^2",
    "x^{2}",
    "\\frac{a}{b}",
    "$x$",
    "$$x$$",
    "\\(x\\)",
    "\\[x\\]",
    "}",
    "{",
    "\\",
    "\\\\",
    "%",
    "x%",
    "\\text{<b>}",
    "</math>",
    "<math><mi>y</mi></math>",
    "<script>",
    "x\u{0}y",
    "\u{feff}",
    "\u{1d431}",
    "\n\\begin{matrix}a\\end{matrix}\n",
    "",
    " ",
];

/// Pieces of text: characters that the reader or a writer treats
/// specially, and some it does not.
const CHARS: &[&str] = &[
    "x",
    "y",
    "f",
    "2",
    "0",
    ".",
    ",",
    "+",
    "-",
    "=",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "|",
    "<",
    ">",
    "&",
    "\\",
    "$",
    "%",
    "^",
    "_",
    "~",
    "#",
    "'",
    "\"",
    "`",
    "sin",
    "lim",
    "\u{3b1}",
    "\u{3c0}",
    "\u{2211}",
    "\u{222b}",
    "\u{221e}",
    "\u{221a}",
    "\u{2192}",
    "\u{2264}",
    "\u{2212}",
    "\u{b0}",
    "\u{2032}",
    "\u{f8}",
    "\u{e9}",
    "e\u{301}",
    "\u{fb01}",
    "\u{2061}",
    "\u{2062}",
    "\u{2063}",
    "\u{2064}",
    "\u{200b}",
    "\u{200d}",
    "\u{feff}",
    "\u{0}",
    "\u{1}",
    "\u{1b}",
    "\u{7f}",
    "\u{85}",
    "\u{9f}",
    "\t",
    "\n",
    "\r",
    " ",
    "  ",
    "\u{a0}",
    "\u{2003}",
    "\u{2009}",
    "\u{205f}",
    "\u{3000}",
    "\u{2028}",
    "\u{202e}",
    "\u{e000}",
    "\u{fffd}",
    "\u{ffff}",
    "\u{10ffff}",
    "\u{1d431}",
    "\u{1d6db}",
    "\u{1d7d8}",
    "\u{1d538}",
    "\u{300}",
    "\u{302}",
    "\u{338}",
    "\u{20d7}",
    "\u{fe0f}",
    "\u{300}\u{301}\u{302}",
];

/// Combining marks, for the runs that follow a base character.
const MARKS: &[&str] = &[
    "\u{300}",
    "\u{301}",
    "\u{302}",
    "\u{303}",
    "\u{304}",
    "\u{308}",
    "\u{30c}",
    "\u{338}",
    "\u{20d7}",
    "\u{20e1}",
    "\u{fe00}",
    "\u{1d165}",
];

const ENTITIES: &[&str] = &[
    "&alpha;",
    "&lt;",
    "&gt;",
    "&amp;",
    "&quot;",
    "&apos;",
    "&nbsp;",
    "&InvisibleTimes;",
    "&ApplyFunction;",
    "&int;",
    "&Sum;",
    "&notin;",
    "&NotEqualTilde;",
    "&AMP;",
    "&foo;",
    "&alpha",
    "&",
    "&;",
    "&#",
    "&#;",
    "&#x;",
    "&#0;",
    "&#1;",
    "&#128;",
    "&#x9F;",
    "&#x3B1;",
    "&#X41;",
    "&#945;",
    "&#xD800;",
    "&#xDFFF;",
    "&#xFEFF;",
    "&#xFFFE;",
    "&#x1D431;",
    "&#x10FFFF;",
    "&#x110000;",
    "&#99999999999;",
    "&amp;amp;",
    "&lt",
];

/// Other markup that may stand between elements.
const MISC: &[&str] = &[
    "<!-- c -->",
    "<!---->",
    "<!--",
    "-->",
    "<![CDATA[x<y]]>",
    "<![CDATA[",
    "]]>",
    "<?pi x?>",
    "<?xml version=\"1.0\"?>",
    "<!DOCTYPE math>",
    "</>",
    "<>",
    "<",
    ">",
    "</",
    "<1>",
    "<a b=\"c\"",
];

/// Counts of long runs. The edges of the depth limit and of the 16-bit
/// range come first, since a limit is where an off-by-one hides.
const COUNTS: &[usize] = &[
    2, 3, 10, 100, 255, 256, 257, 258, 1_000, 4_096, 10_000, 20_000, 50_000, 65_535, 65_536,
];

struct Generator<'a, 'b> {
    bytes: &'a mut Unstructured<'b>,
    out: String,
    prefix: &'static str,
}

/// The MathML that `data` describes.
pub fn mathml(data: &[u8]) -> String {
    let mut bytes = Unstructured::new(data);
    let mut generator = Generator {
        bytes: &mut bytes,
        out: String::new(),
        prefix: "",
    };
    generator.document();
    generator.out
}

impl Generator<'_, '_> {
    /// A number below `bound`; zero when the bytes are used up.
    fn below(&mut self, bound: usize) -> usize {
        self.bytes
            .int_in_range(0..=bound.saturating_sub(1))
            .unwrap_or(0)
    }

    /// True once in `n` times.
    fn once_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<T: Copy + Default>(&mut self, items: &[T]) -> T {
        let index = self.below(items.len());
        items.get(index).copied().unwrap_or_default()
    }

    fn full(&self) -> bool {
        self.out.len() >= MAX_LEN
    }

    /// A count: usually small, sometimes one of the edge counts, and
    /// sometimes any number up to `max`, at most what fits in the output.
    fn count(&mut self, small: usize, max: usize) -> usize {
        let room = MAX_LEN.saturating_sub(self.out.len());
        let n = match self.below(8) {
            0 => self.pick(COUNTS),
            1 => self.below(max.max(1)),
            _ => self.below(small.max(1)),
        };
        n.min(max).min(room)
    }

    fn push_repeated(&mut self, unit: &str, n: usize) {
        for _ in 0..n {
            self.out.push_str(unit);
        }
    }

    fn document(&mut self) {
        self.prefix = self.pick(PREFIXES);
        if self.once_in(12) {
            let misc = self.pick(MISC);
            self.out.push_str(misc);
        }
        let attributes = !self.once_in(16);
        let copies = if self.once_in(20) { 2 } else { 1 };
        for _ in 0..copies {
            self.open("math", attributes);
            let children = 1 + self.below(3);
            for _ in 0..children {
                self.node(0);
            }
            self.close("math");
        }
        if self.once_in(12) {
            self.text();
        }
    }

    /// Writes `<name attributes>`.
    fn open(&mut self, name: &str, with_attributes: bool) {
        let prefix = if self.once_in(40) { "" } else { self.prefix };
        self.out.push('<');
        self.out.push_str(prefix);
        match self.below(30) {
            0 => self.out.push_str(&name.to_uppercase()),
            _ => self.out.push_str(name),
        }
        if with_attributes {
            self.attributes(name);
        }
        match self.below(60) {
            0 => {}
            1 => self.out.push_str("/>"),
            _ => self.out.push('>'),
        }
    }

    /// Writes `</name>`, or breaks it.
    fn close(&mut self, name: &str) {
        match self.below(40) {
            0 => {}
            1 => {
                let other = self.pick(TOKENS);
                self.out.push_str("</");
                self.out.push_str(self.prefix);
                self.out.push_str(other);
                self.out.push('>');
            }
            2 => {
                self.out.push_str("</");
                self.out.push_str(name);
            }
            _ => {
                self.out.push_str("</");
                self.out.push_str(self.prefix);
                self.out.push_str(name);
                self.out.push('>');
            }
        }
    }

    fn attributes(&mut self, element: &str) {
        let count = match self.below(30) {
            0 => self.count(8, 600),
            1..=10 => 1 + self.below(3),
            _ => 0,
        };
        for _ in 0..count {
            let name = if self.once_in(6) {
                self.pick(ATTRIBUTES)
            } else {
                self.attribute_of(element)
            };
            self.out.push(' ');
            self.out.push_str(name);
            if self.once_in(40) {
                continue;
            }
            self.out.push('=');
            let value = if self.once_in(5) {
                // A value made of characters, so that attributes get the
                // same odd text as content.
                self.pick(CHARS)
            } else if name == "alttext" || name == "encoding" {
                self.pick(if name == "alttext" { TEX } else { ENCODINGS })
            } else {
                self.pick(VALUES)
            };
            match self.below(12) {
                0 => self.out.push_str(value),
                1 => {
                    self.out.push('\'');
                    self.out.push_str(value);
                    self.out.push('\'');
                }
                2 => {
                    self.out.push('"');
                    self.out.push_str(value);
                }
                _ => {
                    self.out.push('"');
                    self.out.push_str(&value.replace('"', "&quot;"));
                    self.out.push('"');
                }
            }
        }
    }

    /// An attribute that the element can use, mostly.
    fn attribute_of(&mut self, element: &str) -> &'static str {
        let names: &[&str] = match element {
            "math" => &["display", "alttext", "xmlns", "xmlns:mml", "dir", "mode"],
            "mi" | "mn" | "mo" | "mtext" | "ms" => &[
                "mathvariant",
                "mathsize",
                "mathcolor",
                "form",
                "stretchy",
                "fence",
                "separator",
                "lspace",
                "rspace",
                "largeop",
                "movablelimits",
                "symmetric",
                "minsize",
                "maxsize",
                "accent",
                "lquote",
                "rquote",
                "linebreak",
            ],
            "mspace" => &["width", "height", "depth", "linebreak"],
            "mglyph" => &["alt", "width", "height"],
            "mfrac" => &["linethickness", "bevelled", "numalign", "denomalign"],
            "mfenced" => &["open", "close", "separators"],
            "menclose" => &["notation"],
            "mtable" => &[
                "columnalign",
                "rowalign",
                "columnlines",
                "rowlines",
                "frame",
                "displaystyle",
                "equalrows",
                "equalcolumns",
                "side",
                "columnspacing",
                "rowspacing",
                "framespacing",
                "width",
            ],
            "mtr" | "mlabeledtr" | "mtd" => &[
                "columnalign",
                "rowalign",
                "rowspan",
                "columnspan",
                "columnwidth",
            ],
            "mover" | "munderover" | "munder" => &["accent", "accentunder", "align"],
            "mstyle" => &[
                "mathvariant",
                "displaystyle",
                "scriptlevel",
                "mathcolor",
                "mathsize",
            ],
            "mpadded" => &["width", "height", "depth", "lspace", "voffset"],
            "msub" | "msup" | "msubsup" | "mmultiscripts" => {
                &["subscriptshift", "superscriptshift"]
            }
            "maction" => &["actiontype", "selection"],
            "annotation" | "annotation-xml" => &["encoding"],
            "cn" => &["type", "base"],
            "ci" => &["type", "mathvariant"],
            "csymbol" => &["cd", "definitionURL", "encoding"],
            "interval" => &["closure"],
            "share" => &["href"],
            _ => &["class", "id", "style", "mathbackground", "dir"],
        };
        self.pick(names)
    }

    /// One node in the content of an element: an element, text or other
    /// markup.
    fn node(&mut self, depth: usize) {
        if self.full() {
            return;
        }
        match self.below(40) {
            0 => self.text(),
            1 => {
                let misc = self.pick(MISC);
                self.out.push_str(misc);
            }
            2 => {
                let entity = self.pick(ENTITIES);
                self.out.push_str(entity);
            }
            _ => self.element(depth),
        }
    }

    fn element(&mut self, depth: usize) {
        if depth > MAX_DEPTH || self.full() {
            return self.token();
        }
        match self.below(40) {
            0..=11 => self.token(),
            12..=14 => self.row(depth),
            15..=17 => self.table(depth),
            18..=19 => self.semantics(depth),
            20..=21 => self.multiscripts(depth),
            22 => self.deep(),
            23 => self.wide_row(),
            24 => self.long_text(),
            25 => self.marks(),
            26 => self.foreign(depth),
            27..=30 => self.content(depth),
            _ => self.container(depth),
        }
    }

    /// A token element with a little text, or with a long run.
    fn token(&mut self) {
        let name = self.pick(TOKENS);
        self.open(name, true);
        self.text();
        self.close(name);
    }

    /// A container with about as many children as it takes, one fewer,
    /// or one more.
    fn container(&mut self, depth: usize) {
        let (name, arity) = self.pick(CONTAINERS);
        let children = match self.below(8) {
            0 => arity + 1,
            1 => arity.saturating_sub(1),
            _ => arity,
        };
        self.open(name, true);
        for _ in 0..children {
            self.node(depth + 1);
        }
        self.close(name);
    }

    fn row(&mut self, depth: usize) {
        self.open("mrow", true);
        for _ in 0..1 + self.below(6) {
            self.node(depth + 1);
        }
        self.close("mrow");
    }

    fn foreign(&mut self, depth: usize) {
        let name = self.pick(FOREIGN);
        self.open(name, true);
        for _ in 0..self.below(4) {
            self.node(depth + 1);
        }
        self.close(name);
    }

    /// Content markup: an `apply` of an operator, a `csymbol` or another
    /// expression to arguments and qualifiers, a token, or a constructor;
    /// sometimes with too few or too many arguments, and sometimes a
    /// long product or deep nesting of applications.
    fn content(&mut self, depth: usize) {
        if depth > MAX_DEPTH || self.full() {
            return self.content_token();
        }
        match self.below(12) {
            0..=2 => self.content_token(),
            3 => {
                let (name, arity) = self.pick(CONTENT_CONTAINERS);
                self.open(name, true);
                for _ in 0..arity + self.below(2) {
                    self.content(depth + 1);
                }
                self.close(name);
            }
            4 => {
                let name = self.pick(QUALIFIERS);
                self.open(name, true);
                self.content(depth + 1);
                self.close(name);
            }
            5 => {
                // A long product, or applications nested past the
                // depth limit.
                let n = self.count(50, 2_000);
                if self.once_in(2) {
                    self.out.push_str("<apply><times/>");
                    self.push_repeated("<ci>k</ci>", n);
                    self.out.push_str("</apply>");
                } else {
                    self.push_repeated("<apply><minus/><ci>x</ci>", n);
                    if !self.once_in(4) {
                        self.push_repeated("</apply>", n);
                    }
                }
            }
            6 => self.node(depth + 1),
            _ => {
                self.open("apply", true);
                match self.below(6) {
                    0 => {
                        let symbol = self.pick(CONTENT_SYMBOLS);
                        self.open("csymbol", true);
                        self.out.push_str(symbol);
                        self.close("csymbol");
                    }
                    1 => self.content(depth + 1),
                    _ => {
                        let operator = self.pick(CONTENT_OPERATORS);
                        self.out.push('<');
                        self.out.push_str(operator);
                        self.out.push_str("/>");
                    }
                }
                for _ in 0..self.below(5) {
                    if self.once_in(4) {
                        let name = self.pick(QUALIFIERS);
                        self.open(name, true);
                        self.content(depth + 1);
                        self.close(name);
                    } else {
                        self.content(depth + 1);
                    }
                }
                self.close("apply");
            }
        }
    }

    /// A `ci`, `cn`, `csymbol`, `sep` or `share`, with text, numbers with
    /// separators, or presentation markup inside.
    fn content_token(&mut self) {
        let name = self.pick(&["ci", "cn", "cn", "csymbol", "cs"]);
        self.open(name, true);
        match self.below(6) {
            0 => self.token(),
            1 => {
                self.text();
                self.out.push_str("<sep/>");
                self.text();
            }
            _ => self.text(),
        }
        self.close(name);
        if self.once_in(20) {
            let stray = self.pick(&["<sep/>", "<share href=\"#a\"/>", "<pi/>"]);
            self.out.push_str(stray);
        }
    }

    /// A table of a few rows, or of many; ragged, with labels, and
    /// sometimes with cells outside rows.
    fn table(&mut self, depth: usize) {
        self.open("mtable", true);
        let rows = if self.once_in(6) {
            self.count(4, 150)
        } else {
            1 + self.below(4)
        };
        let columns = if self.once_in(6) {
            self.count(4, 150)
        } else {
            1 + self.below(4)
        };
        for _ in 0..rows {
            let row = match self.below(12) {
                0 => "mlabeledtr",
                1 => "mrow",
                _ => "mtr",
            };
            self.open(row, true);
            let cells = match self.below(5) {
                0 => columns.saturating_sub(1),
                1 => columns + 1,
                _ => columns,
            };
            for _ in 0..cells {
                if self.full() {
                    break;
                }
                let cell = if self.once_in(30) { "mi" } else { "mtd" };
                self.open(cell, true);
                if depth < MAX_DEPTH && self.once_in(8) {
                    self.node(depth + 1);
                } else {
                    self.token();
                }
                self.close(cell);
            }
            self.close(row);
        }
        self.close("mtable");
    }

    /// A `semantics` element with a formula and annotations of several
    /// encodings; the formula may be content markup, with the
    /// presentation in an `annotation-xml`.
    fn semantics(&mut self, depth: usize) {
        self.open("semantics", true);
        if self.once_in(4) {
            self.out
                .push_str("<apply><plus/><ci>x</ci><cn>1</cn></apply>");
        } else if !self.once_in(20) {
            self.node(depth + 1);
        }
        for _ in 0..self.below(4) {
            let annotation = if self.once_in(3) {
                "annotation-xml"
            } else {
                "annotation"
            };
            let encoding = self.pick(ENCODINGS);
            self.out.push('<');
            self.out.push_str(self.prefix);
            self.out.push_str(annotation);
            self.out.push_str(" encoding=\"");
            self.out.push_str(encoding);
            self.out.push_str("\">");
            if annotation == "annotation" {
                let tex = self.pick(TEX);
                self.out.push_str(tex);
                if self.once_in(10) {
                    self.out.push_str(tex);
                }
            } else {
                self.node(depth + 1);
                if self.once_in(4) {
                    self.node(depth + 1);
                }
            }
            self.close(annotation);
        }
        self.close("semantics");
    }

    fn multiscripts(&mut self, depth: usize) {
        self.open("mmultiscripts", true);
        self.node(depth + 1);
        for _ in 0..self.below(4) {
            if self.once_in(3) {
                self.out.push_str("<none/>");
            } else {
                self.node(depth + 1);
            }
        }
        if !self.once_in(4) {
            self.out.push_str("<mprescripts/>");
            for _ in 0..self.below(5) {
                if self.once_in(3) {
                    self.out.push_str("<none/>");
                } else {
                    self.node(depth + 1);
                }
            }
        }
        self.close("mmultiscripts");
    }

    /// Elements nested up to the depth limit of 256 and well beyond it.
    fn deep(&mut self) {
        let wrapper = self.pick(&["mrow", "mstyle", "mpadded", "msqrt", "mfenced", "menclose"]);
        let depth = match self.below(3) {
            0 => 250 + self.below(12),
            1 => self.count(300, 20_000),
            _ => self.pick(&[256, 257, 1_000, 5_000]),
        };
        let closed = !self.once_in(4);
        for _ in 0..depth {
            self.out.push('<');
            self.out.push_str(self.prefix);
            self.out.push_str(wrapper);
            self.out.push('>');
            if self.once_in(50) {
                self.token();
            }
        }
        self.token();
        if closed {
            for _ in 0..depth {
                self.out.push_str("</");
                self.out.push_str(self.prefix);
                self.out.push_str(wrapper);
                self.out.push('>');
            }
        }
    }

    /// A row of very many items.
    fn wide_row(&mut self) {
        let items = self.count(100, 8_000);
        self.open("mrow", true);
        for _ in 0..items {
            self.out.push_str("<mi>x</mi>");
            if self.once_in(4) {
                self.out.push_str("<mo>+</mo>");
            }
        }
        self.close("mrow");
    }

    /// A token with a long run of one character or of one entity.
    fn long_text(&mut self) {
        let name = self.pick(TOKENS);
        let unit = if self.once_in(3) {
            self.pick(ENTITIES)
        } else {
            self.pick(CHARS)
        };
        let n = self.count(100, 70_000);
        self.open(name, true);
        self.push_repeated(unit, n);
        self.close(name);
    }

    /// A token with a base character and a long run of combining marks.
    fn marks(&mut self) {
        let name = self.pick(TOKENS);
        let base = self.pick(CHARS);
        let mark = self.pick(MARKS);
        let n = self.count(100, 70_000);
        self.open(name, true);
        self.out.push_str(base);
        self.push_repeated(mark, n);
        if self.once_in(4) {
            self.out.push_str(base);
        }
        self.close(name);
    }

    /// A few pieces of text.
    fn text(&mut self) {
        for _ in 0..self.below(5) {
            let piece = match self.below(10) {
                0 => self.pick(ENTITIES).to_owned(),
                1 => self
                    .bytes
                    .arbitrary::<char>()
                    .map_or_else(|_| String::new(), String::from),
                2 => {
                    let unit = self.pick(CHARS);
                    let n = self.count(20, 3_000);
                    unit.repeat(n)
                }
                _ => self.pick(CHARS).to_owned(),
            };
            self.out.push_str(&piece);
        }
    }
}
