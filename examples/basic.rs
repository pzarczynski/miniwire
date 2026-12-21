//! Minimal COBS framing with a primitive header and raw byte payloads.
//!
//! Run with: `cargo run --example basic`

use miniwire::prelude::*;

fn main() {
    let encoder = Encoder::new(Cobs);
    let mut decoder = Decoder::new(Cobs, [0u8; 64]);

    let mut wire = [0u8; 128];
    let mut offset = 0;

    offset += encoder
        .frame(&mut wire[offset..], |w| {
            w.header(&Le(1u16))?;
            w.bytes(b"hello\x00world")
        })
        .expect("wire buffer fits frame 1");
    offset += encoder
        .frame(&mut wire[offset..], |w| {
            w.header(&Le(2u16))?;
            w.bytes(b"status=ok")
        })
        .expect("wire buffer fits frame 2");

    println!("encoded {offset} wire bytes: {:02x?}", &wire[..offset]);

    for mut chunk in wire[..offset].chunks(5) {
        while let Some(result) = decoder.next(&mut chunk) {
            let frame = result.expect("valid COBS frame").skip_verify();
            let (channel, body) = frame.split_header::<Le<u16>>().expect("valid channel header");
            println!("channel={} payload={:?}", channel.into_inner(), body.as_bytes());
        }
    }
}
