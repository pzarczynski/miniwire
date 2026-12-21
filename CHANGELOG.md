# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Added `format::Writer` (re-exported in `prelude`) as a single-method streaming sink trait for `Encode` and `Header`.
- Added `Encode::encode_to_slice` for direct slice encoding without streaming fallback code (overridden for `Raw` and `Postcard`).
- Added `Framer::{IN_PLACE_TAIL, in_place_head, finish_in_place}` with default streaming fallbacks, implemented for `Cobs` and `NoFraming`.
- Added `examples/custom_stages.rs`, host benchmark results in `benchmarks/README.md` and `README.md`, and the Cortex-M4F `fw-bench/` size/stack/DWT benchmark crate.

### Changed

- **Breaking:** `Encode::encode` and `Header::encode` now take `out: &mut W` (`W: Writer + ?Sized`) instead of an `emit` closure.
- **Breaking:** `Encoder::encode` and `Encoder::encode_with_header` now return `Result<&mut [u8], _>` and frame in place when supported by the framer (zero-shift `Cobs` avoids `memmove` and may return a slice starting past `out[0]`); use `Encoder::frame` for tightly-sized buffers or packing multiple frames from index `0`.
- **Breaking:** `Framer::finish_in_place` now returns `Result<Range<usize>, BufferFull>`.
- `Postcard::encode_to_slice` writes directly via `postcard::to_slice`, while streaming `Postcard::encode` uses a 32 B stack buffer.
- Switched `Cobs::decode` to single-pass word-SWAR copying (eliminating `memcpy` on RX and speeding up decode across all workloads).

## [0.1.1] - 2026-12-21

### Changed

- Sped up `Cobs` decoding with SWAR zero-byte scanning, local state tracking in the decode loop, and a fused short-run path.
- Tightened the `Postcard` emit hot path and marked `Encoder::frame` and `EmitFlavor::{emit_chunk, flush}` as `#[inline]`.
- Tightened doc comments across the crate and examples, and rewrote `README.md` with step-by-step usage examples.

## [0.1.0] - 2026-11-27

- Initial release.

[Unreleased]: https://github.com/pzarczynski/miniwire/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/pzarczynski/miniwire/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/pzarczynski/miniwire/releases/tag/v0.1.0
