//! Style, space and the remaining presentation elements: `mstyle`,
//! `mpadded`, `mphantom`, `merror`, `maction`, `menclose`, `ms`, `mspace`
//! and `mglyph`.

use super::{At, Lowering, RowItems};
use crate::FallbackCode;
use crate::read::mathml::names::{Attr, Name};
use crate::tree::TextRef;

impl Lowering<'_> {
    /// Lowers an `mglyph` as its `alt` text, and the other elements as
    /// unknown content.
    pub(super) fn style(&mut self, at: At) {
        match at.element.name {
            Name::Mglyph => self.glyph(at),
            _ => self.unknown(at, FallbackCode::UnknownElement),
        }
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
