//! Style, space and the remaining presentation elements: `mstyle`,
//! `mpadded`, `mphantom`, `merror`, `maction`, `menclose`, `ms`, `mspace`
//! and `mglyph`.

use super::{At, Inherited, Lowering, RowItems};
use crate::read::mathml::names::{Attr, Name};
use crate::tree::{TextRef, Variant};
use crate::{FallbackCode, Recorded};

impl Lowering<'_> {
    /// Lowers `mstyle`, `mpadded` and `merror` as rows, an `mglyph` as
    /// its `alt` text, and the other elements as unknown content.
    pub(super) fn style(&mut self, at: At) {
        match at.element.name {
            Name::Mstyle => self.mstyle(at),
            Name::Mpadded => self.row_node(at.id, at.depth),
            Name::Merror => {
                self.fallbacks.push(Recorded {
                    code: FallbackCode::ErrorElement,
                    detail: at.element.local_name,
                });
                self.row_node(at.id, at.depth);
            }
            Name::Mglyph => self.glyph(at),
            _ => self.unknown(at, FallbackCode::UnknownElement),
        }
    }

    /// An `mstyle` is a row whose `mathvariant` applies to the tokens
    /// inside it that have none of their own.
    fn mstyle(&mut self, at: At) {
        let variant = self
            .document
            .attribute(at.element, Attr::MathVariant, self.texts())
            .and_then(|name| Variant::from_name(name.trim()));
        let outer = self.inherited;
        self.inherited = Inherited {
            variant: variant.or(outer.variant),
        };
        self.row_node(at.id, at.depth);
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
}
