use miniwire::prelude::*;
use serde::Deserialize;

use crate::cobs;
use crate::fixtures::{CRC_LEN, CRC32, LargeMsg, SmallMsg};

pub type SmallOut = (u16, (u32, i32, u16, usize));
pub type LargeOut = (u16, (u32, usize, usize));

#[inline]
pub fn miniwire_with<R>(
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
        .verify(&CRC32)
        .expect("valid CRC32");
    let (channel, body) = verified.split_header::<Le<u16>>().expect("valid header");
    f(channel.into_inner(), body)
}

#[inline]
fn decode_raw<'a, T: Deserialize<'a>>(raw: &'a [u8]) -> (u16, T) {
    let (body, trailer) = raw.split_at(raw.len() - CRC_LEN);
    let expected = u32::from_le_bytes(trailer.try_into().expect("4-byte CRC trailer"));
    assert_eq!(CRC32.0.checksum(body), expected, "valid CRC32");
    let (ch, payload) = body.split_at(2);
    let (msg, rest) = postcard::take_from_bytes(payload).expect("valid postcard payload");
    assert!(rest.is_empty(), "unexpected trailing bytes");
    (u16::from_le_bytes([ch[0], ch[1]]), msg)
}

#[inline]
pub fn small(wire: &[u8], buf: &mut [u8]) -> SmallOut {
    miniwire_with(wire, buf, |ch, b| {
        (ch, b.decode::<SmallMsg<'_>, _>(&Postcard).expect("valid postcard").summary())
    })
}

#[inline]
pub fn large(wire: &[u8], buf: &mut [u8]) -> LargeOut {
    miniwire_with(wire, buf, |ch, b| {
        (ch, b.decode::<LargeMsg<'_>, _>(&Postcard).expect("valid postcard").summary())
    })
}

#[inline]
pub fn small_two_pass(wire: &[u8], buf: &mut [u8]) -> SmallOut {
    let len = cobs::decode_cobs_crate(wire, buf);
    let (ch, m): (u16, SmallMsg<'_>) = decode_raw(&buf[..len]);
    (ch, m.summary())
}

#[inline]
pub fn large_two_pass(wire: &[u8], buf: &mut [u8]) -> LargeOut {
    let len = cobs::decode_cobs_crate(wire, buf);
    let (ch, m): (u16, LargeMsg<'_>) = decode_raw(&buf[..len]);
    (ch, m.summary())
}

#[inline]
pub fn small_opt(wire: &[u8], buf: &mut [u8]) -> SmallOut {
    let len = cobs::decode_corncobs(wire, buf);
    let (ch, m): (u16, SmallMsg<'_>) = decode_raw(&buf[..len]);
    (ch, m.summary())
}

#[inline]
pub fn large_opt(wire: &[u8], buf: &mut [u8]) -> LargeOut {
    let len = cobs::decode_corncobs(wire, buf);
    let (ch, m): (u16, LargeMsg<'_>) = decode_raw(&buf[..len]);
    (ch, m.summary())
}
