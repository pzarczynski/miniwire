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
fn round_trip_borrowed_and_streaming_large_payload() {
    let mut out = [0u8; 128];
    let msg = BorrowedMsg { tag: "sensor-a", payload: b"\x00\x01\x02" };
    let wire = Encoder::new(NoFraming).encode(&mut out, &Postcard, &msg).unwrap();
    assert_eq!(VerifiedFrame::new(wire).decode::<BorrowedMsg<'_>, _>(&Postcard).unwrap(), msg);

    // Payload exceeding `EmitFlavor`'s 32 B buffer through a streaming writer.
    struct VecWriter<'a>(&'a mut Vec<u8>);
    impl Writer for VecWriter<'_> {
        type Error = Infallible;

        fn write(&mut self, bytes: &[u8]) -> Result<(), Infallible> {
            self.0.extend_from_slice(bytes);
            Ok(())
        }
    }

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct LargeMsg<'a> {
        prefix: [u8; 20],
        mid:    &'a [u8],
        tail:   [u8; 20],
    }

    let large = LargeMsg { prefix: [0x11; 20], mid: &[0x22; 40], tail: [0x33; 20] };
    // Exercise the `encode_to_slice()` fast path with a payload exceeding `EmitFlavor`'s 32 B buffer.
    let wire = Encoder::new(NoFraming).encode(&mut out, &Postcard, &large).unwrap();
    assert_eq!(VerifiedFrame::new(wire).decode::<LargeMsg<'_>, _>(&Postcard).unwrap(), large);

    let mut bytes = Vec::new();
    Postcard.encode(&large, &mut VecWriter(&mut bytes)).unwrap();
    assert_eq!(Decode::<LargeMsg<'_>>::decode(&Postcard, &bytes).unwrap(), large);

    let truncated = Decode::<LargeMsg<'_>>::decode(&Postcard, &bytes[..1]).unwrap_err();
    assert!(matches!(
        truncated,
        PostcardError::Postcard(postcard::Error::DeserializeUnexpectedEnd)
    ));
    assert!(truncated.source().is_none());
    bytes.extend_from_slice(&[0xDE, 0xAD]);
    let trailing = Decode::<LargeMsg<'_>>::decode(&Postcard, &bytes).unwrap_err();
    assert_eq!(trailing, PostcardError::TrailingBytes(2));
    assert!(trailing.source().is_none());
    assert_eq!(trailing.to_string(), "trailing bytes after value (2 bytes)");
}

#[test]
fn encode_errors_short_circuit_and_slice_path() {
    struct FnWriter<F>(F);
    impl<E, F: FnMut(&[u8]) -> Result<(), E>> Writer for FnWriter<F> {
        type Error = E;

        fn write(&mut self, bytes: &[u8]) -> Result<(), E> {
            (self.0)(bytes)
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    struct CustomSinkErr(u8);

    let msg = Telemetry { id: 9, temp: 42, flags: 0xAA };
    assert_eq!(
        Postcard.encode(&msg, &mut FnWriter(|_: &[u8]| Err(CustomSinkErr(9)))),
        Err(EncodeError::Sink(CustomSinkErr(9)))
    );

    struct FailingSerialize;
    impl Serialize for FailingSerialize {
        fn serialize<S: serde::Serializer>(&self, _s: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("bad value"))
        }
    }
    assert_eq!(
        Postcard.encode(&FailingSerialize, &mut FnWriter(|_: &[u8]| Ok::<(), BufferFull>(()))),
        Err(EncodeError::Format(postcard::Error::SerdeSerCustom)),
    );

    // After the first sink error, later writes are suppressed.
    struct IgnoringErrors;
    impl Serialize for IgnoringErrors {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            use serde::ser::SerializeTuple;
            let mut tup = s.serialize_tuple(64)?;
            for i in 0..64u8 {
                let _ = tup.serialize_element(&i);
            }
            tup.end()
        }
    }

    let mut calls = 0u8;
    let res = Postcard.encode(
        &IgnoringErrors,
        &mut FnWriter(|_: &[u8]| {
            calls += 1;
            Err(BufferFull)
        }),
    );
    assert_eq!((res, calls), (Err(EncodeError::Sink(BufferFull)), 1));

    let mut small = [0u8; 2];
    assert_eq!(Postcard.encode_to_slice(&msg, &mut small), Err(EncodeError::Sink(BufferFull)));

    let mut ok_buf = [0u8; 16];
    assert_eq!(
        Postcard.encode_to_slice(&FailingSerialize, &mut ok_buf),
        Err(EncodeError::Format(postcard::Error::SerdeSerCustom)),
    );
}
