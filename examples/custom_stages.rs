//! Custom checksum (`Xor8`) and payload codec (`BeU32`) with no optional features.
//!
//! Run with: `cargo run --example custom_stages`

use core::convert::Infallible;

use miniwire::checksum::{Checksum, ChecksumDigest};
use miniwire::error::{EncodeError, Truncated};
use miniwire::format::{Decode, Encode};
use miniwire::prelude::*;

struct Xor8;
struct Xor8Digest(u8);

impl ChecksumDigest for Xor8Digest {
    type Output = [u8; 1];

    fn update(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b;
        }
    }

    fn finalize(self) -> [u8; 1] {
        [self.0]
    }
}

impl Checksum for Xor8 {
    type Digest<'a> = Xor8Digest;
    const LEN: usize = 1;

    fn digest(&self) -> Xor8Digest {
        Xor8Digest(0)
    }
    // `verify` is provided by default; override for constant-time MAC checks.
}

struct BeU32;

impl Encode<u32> for BeU32 {
    type Error = Infallible;

    fn encode<W: Writer + ?Sized>(
        &self,
        value: &u32,
        out: &mut W,
    ) -> Result<(), EncodeError<Infallible, W::Error>> {
        out.write(&value.to_be_bytes()).map_err(EncodeError::Sink)
    }
}

impl Decode<'_, u32> for BeU32 {
    type Error = Truncated;

    fn decode(&self, bytes: &[u8]) -> Result<u32, Truncated> {
        let raw: [u8; 4] =
            bytes.try_into().map_err(|_| Truncated { available: bytes.len(), needed: 4 })?;
        Ok(u32::from_be_bytes(raw))
    }
}

fn main() {
    let mut tx = [0u8; Cobs::max_encoded_len(4 + Xor8::LEN)];
    let wire = Encoder::with_checksum(Cobs, Xor8)
        .encode(&mut tx, &BeU32, &0xDEAD_BEEFu32)
        .expect("tx fits");
    let len = wire.len();

    let mut dec = Decoder::new(Cobs, [0u8; 4 + Xor8::LEN]);
    let mut input: &[u8] = wire;
    let frame = dec
        .next(&mut input)
        .expect("complete frame")
        .expect("valid cobs")
        .verify(&Xor8)
        .expect("valid xor8");
    let value = frame.decode(&BeU32).expect("valid u32");
    assert_eq!(value, 0xDEAD_BEEF);
    println!("decoded 0x{value:08X} ({len} wire bytes)");
}
