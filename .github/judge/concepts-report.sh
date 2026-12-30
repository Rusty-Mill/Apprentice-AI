#!/usr/bin/env bash
# Held (not wired). Merges all 8 shard CSVs for card #1187 (`Life::PINNED`,
# D246, D248, block 6501-6700 allocated per D251).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D251)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --locked --bin concepts
./target/release/concepts --merge runs --from "$BLOCK" --seeds 200 | tee runs/report.txt
