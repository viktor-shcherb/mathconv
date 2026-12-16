//! The workspace: every buffer a conversion uses, reused across
//! conversions.

use crate::Recorded;
use crate::formats::ReaderBuffers;
use crate::ledger::Ledger;
use crate::tree::Tree;

/// The memory of conversions. A conversion clears the workspace and
/// reuses its buffers, so converting many formulas with one workspace
/// allocates only while the buffers grow to fit the largest formula.
#[derive(Debug, Default)]
pub struct Workspace {
    /// What each reader keeps between parsing and lowering.
    pub(crate) readers: ReaderBuffers,
    pub(crate) tree: Tree,
    /// The second tree that rewrite rules write into.
    pub(crate) spare: Tree,
    /// Text that differs from the input: decoded entities, joined and
    /// collapsed text.
    pub(crate) scratch: String,
    /// What the rewrite rules keep while they walk the tree.
    pub(crate) rewrite: crate::rewrite::Buffers,
    pub(crate) fallbacks: Vec<Recorded>,
    pub(crate) output: String,
    pub(crate) ledger: Ledger,
}

impl Workspace {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn clear(&mut self) {
        self.tree.clear();
        self.spare.clear();
        self.scratch.clear();
        self.rewrite.clear();
        self.fallbacks.clear();
        self.output.clear();
        self.ledger.clear();
    }
}
