//! Rewriting: ordered rules that normalise the math tree so that writers
//! see one shape for each kind of formula.
//!
//! Each rule reads the whole tree and writes a changed copy into a second
//! tree; the two trees then swap roles for the next rule. A rule does one
//! job, may rely on the rules before it, gives the same tree when applied
//! to its own output, and produces a valid tree.

mod drop_invisible_operators;

use crate::tree::{Texts, Tree};

/// A rule: reads the first tree and writes its rewritten copy into the
/// second, which starts empty.
type Rule = fn(&Tree, &mut Tree, Texts);

/// The rules in the order they run. This list is the only place that
/// states the order.
const RULES: &[Rule] = &[drop_invisible_operators::apply];

/// Applies every rule to `tree`, using `spare` as the second tree.
pub fn rewrite(tree: &mut Tree, spare: &mut Tree, texts: Texts) {
    for rule in RULES {
        spare.clear();
        rule(tree, spare, texts);
        std::mem::swap(tree, spare);
    }
}
