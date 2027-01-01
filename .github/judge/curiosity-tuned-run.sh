#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). Card #1998
# hunger-gated learning-progress curiosity judge run (`Curiosity::TUNED`:
# weight 3.0, block 4, window 40, check 10, hunger_power 4; D229, D283).
# Block 7901-8100 is allocated to this run (D285), unspent until an approved
# judge PR copies this over run.sh and sets BLOCK=7901.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D285); set BLOCK to its first seed only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --locked --bin curiosity_judge
mkdir -p "runs/shard-$SHARD"
./target/release/curiosity_judge --range "$FROM-$((FROM + 24))" \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/curiosity.txt"
