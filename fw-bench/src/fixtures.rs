//! Shared `#![no_std]` fixtures (subset of `benchmarks::fixtures`, which uses `std`).

use miniwire::prelude::*;
use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

pub const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
pub const CRC_LEN: usize = <Le<Crc<u32>> as Checksum>::LEN;

const MAX_BODY_LEN: usize = 256;
pub const RX_BUF_LEN: usize = MAX_BODY_LEN + CRC_LEN;
pub const TX_BUF_LEN: usize = Cobs::max_encoded_len(RX_BUF_LEN);

pub const SMALL_MIXED: [u8; 32] = make_mixed::<32>();

/// Zero-copy byte slice serialized via `serialize_bytes` (matching `benchmarks::fixtures`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawBytes<'a>(pub &'a [u8]);

impl Serialize for RawBytes<'_> {
    #[inline]
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0)
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for RawBytes<'a> {
    #[inline]
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BytesVisitor;
        impl<'de> de::Visitor<'de> for BytesVisitor {
            type Value = &'de [u8];

            fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str("a borrowed byte slice")
            }

            #[inline]
            fn visit_borrowed_bytes<E: de::Error>(self, v: &'de [u8]) -> Result<Self::Value, E> {
                Ok(v)
            }
        }
        deserializer.deserialize_bytes(BytesVisitor).map(RawBytes)
    }
}

/// ~220 B payload with a 200 B byte slice using `serialize_bytes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LargeBytesMsg<'a> {
    pub topic:   &'a str,
    pub seq:     u32,
    pub samples: RawBytes<'a>,
}

impl LargeBytesMsg<'_> {
    #[inline]
    pub const fn summary(&self) -> (u32, usize, usize) {
        (self.seq, self.topic.len(), self.samples.0.len())
    }
}

const LARGE_SAMPLES: [u8; 200] = make_mixed::<200>();

pub const LARGE_BYTES_MSG: LargeBytesMsg<'static> =
    LargeBytesMsg { topic: "sensor/imu0/raw", seq: 1024, samples: RawBytes(&LARGE_SAMPLES) };

const fn make_mixed<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    let mut i = 0;
    while i < N {
        let b = ((i * 37 + 13) & 0xFF) as u8;
        out[i] = if i % 11 == 0 {
            0
        } else if b == 0 {
            1
        } else {
            b
        };
        i += 1;
    }
    out
}
