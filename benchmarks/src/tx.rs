use miniwire::prelude::*;
use miniwire::reexports::crc::{Crc, Digest};
use serde::Serialize;

use crate::cobs;
use crate::fixtures::{CRC_LEN, CRC32, TX_BUF_LEN};

pub const PIPELINE_ENCODER: Encoder<Cobs, &Le<Crc<u32>>> = Encoder::with_checksum(Cobs, &CRC32);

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
pub fn two_pass<T: Serialize>(channel: u16, msg: &T, scratch: &mut [u8], out: &mut [u8]) -> usize {
    scratch[..2].copy_from_slice(&channel.to_le_bytes());
    let payload_len = postcard::to_slice(msg, &mut scratch[2..])
        .expect("scratch buffer must fit postcard payload")
        .len();
    let body_len = 2 + payload_len;
    let crc = CRC32.0.checksum(&scratch[..body_len]);
    scratch[body_len..body_len + CRC_LEN].copy_from_slice(&crc.to_le_bytes());
    cobs::encode_cobs_crate(&scratch[..body_len + CRC_LEN], out)
}

struct CobsWriter<'a> {
    out:       &'a mut [u8],
    code_idx:  usize,
    write_idx: usize,
    code:      u8,
}

impl<'a> CobsWriter<'a> {
    #[inline]
    fn new(out: &'a mut [u8]) -> Self {
        Self { out, code_idx: 0, write_idx: 1, code: 1 }
    }

    #[inline]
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

    #[inline]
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

struct FusedCobsCrcFlavor<'a> {
    cobs:   CobsWriter<'a>,
    digest: Digest<'a, u32>,
}

impl<'a> FusedCobsCrcFlavor<'a> {
    #[inline]
    fn new(out: &'a mut [u8]) -> Self {
        Self { cobs: CobsWriter::new(out), digest: CRC32.0.digest() }
    }

    #[inline]
    fn push_bytes(&mut self, data: &[u8]) {
        self.digest.update(data);
        for &b in data {
            self.cobs.push(b);
        }
    }
}

impl postcard::ser_flavors::Flavor for FusedCobsCrcFlavor<'_> {
    type Output = usize;

    #[inline]
    fn try_push(&mut self, data: u8) -> postcard::Result<()> {
        self.digest.update(&[data]);
        self.cobs.push(data);
        Ok(())
    }

    #[inline]
    fn try_extend(&mut self, data: &[u8]) -> postcard::Result<()> {
        self.push_bytes(data);
        Ok(())
    }

    #[inline]
    fn finalize(self) -> postcard::Result<Self::Output> {
        Ok(self.cobs.finish(self.digest.finalize().to_le_bytes()))
    }
}

#[inline]
pub fn opt_fused<T: Serialize>(channel: u16, msg: &T, out: &mut [u8]) -> usize {
    let mut flavor = FusedCobsCrcFlavor::new(out);
    flavor.push_bytes(&channel.to_le_bytes());
    postcard::serialize_with_flavor(msg, flavor).expect("tx fits")
}
