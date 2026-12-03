//! Fractions: `mfrac`.

use super::{At, Lowering};
use crate::read::mathml::names::Attr;
use crate::tree::{FractionLine, Kind};

impl Lowering<'_> {
    /// Lowers an `mfrac` as a `Fraction` of its numerator and
    /// denominator. A zero `linethickness` gives a fraction without a
    /// line; `bevelled` and the other settings are dropped.
    pub(super) fn fraction(&mut self, at: At) {
        let line = match self
            .document
            .attribute(at.element, Attr::LineThickness, self.texts())
        {
            Some(thickness) if is_zero(thickness) => FractionLine::None,
            _ => FractionLine::Normal,
        };
        self.operands(at, Kind::Fraction { line }, 2);
    }
}

/// Whether a MathML length is zero in any unit: a number made of zeros,
/// then letters or `%`.
fn is_zero(length: &str) -> bool {
    let length = length.trim();
    let length = length.strip_prefix(['+', '-']).unwrap_or(length);
    let end = length
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(length.len());
    let (number, unit) = length.split_at_checked(end).unwrap_or((length, ""));
    number.bytes().any(|b| b == b'0')
        && number.bytes().all(|b| b == b'0' || b == b'.')
        && number.bytes().filter(|&b| b == b'.').count() <= 1
        && unit.chars().all(|c| c.is_ascii_alphabetic() || c == '%')
}

#[cfg(test)]
mod tests {
    use super::is_zero;

    #[test]
    fn zero_in_any_unit() {
        for zero in ["0", "0px", " 0.0em ", "-0", "+00pt", ".0", "0%", "0."] {
            assert!(is_zero(zero), "{zero}");
        }
        for other in [
            "", "1", "0.5", "thin", "medium", "0 5", "0,0", "..0", "-", ".",
        ] {
            assert!(!is_zero(other), "{other}");
        }
    }
}
