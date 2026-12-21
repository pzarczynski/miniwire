use crate::checksum::Checksum;
use crate::error::{DeframeError, Truncated, VerifyError};
use crate::format::Decode;
use crate::framing::{DeframeStatus, Deframer};
use crate::header::Header;

/// Unchecked frame bytes.
///
/// Neither `Copy` nor `AsRef<[u8]>` so callers have to go through [`verify`](Self::verify) or
/// [`skip_verify`](Self::skip_verify) first.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct UnverifiedFrame<'a> {
    bytes: &'a [u8],
}

impl<'a> UnverifiedFrame<'a> {
    /// Wraps raw frame bytes (e.g. a datagram paired with [`NoFraming`](crate::NoFraming)).
    #[inline]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Returns the raw bytes, including any trailing checksum.
    #[inline]
    #[must_use]
    pub const fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Returns the byte length.
    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Returns `true` if empty.
    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Decodes a leading [`Header`] before running the checksum.
    ///
    /// Unauthenticated (and may read into the trailer if truncated), so still call
    /// [`verify`](Self::verify) before trusting it.
    #[inline]
    pub fn peek_header<H: Header>(&self) -> Result<H, H::Error> {
        H::decode(self.bytes).map(|(header, _)| header)
    }

    /// Promotes to a [`VerifiedFrame`] without checking or stripping a trailer.
    #[inline]
    pub const fn skip_verify(self) -> VerifiedFrame<'a> {
        VerifiedFrame { bytes: self.bytes }
    }

    /// Verifies and strips the trailing [`C::LEN`](Checksum::LEN)-byte checksum.
    #[inline]
    pub fn verify<C: Checksum>(self, checksum: &C) -> Result<VerifiedFrame<'a>, VerifyError> {
        let check_len = C::LEN;
        if self.bytes.len() < check_len {
            return Err(VerifyError::Truncated(Truncated {
                available: self.bytes.len(),
                needed:    check_len,
            }));
        }
        let (payload, trailer) = self.bytes.split_at(self.bytes.len() - check_len);
        if !checksum.verify(payload, trailer) {
            return Err(VerifyError::ChecksumMismatch);
        }
        Ok(VerifiedFrame { bytes: payload })
    }
}

/// Verified frame bytes (or explicitly skipped via [`UnverifiedFrame::skip_verify`]).
///
/// Implements `Copy` and `AsRef<[u8]>` for zero-copy relay through [`Raw`](crate::Raw).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct VerifiedFrame<'a> {
    bytes: &'a [u8],
}

impl<'a> VerifiedFrame<'a> {
    /// Wraps `bytes` as a verified frame.
    #[inline]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Returns the frame bytes (any verified checksum trailer is already stripped).
    #[inline]
    #[must_use]
    pub const fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Returns the byte length.
    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Returns `true` if empty.
    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Peels a leading [`Header`], returning `(header, remaining_frame)`.
    #[inline]
    pub fn split_header<H: Header>(self) -> Result<(H, Self), H::Error> {
        let (header, rest) = H::decode(self.bytes)?;
        Ok((header, Self { bytes: rest }))
    }

    /// Decodes the remaining bytes with `format`, allowing borrows tied to `'a`.
    #[inline]
    pub fn decode<T, S>(self, format: &S) -> Result<T, S::Error>
    where
        S: Decode<'a, T>,
    {
        format.decode(self.bytes)
    }
}

impl AsRef<[u8]> for VerifiedFrame<'_> {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self.bytes
    }
}

/// Streaming RX deframer backed by a caller-owned buffer `B` (e.g. `[u8; N]` or `&mut [u8]`).
///
/// Size `B` to `MAX_BODY + C::LEN`; wire framing overhead is stripped during deframing.
#[derive(Debug)]
pub struct Decoder<F: Deframer, B> {
    framing: F,
    state:   F::State,
    buf:     B,
}

impl<F: Deframer, B> Decoder<F, B> {
    /// Creates a decoder using `framing` and `buf`.
    #[inline]
    #[must_use]
    pub const fn new(framing: F, buf: B) -> Self {
        Self { framing, state: F::INIT, buf }
    }

    /// Returns a reference to the deframer.
    #[inline]
    #[must_use]
    pub const fn framing(&self) -> &F {
        &self.framing
    }

    /// Consumes the decoder and returns `(framing, buf)`.
    #[inline]
    #[must_use]
    pub fn into_parts(self) -> (F, B) {
        (self.framing, self.buf)
    }

    /// Discards any partial frame or resync state (unnecessary after errors for self-resyncing
    /// deframers like [`Cobs`](crate::Cobs)).
    #[inline]
    pub fn reset(&mut self) {
        self.state = F::INIT;
    }
}

impl<F: Deframer, B: AsRef<[u8]>> Decoder<F, B> {
    /// Returns the RX buffer capacity (including checksum trailer).
    #[inline]
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.buf.as_ref().len()
    }
}

impl<F: Deframer, B: AsMut<[u8]>> Decoder<F, B> {
    /// Feeds bytes from `input`, advancing `*input` past consumed bytes.
    ///
    /// Call in a `while let Some(res) = decoder.next(&mut chunk)` loop: one chunk may yield
    /// multiple frames or an error followed by a valid frame.
    #[must_use]
    pub fn next(&mut self, input: &mut &[u8]) -> Option<Result<UnverifiedFrame<'_>, DeframeError>> {
        let buf = self.buf.as_mut();
        let cap = buf.len();
        match self.framing.decode(&mut self.state, input, buf) {
            DeframeStatus::NeedMore => None,
            DeframeStatus::FrameTooLong => Some(Err(DeframeError::FrameTooLong { capacity: cap })),
            DeframeStatus::InvalidFraming => Some(Err(DeframeError::InvalidFraming)),
            DeframeStatus::Frame(bytes) => Some(Ok(UnverifiedFrame::new(bytes))),
        }
    }
}
