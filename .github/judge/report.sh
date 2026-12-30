#!/usr/bin/env bash
# Wired on run-only judge PR (DO NOT MERGE): merges all 8 shard CSVs for card
# #1193 (`Life::PINNED`, D254, D256, block 6901-7100 allocated per D257).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D257)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --bin gaze
./target/release/gaze --merge runs --from "$BLOCK" --seeds 200 | tee runs/report.txt
