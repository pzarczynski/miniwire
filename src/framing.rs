//! Wire framing and deframing traits and built-in implementations ([`Cobs`], [`NoFraming`]).

use crate::error::BufferFull;

/// Incremental single-frame wire encoder returned by [`Framer::begin`].
///
/// Implementors should poison internal state on the first [`BufferFull`] error so subsequent
/// [`encode`](Self::encode) or [`finalize`](Self::finalize) calls cannot emit a truncated frame.
pub trait FrameEncoder {
    /// Encodes `input` bytes into the active frame.
    ///
    /// # Errors
    ///
    /// Returns [`BufferFull`] if the destination slice cannot fit the encoded bytes or the
    /// encoder has already been poisoned by an earlier error.
    fn encode(&mut self, input: &[u8]) -> Result<(), BufferFull>;

    /// Writes any framing trailer/delimiter and returns the total number of wire bytes written.
    ///
    /// # Errors
    ///
    /// Returns [`BufferFull`] if the destination slice cannot fit the framing trailer/delimiter
    /// or the encoder has already been poisoned by an earlier error.
    fn finalize(self) -> Result<usize, BufferFull>;
}

/// Wire framing strategy for encoding byte frames into caller-owned buffers.
pub trait Framer {
    /// Incremental encoder borrowing the framer and destination slice.
    type Encoder<'a>: FrameEncoder
    where
        Self: 'a;

    /// Returns a saturating upper bound on the encoded wire length for `raw_len` unframed bytes.
    #[must_use]
    fn max_encoded_len(&self, raw_len: usize) -> usize;

    /// Begins encoding a single frame into `out`.
    #[must_use]
    fn begin<'a>(&'a self, out: &'a mut [u8]) -> Self::Encoder<'a>;
}

impl<F: Framer + ?Sized> Framer for &F {
    type Encoder<'a>
        = F::Encoder<'a>
    where
        Self: 'a;

    #[inline]
    fn max_encoded_len(&self, raw_len: usize) -> usize {
        (**self).max_encoded_len(raw_len)
    }

    #[inline]
    fn begin<'a>(&'a self, out: &'a mut [u8]) -> Self::Encoder<'a> {
        (**self).begin(out)
    }
}

/// Outcome of a single [`Deframer::decode`] step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub enum DeframeStatus<'a> {
    /// Input was exhausted without completing a frame; feed more bytes.
    NeedMore,
    /// A complete deframed payload (including any checksum trailer).
    Frame(&'a [u8]),
    /// Frame exceeded the caller's RX buffer capacity.
    FrameTooLong,
    /// Wire bytes violated the framing format.
    InvalidFraming,
}

/// Streaming wire deframer used by [`Decoder`](crate::Decoder).
pub trait Deframer {
    /// Per-stream incremental decoder state.
    type State;

    /// Initial state for a fresh or reset stream.
    const INIT: Self::State;

    /// Consumes bytes from `*input`, writing deframed output into `buf`.
    ///
    /// Implementors must advance `*input` past consumed bytes, leave `*input` empty whenever
    /// returning [`DeframeStatus::NeedMore`] (so `while let Some(_) = decoder.next(&mut chunk)`
    /// loops do not drop trailing bytes), reset or transition `state` to a resync state on
    /// completion or error, and never panic even if `buf.len()` shrinks between calls.
    fn decode<'b>(
        &self,
        state: &mut Self::State,
        input: &mut &[u8],
        buf: &'b mut [u8],
    ) -> DeframeStatus<'b>;
}

impl<F: Deframer + ?Sized> Deframer for &F {
    type State = F::State;
    const INIT: Self::State = F::INIT;

    #[inline]
    fn decode<'b>(
        &self,
        state: &mut Self::State,
        input: &mut &[u8],
        buf: &'b mut [u8],
    ) -> DeframeStatus<'b> {
        (**self).decode(state, input, buf)
    }
}

/// Pass-through [`FrameEncoder`] returned by [`NoFraming::begin`].
#[derive(Debug)]
pub struct NoFramingEncoder<'a> {
    out:    &'a mut [u8],
    pos:    usize,
    failed: bool,
}

impl FrameEncoder for NoFramingEncoder<'_> {
    #[inline]
    fn encode(&mut self, input: &[u8]) -> Result<(), BufferFull> {
        if self.failed {
            return Err(BufferFull);
        }
        let Some(end) = self.pos.checked_add(input.len()) else {
            self.failed = true;
            return Err(BufferFull);
        };
        let Some(dst) = self.out.get_mut(self.pos..end) else {
            self.failed = true;
            return Err(BufferFull);
        };
        dst.copy_from_slice(input);
        self.pos = end;
        Ok(())
    }

    #[inline]
    fn finalize(self) -> Result<usize, BufferFull> {
        if self.failed {
            return Err(BufferFull);
        }
        Ok(self.pos)
    }
}

/// Identity [`Framer`] for packetized transports (UDP, radio, CAN-FD) that already provide frame
/// boundaries.
///
/// Deliberately does not implement [`Deframer`]; on RX, pass the received datagram slice directly
/// to [`UnverifiedFrame::new`](crate::UnverifiedFrame::new).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoFraming;

impl NoFraming {
    /// Returns `raw_len` unchanged (no framing overhead).
    #[inline]
    #[must_use]
    pub const fn max_encoded_len(raw_len: usize) -> usize {
        raw_len
    }
}

impl Framer for NoFraming {
    type Encoder<'a> = NoFramingEncoder<'a>;

    #[inline]
    fn max_encoded_len(&self, raw_len: usize) -> usize {
        Self::max_encoded_len(raw_len)
    }

    #[inline]
    fn begin<'a>(&'a self, out: &'a mut [u8]) -> Self::Encoder<'a> {
        NoFramingEncoder { out, pos: 0, failed: false }
    }
}

mod cobs;
pub use cobs::{Cobs, CobsDecodeState, CobsEncoder};
