# Firmware Benchmarks

MCU-side flash, RAM, stack, and DWT cycle benchmarks for `miniwire` (excluded from the root workspace), targeting `thumbv7em-none-eabihf` (Cortex-M4F / M7) first.

```sh
./fw-bench/measure_size.sh
```

`size_probe` links one feature-selected pipeline into a minimal `#![no_std] #![no_main]` ELF so dead-code elimination reports true end-to-end cost.

## Latest results (`thumbv7em-none-eabihf`, `opt-level = "z"`, LTO)

Flash includes the 8 B `.vector_table` entry. `baseline` is an empty `reset` loop. Every profile has `.data = 0`, `.bss = 0`. TX/RX pipelines use CRC-32/ISO-HDLC `Table<1>`.

`app` is `.text` minus shared `compiler_builtins` (`memcpy`/`memmove`, including their 12 B `__aeabi_*` veneers, and `__aeabi_memclr4`) and panic/bounds-check stubs (`panics`).

### Raw COBS (encode + decode, `SMALL_MIXED`)

| Profile | `app` | `memcpy` | `memmove` | `memclr4` | `panics` | `.text` | `.rodata` | Flash |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `baseline` | 8 B | 0 B | 0 B | 0 B | 0 B | 8 B | 0 B | 16 B |
| `cobs-in-place` | 926 B | 672 B | 0 B | 196 B | 32 B | 1,826 B | 34 B | 1,868 B |
| `cobs-stream` | 918 B | 672 B | 0 B | 196 B | 24 B | 1,810 B | 34 B | 1,852 B |
| `cobs-crate` | 666 B | 0 B | 0 B | 196 B | 24 B | 886 B | 34 B | 928 B |
| `cobs-corncobs` | 434 B | 672 B | 0 B | 196 B | 32 B | 1,334 B | 34 B | 1,376 B |

### TX pipelines (`LARGE_BYTES_MSG`, `Le<u16>` + `Postcard` + CRC-32 + `Cobs`)

| Profile | `app` | `memcpy` | `memmove` | `memclr4` | `panics` | `.text` | `.rodata` | Flash |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `tx-in-place` | 788 B | 672 B | 0 B | 196 B | 24 B | 1,680 B | 1,288 B | 2,976 B |
| `tx-stream` | 1,184 B | 672 B | 0 B | 196 B | 32 B | 2,084 B | 1,288 B | 3,380 B |
| `tx-naive` (`cobs` + `crc` + `postcard`) | 826 B | 672 B | 0 B | 196 B | 40 B | 1,734 B | 1,288 B | 3,030 B |

### RX pipelines (`LARGE_BYTES_MSG`, `Cobs` + CRC-32 + `Le<u16>` + `Postcard`)

| Profile | `app` | `memcpy` | `memmove` | `memclr4` | `panics` | `.text` | `.rodata` | Flash |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `rx-miniwire` | 1,056 B | 0 B | 0 B | 196 B | 24 B | 1,276 B | 1,308 B | 2,592 B |
| `rx-naive` (`cobs`) | 990 B | 0 B | 0 B | 196 B | 16 B | 1,202 B | 1,312 B | 2,522 B |
| `rx-corncobs` (`corncobs`) | 732 B | 672 B | 0 B | 196 B | 16 B | 1,616 B | 1,308 B | 2,932 B |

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
- **In-place vs streaming flash:** zero-shift `Cobs::finish_in_place` avoids `memmove` completely (only shifting the prefix left by 1 byte in a loop on rare >= 255-byte zero-free runs). Combined with `Encode::encode_to_slice` eliminating `EmitFlavor` on `SliceWriter`, `tx-in-place` (`1,680 B` `.text`, `788 B` `app`) is **404 B smaller than `tx-stream`** and **54 B smaller than `tx-naive`** with zero scratch buffer. On RX, single-pass word-SWAR `Cobs::decode` avoids `memcpy` completely (`rx-miniwire` `1,276 B` `.text`, **340 B smaller than `rx-corncobs`** and within 74 B of `rx-naive`). Dynamic-length `copy_from_slice` still pulls in `memcpy` (660 B + 12 B veneer) via `Raw::encode_to_slice` (`cobs-in-place`), `postcard::to_slice` (`tx-in-place`), `CobsEncoder` (`cobs-stream`/`tx-stream`), `corncobs`, and `tx-naive`; `__aeabi_memclr4` (196 B) comes from zero-initializing `tx_buf`/`rx_buf` in `size_probe`.
- **Skipped vs host `benchmarks/`:** zero-alloc check (enforced by `#![no_std]` without an allocator), wire-byte equivalence (`benchmarks/tests/alloc.rs`), wall-clock throughput, `large` (`collect_seq`), and CRC table-size comparisons (`NoTable`/`Table<16>` measure `crc`'s LUT rather than `miniwire` overhead; revisit only for on-target DWT flash-vs-cycles runs).
