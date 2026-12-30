#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). Card #1983
# walls re-judge with same-heading eligibility trace (`Life::TRACED`,
# D247). Block 5701-5900 is allocated to this run (D250), unspent until
# an approved judge PR copies this over run.sh and sets BLOCK=5701.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D250); set BLOCK to its first seed only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --locked --bin walls
mkdir -p "runs/shard-$SHARD"
./target/release/walls --from "$FROM" --seeds 25 \
  --cap 100 --trace 1.0 --floor 0.0001 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/walls.txt"
