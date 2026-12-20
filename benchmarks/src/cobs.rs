use miniwire::prelude::*;

const COBS_ENCODER: Encoder<Cobs> = Encoder::new(Cobs);

#[inline]
pub fn encode_miniwire(src: &[u8], out: &mut [u8]) -> usize {
    COBS_ENCODER.frame(out, |w| w.bytes(src)).expect("output buffer must fit encoded COBS frame")
}

#[inline]
pub fn encode_cobs_crate(src: &[u8], out: &mut [u8]) -> usize {
    let len = ::cobs::encode(src, out);
    out[len] = 0x00;
    len + 1
}

#[inline]
pub fn encode_corncobs(src: &[u8], out: &mut [u8]) -> usize {
    corncobs::encode_buf(src, out)
}

#[inline]
pub fn decode_miniwire(wire: &[u8], buf: &mut [u8]) -> usize {
    let mut decoder = Decoder::new(Cobs, buf);
    let mut input = wire;
    decoder
        .next(&mut input)
        .expect("wire slice must contain a complete frame")
        .expect("valid COBS frame")
        .len()
}

#[inline]
pub fn decode_cobs_crate(wire: &[u8], buf: &mut [u8]) -> usize {
    ::cobs::decode(wire, buf).expect("valid COBS frame").frame_size()
}

#[inline]
pub fn decode_corncobs(wire: &[u8], buf: &mut [u8]) -> usize {
    corncobs::decode_buf(wire, buf).expect("valid COBS frame")
}

#[must_use]
pub fn preencode(src: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; Cobs::max_encoded_len(src.len())];
    let len = encode_miniwire(src, &mut out);
    out.truncate(len);
    out
}
