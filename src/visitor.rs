use std::io;

use arithmetic_coding::{decoder, encoder, one_shot};
use bitstream_io::{BitRead, BitWrite};

use crate::DecodeError;

/// A visitor that encodes the fields of a struct into a writer
#[derive(Debug)]
#[allow(clippy::module_name_repetitions)]
pub struct EncodeVisitor<W>
where
    W: BitWrite,
{
    stream: encoder::Stream<u128, W>,
}

impl<W> EncodeVisitor<W>
where
    W: BitWrite,
{
    /// Create a new [`EncodeVisitor`].
    ///
    /// # Panics
    /// Panics if the precision is outside `2..128`.
    pub fn new(precision: u32, writer: W) -> Self {
        Self {
            stream: encoder::Stream::new(writer, precision).expect("valid arithmetic precision"),
        }
    }

    /// Encode a single symbol.
    ///
    /// # Errors
    ///
    /// Returns `InvalidInput` if the model rejects the value or requires a
    /// different precision. Propagates errors from the writer.
    pub fn encode_one<M>(&mut self, model: M, value: &M::Symbol) -> io::Result<()>
    where
        M: one_shot::Model<B = u128>,
    {
        match self.stream.encode_one(model, value) {
            Ok(()) => Ok(()),
            Err(arithmetic_coding::Error::Config(e)) => {
                Err(io::Error::new(io::ErrorKind::InvalidInput, e))
            }
            Err(arithmetic_coding::Error::Io(e)) => Err(e),
            // A model error here would mean the caller asked to encode a
            // symbol the model rejects, which is a programming error rather
            // than an I/O failure. Surface it as invalid data rather than
            // panicking.
            Err(arithmetic_coding::Error::Model(_)) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "attempted to encode a symbol that is invalid for its model",
            )),
        }
    }

    /// Finish the message and recover its writer. Call `byte_align` on the
    /// returned writer to pad the last partial byte before extracting bytes.
    ///
    /// # Errors
    /// Returns an error if the underlying writer fails.
    pub fn finish(self) -> io::Result<W> {
        self.stream.finish()
    }
}

/// A visitor that decodes the fields of a struct from a reader
#[derive(Debug)]
#[allow(clippy::module_name_repetitions)]
pub struct DecodeVisitor<R>
where
    R: BitRead,
{
    stream: decoder::Stream<u128, R>,
}

impl<R> DecodeVisitor<R>
where
    R: BitRead,
{
    /// Create a new [`DecodeVisitor`].
    ///
    /// # Panics
    /// Panics if the precision is outside `2..128`.
    pub fn new(precision: u32, reader: R) -> Self {
        Self {
            stream: decoder::Stream::new(reader, precision).expect("valid arithmetic precision"),
        }
    }

    /// Decode a single symbol.
    ///
    /// # Errors
    ///
    /// Returns [`DecodeError::Io`] if the reader fails or the model is
    /// incompatible with the stream precision.
    ///
    /// Note that a truncated stream does *not* reliably produce an error: the
    /// decoder treats missing bits as zeros (legitimate streams end in
    /// implicit zero padding), so truncated input may decode to a wrong value.
    /// Integrity requires outer framing; see
    /// [`Encodeable::decode_bytes`](crate::Encodeable::decode_bytes).
    pub fn decode_one<M>(&mut self, model: M) -> Result<M::Symbol, DecodeError>
    where
        M: one_shot::Model<B = u128>,
    {
        self.stream.decode_one(model).map_err(|error| match error {
            arithmetic_coding::Error::Io(e) => DecodeError::Io(e),
            arithmetic_coding::Error::Config(e) => {
                DecodeError::Io(io::Error::new(io::ErrorKind::InvalidInput, e))
            }
            arithmetic_coding::Error::Model(never) => match never {},
        })
    }
}
