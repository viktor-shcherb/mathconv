//! Fenced content: `mfenced`.

use super::{At, Lowering, OperatorItem, RowItems, is_whitespace};
use crate::read::mathml::names::{Attr, Name};
use crate::tables;
use crate::tables::is_left_out;
use crate::tree::{
    Class, Form, Kind, Operator, OperatorProperties, Slot, Stated, TextRef, Token, Variant,
};

/// The separator characters of an `mfenced` and where the next one is
/// taken from.
#[derive(Clone, Copy)]
pub(super) struct Separators {
    text: TextRef,
    /// The byte of the text's buffer where the next character starts.
    position: usize,
    /// The separator used last, which stands for every one after the
    /// characters run out.
    last: Option<TextRef>,
}

/// The vertical bars, which open and close alike.
const BARS: [char; 4] = ['|', '\u{2016}', '\u{2223}', '\u{2225}'];

impl Lowering<'_> {
    /// Lowers `mfenced` as a `Fence` around a row of its children, with
    /// the separators between them, except next to a child that is an
    /// operator. An empty `open`, `close` or `separators` means none.
    pub(super) fn fence(&mut self, at: At) {
        // The delimiters default to parentheses only when neither is
        // given; the one that is absent beside a given one is empty.
        let given = |name| self.document.attribute_ref(at.element, name).is_some();
        let (open_given, close_given) = (given(Attr::Open), given(Attr::Close));
        let open = self.fence_text(at, Attr::Open, if close_given { "" } else { "(" });
        let close = self.fence_text(at, Attr::Close, if open_given { "" } else { ")" });
        let separators = self.fence_text(at, Attr::Separators, ",");
        let fence = self.tree.open(Kind::Fence { stretchy: true });
        self.delimiter(open, Form::Prefix);
        let content = self.open_row(Kind::Row, Slot::Row);
        let separators = Separators {
            text: separators,
            position: separators.start(),
            last: None,
        };
        self.row(at.id, at.depth, Some(separators));
        self.close_row(content);
        self.delimiter(close, Form::Postfix);
        self.tree.close(fence);
    }

    /// The first element of row `row` and the last element inside it, when
    /// both are `mo` elements or the last an `mglyph`, which may be in
    /// one: the shape of a row that [`Self::delimited_row`] may take.
    /// An `mo` holds no element but `mglyph`, so the last element inside
    /// a row that ends in an `mo` is that `mo` or in it. Most rows are
    /// ruled out here before their children are walked.
    #[inline]
    pub(super) fn operator_ends(&self, row: u32) -> Option<(u32, u32)> {
        let document = self.document;
        let first = document
            .children(row)
            .find(|&child| document.element(child).is_some())?;
        if !matches!(document.element(first)?.name, Name::Mo) {
            return None;
        }
        let tail = document.last_element_inside(row)?;
        matches!(document.element(tail)?.name, Name::Mo | Name::Mglyph).then_some((first, tail))
    }

    /// Lowers an `mrow` that a fence operator starts and an empty `mo`
    /// ends, or the other way round, as a `Fence` with no delimiter on
    /// the empty side, as `\left|` and `\right.` make it, and one that
    /// empty `mo` elements start and end as a `Fence` with no delimiter
    /// on either side, as `\left.` and `\right.` make it. So is a row
    /// between a vertical bar and another fence operator, with no other
    /// fence operator in it, such as the ket `|x⟩`, whose delimiters
    /// would not pair otherwise. Its ends are `first` and `tail`, as
    /// [`Self::operator_ends`] gives them; one of them is empty or holds a
    /// vertical bar. Returns whether the row is one.
    pub(super) fn delimited_row(&mut self, at: At, first: u32, tail: u32) -> bool {
        let document = self.document;
        let name = |id: u32| document.element(id).map(|element| element.name);
        // Whether an `mo` is empty, and whether it holds a vertical bar.
        let end = |id: u32| {
            document
                .texts_inside(id)
                .fold((true, false), |(empty, bar), piece| {
                    let text = self.texts().get(piece.decoded);
                    (
                        empty && text.chars().all(is_whitespace),
                        bar || text.contains(BARS),
                    )
                })
        };
        if matches!(name(tail), Some(Name::Mo))
            && end(first) == (false, false)
            && end(tail) == (false, false)
        {
            return false;
        }
        let Some(last) = document
            .children(at.id)
            .filter(|&child| name(child).is_some())
            .last()
        else {
            return false;
        };
        let is_mo = |id: u32| matches!(name(id), Some(Name::Mo));
        if !is_mo(last) {
            return false;
        }
        let empty_mo = |id: u32| {
            document
                .texts_inside(id)
                .all(|text| self.texts().get(text.decoded).chars().all(is_whitespace))
        };
        let (empty_first, empty_last) = (empty_mo(first), empty_mo(last));
        let one_sided = empty_first != empty_last;
        if !empty_first && !empty_last && !self.mismatched_ends(at.id, first, last) {
            return false;
        }
        let (Some(open), Some(close)) = (
            self.fence_operator(first, Form::Prefix),
            self.fence_operator(last, Form::Postfix),
        ) else {
            return false;
        };
        let empty = |text: TextRef| {
            self.texts()
                .get(text)
                .trim_matches(is_whitespace)
                .is_empty()
        };
        if one_sided && empty(open) == empty(close) {
            return false;
        }
        let fence = self.tree.open(Kind::Fence { stretchy: true });
        self.delimiter(open, Form::Prefix);
        let content = self.open_row(Kind::Row, Slot::Row);
        let inner = document
            .children(at.id)
            .skip_while(|&child| child != first)
            .skip(1)
            .take_while(|&child| child != last);
        self.items(inner, at.depth, None);
        self.close_row(content);
        self.delimiter(close, Form::Postfix);
        self.tree.close(fence);
        true
    }

    /// Whether the first and the last element of row `row` are `mo`
    /// elements, one a vertical bar and the other some other text, and
    /// no other element of the row is an `mo` that the dictionary lists
    /// as a fence.
    fn mismatched_ends(&mut self, row: u32, first: u32, last: u32) -> bool {
        let document = self.document;
        let is_mo = |id: u32| {
            document
                .element(id)
                .is_some_and(|element| element.name == Name::Mo)
        };
        if first == last || !is_mo(first) || !is_mo(last) {
            return false;
        }
        // Most rows between two `mo` elements are between brackets that
        // pair, without a bar at either end.
        let has_bar = |id: u32| {
            document
                .texts_inside(id)
                .any(|piece| self.texts().get(piece.decoded).contains(BARS))
        };
        if !has_bar(first) && !has_bar(last) {
            return false;
        }
        let (open, close) = (self.joined_text(first), self.joined_text(last));
        let texts = self.texts();
        let (open, close) = (
            texts.get(open).trim_matches(is_whitespace),
            texts.get(close).trim_matches(is_whitespace),
        );
        let is_bar = |text: &str| matches!(text, "|" | "\u{2016}" | "\u{2223}" | "\u{2225}");
        if open.is_empty() || close.is_empty() || is_bar(open) == is_bar(close) {
            return false;
        }
        !document
            .children(row)
            .filter(|&child| child != first && child != last && is_mo(child))
            .any(|child| {
                document.texts_inside(child).any(|piece| {
                    let text = texts.get(piece.decoded).trim_matches(is_whitespace);
                    [Form::Prefix, Form::Postfix].into_iter().any(|form| {
                        tables::operator(text, form).is_some_and(|entry| {
                            entry.properties.contains(OperatorProperties::FENCE)
                        })
                    })
                })
            })
    }

    /// The text of an `mo` element that is empty or that the dictionary
    /// lists as a fence in `form`, the form the element states or else
    /// one the dictionary lists for it, so that an opening bracket
    /// closes a fence only when the markup says so.
    fn fence_operator(&mut self, id: u32, form: Form) -> Option<TextRef> {
        let element = self.document.element(id)?;
        if element.name != Name::Mo {
            return None;
        }
        let stated = self
            .document
            .attribute(element, Attr::Form, self.texts())
            .and_then(|name| Form::from_name(name.trim()));
        let text = self.joined_text(id);
        let full = self.texts().get(text);
        let start = full.len() - full.trim_start_matches(is_whitespace).len();
        let end = full.trim_end_matches(is_whitespace).len().max(start);
        let text = text.slice(start, end);
        let characters = self.texts().get(text);
        // The form and the fence property that the element states count
        // as the dictionary's, as for a divides sign stated as a fence.
        let fence = || {
            tables::operator(characters, form)
                .is_some_and(|entry| entry.properties.contains(OperatorProperties::FENCE))
                || stated == Some(form)
                    && self
                        .document
                        .attribute(element, Attr::Fence, self.texts())
                        .is_some_and(|value| value.trim() == "true")
        };
        (characters.is_empty()
            || stated.map_or_else(
                || tables::forms(characters).has(form),
                |stated| stated == form,
            ) && fence())
        .then_some(text)
    }

    /// The value of an attribute without the whitespace around it and
    /// without control characters, or `default` when the element has
    /// none.
    fn fence_text(&mut self, at: At, name: Attr, default: &str) -> TextRef {
        let Some(value) = self.document.attribute_ref(at.element, name) else {
            let start = self.scratch.len();
            self.scratch.push_str(default);
            return TextRef::scratch(start, self.scratch.len());
        };
        let full = self.texts().get(value);
        let start = full.len() - full.trim_start_matches(is_whitespace).len();
        let end = full.trim_end_matches(is_whitespace).len().max(start);
        let trimmed = value.slice(start, end);
        self.drop_characters(trimmed, "dropped-characters", |_, c, _| is_left_out(c))
    }

    /// Appends a delimiter of a fence: a stretchy fence operator, empty
    /// when the fence has none on that side.
    pub(super) fn delimiter(&mut self, text: TextRef, form: Form) {
        let operator = Operator {
            form,
            properties: OperatorProperties::STRETCHY.union(OperatorProperties::FENCE),
            space_before: 0,
            space_after: 0,
            stated: Stated::NONE,
            size: 0,
        };
        self.leaf(Kind::Token(Token {
            class: Class::Operator(operator),
            text,
            variant: Variant::Normal,
        }));
    }

    /// Whether an `mfenced` child that lowers to an operator takes the
    /// item before it and the item after it as operands, so that the
    /// separator beside each is already there. The operator dictionary
    /// decides. An operator listed in infix form, such as a comma, a sign
    /// or a relation, takes both; a bracket or bar stands between the
    /// items of the row it opens or closes, and takes both too. One
    /// listed in postfix form but not in infix form, like `!`, takes the
    /// item before it, and one listed only in prefix form, like `∀`, the
    /// item after it. A name made of letters, such as `sin`, applies to
    /// the item after it and stands in a product with the one before it.
    /// A child that the dictionary does not list and that holds no
    /// letter or digit, such as an ellipsis or `∞`, is an operand like
    /// an identifier and gets its separators.
    pub(super) fn operator_binds(&mut self, child: u32) -> (bool, bool) {
        let Some((id, _)) = self.operator_element(child) else {
            return (false, false);
        };
        let text = self.token_text(id);
        let text = self.texts().get(text).trim_matches(is_whitespace);
        let Some(entry) = tables::operator(text, Form::Infix) else {
            let name = text.chars().any(char::is_alphanumeric);
            return (name, name);
        };
        let forms = tables::forms(text);
        if entry.properties.contains(OperatorProperties::FENCE) || forms.has(Form::Infix) {
            (true, true)
        } else if forms.has(Form::Postfix) {
            (true, false)
        } else {
            (false, true)
        }
    }

    /// Appends the separator that goes between two elements: the next
    /// character of the separators, or the last one again.
    pub(super) fn separator(&mut self, separators: &mut Separators, items: &mut RowItems) {
        let text = loop {
            let Some(character) = self.char_at(separators.text, separators.position) else {
                break separators.last;
            };
            let offset = separators.position - separators.text.start();
            separators.position += character.len_utf8();
            if !is_whitespace(character) {
                let piece = separators.text.slice(offset, offset + character.len_utf8());
                separators.last = Some(piece);
                break Some(piece);
            }
        };
        let Some(text) = text else {
            return;
        };
        let mut operator = tables::dictionary_operator(self.texts().get(text), Form::Infix);
        operator.properties.set(OperatorProperties::SEPARATOR, true);
        let id = self.leaf(Kind::Token(Token {
            class: Class::Operator(operator),
            text,
            variant: Variant::Normal,
        }));
        items.add(Some(OperatorItem { id, element: None }), Some(id));
    }
}
