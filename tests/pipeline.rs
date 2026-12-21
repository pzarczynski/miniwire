use miniwire::prelude::*;
use miniwire::reexports::crc::{CRC_16_IBM_SDLC, CRC_32_ISO_HDLC, Crc};
use serde::{Deserialize, Serialize};

const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
const CRC16: Le<Crc<u16>> = Le(Crc::<u16>::new(&CRC_16_IBM_SDLC));

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Telemetry {
    id:    u16,
    temp:  i32,
    flags: u8,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct BorrowedMsg<'a> {
    tag:     &'a str,
    payload: &'a [u8],
}

#[test]
fn chunked_multi_frame_and_reply_while_borrowed() {
    let enc = Encoder::with_checksum(Cobs, &CRC32);
    let mut dec = Decoder::new(Cobs, [0u8; 64]);

    let msgs = [
        Telemetry { id: 1, temp: 20, flags: 0 },
        Telemetry { id: 2, temp: -5, flags: 1 },
        Telemetry { id: 3, temp: 999, flags: 7 },
    ];
    let mut stream = [0u8; 128];
    let mut off = 0;
    for m in &msgs {
        off += enc.frame(&mut stream[off..], |w| w.payload(&Postcard, m)).unwrap();
    }

    let mut received = Vec::new();
    for mut chunk in stream[..off].chunks(3) {
        while let Some(res) = dec.next(&mut chunk) {
            received.push(
                res.unwrap().verify(&CRC32).unwrap().decode::<Telemetry, _>(&Postcard).unwrap(),
            );
        }
    }
    assert_eq!(received, msgs);

    let borrowed = BorrowedMsg { tag: "sensor-a", payload: b"\x00\x01\x02" };
    let mut wire = [0u8; 64];
    let wire = enc.encode(&mut wire, &Postcard, &borrowed).unwrap();
    let decoded: BorrowedMsg<'_> =
        dec.next(&mut &*wire).unwrap().unwrap().verify(&CRC32).unwrap().decode(&Postcard).unwrap();
    assert_eq!(decoded, borrowed);

    let mut reply = [0u8; 64];
    let reply_wire = enc.encode(&mut reply, &Postcard, &decoded).unwrap();
    assert_eq!(reply_wire, wire);
}

#[test]
fn header_routing_skip_and_relay_across_transports() {
    let rx_enc = Encoder::with_checksum(Cobs, &CRC32);
    let mut rx_dec = Decoder::new(Cobs, [0u8; 64]);
    let tx_no_crc = Encoder::new(Cobs);
    let tx_datagram = Encoder::with_checksum(NoFraming, &CRC16);

    let msg = Telemetry { id: 33, temp: -77, flags: 0x0F };
    let mut stream = [0u8; 128];
    let mut off = 0;
    off += rx_enc
        .frame(&mut stream[off..], |w| {
            w.header(&[1u8, 1])?;
            w.payload(&Postcard, &msg)
        })
        .unwrap();
    off += rx_enc
        .frame(&mut stream[off..], |w| {
            w.header(&[2u8, 1])?;
            w.bytes(&[0xFF; 3])
        })
        .unwrap();

    let mut input = &stream[..off];
    let mut relayed_cobs = [0u8; 64];
    let mut relayed_datagram = [0u8; 64];
    let mut cobs_wire: &[u8] = &[];
    let mut datagram_wire: &[u8] = &[];

    while let Some(res) = rx_dec.next(&mut input) {
        let ([kind, hop], body) =
            res.unwrap().verify(&CRC32).unwrap().split_header::<[u8; 2]>().unwrap();
        if kind != 1 {
            continue;
        }
        let next_hdr = [kind, hop + 1];
        cobs_wire =
            tx_no_crc.encode_with_header(&mut relayed_cobs, &next_hdr, &Raw, &body).unwrap();
        datagram_wire =
            tx_datagram.encode_with_header(&mut relayed_datagram, &next_hdr, &Raw, &body).unwrap();
    }

    let mut dec2 = Decoder::new(Cobs, [0u8; 64]);
    let (hdr2, body2) = dec2
        .next(&mut cobs_wire)
        .unwrap()
        .unwrap()
        .skip_verify()
        .split_header::<[u8; 2]>()
        .unwrap();
    assert_eq!(hdr2, [1, 2]);
    assert_eq!(body2.decode::<Telemetry, _>(&Postcard).unwrap(), msg);

    let (hdr3, body3) = UnverifiedFrame::new(datagram_wire)
        .verify(&CRC16)
        .unwrap()
        .split_header::<[u8; 2]>()
        .unwrap();
    assert_eq!(hdr3, [1, 2]);
    assert_eq!(body3.decode::<Telemetry, _>(&Postcard).unwrap(), msg);
}

#[test]
fn frame_writer_nested_headers_and_mixed_payloads() {
    let enc = Encoder::with_checksum(Cobs, &CRC32);
    let mut dec = Decoder::new(Cobs, [0u8; 64]);
    let mut stream = [0u8; 128];
    let mut off = 0;

    let msg = Telemetry { id: 1, temp: 2, flags: 3 };
    off += enc
        .frame(&mut stream[off..], |w| {
            w.header(&0xAAu8)?;
            w.header(&Le(1u16))?;
            w.payload(&Postcard, &msg)
        })
        .unwrap();
    off += enc
        .frame(&mut stream[off..], |w| {
            w.header(&0xAAu8)?;
            w.header(&Le(2u16))?;
            w.bytes(b"raw-blob")
        })
        .unwrap();

    let mut input = &stream[..off];

    let (outer, rest) = dec
        .next(&mut input)
        .unwrap()
        .unwrap()
        .verify(&CRC32)
        .unwrap()
        .split_header::<u8>()
        .unwrap();
    let (inner, body) = rest.split_header::<Le<u16>>().unwrap();
    assert_eq!((outer, inner), (0xAA, Le(1)));
    assert_eq!(body.decode::<Telemetry, _>(&Postcard).unwrap(), msg);

    let (outer, rest) = dec
        .next(&mut input)
        .unwrap()
        .unwrap()
        .verify(&CRC32)
        .unwrap()
        .split_header::<u8>()
        .unwrap();
    let (inner, body) = rest.split_header::<Le<u16>>().unwrap();
    assert_eq!((outer, inner), (0xAA, Le(2)));
    assert_eq!(body.as_bytes(), b"raw-blob");
    assert!(dec.next(&mut input).is_none());
}

#[cfg(feature = "zerocopy")]
#[test]
fn zerocopy_crc_and_postcard_pipeline() {
    use miniwire::reexports::zerocopy::little_endian::U16;
    use zerocopy::{Immutable, IntoBytes, TryFromBytes};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromBytes, IntoBytes, Immutable)]
    #[repr(C)]
    struct WireHdr {
        kind:  u8,
        flags: u8,
        seq:   U16,
    }

    let enc = Encoder::with_checksum(Cobs, &CRC32);
    let mut dec = Decoder::new(Cobs, [0u8; 64]);
    let mut out = [0u8; 64];

    let hdr = Zerocopy::new(WireHdr { kind: 1, flags: 0x80, seq: U16::new(512) });
    let msg = Telemetry { id: 12, temp: 34, flags: 56 };
    let wire = enc.encode_with_header(&mut out, &hdr, &Postcard, &msg).unwrap();
    let (decoded_hdr, body) = dec
        .next(&mut &*wire)
        .unwrap()
        .unwrap()
        .verify(&CRC32)
        .unwrap()
        .split_header::<Zerocopy<WireHdr>>()
        .unwrap();
    assert_eq!((decoded_hdr, body.decode::<Telemetry, _>(&Postcard).unwrap()), (hdr, msg));
}
