use miniwire::error::{Truncated, VerifyError};
use miniwire::prelude::*;
use miniwire::reexports::crc::{
    CRC_8_SMBUS, CRC_32_ISO_HDLC, CRC_64_ECMA_182, Crc, NoTable, Table,
};

const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));

#[test]
fn crc_widths_tables_and_endianness() {
    const CRC8: Crc<u8> = Crc::<u8>::new(&CRC_8_SMBUS);
    let mut wire = [0u8; 32];
    let wire_crc8 =
        Encoder::with_checksum(NoFraming, &CRC8).encode(&mut wire, &Raw, b"crc8").unwrap();
    assert_eq!(wire_crc8.len(), 5);
    assert_eq!(UnverifiedFrame::new(wire_crc8).verify(&CRC8).unwrap().as_bytes(), b"crc8");
    assert!(!CRC8.verify(b"crc8", &[]));

    const RAW_CRC32: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);
    let payload = b"endian-test";
    let mut wire_le = [0u8; 32];
    let mut wire_be = [0u8; 32];
    let le = Encoder::with_checksum(NoFraming, Le(&RAW_CRC32))
        .encode(&mut wire_le, &Raw, payload)
        .unwrap();
    let be = Encoder::with_checksum(NoFraming, Be(&RAW_CRC32))
        .encode(&mut wire_be, &Raw, payload)
        .unwrap();

    let mut expected_be = [0u8; 4];
    expected_be.copy_from_slice(&le[payload.len()..]);
    expected_be.reverse();
    assert_eq!(&be[payload.len()..], &expected_be);
    assert_eq!(UnverifiedFrame::new(be).verify(&Be(&RAW_CRC32)).unwrap().as_bytes(), payload);
    assert_eq!(
        UnverifiedFrame::new(be).verify(&Le(&RAW_CRC32)),
        Err(VerifyError::ChecksumMismatch)
    );
    assert!(!Le(&RAW_CRC32).verify(payload, &[0u8; 5]));

    const CRC64_NO_TABLE: Be<Crc<u64, NoTable>> = Be(Crc::<u64, NoTable>::new(&CRC_64_ECMA_182));
    const CRC32_T16: Le<Crc<u32, Table<16>>> = Le(Crc::<u32, Table<16>>::new(&CRC_32_ISO_HDLC));

    let f64 = Encoder::with_checksum(NoFraming, &CRC64_NO_TABLE)
        .encode(&mut wire, &Raw, payload)
        .unwrap();
    assert_eq!(f64.len(), payload.len() + 8);
    assert_eq!(UnverifiedFrame::new(f64).verify(&CRC64_NO_TABLE).unwrap().as_bytes(), payload);

    let f16 =
        Encoder::with_checksum(NoFraming, &CRC32_T16).encode(&mut wire, &Raw, payload).unwrap();
    assert_eq!(f16, le);
    assert_eq!(UnverifiedFrame::new(f16).verify(&CRC32_T16).unwrap().as_bytes(), payload);
}

#[test]
fn crc_mismatch_truncated_and_peek_before_verify() {
    let enc = Encoder::with_checksum(Cobs, &CRC32);
    let mut dec = Decoder::new(Cobs, [0u8; 64]);
    let mut out = [0u8; 64];

    let wire = enc.encode_with_header(&mut out, &0x99u8, &Raw, b"payload").unwrap();
    let len = wire.len();
    wire[len - 2] ^= 0xFF;

    let frame = dec.next(&mut &*wire).unwrap().unwrap();
    assert_eq!(frame.peek_header::<u8>(), Ok(0x99));
    assert_eq!(frame.verify(&CRC32), Err(VerifyError::ChecksumMismatch));

    let mut short = [0x03, 0xAA, 0xBB, 0x00].as_slice();
    assert_eq!(
        dec.next(&mut short).unwrap().unwrap().verify(&CRC32),
        Err(VerifyError::Truncated(Truncated { available: 2, needed: 4 })),
    );
}

#[test]
fn const_buffer_sizing_with_crc() {
    const ENC: Encoder<Cobs, &Le<Crc<u32>>> = Encoder::with_checksum(Cobs, &CRC32);
    const PAYLOAD_LEN: usize = 16;
    const RX_LEN: usize = PAYLOAD_LEN + <Le<Crc<u32>> as Checksum>::LEN;
    const TX_LEN: usize = Cobs::max_encoded_len(RX_LEN);

    const _: () = {
        assert!(<Le<Crc<u32>> as Checksum>::LEN == 4);
        assert!(<&Le<Crc<u32>> as Checksum>::LEN == 4);
        assert!(RX_LEN == 20);
        assert!(TX_LEN == 22);
    };

    assert_eq!(TX_LEN, ENC.max_len(PAYLOAD_LEN));

    let mut tx = [0u8; TX_LEN];
    let mut dec = Decoder::new(Cobs, [0u8; RX_LEN]);
    let payload = [0xAAu8; PAYLOAD_LEN];
    let wire = ENC.encode(&mut tx, &Raw, payload.as_slice()).unwrap();
    assert_eq!(dec.next(&mut &*wire).unwrap().unwrap().verify(&CRC32).unwrap().as_bytes(), payload);
}
