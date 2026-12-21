#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

ELF="target/thumbv7em-none-eabihf/release/size_probe"
FEATURES=(
    ""
    "cobs-in-place"
    "cobs-stream"
    "cobs-crate"
    "cobs-corncobs"
    "tx-in-place"
    "tx-stream"
    "tx-naive"
    "rx-miniwire"
    "rx-naive"
    "rx-corncobs"
)

printf "%-14s %6s %6s %6s %6s %6s %6s %6s %7s %5s %5s\n" \
    "profile" "app" "memcpy" "memmov" "memclr" "panics" ".text" ".rodata" "flash" ".data" ".bss"
printf "%-14s %6s %6s %6s %6s %6s %6s %6s %7s %5s %5s\n" \
    "-------" "---" "------" "------" "------" "------" "-----" "-------" "-----" "-----" "----"

for feat in "${FEATURES[@]}"; do
    label="${feat:-baseline}"
    cargo build --release --features "$feat" -q
    python3 - "$label" "$ELF" <<'PY'
import re, subprocess, sys

label, elf = sys.argv[1], sys.argv[2]
out = subprocess.check_output(["readelf", "-SW", elf], text=True)
secs = {}
for line in out.splitlines():
    m = re.match(r"\s*\[\s*\d+\]\s+(\S+)\s+\S+\s+[0-9a-fA-F]+\s+[0-9a-fA-F]+\s+([0-9a-fA-F]+)", line)
    if m and m.group(1) in (".vector_table", ".text", ".rodata", ".data", ".bss"):
        secs[m.group(1)] = int(m.group(2), 16)

nm_out = subprocess.check_output(["nm", "--print-size", "--radix=d", "-C", elf], text=True)
memcpy = memmove = memclr = panics = 0
panic_prefixes = (
    "core::panicking::",
    "core::slice::index::",
    "core::result::unwrap_failed",
    "core::slice::copy_from_slice_impl::len_mismatch_fail",
    "<core::slice::index::RangeError>::report",
)
for line in nm_out.splitlines():
    parts = line.split(None, 3)
    if len(parts) != 4:
        continue
    _, sz, st, name = parts
    if st not in ("t", "T"):
        continue
    sz = int(sz)
    if name in ("compiler_builtins::mem::memcpy", "__aeabi_memcpy"):
        memcpy += sz
    elif name in ("compiler_builtins::mem::memmove", "__aeabi_memmove"):
        memmove += sz
    elif name == "__aeabi_memclr4":
        memclr += sz
    elif name.startswith(panic_prefixes):
        panics += sz

vt = secs.get(".vector_table", 0)
tx = secs.get(".text", 0)
ro = secs.get(".rodata", 0)
da = secs.get(".data", 0)
bs = secs.get(".bss", 0)
app = tx - memcpy - memmove - memclr - panics
print(f"{label:<14s} {app:6d} {memcpy:6d} {memmove:6d} {memclr:6d} {panics:6d} {tx:6d} {ro:6d} {vt + tx + ro:7d} {da:5d} {bs:5d}")
PY
done
