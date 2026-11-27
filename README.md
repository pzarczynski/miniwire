# miniwire

[![CI](https://github.com/pzarczynski/miniwire/actions/workflows/ci.yml/badge.svg)](https://github.com/pzarczynski/miniwire/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/miniwire.svg)](https://crates.io/crates/miniwire)
[![docs.rs](https://img.shields.io/docsrs/miniwire)](https://docs.rs/miniwire)
[![MSRV](https://img.shields.io/badge/MSRV-1.88-blue.svg)](https://doc.rust-lang.org/cargo/reference/manifest.html#the-rust-version-field)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://opensource.org/licenses/MPL-2.0)

Composable, sans-I/O wire-protocol pipeline for `no_std` Rust. Assemble byte-stream and datagram protocols from independent framing, header, payload, and checksum stages — with zero heap allocation, `#![forbid(unsafe_code)]`, and zero dependencies by default.

Designed to share one wire protocol across bare-metal MCUs (UART, USB-CDC, RS-485, radio, CAN-FD) and `std` hosts/gateways, with no async runtime or I/O trait lock-in (`embedded-io`, Embassy, RTIC, DMA ring buffers, `std::io`, Tokio).

```text
wire:   framing( header | payload | checksum )

TX:     header + serialize(value) + checksum  ->  frame (single pass)
RX:     bytes  ->  deframe  ->  verify  ->  split_header  ->  deserialize
```

## Design

- **Built for custom stages**: every stage is a small trait (`Encode`/`Decode` are 1 method each, `Header` is 2 methods for fixed or variable-length headers, `Checksum` provides default `verify`, and `Framer`/`Deframer` swap in any wire framing). Use the built-ins (`Cobs`, `crc`, `postcard`, `zerocopy`) or plug in your own in a few lines.
- **Single-pass TX, zero heap, no `unsafe`**: `FrameWriter` streams headers and serialized payloads directly into the framer and checksum digest in one pass with no intermediate scratch buffer. All buffers are caller-owned (`&mut [u8]` or `[u8; N]`), with `const` sizing helpers.
- **Explicit verification boundary**: `Decoder::next` yields an `UnverifiedFrame` (neither `Copy` nor `AsRef<[u8]>`) that must be consumed by `verify(&checksum)` or `skip_verify()` to obtain a `VerifiedFrame`.
- **Zero-copy decode & relay**: borrowed payloads (`&str`, `&[u8]`) decode directly out of the RX buffer; `VerifiedFrame` implements `AsRef<[u8]>`, so frames can be re-headed and relayed across transports via `&Raw` without deserializing the payload.
- **Streams and datagrams**: use `Cobs` + `Decoder` for streaming links (UART, USB-CDC, TCP) or `NoFraming` + `UnverifiedFrame::new` for packetized transports (UDP, radio, CAN-FD).

**Where it fits:** above raw primitives (`cobs`, `crc`, `postcard`) — handling composition, compile-time buffer sizing, verification state, and stream resync — and below full RPC/transport frameworks (`postcard-rpc`, `tokio-util::codec`), with no runtime, schema lock-in, or I/O coupling.

## Cargo Features

`default = []` enables only the zero-dependency core (`Cobs`, `NoFraming`, `NoChecksum`, `Raw`, `Le`/`Be` and primitive/`[u8; N]` headers).

| Feature    | Enables                                                                                                      | Re-export                       |
| ---------- | ------------------------------------------------------------------------------------------------------------ | ------------------------------- |
| `crc`      | `Checksum` impls for `crc::Crc` (`u8` directly; `u8`–`u128` via `Le`/`Be`; `NoTable`, `Table<1>`, `Table<16>`) | `miniwire::reexports::crc`      |
| `postcard` | `Postcard` format (`serde` `Encode`/`Decode`, rejects trailing bytes)                                        | `miniwire::reexports::postcard` |
| `zerocopy` | `Zerocopy<T>` typed wire `Header` wrapper (`TryFromBytes + IntoBytes + Immutable`)                           | `miniwire::reexports::zerocopy` |

```toml
[dependencies]
miniwire = { version = "0.1", features = ["crc", "postcard"] }
serde    = { version = "1", default-features = false, features = ["derive"] }
```

## Quick Start

COBS framing + little-endian CRC-32 + `Le<u16>` channel header + borrowed Postcard payload, with compile-time buffer sizing:

```rust
use miniwire::prelude::*;
use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc};
use serde::{Deserialize, Serialize};

const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
const ENCODER: Encoder<Cobs, &Le<Crc<u32>>> = Encoder::with_checksum(Cobs, &CRC32);

const MAX_BODY: usize = 64;
const RX_BUF: usize = MAX_BODY + <Le<Crc<u32>> as Checksum>::LEN;
const TX_BUF: usize = Cobs::max_encoded_len(RX_BUF);

#[derive(Serialize, Deserialize)]
struct Reading<'a> {
    sensor:  &'a str,
    temp_mc: i32,
}

let mut tx = [0u8; TX_BUF];
let len = ENCODER
    .encode_with_header(
        &mut tx,
        &Le(1u16),
        &Postcard,
        &Reading { sensor: "imu0", temp_mc: 24_350 },
    )
    .unwrap();

let mut decoder = Decoder::new(Cobs, [0u8; RX_BUF]);
for mut chunk in tx[..len].chunks(8) {
    while let Some(res) = decoder.next(&mut chunk) {
        let verified = res.unwrap().verify(&CRC32).unwrap();
        let (channel, body) = verified.split_header::<Le<u16>>().unwrap();
        let reading: Reading<'_> = body.decode(&Postcard).unwrap();
        assert_eq!((channel.into_inner(), reading.sensor, reading.temp_mc), (1, "imu0", 24_350));
    }
}
```

### Datagrams & Multi-Part Frames

- **Unframed datagrams**: encode with `Encoder::with_checksum(NoFraming, &CRC32)` and decode directly from a received slice via `UnverifiedFrame::new(datagram).verify(&CRC32)`.
- **Multi-part frames**: use `Encoder::frame(&mut out, |w| { w.header(&outer)?; w.header(&inner)?; w.payload(&Postcard, &msg) })` to stream multiple headers, raw slices (`w.bytes`), and formatted payloads through a single framing/checksum pass.
- **Fast-path filtering**: call `UnverifiedFrame::peek_header` to inspect a routing header before spending CPU on checksum verification (note: peeked bytes are unauthenticated; always `verify` before trusting).

## Custom Stages

Every pipeline stage can be replaced independently with minimal boilerplate:

- **`Checksum` + `ChecksumDigest`**: wrap a hardware CRC peripheral, Fletcher/XOR checksum, or cryptographic MAC (override `verify` for constant-time comparison).
- **`Encode` / `Decode`**: 1 method each — plug in `minicbor`, `rkyv`, `ssmarshal`, or hand-packed binary codecs.
- **`Header`**: 2 methods (`encode` via a byte-slice closure, `decode` returning `(Self, &[u8])`), supporting both fixed-size and variable-length headers.
- **`Framer` / `Deframer`**: swap in SLIP, HDLC, length-prefixed framing, or a custom delimiter scheme.

For example, implementing a custom XOR-8 checksum and a custom payload codec takes only a few lines and requires no optional features:

```rust
use core::convert::Infallible;
use miniwire::checksum::{Checksum, ChecksumDigest};
use miniwire::error::{EncodeError, Truncated};
use miniwire::format::{Decode, Encode};
use miniwire::prelude::*;

struct Xor8;
struct Xor8Digest(u8);

impl ChecksumDigest for Xor8Digest {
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

impl Checksum for Xor8 {
    type Digest<'a> = Xor8Digest;
    const LEN: usize = 1;
    fn digest(&self) -> Xor8Digest {
        Xor8Digest(0)
    }
    // `verify` is provided by default; override for constant-time MAC checks.
}

struct BeU32;

impl Encode<u32> for BeU32 {
    type Error = Infallible;
    fn encode<E, F>(&self, value: &u32, mut emit: F) -> Result<(), EncodeError<Infallible, E>>
    where
        F: FnMut(&[u8]) -> Result<(), E>,
    {
        emit(&value.to_be_bytes()).map_err(EncodeError::Sink)
    }
}

impl Decode<'_, u32> for BeU32 {
    type Error = Truncated;
    fn decode(&self, bytes: &[u8]) -> Result<u32, Truncated> {
        let raw: [u8; 4] = bytes
            .try_into()
            .map_err(|_| Truncated { available: bytes.len(), needed: 4 })?;
        Ok(u32::from_be_bytes(raw))
    }
}

let mut tx = [0u8; Cobs::max_encoded_len(4 + Xor8::LEN)];
let len = Encoder::with_checksum(Cobs, Xor8)
    .encode(&mut tx, &BeU32, &0xDEAD_BEEFu32)
    .unwrap();

let mut dec = Decoder::new(Cobs, [0u8; 4 + Xor8::LEN]);
let mut wire = &tx[..len];
let frame = dec.next(&mut wire).unwrap().unwrap().verify(&Xor8).unwrap();
assert_eq!(frame.decode(&BeU32).unwrap(), 0xDEAD_BEEF);
```

## Wire Format Notes

- **COBS**: encodes minimal COBS (omits the redundant trailing `0x01` after a `0xFF` block; empty frame is `[0x01, 0x00]`). The deframer accepts both minimal and classic COBS, skips idle leading `0x00` bytes, and resynchronizes on the next `0x00` delimiter after `FrameTooLong` or `InvalidFraming`.
- **Explicit endianness**: multi-byte integer headers and multi-byte CRCs require `Le<T>` or `Be<T>` so wire byte order is always explicit.
- **Postcard**: decoding uses `take_from_bytes` and returns `PostcardError::TrailingBytes` if unconsumed bytes remain in the frame.

## Examples

```sh
cargo run --example basic
cargo run --example telemetry --features crc,postcard
cargo run --example routing_and_relay --all-features
```

## MSRV & License

- **MSRV**: Rust `1.88` (Edition 2024).
- **License**: [MPL-2.0](https://opensource.org/licenses/MPL-2.0).
