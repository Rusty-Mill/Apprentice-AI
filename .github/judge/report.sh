#!/usr/bin/env bash
# Held (not wired). Merges all 8 shard CSVs for card #513 (`Surprise::DUAL`,
# D199, D200, D207, D282, D286, block 4901-5100).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203, D286)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --locked --bin unlearn
./target/release/unlearn --merge runs --from "$BLOCK" --seeds 200 | tee runs/report.txt
