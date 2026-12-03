//! Scripts: `msub`, `msup`, `msubsup` and `mmultiscripts`, with the
//! `mprescripts` and `none` elements inside them.

use super::{At, Lowering};
use crate::FallbackCode;
use crate::read::mathml::names::Name;
use crate::tree::Kind;

impl Lowering<'_> {
    /// Lowers a script element as a `Script` node. `none` is an empty
    /// row; an `mprescripts` outside `mmultiscripts` is unknown content.
    pub(super) fn script(&mut self, at: At) {
        // The children of a `Script` are the base, then the subscript and
        // the superscript of each pair; `msub` and `msup` lack one.
        let right = Kind::Script {
            right_pairs: 1,
            left_pairs: 0,
        };
        match at.element.name {
            Name::Msub => {
                self.operands_with_empty(at, right, 3, 2);
            }
            Name::Msup => {
                self.operands_with_empty(at, right, 3, 1);
            }
            Name::Msubsup => {
                self.operands(at, right, 3);
            }
            Name::Mmultiscripts => self.multiscripts(at),
            Name::None => {
                self.tree.leaf(Kind::Row);
            }
            _ => self.unknown(at, FallbackCode::UnknownElement),
        }
    }

    /// Lowers `mmultiscripts`: the base, the pairs before `mprescripts`
    /// and the pairs after it. A pair that lacks its second script gets
    /// an empty row, a missing base is an empty row, and a second
    /// `mprescripts` is left out; each records `child-count`.
    fn multiscripts(&mut self, at: At) {
        let document = self.document;
        let is_prescripts = |child: u32| {
            document
                .element(child)
                .is_some_and(|element| element.name == Name::Mprescripts)
        };
        let mut children = document.children(at.id);
        let base = self
            .next_operand(&mut children)
            .filter(|&child| !is_prescripts(child));
        // Without a base, the first operand is the first marker.
        let (mut right, mut left, mut prescripts) = (0_usize, 0_usize, 0_usize);
        let mut counted = document.children(at.id);
        if base.is_some() {
            self.next_operand(&mut counted);
        }
        while let Some(child) = self.next_operand(&mut counted) {
            match is_prescripts(child) {
                true => prescripts += 1,
                false if prescripts == 0 => right += 1,
                false => left += 1,
            }
        }
        let node = self.tree.open(Kind::Script {
            right_pairs: pairs(right),
            left_pairs: pairs(left),
        });
        match base {
            Some(base) => self.operand(base, at.depth + 1),
            None => {
                self.tree.leaf(Kind::Row);
            }
        }
        let mut rest = document.children(at.id);
        if base.is_some() {
            self.next_operand(&mut rest);
        }
        let mut seen_prescripts = false;
        while let Some(child) = self.next_operand(&mut rest) {
            if !is_prescripts(child) {
                self.operand(child, at.depth + 1);
            } else if !seen_prescripts {
                // The right side ends; an odd script gets its pair.
                seen_prescripts = true;
                if right % 2 == 1 {
                    self.tree.leaf(Kind::Row);
                }
            }
        }
        let last = if seen_prescripts { left } else { right };
        if last % 2 == 1 {
            self.tree.leaf(Kind::Row);
        }
        self.tree.close(node);
        if base.is_none() || right % 2 == 1 || left % 2 == 1 || prescripts > 1 {
            self.fallbacks.push(crate::Recorded {
                code: FallbackCode::ChildCount,
                detail: at.element.local_name,
            });
        }
    }
}

/// The number of pairs that `scripts` scripts make.
fn pairs(scripts: usize) -> u32 {
    u32::try_from(scripts.div_ceil(2)).unwrap_or(u32::MAX)
}
