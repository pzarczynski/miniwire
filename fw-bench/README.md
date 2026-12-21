# Firmware Benchmarks

MCU-side flash, RAM, stack, and DWT cycle benchmarks for `miniwire` (excluded from the root workspace), targeting `thumbv7em-none-eabihf` (Cortex-M4F / M7) first.

```sh
./fw-bench/measure_size.sh
```

`size_probe` links one feature-selected pipeline into a minimal `#![no_std] #![no_main]` ELF so dead-code elimination reports true end-to-end cost.

## Latest results (`thumbv7em-none-eabihf`, `opt-level = "z"`, LTO)

Flash includes the 8 B `.vector_table` entry. `baseline` is an empty `reset` loop. Every profile has `.data = 0`, `.bss = 0`. TX/RX pipelines use CRC-32/ISO-HDLC `Table<1>`.

### Raw COBS (encode + decode, `SMALL_MIXED`)

| Profile | `.text` | `.rodata` | Flash |
| --- | ---: | ---: | ---: |
| `baseline` | 8 B | 0 B | 16 B |
| `cobs-in-place` | 3,376 B | 32 B | 3,416 B |
| `cobs-stream` | 1,834 B | 34 B | 1,876 B |
| `cobs-crate` | 886 B | 34 B | 928 B |
| `cobs-corncobs` | 1,334 B | 34 B | 1,376 B |

### TX pipelines (`LARGE_BYTES_MSG`, `Le<u16>` + `Postcard` + CRC-32 + `Cobs`)

| Profile | `.text` | `.rodata` | Flash |
| --- | ---: | ---: | ---: |
| `tx-in-place` | 3,786 B | 1,288 B | 5,082 B |
| `tx-stream` | 2,084 B | 1,288 B | 3,380 B |
| `tx-naive` (`cobs` + `crc` + `postcard`) | 1,734 B | 1,288 B | 3,030 B |

### RX pipelines (`LARGE_BYTES_MSG`, `Cobs` + CRC-32 + `Le<u16>` + `Postcard`)

| Profile | `.text` | `.rodata` | Flash |
| --- | ---: | ---: | ---: |
| `rx-miniwire` | 1,996 B | 1,308 B | 3,312 B |
| `rx-naive` (`cobs`) | 1,202 B | 1,312 B | 2,522 B |
| `rx-corncobs` (`corncobs`) | 1,616 B | 1,308 B | 2,932 B |

## On-target DWT & stack usage

Static per-function stack sizes (nightly with `thumbv7em-none-eabihf`):

```sh
cd fw-bench
RUSTFLAGS="-Z emit-stack-sizes" cargo +nightly build --release --features tx-in-place
readelf -p .stack_sizes target/thumbv7em-none-eabihf/release/size_probe
```

On physical Cortex-M3/M4/M7/M33 silicon, `src/dwt.rs` wraps `DWT.CYCCNT` (`init`, `now`, `measure`) and `src/stack.rs` provides a stack watermark (`paint`, `high_water_bytes`). Cortex-M0/M0+ (`thumbv6m-none-eabi`) lacks `DWT.CYCCNT` and is useful as a secondary size-only target; QEMU does not model real cycle counts or wait states.

## Notes

- **Why `thumbv7em-none-eabihf` first:** 32-bit `usize` halves the SWAR stride vs x86-64, in-order execution exposes CRC latency, and hardware `DWT.CYCCNT` is standard on M4F/M7.
- **In-place vs streaming flash:** `copy_within` in `Cobs::finish_in_place` links `compiler_builtins::mem::memmove` (1,410 B) on top of `memcpy` (660 B). `frame()` avoids `memmove` (`-1,540 B` on raw COBS, `-1,702 B` on TX).
- **`EmitFlavor` stays linked on `InPlaceWriter`:** `tx-in-place` retains `EmitFlavor::try_extend` (126 B) because LLVM does not prove `InPlaceWriter::failed == false` across `header.encode(&mut writer)?`.
- **Skipped vs host `benchmarks/`:** zero-alloc check (enforced by `#![no_std]` without an allocator), wire-byte equivalence (`benchmarks/tests/alloc.rs`), wall-clock throughput, `large` (`collect_seq`), and CRC table-size comparisons (`NoTable`/`Table<16>` measure `crc`'s LUT rather than `miniwire` overhead; revisit only for on-target DWT flash-vs-cycles runs).
