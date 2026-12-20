use miniwire::prelude::*;
use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc};
use serde::{Deserialize, Serialize};

pub(crate) const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
pub(crate) const CRC_LEN: usize = <Le<Crc<u32>> as Checksum>::LEN;

const MAX_BODY_LEN: usize = 256;

pub const RX_BUF_LEN: usize = MAX_BODY_LEN + CRC_LEN;
pub const TX_BUF_LEN: usize = Cobs::max_encoded_len(RX_BUF_LEN);
pub const COBS_TX_LEN: usize = Cobs::max_encoded_len(MULTI_NO_ZERO.len());

pub const SMALL_MIXED: [u8; 32] = make_mixed::<32>();

/// Zero-free frame exercising `0xFF` COBS block boundaries.
pub const MULTI_NO_ZERO: [u8; 512] = make_no_zero::<512>();

/// Fits inside `miniwire`'s 32 B Postcard emit buffer.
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

/// Exceeds `miniwire`'s 32 B Postcard emit buffer.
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

pub const SMALL_MSG: SmallMsg<'static> =
    SmallMsg { sensor: "imu0", seq: 42, temp_mc: 24_350, flags: 0x0003 };

const LARGE_SAMPLES: [u8; 200] = make_mixed::<200>();

pub const LARGE_MSG: LargeMsg<'static> =
    LargeMsg { topic: "sensor/imu0/raw", seq: 1024, samples: &LARGE_SAMPLES };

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
