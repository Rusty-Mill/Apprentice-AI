#!/usr/bin/env bash
# Held (not wired). Merges all 8 shard CSVs for card #1737 (`Life::PINNED`,
# D280, D287, block 8101-8300 allocated per D288).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D288)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --locked --bin e2
./target/release/e2 --merge runs --from "$BLOCK" --seeds 200 | tee runs/report.txt
