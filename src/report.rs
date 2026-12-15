//! Ideal model costs for inspection and integer bounds for the wire format.
use std::fmt;

use crate::WireBounds;

/// Maximum extra bits written by arithmetic-coding after accounting for all
/// normalisations, including pending bits. The coder uses zero to two extra
/// bits per message, depending on the final interval.
pub const TERMINATION_BITS: f64 = 2.0;

/// A tree describing ideal costs and worst-case wire bounds.
///
/// Each node names a field or variant (`None` for anonymous/root nodes), the
/// worst-case ideal `bits` it contributes (already aggregated over its
/// subtree), and its `children`. See the module documentation for how the
/// aggregation works and why it is accumulated in `f64` log-space.
///
/// Use [`total_bits`](SizeReport::total_bits) /
/// [`total_bytes`](SizeReport::total_bytes) for the headline figures, or the
/// [`Display`](fmt::Display) impl for an indented per-field breakdown.
#[derive(Debug, Clone, PartialEq)]
pub struct SizeReport {
    /// The field or variant name, or `None` for an anonymous / root node.
    pub name: Option<String>,
    /// The largest ideal bit cost for this node's whole subtree.
    pub bits: f64,
    /// Wire bounds computed independently of the ideal bit estimate.
    pub bounds: WireBounds,
    /// The per-field / per-variant breakdown.
    pub children: Vec<SizeReport>,
}

impl SizeReport {
    /// A leaf carrying a fixed worst-case bit count and no children.
    #[must_use]
    pub fn leaf(bits: f64, bounds: WireBounds) -> Self {
        Self {
            name: None,
            bits,
            bounds,
            children: Vec::new(),
        }
    }

    /// Attach (or replace) this node's name, e.g. when embedding a field's
    /// report under its field name.
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// A product node (struct / tuple / array): its worst-case size is the
    /// **sum** of its children's, matching the weight product rule under
    /// `log₂`.
    #[must_use]
    pub fn product(children: Vec<SizeReport>) -> Self {
        let bits = children.iter().map(SizeReport::total_bits).sum();
        let bounds = children
            .iter()
            .fold(WireBounds::default(), |acc, c| acc.then(c.bounds));
        Self {
            name: None,
            bits,
            bounds,
            children,
        }
    }

    /// A sum node (enum): its worst-case size is the **max** over its variant
    /// children, since exactly one variant is ever encoded.
    #[must_use]
    pub fn sum(children: Vec<SizeReport>) -> Self {
        let bits = children
            .iter()
            .map(SizeReport::total_bits)
            .fold(0.0_f64, f64::max);
        let bounds = children
            .iter()
            .map(|c| c.bounds)
            .reduce(WireBounds::either)
            .unwrap_or_default();
        Self {
            name: None,
            bits,
            bounds,
            children,
        }
    }

    /// A single enum variant node: the discriminant cost plus the payload's
    /// worst-case size, with a `discriminant` leaf and (for non-unit variants)
    /// the payload breakdown as children.
    #[must_use]
    pub fn enum_variant(name: impl Into<String>, discriminant: Self, payload: SizeReport) -> Self {
        let total = discriminant.bits + payload.total_bits();
        let bounds = discriminant.bounds.then(payload.bounds);
        let mut children = vec![discriminant.with_name("discriminant")];
        if payload.bits != 0.0 || !payload.children.is_empty() {
            children.push(payload.with_name("payload"));
        }
        Self {
            name: Some(name.into()),
            bits: total,
            bounds,
            children,
        }
    }

    /// The largest ideal bit cost for this node's subtree.
    #[must_use]
    pub fn total_bits(&self) -> f64 {
        self.bits
    }

    /// An upper bound on encoded bytes, including coder termination.
    ///
    /// Uses integer interval bounds, independently of the floating-point
    /// estimate.
    #[must_use]
    pub fn total_bytes(&self) -> usize {
        self.bounds.max_bytes()
    }

    fn fmt_indented(&self, f: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result {
        for _ in 0..depth {
            write!(f, "  ")?;
        }
        let name = self.name.as_deref().unwrap_or("total");
        if depth == 0 {
            writeln!(
                f,
                "{name}: {:.2} bits ({} bytes)",
                self.total_bits(),
                self.total_bytes()
            )?;
        } else {
            writeln!(f, "{name}: {:.2} bits", self.bits)?;
        }
        for child in &self.children {
            child.fmt_indented(f, depth + 1)?;
        }
        Ok(())
    }
}

impl fmt::Display for SizeReport {
    /// Render an indented per-field breakdown, bits to two decimal places. The
    /// root line also shows the total byte count.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fmt_indented(f, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::{SizeReport, TERMINATION_BITS, WireBounds};

    #[test]
    #[allow(clippy::float_cmp)]
    fn product_sums_children() {
        let report = SizeReport::product(vec![
            SizeReport::leaf(3.0, WireBounds::symbol(1, 8)).with_name("a"),
            SizeReport::leaf(5.0, WireBounds::symbol(1, 32)).with_name("b"),
        ]);
        assert_eq!(report.total_bits(), 8.0);
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn sum_takes_max() {
        let report = SizeReport::sum(vec![
            SizeReport::leaf(3.0, WireBounds::symbol(1, 8)),
            SizeReport::leaf(5.0, WireBounds::symbol(1, 32)),
        ]);
        assert_eq!(report.total_bits(), 5.0);
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn bytes_round_up_with_termination() {
        // The bound allows up to 6 + 2 bits, which fit in one byte.
        assert_eq!(
            SizeReport::leaf(6.0, WireBounds::symbol(1, 64)).total_bytes(),
            1
        );
        // The bound allows up to 7 + 2 bits, so reserve two bytes.
        assert_eq!(
            SizeReport::leaf(7.0, WireBounds::symbol(1, 128)).total_bytes(),
            2
        );
        assert_eq!(TERMINATION_BITS, 2.0);
    }
}
