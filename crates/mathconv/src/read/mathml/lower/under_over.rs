//! Items set below and above a base: `munder`, `mover` and
//! `munderover`.

use super::{At, Lowering};
use crate::FallbackCode;

impl Lowering<'_> {
    /// Lowers the element as unknown content.
    pub(super) fn under_over(&mut self, at: At) {
        self.unknown(at, FallbackCode::UnknownElement);
    }
}
