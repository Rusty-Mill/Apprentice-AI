#!/usr/bin/env bash
# The judging run for this branch's PR (card #1185 step 2: the clone forecast as
# the prior for unseen squares, weight 0.5 floor 0, docs/hippo § Step 2).
# It fails closed like main's convention (Nano's review of #107): it needs BLOCK,
# the first seed of a 200-seed block, and the label-only workflow sets none, so
# a label alone spends nothing. Candidate block: 4701-4900 (D180, allocation
# still marked unverified in the record; unspent). Runs 8 shards of 25.
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203)}"
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
FROM=$((BLOCK + 25 * SHARD))
cargo build --release --bin hippo_prior
mkdir -p "runs/shard-$SHARD"
./target/release/hippo_prior --long --from "$FROM" --seeds 25 --weight 0.5 --floor 0 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/hippo_prior.txt"
