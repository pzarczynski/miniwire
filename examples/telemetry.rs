//! COBS + CRC-32 + Postcard telemetry pipeline with compile-time buffer sizing
//! and zero-copy borrowed decoding.
//!
//! Run with: `cargo run --example telemetry --features crc,postcard`

use miniwire::prelude::*;
use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc};
use serde::{Deserialize, Serialize};

const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
const ENCODER: Encoder<Cobs, &Le<Crc<u32>>> = Encoder::with_checksum(Cobs, &CRC32);

const MAX_BODY: usize = 64;
const RX_BUF_LEN: usize = MAX_BODY + <Le<Crc<u32>> as Checksum>::LEN;
const TX_BUF_LEN: usize = Cobs::max_encoded_len(RX_BUF_LEN);

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Reading<'a> {
    sensor:  &'a str,
    temp_mc: i32,
    samples: &'a [u8],
}

fn main() {
    let reading = Reading { sensor: "imu-0", temp_mc: 24_350, samples: &[0x00, 0x10, 0x20, 0x00] };

    let mut tx_buf = [0u8; TX_BUF_LEN];
    let wire_len =
        ENCODER.encode(&mut tx_buf, &Postcard, &reading).expect("reading fits in TX_BUF_LEN");

    println!("encoded {wire_len}/{TX_BUF_LEN} bytes on the wire");

    // Feed bytes in small chunks into a statically sized decoder.
    let mut decoder = Decoder::new(Cobs, [0u8; RX_BUF_LEN]);
    for mut chunk in tx_buf[..wire_len].chunks(4) {
        while let Some(result) = decoder.next(&mut chunk) {
            let verified = result.expect("valid COBS frame").verify(&CRC32).expect("valid CRC-32");
            let decoded: Reading<'_> = verified.decode(&Postcard).expect("valid postcard payload");
            assert_eq!(decoded, reading);
            println!("decoded zero-copy: {decoded:?}");
        }
    }
}
