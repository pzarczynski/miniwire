use crate::checksum::Checksum;
use crate::error::{DeframeError, Truncated, VerifyError};
use crate::format::Decode;
use crate::framing::{DeframeStatus, Deframer};
use crate::header::Header;

/// Deframed or datagram bytes that have not yet passed checksum verification.
///
/// Intentionally neither `Copy` nor `AsRef<[u8]>` so callers must explicitly transition through
/// [`verify`](Self::verify) or [`skip_verify`](Self::skip_verify) before decoding or relaying.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct UnverifiedFrame<'a> {
    bytes: &'a [u8],
}

impl<'a> UnverifiedFrame<'a> {
    /// Wraps a raw frame slice (typically a received datagram paired with
    /// [`NoFraming`](crate::NoFraming)).
    #[inline]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Returns the raw unverified bytes, including any trailing checksum.
    #[inline]
    #[must_use]
    pub const fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Returns the byte length of the frame.
    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Returns `true` if the frame contains no bytes.
    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Decodes a leading [`Header`] without verifying the frame checksum.
    ///
    /// Useful for cheap fast-path filtering before running a CRC. Peeked bytes are unauthenticated
    /// and may read into the checksum trailer on truncated frames; always call
    /// [`verify`](Self::verify) before trusting them.
    ///
    /// # Errors
    ///
    /// Returns [`H::Error`](Header::Error) if the leading bytes cannot be decoded as `H`.
    #[inline]
    pub fn peek_header<H: Header>(&self) -> Result<H, H::Error> {
        H::decode(self.bytes).map(|(header, _)| header)
    }

    /// Promotes this frame to a [`VerifiedFrame`] without checking or stripping a checksum
    /// trailer.
    ///
    /// Use when no checksum is present on the wire or integrity was already verified by the
    /// transport.
    #[inline]
    pub const fn skip_verify(self) -> VerifiedFrame<'a> {
        VerifiedFrame { bytes: self.bytes }
    }

    /// Verifies the trailing [`C::LEN`](Checksum::LEN)-byte checksum and strips it from the
    /// returned [`VerifiedFrame`].
    ///
    /// # Errors
    ///
    /// Returns [`VerifyError::Truncated`] if the frame is shorter than `C::LEN`, or
    /// [`VerifyError::ChecksumMismatch`] if the trailer does not match.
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

/// Frame bytes whose integrity has been checked via [`UnverifiedFrame::verify`] (or explicitly
/// bypassed via [`UnverifiedFrame::skip_verify`]).
///
/// Implements `Copy` and `AsRef<[u8]>`, allowing a frame or post-header body to be re-headed and
/// relayed through [`Raw`](crate::Raw) without deserializing its payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct VerifiedFrame<'a> {
    bytes: &'a [u8],
}

impl<'a> VerifiedFrame<'a> {
    /// Wraps `bytes` directly as a verified frame.
    #[inline]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Returns the verified frame bytes (with any verified checksum trailer already stripped).
    #[inline]
    #[must_use]
    pub const fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Returns the byte length of the frame.
    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Returns `true` if the frame contains no bytes.
    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Decodes a leading [`Header`] and returns `(header, remaining_frame)`. May be chained for
    /// layered headers.
    ///
    /// # Errors
    ///
    /// Returns [`H::Error`](Header::Error) if the leading bytes cannot be decoded as `H`.
    #[inline]
    pub fn split_header<H: Header>(self) -> Result<(H, Self), H::Error> {
        let (header, rest) = H::decode(self.bytes)?;
        Ok((header, Self { bytes: rest }))
    }

    /// Deserializes the remaining bytes using `format`, allowing zero-copy borrows tied to `'a`.
    ///
    /// # Errors
    ///
    /// Returns [`S::Error`](Decode::Error) if `format` fails to decode `T`.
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

/// Streaming RX deframer backed by a caller-owned buffer `B` (such as `[u8; N]` or `&mut [u8]`).
///
/// `buf` must be large enough to hold the deframed body plus checksum trailer
/// (`MAX_BODY + C::LEN`); wire framing overhead is stripped during deframing.
#[derive(Debug)]
pub struct Decoder<F: Deframer, B> {
    framing: F,
    state:   F::State,
    buf:     B,
}

impl<F: Deframer, B> Decoder<F, B> {
    /// Creates a decoder using `framing` and storage `buf`.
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

    /// Resets internal deframing state, discarding any partial frame or resync state.
    ///
    /// Not needed after [`DeframeError`] for self-resynchronizing deframers like
    /// [`Cobs`](crate::Cobs), but useful after link resets or RX timeouts.
    #[inline]
    pub fn reset(&mut self) {
        self.state = F::INIT;
    }
}

impl<F: Deframer, B: AsRef<[u8]>> Decoder<F, B> {
    /// Returns the maximum deframed frame size (including checksum trailer) this decoder can hold.
    #[inline]
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.buf.as_ref().len()
    }
}

impl<F: Deframer, B: AsMut<[u8]>> Decoder<F, B> {
    /// Feeds bytes from `input` into the deframer, advancing `*input` past consumed bytes.
    ///
    /// Always call in a `while let Some(res) = decoder.next(&mut chunk)` loop until it returns
    /// `None`: a single chunk may contain multiple frames, or an error followed by a valid frame.
    ///
    /// The yielded [`UnverifiedFrame`] borrows the decoder's internal buffer until the next call
    /// to `next`.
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
