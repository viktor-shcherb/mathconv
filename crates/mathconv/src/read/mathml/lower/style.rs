//! Style, space and the remaining presentation elements: `mstyle`,
//! `mpadded`, `mphantom`, `merror`, `maction`, `menclose`, `ms`, `mspace`
//! and `mglyph`.

use super::{At, Inherited, Lowering, RowItems, is_dropped};
use crate::read::mathml::names::{Attr, Name};
use crate::tables::is_left_out;
use crate::tree::{Dimensions, Kind, MAX_SPACE, Notations, Slot, Style, TextRef, Variant};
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
            Name::Mpadded => self.row_node(at.id, at.depth, at.slot),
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
    /// with `mathcolor` or `color`, is a `Style` node around the row.
    fn mstyle(&mut self, at: At) {
        let texts = self.texts();
        let variant = self
            .document
            .attribute(at.element, Attr::MathVariant, texts)
            .and_then(|name| Variant::from_name(name.trim()));
        let colour = [Attr::MathColor, Attr::Color]
            .into_iter()
            .find_map(|attribute| self.document.attribute_ref(at.element, attribute))
            .filter(|&colour| is_colour(self.texts().get(colour)))
            .unwrap_or(TextRef::EMPTY);
        let outer = self.inherited;
        self.inherited = Inherited {
            variant: variant.or(outer.variant),
        };
        if colour == TextRef::EMPTY {
            self.row_node(at.id, at.depth, at.slot);
        } else {
            let style = self.tree.open(Kind::Style(Style {
                math_style: None,
                colour,
            }));
            self.row_node(at.id, at.depth, Slot::Fixed);
            self.tree.close(style);
        }
        self.inherited = outer;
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
