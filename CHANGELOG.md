# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
