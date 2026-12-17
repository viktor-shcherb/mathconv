//! Style, space and the remaining presentation elements: `mstyle`,
//! `mpadded`, `mphantom`, `merror`, `maction`, `menclose`, `ms`, `mspace`
//! and `mglyph`.

use super::{At, Inherited, Lowering, MAX_DEPTH, RowItems, is_dropped};
use crate::read::mathml::annotation::{self, Formula};
use crate::read::mathml::names::{Attr, Name};
use crate::read::mathml::parse::{Document, Element, ItemData, trimmed};
use crate::tables;
use crate::tables::is_left_out;
use crate::tree::{
    Dimensions, Form, Kind, MAX_SPACE, MathStyle, Notations, OperatorProperties, Slot, Style,
    TextRef, Texts, Variant,
};
use crate::{FallbackCode, Recorded};

/// Whether a colour attribute names a colour that LaTeX takes: a name of
/// letters or `#` and three or six hexadecimal digits.
fn is_colour(value: &str) -> bool {
    match value.strip_prefix('#') {
        Some(digits) => {
            matches!(digits.len(), 3 | 6) && digits.bytes().all(|b| b.is_ascii_hexdigit())
        }
        None => !value.is_empty() && value.bytes().all(|b| b.is_ascii_alphabetic()),
    }
}

/// The width of a forced line break, in eighteenths of an em: a quad.
const LINE_BREAK_SPACE: i32 = 18;

impl Lowering<'_> {
    /// Lowers `mstyle`, `mpadded` and `merror` as rows, an `mglyph` as
    /// its `alt` text, and the other elements by their own rules.
    pub(super) fn style(&mut self, at: At) {
        match at.element.name {
            Name::Mstyle => self.mstyle(at),
            Name::Mpadded => self.padded(at),
            Name::Merror => {
                self.fallbacks.push(Recorded {
                    code: FallbackCode::ErrorElement,
                    detail: at.element.local_name,
                });
                self.row_node(at.id, at.depth, at.slot);
            }
            Name::Mglyph => self.glyph(at),
            Name::Mspace => self.space(at),
            Name::Mphantom => {
                let phantom = self.tree.open(Kind::Phantom {
                    shown: false,
                    kept: Dimensions {
                        width: true,
                        height: true,
                        depth: true,
                    },
                });
                self.row_node(at.id, at.depth, Slot::Fixed);
                self.tree.close(phantom);
            }
            Name::Menclose => self.enclosure(at),
            Name::Maction => match self.selected_child(at.id) {
                Some(child) => self.element(child, at.depth + 1, at.position, at.slot),
                None => self.empty_row(at.slot),
            },
            _ => self.unknown(at, FallbackCode::UnknownElement),
        }
    }

    /// An `mstyle` is a row whose `mathvariant` applies to the tokens
    /// inside it that have none of their own. One that sets a colour,
    /// with `mathcolor` or `color`, or a math style, with `displaystyle`
    /// and a `scriptlevel` of 0 to 2, is a `Style` node around the row.
    fn mstyle(&mut self, at: At) {
        let (display, level) = self.style_attributes(at.element);
        // A display style that the whole formula takes is set there. A
        // lone operator takes its size from where it stands.
        let lone_operator = {
            let document = self.document;
            let mut elements = document
                .children(at.id)
                .filter_map(|child| document.element(child));
            matches!(
                (elements.next(), elements.next()),
                (Some(element), None) if element.name == Name::Mo
            )
        };
        let math_style = match (display, level) {
            _ if lone_operator => None,
            (Some(true), None | Some(0))
                if self.whole_display.contains(&at.id)
                    || self.display_neutral(at.id, at.depth, false) =>
            {
                None
            }
            (display, level) => math_style(display, level),
        };
        let variant = self
            .document
            .attribute(at.element, Attr::MathVariant, self.texts())
            .and_then(|name| Variant::from_name(trimmed(name)));
        let colour = [Attr::MathColor, Attr::Color]
            .into_iter()
            .find_map(|attribute| self.document.attribute_ref(at.element, attribute))
            .filter(|&colour| is_colour(self.texts().get(colour)))
            .unwrap_or(TextRef::EMPTY);
        let outer = self.inherited;
        self.inherited = Inherited {
            variant: variant.or(outer.variant),
            whole_display: outer.whole_display || self.whole_display.contains(&at.id),
        };
        if colour == TextRef::EMPTY && math_style.is_none() {
            self.row_node(at.id, at.depth, at.slot);
        } else {
            let style = self.tree.open(Kind::Style(Style { math_style, colour }));
            self.row_node(at.id, at.depth, Slot::Fixed);
            self.tree.close(style);
        }
        self.inherited = outer;
    }

    /// Lowers a fraction, script, limits or root that sets its own math
    /// style with `displaystyle` and `scriptlevel` as a `Style` node
    /// around it. Returns whether the element sets one.
    pub(super) fn styled_element(&mut self, at: At) -> bool {
        let (display, level) = self.style_attributes(at.element);
        let Some(math_style) = math_style(display, level) else {
            return false;
        };
        let style = self.tree.open(Kind::Style(Style {
            math_style: Some(math_style),
            colour: TextRef::EMPTY,
        }));
        let at = At {
            slot: Slot::Fixed,
            ..at
        };
        match at.element.name {
            Name::Mfrac => self.fraction(at),
            Name::Msqrt | Name::Mroot => self.root(at),
            Name::Munder | Name::Mover | Name::Munderover => self.under_over(at),
            _ => self.script(at),
        }
        self.tree.close(style);
        true
    }

    /// The `displaystyle` and the `scriptlevel` of 0 to 2 of an element.
    fn style_attributes(&self, element: Element) -> (Option<bool>, Option<u8>) {
        let texts = self.texts();
        let display = self
            .document
            .attribute(element, Attr::DisplayStyle, texts)
            .map(|value| value.trim().eq_ignore_ascii_case("true"));
        let level = self
            .document
            .attribute(element, Attr::ScriptLevel, texts)
            .and_then(|value| match value.trim() {
                "0" => Some(0),
                "1" => Some(1),
                "2" => Some(2),
                _ => None,
            });
        (display, level)
    }

    /// Records in `whole_display` the `mstyle` elements with display
    /// style that set an inline formula in display style as a whole:
    /// every part of the formula that display style sets otherwise than
    /// text style stands in one of them, among rows only, and one of them
    /// holds such a part. Producers write them for a formula that their
    /// source sets on a line of its own, and the formula is read without
    /// them. A display formula, `block`, has none.
    pub(super) fn find_whole_display(&mut self, root: u32, block: bool) {
        self.whole_display.clear();
        if block {
            return;
        }
        let styled = self
            .document
            .descendants(root)
            .any(|item| matches!(item, ItemData::Element(element) if element.name == Name::Mstyle));
        if !styled {
            return;
        }
        if !self.display_neutral(root, 0, true) {
            self.whole_display.clear();
            return;
        }
        for index in 0..self.whole_display.len() {
            let Some(&style) = self.whole_display.get(index) else {
                break;
            };
            if !self.display_neutral(style, 0, false) {
                return;
            }
        }
        self.whole_display.clear();
    }

    /// Whether the children of `parent` look the same in display style
    /// as in text style. With `record`, those in `mstyle` elements with
    /// display style count as alike, and the elements are recorded in
    /// `whole_display`; without, any `mstyle` that sets a math style counts as
    /// different.
    fn display_neutral(&mut self, parent: u32, depth: u32, record: bool) -> bool {
        let document = self.document;
        document
            .children(parent)
            .all(|child| self.display_neutral_item(child, depth + 1, record))
    }

    fn display_neutral_item(&mut self, id: u32, depth: u32, record: bool) -> bool {
        let Some(element) = self.document.element(id) else {
            return true;
        };
        if depth > MAX_DEPTH {
            return false;
        }
        let texts = self.texts();
        let first = |document: &crate::read::mathml::parse::Document| {
            document
                .children(id)
                .find(|&child| document.element(child).is_some())
        };
        match element.name {
            Name::Mstyle => {
                let display = self
                    .document
                    .attribute(element, Attr::DisplayStyle, texts)
                    .map(|value| value.trim().eq_ignore_ascii_case("true"));
                let level = self.document.attribute(element, Attr::ScriptLevel, texts);
                match display {
                    Some(true) if record && level.is_none_or(|level| level.trim() == "0") => {
                        self.whole_display.push(id);
                        true
                    }
                    Some(_) => false,
                    None => self.display_neutral(id, depth, record),
                }
            }
            Name::Math
            | Name::Mrow
            | Name::Msqrt
            | Name::Menclose
            | Name::Mpadded
            | Name::Mphantom
            | Name::Mfenced => self.display_neutral(id, depth, record),
            Name::Semantics => match annotation::formula(self.document, id, texts) {
                Formula::Element(child) => self.display_neutral_item(child, depth + 1, record),
                Formula::ChildrenOf(annotation) => self.display_neutral(annotation, depth, record),
                Formula::Nothing => true,
            },
            Name::Mroot | Name::Msub | Name::Msup | Name::Msubsup | Name::Mmultiscripts => {
                first(self.document)
                    .is_none_or(|base| self.display_neutral_item(base, depth + 1, record))
            }
            Name::Munder | Name::Mover | Name::Munderover => {
                first(self.document).is_none_or(|base| !self.takes_moving_limits(base))
            }
            Name::Mo => !self.takes_moving_limits(id),
            Name::Mfrac | Name::Mtable | Name::Maction => false,
            _ => true,
        }
    }

    /// Whether element `id` is something that display style sets larger
    /// or with its limits below and above: a large operator, or a name
    /// that takes limits, as `lim` does in LaTeX.
    fn takes_moving_limits(&mut self, id: u32) -> bool {
        let Some(element) = self.document.element(id) else {
            return false;
        };
        if !matches!(element.name, Name::Mo | Name::Mi) {
            return false;
        }
        let text = self.joined_text(id);
        let text = self.texts().get(text).trim_matches(super::is_whitespace);
        tables::takes_limits(text)
            || (element.name == Name::Mo
                && tables::operator(text, Form::Prefix).is_some_and(|entry| {
                    entry
                        .properties
                        .contains(OperatorProperties::LARGE_OPERATOR)
                        || entry
                            .properties
                            .contains(OperatorProperties::MOVABLE_LIMITS)
                }))
    }

    /// An `mpadded` that takes away the width, the height or the depth of
    /// its content, with a length of zero, is a `Phantom` that keeps the
    /// others: of content that is shown, or of the content of an
    /// `mphantom` that is its only child. Any other is a row.
    fn padded(&mut self, at: At) {
        let texts = self.texts();
        let zero = |attribute| {
            self.document
                .attribute(at.element, attribute, texts)
                .is_some_and(|value| value.trim().starts_with('0') && length_width(value) == 0)
        };
        let kept = Dimensions {
            width: !zero(Attr::Width),
            height: !zero(Attr::Height),
            depth: !zero(Attr::Depth),
        };
        if kept.width && kept.height && kept.depth {
            self.row_node(at.id, at.depth, at.slot);
            return;
        }
        let mut elements = self
            .document
            .children(at.id)
            .filter_map(|child| Some((child, self.document.element(child)?)));
        let hidden = match (elements.next(), elements.next()) {
            (Some((child, element)), None) if element.name == Name::Mphantom => Some(child),
            _ => None,
        };
        let phantom = self.tree.open(Kind::Phantom {
            shown: hidden.is_none(),
            kept,
        });
        self.row_node(hidden.unwrap_or(at.id), at.depth + 1, Slot::Fixed);
        self.tree.close(phantom);
    }

    /// An `mglyph` becomes an `Unknown` node holding its `alt` text.
    fn glyph(&mut self, at: At) {
        let unknown = self.open_unknown(FallbackCode::Glyph, at.element);
        let alt = self
            .document
            .attribute_ref(at.element, Attr::Alt)
            .unwrap_or(TextRef::EMPTY);
        let mut items = RowItems::default();
        self.char_tokens(alt, &mut items);
        self.settle_forms(&items);
        self.close_unknown(unknown);
    }

    /// An `mspace` becomes a `Space` of its `width`. A forced line break
    /// separates what it divides, so it is at least a quad wide.
    fn space(&mut self, at: At) {
        let texts = self.texts();
        let mut width = self
            .document
            .attribute(at.element, Attr::Width, texts)
            .map_or(0, length_width);
        let forced = self
            .document
            .attribute(at.element, Attr::LineBreak, texts)
            .is_some_and(|value| matches!(value.trim(), "newline" | "indentingnewline"));
        if forced {
            width = width.max(LINE_BREAK_SPACE);
        }
        self.tree.leaf(Kind::Space { width });
    }

    /// An `menclose` becomes an `Enclosure` of its `notation` list, which
    /// is `longdiv` when the attribute is missing.
    fn enclosure(&mut self, at: At) {
        let names = if let Some(names) = self.document.attribute_ref(at.element, Attr::Notation) {
            names
        } else {
            let start = self.scratch.len();
            self.scratch.push_str("longdiv");
            TextRef::scratch(start, self.scratch.len())
        };
        let notations = self
            .texts()
            .get(names)
            .split_ascii_whitespace()
            .filter_map(Notations::from_name)
            .fold(Notations::EMPTY, Notations::union);
        let enclosure = self.tree.open(Kind::Enclosure { notations, names });
        self.row_node(at.id, at.depth, Slot::Fixed);
        self.tree.close(enclosure);
    }

    /// The child of an `maction` that is shown: the child that `selection`
    /// counts from one when the action is a toggle, else the first.
    pub(super) fn selected_child(&self, id: u32) -> Option<u32> {
        let element = self.document.element(id)?;
        let texts = self.texts();
        let toggles = self
            .document
            .attribute(element, Attr::ActionType, texts)
            .is_none_or(|kind| kind.trim() == "toggle");
        let selection = self
            .document
            .attribute(element, Attr::Selection, texts)
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|_| toggles)
            .unwrap_or(1);
        let mut shown = self.document.children(id).filter(|&child| {
            self.document
                .element(child)
                .is_some_and(|element| !is_dropped(element.name))
        });
        let first = shown.next()?;
        if selection <= 1 {
            Some(first)
        } else {
            shown.nth(selection - 2).or(Some(first))
        }
    }

    /// Wraps the text of an `ms` in its quotes: `lquote` before and
    /// `rquote` after, `"` where missing.
    pub(super) fn quoted(&mut self, at: At, text: TextRef) -> TextRef {
        let start = self.scratch.len();
        self.push_quote(at, Attr::LQuote);
        crate::tree::append_text(self.scratch, self.input, text);
        self.push_quote(at, Attr::RQuote);
        TextRef::scratch(start, self.scratch.len())
    }

    fn push_quote(&mut self, at: At, attribute: Attr) {
        let Some(quote) = self.document.attribute_ref(at.element, attribute) else {
            self.scratch.push('"');
            return;
        };
        let mut position = quote.start();
        while let Some(character) = self.char_at(quote, position) {
            position += character.len_utf8();
            if is_left_out(character) {
                self.ledger.left_out("dropped-characters", character);
            } else {
                self.scratch.push(character);
            }
        }
    }
}

/// Space widths named by MathML, in eighteenths of an em.
const NAMED_WIDTHS: [(&str, i32); 7] = [
    ("veryverythinmathspace", 1),
    ("verythinmathspace", 2),
    ("thinmathspace", 3),
    ("mediummathspace", 4),
    ("thickmathspace", 5),
    ("verythickmathspace", 6),
    ("veryverythickmathspace", 7),
];

/// Length units as a fraction of eighteenths of an em: a 16-pixel em of
/// 12 points, an ex of half an em, 96 pixels to the inch.
const UNITS: [(&str, i128, i128); 9] = [
    ("em", 18, 1),
    ("ex", 9, 1),
    ("px", 9, 8),
    ("pt", 3, 2),
    ("pc", 18, 1),
    ("in", 108, 1),
    ("cm", 5400, 127),
    ("mm", 540, 127),
    ("q", 135, 127),
];

/// The width in eighteenths of an em that a MathML length names, rounded
/// to the nearest eighteenth with halves toward zero and at most
/// [`MAX_SPACE`] either way. A named width such as `thinmathspace`, with
/// or without `negative` before it, names its width. A number without a
/// unit is in em; a length that is not understood is 0.
pub(super) fn length_width(value: &str) -> i32 {
    let value = value.trim();
    let (negative_name, name) = match value.strip_prefix("negative") {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    if let Some((_, width)) = NAMED_WIDTHS.iter().find(|(known, _)| *known == name) {
        return if negative_name { -width } else { *width };
    }
    let (negative, unsigned) = match value.as_bytes().first() {
        Some(b'-') => (true, value.get(1..).unwrap_or("")),
        Some(b'+') => (false, value.get(1..).unwrap_or("")),
        _ => (false, value),
    };
    let number_len = unsigned
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(unsigned.len());
    let (number, unit) = unsigned.split_at(number_len);
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    if whole.is_empty() && fraction.is_empty() || fraction.contains('.') {
        return 0;
    }
    let (numerator, denominator) = if unit.is_empty() {
        (18, 1)
    } else {
        match UNITS
            .iter()
            .find(|(known, _, _)| known.eq_ignore_ascii_case(unit))
        {
            Some((_, numerator, denominator)) => (*numerator, *denominator),
            None => return 0,
        }
    };
    // The digits as one integer and the power of ten that divides it,
    // limited so that nothing overflows.
    let mut scaled: i128 = 0;
    let mut scale: i128 = 1;
    for digit in whole.chars().chain(fraction.chars().take(9)) {
        scaled = (scaled * 10 + i128::from(digit.to_digit(10).unwrap_or(0))).min(1 << 60);
    }
    for _ in fraction.chars().take(9) {
        scale *= 10;
    }
    let total = scaled * numerator;
    let divisor = scale * denominator;
    let mut width = total / divisor;
    if (total % divisor) * 2 > divisor {
        width += 1;
    }
    let width = i32::try_from(width.min(i128::from(MAX_SPACE))).unwrap_or(MAX_SPACE);
    if negative { -width } else { width }
}

/// What the `math` element says of the whole formula.
#[derive(Clone, Copy, Debug, Default)]
pub struct RootStyle {
    /// Whether it sets a display formula.
    pub block: bool,
    /// The math style that its `displaystyle` and `scriptlevel` set for
    /// the whole formula, when it is not the one the formula has anyway.
    pub math_style: Option<MathStyle>,
}

/// What the `math` element `root` says of the whole formula, read in one
/// pass over its attributes.
pub fn root_style(document: &Document, root: Element, texts: Texts<'_>) -> RootStyle {
    let (mut display, mut mode, mut display_style, mut level) = (None, None, None, None);
    for attribute in document.attributes(root) {
        let value = Some(attribute.value);
        match attribute.name {
            Attr::Display => display = display.or(value),
            Attr::Mode => mode = mode.or(value),
            Attr::DisplayStyle => display_style = display_style.or(value),
            Attr::ScriptLevel => level = level.or(value),
            _ => {}
        }
    }
    let value = |value: Option<TextRef>| value.map(|value| trimmed(texts.get(value)));
    let is = |value: Option<&str>, name: &str| {
        value.is_some_and(|value| value.eq_ignore_ascii_case(name))
    };
    let block = is(value(display), "block") || is(value(mode), "display");
    // A root that sets neither attribute keeps the style it has anyway.
    if display_style.is_none() && level.is_none() {
        return RootStyle {
            block,
            math_style: None,
        };
    }
    let level = value(level).and_then(|value| match value {
        "0" => Some(0),
        "1" => Some(1),
        "2" => Some(2),
        _ => None,
    });
    let display = value(display_style).map(|value| value.eq_ignore_ascii_case("true"));
    let own = if block {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    RootStyle {
        block,
        math_style: math_style(display, level).filter(|&style| style != own),
    }
}

/// The math style of a `displaystyle` and a `scriptlevel`.
fn math_style(display: Option<bool>, level: Option<u8>) -> Option<MathStyle> {
    match (display, level) {
        (Some(true), None | Some(0)) => Some(MathStyle::Display),
        (Some(false), None | Some(0)) => Some(MathStyle::Text),
        (Some(false), Some(1)) => Some(MathStyle::Script),
        (Some(false), Some(2)) => Some(MathStyle::ScriptScript),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::length_width;

    #[test]
    fn lengths_are_eighteenths_of_an_em() {
        assert_eq!(length_width("1em"), 18);
        assert_eq!(length_width("0.125em"), 2);
        assert_eq!(length_width("0.25em"), 4);
        assert_eq!(length_width("0.33em"), 6);
        assert_eq!(length_width("-.5em"), -9);
        assert_eq!(length_width("+2"), 36);
        assert_eq!(length_width("12pt"), 18);
        assert_eq!(length_width("16px"), 18);
        assert_eq!(length_width("1ex"), 9);
        assert_eq!(length_width("1in"), 108);
        assert_eq!(length_width("2.54cm"), 108);
        assert_eq!(length_width("thinmathspace"), 3);
        assert_eq!(length_width("negativethickmathspace"), -5);
        assert_eq!(length_width("1e3em"), 0);
        assert_eq!(length_width("1.2.3em"), 0);
        assert_eq!(length_width("em"), 0);
        assert_eq!(length_width("5%"), 0);
        assert_eq!(length_width("99999999999999999999999999em"), 576);
    }
}
