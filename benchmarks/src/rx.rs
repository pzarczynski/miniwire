use miniwire::prelude::*;
use serde::Deserialize;

use crate::cobs;
use crate::fixtures::{CRC_LEN, CRC32, CRC32_T16, LargeBytesMsg, LargeMsg, SmallMsg};

pub type SmallOut = (u16, (u32, i32, u16, usize));
pub type LargeOut = (u16, (u32, usize, usize));

#[inline]
fn miniwire_with_crc<C: Checksum, R>(
    crc: &C,
    wire: &[u8],
    buf: &mut [u8],
    f: impl FnOnce(u16, VerifiedFrame<'_>) -> R,
) -> R {
    let mut decoder = Decoder::new(Cobs, buf);
    let mut input = wire;
    let verified = decoder
        .next(&mut input)
        .expect("wire slice must contain a complete frame")
        .expect("valid COBS frame")
        .verify(crc)
        .expect("valid CRC32");
    let (channel, body) = verified.split_header::<Le<u16>>().expect("valid header");
    f(channel.into_inner(), body)
}

#[inline]
pub fn miniwire_with<R>(
    wire: &[u8],
    buf: &mut [u8],
    f: impl FnOnce(u16, VerifiedFrame<'_>) -> R,
) -> R {
    miniwire_with_crc(&CRC32, wire, buf, f)
}

#[inline]
fn decode_raw_with<'a, T: Deserialize<'a>>(
    raw: &'a [u8],
    checksum: impl FnOnce(&[u8]) -> u32,
) -> (u16, T) {
    let (body, trailer) = raw.split_at(raw.len() - CRC_LEN);
    let expected = u32::from_le_bytes(trailer.try_into().expect("4-byte CRC trailer"));
    assert_eq!(checksum(body), expected, "valid CRC32");
    let (ch, payload) = body.split_at(2);
    let (msg, rest) = postcard::take_from_bytes(payload).expect("valid postcard payload");
    assert!(rest.is_empty(), "unexpected trailing bytes");
    (u16::from_le_bytes([ch[0], ch[1]]), msg)
}

#[inline]
fn crc32(bytes: &[u8]) -> u32 {
    CRC32.0.checksum(bytes)
}

#[inline]
fn crc32_t16(bytes: &[u8]) -> u32 {
    CRC32_T16.0.checksum(bytes)
}

macro_rules! rx_triple {
    ($crc_mw:expr, $crc_raw:expr, $msg:ident, $out:ty; $mw:ident, $naive:ident, $opt:ident) => {
        #[inline]
        pub fn $mw(wire: &[u8], buf: &mut [u8]) -> $out {
            miniwire_with_crc(&$crc_mw, wire, buf, |ch, b| {
                (ch, b.decode::<$msg<'_>, _>(&Postcard).expect("valid postcard").summary())
            })
        }
        #[inline]
        pub fn $naive(wire: &[u8], buf: &mut [u8]) -> $out {
            let len = cobs::decode_cobs_crate(wire, buf);
            let (ch, m): (u16, $msg<'_>) = decode_raw_with(&buf[..len], $crc_raw);
            (ch, m.summary())
        }
        #[inline]
        pub fn $opt(wire: &[u8], buf: &mut [u8]) -> $out {
            let len = cobs::decode_corncobs(wire, buf);
            let (ch, m): (u16, $msg<'_>) = decode_raw_with(&buf[..len], $crc_raw);
            (ch, m.summary())
        }
    };
}

rx_triple!(CRC32, crc32, SmallMsg, SmallOut; small, small_two_pass, small_opt);
rx_triple!(CRC32, crc32, LargeMsg, LargeOut; large, large_two_pass, large_opt);
rx_triple!(
    CRC32, crc32, LargeBytesMsg, LargeOut;
    large_bytes, large_bytes_two_pass, large_bytes_opt
);

rx_triple!(CRC32_T16, crc32_t16, SmallMsg, SmallOut; small_t16, small_two_pass_t16, small_opt_t16);
rx_triple!(CRC32_T16, crc32_t16, LargeMsg, LargeOut; large_t16, large_two_pass_t16, large_opt_t16);
rx_triple!(
    CRC32_T16, crc32_t16, LargeBytesMsg, LargeOut;
    large_bytes_t16, large_bytes_two_pass_t16, large_bytes_opt_t16
);
