use core::convert::Infallible;
use core::error::Error;

use miniwire::error::{BufferFull, EncodeError, PostcardError};
use miniwire::prelude::*;
use miniwire::reexports::postcard;
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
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
fn round_trip_borrowed_and_large_payload() {
    let enc = Encoder::new(NoFraming);
    let mut out = [0u8; 128];

    let msg = BorrowedMsg { tag: "sensor-a", payload: b"\x00\x01\x02" };
    let n = enc.encode(&mut out, &Postcard, &msg).unwrap();
    let decoded: BorrowedMsg<'_> = VerifiedFrame::new(&out[..n]).decode(&Postcard).unwrap();
    assert_eq!(decoded, msg);

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct LargeMsg<'a> {
        prefix: [u8; 20],
        mid:    &'a [u8],
        tail:   [u8; 20],
    }

    let large = LargeMsg { prefix: [0x11; 20], mid: &[0x22; 40], tail: [0x33; 20] };
    let n = enc.encode(&mut out, &Postcard, &large).unwrap();
    let decoded: LargeMsg<'_> = VerifiedFrame::new(&out[..n]).decode(&Postcard).unwrap();
    assert_eq!(decoded, large);
}

#[test]
fn decode_errors_trailing_and_truncated() {
    let msg = Telemetry { id: 1, temp: -2, flags: 3 };
    let mut bytes = Vec::new();
    Postcard
        .encode(&msg, |chunk| {
            bytes.extend_from_slice(chunk);
            Ok::<(), Infallible>(())
        })
        .unwrap();

    // Truncated input -> PostcardError::Postcard
    let err = Decode::<Telemetry>::decode(&Postcard, &bytes[..1]).unwrap_err();
    assert!(matches!(err, PostcardError::Postcard(postcard::Error::DeserializeUnexpectedEnd)));
    assert_eq!(err.to_string(), postcard::Error::DeserializeUnexpectedEnd.to_string());
    assert!(err.source().is_none());

    // Extra bytes after a valid value -> PostcardError::TrailingBytes
    bytes.extend_from_slice(&[0xDE, 0xAD]);
    let trailing = Decode::<Telemetry>::decode(&Postcard, &bytes).unwrap_err();
    assert_eq!(trailing, PostcardError::TrailingBytes(2));
    assert_eq!(trailing.to_string(), "trailing bytes after value (2 bytes)");
    assert!(trailing.source().is_none());
}

#[test]
fn encode_sink_and_format_errors_and_short_circuit() {
    #[derive(Debug, PartialEq, Eq)]
    struct CustomSinkErr(u8);

    let msg = Telemetry { id: 9, temp: 42, flags: 0xAA };
    assert_eq!(Postcard.encode(&msg, |_| Err(BufferFull)), Err(EncodeError::Sink(BufferFull)));
    assert_eq!(
        Postcard.encode(&msg, |_| Err(CustomSinkErr(9))),
        Err(EncodeError::Sink(CustomSinkErr(9)))
    );

    // Format error when Serialize fails without hitting the sink.
    struct FailingSerialize;
    impl Serialize for FailingSerialize {
        fn serialize<S: serde::Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("bad value"))
        }
    }
    assert_eq!(
        Postcard.encode(&FailingSerialize, |_| Ok::<(), BufferFull>(())),
        Err(EncodeError::Format(postcard::Error::SerdeSerCustom)),
    );

    // Once the sink fails, further emit calls are suppressed and the sink error wins.
    struct IgnoringErrors;
    impl Serialize for IgnoringErrors {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            use serde::ser::SerializeTuple;
            let mut tup = serializer.serialize_tuple(64)?;
            for i in 0..64u8 {
                let _ = tup.serialize_element(&i);
            }
            tup.end()
        }
    }

    let mut calls = 0u8;
    let res = Postcard.encode(&IgnoringErrors, |_| {
        calls += 1;
        Err(BufferFull)
    });
    assert_eq!(res, Err(EncodeError::Sink(BufferFull)));
    assert_eq!(calls, 1);
}
