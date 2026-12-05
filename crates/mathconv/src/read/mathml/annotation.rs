//! Annotation selection and carried TeX.

use super::names::{Attr, Name};
use super::parse::{Document, ItemData};
use crate::tree::{TextRef, Texts, append_text};
use crate::{Delimiters, TakenFrom};

/// Encodings of annotations that hold TeX, compared without regard to
/// case and surrounding spaces.
const TEX_ENCODINGS: [&str; 8] = [
    "application/x-tex",
    "application/x-latex",
    "application/tex",
    "text/x-tex",
    "text/x-latex",
    "text/tex",
    "TeX",
    "LaTeX",
];

/// Encodings of `annotation-xml` elements that hold presentation markup.
const PRESENTATION_ENCODINGS: [&str; 2] =
    ["MathML-Presentation", "application/mathml-presentation+xml"];

/// What a `semantics` element contributes as its formula.
pub enum Formula {
    /// This element: the first child that is not an annotation, when it
    /// is presentation markup or when no presentation annotation exists;
    /// when every child is an annotation, the first one.
    Element(u32),
    /// The children of this `annotation-xml` element, as a row.
    ChildrenOf(u32),
    /// Nothing: the `semantics` element is empty.
    Nothing,
}

/// Chooses the formula of a `semantics` element. The formula is its
/// first child that is not an annotation, wherever that stands among the
/// children; when that is content markup, the first presentation
/// `annotation-xml` is preferred. A `semantics` with no such child takes
/// the markup of its first presentation `annotation-xml`, or else of its
/// first `annotation-xml`, so that markup is not lost.
pub fn formula(document: &Document, semantics: u32, texts: Texts) -> Formula {
    let mut first = None;
    let mut body = None;
    let mut presentation = None;
    let mut markup = None;
    for id in element_children(document, semantics) {
        first.get_or_insert(id);
        let Some(element) = document.element(id) else {
            continue;
        };
        match element.name {
            Name::Annotation => {}
            Name::AnnotationXml => {
                markup.get_or_insert(id);
                let is_presentation = document
                    .attribute(element, Attr::Encoding, texts)
                    .is_some_and(|encoding| is_one_of(encoding, &PRESENTATION_ENCODINGS));
                if is_presentation {
                    presentation.get_or_insert(id);
                }
            }
            _ => {
                body.get_or_insert((id, matches!(element.name, Name::Content(_))));
            }
        }
    }
    match (body, presentation.or(markup), first) {
        (Some((id, false)), ..) => Formula::Element(id),
        (Some((id, true)), ..) => presentation.map_or(Formula::Element(id), Formula::ChildrenOf),
        (None, Some(annotation), _) => Formula::ChildrenOf(annotation),
        (None, None, Some(first)) => Formula::Element(first),
        (None, None, None) => Formula::Nothing,
    }
}

/// The carried TeX of the formula: the first usable TeX annotation of a
/// `semantics` element covering the whole formula, else the usable
/// `alttext` of the `math` element. Text of an annotation that spans
/// several pieces is joined in `scratch`. The carried TeX is written
/// between `delimiters`.
pub fn carried_tex(
    document: &Document,
    input: &str,
    scratch: &mut String,
    delimiters: Delimiters,
) -> Option<(TextRef, TakenFrom)> {
    let root = document.root()?;
    let texts = Texts { input, scratch };
    let annotation = covering_semantics(document, root, texts).and_then(|semantics| {
        element_children(document, semantics).find(|&id| {
            document.element(id).is_some_and(|element| {
                element.name == Name::Annotation
                    && document
                        .attribute(element, Attr::Encoding, texts)
                        .is_some_and(|encoding| is_one_of(encoding, &TEX_ENCODINGS))
            })
        })
    });
    if let Some(annotation) = annotation {
        let text = annotation_text(document, annotation, input, scratch);
        let prepared = prepare(text, Texts { input, scratch });
        if usable(prepared, Texts { input, scratch }, delimiters) {
            return Some((prepared, TakenFrom::Annotation));
        }
    }
    let texts = Texts { input, scratch };
    let alttext = document
        .element(root)
        .and_then(|math| document.attribute_ref(math, Attr::AltText))?;
    let prepared = prepare(alttext, texts);
    usable(prepared, texts, delimiters).then_some((prepared, TakenFrom::AltText))
}

/// The `semantics` element that is the only child of `math`, or the only
/// child of an `mrow` that is the only child of `math`.
fn covering_semantics(document: &Document, root: u32, texts: Texts) -> Option<u32> {
    let mut element = only_child(document, root, texts)?;
    if document.element(element)?.name == Name::Mrow {
        element = only_child(document, element, texts)?;
    }
    (document.element(element)?.name == Name::Semantics).then_some(element)
}

/// The only child of an element, ignoring text of whitespace only.
fn only_child(document: &Document, id: u32, texts: Texts) -> Option<u32> {
    let mut children = document
        .children(id)
        .filter(|&child| match document.item(child) {
            Some(ItemData::Text(text)) => !texts.get(text.decoded).trim().is_empty(),
            _ => true,
        });
    let only = children.next()?;
    children.next().is_none().then_some(only)
}

fn element_children(document: &Document, id: u32) -> impl Iterator<Item = u32> + '_ {
    document
        .children(id)
        .filter(|&child| document.element(child).is_some())
}

/// All text inside an annotation, as written.
fn annotation_text(document: &Document, id: u32, input: &str, scratch: &mut String) -> TextRef {
    let mut pieces = document.texts_inside(id);
    let Some(first) = pieces.next() else {
        return TextRef::EMPTY;
    };
    if pieces.next().is_none() {
        return first.decoded;
    }
    let start = scratch.len();
    for piece in document.texts_inside(id) {
        append_text(scratch, input, piece.decoded);
    }
    TextRef::scratch(start, scratch.len())
}

/// Removes surrounding whitespace and one pair of surrounding delimiters.
fn prepare(text: TextRef, texts: Texts) -> TextRef {
    let trimmed = trim(text, texts);
    let body = texts.get(trimmed);
    for (open, close) in [("$$", "$$"), ("$", "$"), ("\\(", "\\)"), ("\\[", "\\]")] {
        if body.len() >= open.len() + close.len() && body.starts_with(open) && body.ends_with(close)
        {
            return trim(trimmed.slice(open.len(), body.len() - close.len()), texts);
        }
    }
    trimmed
}

fn trim(text: TextRef, texts: Texts) -> TextRef {
    let full = texts.get(text);
    let start = full.len() - full.trim_start().len();
    let end = full.trim_end().len();
    text.slice(start, end.max(start))
}

/// Carried TeX is usable when it is not empty, holds nothing that looks
/// like a raw tag and no control character, and keeps the closing
/// delimiter working.
fn usable(text: TextRef, texts: Texts, delimiters: Delimiters) -> bool {
    let body = texts.get(text);
    !body.is_empty()
        && !crate::write::has_raw_tag(body)
        && !body.chars().any(crate::tables::is_left_out)
        && fits(body, delimiters)
}

/// Whether TeX can stand between the delimiters without breaking the
/// closing one: it may not end in an unpaired backslash, which would
/// escape the delimiter, nor hold an unescaped `%`, which would comment
/// it out, nor, between dollar signs, an odd number of unescaped `$`.
fn fits(body: &str, delimiters: Delimiters) -> bool {
    if delimiters == Delimiters::None {
        return true;
    }
    let mut backslashes = 0;
    let mut dollars = 0;
    for character in body.chars() {
        if character == '\\' {
            backslashes += 1;
            continue;
        }
        let escaped = backslashes % 2 == 1;
        backslashes = 0;
        match character {
            '%' if !escaped => return false,
            '$' if !escaped => dollars += 1,
            _ => {}
        }
    }
    backslashes % 2 == 0 && !(delimiters == Delimiters::Dollar && dollars % 2 == 1)
}

fn is_one_of(value: &str, names: &[&str]) -> bool {
    let value = value.trim();
    names.iter().any(|name| name.eq_ignore_ascii_case(value))
}
