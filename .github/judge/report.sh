#!/usr/bin/env bash
# Held (not wired). Merges all 8 shard CSVs for card #1998 (`Curiosity::TUNED`,
# D229, D283, block 7901-8100 allocated per D285).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D285)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --locked --bin curiosity_judge
./target/release/curiosity_judge --merge runs --expect "$BLOCK-$((BLOCK + 199))" | tee runs/report.txt
