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
| TX (`opt_fused`) | `small` | 44.8 ns | 44.0 ns | 54.2 ns |
| TX (`opt_fused`) | `large` | 449.7 ns | 557.2 ns | 652.2 ns |
| TX (`opt_fused`) | `large_bytes` | 447.2 ns | 532.2 ns | 627.2 ns |
| RX (`corncobs`) | `small` | 39.1 ns | 49.9 ns | 61.6 ns |
| RX (`corncobs`) | `large` | 509.7 ns | 549.7 ns | 789.6 ns |
| RX (`corncobs`) | `large_bytes` | 527.2 ns | 547.2 ns | 782.2 ns |

### Pipelines (`Table<16>` CRC-32, 16 KB LUT)

| Pipeline | Fixture | `opt` | `miniwire` | `naive_cobs` |
|---|---|---:|---:|---:|
| TX (`opt_two_pass`) | `small` | 45.4 ns | 40.9 ns | 51.0 ns |
| TX (`opt_two_pass`) | `large` | 245.3 ns | 219.1 ns | 313.5 ns |
| TX (`opt_two_pass`) | `large_bytes` | 224.7 ns | 209.7 ns | 294.7 ns |
| RX (`corncobs`) | `small` | 42.7 ns | 49.0 ns | 66.9 ns |
| RX (`corncobs`) | `large` | 169.7 ns | 212.8 ns | 447.2 ns |
| RX (`corncobs`) | `large_bytes` | 165.3 ns | 229.7 ns | 446.0 ns |

### Raw COBS framing

| Fixture | `miniwire` enc | `cobs` enc | `corncobs` enc | `miniwire` dec | `cobs` dec | `corncobs` dec |
|---|---:|---:|---:|---:|---:|---:|
| `small_mixed` (32 B) | 20.1 ns | 27.8 ns | 25.3 ns | 24.8 ns | 54.8 ns | 15.7 ns |
| `large_mixed` (512 B) | 279.7 ns | 408.5 ns | 312.2 ns | 227.2 ns | 767.2 ns | 144.7 ns |
| `multi_no_zero` (512 B) | 62.6 ns | 409.7 ns | 165.3 ns | 69.8 ns | 987.2 ns | 18.2 ns |
| `zero_heavy` (512 B) | 884.7 ns | 437.2 ns | 1.58 µs | 824.7 ns | 969.7 ns | 552.2 ns |

## Notes

- Read `fastest`/`median`, not `slowest`. `divan` reports the raw max sample, so a single OS preemption spike shows up as a multi-microsecond outlier when `iters` is low (100).
- On `Table<1>` TX, `opt_fused` wins on `large` and `large_bytes` on x86-64 because byte-by-byte fusing hides COBS behind the ~409 ns serial `Table<1>` CRC chain on an out-of-order CPU (while `miniwire` edges it on `small`). `miniwire` frames in place without a scratch buffer, which wins once CRC isn't a 1-byte-at-a-time latency bottleneck (`Table<16>`, hardware CRC, or no checksum).
- `tx_pipeline_t16::opt_two_pass` uses a separate scratch buffer and `miniwire`'s streaming SWAR COBS encoder; `miniwire`'s zero-shift in-place framing beats it by ~4–26 ns with zero scratch buffer.
- `cobs` crate is faster than `miniwire` on `zero_heavy` encoding (frequent 0-2 B runs), and `corncobs` is faster on COBS decoding across the board.
- These are host timings only; MCU (e.g. Cortex-M) cycle counts and flash/stack size are not measured here.
