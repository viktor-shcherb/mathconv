//! The MathML writer: presentation MathML for the browsers that render
//! MathML Core. Each node is one element, an `mrow` groups items only
//! where an element takes one argument, and attributes say only what the
//! operator dictionary and the defaults of MathML do not.

mod table;
mod token;

use super::Emitter;
use crate::ledger::Ledger;
use crate::tables;
use crate::tree::{
    Class, Dimensions, FractionLine, Kind, MathStyle, NodeId, Position, Style, TextRef, Texts,
    Token, Tree, UnderOver, Verbatim, VerbatimForm,
};
use crate::{FallbackCode, MathMlOptions, Recorded};

/// The MathML target format.
pub struct MathMl;

impl Emitter for MathMl {
    type Options = MathMlOptions;
    const TAG_BREAK: Option<&'static str> = None;
    const NO_FORMULA: &'static str = "<math></math>";

    fn write(
        _options: MathMlOptions,
        tree: &Tree,
        texts: Texts<'_>,
        display: bool,
        out: &mut String,
        fallbacks: &mut Vec<Recorded>,
        ledger: &mut Ledger,
    ) {
        let mut w = Walk {
            tree,
            texts,
            out,
            ledger,
            fallbacks,
        };
        w.math(display);
    }
}

/// The walk over the tree and the output it appends to.
struct Walk<'a> {
    tree: &'a Tree,
    texts: Texts<'a>,
    out: &'a mut String,
    ledger: &'a mut Ledger,
    fallbacks: &'a mut Vec<Recorded>,
}

impl Walk<'_> {
    /// Writes the `math` element. A math style that the whole formula
    /// takes is the `displaystyle` and `scriptlevel` of `math` itself,
    /// and left out when it is the formula's own.
    fn math(&mut self, display: bool) {
        self.out.push_str("<math");
        if display {
            self.attribute("display", "block");
        }
        let own = if display {
            MathStyle::Display
        } else {
            MathStyle::Text
        };
        // The content and the style of the formula, through styles that
        // set the whole of it, of which the innermost counts.
        let mut content = self.tree.root();
        let mut style = own;
        while let Some((inner, math_style)) = content
            .and_then(|id| self.tree.whole_content(id))
            .and_then(|id| match self.tree.kind(id) {
                Kind::Style(Style {
                    math_style: Some(math_style),
                    colour: TextRef::EMPTY,
                }) => Some((id, math_style)),
                _ => None,
            })
        {
            content = Some(inner);
            style = math_style;
        }
        if style != own {
            self.style_attributes(style);
        }
        self.out.push('>');
        if let Some(content) = content {
            match self.tree.kind(content) {
                Kind::Style(_) => self.children_inferred(content),
                _ => self.inferred(content),
            }
        }
        self.out.push_str("</math>");
    }

    /// Writes a node where an element takes any number of children, as
    /// `math`, `msqrt` and `mtd` do: the items of a row each as an
    /// element, anything else as its one element.
    fn inferred(&mut self, id: NodeId) {
        if self.tree.kind(id) == Kind::Row {
            self.items(id);
        } else {
            self.element(id, Position::ALONE);
            if Self::is_function(self.tree, id) {
                self.out.push_str("<mo>\u{2061}</mo>");
            }
        }
    }

    /// Writes a node where an element takes one argument: a row whose
    /// items make other than one element in an `mrow`, the one element
    /// of the others, or the node. Function application follows a
    /// function name here as in a row, so that the name reads back as one.
    fn argument(&mut self, id: NodeId) {
        if !matches!(self.tree.kind(id), Kind::Row) {
            if Self::is_function(self.tree, id) {
                self.out.push_str("<mrow>");
                self.element(id, Position::ALONE);
                self.out.push_str("<mo>\u{2061}</mo></mrow>");
            } else {
                self.base(id);
            }
            return;
        }
        let mut items = items_of(self.tree, self.texts, id);
        match (items.next(), items.next()) {
            (None, _) => self.out.push_str("<mrow/>"),
            (Some(Item::Node(only)), None) => self.argument(only),
            (Some(Item::Text(first, length)), None) => self.text_run(first, length),
            (Some(Item::Primes(first, length)), None) => self.primes(first, length),
            _ => {
                self.out.push_str("<mrow>");
                self.items(id);
                self.out.push_str("</mrow>");
            }
        }
    }

    /// Writes the base of a script or of limits, which function
    /// application follows after the whole element.
    fn base(&mut self, id: NodeId) {
        if matches!(self.tree.kind(id), Kind::Row) {
            self.argument(id);
        } else if Items::is_primes(self.tree, self.texts, id) {
            self.primes(id, 1);
        } else {
            self.element(id, Position::ALONE);
        }
    }

    /// Writes the items of a row, each as one element. A row inside it
    /// is grouped in an `mrow`; consecutive pieces of text of one style
    /// are one `mtext`, and consecutive primes one `mo`. Function
    /// application follows every function name.
    fn items(&mut self, row: NodeId) {
        let count = items_of(self.tree, self.texts, row).count();
        let mut previous = None;
        for (index, item) in items_of(self.tree, self.texts, row).enumerate() {
            let position = Position {
                index,
                count,
                previous,
            };
            match item {
                Item::Node(id) => {
                    self.element(id, position);
                    if !self.tree.is_invisible(id, self.texts) {
                        previous = Some(id);
                    }
                }
                Item::Text(first, length) => {
                    self.text_run(first, length);
                    previous = siblings(self.tree, first, length).last();
                }
                Item::Primes(first, length) => {
                    self.primes(first, length);
                    previous = siblings(self.tree, first, length).last();
                }
                Item::Apply => self.out.push_str("<mo>\u{2061}</mo>"),
            }
        }
    }

    /// Writes consecutive `Text` nodes of one style as one `mtext`.
    fn text_run(&mut self, first: NodeId, length: usize) {
        let Kind::Text { variant, .. } = self.tree.kind(first) else {
            return;
        };
        let tree = self.tree;
        self.out.push_str("<mtext");
        let texts = siblings(tree, first, length).filter_map(|id| match tree.kind(id) {
            Kind::Text { text, .. } => Some(text),
            _ => None,
        });
        self.text_style(variant, texts);
        self.out.push('>');
        for id in siblings(tree, first, length) {
            if let Kind::Text { text, .. } = tree.kind(id) {
                self.styled_text(text, None);
            }
        }
        self.out.push_str("</mtext>");
    }

    /// Writes consecutive primes, however the source spells them, as one
    /// `mo` of prime characters: `′`, `″`, `‴` and `⁗`.
    fn primes(&mut self, first: NodeId, length: usize) {
        let mut total = 0;
        let tree = self.tree;
        for id in siblings(tree, first, length) {
            if let Kind::Token(token) = tree.kind(id) {
                total += self
                    .texts
                    .get(token.text)
                    .chars()
                    .map(super::prime_count)
                    .sum::<usize>();
                self.account(token.text);
            }
        }
        self.out.push_str("<mo>");
        for _ in 0..total / 4 {
            self.out.push('\u{2057}');
        }
        match total % 4 {
            1 => self.out.push('\u{2032}'),
            2 => self.out.push('\u{2033}'),
            3 => self.out.push('\u{2034}'),
            _ => {}
        }
        self.out.push_str("</mo>");
    }

    /// Whether function application follows an item of a row: the item
    /// is a function name, alone or with scripts or limits, and the
    /// next item, if any, is not an invisible operator already.
    fn applies_function(tree: &Tree, texts: Texts<'_>, item: NodeId, next: Option<NodeId>) -> bool {
        Self::is_function(tree, item)
            && next.is_none_or(|next| {
                !matches!(
                    tree.kind(next),
                    Kind::Token(Token { class: Class::Operator(_), text, .. })
                        if tables::is_invisible_operator(texts.get(text))
                )
            })
    }

    /// Whether a node is a function name, or a script or limits on one.
    fn is_function(tree: &Tree, id: NodeId) -> bool {
        match tree.kind(id) {
            Kind::Token(token) => token.class == Class::FunctionName,
            Kind::Script { .. } | Kind::UnderOver(_) => tree
                .children(id)
                .next()
                .is_some_and(|base| Self::is_function(tree, base)),
            _ => false,
        }
    }

    /// Writes a node as one element; `position` is where it stands among
    /// the items of its row, which gives an operator its form.
    fn element(&mut self, id: NodeId, position: Position) {
        match self.tree.kind(id) {
            Kind::Token(token) => self.token(id, token, position),
            Kind::Text { text, variant } => self.text_element(text, variant),
            // A row of one element is that element, as a reader takes it.
            Kind::Row | Kind::Unknown => {
                let mut items = items_of(self.tree, self.texts, id);
                match (items.next(), items.next()) {
                    (None, _) => self.out.push_str("<mrow/>"),
                    (Some(Item::Node(only)), None) => self.element(only, position),
                    (Some(Item::Text(first, length)), None) => self.text_run(first, length),
                    (Some(Item::Primes(first, length)), None) => self.primes(first, length),
                    _ => {
                        self.out.push_str("<mrow>");
                        self.items(id);
                        self.out.push_str("</mrow>");
                    }
                }
            }
            Kind::Fraction { line } => {
                self.out.push_str(match line {
                    FractionLine::Normal => "<mfrac>",
                    FractionLine::None => "<mfrac linethickness=\"0\">",
                });
                self.arguments(id);
                self.out.push_str("</mfrac>");
            }
            Kind::Script {
                right_pairs,
                left_pairs,
            } => self.script(id, right_pairs, left_pairs),
            Kind::UnderOver(under_over) => self.under_over(id, under_over),
            Kind::Root => self.root(id),
            Kind::Fence { .. } => self.fence(id),
            Kind::Table { .. } => self.table(id),
            Kind::Enclosure { notations, names } => {
                // The names as the source wrote them, which keep the
                // notations that have no bit, or else those of the bits.
                self.out.push_str("<menclose notation=\"");
                let written = self.texts.get(names);
                if written.trim().is_empty() {
                    for (index, name) in notations.names().enumerate() {
                        if index > 0 {
                            self.out.push(' ');
                        }
                        self.out.push_str(name);
                    }
                } else {
                    if written.chars().any(is_noncharacter) {
                        self.record_noncharacters(names);
                    }
                    for (index, name) in written.split_ascii_whitespace().enumerate() {
                        if index > 0 {
                            self.out.push(' ');
                        }
                        let _ = escape(self.out, name, true);
                    }
                }
                self.out.push_str("\">");
                self.children_inferred(id);
                self.out.push_str("</menclose>");
            }
            Kind::Space { width } => {
                self.out.push_str("<mspace width=\"");
                push_em(self.out, width);
                self.out.push_str("\"/>");
            }
            Kind::Phantom { shown, kept } => self.phantom(id, shown, kept),
            Kind::Verbatim(verbatim) => self.verbatim(id, verbatim),
            Kind::Style(style) => self.style(id, style),
        }
    }

    /// Writes each child as one argument.
    fn arguments(&mut self, id: NodeId) {
        for child in self.tree.children(id) {
            self.argument(child);
        }
    }

    /// Writes the one child of a node where its element takes any number
    /// of children.
    fn children_inferred(&mut self, id: NodeId) {
        for child in self.tree.children(id) {
            self.inferred(child);
        }
    }

    /// Writes a `Script` node: one subscript and superscript as `msub`,
    /// `msup` or `msubsup`, and any other as `mmultiscripts`. Scripts that
    /// are limits are `munder`, `mover` or `munderover`.
    fn script(&mut self, id: NodeId, right_pairs: u32, left_pairs: u32) {
        let mut children = self.tree.children(id);
        let Some(base) = children.next() else {
            return;
        };
        if right_pairs == 1 && left_pairs == 0 {
            let (Some(sub), Some(sup)) = (children.next(), children.next()) else {
                return;
            };
            let below = (!self.tree.is_empty(sub)).then_some(sub);
            let above = (!self.tree.is_empty(sup)).then_some(sup);
            if self.holds_brace(base) {
                self.limits(base, below, above, None);
                return;
            }
            let name = match (below.is_some(), above.is_some()) {
                (true, false) => "msub",
                (false, true) => "msup",
                _ => "msubsup",
            };
            self.open(name);
            self.base(base);
            if name != "msup" {
                self.argument(sub);
            }
            if name != "msub" {
                self.argument(sup);
            }
            self.close(name);
            return;
        }
        self.open("mmultiscripts");
        self.base(base);
        for (index, script) in children.enumerate() {
            if index == 2 * right_pairs as usize {
                self.out.push_str("<mprescripts/>");
            }
            self.argument(script);
        }
        self.close("mmultiscripts");
    }

    /// Writes an `UnderOver` node as `munder`, `mover` or `munderover`,
    /// with `accent` and `accentunder` where the item they mark is or is
    /// not an accent unlike its operator.
    fn under_over(&mut self, id: NodeId, under_over: UnderOver) {
        let mut children = self.tree.children(id);
        let (Some(base), Some(below), Some(above)) =
            (children.next(), children.next(), children.next())
        else {
            return;
        };
        let has_below = !self.tree.is_empty(below);
        let has_above = !self.tree.is_empty(above) || !has_below;
        self.limits(
            base,
            has_below.then_some(below),
            has_above.then_some(above),
            Some(under_over),
        );
    }

    /// Writes items below and above a base, with the accent attributes
    /// that `flags` asks for.
    fn limits(
        &mut self,
        base: NodeId,
        below: Option<NodeId>,
        above: Option<NodeId>,
        flags: Option<UnderOver>,
    ) {
        let name = match (below, above) {
            (Some(_), None) => "munder",
            (None, Some(_)) => "mover",
            _ => "munderover",
        };
        self.out.push('<');
        self.out.push_str(name);
        if let Some(flags) = flags {
            if let Some(above) = above
                && flags.accent_above != self.is_accent(above)
            {
                self.attribute("accent", bool_name(flags.accent_above));
            }
            if let Some(below) = below
                && flags.accent_below != self.is_accent(below)
            {
                self.attribute("accentunder", bool_name(flags.accent_below));
            }
        }
        self.out.push('>');
        self.base(base);
        for item in [below, above].into_iter().flatten() {
            self.argument(item);
        }
        self.close(name);
    }

    /// Whether a base holds a brace below or above an item, which takes
    /// its scripts as limits.
    fn holds_brace(&self, base: NodeId) -> bool {
        matches!(self.tree.kind(base), Kind::UnderOver(_))
            && self.tree.children(base).skip(1).any(|item| {
                matches!(self.tree.kind(item), Kind::Token(token)
                    if tables::is_horizontal_brace(self.texts.get(token.text)))
            })
    }

    /// Whether the item below or above a base is an operator that the
    /// dictionary makes an accent, through a row of one item.
    fn is_accent(&self, id: NodeId) -> bool {
        let item = match self.tree.kind(id) {
            Kind::Row => self.tree.whole_content(id),
            _ => Some(id),
        };
        item.is_some_and(|item| match self.tree.kind(item) {
            Kind::Token(Token {
                class: Class::Operator(operator),
                ..
            }) => operator
                .properties
                .contains(crate::tree::OperatorProperties::ACCENT),
            _ => false,
        })
    }

    /// Writes a `Root` node: `msqrt` without an index, `mroot` with one.
    fn root(&mut self, id: NodeId) {
        let mut children = self.tree.children(id);
        let (Some(radicand), index) = (children.next(), children.next()) else {
            return;
        };
        match index.filter(|&index| !self.tree.is_empty(index)) {
            None => {
                self.open("msqrt");
                self.inferred(radicand);
                self.close("msqrt");
            }
            Some(index) => {
                self.open("mroot");
                self.argument(radicand);
                self.argument(index);
                self.close("mroot");
            }
        }
    }

    /// Writes a `Fence` node as an `mrow` of its delimiters and its
    /// content, so that the delimiters stretch to the content.
    fn fence(&mut self, id: NodeId) {
        let Some(parts) = self.tree.fence_parts(id) else {
            return;
        };
        self.out.push_str("<mrow>");
        let open = self.delimiter(
            parts.open,
            Position {
                index: 0,
                count: 3,
                previous: None,
            },
        );
        let content = self.tree.is_empty(parts.content);
        if !content {
            self.argument(parts.content);
        }
        self.delimiter(
            parts.close,
            Position {
                index: 2,
                count: 3,
                previous: open.then_some(parts.open),
            },
        );
        self.out.push_str("</mrow>");
    }

    /// Writes the delimiter of a fence, an empty `mo` when the fence has
    /// none on that side. Returns whether it shows anything.
    fn delimiter(&mut self, id: NodeId, position: Position) -> bool {
        let Kind::Token(mut token) = self.tree.kind(id) else {
            self.out.push_str("<mo></mo>");
            return false;
        };
        let text = self.texts.get(token.text);
        if text.is_empty() {
            self.out.push_str("<mo></mo>");
            return false;
        }
        // A delimiter takes the form of its place in the fence, stated
        // when the dictionary does not list the delimiter in that form,
        // as for `]` opening a fence.
        if let Class::Operator(mut operator) = token.class {
            let form = self.tree.form_at(position, text, self.texts);
            if operator.form != form {
                operator = tables::operator_in_form(operator, text, form);
            }
            operator
                .stated
                .set(crate::tree::Stated::FORM, !tables::forms(text).has(form));
            token.class = Class::Operator(operator);
        }
        self.token(id, token, position);
        true
    }

    /// Writes a `Phantom` node: `mphantom` for content that takes up its
    /// space unseen, in an `mpadded` that takes away the dimensions it
    /// does not keep; content that is shown but has dimensions taken
    /// away is in an `mpadded` alone.
    fn phantom(&mut self, id: NodeId, shown: bool, kept: Dimensions) {
        let padded = !(kept.width && kept.height && kept.depth);
        if padded {
            self.out.push_str("<mpadded");
            if !kept.width {
                self.attribute("width", "0");
            }
            if !kept.height {
                self.attribute("height", "0");
            }
            if !kept.depth {
                self.attribute("depth", "0");
            }
            self.out.push('>');
        }
        if !shown {
            self.out.push_str("<mphantom>");
        }
        if !shown || padded {
            self.children_inferred(id);
        } else {
            self.out.push_str("<mrow>");
            self.children_inferred(id);
            self.out.push_str("</mrow>");
        }
        if !shown {
            self.out.push_str("</mphantom>");
        }
        if padded {
            self.out.push_str("</mpadded>");
        }
    }

    /// Writes a `Style` node as an `mstyle` that sets the math style
    /// with `displaystyle` and `scriptlevel`, and the colour with
    /// `mathcolor`.
    fn style(&mut self, id: NodeId, style: Style) {
        // A math style of a fraction, script, limits or root alone is set
        // on its element, which the reader takes back as this style
        // rather than as a wrapper around the formula.
        if let (Some(math_style), TextRef::EMPTY) = (style.math_style, style.colour)
            && let Some(content) = self.tree.children(id).next()
            && matches!(
                self.tree.kind(content),
                Kind::Fraction { .. } | Kind::Script { .. } | Kind::UnderOver(_) | Kind::Root
            )
        {
            let start = self.out.len();
            self.element(content, Position::ALONE);
            let name_end = self
                .out
                .get(start..)
                .and_then(|written| written.find([' ', '>', '/']))
                .map(|end| start + end)
                .filter(|&end| {
                    matches!(
                        self.out.get(start + 1..end),
                        Some(
                            "mfrac"
                                | "msub"
                                | "msup"
                                | "msubsup"
                                | "mmultiscripts"
                                | "munder"
                                | "mover"
                                | "munderover"
                                | "msqrt"
                                | "mroot"
                        )
                    )
                });
            let (display, level) = style_values(math_style);
            let (at, before) = match name_end {
                Some(end) => (end, ""),
                None => (start, "<mstyle"),
            };
            let attributes = [
                before,
                " displaystyle=\"",
                display,
                "\" scriptlevel=\"",
                level,
                if name_end.is_some() { "\"" } else { "\">" },
            ];
            for piece in attributes.into_iter().rev() {
                self.out.insert_str(at, piece);
            }
            if name_end.is_none() {
                self.out.push_str("</mstyle>");
            }
            return;
        }
        // A style that sets nothing, as `\color` without a colour makes,
        // writes only its content.
        let colour = self.texts.get(style.colour).trim();
        if style.math_style.is_none() && colour.is_empty() {
            self.children_inferred(id);
            return;
        }
        self.out.push_str("<mstyle");
        if let Some(math_style) = style.math_style {
            self.style_attributes(math_style);
        }
        if !colour.is_empty() {
            self.attribute("mathcolor", colour);
        }
        self.out.push('>');
        self.children_inferred(id);
        self.out.push_str("</mstyle>");
    }

    /// Writes the `displaystyle` and `scriptlevel` of a math style.
    fn style_attributes(&mut self, math_style: MathStyle) {
        let (display, level) = style_values(math_style);
        self.attribute("displaystyle", display);
        self.attribute("scriptlevel", level);
    }

    /// Writes a command or environment that is kept as its source wrote
    /// it, in an element of class `latex` that the reader takes back as
    /// the command: a command without arguments as its name in an
    /// `mtext`, anything else as an `mrow` of the name as text, each
    /// argument in the brackets that hold it, and the body of an
    /// environment as a table.
    fn verbatim(&mut self, id: NodeId, verbatim: Verbatim) {
        let head = self.texts.get(verbatim.head);
        if verbatim.form == VerbatimForm::Command && self.tree.children(id).next().is_none() {
            self.out.push_str("<mtext class=\"latex\">");
            let _ = escape(self.out, head, false);
            self.out.push_str("</mtext>");
            return;
        }
        self.out.push_str("<mrow class=\"latex\"><mtext>");
        if verbatim.form == VerbatimForm::Environment {
            let _ = escape(self.out, "\\begin{", false);
            let _ = escape(self.out, head, false);
            self.out.push('}');
        } else {
            let _ = escape(self.out, head, false);
        }
        self.out.push_str("</mtext>");
        let mut children = self.tree.children(id).peekable();
        let mut index = 0;
        while let Some(child) = children.next() {
            let body = verbatim.form == VerbatimForm::Environment && children.peek().is_none();
            if body {
                self.argument(child);
                break;
            }
            let square = index < 16 && verbatim.square_brackets & (1 << index) != 0;
            let (open, close) = if square { ("[", "]") } else { ("{", "}") };
            self.out.push_str("<mrow><mo stretchy=\"false\">");
            self.out.push_str(open);
            self.out.push_str("</mo>");
            if !self.tree.is_empty(child) {
                self.argument(child);
            }
            self.out.push_str("<mo stretchy=\"false\">");
            self.out.push_str(close);
            self.out.push_str("</mo></mrow>");
            index += 1;
        }
        if verbatim.form == VerbatimForm::Environment {
            self.out.push_str("<mtext>");
            let _ = escape(self.out, "\\end{", false);
            let _ = escape(self.out, head, false);
            self.out.push_str("}</mtext>");
        }
        self.out.push_str("</mrow>");
    }

    fn open(&mut self, name: &str) {
        self.out.push('<');
        self.out.push_str(name);
        self.out.push('>');
    }

    fn close(&mut self, name: &str) {
        self.out.push_str("</");
        self.out.push_str(name);
        self.out.push('>');
    }

    /// Appends ` name="value"` to an open start tag.
    fn attribute(&mut self, name: &str, value: &str) {
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        let _ = escape(self.out, value, true);
        self.out.push('"');
    }

    /// Writes an attribute whose value is a list of names separated by
    /// spaces.
    fn attribute_list<'v>(&mut self, name: &str, values: impl IntoIterator<Item = &'v str>) {
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        for (index, value) in values.into_iter().enumerate() {
            if index > 0 {
                self.out.push(' ');
            }
            let _ = escape(self.out, value, true);
        }
        self.out.push('"');
    }

    /// Records each character of `text` that markup cannot hold, which
    /// [`escape`] leaves out, as an `unmapped-character` fallback.
    fn record_noncharacters(&mut self, text: TextRef) {
        let characters = self.texts.get(text);
        for (offset, character) in characters.char_indices() {
            if is_noncharacter(character) {
                self.fallbacks.push(Recorded {
                    code: FallbackCode::UnmappedCharacter,
                    detail: text.slice(offset, offset + character.len_utf8()),
                });
            }
        }
    }

    /// Marks each character of a node's text as written.
    fn account(&mut self, text: TextRef) {
        for (offset, _) in self.texts.get(text).char_indices() {
            self.ledger.written(text, offset);
        }
    }
}

/// The values of `displaystyle` and `scriptlevel` for a math style.
fn style_values(math_style: MathStyle) -> (&'static str, &'static str) {
    match math_style {
        MathStyle::Display => ("true", "0"),
        MathStyle::Text => ("false", "0"),
        MathStyle::Script => ("false", "1"),
        MathStyle::ScriptScript => ("false", "2"),
    }
}

/// The elements that the items of a row make.
fn items_of<'a>(tree: &'a Tree, texts: Texts<'a>, row: NodeId) -> Items<'a> {
    Items {
        tree,
        texts,
        children: tree.children(row).peekable(),
        apply_after: None,
    }
}

/// `length` siblings from `first` on.
fn siblings(tree: &Tree, first: NodeId, length: usize) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::successors(Some(first), move |&id| {
        Some(tree.end(id).max(id.saturating_add(1)))
    })
    .take(length)
}

/// What one element among the items of a row writes.
#[derive(Clone, Copy)]
enum Item {
    Node(NodeId),
    /// Consecutive `Text` nodes of one style: the first and how many.
    Text(NodeId, usize),
    /// Consecutive tokens of primes: the first and how many.
    Primes(NodeId, usize),
    /// Function application after a function name.
    Apply,
}

/// The elements that the items of a row make; see [`Walk::items`].
struct Items<'a> {
    tree: &'a Tree,
    texts: Texts<'a>,
    children: std::iter::Peekable<crate::tree::Children<'a>>,
    /// The item that function application may follow next.
    apply_after: Option<NodeId>,
}

impl Items<'_> {
    /// Whether a node is a token of primes only.
    fn is_primes(tree: &Tree, texts: Texts<'_>, id: NodeId) -> bool {
        match tree.kind(id) {
            Kind::Token(Token {
                class: Class::Operator(_),
                text,
                ..
            }) => {
                let text = texts.get(text);
                !text.is_empty() && text.chars().all(|c| super::prime_count(c) > 0)
            }
            _ => false,
        }
    }

    /// Takes the nodes after `first` that `belongs` takes in, and
    /// returns the last node of the run and its length.
    fn run(&mut self, first: NodeId, belongs: impl Fn(&Self, NodeId) -> bool) -> (NodeId, usize) {
        let mut length = 1;
        let mut last = first;
        while let Some(&next) = self.children.peek() {
            if !belongs(self, next) {
                break;
            }
            self.children.next();
            length += 1;
            last = next;
        }
        (last, length)
    }
}

impl Iterator for Items<'_> {
    type Item = Item;

    fn next(&mut self) -> Option<Item> {
        if let Some(item) = self.apply_after.take()
            && Walk::applies_function(self.tree, self.texts, item, self.children.peek().copied())
        {
            return Some(Item::Apply);
        }
        // An empty row shows nothing and reads back as nothing.
        let id = loop {
            let id = self.children.next()?;
            if !self.tree.is_empty(id) {
                break id;
            }
        };
        let (last, item) = match self.tree.kind(id) {
            Kind::Text { variant, .. } => {
                let (last, length) = self.run(id, |items, next| {
                    matches!(items.tree.kind(next), Kind::Text { variant: v, .. } if v == variant)
                });
                (last, Item::Text(id, length))
            }
            _ if Self::is_primes(self.tree, self.texts, id) => {
                let (last, length) = self.run(id, |items, next| {
                    Self::is_primes(items.tree, items.texts, next)
                });
                (last, Item::Primes(id, length))
            }
            _ => (id, Item::Node(id)),
        };
        self.apply_after = Some(last);
        Some(item)
    }
}

fn bool_name(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

/// Appends text with the characters that markup reserves escaped, `"`
/// as well in an attribute value, and without the characters that never
/// reach the output or that XML does not hold.
/// Returns whether a noncharacter was left out.
fn escape(out: &mut String, text: &str, attribute: bool) -> bool {
    let mut start = 0;
    let mut left_out = false;
    for (at, character) in text.char_indices() {
        let replacement = match character {
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            '"' if attribute => "&quot;",
            c if tables::is_left_out(c) => "",
            c if is_noncharacter(c) => {
                left_out = true;
                ""
            }
            _ => continue,
        };
        out.push_str(text.get(start..at).unwrap_or_default());
        out.push_str(replacement);
        start = at + character.len_utf8();
    }
    out.push_str(text.get(start..).unwrap_or_default());
    left_out
}

/// Whether a character is one that XML 1.0 excludes or discourages and
/// that a reader leaves in place: U+FFFE and U+FFFF, and the other
/// noncharacters of Unicode, U+FDD0 to U+FDEF and the last two code
/// points of each plane. The controls that XML excludes never reach the
/// output; see [`tables::is_left_out`].
fn is_noncharacter(character: char) -> bool {
    let code = u32::from(character);
    (0xfdd0..=0xfdef).contains(&code) || code & 0xfffe == 0xfffe
}

/// Appends a length of `width` eighteenths of an em, in em, with at most
/// three decimals: `0.167em` for 3.
fn push_em(out: &mut String, width: i32) {
    use std::fmt::Write as _;
    if width % 18 == 0 {
        let _ = write!(out, "{}em", width / 18);
        return;
    }
    let thousandths = (i64::from(width) * 1000 * 2 + 18 * i64::from(width.signum())) / 36;
    let sign = if thousandths < 0 { "-" } else { "" };
    let magnitude = thousandths.unsigned_abs();
    let _ = write!(out, "{sign}{}.{:03}", magnitude / 1000, magnitude % 1000);
    while out.ends_with('0') {
        out.pop();
    }
    out.push_str("em");
}

#[cfg(test)]
mod tests {
    use super::{escape, push_em};

    #[test]
    fn lengths_are_em_with_three_decimals() {
        let em = |width| {
            let mut out = String::new();
            push_em(&mut out, width);
            out
        };
        assert_eq!(em(18), "1em");
        assert_eq!(em(0), "0em");
        assert_eq!(em(3), "0.167em");
        assert_eq!(em(4), "0.222em");
        assert_eq!(em(5), "0.278em");
        assert_eq!(em(-3), "-0.167em");
        assert_eq!(em(9), "0.5em");
    }

    #[test]
    fn markup_characters_are_escaped() {
        let mut out = String::new();
        let _ = escape(&mut out, "a<b&\"c\u{1}", true);
        assert_eq!(out, "a&lt;b&amp;&quot;c");
    }

    #[test]
    fn characters_outside_xml_are_left_out() {
        let mut out = String::new();
        let _ = escape(
            &mut out,
            "a\u{fffe}\u{ffff}\u{fdd0}\u{1fffe}\u{10ffff}\u{80}\u{b}b\u{fffd}",
            false,
        );
        assert_eq!(out, "ab\u{fffd}");
    }
}
