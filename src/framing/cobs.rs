use super::{DeframeStatus, Deframer, FrameEncoder, Framer};
use crate::error::BufferFull;

/// Finds the index of the first `0x00` byte using safe word-at-a-time (SWAR) scanning.
#[inline]
fn find_zero(bytes: &[u8]) -> Option<usize> {
    const WORD: usize = core::mem::size_of::<usize>();
    const LO: usize = usize::from_ne_bytes([0x01; WORD]);
    const HI: usize = usize::from_ne_bytes([0x80; WORD]);

    let (chunks, tail) = bytes.as_chunks::<WORD>();
    let mut offset = 0;
    for chunk in chunks {
        let word = usize::from_ne_bytes(*chunk);
        let has_zero = word.wrapping_sub(LO) & !word & HI;
        if has_zero != 0 {
            // Note: on the first zero byte in a word, lower bytes are all non-zero so
            // `word.wrapping_sub(LO)` only borrows into the zero byte itself (never past it).
            #[cfg(target_endian = "little")]
            return Some(offset + (has_zero.trailing_zeros() as usize >> 3));
            #[cfg(not(target_endian = "little"))]
            return chunk.iter().position(|&b| b == 0x00).map(|i| offset + i);
        }
        offset += WORD;
    }
    tail.iter().position(|&b| b == 0x00).map(|i| offset + i)
}

/// Consistent Overhead Byte Stuffing ([`Framer`] + [`Deframer`]) delimited by `0x00`.
///
/// - **Encoding**: emits minimal COBS (omits the redundant trailing `0x01` after a `0xFF` block;
///   an empty frame encodes as `[0x01, 0x00]`). `0x00` never appears inside the encoded body.
/// - **Decoding**: accepts both minimal and classic COBS, skips idle leading `0x00` bytes between
///   frames, and automatically resynchronizes on the next `0x00` delimiter after
///   [`DeframeStatus::FrameTooLong`] or [`DeframeStatus::InvalidFraming`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cobs;

impl Cobs {
    /// Returns the worst-case COBS wire length (including the trailing `0x00` delimiter) for
    /// `raw_len` unframed bytes, saturating on overflow.
    #[inline]
    #[must_use]
    pub const fn max_encoded_len(raw_len: usize) -> usize {
        if raw_len == 0 {
            return 2;
        }
        raw_len.saturating_add(raw_len.div_ceil(254)).saturating_add(1)
    }
}

/// Streaming [`FrameEncoder`] returned by [`Cobs::begin`].
#[derive(Debug)]
pub struct CobsEncoder<'a> {
    out:       &'a mut [u8],
    code_idx:  usize,
    write_idx: usize,
    code:      u8,
    failed:    bool,
}

impl FrameEncoder for CobsEncoder<'_> {
    #[inline]
    fn encode(&mut self, mut input: &[u8]) -> Result<(), BufferFull> {
        if self.failed {
            return Err(BufferFull);
        }

        while !input.is_empty() {
            if self.code == 0xFF {
                self.code_idx = self.write_idx;
                self.write_idx += 1;
                self.code = 1;
            }

            if input[0] == 0x00 {
                let Some(code_slot) = self.out.get_mut(self.code_idx) else {
                    self.failed = true;
                    return Err(BufferFull);
                };
                *code_slot = self.code;
                self.code_idx = self.write_idx;
                self.write_idx += 1;
                self.code = 1;
                input = &input[1..];
                continue;
            }

            let max_run = usize::from(0xFF - self.code).min(input.len());
            let run = find_zero(&input[..max_run]).unwrap_or(max_run);
            let Some(end) = self.write_idx.checked_add(run) else {
                self.failed = true;
                return Err(BufferFull);
            };
            let Some(dst) = self.out.get_mut(self.write_idx..end) else {
                self.failed = true;
                return Err(BufferFull);
            };
            dst.copy_from_slice(&input[..run]);
            self.write_idx = end;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "run <= max_run <= 0xFF - self.code <= 254"
            )]
            {
                self.code += run as u8;
            }
            input = &input[run..];

            if self.code == 0xFF {
                let Some(code_slot) = self.out.get_mut(self.code_idx) else {
                    self.failed = true;
                    return Err(BufferFull);
                };
                *code_slot = 0xFF;
            }
        }

        Ok(())
    }

    #[inline]
    fn finalize(self) -> Result<usize, BufferFull> {
        if self.failed {
            return Err(BufferFull);
        }
        if self.code != 0xFF {
            *self.out.get_mut(self.code_idx).ok_or(BufferFull)? = self.code;
        }
        *self.out.get_mut(self.write_idx).ok_or(BufferFull)? = 0x00;
        Ok(self.write_idx + 1)
    }
}

impl Framer for Cobs {
    type Encoder<'a> = CobsEncoder<'a>;

    #[inline]
    fn max_encoded_len(&self, raw_len: usize) -> usize {
        Self::max_encoded_len(raw_len)
    }

    #[inline]
    fn begin<'a>(&'a self, out: &'a mut [u8]) -> Self::Encoder<'a> {
        CobsEncoder { out, code_idx: 0, write_idx: 1, code: 1, failed: false }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum DecodePhase {
    #[default]
    Idle,
    Block {
        remaining:     u8,
        implicit_zero: bool,
    },
    Discard,
}

/// Incremental deframing state for [`Cobs`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CobsDecodeState {
    phase: DecodePhase,
    len:   usize,
}

impl Deframer for Cobs {
    type State = CobsDecodeState;
    const INIT: Self::State = CobsDecodeState { phase: DecodePhase::Idle, len: 0 };

    fn decode<'b>(
        &self,
        state: &mut Self::State,
        input: &mut &[u8],
        buf: &'b mut [u8],
    ) -> DeframeStatus<'b> {
        let mut phase = state.phase;
        let mut len = state.len;
        let mut rem_input = *input;

        let status = loop {
            match phase {
                DecodePhase::Idle => {
                    let Some(pos) = rem_input.iter().position(|&b| b != 0x00) else {
                        rem_input = &[];
                        break DeframeStatus::NeedMore;
                    };
                    let byte = rem_input[pos];
                    rem_input = &rem_input[pos + 1..];
                    phase = DecodePhase::Block { remaining: byte - 1, implicit_zero: byte != 0xFF };
                }
                DecodePhase::Discard => {
                    let Some(pos) = find_zero(rem_input) else {
                        rem_input = &[];
                        break DeframeStatus::NeedMore;
                    };
                    rem_input = &rem_input[pos + 1..];
                    phase = DecodePhase::Idle;
                    len = 0;
                }
                DecodePhase::Block { remaining: 0, implicit_zero } => {
                    let Some((&byte, rest)) = rem_input.split_first() else {
                        break DeframeStatus::NeedMore;
                    };
                    rem_input = rest;
                    if byte == 0x00 {
                        let frame_len = len;
                        len = 0;
                        phase = DecodePhase::Idle;
                        break match buf.get(..frame_len) {
                            Some(frame) => DeframeStatus::Frame(frame),
                            None => DeframeStatus::FrameTooLong,
                        };
                    }
                    if implicit_zero {
                        if let Some(slot) = buf.get_mut(len) {
                            *slot = 0x00;
                            len += 1;
                        } else {
                            phase = DecodePhase::Discard;
                            len = 0;
                            break DeframeStatus::FrameTooLong;
                        }
                    }
                    phase = DecodePhase::Block { remaining: byte - 1, implicit_zero: byte != 0xFF };
                }
                DecodePhase::Block { remaining, implicit_zero } => {
                    let Some((&first, rest)) = rem_input.split_first() else {
                        break DeframeStatus::NeedMore;
                    };
                    let dst = buf.get_mut(len..).unwrap_or(&mut []);
                    if dst.is_empty() {
                        rem_input = rest;
                        if first == 0x00 {
                            phase = DecodePhase::Idle;
                            len = 0;
                            break DeframeStatus::InvalidFraming;
                        }
                        phase = DecodePhase::Discard;
                        len = 0;
                        break DeframeStatus::FrameTooLong;
                    }

                    let limit = usize::from(remaining).min(rem_input.len()).min(dst.len());
                    let chunk = &rem_input[..limit];
                    if limit < core::mem::size_of::<usize>() {
                        let mut bad = None;
                        for (i, (d, &b)) in dst[..limit].iter_mut().zip(chunk).enumerate() {
                            if b == 0x00 {
                                bad = Some(i);
                                break;
                            }
                            *d = b;
                        }
                        if let Some(zero_pos) = bad {
                            rem_input = &rem_input[zero_pos + 1..];
                            phase = DecodePhase::Idle;
                            len = 0;
                            break DeframeStatus::InvalidFraming;
                        }
                    } else {
                        if let Some(zero_pos) = find_zero(chunk) {
                            rem_input = &rem_input[zero_pos + 1..];
                            phase = DecodePhase::Idle;
                            len = 0;
                            break DeframeStatus::InvalidFraming;
                        }
                        dst[..limit].copy_from_slice(chunk);
                    }
                    len += limit;
                    rem_input = &rem_input[limit..];
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "limit <= usize::from(remaining) <= u8::MAX"
                    )]
                    let next_remaining = remaining - limit as u8;
                    phase = DecodePhase::Block { remaining: next_remaining, implicit_zero };
                }
            }
        };

        state.phase = phase;
        state.len = len;
        *input = rem_input;
        status
    }
}
