#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). Card #513
# dual-timescale pattern consolidation judge run (`Surprise::DUAL`:
# lo 0.002, tau 3.0, ease 2.4, slow_tau 20.0, power 4; D199, D200, D207,
# D282, D286). Reserved block 4901-5100 is wired to this run (D200, D286),
# unspent until an approved judge PR copies this over run.sh and sets BLOCK=4901.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D286); set BLOCK to its first seed only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --locked --bin unlearn
mkdir -p "runs/shard-$SHARD"
./target/release/unlearn --judge --from "$FROM" --seeds 25 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/unlearn.txt"
