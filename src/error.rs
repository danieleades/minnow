//! Error types produced while encoding and decoding.

/// An error that can occur while decoding a value from a stream of bits.
///
/// A truncated or corrupt message may still decode successfully. See
/// [`Encodeable::decode_bytes`](crate::Encodeable::decode_bytes).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DecodeError {
    /// The underlying reader could not be read from.
    #[error("i/o error while decoding: {0}")]
    Io(#[from] std::io::Error),

    /// The stream decoded to a symbol outside the range of valid symbols for
    /// the type being decoded.
    ///
    /// This indicates the input is corrupt (for example, a discriminant that
    /// does not correspond to any enum variant).
    #[error("decoded an out-of-range symbol ({symbol}); the input stream is corrupt")]
    InvalidSymbol {
        /// The offending symbol value.
        symbol: u128,
    },

    /// The input length is impossible for the schema.
    ///
    /// The integer coder bounds exclude impossible lengths. A truncated
    /// stream can still fall inside the window and decode successfully.
    #[error("input length of {actual} bytes is outside the schema bounds (maximum {expected})")]
    Length {
        /// The maximum number of bytes a value of this schema can occupy
        /// ([`SizeReport::total_bytes`](crate::SizeReport::total_bytes)).
        expected: usize,
        /// The number of bytes actually supplied.
        actual: usize,
    },

    /// The decoded byte sequence for a [`String`] field was not valid UTF-8.
    ///
    /// [`String`]'s wire format (see [`crate::StringModel`]) is a bounded
    /// sequence of raw bytes; any byte value round-trips, but not every byte
    /// sequence is valid UTF-8. A corrupt or malicious stream can decode to a
    /// byte sequence that isn't, which this variant reports rather than
    /// panicking on the `unwrap` a naive implementation might reach for.
    #[error("decoded bytes are not valid UTF-8: {0}")]
    InvalidUtf8(#[from] std::string::FromUtf8Error),
}

/// An error that can occur while encoding a value.
///
/// Numeric models round to the configured precision. Values outside their
/// range cause an error unless you enable [`FloatModel::clamping`](crate::FloatModel::clamping)
/// or [`IntModel::clamping`](crate::IntModel::clamping).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EncodeError {
    /// The value lies outside the model's configured `min..=max` range, and
    /// the model has not opted into clamping.
    #[error("value {value} is outside the configured range {min}..={max}")]
    OutOfRange {
        /// The offending value.
        value: String,
        /// The model's lower bound.
        min: String,
        /// The model's upper bound.
        max: String,
    },

    /// The value is NaN or infinite, which no bounded model can represent.
    ///
    /// Clamping does not apply: there is no nearest representable value to
    /// a NaN, so this is an error even in saturating mode.
    #[error("value {value} is not finite")]
    NonFinite {
        /// The offending value.
        value: String,
    },

    /// A sequence has more elements than the model's configured `max_len`.
    ///
    /// Sequences have no clamping mode: truncation would silently drop
    /// elements, which is not a nearest-value projection.
    #[error("sequence of {len} elements exceeds the configured maximum length ({max_len})")]
    TooLong {
        /// The number of elements in the sequence.
        len: usize,
        /// The model's maximum length.
        max_len: u32,
    },

    /// The underlying writer could not be written to.
    #[error("i/o error while encoding: {0}")]
    Io(#[from] std::io::Error),
}
