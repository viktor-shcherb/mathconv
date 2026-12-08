//! Commands and environments kept as LaTeX wrote them: elements of
//! class `latex`.

use super::{At, Lowering};
use crate::read::mathml::names::{Attr, Name};
use crate::read::mathml::parse::Element;
use crate::tree::{Kind, Notation, Position, Slot, TextRef, Verbatim, VerbatimForm};
use crate::{FallbackCode, Recorded};

/// The class of an element kept as LaTeX wrote it.
const LATEX_CLASS: &str = "latex";

/// The most arguments whose brackets a `Verbatim` node records.
const MAX_BRACKETED: usize = 16;

impl Lowering<'_> {
    /// Whether an element has the class `latex`.
    #[inline]
    pub(super) fn is_latex_class(&self, element: Element) -> bool {
        // A list of class names shorter than `latex` has no room for it.
        self.document
            .attribute_ref(element, Attr::Class)
            .filter(|names| names.end() - names.start() >= LATEX_CLASS.len())
            .is_some_and(|names| {
                self.texts()
                    .get(names)
                    .as_bytes()
                    .split(u8::is_ascii_whitespace)
                    .any(|name| name == LATEX_CLASS.as_bytes())
            })
    }

    /// Lowers an element of class `latex`, as the MathML writer writes
    /// a command or environment kept as written, as a `Verbatim` node
    /// with the fallback that LaTeX input records for it:
    /// an `mtext` holding a command name, or an `mrow` of the name as
    /// text, then each argument as an `mrow` of its items between braces
    /// or square brackets, and for an environment its body as an `mtable` and its
    /// end as text.
    /// Returns whether the element has that shape; one that does not is
    /// lowered as an ordinary element. The caller has checked the class.
    pub(super) fn verbatim(&mut self, at: At) -> bool {
        if at.element.name == Name::Mtext {
            let Some(head) = self.command_name(at.id) else {
                return false;
            };
            self.record_unknown(VerbatimForm::Command, head);
            self.tree.leaf(Kind::Verbatim(Verbatim {
                notation: Notation::Latex,
                form: VerbatimForm::Command,
                head,
                square_brackets: 0,
            }));
            return true;
        }
        let document = self.document;
        let elements = || {
            document
                .children(at.id)
                .filter(|&child| document.element(child).is_some())
        };
        let Some(first) = elements().next() else {
            return false;
        };
        let count = elements().count();
        let (form, head, arguments) = if let Some(head) = self.environment_name(first, "\\begin{") {
            let last = elements().last();
            let end = last.and_then(|last| self.environment_name(last, "\\end{"));
            let body = count
                .checked_sub(2)
                .and_then(|index| elements().nth(index))
                .and_then(|body| document.element(body));
            if count < 3
                || end.map(|end| self.texts().get(end)) != Some(self.texts().get(head))
                || body.is_none_or(|body| body.name != Name::Mtable)
            {
                return false;
            }
            (VerbatimForm::Environment, head, count - 3)
        } else {
            let Some(head) = self.command_name(first) else {
                return false;
            };
            (VerbatimForm::Command, head, count - 1)
        };
        let mut square_brackets = 0_u16;
        for (index, argument) in elements().skip(1).take(arguments).enumerate() {
            let Some(square) = self.bracketed(argument) else {
                return false;
            };
            if square && index < MAX_BRACKETED {
                square_brackets |= 1 << index;
            }
        }
        self.record_unknown(form, head);
        let node = self.tree.open(Kind::Verbatim(Verbatim {
            notation: Notation::Latex,
            form,
            head,
            square_brackets,
        }));
        for argument in elements().skip(1).take(arguments) {
            let row = self.open_row(Kind::Row, Slot::Row);
            let count = document
                .children(argument)
                .filter(|&child| document.element(child).is_some())
                .count();
            let inner = document
                .children(argument)
                .filter(|&child| document.element(child).is_some())
                .skip(1)
                .take(count.saturating_sub(2));
            self.items(inner, at.depth + 1, None);
            self.close_row(row);
        }
        if form == VerbatimForm::Environment
            && let Some(body) = elements().nth(count - 2)
        {
            self.element(body, at.depth + 1, Position::ALONE, Slot::Fixed);
        }
        self.tree.close(node);
        true
    }

    /// Records the fallback that LaTeX input records for a command or
    /// environment it keeps: `unknown-environment` for any environment,
    /// and `unknown-command` for a command kept by its name alone. A
    /// command kept with its arguments in its text, as `\ce{…}` is,
    /// is one the renderers know and records nothing.
    fn record_unknown(&mut self, form: VerbatimForm, head: TextRef) {
        let code = match form {
            VerbatimForm::Environment => FallbackCode::UnknownEnvironment,
            VerbatimForm::Command
                if self
                    .texts()
                    .get(head)
                    .strip_prefix('\\')
                    .is_some_and(|name| !name.contains(['{', '[', ' '])) =>
            {
                FallbackCode::UnknownCommand
            }
            VerbatimForm::Command => return,
        };
        self.fallbacks.push(Recorded { code, detail: head });
    }

    /// The text of an `mtext` that is a command name: a backslash and
    /// more.
    fn command_name(&mut self, id: u32) -> Option<TextRef> {
        if self.document.element(id)?.name != Name::Mtext {
            return None;
        }
        let text = self.joined_text(id);
        let name = self.texts().get(text);
        (name.len() > 1 && name.starts_with('\\')).then_some(text)
    }

    /// The environment name of an `mtext` that is `opening`, such as
    /// `\begin{`, then the name and a closing brace.
    fn environment_name(&mut self, id: u32, opening: &str) -> Option<TextRef> {
        if self.document.element(id)?.name != Name::Mtext {
            return None;
        }
        let text = self.joined_text(id);
        let name = self
            .texts()
            .get(text)
            .strip_prefix(opening)?
            .strip_suffix('}')?;
        (!name.is_empty()).then(|| text.slice(opening.len(), opening.len() + name.len()))
    }

    /// Whether an `mrow` of an argument has its content between square
    /// brackets rather than braces; none when it is no `mrow` between
    /// an opening and a closing brace or square bracket.
    fn bracketed(&mut self, id: u32) -> Option<bool> {
        let document = self.document;
        if document.element(id)?.name != Name::Mrow {
            return None;
        }
        let mut elements = document
            .children(id)
            .filter(|&child| document.element(child).is_some());
        let open = elements.next()?;
        let close = elements.last()?;
        match (self.bracket(open)?, self.bracket(close)?) {
            ('{', '}') => Some(false),
            ('[', ']') => Some(true),
            _ => None,
        }
    }

    /// The character of an `mo` of one character.
    fn bracket(&mut self, id: u32) -> Option<char> {
        if self.document.element(id)?.name != Name::Mo {
            return None;
        }
        let text = self.joined_text(id);
        let mut characters = self.texts().get(text).trim().chars();
        match (characters.next(), characters.next()) {
            (Some(character), None) => Some(character),
            _ => None,
        }
    }
}
