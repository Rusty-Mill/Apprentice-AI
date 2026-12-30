#!/usr/bin/env bash
# Wired on run-only judge PR (DO NOT MERGE): merges all 8 shard CSVs for card
# #1191 (`Life::PINNED`, D252, D253, block 6701-6900 allocated per D255).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D255)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --bin words
./target/release/words --merge runs --from "$BLOCK" --seeds 200 | tee runs/report.txt
