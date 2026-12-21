use miniwire::prelude::*;
#[cfg(any(feature = "rx-naive", feature = "rx-corncobs"))]
use serde::Deserialize;

#[cfg(not(any(feature = "rx-naive", feature = "rx-corncobs")))]
use crate::fixtures::CRC32;
#[cfg(any(feature = "rx-naive", feature = "rx-corncobs"))]
use crate::fixtures::{CRC_LEN, CRC32};

#[inline]
pub fn miniwire<R>(
    wire: &[u8],
    buf: &mut [u8],
    f: impl FnOnce(u16, VerifiedFrame<'_>) -> Option<R>,
) -> Option<R> {
    let mut decoder = Decoder::new(Cobs, buf);
    let mut input = wire;
    let verified = decoder.next(&mut input)?.ok()?.verify(&CRC32).ok()?;
    let (channel, body) = verified.split_header::<Le<u16>>().ok()?;
    f(channel.into_inner(), body)
}

#[cfg(any(feature = "rx-naive", feature = "rx-corncobs"))]
#[inline]
fn decode_raw<'a, T: Deserialize<'a>>(raw: &'a [u8]) -> Option<(u16, T)> {
    if raw.len() < 2 + CRC_LEN {
        return None;
    }
    let (body, trailer) = raw.split_at(raw.len() - CRC_LEN);
    let expected = u32::from_le_bytes(trailer.try_into().ok()?);
    if CRC32.0.checksum(body) != expected {
        return None;
    }
    let (ch, payload) = body.split_at(2);
    let (val, rest) = ::postcard::take_from_bytes(payload).ok()?;
    if !rest.is_empty() {
        return None;
    }
    Some((u16::from_le_bytes([ch[0], ch[1]]), val))
}

#[cfg(feature = "rx-naive")]
#[inline]
pub fn naive<'a, T: Deserialize<'a>, R>(
    wire: &[u8],
    buf: &'a mut [u8],
    f: impl FnOnce(u16, T) -> R,
) -> Option<R> {
    let report = ::cobs::decode(wire, buf).ok()?;
    let (ch, val) = decode_raw::<T>(&buf[..report.frame_size()])?;
    Some(f(ch, val))
}

#[cfg(feature = "rx-corncobs")]
#[inline]
pub fn corncobs<'a, T: Deserialize<'a>, R>(
    wire: &[u8],
    buf: &'a mut [u8],
    f: impl FnOnce(u16, T) -> R,
) -> Option<R> {
    let len = corncobs::decode_buf(wire, buf).ok()?;
    let (ch, val) = decode_raw::<T>(&buf[..len])?;
    Some(f(ch, val))
}
