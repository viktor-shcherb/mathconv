//! The workspace: every buffer a conversion uses, reused across
//! conversions.

use crate::Recorded;
use crate::ledger::Ledger;
use crate::read::mathml;
use crate::tree::Tree;

/// The memory of conversions. A conversion clears the workspace and
/// reuses its buffers, so converting many formulas with one workspace
/// allocates only while the buffers grow to fit the largest formula.
#[derive(Debug, Default)]
pub struct Workspace {
    pub(crate) document: mathml::Document,
    pub(crate) tree: Tree,
    /// The second tree that rewrite rules write into.
    pub(crate) spare: Tree,
    /// Text that differs from the input: decoded entities, joined and
    /// collapsed text.
    pub(crate) scratch: String,
    /// The marks that rewrite rules leave on nodes.
    pub(crate) marks: Vec<crate::rewrite::Mark>,
    pub(crate) fallbacks: Vec<Recorded>,
    pub(crate) output: String,
    pub(crate) ledger: Ledger,
    /// What the reader measures of the columns of a table.
    pub(crate) columns: Vec<mathml::ColumnFacts>,
}

impl Workspace {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn clear(&mut self) {
        self.tree.clear();
        self.spare.clear();
        self.scratch.clear();
        self.marks.clear();
        self.fallbacks.clear();
        self.output.clear();
        self.ledger.clear();
        self.columns.clear();
    }
}
