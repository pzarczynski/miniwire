//! Minimal COBS framing with a primitive header and raw byte payloads.
//!
//! Run with: `cargo run --example basic`

use miniwire::prelude::*;

fn main() {
    let encoder = Encoder::new(Cobs);
    let mut decoder = Decoder::new(Cobs, [0u8; 64]);

    // Encode two framed messages back-to-back into a wire stream.
    // Each frame carries a little-endian `u16` channel ID header followed by raw bytes.
    let mut wire = [0u8; 128];
    let mut offset = 0;

    offset += encoder
        .encode_with_header(&mut wire[offset..], &Le(1u16), &Raw, b"hello\x00world")
        .expect("wire buffer fits frame 1");
    offset += encoder
        .encode_with_header(&mut wire[offset..], &Le(2u16), &Raw, b"status=ok")
        .expect("wire buffer fits frame 2");

    println!("encoded {offset} wire bytes: {:02x?}", &wire[..offset]);

    // Simulate receiving the stream in small chunks (e.g. from a UART FIFO).
    for mut chunk in wire[..offset].chunks(5) {
        while let Some(result) = decoder.next(&mut chunk) {
            let frame = result.expect("valid COBS frame").skip_verify();
            let (channel, body) = frame.split_header::<Le<u16>>().expect("valid channel header");
            println!("channel={} payload={:?}", channel.into_inner(), body.as_bytes());
        }
    }
}
