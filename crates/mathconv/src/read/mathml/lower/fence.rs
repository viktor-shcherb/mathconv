//! Fenced content: `mfenced`.

use super::{At, Lowering};
use crate::FallbackCode;

impl Lowering<'_> {
    /// Lowers the element as unknown content.
    pub(super) fn fence(&mut self, at: At) {
        self.unknown(at, FallbackCode::UnknownElement);
    }
}
