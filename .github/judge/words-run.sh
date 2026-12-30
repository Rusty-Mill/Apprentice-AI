#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). Card #1191
# word-layer judge run (`Life::PINNED`, concepts recruit 2.0, cap 80;
# words rate 0.05, decay 0.0, contrast 1.0; D248, D249, D252, D253).
# Block 6701-6900 is allocated to this run (D255), unspent until an
# approved judge PR copies this over run.sh and sets BLOCK=6701.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D255); set BLOCK to its first seed only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --locked --bin words
mkdir -p "runs/shard-$SHARD"
./target/release/words --from "$FROM" --seeds 25 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/words.txt"
