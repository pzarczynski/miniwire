//! Composable, sans-I/O wire-protocol pipeline for `no_std` Rust.
//!
//! Assemble byte-stream and datagram pipelines from independent framing, header, payload, and
//! checksum stages — with single-pass TX, zero heap allocation, `#![forbid(unsafe_code)]`, and
//! small traits for plugging in custom framing, checksums, headers, or codecs.
//!
//! ```text
//! wire:   framing( header | payload | checksum )
//!
//! TX:     header + serialize(value) + checksum  ->  frame (single pass)
//! RX:     bytes  ->  deframe  ->  verify  ->  split_header  ->  deserialize
//! ```
//!
//! # Architecture
//!
//! | Stage        | TX                          | RX                                                    |
//! | ------------ | --------------------------- | ----------------------------------------------------- |
//! | Framing      | [`Encoder`] + [`Framer`](framing::Framer) ([`Cobs`], [`NoFraming`]) | [`Decoder`] + [`Deframer`](framing::Deframer) (streams) or [`UnverifiedFrame::new`] (datagrams) |
//! | Verification | [`Checksum`](checksum::Checksum) ([`NoChecksum`], `crc::Crc`) | [`UnverifiedFrame::verify`] / [`UnverifiedFrame::skip_verify`] -> [`VerifiedFrame`] |
//! | Headers      | [`Header`](header::Header) (`u8`/`i8`, [`Le`]/[`Be`], `[u8; N]`, `Zerocopy`) | [`VerifiedFrame::split_header`] / [`UnverifiedFrame::peek_header`] |
//! | Payloads     | [`Encode`](format::Encode) ([`Raw`], `Postcard`) | [`VerifiedFrame::decode`] (zero-copy borrows from RX buffer) |
//!
//! Size RX buffers to `MAX_BODY + C::LEN` (deframed body plus
//! [`Checksum::LEN`](checksum::Checksum::LEN) trailer) and TX buffers with
//! [`Cobs::max_encoded_len`] for compile-time allocation.
//!
//! ```
//! use miniwire::prelude::*;
//!
//! const MAX_BODY: usize = 32;
//! const TX_BUF: usize = Cobs::max_encoded_len(MAX_BODY);
//!
//! let encoder = Encoder::new(Cobs);
//! let mut tx = [0u8; TX_BUF];
//! let len = encoder.encode_with_header(&mut tx, &Le(1u16), &Raw, b"hello\x00world").unwrap();
//!
//! let mut decoder = Decoder::new(Cobs, [0u8; MAX_BODY]);
//! for mut chunk in tx[..len].chunks(4) {
//!     while let Some(res) = decoder.next(&mut chunk) {
//!         let frame = res.unwrap().skip_verify();
//!         let (channel, body) = frame.split_header::<Le<u16>>().unwrap();
//!         assert_eq!(channel.into_inner(), 1);
//!         assert_eq!(body.as_bytes(), b"hello\x00world");
//!     }
//! }
//! ```
//!
//! # Cargo Features
//!
//! `default = []` enables only the dependency-free core. Optional dependencies are re-exported
//! under `reexports` (see its docs regarding derive macros).
//!
//! | Feature    | Enables                                                                               |
//! | ---------- | ------------------------------------------------------------------------------------- |
//! | `crc`      | [`checksum::Checksum`] impls for `crc::Crc` (`u8`, and `u8`–`u128` via [`Le`]/[`Be`]) |
//! | `postcard` | `Postcard` `serde` format (streaming encode, rejects trailing bytes)                  |
//! | `zerocopy` | `Zerocopy` typed wire header wrapper (`TryFromBytes + IntoBytes + Immutable`)         |

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

macro_rules! transparent_wrapper {
    ($(
        $(#[$meta:meta])*
        $vis:vis struct $name:ident;
    )*) => { $(
        $(#[$meta])*
        #[repr(transparent)]
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        $vis struct $name<T>(pub T);

        impl<T> $name<T> {
            /// Wraps `value`.
            #[inline]
            #[must_use]
            pub const fn new(value: T) -> Self {
                Self(value)
            }

            /// Unwraps and returns the inner value.
            #[inline]
            #[must_use]
            pub fn into_inner(self) -> T {
                self.0
            }
        }

        impl<T> From<T> for $name<T> {
            #[inline]
            fn from(value: T) -> Self {
                Self(value)
            }
        }
    )* };
}

pub(crate) use transparent_wrapper;

mod decode;
mod encode;
mod endian;

pub mod checksum;
pub mod error;
pub mod format;
pub mod framing;
pub mod header;

/// Re-exports of enabled optional dependencies for version alignment.
///
/// Derive macros for `serde` and `zerocopy` are not enabled by `miniwire` (which uses
/// `default-features = false`), so add those crates directly with `features = ["derive"]` when
/// deriving traits on your own types.
#[cfg(any(feature = "crc", feature = "postcard", feature = "zerocopy"))]
pub mod reexports {
    #[cfg(feature = "crc")]
    pub use ::crc;
    #[cfg(feature = "postcard")]
    pub use ::postcard;
    #[cfg(feature = "zerocopy")]
    pub use ::zerocopy;
}

pub use checksum::NoChecksum;
pub use decode::{Decoder, UnverifiedFrame, VerifiedFrame};
pub use encode::{Encoder, FrameWriter};
pub use endian::{Be, Le};
#[cfg(feature = "postcard")]
pub use format::Postcard;
pub use format::Raw;
pub use framing::{Cobs, NoFraming};
#[cfg(feature = "zerocopy")]
pub use header::Zerocopy;

/// Common types and traits re-exported for convenient glob imports.
pub mod prelude {
    #[cfg(feature = "postcard")]
    pub use crate::Postcard;
    #[cfg(feature = "zerocopy")]
    pub use crate::Zerocopy;
    pub use crate::checksum::Checksum;
    pub use crate::format::{Decode, Encode};
    pub use crate::framing::{Deframer, Framer};
    pub use crate::header::Header;
    pub use crate::{
        Be, Cobs, Decoder, Encoder, Le, NoChecksum, NoFraming, Raw, UnverifiedFrame, VerifiedFrame,
    };
}

#[cfg(all(doctest, feature = "crc", feature = "postcard"))]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctest;
