use core::convert::Infallible;
use core::error::Error;
use core::fmt;

use miniwire::checksum::ChecksumDigest;
use miniwire::error::{BufferFull, DeframeError, EncodeError, Truncated, VerifyError};
use miniwire::framing::{DeframeStatus, FrameEncoder};
use miniwire::prelude::*;

fn cobs_decoder<const N: usize>() -> Decoder<Cobs, [u8; N]> {
    Decoder::new(Cobs, [0u8; N])
}

#[test]
fn cobs_spec_vectors() {
    let enc = Encoder::new(Cobs);
    let mut dec = cobs_decoder::<300>();
    let mut out = [0u8; 300];

    let vectors: &[(&[u8], &[u8])] = &[
        (b"", &[0x01, 0x00]),
        (b"\x00", &[0x01, 0x01, 0x00]),
        (b"\x00\x00", &[0x01, 0x01, 0x01, 0x00]),
        (b"\x11\x22\x00\x33", &[0x03, 0x11, 0x22, 0x02, 0x33, 0x00]),
        (b"\x11\x22\x33\x44", &[0x05, 0x11, 0x22, 0x33, 0x44, 0x00]),
        (b"\x11\x00\x00\x00", &[0x02, 0x11, 0x01, 0x01, 0x01, 0x00]),
    ];

    for &(raw, expected) in vectors {
        let wire = enc.encode(&mut out, &Raw, raw).unwrap();
        assert_eq!(wire, expected);
        assert!(wire.len() <= Cobs::max_encoded_len(raw.len()));

        let mut input: &[u8] = wire;
        assert_eq!(dec.next(&mut input).unwrap().unwrap().skip_verify().decode(&Raw).unwrap(), raw);
        assert!(dec.next(&mut input).is_none());
    }

    // 254 non-zero bytes must omit the trailing 0x01 (minimal COBS).
    let block = [0x5Au8; 254];
    let wire = enc.encode(&mut out, &Raw, block.as_slice()).unwrap();
    assert_eq!(wire.len(), 256);
    assert_eq!((wire[0], &wire[1..255], wire[255]), (0xFF, block.as_slice(), 0x00));
}

#[test]
fn cobs_chunked_boundaries_and_classic_compat() {
    let mut dec = cobs_decoder::<600>();
    let mut out = [0u8; 600];

    let mut payload_254_zero = [0x5Au8; 255];
    payload_254_zero[254] = 0x00;

    let payloads: [&[u8]; 5] =
        [&[0x5A; 254], &payload_254_zero, &[0x5A; 255], &[0x5A; 508], &[0x00; 260]];

    for payload in payloads {
        let mut single = Cobs.begin(&mut out);
        single.encode(payload).unwrap();
        let len = single.finalize().unwrap();
        assert!(len <= Cobs::max_encoded_len(payload.len()));
        assert_eq!(out[len - 1], 0x00);
        assert!(!out[..len - 1].contains(&0x00));

        let mut out_chunked = [0u8; 600];
        let mut chunked = Cobs.begin(&mut out_chunked);
        for byte in payload.chunks(1) {
            chunked.encode(byte).unwrap();
            chunked.encode(&[]).unwrap();
        }
        let len_chunked = chunked.finalize().unwrap();
        assert_eq!(&out[..len], &out_chunked[..len_chunked]);

        let max_len = Cobs::max_encoded_len(payload.len());
        let head = Cobs.in_place_head(max_len).unwrap();
        out_chunked[head..head + payload.len()].copy_from_slice(payload);
        let range = Cobs.finish_in_place(&mut out_chunked[..max_len], head, payload.len()).unwrap();
        assert_eq!(&out_chunked[range], &out[..len]);

        let mut decoded = None;
        for mut byte in out[..len].chunks(1) {
            if let Some(res) = dec.next(&mut byte) {
                assert!(decoded.is_none());
                decoded = Some(res.unwrap().skip_verify().as_bytes().to_vec());
            }
            assert_eq!(byte, []);
        }
        assert_eq!(decoded.as_deref(), Some(payload));
    }

    // Leading idle zeros + classic trailing 0x01 after an 0xFF block.
    let mut compat = Vec::from([0x00, 0x00, 0xFF]);
    compat.extend_from_slice(&[0x33; 254]);
    compat.extend_from_slice(&[0x01, 0x00]);
    let mut input = compat.as_slice();
    assert_eq!(dec.next(&mut input).unwrap().unwrap().skip_verify().as_bytes(), &[0x33; 254]);
    assert!(dec.next(&mut input).is_none());
}

#[test]
fn cobs_randomized_chunked_round_trips() {
    let mut state = 0x5EED_CAFE_BABE_1234u64;
    let mut next_u64 = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };

    let mut payload = Vec::with_capacity(600);
    let mut wire = [0u8; 640];
    let mut in_place = [0u8; 640];
    let mut dec = cobs_decoder::<600>();

    for case in 0..100 {
        let len = (next_u64() as usize) % 600;
        let zero_mask = match case % 4 {
            0 => 0x00,
            1 => 0x03,
            2 => 0x1F,
            _ => 0xFF,
        };
        payload.clear();
        for _ in 0..len {
            let b = (next_u64() & 0xFF) as u8;
            payload.push(if b & zero_mask == 0 { 0 } else { b });
        }

        let enc_step = ((next_u64() as usize) % 37) + 1;
        let mut enc = Cobs.begin(&mut wire);
        for chunk in payload.chunks(enc_step) {
            enc.encode(chunk).unwrap();
        }
        let wire_len = enc.finalize().unwrap();
        assert!(wire_len <= Cobs::max_encoded_len(payload.len()));
        assert_eq!(wire[wire_len - 1], 0x00);
        assert!(!wire[..wire_len - 1].contains(&0x00));

        let max_len = Cobs::max_encoded_len(payload.len());
        let head = Cobs.in_place_head(max_len).unwrap();
        in_place[head..head + payload.len()].copy_from_slice(&payload);
        let range = Cobs.finish_in_place(&mut in_place[..max_len], head, payload.len()).unwrap();
        assert_eq!(&in_place[range], &wire[..wire_len]);

        let dec_step = ((next_u64() as usize) % 29) + 1;
        let mut decoded = None;
        for mut chunk in wire[..wire_len].chunks(dec_step) {
            while let Some(res) = dec.next(&mut chunk) {
                assert!(decoded.is_none());
                decoded = Some(res.unwrap().skip_verify().as_bytes().to_vec());
            }
        }
        assert_eq!(decoded.as_deref(), Some(payload.as_slice()));
    }
}

#[test]
fn cobs_decode_errors_and_resync() {
    let mut dec = cobs_decoder::<16>();
    let mut input = [0x05, 0x01, 0x00, 0x02, 0x41, 0x00].as_slice();
    assert_eq!(dec.next(&mut input), Some(Err(DeframeError::InvalidFraming)));
    assert_eq!(dec.next(&mut input).unwrap().unwrap().skip_verify().as_bytes(), b"A");
    assert!(dec.next(&mut input).is_none());

    let enc = Encoder::new(Cobs);
    let mut stream = [0u8; 64];
    let n1 = enc.frame(&mut stream, |w| w.bytes(b"way-too-long-for-cap-4")).unwrap();
    let n2 = enc.frame(&mut stream[n1..], |w| w.bytes(b"ok")).unwrap();

    let mut small = cobs_decoder::<4>();
    let mut events = Vec::new();
    for mut chunk in stream[..n1 + n2].chunks(3) {
        while let Some(res) = small.next(&mut chunk) {
            events.push(res.map(|f| f.skip_verify().as_bytes().to_vec()));
        }
    }
    assert_eq!(events, [Err(DeframeError::FrameTooLong { capacity: 4 }), Ok(b"ok".to_vec())]);

    // Implicit 0x00 overflow and malformed block at exact capacity.
    let mut cap1 = cobs_decoder::<1>();
    let mut s = [0x02, 0x41, 0x01, 0x00, 0x05, 0xAA, 0x00, 0x02, 0x42, 0x00].as_slice();
    assert_eq!(cap1.next(&mut s), Some(Err(DeframeError::FrameTooLong { capacity: 1 })));
    assert_eq!(cap1.next(&mut s), Some(Err(DeframeError::InvalidFraming)));
    assert_eq!(cap1.next(&mut s).unwrap().unwrap().skip_verify().as_bytes(), b"B");

    let mut cap0 = cobs_decoder::<0>();
    let mut s = [0x01, 0x00, 0x02, 0x41, 0x00, 0x01, 0x00].as_slice();
    assert_eq!(cap0.next(&mut s).unwrap().unwrap().skip_verify().as_bytes(), b"");
    assert_eq!(cap0.next(&mut s), Some(Err(DeframeError::FrameTooLong { capacity: 0 })));
    assert_eq!(cap0.next(&mut s).unwrap().unwrap().skip_verify().as_bytes(), b"");

    // Shrinking buffer mid-block and at delimiter must never panic.
    let mut state = Cobs::INIT;
    let mut big = [0u8; 8];
    let mut tiny = [0u8; 1];
    assert_eq!(
        Cobs.decode(&mut state, &mut [0x06, 1, 2, 3].as_slice(), &mut big),
        DeframeStatus::NeedMore
    );
    let mut rest = [4, 5, 0].as_slice();
    assert_eq!(Cobs.decode(&mut state, &mut rest, &mut tiny), DeframeStatus::FrameTooLong);
    assert_eq!(Cobs.decode(&mut state, &mut rest, &mut tiny), DeframeStatus::NeedMore);
    assert_eq!(rest, []);

    let mut state = Cobs::INIT;
    assert_eq!(
        Cobs.decode(&mut state, &mut [0x04, 1, 2, 3].as_slice(), &mut big),
        DeframeStatus::NeedMore
    );
    let mut delim = [0x00].as_slice();
    assert_eq!(Cobs.decode(&mut state, &mut delim, &mut tiny), DeframeStatus::FrameTooLong);
    assert_eq!(delim, []);
}

#[test]
fn encoder_overflow_poisoning_and_in_place_bounds() {
    let enc = Encoder::new(Cobs);

    let mut boundary_255_zero = [0x5Au8; 255];
    boundary_255_zero[254] = 0x00;
    let mut scratch = [0u8; 512];
    for payload in [b"".as_slice(), &[0x5A; 254], &[0x5A; 255], &boundary_255_zero, &[0x5A; 508]] {
        let max_len = Cobs::max_encoded_len(payload.len());
        assert_eq!(
            enc.encode(&mut scratch[..max_len], &Raw, payload).map(|w| w.len()),
            Ok(max_len)
        );
        assert_eq!(
            enc.encode(&mut scratch[..max_len - 1], &Raw, payload),
            Err(EncodeError::Sink(BufferFull))
        );
    }

    let hdr = Le(0x1234u16);
    let payload = [0x5Au8; 252];
    let max_len = Cobs::max_encoded_len(2 + payload.len());
    assert_eq!(
        enc.encode_with_header(&mut scratch[..max_len], &hdr, &Raw, &payload).map(|w| w.len()),
        Ok(max_len)
    );
    assert_eq!(
        enc.encode_with_header(&mut scratch[..max_len - 1], &hdr, &Raw, &payload),
        Err(EncodeError::Sink(BufferFull))
    );
    assert_eq!(
        enc.encode_with_header(&mut scratch[..1], &hdr, &Raw, &payload),
        Err(EncodeError::Sink(BufferFull))
    );

    // Direct `finish_in_place` bounds checks.
    let mut buf = [0u8; 64];
    assert_eq!(Cobs.finish_in_place(&mut buf[..1], 1, 0), Err(BufferFull));
    assert_eq!(Cobs.finish_in_place(&mut buf, 0, 0), Err(BufferFull));
    assert_eq!(Cobs.finish_in_place(&mut buf, 1, usize::MAX), Err(BufferFull));
    assert_eq!(Cobs.finish_in_place(&mut buf, 1, 63), Err(BufferFull));
    let mut two = [0u8; 2];
    assert_eq!(Cobs.finish_in_place(&mut two, 1, 0), Ok(0..2));
    assert_eq!(two, [0x01, 0x00]);
    assert_eq!(NoFraming.finish_in_place(&mut buf[..8], 1, 0), Err(BufferFull));
    assert_eq!(NoFraming.finish_in_place(&mut buf[..8], 0, 9), Err(BufferFull));

    // Poisoning on CobsEncoder, NoFramingEncoder, and FrameWriter (even when closure ignores Err).
    let mut tiny = [0u8; 2];
    let mut cobs_enc = Cobs.begin(&mut tiny);
    assert_eq!(cobs_enc.encode(b"abcd"), Err(BufferFull));
    assert_eq!(cobs_enc.encode(&[]), Err(BufferFull));
    assert_eq!(cobs_enc.finalize(), Err(BufferFull));

    let mut raw_enc = NoFraming.begin(&mut tiny);
    assert_eq!(raw_enc.encode(b"abc"), Err(BufferFull));
    assert_eq!(raw_enc.encode(&[]), Err(BufferFull));
    assert_eq!(raw_enc.finalize(), Err(BufferFull));

    let mut out = [0u8; 8];
    let mut second = Ok(());
    let res: Result<usize, BufferFull> = Encoder::new(NoFraming).frame(&mut out, |w| {
        let _ = w.bytes(&[0xAA; 12]);
        second = w.bytes(b"a");
        Ok(())
    });
    assert_eq!((second, res), (Err(BufferFull), Err(BufferFull)));
}

#[test]
fn decoder_external_slice_reset_and_const_sizing() {
    const INIT_DEC: Decoder<Cobs, [u8; 32]> = Decoder::new(Cobs, [0u8; 32]);
    const INIT_ENC: Encoder<Cobs> = Encoder::new(Cobs);
    assert_eq!(INIT_ENC.max_len(usize::MAX), usize::MAX);
    assert_eq!(Cobs::max_encoded_len(usize::MAX), usize::MAX);
    assert_eq!(NoFraming::max_encoded_len(42), 42);
    assert_eq!(INIT_DEC.capacity(), 32);

    let framing = Cobs;
    let enc = Encoder::new(&framing);
    let mut wire = [0u8; 64];
    let frame = enc.encode(&mut wire, &Raw, b"alpha").unwrap();

    let mut scratch = [0u8; 32];
    let mut dec = Decoder::new(&framing, scratch.as_mut_slice());
    assert!(dec.next(&mut &frame[..2]).is_none());
    dec.reset();

    let mut input: &[u8] = frame;
    assert_eq!(dec.next(&mut input).unwrap().unwrap().skip_verify().as_bytes(), b"alpha");
    assert!(dec.next(&mut input).is_none());
}

#[test]
fn headers_primitive_and_variable_length() {
    let enc = Encoder::new(NoFraming);
    let mut out = [0u8; 32];

    let f = enc.encode_with_header(&mut out, &(), &Raw, b"u").unwrap();
    assert_eq!(VerifiedFrame::new(f).split_header::<()>().unwrap().1.as_bytes(), b"u");

    let f = enc.encode_with_header(&mut out, &0x42u8, &Raw, b"x").unwrap();
    let (h, body) = VerifiedFrame::new(f).split_header::<u8>().unwrap();
    assert_eq!((h, body.as_bytes()), (0x42, b"x".as_slice()));

    let f = enc.encode_with_header(&mut out, &Le(0x1234u16), &Raw, b"").unwrap();
    assert_eq!(f, &[0x34, 0x12]);
    assert_eq!(VerifiedFrame::new(f).split_header::<Le<u16>>().unwrap().0, Le(0x1234));

    let f = enc.encode_with_header(&mut out, &Be(0x1234u16), &Raw, b"").unwrap();
    assert_eq!(f, &[0x12, 0x34]);
    assert_eq!(VerifiedFrame::new(f).split_header::<Be<u16>>().unwrap().0, Be(0x1234));

    let hdr = [1u8, 2, 3, 4];
    let f = enc.encode_with_header(&mut out, &hdr, &Raw, b"body").unwrap();
    let (h, body) = VerifiedFrame::new(f).split_header::<[u8; 4]>().unwrap();
    assert_eq!((h, body.as_bytes()), (hdr, b"body".as_slice()));

    assert_eq!(
        VerifiedFrame::new(&[0x01, 0x02]).split_header::<Le<u32>>(),
        Err(Truncated { available: 2, needed: 4 })
    );

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct VarHeader {
        kind:      u8,
        timestamp: Option<u32>,
    }

    impl Header for VarHeader {
        type Error = Truncated;

        fn encode<W: Writer + ?Sized>(&self, out: &mut W) -> Result<(), W::Error> {
            out.write(&[self.kind, u8::from(self.timestamp.is_some())])?;
            if let Some(ts) = self.timestamp {
                out.write(&ts.to_le_bytes())?;
            }
            Ok(())
        }

        fn decode(bytes: &[u8]) -> Result<(Self, &[u8]), Self::Error> {
            let (&[kind, flags], rest) = bytes
                .split_first_chunk::<2>()
                .ok_or(Truncated { available: bytes.len(), needed: 2 })?;
            if flags & 1 != 0 {
                let (&ts, rest) = rest
                    .split_first_chunk::<4>()
                    .ok_or(Truncated { available: rest.len(), needed: 4 })?;
                Ok((Self { kind, timestamp: Some(u32::from_le_bytes(ts)) }, rest))
            } else {
                Ok((Self { kind, timestamp: None }, rest))
            }
        }
    }

    for hdr in [
        VarHeader { kind: 7, timestamp: None },
        VarHeader { kind: 8, timestamp: Some(0x1122_3344) },
    ] {
        let f = enc.encode_with_header(&mut out, &hdr, &Raw, b"msg").unwrap();
        let (decoded, body) = VerifiedFrame::new(f).split_header::<VarHeader>().unwrap();
        assert_eq!((decoded, body.as_bytes()), (hdr, b"msg".as_slice()));
    }
    assert_eq!(
        VerifiedFrame::new(&[8, 1, 0xAA, 0xBB]).split_header::<VarHeader>(),
        Err(Truncated { available: 2, needed: 4 }),
    );
}

#[test]
fn custom_checksum_and_trailer_overflow() {
    struct XorChecksum;
    struct XorDigest(u8);

    impl ChecksumDigest for XorDigest {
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

    impl Checksum for XorChecksum {
        type Digest<'a> = XorDigest;
        const LEN: usize = 1;

        fn digest(&self) -> XorDigest {
            XorDigest(0)
        }
    }

    let check = XorChecksum;
    let enc = Encoder::with_checksum(NoFraming, &check);
    let mut too_small = [0u8; 3];
    assert_eq!(enc.encode(&mut too_small, &Raw, b"abc"), Err(EncodeError::Sink(BufferFull)));

    let mut wire = [0u8; 4];
    let frame = enc.encode(&mut wire, &Raw, b"abc").unwrap();
    assert_eq!(UnverifiedFrame::new(frame).verify(&check).unwrap().as_bytes(), b"abc");

    let n = frame.len();
    frame[n - 1] ^= 0xFF;
    assert_eq!(UnverifiedFrame::new(frame).verify(&check), Err(VerifyError::ChecksumMismatch));
    assert_eq!(
        UnverifiedFrame::new(&[]).verify(&check),
        Err(VerifyError::Truncated(Truncated { available: 0, needed: 1 })),
    );
    assert!(!check.verify(b"abc", &[]));
    assert!(!check.verify(b"abc", &[0x00, 0x00]));
    assert_eq!(UnverifiedFrame::new(&[]).verify(&NoChecksum).unwrap().as_bytes(), b"");
}

#[test]
fn custom_streaming_framer() {
    #[derive(Clone, Copy)]
    struct Delim(u8);

    struct DelimEnc<'a> {
        delim: u8,
        out:   &'a mut [u8],
        pos:   usize,
    }

    impl FrameEncoder for DelimEnc<'_> {
        fn encode(&mut self, input: &[u8]) -> Result<(), BufferFull> {
            let end = self.pos.checked_add(input.len()).ok_or(BufferFull)?;
            self.out.get_mut(self.pos..end).ok_or(BufferFull)?.copy_from_slice(input);
            self.pos = end;
            Ok(())
        }

        fn finalize(self) -> Result<usize, BufferFull> {
            *self.out.get_mut(self.pos).ok_or(BufferFull)? = self.delim;
            Ok(self.pos + 1)
        }
    }

    impl Framer for Delim {
        type Encoder<'a> = DelimEnc<'a>;

        fn max_encoded_len(&self, raw_len: usize) -> usize {
            raw_len.saturating_add(1)
        }

        fn begin<'a>(&'a self, out: &'a mut [u8]) -> Self::Encoder<'a> {
            DelimEnc { delim: self.0, out, pos: 0 }
        }
    }

    impl Deframer for Delim {
        type State = usize;
        const INIT: usize = 0;

        fn decode<'b>(
            &self,
            len: &mut usize,
            input: &mut &[u8],
            buf: &'b mut [u8],
        ) -> DeframeStatus<'b> {
            while let Some((&b, rest)) = input.split_first() {
                *input = rest;
                if b == self.0 {
                    let n = core::mem::replace(len, 0);
                    return DeframeStatus::Frame(&buf[..n]);
                }
                let Some(slot) = buf.get_mut(*len) else {
                    *len = 0;
                    return DeframeStatus::FrameTooLong;
                };
                *slot = b;
                *len += 1;
            }
            DeframeStatus::NeedMore
        }
    }

    let framing = Delim(b'\n');
    let enc = Encoder::new(framing);
    let mut dec = Decoder::new(framing, [0u8; 16]);
    let mut wire = [0u8; 16];
    let frame = enc.encode(&mut wire, &Raw, b"hello").unwrap();
    assert_eq!(frame, b"hello\n");
    assert_eq!(dec.next(&mut &*frame).unwrap().unwrap().skip_verify().as_bytes(), b"hello");

    // Infallible `EncodeError<Infallible>` converts directly into `BufferFull`.
    let res: Result<usize, BufferFull> =
        (|| Ok(enc.encode(&mut wire[..2], &Raw, b"hello")?.len()))();
    assert_eq!(res, Err(BufferFull));
}

#[test]
fn error_source_delegation_and_display() {
    #[derive(Debug)]
    struct InnerErr;
    impl fmt::Display for InnerErr {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("inner")
        }
    }
    impl Error for InnerErr {}

    #[derive(Debug)]
    struct OuterErr(InnerErr);
    impl fmt::Display for OuterErr {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("outer")
        }
    }
    impl Error for OuterErr {
        fn source(&self) -> Option<&(dyn Error + 'static)> {
            Some(&self.0)
        }
    }

    assert!(EncodeError::<Infallible>::Sink(BufferFull).source().is_none());
    assert!(VerifyError::from(Truncated { available: 2, needed: 4 }).source().is_none());

    let fmt_nested: EncodeError<OuterErr> = EncodeError::Format(OuterErr(InnerErr));
    let sink_nested: EncodeError<Infallible, OuterErr> = EncodeError::Sink(OuterErr(InnerErr));
    assert!(fmt_nested.source().is_some());
    assert!(sink_nested.source().is_some());

    assert_eq!(fmt_nested.to_string(), "format error: outer");
    assert_eq!(EncodeError::<Infallible>::Sink(BufferFull).to_string(), "buffer full");
    assert_eq!(
        VerifyError::from(Truncated { available: 2, needed: 4 }).to_string(),
        "frame truncated: got 2 bytes, need at least 4 bytes",
    );
    assert_eq!(
        DeframeError::FrameTooLong { capacity: 16 }.to_string(),
        "frame exceeds buffer capacity (16 bytes)",
    );
}
