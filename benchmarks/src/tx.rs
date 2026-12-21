use miniwire::prelude::*;
use miniwire::reexports::crc::{Crc, Table};
use serde::Serialize;

use crate::cobs;
use crate::fixtures::{CRC_LEN, CRC32, CRC32_T16, TX_BUF_LEN};

pub const PIPELINE_ENCODER: Encoder<Cobs, &Le<Crc<u32>>> = Encoder::with_checksum(Cobs, &CRC32);
pub const PIPELINE_ENCODER_T16: Encoder<Cobs, &Le<Crc<u32, Table<16>>>> =
    Encoder::with_checksum(Cobs, &CRC32_T16);

#[must_use]
pub fn preencode<T: Serialize>(channel: u16, msg: &T) -> Vec<u8> {
    let mut out = vec![0u8; TX_BUF_LEN];
    let len = miniwire(channel, msg, &mut out);
    out.truncate(len);
    out
}

#[inline]
pub fn miniwire<T: Serialize>(channel: u16, msg: &T, out: &mut [u8]) -> usize {
    PIPELINE_ENCODER
        .encode_with_header(out, &Le(channel), &Postcard, msg)
        .expect("tx buffer must fit pipeline frame")
}

#[inline]
pub fn miniwire_t16<T: Serialize>(channel: u16, msg: &T, out: &mut [u8]) -> usize {
    PIPELINE_ENCODER_T16
        .encode_with_header(out, &Le(channel), &Postcard, msg)
        .expect("tx buffer must fit pipeline frame")
}

#[inline]
fn two_pass_with<T: Serialize>(
    channel: u16,
    msg: &T,
    scratch: &mut [u8],
    out: &mut [u8],
    checksum: impl FnOnce(&[u8]) -> u32,
    encode_cobs: impl FnOnce(&[u8], &mut [u8]) -> usize,
) -> usize {
    scratch[..2].copy_from_slice(&channel.to_le_bytes());
    let payload_len = postcard::to_slice(msg, &mut scratch[2..])
        .expect("scratch buffer must fit postcard payload")
        .len();
    let body_len = 2 + payload_len;
    let crc = checksum(&scratch[..body_len]);
    scratch[body_len..body_len + CRC_LEN].copy_from_slice(&crc.to_le_bytes());
    encode_cobs(&scratch[..body_len + CRC_LEN], out)
}

#[inline]
pub fn two_pass<T: Serialize>(channel: u16, msg: &T, scratch: &mut [u8], out: &mut [u8]) -> usize {
    two_pass_with(channel, msg, scratch, out, |b| CRC32.0.checksum(b), cobs::encode_cobs_crate)
}

#[inline]
pub fn two_pass_t16<T: Serialize>(
    channel: u16,
    msg: &T,
    scratch: &mut [u8],
    out: &mut [u8],
) -> usize {
    two_pass_with(channel, msg, scratch, out, |b| CRC32_T16.0.checksum(b), cobs::encode_cobs_crate)
}

#[inline]
pub fn opt_two_pass_t16<T: Serialize>(
    channel: u16,
    msg: &T,
    scratch: &mut [u8],
    out: &mut [u8],
) -> usize {
    two_pass_with(channel, msg, scratch, out, |b| CRC32_T16.0.checksum(b), cobs::encode_miniwire)
}

struct CobsWriter<'a> {
    out:       &'a mut [u8],
    code_idx:  usize,
    write_idx: usize,
    code:      u8,
}

impl<'a> CobsWriter<'a> {
    #[inline(always)]
    fn new(out: &'a mut [u8]) -> Self {
        Self { out, code_idx: 0, write_idx: 1, code: 1 }
    }

    #[inline(always)]
    fn push(&mut self, byte: u8) {
        if self.code == 0xFF {
            self.code_idx = self.write_idx;
            self.write_idx += 1;
            self.code = 1;
        }
        if byte == 0x00 {
            self.out[self.code_idx] = self.code;
            self.code_idx = self.write_idx;
            self.write_idx += 1;
            self.code = 1;
        } else {
            self.out[self.write_idx] = byte;
            self.write_idx += 1;
            self.code += 1;
            if self.code == 0xFF {
                self.out[self.code_idx] = 0xFF;
            }
        }
    }

    #[inline(always)]
    fn finish(mut self, trailer: [u8; CRC_LEN]) -> usize {
        for b in trailer {
            self.push(b);
        }
        if self.code != 0xFF {
            self.out[self.code_idx] = self.code;
        }
        self.out[self.write_idx] = 0x00;
        self.write_idx + 1
    }
}

/// Hand-tuned single-pass COBS + reflected CRC-32/ISO-HDLC (`Table<1>`) flavor: skips per-byte
/// `algorithm.refin` branching and forces inlining so small frames pay zero call overhead.
struct FusedCobsCrcFlavor<'a> {
    cobs:  CobsWriter<'a>,
    table: &'a [u32; 256],
    crc:   u32,
}

impl<'a> FusedCobsCrcFlavor<'a> {
    #[inline(always)]
    fn new(out: &'a mut [u8]) -> Self {
        Self { cobs: CobsWriter::new(out), table: &CRC32.0.table()[0], crc: !0u32 }
    }

    #[inline(always)]
    fn push_byte(&mut self, byte: u8) {
        self.crc = self.table[((self.crc ^ u32::from(byte)) & 0xFF) as usize] ^ (self.crc >> 8);
        self.cobs.push(byte);
    }

    #[inline(always)]
    fn push_bytes(&mut self, data: &[u8]) {
        for &b in data {
            self.push_byte(b);
        }
    }
}

impl postcard::ser_flavors::Flavor for FusedCobsCrcFlavor<'_> {
    type Output = usize;

    #[inline(always)]
    fn try_push(&mut self, data: u8) -> postcard::Result<()> {
        self.push_byte(data);
        Ok(())
    }

    #[inline(always)]
    fn try_extend(&mut self, data: &[u8]) -> postcard::Result<()> {
        self.push_bytes(data);
        Ok(())
    }

    #[inline(always)]
    fn finalize(self) -> postcard::Result<Self::Output> {
        Ok(self.cobs.finish((!self.crc).to_le_bytes()))
    }
}

#[inline]
pub fn opt_fused<T: Serialize>(channel: u16, msg: &T, out: &mut [u8]) -> usize {
    let mut flavor = FusedCobsCrcFlavor::new(out);
    flavor.push_bytes(&channel.to_le_bytes());
    postcard::serialize_with_flavor(msg, flavor).expect("tx fits")
}
