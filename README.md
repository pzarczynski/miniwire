# miniwire

[![CI](https://github.com/pzarczynski/miniwire/actions/workflows/ci.yml/badge.svg)](https://github.com/pzarczynski/miniwire/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/miniwire.svg)](https://crates.io/crates/miniwire)
[![docs.rs](https://img.shields.io/docsrs/miniwire)](https://docs.rs/miniwire)
[![no_std](https://img.shields.io/badge/no__std-compatible-brightgreen.svg)](https://docs.rust-lang.org/reference/names/preludes.html#no_std)
[![MSRV](https://img.shields.io/badge/MSRV-1.88-blue.svg)](https://doc.rust-lang.org/cargo/reference/manifest.html#the-rust-version-field)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://opensource.org/licenses/MPL-2.0)

`miniwire` is a `no_std`, zero-allocation wire-protocol crate for bare-metal and `std` targets. It composes framing, headers, checksums, and payload codecs over caller-owned buffers (`&mut [u8]` or `[u8; N]`), with `#![forbid(unsafe_code)]`, zero default dependencies, and no runtime or I/O trait lock-in.

## Usage

### 1. Define a pipeline and buffer sizes

`const` sizing helpers let you allocate fixed buffers without magic numbers:

```rust
use miniwire::prelude::*;
use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc};

const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
const ENCODER: Encoder<Cobs, &Le<Crc<u32>>> = Encoder::with_checksum(Cobs, &CRC32);

const MAX_BODY: usize = 64;
const RX_BUF: usize = MAX_BODY + <Le<Crc<u32>> as Checksum>::LEN;
const TX_BUF: usize = Cobs::max_encoded_len(RX_BUF);
```

### 2. Encode a frame

For `Cobs` and `NoFraming`, `encode` and `encode_with_header` frame in place inside `tx` with no scratch buffer. The returned slice may begin after `tx[0]` to avoid shifting bytes; use `frame` for tightly-sized buffers or packing multiple frames sequentially from index `0`:

```rust
# use miniwire::prelude::*;
# use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc};
# use serde::{Deserialize, Serialize};
# const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
# const ENCODER: Encoder<Cobs, &Le<Crc<u32>>> = Encoder::with_checksum(Cobs, &CRC32);
# const RX_BUF: usize = 64 + <Le<Crc<u32>> as Checksum>::LEN;
# const TX_BUF: usize = Cobs::max_encoded_len(RX_BUF);
#[derive(Serialize, Deserialize)]
struct Reading<'a> {
    sensor:  &'a str,
    temp_mc: i32,
}

let mut tx = [0u8; TX_BUF];
let wire = ENCODER
    .encode_with_header(&mut tx, &Le(1u16), &Postcard, &Reading { sensor: "imu0", temp_mc: 24_350 })
    .unwrap();
```

### 3. Decode a stream

`Decoder::next` returns an `UnverifiedFrame` (neither `Copy` nor `AsRef<[u8]>`), which must be consumed by `verify` or `skip_verify` before decoding or relaying. Borrowed payloads decode directly out of the decoder buffer:

```rust
# use miniwire::prelude::*;
# use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc};
# use serde::{Deserialize, Serialize};
# const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
# const ENCODER: Encoder<Cobs, &Le<Crc<u32>>> = Encoder::with_checksum(Cobs, &CRC32);
# const RX_BUF: usize = 64 + <Le<Crc<u32>> as Checksum>::LEN;
# const TX_BUF: usize = Cobs::max_encoded_len(RX_BUF);
# #[derive(Serialize, Deserialize)]
# struct Reading<'a> { sensor: &'a str, temp_mc: i32 }
# let mut tx = [0u8; TX_BUF];
# let wire = ENCODER.encode_with_header(&mut tx, &Le(1u16), &Postcard, &Reading { sensor: "imu0", temp_mc: 24_350 }).unwrap();
let mut decoder = Decoder::new(Cobs, [0u8; RX_BUF]);

for mut chunk in wire.chunks(8) {
    while let Some(res) = decoder.next(&mut chunk) {
        let verified = res.unwrap().verify(&CRC32).unwrap();
        let (channel, body) = verified.split_header::<Le<u16>>().unwrap();
        let reading: Reading<'_> = body.decode(&Postcard).unwrap();
        assert_eq!((channel.into_inner(), reading.sensor, reading.temp_mc), (1, "imu0", 24_350));
    }
}
```

### Datagrams

For packetized transports (UDP, radio, CAN-FD), use `NoFraming` on TX and `UnverifiedFrame::new` on RX:

```rust
# use miniwire::prelude::*;
# use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc};
# const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
# let mut tx = [0u8; 32];
let wire = Encoder::with_checksum(NoFraming, &CRC32).encode(&mut tx, &Raw, b"ping").unwrap();
let body = UnverifiedFrame::new(wire).verify(&CRC32).unwrap();
assert_eq!(body.as_bytes(), b"ping");
```

### Multi-part frames

Use `frame` to combine multiple headers and raw or formatted payloads:

```rust
# use miniwire::prelude::*;
# use miniwire::reexports::crc::{CRC_32_ISO_HDLC, Crc};
# const CRC32: Le<Crc<u32>> = Le(Crc::<u32>::new(&CRC_32_ISO_HDLC));
# const ENCODER: Encoder<Cobs, &Le<Crc<u32>>> = Encoder::with_checksum(Cobs, &CRC32);
# let mut tx = [0u8; 64];
let n = ENCODER
    .frame(&mut tx, |w| {
        w.header(&0xAAu8)?;
        w.header(&Le(7u16))?;
        w.bytes(b"raw")
    })
    .unwrap();
# assert!(n > 0);
```

### Custom stages

`Encode` and `Header` write through `Writer`, so wrapping another codec only takes `write`:

```rust
# use core::convert::Infallible;
# use miniwire::error::EncodeError;
# use miniwire::format::{Encode, Writer};
struct BeU32;

impl Encode<u32> for BeU32 {
    type Error = Infallible;

    fn encode<W: Writer + ?Sized>(
        &self,
        value: &u32,
        out: &mut W,
    ) -> Result<(), EncodeError<Infallible, W::Error>> {
        out.write(&value.to_be_bytes()).map_err(EncodeError::Sink)
    }
}
```

See [examples/custom_stages.rs](examples/custom_stages.rs) for a complete custom checksum and codec, and [examples/routing_and_relay.rs](examples/routing_and_relay.rs) for `peek_header` filtering and zero-copy relay via `VerifiedFrame: AsRef<[u8]>`.

## Benchmarks

Host medians (x86-64 Linux, `large_bytes`: ~220 B payload with a 200 B byte slice). `naive_cobs` runs separate `postcard`, `crc`, and `cobs` calls over a scratch buffer; `opt` is a hand-tuned baseline using the same CRC table.

| Pipeline | CRC table   |    `opt` | `miniwire` | `naive_cobs` |
| -------- | ----------- | -------: | ---------: | -----------: |
| TX       | `Table<1>`  | 447.2 ns |   532.2 ns |     627.2 ns |
| TX       | `Table<16>` | 224.7 ns |   209.7 ns |     294.7 ns |
| RX       | `Table<1>`  | 527.2 ns |   547.2 ns |     782.2 ns |
| RX       | `Table<16>` | 165.3 ns |   229.7 ns |     446.0 ns |

Full tables and notes are in [benchmarks/README.md](benchmarks/README.md).

## Cargo features

No features are enabled by default.

| Feature    | Enables                                                                  | Re-export                       |
| ---------- | ------------------------------------------------------------------------ | ------------------------------- |
| `crc`      | `Checksum` impls for `crc::Crc` (`u8`–`u128`, `NoTable`/`Table<1>`/`16`) | `miniwire::reexports::crc`      |
| `postcard` | `Postcard` `serde` codec (rejects trailing bytes)                        | `miniwire::reexports::postcard` |
| `zerocopy` | `Zerocopy<T>` typed wire header wrapper                                  | `miniwire::reexports::zerocopy` |

```toml
[dependencies]
miniwire = { version = "0.1", features = ["crc", "postcard"] }
serde    = { version = "1", default-features = false, features = ["derive"] }
```

## Wire format notes

- `Cobs` emits minimal COBS, accepts both minimal and classic on decode, skips idle `0x00` bytes, and resyncs on the next `0x00` after errors.
- Multi-byte integer headers and CRCs require `Le<T>` or `Be<T>` so byte order is explicit.
- `peek_header` runs before checksum verification; always call `verify` before trusting decoded bytes.

## Examples

```sh
cargo run --example basic
cargo run --example custom_stages
cargo run --example telemetry --features crc,postcard
cargo run --example routing_and_relay --all-features
```

## Changelog

See [CHANGELOG.md](CHANGELOG.md) for release notes.

## License

Licensed under [MPL-2.0](https://opensource.org/licenses/MPL-2.0). Minimum supported Rust version: `1.88` (Edition 2024).
