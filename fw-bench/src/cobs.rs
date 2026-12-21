use miniwire::prelude::*;

const COBS_ENCODER: Encoder<Cobs> = Encoder::new(Cobs);

#[inline]
pub fn encode_in_place<'a>(src: &[u8], out: &'a mut [u8]) -> &'a [u8] {
    COBS_ENCODER.encode(out, &Raw, src).unwrap_or(&mut [])
}

#[inline]
pub fn encode_stream(src: &[u8], out: &mut [u8]) -> usize {
    COBS_ENCODER.frame(out, |w| w.bytes(src)).unwrap_or(0)
}

#[inline]
pub fn decode_miniwire(wire: &[u8], buf: &mut [u8]) -> usize {
    let mut decoder = Decoder::new(Cobs, buf);
    let mut input = wire;
    match decoder.next(&mut input) {
        Some(Ok(frame)) => frame.len(),
        _ => 0,
    }
}

#[cfg(feature = "cobs-crate")]
#[inline]
pub fn encode_cobs_crate(src: &[u8], out: &mut [u8]) -> usize {
    let len = ::cobs::encode(src, out);
    if len < out.len() {
        out[len] = 0x00;
        len + 1
    } else {
        0
    }
}

#[cfg(feature = "cobs-crate")]
#[inline]
pub fn decode_cobs_crate(wire: &[u8], buf: &mut [u8]) -> usize {
    ::cobs::decode(wire, buf).map_or(0, |r| r.frame_size())
}

#[cfg(feature = "cobs-corncobs")]
#[inline]
pub fn encode_corncobs(src: &[u8], out: &mut [u8]) -> usize {
    corncobs::encode_buf(src, out)
}

#[cfg(feature = "cobs-corncobs")]
#[inline]
pub fn decode_corncobs(wire: &[u8], buf: &mut [u8]) -> usize {
    corncobs::decode_buf(wire, buf).unwrap_or(0)
}
