//! Roots: `msqrt` and `mroot`.

use super::{At, Lowering};
use crate::FallbackCode;

impl Lowering<'_> {
    /// Lowers the element as unknown content.
    pub(super) fn root(&mut self, at: At) {
        self.unknown(at, FallbackCode::UnknownElement);
    }
}
