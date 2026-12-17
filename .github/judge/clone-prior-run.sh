#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). Card #1185 step 2:
# the clone forecast as the prior for unseen squares, weight 0.5 floor 0
# (docs/hippo § Step 2), 8 shards of 25. It fails closed: it needs BLOCK, the
# first seed of a 200-seed block, set only on Nano's decision; the label-only
# workflow sets none, so it stops before building. 4701-4900 is RESERVED, not
# verified as authorized for execution (D180's provenance flag); unspent.
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203)}"
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
FROM=$((BLOCK + 25 * SHARD))
cargo build --release --bin hippo_prior
mkdir -p "runs/shard-$SHARD"
./target/release/hippo_prior --long --from "$FROM" --seeds 25 --weight 0.5 --floor 0 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/hippo_prior.txt"
