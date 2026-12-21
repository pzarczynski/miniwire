//! Wire framing and deframing traits and built-in implementations.

use core::ops::Range;

use crate::error::BufferFull;

/// Incremental single-frame encoder returned by [`Framer::begin`].
///
/// Implementors should poison internal state on the first [`BufferFull`] so subsequent calls
/// cannot emit a truncated frame.
pub trait FrameEncoder {
    /// Encodes `input` bytes into the active frame.
    fn encode(&mut self, input: &[u8]) -> Result<(), BufferFull>;

    /// Finalizes the frame and returns the wire byte count written.
    fn finalize(self) -> Result<usize, BufferFull>;
}

/// Wire framing strategy for encoding into caller-owned buffers.
pub trait Framer {
    /// Incremental encoder borrowing the framer and output slice.
    type Encoder<'a>: FrameEncoder
    where
        Self: 'a;

    /// Saturating upper bound on wire length for `raw_len` unframed bytes.
    #[must_use]
    fn max_encoded_len(&self, raw_len: usize) -> usize;

    /// Begins streaming a frame into `out`.
    #[must_use]
    fn begin<'a>(&'a self, out: &'a mut [u8]) -> Self::Encoder<'a>;

    /// Trailing bytes reserved in `out` after the body + checksum for in-place framing.
    const IN_PLACE_TAIL: usize = 0;

    /// Leading bytes to reserve in `out` for in-place framing, or `None` to force streaming.
    ///
    /// Reserve worst-case headroom; buffers smaller than [`max_encoded_len`](Self::max_encoded_len)
    /// may fail with [`BufferFull`] even when the encoded frame would fit.
    #[inline]
    #[must_use]
    fn in_place_head(&self, _out_len: usize) -> Option<usize> {
        None
    }

    /// Frames `out[head..head + raw_len]` in place, returning the wire byte range within `out`.
    #[inline]
    fn finish_in_place(
        &self,
        _out: &mut [u8],
        _head: usize,
        _raw_len: usize,
    ) -> Result<Range<usize>, BufferFull> {
        Err(BufferFull)
    }
}

impl<F: Framer + ?Sized> Framer for &F {
    type Encoder<'a>
        = F::Encoder<'a>
    where
        Self: 'a;

    const IN_PLACE_TAIL: usize = F::IN_PLACE_TAIL;

    #[inline]
    fn max_encoded_len(&self, raw_len: usize) -> usize {
        (**self).max_encoded_len(raw_len)
    }

    #[inline]
    fn begin<'a>(&'a self, out: &'a mut [u8]) -> Self::Encoder<'a> {
        (**self).begin(out)
    }

    #[inline]
    fn in_place_head(&self, out_len: usize) -> Option<usize> {
        (**self).in_place_head(out_len)
    }

    #[inline]
    fn finish_in_place(
        &self,
        out: &mut [u8],
        head: usize,
        raw_len: usize,
    ) -> Result<Range<usize>, BufferFull> {
        (**self).finish_in_place(out, head, raw_len)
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
    /// Per-stream decoder state.
    type State;

    /// Initial or reset state.
    const INIT: Self::State;

    /// Consumes bytes from `*input`, writing deframed output into `buf`.
    ///
    /// Must leave `*input` empty on [`DeframeStatus::NeedMore`] (so `while let Some(_)` loops do
    /// not drop trailing bytes), reset/resync `state` on frame or error, and never panic if
    /// `buf.len()` shrinks between calls.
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

/// Identity [`Framer`] for packetized transports (UDP, radio, CAN-FD).
///
/// Intentionally omits [`Deframer`]; pass received datagrams to
/// [`UnverifiedFrame::new`](crate::UnverifiedFrame::new).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoFraming;

impl NoFraming {
    /// Returns `raw_len` unchanged.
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

    #[inline]
    fn in_place_head(&self, _out_len: usize) -> Option<usize> {
        Some(0)
    }

    #[inline]
    fn finish_in_place(
        &self,
        out: &mut [u8],
        head: usize,
        raw_len: usize,
    ) -> Result<Range<usize>, BufferFull> {
        if head != 0 || raw_len > out.len() {
            return Err(BufferFull);
        }
        Ok(0..raw_len)
    }
}

mod cobs;
pub use cobs::{Cobs, CobsDecodeState, CobsEncoder};
