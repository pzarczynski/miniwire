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

printf "%-16s %7s %7s %7s %6s %6s\n" "profile" ".text" ".rodata" "flash" ".data" ".bss"
printf "%-16s %7s %7s %7s %6s %6s\n" "-------" "-----" "-------" "-----" "-----" "----"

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

vt = secs.get(".vector_table", 0)
tx = secs.get(".text", 0)
ro = secs.get(".rodata", 0)
da = secs.get(".data", 0)
bs = secs.get(".bss", 0)
print(f"{label:<16s} {tx:7d} {ro:7d} {vt + tx + ro:7d} {da:6d} {bs:6d}")
PY
done
