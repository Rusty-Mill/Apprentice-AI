#!/usr/bin/env bash
# Active on this run-only judge PR (DO NOT MERGE). Merges all 8 shard CSVs for card #1738 (`Life::PINNED`,
# D262, D265, block 7301-7500 allocated per D266).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D266)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --locked --bin e3
./target/release/e3 --merge runs --from "$BLOCK" --seeds 200 | tee runs/report.txt
