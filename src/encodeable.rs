use bitstream_io::{BigEndian, BitRead, BitReader, BitWrite, BitWriter};

use crate::{
    Bounded, DecodeError, EncodeError, PRECISION,
    visitor::{DecodeVisitor, EncodeVisitor},
};

/// Encode and decode a value as part of an arithmetic-coded message.
///
/// Start with [`Self::encode_bytes`] and [`Self::decode_bytes`] for derived
/// types. Use the `_with_config` methods to supply a model at runtime. The
/// encoder and decoder must use the same configuration.
///
/// [`Bounded`] adds size reporting and length checks. For an unbounded type,
/// use [`Self::decode_bytes_unvalidated`] with your own message framing.
pub trait Encodeable {
    /// The type of the configuration used to customise the encoding/decoding.
    type Config;

    /// Encode the value using the provided configuration and
    /// [`EncodeVisitor`].
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError`] if a value lies outside its model's configured
    /// domain (see [`EncodeError::OutOfRange`] and the saturation opt-in
    /// documented there), or if the underlying writer cannot be written to.
    fn encode_with_config<W>(
        &self,
        visitor: &mut EncodeVisitor<W>,
        config: Self::Config,
    ) -> Result<(), EncodeError>
    where
        W: BitWrite;

    /// Decode a value using the provided configuration and [`DecodeVisitor`].
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] if the underlying reader fails or the stream
    /// contains an invalid symbol. Corruption can go undetected.
    fn decode_with_config<R>(
        visitor: &mut DecodeVisitor<R>,
        config: Self::Config,
    ) -> Result<Self, DecodeError>
    where
        R: BitRead,
        Self: Sized;

    /// Encode the value into a [`Vec<u8>`] using the provided configuration.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError`] if a value lies outside its model's configured
    /// domain. Writing to the `Vec<u8>` itself cannot fail.
    fn encode_bytes_with_config(&self, config: Self::Config) -> Result<Vec<u8>, EncodeError> {
        let mut bit_writer = BitWriter::endian(Vec::new(), BigEndian);
        let mut encoder = EncodeVisitor::new(PRECISION, &mut bit_writer);

        self.encode_with_config(&mut encoder, config)?;
        encoder.finish()?;
        bit_writer.byte_align()?;
        bit_writer.flush()?;

        Ok(bit_writer.into_writer())
    }

    /// Encode the value using its [`Default`] configuration and the provided
    /// [`EncodeVisitor`].
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError`] if a value lies outside its model's configured
    /// domain, or if the underlying writer cannot be written to.
    fn encode<W>(&self, visitor: &mut EncodeVisitor<W>) -> Result<(), EncodeError>
    where
        W: BitWrite,
        Self::Config: Default,
    {
        self.encode_with_config(visitor, Self::Config::default())
    }

    /// Encode the value into a [`Vec<u8>`] using its [`Default`]
    /// configuration.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError`] if a value lies outside its model's configured
    /// domain. Writing to the `Vec<u8>` itself cannot fail.
    fn encode_bytes(&self) -> Result<Vec<u8>, EncodeError>
    where
        Self::Config: Default,
    {
        self.encode_bytes_with_config(Self::Config::default())
    }

    /// Decode a value using its [`Default`] configuration and the provided
    /// [`DecodeVisitor`].
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] if the underlying reader fails or the stream
    /// is corrupt. This method never panics, regardless of the input.
    fn decode<R>(visitor: &mut DecodeVisitor<R>) -> Result<Self, DecodeError>
    where
        R: BitRead,
        Self: Sized,
        Self::Config: Default,
    {
        Self::decode_with_config(visitor, Self::Config::default())
    }

    /// Decode a value from a `[u8]` using the provided configuration, with
    /// the input length validated against the schema *before* decoding.
    ///
    /// Reject lengths outside [`Bounded::wire_bounds`]. This catches some
    /// truncations before the decoder can fill missing bits with zeros.
    ///
    /// # Errors
    ///
    /// Returns [`DecodeError::Length`] if the input cannot be a valid encoding
    /// of this schema, [`DecodeError::Io`] if the reader fails, or
    /// [`DecodeError::InvalidSymbol`] if a decoded symbol falls outside its
    /// model. A length-valid but internally corrupt stream may still decode to
    /// `Ok` with a wrong value — see [`decode_bytes`](Encodeable::decode_bytes)
    /// for the residual integrity caveats. This method never panics,
    /// regardless of the input.
    fn decode_bytes_with_config(bytes: &[u8], config: Self::Config) -> Result<Self, DecodeError>
    where
        Self: Sized + Bounded,
    {
        let bounds = Self::wire_bounds(&config);
        let expected = bounds.max_bytes();
        let lower = bounds.min_bytes();
        let actual = bytes.len();
        if actual < lower || actual > expected {
            return Err(DecodeError::Length { expected, actual });
        }

        Self::decode_bytes_unvalidated_with_config(bytes, config)
    }

    /// Decode a value from a `[u8]` using its [`Default`] configuration, with
    /// the input length validated against the schema *before* decoding.
    ///
    /// See
    /// [`decode_bytes_with_config`](Encodeable::decode_bytes_with_config) for
    /// the validation this performs, and why it requires [`Bounded`].
    ///
    /// # Errors
    ///
    /// Returns [`DecodeError::Length`] if the input cannot be a valid
    /// encoding of this schema, or any other [`DecodeError`] the decoder
    /// produces. This method never panics, regardless of the input.
    ///
    /// # Integrity
    ///
    /// The length window rejects some truncated inputs, but arithmetic-coded
    /// streams are not self-delimiting: almost every byte string of a valid
    /// length decodes to *some* value, so a corrupt-but-correctly-sized
    /// stream can decode to `Ok` with a wrong value. Callers that need full
    /// integrity must add outer framing (a checksum) around the encoded
    /// bytes.
    fn decode_bytes(bytes: &[u8]) -> Result<Self, DecodeError>
    where
        Self: Sized + Bounded,
        Self::Config: Default,
    {
        Self::decode_bytes_with_config(bytes, Self::Config::default())
    }

    /// Decode a value from a `[u8]` using the provided configuration,
    /// **without** validating the input length first.
    ///
    /// This is the from-bytes entry point for schemas that do not implement
    /// [`Bounded`] — with no finite worst case there is no length window to
    /// check. Bounded schemas may also call it to opt out of the window.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] if the underlying reader fails or a decoded
    /// symbol falls outside its model. This method never panics, regardless
    /// of the input.
    ///
    /// # Integrity
    ///
    /// Without the length window, truncation is *not* reliably detected: the
    /// decoder treats missing bits as zeros (legitimate streams end in
    /// implicit zero padding), so truncated input may decode to a wrong
    /// value. Callers must add outer framing (an explicit length and/or a
    /// checksum) around the encoded bytes.
    fn decode_bytes_unvalidated_with_config(
        bytes: &[u8],
        config: Self::Config,
    ) -> Result<Self, DecodeError>
    where
        Self: Sized,
    {
        let bit_reader = BitReader::endian(bytes, BigEndian);
        let mut decoder = DecodeVisitor::new(PRECISION, bit_reader);

        Self::decode_with_config(&mut decoder, config)
    }

    /// Decode a value from a `[u8]` using its [`Default`] configuration,
    /// **without** validating the input length first.
    ///
    /// See
    /// [`decode_bytes_unvalidated_with_config`](Encodeable::decode_bytes_unvalidated_with_config)
    /// for when this is appropriate and its integrity caveats.
    ///
    /// # Errors
    ///
    /// Returns a [`DecodeError`] if the underlying reader fails or a decoded
    /// symbol falls outside its model. This method never panics, regardless
    /// of the input.
    fn decode_bytes_unvalidated(bytes: &[u8]) -> Result<Self, DecodeError>
    where
        Self: Sized,
        Self::Config: Default,
    {
        Self::decode_bytes_unvalidated_with_config(bytes, Self::Config::default())
    }
}
