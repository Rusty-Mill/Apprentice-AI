#!/usr/bin/env bash
# Wired on run-only judge PR (DO NOT MERGE): merges all 8 shard CSVs for card
# #1983 (`Life::TRACED`, D247, block 5701-5900 allocated per D250).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D250)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --bin walls
./target/release/walls --merge runs --from "$BLOCK" --seeds 200 \
  --cap 100 --trace 1.0 --floor 0.0001 | tee runs/report.txt
