# Benchmarks

Host-side wall-clock benchmarks comparing `miniwire` against naive (`cobs` + `crc` + `postcard`) and hand-tuned baselines.

```sh
cargo bench -p miniwire-benchmarks --bench wall
cargo test -p miniwire-benchmarks
```

`tests/alloc.rs` checks zero heap allocations on the full TX+RX path and verifies all TX variants emit identical wire bytes.

## Latest results (x86-64 Linux, median)

`small` is ~10 B serialized; `large` has a 200 B `&[u8]` (`collect_seq`) and `large_bytes` carries the same wire bytes via `serialize_bytes` (like `serde_bytes`).

### Pipelines (`Table<1>` CRC-32, 1 KB LUT)

| Pipeline | Fixture | `opt` | `miniwire` | `naive_cobs` |
|---|---|---:|---:|---:|
| TX (`opt_fused`) | `small` | 46.2 ns | 52.3 ns | 51.0 ns |
| TX (`opt_fused`) | `large` | 451.0 ns | 617.2 ns | 659.7 ns |
| TX (`opt_fused`) | `large_bytes` | 453.5 ns | 592.2 ns | 637.2 ns |
| RX (`corncobs`) | `small` | 43.0 ns | 50.5 ns | 63.5 ns |
| RX (`corncobs`) | `large` | 509.7 ns | 609.7 ns | 794.7 ns |
| RX (`corncobs`) | `large_bytes` | 509.7 ns | 607.2 ns | 792.2 ns |

### Pipelines (`Table<16>` CRC-32, 16 KB LUT)

| Pipeline | Fixture | `opt` | `miniwire` | `naive_cobs` |
|---|---|---:|---:|---:|
| TX (`opt_two_pass`) | `small` | 47.9 ns | 55.4 ns | 51.6 ns |
| TX (`opt_two_pass`) | `large` | 261.0 ns | 274.7 ns | 316.0 ns |
| TX (`opt_two_pass`) | `large_bytes` | 239.7 ns | 253.5 ns | 296.0 ns |
| RX (`corncobs`) | `small` | 44.0 ns | 49.3 ns | 66.0 ns |
| RX (`corncobs`) | `large` | 167.8 ns | 266.0 ns | 456.0 ns |
| RX (`corncobs`) | `large_bytes` | 166.6 ns | 259.7 ns | 454.7 ns |

### Raw COBS framing

| Fixture | `miniwire` enc | `cobs` enc | `corncobs` enc | `miniwire` dec | `cobs` dec | `corncobs` dec |
|---|---:|---:|---:|---:|---:|---:|
| `small_mixed` (32 B) | 20.1 ns | 27.8 ns | 25.3 ns | 28.0 ns | 55.2 ns | 15.1 ns |
| `large_mixed` (512 B) | 279.7 ns | 408.5 ns | 312.2 ns | 309.7 ns | 772.2 ns | 137.2 ns |
| `multi_no_zero` (512 B) | 62.6 ns | 409.7 ns | 165.3 ns | 72.6 ns | 999.7 ns | 18.2 ns |
| `zero_heavy` (512 B) | 884.7 ns | 437.2 ns | 1.58 µs | 672.2 ns | 914.7 ns | 544.7 ns |

## Notes

- Read `fastest`/`median`, not `slowest`. `divan` reports the raw max sample, so a single OS preemption spike shows up as a multi-microsecond outlier when `iters` is low (100).
- On `Table<1>` TX, `opt_fused` wins on x86-64 because byte-by-byte fusing hides COBS behind the ~409 ns serial `Table<1>` CRC chain on an out-of-order CPU. `miniwire` frames in place without a scratch buffer, which wins once CRC isn't a 1-byte-at-a-time latency bottleneck (`Table<16>`, hardware CRC, or no checksum).
- `tx_pipeline_t16::opt_two_pass` uses a separate scratch buffer and `miniwire`'s SWAR COBS encoder; `miniwire` stays within ~14 ns of it with zero scratch buffer.
- `cobs` crate is faster than `miniwire` on `zero_heavy` encoding (frequent 0-2 B runs), and `corncobs` is faster on COBS decoding across the board.
- These are host timings only; MCU (e.g. Cortex-M) cycle counts and flash/stack size are not measured here.
