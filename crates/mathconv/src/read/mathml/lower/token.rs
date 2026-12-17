//! Token elements: `mi`, `mn`, `mo` and `mtext`.

use super::style::length_width;
use super::{At, Lowering, is_whitespace};
use crate::read::mathml::names::{Attr, Name};
use crate::read::mathml::parse::{Element, trimmed};
use crate::tables;
use crate::tables::is_left_out;
use crate::tree::{
    Class, FUNCTION_APPLICATION, Form, Kind, MAX_SPACE, Operator, OperatorProperties, Position,
    Slot, Stated, TextRef, Texts, Token, UnderOver, Variant, append_text,
};

/// The degree sign, which lowers as a script on an empty base.
const DEGREE_SIGN: &str = "\u{b0}";

impl Lowering<'_> {
    /// Lowers `mi`, `mn`, `mo` and `mtext`. An `mo` or `mtext` holding
    /// only space characters becomes a `Space` of their total width.
    pub(super) fn token(&mut self, at: At) {
        let at = At {
            element: self.reinterpreted(at.id, at.element),
            ..at
        };
        let At { id, element, .. } = at;
        let text = self.token_text(id);
        // Most tokens hold nothing that the steps below drop, collapse or
        // split.
        if element.name != Name::Ms && self.texts().get(text).chars().all(is_plain) {
            let variant = self.variant(element);
            self.run(at, text, None, variant);
            return;
        }
        // An operator of characters that are left out, such as the
        // zero-width space, keeps the space that its `lspace` and `rspace`
        // give, as LaTeXML writes `\,` beside text.
        if element.name == Name::Mo && element.has_attributes() {
            let texts = self.texts();
            let width = self
                .document
                .attributes(element)
                .iter()
                .filter(|attribute| matches!(attribute.name, Attr::LSpace | Attr::RSpace))
                .map(|attribute| length_width(texts.get(attribute.value)))
                .sum::<i32>();
            if width > 0 && texts.get(text).chars().all(is_left_out) {
                self.tree.leaf(Kind::Space { width });
            }
        }
        // A variation selector that picks the style of a script capital
        // stays with it.
        let text = self.drop_characters(text, "dropped-characters", |previous, c, _| {
            is_left_out(c)
                && !previous.is_some_and(|letter| tables::is_script_style_selector(letter, c))
        });
        // Invisible operators carry meaning only as operators: a token of
        // their own, such as an `mo` holding function application, is one.
        // Inside the text of any other token, among other characters,
        // they are noise. Function application at the end of an
        // identifier or an operator stays, because it tells that the
        // text is a function name.
        let has_other = self
            .texts()
            .get(text)
            .chars()
            .any(|c| !is_invisible_operator(c));
        // KaTeX writes a negative space as the space characters of the
        // positive one and an invisible separator.
        let negative = matches!(element.name, Name::Mo | Name::Mtext)
            && self
                .texts()
                .get(text)
                .strip_suffix(NEGATIVE_SPACE_MARK)
                .is_some_and(|spaces| space_width(spaces).is_some());
        let (drops, keeps_application) = match element.name {
            Name::Mi => (true, true),
            Name::Mn | Name::Mtext | Name::Ms => (true, false),
            Name::Mo => (has_other, true),
            _ => (false, false),
        };
        let text = if drops {
            self.drop_characters(text, "invisible-operators", |_, c, last| {
                is_invisible_operator(c)
                    && !(keeps_application && last && c == FUNCTION_APPLICATION)
            })
        } else {
            text
        };
        // A token that holds more than space characters is not padded
        // with them, and a right single quotation mark in it is a prime.
        let text = if matches!(element.name, Name::Mi | Name::Mn | Name::Mo) {
            let text = self.trim_space_characters(text);
            self.primed(text)
        } else {
            text
        };
        // Text keeps one space at each end, which separates it from the
        // items beside it; any other token has none.
        let keeps_edges = matches!(element.name, Name::Mtext | Name::Ms);
        let text = self.collapse_whitespace(text, keeps_edges);
        if matches!(element.name, Name::Mo | Name::Mtext)
            && let Some(width) = space_width(self.texts().get(text))
        {
            let texts = Texts {
                input: self.input,
                scratch: self.scratch,
            };
            for character in texts.get(text).chars() {
                self.ledger.left_out("space-characters", character);
            }
            let width = if negative { -width } else { width };
            self.tree.leaf(Kind::Space { width });
            return;
        }
        let text = if element.name == Name::Ms {
            self.quoted(at, text)
        } else if element.name == Name::Mi {
            self.decomposed(text)
        } else {
            text
        };
        let variant = self.variant(element);
        if matches!(element.name, Name::Mi | Name::Mn | Name::Mo)
            && self.texts().get(text).starts_with(DEGREE_SIGN)
        {
            self.degree_signs(at, text, variant);
            return;
        }
        if matches!(element.name, Name::Mi | Name::Mn | Name::Mo) {
            self.marked(at, text, variant);
        } else {
            self.styled_runs(at, text, variant);
        }
    }

    /// Token text without the space characters at its ends, inside any
    /// whitespace there, unless it holds nothing else.
    fn trim_space_characters(&mut self, text: TextRef) -> TextRef {
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        let full = texts.get(text);
        // Every space character but the space is outside ASCII.
        if full.is_ascii() {
            return text;
        }
        let is_space = |c: char| c != ' ' && space_width(c.encode_utf8(&mut [0; 4])).is_some();
        let inner = full.trim_matches(is_whitespace);
        let trimmed = inner.trim_matches(is_space);
        if trimmed.len() == inner.len() || trimmed.is_empty() {
            return text;
        }
        let start = full.len() - full.trim_start_matches(is_whitespace).len();
        let start = start + inner.len() - inner.trim_start_matches(is_space).len();
        let end = start + trimmed.len();
        for (offset, character) in full.char_indices() {
            if (offset < start || offset >= end) && !is_whitespace(character) {
                self.ledger.left_out("space-characters", character);
            }
        }
        text.slice(start, end)
    }

    /// Token text with each right single quotation mark, which producers
    /// write for a prime, replaced by the prime.
    fn primed(&mut self, text: TextRef) -> TextRef {
        if !self.texts().get(text).contains('\u{2019}') {
            return text;
        }
        let start = self.scratch.len();
        let mut position = text.start();
        while let Some(character) = self.char_at(text, position) {
            position += character.len_utf8();
            self.scratch.push(if character == '\u{2019}' {
                '\u{2032}'
            } else {
                character
            });
        }
        TextRef::scratch(start, self.scratch.len())
    }

    /// Identifier text of one letter that Unicode composes from a base
    /// letter and accents, such as `ĥ`, as the base letter followed by
    /// the combining accents, which [`Lowering::marked`] sets over it.
    /// Any other text stays as it is.
    fn decomposed(&mut self, text: TextRef) -> TextRef {
        let letter = self.texts().get(text);
        if letter.is_ascii()
            || letter.chars().next().and_then(tables::decompose).is_none()
            || letter
                .chars()
                .skip(1)
                .any(|c| !tables::is_combining_accent(c))
        {
            return text;
        }
        let letter = letter.to_owned();
        crate::read::decomposed_letter(&letter, self.scratch).unwrap_or(text)
    }

    /// The element that lowers `element` of node `id`: an `mtext` that
    /// holds one character with a spelling in math is the `mo` or `mi`
    /// that spells it, because authors type that character, a Greek
    /// letter or a punctuation mark, in math mode. It keeps the text of
    /// any other `mtext`, and of one that sets a letter style.
    pub(super) fn reinterpreted(&self, id: u32, element: Element) -> Element {
        if element.name != Name::Mtext || self.variant(element).is_some() {
            return element;
        }
        let mut found = None;
        for piece in self.document.texts_inside(id) {
            for character in self.texts().get(piece.decoded).chars() {
                if is_whitespace(character) || is_left_out(character) {
                    continue;
                }
                if found.replace(character).is_some() {
                    return element;
                }
            }
        }
        // A symbol that math writes as an ASCII character, such as the
        // minus sign or the en dash, stays text, as does a letter of
        // another alphabet, such as the dotless i.
        let name = match found {
            Some(character) if tables::is_greek_letter(character) => Name::Mi,
            Some(character) if tables::is_math_as_text(character) => Name::Mo,
            _ => return element,
        };
        element.named(name)
    }

    /// The letter style that a token element sets, or that it inherits.
    fn variant(&self, element: Element) -> Option<Variant> {
        if !element.has_attributes() {
            return self.inherited.variant;
        }
        let texts = self.texts();
        let mut classes = None;
        for attribute in self.document.attributes(element) {
            match attribute.name {
                Attr::MathVariant => {
                    return Variant::from_name(trimmed(texts.get(attribute.value)))
                        .or(self.inherited.variant);
                }
                Attr::Class => classes = Some(attribute.value),
                _ => {}
            }
        }
        classes
            .and_then(|classes| mathjax_class_variant(texts.get(classes)))
            .or(self.inherited.variant)
    }

    /// Lowers token text that may end in combining accents. Each of the
    /// last [`tables::MAX_ACCENTS`] accents that follows other text becomes the
    /// item of an `UnderOver` node over what comes before it, the last
    /// accent outermost; accents before those stay in the text of the
    /// base.
    fn marked(&mut self, at: At, text: TextRef, variant: Option<Variant>) {
        // The accents from the end, each with its offset in the text.
        let mut accents = [(0, '\0'); tables::MAX_ACCENTS];
        let mut count = 0;
        let mut rest = self.texts().get(text);
        while count < tables::MAX_ACCENTS
            && let Some(last) = rest.chars().next_back()
            && rest.chars().nth(1).is_some()
            && tables::is_combining_accent(last)
        {
            let split = rest.len() - last.len_utf8();
            if let Some(slot) = accents.get_mut(count) {
                *slot = (split, last);
            }
            count += 1;
            rest = rest.get(..split).unwrap_or("");
        }
        // Accents stand over a character that is not an accent.
        if count > 0 && rest.chars().all(tables::is_combining_accent) {
            count = 0;
            rest = self.texts().get(text);
        }
        let base_len = rest.len();
        let accents = accents.get(..count).unwrap_or(&[]);
        let mut nodes = [0; tables::MAX_ACCENTS];
        for (node, &(_, accent)) in nodes.iter_mut().zip(accents) {
            let below = tables::is_accent_below(accent);
            *node = self.tree.open(Kind::UnderOver(UnderOver {
                accent_below: below,
                accent_above: !below,
            }));
        }
        let base = At {
            slot: if count > 0 { Slot::Fixed } else { at.slot },
            ..at
        };
        self.styled_runs(base, text.slice(0, base_len), variant);
        for (&node, &(split, accent)) in nodes.iter().zip(accents).rev() {
            let mark = text.slice(split, split + accent.len_utf8());
            let operator = tables::dictionary_operator(self.texts().get(mark), Form::Postfix);
            let item = token(Class::Operator(operator), mark, Variant::Normal);
            if tables::is_accent_below(accent) {
                self.leaf(item);
                self.tree.leaf(Kind::Row);
            } else {
                self.tree.leaf(Kind::Row);
                self.leaf(item);
            }
            self.tree.close(node);
        }
    }

    /// Lowers token text that begins with degree signs: each degree
    /// sign, then the rest of the text as a token of its own, in a row
    /// when there is more than one node. The rest takes the letter style
    /// that the whole text would have had.
    fn degree_signs(&mut self, at: At, text: TextRef, variant: Option<Variant>) {
        let len = text.end() - text.start();
        let signs = self
            .texts()
            .get(text)
            .chars()
            .take_while(|&character| character == '\u{b0}')
            .count();
        let rest = text.slice(signs * DEGREE_SIGN.len(), len);
        if signs == 1 && rest.start() == rest.end() {
            self.degree_sign();
            return;
        }
        let variant = variant.unwrap_or_else(|| self.default_variant(at, text));
        let row = self.open_row(Kind::Row, at.slot);
        for _ in 0..signs {
            self.degree_sign();
        }
        if rest.start() < rest.end() {
            let item = At {
                slot: Slot::Item,
                ..at
            };
            self.styled_runs(item, rest, Some(variant));
        }
        self.close_row(row);
    }

    fn degree_sign(&mut self) {
        crate::read::degree_sign(self.tree, self.input, self.scratch, self.ledger);
    }

    /// Lowers token text as one node per run of styled letters of one
    /// variant and per run of other characters, in a row when there are
    /// several. A styled letter such as 𝐱 becomes its plain letter in its
    /// variant; the other characters take `variant`, or the default of
    /// their element.
    fn styled_runs(&mut self, at: At, text: TextRef, variant: Option<Variant>) {
        let len = text.end() - text.start();
        let (end, styled) = self.run_end(text, 0);
        if end >= len {
            self.run(at, text, styled, variant);
            return;
        }
        let row = self.open_row(Kind::Row, at.slot);
        let mut start = 0;
        while start < len {
            let (end, styled) = self.run_end(text, start);
            let end = end.max(start + 1);
            self.run(at, text.slice(start, end), styled, variant);
            start = end;
        }
        self.close_row(row);
    }

    /// The end of the run of `text` that starts at byte `start`, relative
    /// to the text, and the variant of its styled letters: a run is
    /// styled letters of one variant, or other characters.
    fn run_end(&self, text: TextRef, start: usize) -> (usize, Option<Variant>) {
        let rest = self.texts().get(text).get(start..).unwrap_or("");
        // A script capital followed by variation selector 2 is in the
        // roundhand style.
        let style = |offset: usize, character: char| match tables::plain_letter(character) {
            Some((plain, Variant::Script))
                if plain.is_ascii_uppercase()
                    && rest
                        .get(offset + character.len_utf8()..)
                        .is_some_and(|after| after.starts_with(tables::ROUNDHAND)) =>
            {
                Some(Variant::Roundhand)
            }
            letter => letter.map(|(_, variant)| variant),
        };
        let mut characters = rest.char_indices();
        let Some((_, first)) = characters.next() else {
            return (start, None);
        };
        let key = style(0, first);
        // A variation selector kept after a script capital belongs to the
        // capital's run.
        let end = characters
            .find(|&(offset, character)| {
                style(offset, character) != key
                    && !matches!(character, '\u{fe00}' | tables::ROUNDHAND)
            })
            .map_or(rest.len(), |(offset, _)| offset);
        (start + end, key)
    }

    /// Lowers one run of token text: styled letters of the variant
    /// `styled`, or other characters.
    fn run(&mut self, at: At, run: TextRef, styled: Option<Variant>, variant: Option<Variant>) {
        if let Some(styled) = styled {
            let plain = self.plain_copy(run);
            self.token_leaf(at, plain, styled);
        } else {
            let variant = variant.unwrap_or_else(|| self.default_variant(at, run));
            self.token_leaf(at, run, variant);
        }
    }

    /// A copy of text in the scratch buffer with each styled letter
    /// replaced by its plain letter.
    fn plain_copy(&mut self, text: TextRef) -> TextRef {
        let start = self.scratch.len();
        let mut position = text.start();
        while let Some(character) = self.char_at(text, position) {
            position += character.len_utf8();
            // The style that a variation selector picks is the variant.
            if matches!(character, '\u{fe00}' | tables::ROUNDHAND) {
                continue;
            }
            let plain = tables::plain_letter(character).map_or(character, |(plain, _)| plain);
            self.scratch.push(plain);
        }
        TextRef::scratch(start, self.scratch.len())
    }

    /// The letter style of token text without a `mathvariant`: italic for
    /// an identifier of one character, normal for everything else.
    fn default_variant(&self, at: At, text: TextRef) -> Variant {
        // Function application at the end is no letter of the name.
        let one_char = self
            .texts()
            .get(text)
            .chars()
            .filter(|&c| c != FUNCTION_APPLICATION)
            .count()
            == 1;
        if at.element.name == Name::Mi && one_char {
            Variant::Italic
        } else {
            Variant::Normal
        }
    }

    /// Appends the node of a token element for `text` in `variant`.
    fn token_leaf(&mut self, at: At, text: TextRef, variant: Variant) {
        let kind = match at.element.name {
            Name::Mi => token(Class::Identifier, text, variant),
            Name::Mn => token(Class::Number, text, variant),
            Name::Mo => token(
                Class::Operator(self.operator(at.element, text, at.position)),
                text,
                variant,
            ),
            _ => Kind::Text { text, variant },
        };
        self.leaf(kind);
    }

    /// The text of a token element, with each unknown entity in it
    /// recorded as a fallback.
    pub(super) fn token_text(&mut self, id: u32) -> TextRef {
        self.read_token_text(id, true)
    }

    /// The text of a token element, for a test that does not lower the
    /// token, so that it records nothing.
    pub(super) fn joined_text(&mut self, id: u32) -> TextRef {
        self.read_token_text(id, false)
    }

    /// The text of a token element. Text the parser could not keep in one
    /// piece is joined in the scratch buffer.
    fn read_token_text(&mut self, id: u32, record: bool) -> TextRef {
        let mut pieces = self.document.texts_inside(id);
        let Some(first) = pieces.next() else {
            return TextRef::EMPTY;
        };
        if record {
            self.record_unknown_entities(first);
        }
        if pieces.next().is_none() {
            return first.decoded;
        }
        let start = self.scratch.len();
        for piece in self.document.texts_inside(id) {
            if record && piece.raw != first.raw {
                self.record_unknown_entities(piece);
            }
            append_text(self.scratch, self.input, piece.decoded);
        }
        TextRef::scratch(start, self.scratch.len())
    }

    /// Leaves the characters that `drop` selects out of token text,
    /// recording them in the ledger under the name of the step.
    pub(super) fn drop_characters(
        &mut self,
        text: TextRef,
        step: &'static str,
        drop: impl Fn(Option<char>, char, bool) -> bool,
    ) -> TextRef {
        let full = self.texts().get(text);
        let mut dropped = false;
        let mut previous = None;
        for (offset, character) in full.char_indices() {
            dropped |= drop(
                previous,
                character,
                offset + character.len_utf8() == full.len(),
            );
            previous = Some(character);
        }
        if !dropped {
            return text;
        }
        let start = self.scratch.len();
        let mut position = text.start();
        let mut previous = None;
        while let Some(character) = self.char_at(text, position) {
            position += character.len_utf8();
            if drop(previous, character, position == text.end()) {
                self.ledger.left_out(step, character);
            } else {
                self.scratch.push(character);
            }
            previous = Some(character);
        }
        TextRef::scratch(start, self.scratch.len())
    }

    /// Turns each run of whitespace in token text into one space and
    /// removes the whitespace at its start and end, or, when
    /// `keeps_edges` is set, leaves one space there.
    fn collapse_whitespace(&mut self, text: TextRef, keeps_edges: bool) -> TextRef {
        let full = self.texts().get(text);
        let start = full.len() - full.trim_start_matches(is_whitespace).len();
        let end = full.trim_end_matches(is_whitespace).len().max(start);
        let (keep_start, keep_end) = (keeps_edges && start > 0, keeps_edges && end < full.len());
        let inner = full.get(start..end).unwrap_or("");
        let single_space = |run: &str| run == " ";
        let needs_copy = inner
            .chars()
            .zip(inner.chars().skip(1))
            .any(|(a, b)| is_whitespace(a) && (a != ' ' || is_whitespace(b)))
            || keep_start && !single_space(full.get(..start).unwrap_or(""))
            || keep_end && !single_space(full.get(end..).unwrap_or(""));
        if !needs_copy {
            return text.slice(start - usize::from(keep_start), end + usize::from(keep_end));
        }
        let copy_start = self.scratch.len();
        if keep_start {
            self.scratch.push(' ');
        }
        let trimmed = text.slice(start, end);
        let mut position = trimmed.start();
        let mut previous_space = false;
        while let Some(character) = self.char_at(trimmed, position) {
            position += character.len_utf8();
            let space = is_whitespace(character);
            if !(space && previous_space) {
                self.scratch.push(if space { ' ' } else { character });
            }
            previous_space = space;
        }
        if keep_end {
            self.scratch.push(' ');
        }
        TextRef::scratch(copy_start, self.scratch.len())
    }

    /// The character of `text` at byte `position` of its buffer.
    pub(super) fn char_at(&self, text: TextRef, position: usize) -> Option<char> {
        let buffer = if text.is_scratch() {
            self.scratch.as_str()
        } else {
            self.input
        };
        buffer.get(position..text.end())?.chars().next()
    }

    /// The form and properties of an `mo`: its form attribute or row
    /// position, the operator dictionary, and the property attributes.
    pub(super) fn operator(&self, element: Element, text: TextRef, position: Position) -> Operator {
        let texts = self.texts();
        let characters = texts.get(text);
        let form = self.tree.form_at(position, characters, texts);
        if !element.has_attributes() {
            return tables::dictionary_operator(characters, form);
        }
        // The attributes the operator states, each the first of its name.
        let mut stated_form = None;
        let [mut before, mut after, mut least, mut greatest] = [None; 4];
        let (mut on, mut off, mut seen) = (
            OperatorProperties::NONE,
            OperatorProperties::NONE,
            OperatorProperties::NONE,
        );
        let mut stretch_stated = false;
        for attribute in self.document.attributes(element) {
            let value = trimmed(texts.get(attribute.value));
            let property = match attribute.name {
                Attr::Form => {
                    stated_form = stated_form.or_else(|| Some(Form::from_name(value)));
                    continue;
                }
                Attr::LSpace => {
                    before = before.or(Some(value));
                    continue;
                }
                Attr::RSpace => {
                    after = after.or(Some(value));
                    continue;
                }
                Attr::MinSize => {
                    least = least.or(Some(value));
                    continue;
                }
                Attr::MaxSize => {
                    greatest = greatest.or(Some(value));
                    continue;
                }
                Attr::Stretchy => OperatorProperties::STRETCHY,
                Attr::LargeOp => OperatorProperties::LARGE_OPERATOR,
                Attr::MovableLimits => OperatorProperties::MOVABLE_LIMITS,
                Attr::Fence => OperatorProperties::FENCE,
                Attr::Separator => OperatorProperties::SEPARATOR,
                Attr::Accent => OperatorProperties::ACCENT,
                _ => continue,
            };
            if seen.contains(property) {
                continue;
            }
            seen = seen.union(property);
            match value {
                "true" => {
                    on = on.union(property);
                    // An accent stated to stretch is wide over any base.
                    // An operator among other items, such as a fence,
                    // stretches whatever its statement.
                    stretch_stated |=
                        property == OperatorProperties::STRETCHY && position.count == 1;
                }
                // `accent="false"` says where a browser puts the mark, not
                // that it is no accent, so it leaves the property alone.
                "false"
                    if property != OperatorProperties::ACCENT
                        && !(property == OperatorProperties::MOVABLE_LIMITS
                            && self.inherited.whole_display) =>
                {
                    off = off.union(property);
                    // An accent that does not stretch stays narrow over a
                    // wide base.
                    stretch_stated |= property == OperatorProperties::STRETCHY;
                }
                _ => {}
            }
        }
        let attribute = stated_form.flatten();
        let mut operator = tables::dictionary_operator(characters, attribute.unwrap_or(form));
        operator.stated.set(Stated::FORM, attribute.is_some());
        if stretch_stated {
            operator.stated.set(Stated::STRETCH, true);
        }
        operator.properties = operator.properties.without(off).union(on);
        if let Some(form) = attribute
            && let (Some(before), Some(after)) = (before, after)
            && let Some(spaces) = stated_spaces(form, before, after, characters)
            && spaces != (operator.space_before, operator.space_after)
        {
            (operator.space_before, operator.space_after) = spaces;
            operator.properties = operator
                .properties
                .without(OperatorProperties::DICTIONARY_SPACING);
        }
        // A delimiter whose least and greatest size are one size of
        // `\big` to `\Bigg` has that fixed size.
        if let (Some(least), Some(greatest)) = (least, greatest)
            && let least = super::style::length_width(least)
            && least == super::style::length_width(greatest)
        {
            operator.size = delimiter_size(least);
        }
        operator
    }
}

/// The spaces in eighteenths of an em, `before` and `after` as stated,
/// that set an operator stated in `form` in a TeX atom class: equal spaces
/// on both sides of an infix operator, those of a relation, a binary or
/// large operator, punctuation, an ordinary symbol or the colon of
/// `\colon`, and no space on a prefix or postfix operator, the space TeX
/// leaves at the ends of a row. Other spaces are left to the renderer:
/// producers set them for the look of a formula more than for its
/// classes.
fn stated_spaces(form: Form, before: &str, after: &str, text: &str) -> Option<(u8, u8)> {
    let spaces = (
        super::style::length_width(before),
        super::style::length_width(after),
    );
    let classed = if form == Form::Infix {
        matches!(spaces, (5, 5) | (4, 4) | (3, 3) | (0, 3 | 0)) || spaces == (2, 6) && text == ":"
    } else {
        spaces == (0, 0)
    };
    if !classed {
        return None;
    }
    Some((u8::try_from(spaces.0).ok()?, u8::try_from(spaces.1).ok()?))
}

/// The fixed size of a delimiter of `width` eighteenths of an em: the
/// size of `\big` to `\Bigg` nearest it, from 1.2 em to 2.5 em, or none.
fn delimiter_size(width: i32) -> u8 {
    match width {
        19..=25 => 1,
        26..=33 => 2,
        34..=41 => 3,
        42..=50 => 4,
        _ => 0,
    }
}

fn token(class: Class, text: TextRef, variant: Variant) -> Kind {
    Kind::Token(Token {
        class,
        text,
        variant,
    })
}

/// The variant that a font class of MathJax 2 gives a token without a
/// `mathvariant`, as its MathML marks `\mathcal` with
/// `class="MJX-tex-caligraphic"`.
fn mathjax_class_variant(classes: &str) -> Option<Variant> {
    classes
        .split_ascii_whitespace()
        .find_map(|class| match class {
            "MJX-tex-caligraphic" | "MJX-tex-calligraphic" => Some(Variant::Script),
            "MJX-tex-caligraphic-bold" | "MJX-tex-calligraphic-bold" => Some(Variant::BoldScript),
            "MJX-tex-mathit" => Some(Variant::Italic),
            _ => None,
        })
}

/// Whether no step that cleans token text changes the character: a
/// printable ASCII character, or a character outside ASCII that is no
/// character left out, invisible operator, space character, right single
/// quotation mark, degree sign, combining mark, styled letter or letter
/// that Unicode composes from a base and a mark.
fn is_plain(character: char) -> bool {
    character.is_ascii_graphic()
        || !(character.is_ascii()
            || is_left_out(character)
            || is_invisible_operator(character)
            || tables::space_character_width(character).is_some()
            || matches!(character, '\u{2019}' | '\u{b0}')
            || tables::is_combining(character)
            || tables::plain_letter(character).is_some()
            || tables::decompose(character).is_some())
}

/// Function application, invisible times, invisible separator and
/// invisible plus.
fn is_invisible_operator(character: char) -> bool {
    matches!(character, '\u{2061}'..='\u{2064}')
}

/// The invisible separator that KaTeX writes after the space characters
/// of a negative space.
const NEGATIVE_SPACE_MARK: char = '\u{2063}';

/// The total width of text made only of space characters, at most
/// [`MAX_SPACE`].
fn space_width(text: &str) -> Option<i32> {
    let mut total = 0_i32;
    for character in text.chars() {
        let width = tables::space_character_width(character)?;
        total = total.saturating_add(width).min(MAX_SPACE);
    }
    (!text.is_empty()).then_some(total)
}
