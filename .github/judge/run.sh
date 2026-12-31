#!/usr/bin/env bash
# Active on this run-only judge PR (DO NOT MERGE): Card #1736 E1 behavioural
# directional comprehension & D239 stateless LLM-swap re-judge (`Life::PINNED`
# under D273's decoupled M4.2; block 7501-7700 allocated per D274).
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D274); set BLOCK to its first seed only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --locked --bin e1
mkdir -p "runs/shard-$SHARD"
./target/release/e1 --from "$FROM" --seeds 25 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/e1.txt"
