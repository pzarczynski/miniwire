use core::error::Error;

use miniwire::error::{Truncated, ZerocopyError};
use miniwire::prelude::*;
use miniwire::reexports::zerocopy::little_endian::U16;
use zerocopy::{Immutable, IntoBytes, TryFromBytes};

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromBytes, IntoBytes, Immutable)]
#[repr(u8)]
enum Kind {
    Telemetry = 1,
    Ping      = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromBytes, IntoBytes, Immutable)]
#[repr(C)]
struct WireHdr {
    kind:  Kind,
    flags: u8,
    seq:   U16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromBytes, IntoBytes, Immutable)]
#[repr(C)]
struct AlignedHdr {
    a: u32,
    b: u32,
}

#[test]
fn zerocopy_struct_enum_and_errors() {
    let enc = Encoder::new(NoFraming);
    let mut out = [0u8; 32];

    for (kind, payload) in [(Kind::Telemetry, b"payload".as_slice()), (Kind::Ping, b"".as_slice())]
    {
        let hdr = Zerocopy::new(WireHdr { kind, flags: 0x80, seq: U16::new(512) });
        let len = enc.encode_with_header(&mut out, &hdr, &Raw, payload).unwrap();
        let (decoded, body) =
            VerifiedFrame::new(&out[..len]).split_header::<Zerocopy<WireHdr>>().unwrap();
        assert_eq!(decoded, hdr);
        assert_eq!(decoded.into_inner().kind, kind);
        assert_eq!(body.as_bytes(), payload);
    }

    // Invalid enum discriminant (0xFF) -> InvalidValue.
    let err = VerifiedFrame::new(&[0xFF, 0x00, 0x01, 0x00, b'x'])
        .split_header::<Zerocopy<WireHdr>>()
        .unwrap_err();
    assert_eq!(err, ZerocopyError::InvalidValue);
    assert_eq!(err.to_string(), "invalid header bit pattern");
    assert!(err.source().is_none());

    // Truncated header -> Truncated with exact counts.
    let err = VerifiedFrame::new(&[0x01, 0x00]).split_header::<Zerocopy<WireHdr>>().unwrap_err();
    assert_eq!(err, ZerocopyError::Truncated(Truncated { available: 2, needed: 4 }));
    assert_eq!(err.to_string(), "header truncated: got 2 bytes, need at least 4 bytes");
    assert!(err.source().is_none());
}

#[test]
fn zerocopy_unaligned_slice_and_zst() {
    // Type with align_of > 1 decodes cleanly from an unaligned slice offset.
    assert!(core::mem::align_of::<AlignedHdr>() >= 4);
    let hdr = Zerocopy::new(AlignedHdr { a: 0x1122_3344, b: 0x5566_7788 });
    let mut buf = [0u8; 16];
    let n = Encoder::new(NoFraming).encode_with_header(&mut buf[1..], &hdr, &Raw, b"tail").unwrap();
    let (decoded, body) =
        VerifiedFrame::new(&buf[1..1 + n]).split_header::<Zerocopy<AlignedHdr>>().unwrap();
    assert_eq!((decoded, body.as_bytes()), (hdr, b"tail".as_slice()));

    // Zero-sized header works cleanly.
    let (zst, body) = VerifiedFrame::new(b"abc").split_header::<Zerocopy<()>>().unwrap();
    assert_eq!((zst, body.as_bytes()), (Zerocopy(()), b"abc".as_slice()));
}
