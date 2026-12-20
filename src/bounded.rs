use crate::{Encodeable, SizeReport, Weight};

/// A codec with a finite message size for each configuration.
///
/// Use [`Self::size_report`] to budget a packet. [`Encodeable::decode_bytes`]
/// checks the same byte bounds before reading the message.
///
/// # Implementing a custom model
///
/// The defaults describe one uniform symbol with [`Self::weight`] choices.
/// For a composite or nonuniform model, implement [`Self::wire_bounds`] using
/// the actual symbol widths. Combine successive fields with
/// [`then`](crate::WireBounds::then), alternatives with
/// [`either`](crate::WireBounds::either) and arrays with
/// [`repeat`](crate::WireBounds::repeat). Include the tag in each alternative.
/// If you override [`Self::report`], give it the same bounds.
///
/// The bit methods describe ideal costs. Override them when values have
/// different costs or when their count can exceed [`u128::MAX`].
pub trait Bounded: Encodeable {
    /// Number of choices used for automatic enum weighting. See [`Weight`].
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
    /// Only a schema that is `Bounded` at every level has this method. Adding
    /// an unbounded field therefore causes a compile error instead of an
    /// incorrect budget.
    #[must_use]
    fn size_report() -> SizeReport
    where
        Self::Config: Default,
    {
        Self::report(&Self::Config::default())
    }
}
