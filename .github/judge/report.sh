#!/usr/bin/env bash
# Active on this run-only judge PR (DO NOT MERGE): merges all 8 shard CSVs for
# card #1736 (`Life::PINNED` under D273, block 7501-7700 allocated per D274).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D274)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --locked --bin e1
./target/release/e1 --merge runs --from "$BLOCK" --seeds 200 | tee runs/report.txt
