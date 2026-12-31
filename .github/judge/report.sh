#!/usr/bin/env bash
# Active on this run-only judge PR (DO NOT MERGE). Merges all 8 shard CSVs for card #1736 (`Life::PINNED`,
# D261, D263, block 7101-7300 allocated per D264).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D264)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --locked --bin e1
./target/release/e1 --merge runs --from "$BLOCK" --seeds 200 | tee runs/report.txt
