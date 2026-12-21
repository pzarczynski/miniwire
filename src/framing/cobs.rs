use core::ops::Range;

use super::{DeframeStatus, Deframer, FrameEncoder, Framer};
use crate::error::BufferFull;

const WORD: usize = core::mem::size_of::<usize>();
const SWAR_LO: usize = usize::from_ne_bytes([0x01; WORD]);
const SWAR_HI: usize = usize::from_ne_bytes([0x80; WORD]);

/// Returns non-zero if any byte in `word` is `0x00` (SWAR).
#[inline]
const fn swar_zero(word: usize) -> usize {
    word.wrapping_sub(SWAR_LO) & !word & SWAR_HI
}

/// Finds the first `0x00` byte via safe word-at-a-time SWAR.
#[inline]
fn find_zero(bytes: &[u8]) -> Option<usize> {
    let (chunks, tail) = bytes.as_chunks::<WORD>();
    let mut offset = 0;
    for chunk in chunks {
        let has_zero = swar_zero(usize::from_ne_bytes(*chunk));
        if has_zero != 0 {
            // Prior bytes are all non-zero, so `wrapping_sub(SWAR_LO)` borrows at most into the
            // first zero byte itself.
            #[cfg(target_endian = "little")]
            return Some(offset + (has_zero.trailing_zeros() as usize >> 3));
            #[cfg(not(target_endian = "little"))]
            return chunk.iter().position(|&b| b == 0x00).map(|i| offset + i);
        }
        offset += WORD;
    }
    tail.iter().position(|&b| b == 0x00).map(|i| offset + i)
}

/// Reserves worst-case leading code-byte headroom for zero-shift in-place COBS.
#[inline]
const fn min_in_place_head(out_len: usize) -> usize {
    if out_len < 2 { 2 } else { (out_len - 1).div_ceil(255) }
}

/// `0x00`-delimited COBS framing.
///
/// Emits minimal COBS; accepts both minimal and classic on decode, skips idle `0x00` bytes, and
/// resyncs on the next `0x00` after errors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cobs;

impl Cobs {
    /// Saturating worst-case wire length for `raw_len` bytes, including the trailing `0x00`.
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
    const IN_PLACE_TAIL: usize = 1;

    #[inline]
    fn max_encoded_len(&self, raw_len: usize) -> usize {
        Self::max_encoded_len(raw_len)
    }

    #[inline]
    fn begin<'a>(&'a self, out: &'a mut [u8]) -> Self::Encoder<'a> {
        CobsEncoder { out, code_idx: 0, write_idx: 1, code: 1, failed: false }
    }

    #[inline]
    fn in_place_head(&self, out_len: usize) -> Option<usize> {
        Some(min_in_place_head(out_len))
    }

    #[inline]
    fn finish_in_place(
        &self,
        out: &mut [u8],
        head: usize,
        raw_len: usize,
    ) -> Result<Range<usize>, BufferFull> {
        // Zero-shift minimal COBS: leaves non-zero bytes in place and overwrites `0x00` bytes
        // with code bytes. Only shifts the prefix left by 1 byte on rare >= 255-byte zero-free
        // runs (avoiding `memmove`).
        let min_head = min_in_place_head(out.len());
        let end = head.checked_add(raw_len).ok_or(BufferFull)?;
        if head < min_head || end >= out.len() {
            return Err(BufferFull);
        }

        let mut start = head - 1;
        let mut code_idx = start;
        let mut read = head;
        let mut code = 1u8;

        while read < end {
            if code == 0xFF {
                if start == 0 {
                    return Err(BufferFull);
                }
                for i in start..read {
                    out[i - 1] = out[i];
                }
                out[code_idx - 1] = 0xFF;
                start -= 1;
                code_idx = read - 1;
                code = 1;
            }

            if out[read] == 0x00 {
                out[code_idx] = code;
                code_idx = read;
                code = 1;
                read += 1;
                continue;
            }

            let max_run = usize::from(0xFF - code).min(end - read);
            let run = find_zero(&out[read..read + max_run]).unwrap_or(max_run);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "run <= max_run <= 0xFF - code <= 254"
            )]
            {
                code += run as u8;
            }
            read += run;
        }

        out[code_idx] = code;
        out[end] = 0x00;
        Ok(start..end + 1)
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
                    phase =
                        DecodePhase::Block { remaining: byte - 1, implicit_zero: byte != 0xFF };
                }
                DecodePhase::Discard => {
                    let Some(pos) = rem_input.iter().position(|&b| b == 0x00) else {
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
                    phase =
                        DecodePhase::Block { remaining: byte - 1, implicit_zero: byte != 0xFF };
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
                    let dst_chunk = &mut dst[..limit];

                    // Single-pass word-SWAR copy: constant-size `[u8; WORD]` avoids `memcpy`.
                    let mut i = 0usize;
                    while i + WORD <= limit {
                        let raw: [u8; WORD] = chunk[i..i + WORD].try_into().unwrap();
                        if swar_zero(usize::from_ne_bytes(raw)) != 0 {
                            break;
                        }
                        dst_chunk[i..i + WORD].copy_from_slice(&raw);
                        i += WORD;
                    }

                    let mut bad = None;
                    for (j, (d, &b)) in dst_chunk[i..].iter_mut().zip(&chunk[i..]).enumerate() {
                        if b == 0x00 {
                            bad = Some(i + j);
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
