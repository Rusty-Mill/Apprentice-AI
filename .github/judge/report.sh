#!/usr/bin/env bash
# Held (not wired). Merges all 8 shard CSVs for card #1902 (`Gate::TUNED`,
# D71, D284, block 7701-7900 allocated per D285).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D285)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --locked --bin gate
./target/release/gate --merge runs --expect "$BLOCK-$((BLOCK + 199))" | tee runs/report.txt
