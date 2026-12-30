#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). Card #1736
# E1 behavioural directional comprehension & D239 stateless LLM-swap judge
# run (`Life::PINNED`, concepts recruit 2.0, cap 80; words rate 0.05,
# decay 0.0, contrast 1.0; gaze uniform_rate 0.25, focus 3.0, surround 0.0;
# e1 orient_gain 1.0; D248, D253, D256, D261, D263). Block 7101-7300 is
# allocated to this run (D264), unspent until an approved judge PR copies
# this over run.sh and sets BLOCK=7101.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D264); set BLOCK to its first seed only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --locked --bin e1
mkdir -p "runs/shard-$SHARD"
./target/release/e1 --from "$FROM" --seeds 25 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/e1.txt"
