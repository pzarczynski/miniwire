use core::fmt;

use crate::checksum::{Checksum, ChecksumDigest, NoChecksum};
use crate::error::{BufferFull, EncodeError};
use crate::format::{Encode, SliceWriter, Writer};
use crate::framing::{FrameEncoder, Framer};
use crate::header::Header;

/// Builder passed to [`Encoder::frame`].
///
/// Poisons itself on the first [`BufferFull`] so subsequent writes fail immediately.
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
        header.encode(self)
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
        format.encode(value, self)
    }
}

impl<'a, F: Framer + 'a, C: Checksum + 'a> Writer for FrameWriter<'a, F, C> {
    type Error = BufferFull;

    #[inline]
    fn write(&mut self, bytes: &[u8]) -> Result<(), BufferFull> {
        self.bytes(bytes)
    }
}

#[inline]
fn finalize_in_place<'a, F: Framer, C: Checksum>(
    framing: &F,
    checksum: &C,
    out: &'a mut [u8],
    head: usize,
    body_len: usize,
) -> Result<&'a mut [u8], BufferFull> {
    let body_end = head.checked_add(body_len).ok_or(BufferFull)?;
    let total_len = if C::LEN > 0 {
        let trailer_end = body_end.checked_add(C::LEN).ok_or(BufferFull)?;
        let mut digest = checksum.digest();
        digest.update(out.get(head..body_end).ok_or(BufferFull)?);
        let sum = digest.finalize();
        debug_assert_eq!(sum.as_ref().len(), C::LEN);
        out.get_mut(body_end..trailer_end).ok_or(BufferFull)?.copy_from_slice(sum.as_ref());
        body_len + C::LEN
    } else {
        body_len
    };
    let range = framing.finish_in_place(out, head, total_len)?;
    out.get_mut(range).ok_or(BufferFull)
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

    /// Encodes a multi-part frame into `out`, returning the wire length written.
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

    /// Encodes a single payload into `out`, returning the wire frame slice (see
    /// [`encode_with_header`](Self::encode_with_header) for buffer sizing and layout).
    #[inline]
    pub fn encode<'a, S, T: ?Sized>(
        &self,
        out: &'a mut [u8],
        format: &S,
        value: &T,
    ) -> Result<&'a mut [u8], EncodeError<S::Error>>
    where
        S: Encode<T>,
    {
        self.encode_with_header(out, &(), format, value)
    }

    /// Encodes `header` followed by `value` into `out`, returning the wire frame slice.
    ///
    /// Uses [`Framer::in_place_head`] when available so slice-capable formats avoid scratch
    /// buffers and checksum/framing run in bulk. The returned slice may begin after `out[0]` to
    /// avoid shifting bytes; use [`frame`](Self::frame) for tightly-sized buffers or packing
    /// multiple frames sequentially from index `0`. Size `out` with [`max_len`](Self::max_len). On
    /// error, `out` may contain partial bytes.
    #[inline]
    pub fn encode_with_header<'a, H: Header, S, T: ?Sized>(
        &self,
        out: &'a mut [u8],
        header: &H,
        format: &S,
        value: &T,
    ) -> Result<&'a mut [u8], EncodeError<S::Error>>
    where
        S: Encode<T>,
    {
        if let Some(head) = self.framing.in_place_head(out.len()) {
            let reserve = C::LEN.checked_add(F::IN_PLACE_TAIL).ok_or(BufferFull)?;
            let limit = out.len().checked_sub(reserve).ok_or(BufferFull)?;
            let body_buf = out.get_mut(head..limit).ok_or(BufferFull)?;
            let mut writer = SliceWriter::new(body_buf);
            header.encode(&mut writer)?;
            let header_len = writer.finish()?;
            let payload_buf = body_buf.get_mut(header_len..).ok_or(BufferFull)?;
            let payload_len = format.encode_to_slice(value, payload_buf)?;
            let body_len = header_len.checked_add(payload_len).ok_or(BufferFull)?;
            return Ok(finalize_in_place(&self.framing, &self.checksum, out, head, body_len)?);
        }
        let len = self.frame(out, |w| {
            w.header(header)?;
            w.payload(format, value)
        })?;
        out.get_mut(..len).ok_or(EncodeError::Sink(BufferFull))
    }
}
