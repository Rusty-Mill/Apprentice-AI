#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). Card #1187
# concept-layer judge run (`Life::PINNED`, recruit 2.0, cap 80, D246,
# D248). Block 6501-6700 is allocated to this run (D251), unspent until
# an approved judge PR copies this over run.sh and sets BLOCK=6501.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D251); set BLOCK to its first seed only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --locked --bin concepts
mkdir -p "runs/shard-$SHARD"
./target/release/concepts --from "$FROM" --seeds 25 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/concepts.txt"
