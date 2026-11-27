//! Typed `zerocopy` headers, fast-path `peek_header` filtering before CRC,
//! and zero-copy relay across framing/checksum boundaries.
//!
//! Run with: `cargo run --example routing_and_relay --all-features`

use miniwire::prelude::*;
use miniwire::reexports::crc::{CRC_16_IBM_SDLC, CRC_32_ISO_HDLC, Crc};
use miniwire::reexports::zerocopy::little_endian::U16;
use serde::{Deserialize, Serialize};
use zerocopy::{Immutable, IntoBytes, TryFromBytes};

const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
const CRC16: Le<Crc<u16>> = Le(Crc::<u16>::new(&CRC_16_IBM_SDLC));

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromBytes, IntoBytes, Immutable)]
#[repr(u8)]
enum Kind {
    Telemetry = 1,
    DebugLog  = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromBytes, IntoBytes, Immutable)]
#[repr(C)]
struct WireHeader {
    kind: Kind,
    hop:  u8,
    seq:  U16,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Telemetry {
    voltage_mv: u16,
    current_ma: i16,
}

fn main() {
    let serial_tx = Encoder::with_checksum(Cobs, &CRC32);
    let radio_tx = Encoder::with_checksum(NoFraming, &CRC16);
    let mut serial_rx = Decoder::new(Cobs, [0u8; 64]);

    let telemetry = Telemetry { voltage_mv: 3310, current_ma: -125 };

    // Build a stream containing one telemetry frame and one debug frame.
    let mut stream = [0u8; 128];
    let mut off = 0;

    let tel_hdr = Zerocopy::new(WireHeader { kind: Kind::Telemetry, hop: 0, seq: U16::new(42) });
    off += serial_tx
        .encode_with_header(&mut stream[off..], &tel_hdr, &Postcard, &telemetry)
        .expect("telemetry fits");

    // Multi-part frame built via `FrameWriter`.
    let dbg_hdr = Zerocopy::new(WireHeader { kind: Kind::DebugLog, hop: 0, seq: U16::new(43) });
    off += serial_tx
        .frame(&mut stream[off..], |w| {
            w.header(&dbg_hdr)?;
            w.bytes(b"verbose debug trace")
        })
        .expect("debug frame fits");

    // Relay node: drop DebugLog frames via `peek_header` BEFORE spending CPU on CRC-32,
    // verify Telemetry frames, bump `hop`, and forward as an unframed CRC-16 datagram
    // without ever deserializing the Postcard payload.
    let mut input = &stream[..off];
    let mut datagram = [0u8; 64];

    while let Some(res) = serial_rx.next(&mut input) {
        let unverified = res.expect("valid COBS frame");

        if let Ok(peek) = unverified.peek_header::<Zerocopy<WireHeader>>()
            && peek.0.kind == Kind::DebugLog
        {
            println!("dropped DebugLog seq={} before CRC", peek.0.seq.get());
            continue;
        }

        let verified = unverified.verify(&CRC32).expect("valid CRC-32");
        let (hdr, body) =
            verified.split_header::<Zerocopy<WireHeader>>().expect("valid wire header");

        let mut forwarded_hdr = hdr.into_inner();
        forwarded_hdr.hop += 1;

        let d_len = radio_tx
            .encode_with_header(&mut datagram, &Zerocopy::new(forwarded_hdr), &Raw, &body)
            .expect("datagram fits");

        // Destination node receives the unframed datagram and decodes it.
        let (rx_hdr, rx_body) = UnverifiedFrame::new(&datagram[..d_len])
            .verify(&CRC16)
            .expect("valid CRC-16")
            .split_header::<Zerocopy<WireHeader>>()
            .expect("valid wire header");
        let rx_payload: Telemetry = rx_body.decode(&Postcard).expect("valid postcard payload");

        assert_eq!(rx_hdr.0.hop, 1);
        assert_eq!(rx_payload, telemetry);
        println!("relayed seq={} hop={} payload={rx_payload:?}", rx_hdr.0.seq.get(), rx_hdr.0.hop);
    }
}
