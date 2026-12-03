//! Tables: `mtable`, `mtr`, `mlabeledtr`, `mtd`, and the alignment
//! elements `maligngroup` and `malignmark`.

use super::{At, Lowering};
use crate::FallbackCode;

impl Lowering<'_> {
    /// Lowers the element as unknown content.
    pub(super) fn table(&mut self, at: At) {
        self.unknown(at, FallbackCode::UnknownElement);
    }
}
