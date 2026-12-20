//! Bounds for the integer interval coder in arithmetic-coding.
//!
//! Write Q = 2^(precision-2). After normalisation the interval crosses the
//! midpoint and is not contained in the middle half, so Q < R <= 4Q.
//! Each normalisation doubles its width and accounts for one bit (possibly
//! pending). Finishing adds t bits (0 to 2) beyond pending bits. Thus for
//! narrowed widths r and incoming widths R, the final bit count is
//!
//! `t + sum(log2(R/r)) + log2(R_final / (4Q))`.
//!
//! The last term lies in (-2, 0]. The final prefix fits inside the interval,
//! so its width `2^-t` is at most `R_final / (4Q)`. Thus the sum is a lower
//! bound. Track both ends of the sum in fixed point.
//! Independently, k = ceil(log2(d/w)) gives r >= floor(R / 2^k), so
//! floor(log2 r) >= floor(log2 R) - k. Summing this potential over the
//! entire stream bounds normalisations by sum(k). Take the tighter upper
//! bound ONLY at the root: mixing the two potentials mid-stream is unsound.

use crate::{MAX_DENOMINATOR, PRECISION};

const FRAC: u32 = 40;
const UNIT: u128 = 1 << FRAC;

/// Composable bounds on the cost of a sequence of arithmetic symbols.
/// Only convert to bytes once, at the message boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct WireBounds {
    lower: u128,
    upper: u128,
    whole: u128,
    // From a full interval, a unit-width symbol over 2^k choices simply
    // emits its k-bit index and restores the full interval with no pending
    // bits. Stream::finish then writes nothing. Other symbols may leave
    // pending bits, even if their width/denominator ratio is a power of two.
    needs_termination: bool,
}

impl WireBounds {
    /// One symbol with the actual integer interval width and denominator.
    ///
    /// # Panics
    /// Unless 1 <= width <= denominator <= [`crate::MAX_DENOMINATOR`].
    pub fn symbol(width: u128, denominator: u128) -> Self {
        assert!((1..=MAX_DENOMINATOR).contains(&denominator));
        assert!((1..=denominator).contains(&width));
        if width == denominator {
            return Self::default();
        }
        // Subtracting two floored endpoints gives floor(x) or ceil(x),
        // x = R*w/d >= m >= 1. Both r/x and x/r are at most (m+1)/m.
        let m = ((1_u128 << (PRECISION - 2)) * width) / denominator;
        let (dl, dh) = log_bounds(denominator);
        let (wl, wh) = log_bounds(width);
        // For ordinary small alphabets log2(1 + 1/m) < 2/m.
        let margin = if m >= 2 * UNIT {
            1
        } else {
            log_bounds(m + 1).1 - log_bounds(m).0
        };
        Self {
            lower: dl.saturating_sub(wh + margin),
            upper: dh + margin - wl,
            whole: u128::from((denominator.div_ceil(width) - 1).ilog2() + 1),
            needs_termination: width != 1 || !denominator.is_power_of_two(),
        }
    }

    /// Concatenate two fields.
    pub fn then(self, other: Self) -> Self {
        Self {
            lower: self.lower.saturating_add(other.lower),
            upper: self.upper.saturating_add(other.upper),
            whole: self.whole.saturating_add(other.whole),
            needs_termination: self.needs_termination || other.needs_termination,
        }
    }

    /// Allow either of two alternatives, including their discriminants.
    pub fn either(self, other: Self) -> Self {
        Self {
            lower: self.lower.min(other.lower),
            upper: self.upper.max(other.upper),
            whole: self.whole.max(other.whole),
            needs_termination: self.needs_termination || other.needs_termination,
        }
    }

    /// Concatenate a fixed number of copies.
    pub fn repeat(self, n: usize) -> Self {
        Self {
            lower: self.lower.saturating_mul(n as u128),
            upper: self.upper.saturating_mul(n as u128),
            whole: self.whole.saturating_mul(n as u128),
            needs_termination: n != 0 && self.needs_termination,
        }
    }

    /// Lower bound on byte count, including termination and padding.
    #[must_use]
    pub fn min_bytes(self) -> usize {
        bytes(self.lower.div_ceil(UNIT))
    }

    /// Guaranteed upper bound, including termination and padding.
    /// Saturates at the largest addressable byte count.
    #[must_use]
    pub fn max_bytes(self) -> usize {
        let ending = if self.needs_termination { 2 } else { 0 };
        bytes((self.upper / UNIT).min(self.whole) + ending)
    }
}

fn bytes(bits: u128) -> usize {
    usize::try_from(bits.div_ceil(8)).unwrap_or(usize::MAX)
}

// Enclose log2(n) in units of 2^-40 for 1 <= n <= 2^62.
// Extract fractional digits by repeated squaring of a Q63 mantissa.
// Each downward rounding loses < 2^-63 in mantissa, hence < 2^-62 in
// log2. Its contribution to the original log is scaled by 2^-iteration.
// The geometric sum is < 2^-62; the residual fraction is < one unit.
// Two units cover both errors, without relying on platform libm.
fn log_bounds(n: u128) -> (u128, u128) {
    let exponent = n.ilog2();
    let mut digits = u128::from(exponent);
    if n.is_power_of_two() {
        return (digits * UNIT, digits * UNIT);
    }
    let mut x = n << (63 - exponent);
    for _ in 0..FRAC {
        let square = x * x;
        let bit = square >> 127;
        digits = digits * 2 + bit;
        x = square >> (63 + bit);
    }
    (digits, digits + 2)
}
