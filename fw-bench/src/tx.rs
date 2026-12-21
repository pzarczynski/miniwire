use miniwire::prelude::*;
use serde::Serialize;

#[cfg(feature = "tx-naive")]
use crate::fixtures::CRC_LEN;
use crate::fixtures::CRC32;

#[inline]
pub fn in_place<T: Serialize>(channel: u16, msg: &T, out: &mut [u8]) -> usize {
    Encoder::with_checksum(Cobs, &CRC32)
        .encode_with_header(out, &Le(channel), &Postcard, msg)
        .map_or(0, |w| w.len())
}

#[inline]
pub fn stream<T: Serialize>(channel: u16, msg: &T, out: &mut [u8]) -> usize {
    Encoder::with_checksum(Cobs, &CRC32)
        .frame(out, |w| {
            w.header(&Le(channel))?;
            w.payload(&Postcard, msg)
        })
        .unwrap_or(0)
}

#[cfg(feature = "tx-naive")]
#[inline]
pub fn naive<T: Serialize>(channel: u16, msg: &T, scratch: &mut [u8], out: &mut [u8]) -> usize {
    if scratch.len() < 2 + CRC_LEN {
        return 0;
    }
    scratch[..2].copy_from_slice(&channel.to_le_bytes());
    let Ok(written) = ::postcard::to_slice(msg, &mut scratch[2..]) else {
        return 0;
    };
    let body_len = 2 + written.len();
    if scratch.len() < body_len + CRC_LEN {
        return 0;
    }
    let crc = CRC32.0.checksum(&scratch[..body_len]);
    scratch[body_len..body_len + CRC_LEN].copy_from_slice(&crc.to_le_bytes());
    let len = ::cobs::encode(&scratch[..body_len + CRC_LEN], out);
    if len < out.len() {
        out[len] = 0x00;
        len + 1
    } else {
        0
    }
}
