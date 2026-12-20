use core::fmt;

use crate::checksum::{Checksum, ChecksumDigest, NoChecksum};
use crate::error::{BufferFull, EncodeError};
use crate::format::Encode;
use crate::framing::{FrameEncoder, Framer};
use crate::header::Header;

/// Single-pass builder passed to [`Encoder::frame`].
///
/// Bytes written via [`bytes`](Self::bytes), [`header`](Self::header), and
/// [`payload`](Self::payload) are streamed in order into both the active [`FrameEncoder`] and
/// [`ChecksumDigest`]. After the first [`BufferFull`] error, the writer is poisoned and all
/// subsequent writes fail with [`BufferFull`].
pub struct FrameWriter<'a, F: Framer + 'a, C: Checksum + 'a> {
    encoder: F::Encoder<'a>,
    digest:  C::Digest<'a>,
    failed:  bool,
}

impl<'a, F, C> fmt::Debug for FrameWriter<'a, F, C>
where
    F: Framer + 'a,
    C: Checksum + 'a,
    F::Encoder<'a>: fmt::Debug,
    C::Digest<'a>: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrameWriter")
            .field("encoder", &self.encoder)
            .field("digest", &self.digest)
            .field("failed", &self.failed)
            .finish()
    }
}

impl<'a, F: Framer + 'a, C: Checksum + 'a> FrameWriter<'a, F, C> {
    /// Streams raw `bytes` into the frame and checksum digest.
    ///
    /// # Errors
    ///
    /// Returns [`BufferFull`] if the output buffer overflows or the writer is already poisoned.
    #[inline]
    pub fn bytes(&mut self, bytes: &[u8]) -> Result<(), BufferFull> {
        if self.failed {
            return Err(BufferFull);
        }
        if let Err(err) = self.encoder.encode(bytes) {
            self.failed = true;
            return Err(err);
        }
        self.digest.update(bytes);
        Ok(())
    }

    /// Encodes a [`Header`] into the frame.
    ///
    /// # Errors
    ///
    /// Returns [`BufferFull`] if the output buffer overflows or the writer is already poisoned.
    #[inline]
    pub fn header<H: Header>(&mut self, header: &H) -> Result<(), BufferFull> {
        header.encode(|bytes| self.bytes(bytes))
    }

    /// Serializes `value` using `format` directly into the frame.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError::Sink`] if the output buffer overflows or the writer is already
    /// poisoned, or [`EncodeError::Format`] if `format` fails to serialize `value`.
    #[inline]
    pub fn payload<S, T: ?Sized>(
        &mut self,
        format: &S,
        value: &T,
    ) -> Result<(), EncodeError<S::Error>>
    where
        S: Encode<T>,
    {
        format.encode(value, |bytes| self.bytes(bytes))
    }
}

/// Stateless TX pipeline combining a [`Framer`] and a [`Checksum`].
///
/// All encoding methods write directly into caller-owned buffers in a single pass with no
/// intermediate allocation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Encoder<F, C = NoChecksum> {
    framing:  F,
    checksum: C,
}

impl<F> Encoder<F, NoChecksum> {
    /// Creates an encoder with `framing` and [`NoChecksum`].
    #[inline]
    #[must_use]
    pub const fn new(framing: F) -> Self {
        Self { framing, checksum: NoChecksum }
    }
}

impl<F, C> Encoder<F, C> {
    /// Creates an encoder with `framing` and `checksum`.
    #[inline]
    #[must_use]
    pub const fn with_checksum(framing: F, checksum: C) -> Self {
        Self { framing, checksum }
    }

    /// Returns a reference to the framing strategy.
    #[inline]
    #[must_use]
    pub const fn framing(&self) -> &F {
        &self.framing
    }

    /// Returns a reference to the checksum strategy.
    #[inline]
    #[must_use]
    pub const fn checksum(&self) -> &C {
        &self.checksum
    }

    /// Consumes the encoder and returns `(framing, checksum)`.
    #[inline]
    #[must_use]
    pub fn into_parts(self) -> (F, C) {
        (self.framing, self.checksum)
    }
}

impl<F: Framer, C: Checksum> Encoder<F, C> {
    /// Returns the worst-case wire length for a frame with `body_len` unframed body bytes
    /// (excluding the checksum trailer, which is added automatically).
    ///
    /// Saturates on overflow. For compile-time array sizing, combine the concrete framer's `const`
    /// helper (e.g. [`Cobs::max_encoded_len`](crate::Cobs::max_encoded_len)) with
    /// [`C::LEN`](Checksum::LEN).
    #[inline]
    #[must_use]
    pub fn max_len(&self, body_len: usize) -> usize {
        self.framing.max_encoded_len(body_len.saturating_add(C::LEN))
    }

    /// Encodes a multi-part frame into `out` in a single pass, returning the number of wire bytes
    /// written.
    ///
    /// The `write` closure appends headers, raw slices, and formatted payloads in wire order,
    /// after which the checksum trailer (if [`C::LEN`](Checksum::LEN) > 0) and framing delimiter
    /// are finalized into `out`.
    ///
    /// # Errors
    ///
    /// Returns any error produced by `write`, or `BufferFull.into()` if `out` overflows (including
    /// when `write` ignored an earlier [`BufferFull`]). On any error, `out` may contain partial
    /// bytes and must not be transmitted.
    ///
    /// # Examples
    ///
    /// ```
    /// use miniwire::prelude::*;
    ///
    /// let encoder = Encoder::new(Cobs);
    /// let mut out = [0u8; 32];
    /// let len = encoder
    ///     .frame(&mut out, |w| {
    ///         w.header(&0xAAu8)?;
    ///         w.header(&Le(7u16))?;
    ///         w.bytes(b"ping")
    ///     })
    ///     .unwrap();
    /// assert!(len <= encoder.max_len(1 + 2 + 4));
    /// ```
    #[inline]
    pub fn frame<E, W>(&self, out: &mut [u8], write: W) -> Result<usize, E>
    where
        E: From<BufferFull>,
        W: FnOnce(&mut FrameWriter<'_, F, C>) -> Result<(), E>,
    {
        let mut writer = FrameWriter {
            encoder: self.framing.begin(out),
            digest:  self.checksum.digest(),
            failed:  false,
        };
        write(&mut writer)?;
        if writer.failed {
            return Err(BufferFull.into());
        }
        let sum = writer.digest.finalize();
        debug_assert_eq!(sum.as_ref().len(), C::LEN);
        if C::LEN > 0 {
            writer.encoder.encode(sum.as_ref())?;
        }
        Ok(writer.encoder.finalize()?)
    }

    /// Shorthand for [`frame`](Self::frame) with a single formatted payload.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError::Sink`] if `out` overflows, or [`EncodeError::Format`] if `format`
    /// fails to serialize `value`. On error, `out` may contain partial bytes and must not be
    /// transmitted.
    #[inline]
    pub fn encode<S, T: ?Sized>(
        &self,
        out: &mut [u8],
        format: &S,
        value: &T,
    ) -> Result<usize, EncodeError<S::Error>>
    where
        S: Encode<T>,
    {
        self.frame(out, |w| w.payload(format, value))
    }

    /// Shorthand for [`frame`](Self::frame) with one header followed by a formatted payload.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError::Sink`] if `out` overflows, or [`EncodeError::Format`] if `format`
    /// fails to serialize `value`. On error, `out` may contain partial bytes and must not be
    /// transmitted.
    #[inline]
    pub fn encode_with_header<H: Header, S, T: ?Sized>(
        &self,
        out: &mut [u8],
        header: &H,
        format: &S,
        value: &T,
    ) -> Result<usize, EncodeError<S::Error>>
    where
        S: Encode<T>,
    {
        self.frame(out, |w| {
            w.header(header)?;
            w.payload(format, value)
        })
    }
}
