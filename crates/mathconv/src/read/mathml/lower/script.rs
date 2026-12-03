//! Scripts: `msub`, `msup`, `msubsup` and `mmultiscripts`, with the
//! `mprescripts` and `none` elements inside them.

use super::{At, Lowering};
use crate::FallbackCode;

impl Lowering<'_> {
    /// Lowers the element as unknown content.
    pub(super) fn script(&mut self, at: At) {
        self.unknown(at, FallbackCode::UnknownElement);
    }
}
