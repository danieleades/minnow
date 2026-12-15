//! The size-guarantee trait: [`Bounded`].
//!
//! [`Encodeable`] (the codec tier) says a type can be encoded and decoded;
//! `Bounded` adds the DCCL-style budget guarantee: a static, provable
//! worst-case size for every value of the schema. Splitting the two makes
//! unbounded models (open-ended varints, unbounded sequences, adaptive
//! models) expressible as `Encodeable`-only types, while boundedness — and
//! everything that depends on it, like [`size_report`](Bounded::size_report)
//! and the pre-decode length window on
//! [`decode_bytes`](Encodeable::decode_bytes) — propagates through the type
//! system: a derived schema implements `Bounded` exactly when every field
//! does, so asking an unbounded schema for its budget is a *compile* error,
//! not a runtime `None`.

use crate::{Encodeable, SizeReport, Weight};

/// A type whose encoded size has a finite, statically-known worst case.
///
/// The bit methods describe ideal model costs. Only [`Self::wire_bounds`]
/// accounts for the integer coder. Its default describes one uniform symbol
/// with denominator [`Self::weight`]. Composite or nonuniform implementations
/// must override it to match their actual symbol stream and keep
/// [`Self::report`] consistent. Derived implementations do this automatically.
///
/// A type with no finite worst case simply does not implement this trait —
/// it remains encodeable, but has no budget, no size report, and no
/// length-validated decode.
pub trait Bounded: Encodeable {
    /// The number of distinct values this type can encode under `config` — its
    /// [`Weight`].
    ///
    /// This is the cardinality of the value set: the product of field weights
    /// for structs/arrays, the sum of variant weights for enums/[`Option`], and
    /// the model denominator for leaves. See [`Weight`] for the semiring this
    /// belongs to.
    fn weight(config: &Self::Config) -> Weight;

    /// Guaranteed length window for the actual symbol stream.
    fn wire_bounds(config: &Self::Config) -> crate::WireBounds {
        crate::WireBounds::symbol(1, Self::weight(config).get())
    }

    /// Largest ideal information cost, before interval rounding and
    /// termination.
    fn worst_case_bits(config: &Self::Config) -> f64 {
        Self::weight(config).log2()
    }

    /// Smallest ideal information cost, before interval rounding and
    /// termination.
    fn best_case_bits(config: &Self::Config) -> f64 {
        Self::weight(config).log2()
    }

    /// A [`SizeReport`] tree describing the worst-case encoded size of this
    /// type under `config`.
    ///
    /// The default is an unnamed leaf carrying
    /// [`worst_case_bits`](Bounded::worst_case_bits); containers override it
    /// to expose a per-field / per-variant breakdown.
    fn report(config: &Self::Config) -> SizeReport {
        SizeReport::leaf(Self::worst_case_bits(config), Self::wire_bounds(config))
    }

    /// A [`SizeReport`] describing the worst-case encoded size of this type,
    /// using its [`Default`] configuration.
    ///
    /// This is the capacity-planning entry point: only a schema that is
    /// `Bounded` all the way down has one, so a schema that silently gained
    /// an unbounded field loses this method at *compile* time rather than
    /// reporting a wrong budget.
    #[must_use]
    fn size_report() -> SizeReport
    where
        Self::Config: Default,
    {
        Self::report(&Self::Config::default())
    }
}
