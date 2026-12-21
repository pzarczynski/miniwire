use miniwire::prelude::*;
use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc, Table};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

pub(crate) const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
pub(crate) const CRC32_T16: Le<Crc<u32, Table<16>>> =
    Le(Crc::<u32, Table<16>>::new(&CRC_32_ISO_HDLC));
pub(crate) const CRC_LEN: usize = <Le<Crc<u32>> as Checksum>::LEN;

const MAX_BODY_LEN: usize = 256;

pub const RX_BUF_LEN: usize = MAX_BODY_LEN + CRC_LEN;
pub const TX_BUF_LEN: usize = Cobs::max_encoded_len(RX_BUF_LEN);
pub const COBS_TX_LEN: usize = Cobs::max_encoded_len(MULTI_NO_ZERO.len());

pub const SMALL_MIXED: [u8; 32] = make_mixed::<32>();

pub const LARGE_MIXED: [u8; 512] = make_mixed::<512>();

/// Zero-free frame exercising `0xFF` COBS block boundaries.
pub const MULTI_NO_ZERO: [u8; 512] = make_no_zero::<512>();

/// Mostly-zero frame (~69% `0x00`) with short non-zero runs (0–2 B),
/// resembling sparse structs, small LE integers, and zero-padded buffers.
pub const ZERO_HEAVY: [u8; 512] = make_zero_heavy::<512>();

/// Compact telemetry message (~10 B serialized).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmallMsg<'a> {
    pub sensor:  &'a str,
    pub seq:     u32,
    pub temp_mc: i32,
    pub flags:   u16,
}

impl SmallMsg<'_> {
    #[inline]
    pub const fn summary(&self) -> (u32, i32, u16, usize) {
        (self.seq, self.temp_mc, self.flags, self.sensor.len())
    }
}

/// Larger message with a 200 B byte slice serialized via `serde`'s default `collect_seq`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LargeMsg<'a> {
    pub topic:   &'a str,
    pub seq:     u32,
    pub samples: &'a [u8],
}

impl LargeMsg<'_> {
    #[inline]
    pub const fn summary(&self) -> (u32, usize, usize) {
        (self.seq, self.topic.len(), self.samples.len())
    }
}

/// Zero-copy byte slice serialized via `serde::Serializer::serialize_bytes` (like `serde_bytes`)
/// instead of `collect_seq`, matching the same Postcard wire encoding.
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

/// Same wire format as [`LargeMsg`], but `samples` uses `serialize_bytes` instead of
/// `collect_seq`.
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

pub const SMALL_MSG: SmallMsg<'static> =
    SmallMsg { sensor: "imu0", seq: 42, temp_mc: 24_350, flags: 0x0003 };

const LARGE_SAMPLES: [u8; 200] = make_mixed::<200>();

pub const LARGE_MSG: LargeMsg<'static> =
    LargeMsg { topic: "sensor/imu0/raw", seq: 1024, samples: &LARGE_SAMPLES };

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

const fn make_no_zero<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    let mut i = 0;
    while i < N {
        out[i] = ((i % 255) + 1) as u8;
        i += 1;
    }
    out
}

const fn make_zero_heavy<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    let mut i = 0;
    while i < N {
        let m = i % 16;
        if matches!(m, 0 | 4 | 5 | 8 | 9) {
            let b = ((i * 29 + 7) & 0xFF) as u8;
            out[i] = if b == 0 { 1 } else { b };
        }
        i += 1;
    }
    out
}
