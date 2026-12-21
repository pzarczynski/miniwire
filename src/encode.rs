use core::fmt;

use crate::checksum::{Checksum, ChecksumDigest, NoChecksum};
use crate::error::{BufferFull, EncodeError};
use crate::format::Encode;
use crate::framing::{FrameEncoder, Framer};
use crate::header::Header;

/// Builder passed to [`Encoder::frame`].
///
/// Streams bytes into both the [`FrameEncoder`] and [`ChecksumDigest`]. Poisons itself on the
/// first [`BufferFull`] so subsequent writes fail immediately.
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

    /// Encodes `header` into the frame.
    #[inline]
    pub fn header<H: Header>(&mut self, header: &H) -> Result<(), BufferFull> {
        header.encode(|bytes| self.bytes(bytes))
    }

    /// Serializes `value` using `format` into the frame.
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Encoder<F, C = NoChecksum> {
    framing:  F,
    checksum: C,
}

impl<F> Encoder<F, NoChecksum> {
    /// Creates an encoder with [`NoChecksum`].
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

    /// Returns a reference to the framer.
    #[inline]
    #[must_use]
    pub const fn framing(&self) -> &F {
        &self.framing
    }

    /// Returns a reference to the checksum.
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
    /// Saturating worst-case wire length for `body_len` unframed bytes (checksum added
    /// automatically).
    #[inline]
    #[must_use]
    pub fn max_len(&self, body_len: usize) -> usize {
        self.framing.max_encoded_len(body_len.saturating_add(C::LEN))
    }

    /// Encodes a multi-part frame into `out` in a single pass, returning the wire length written.
    ///
    /// On error, `out` may contain partial bytes and must not be transmitted.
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
