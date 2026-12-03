//! Roots: `msqrt` and `mroot`.

use super::{At, Lowering};
use crate::read::mathml::names::Name;
use crate::tree::{Kind, Slot};

impl Lowering<'_> {
    /// Lowers an `msqrt` as a `Root` whose radicand is the row of its
    /// children and whose index is empty, and an `mroot` as a `Root` of
    /// its radicand and its index.
    pub(super) fn root(&mut self, at: At) {
        if at.element.name == Name::Mroot {
            self.operands(at, Kind::Root, 2);
            return;
        }
        let root = self.tree.open(Kind::Root);
        self.row_node(at.id, at.depth, Slot::Fixed);
        self.tree.leaf(Kind::Row);
        self.tree.close(root);
    }
}
