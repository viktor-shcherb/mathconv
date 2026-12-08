//! Tokens and text: `mi`, `mn`, `mo` and `mtext`.

use super::{Walk, escape, push_em};
use crate::tables;
use crate::tree::{
    Class, MAX_DELIMITER_SIZE, NodeId, Operator, OperatorProperties, Position, Stated, TextRef,
    Token, Variant,
};

/// The least and greatest size of a delimiter of each fixed size, from
/// `\big` to `\Bigg`, in em.
const DELIMITER_SIZES: [&str; MAX_DELIMITER_SIZE as usize] =
    ["1.2em", "1.623em", "2.047em", "2.470em"];

/// The operator properties that attributes state, with their names.
const PROPERTY_ATTRIBUTES: [(OperatorProperties, &str); 6] = [
    (OperatorProperties::STRETCHY, "stretchy"),
    (OperatorProperties::LARGE_OPERATOR, "largeop"),
    (OperatorProperties::MOVABLE_LIMITS, "movablelimits"),
    (OperatorProperties::FENCE, "fence"),
    (OperatorProperties::SEPARATOR, "separator"),
    (OperatorProperties::ACCENT, "accent"),
];

impl Walk<'_> {
    /// Writes a token: an identifier or a function name as `mi`, a
    /// number as `mn` and an operator as `mo`, in its letter style.
    pub(super) fn token(&mut self, id: NodeId, token: Token, position: Position) {
        let _ = id;
        let source = self.texts.get(token.text);
        // A token of characters that markup cannot hold is left out whole
        // where a row holds it among others; where an element takes it as
        // a fixed child it stays, empty.
        let unwritable = |c| super::is_noncharacter(c) || tables::is_left_out(c);
        if position.count > 1
            && source.chars().next().is_some_and(unwritable)
            && source.chars().all(unwritable)
            && source.chars().any(super::is_noncharacter)
        {
            self.record_noncharacters(token.text);
            self.account(token.text);
            return;
        }
        // An operator `-` is the minus sign.
        let minus = matches!(token.class, Class::Operator(_)) && source == "-";
        let text = if minus { "\u{2212}" } else { source };
        let (name, default) = match token.class {
            Class::Identifier | Class::FunctionName => {
                let one = text.chars().filter(|&c| c != '\u{2061}').count() == 1;
                (
                    "mi",
                    if one {
                        Variant::Italic
                    } else {
                        Variant::Normal
                    },
                )
            }
            Class::Number => ("mn", Variant::Normal),
            Class::Operator(_) => ("mo", Variant::Normal),
        };
        self.out.push('<');
        self.out.push_str(name);
        let styled = self.letter_style(text, token.variant, default);
        if let Class::Operator(operator) = token.class {
            self.operator_attributes(operator, text, position);
        }
        self.out.push('>');
        if minus {
            self.out.push_str(text);
            self.account(token.text);
        } else if token.class == Class::FunctionName
            && let Some(at) = tables::second_word_at(text)
        {
            // The two words of `lim sup` with the thin space of TeX.
            self.styled_text(token.text.slice(0, at), styled);
            self.out.push('\u{2009}');
            self.styled_text(token.text.slice(at, text.len()), styled);
        } else {
            self.styled_text(token.text, styled);
        }
        self.close(name);
    }

    /// Writes ordinary text as `mtext`.
    pub(super) fn text_element(&mut self, text: TextRef, variant: Variant) {
        self.out.push_str("<mtext");
        self.text_style(variant, std::iter::once(text));
        self.out.push('>');
        self.styled_text(text, None);
        self.out.push_str("</mtext>");
    }

    /// Writes the attribute that sets the letter style of a token that
    /// is not in its element's default style, and returns the style its
    /// characters are written in: `mathvariant="normal"` for an
    /// identifier of one character, the styled letters of Unicode where
    /// every character that reaches the output has one, and the
    /// `mathvariant` of MathML 3 otherwise.
    pub(super) fn letter_style(
        &mut self,
        text: &str,
        variant: Variant,
        default: Variant,
    ) -> Option<Variant> {
        if variant == default {
            return None;
        }
        if variant == Variant::Normal {
            self.attribute("mathvariant", "normal");
            return None;
        }
        let styled = match variant {
            Variant::Roundhand => Variant::Script,
            other => other,
        };
        let letters = text.chars().filter(|&c| !tables::is_left_out(c)).all(|c| {
            tables::styled_letter(c, styled).is_some()
                && (variant != Variant::Roundhand || c.is_ascii_uppercase())
        });
        if letters {
            return Some(variant);
        }
        if let Some(variant_name) = variant.name() {
            self.attribute("mathvariant", variant_name);
        }
        None
    }

    /// Writes the letter style of the text of `texts`. The normal style,
    /// the default of `mtext`, is stated where the text is a punctuation
    /// mark, a Greek letter or a named symbol alone, which an `mtext`
    /// without a style reads back as math.
    pub(super) fn text_style(&mut self, variant: Variant, texts: impl Iterator<Item = TextRef>) {
        if variant == Variant::Normal {
            let all = self.texts;
            let mut characters = texts
                .flat_map(|text| all.get(text).chars())
                .filter(|character| !character.is_whitespace());
            if characters.next().is_some_and(tables::is_math_as_text) && characters.next().is_none()
            {
                self.attribute("mathvariant", "normal");
            }
        } else if let Some(variant_name) = variant.name() {
            self.attribute("mathvariant", variant_name);
        }
    }

    /// Writes the characters of a token or text, as the styled letters
    /// of `styled` when given, and marks each as written.
    pub(super) fn styled_text(&mut self, text: TextRef, styled: Option<Variant>) {
        let characters = self.texts.get(text);
        match styled {
            None => {
                if escape(self.out, characters, false) {
                    self.record_noncharacters(text);
                }
            }
            Some(variant) => {
                let plain = match variant {
                    Variant::Roundhand => Variant::Script,
                    other => other,
                };
                for character in characters.chars().filter(|&c| !tables::is_left_out(c)) {
                    self.out
                        .push(tables::styled_letter(character, plain).unwrap_or(character));
                    if variant == Variant::Roundhand {
                        self.out.push(tables::ROUNDHAND);
                    }
                }
            }
        }
        self.account(text);
    }

    /// Writes the attributes of an operator that differ from what its
    /// text and its position give it: the form, the properties of the
    /// dictionary entry of the form, the spaces around it and a fixed
    /// size. Spaces are written on both sides, with the form.
    fn operator_attributes(&mut self, operator: Operator, text: &str, position: Position) {
        let form = self.tree.form_at(position, text, self.texts);
        let entry = tables::dictionary_operator(text, operator.form);
        // Spaces other than the dictionary's set the operator in a class,
        // which the reader takes from spaces on an operator stated infix.
        let spaced = !operator
            .properties
            .contains(OperatorProperties::DICTIONARY_SPACING)
            && (operator.space_before, operator.space_after)
                != (entry.space_before, entry.space_after);
        if operator.form != form || operator.stated.contains(Stated::FORM) || spaced {
            self.attribute(
                "form",
                match operator.form {
                    crate::tree::Form::Prefix => "prefix",
                    crate::tree::Form::Infix => "infix",
                    crate::tree::Form::Postfix => "postfix",
                },
            );
        }
        for (property, name) in PROPERTY_ATTRIBUTES {
            let has = operator.properties.contains(property);
            let differs = has != entry.properties.contains(property);
            let written = if property == OperatorProperties::STRETCHY {
                // A brace stretches over what it stands below or above,
                // and a delimiter of fixed size to that size. An accent
                // states whether it stretches, which keeps `\hat` narrow
                // over a wide base and `\widehat` wide over a narrow one;
                // the reader takes that it stretches only from an
                // operator alone in its place.
                let stated =
                    operator.stated.contains(Stated::STRETCH) && (!has || position.count == 1);
                !(operator.size > 0 || tables::is_horizontal_brace(text)) && (differs || stated)
            } else {
                differs
            };
            if written {
                self.attribute(name, if has { "true" } else { "false" });
            }
        }
        if spaced {
            for (name, space) in [
                ("lspace", operator.space_before),
                ("rspace", operator.space_after),
            ] {
                self.out.push(' ');
                self.out.push_str(name);
                self.out.push_str("=\"");
                push_em(self.out, i32::from(space));
                self.out.push('"');
            }
        }
        if let Some(size) = usize::from(operator.size)
            .checked_sub(1)
            .and_then(|index| DELIMITER_SIZES.get(index))
        {
            self.attribute("minsize", size);
            self.attribute("maxsize", size);
        }
    }
}
