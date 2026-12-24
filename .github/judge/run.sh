#!/usr/bin/env bash
# Card #1185 re-measurement (Nano: "ok, allocate", 2026-12-24; D226; card #1722 order: judging is
# measurement, not permission, D151). Wired as run.sh for this PR only; main keeps
# net_fix's. Step 2 prior (weight 0.5, floor 0, docs/hippo) on vs off, 8 shards of
# 25 on seeds 6101-6300, spent once this runs. BLOCK may be overridden by env.
set -euo pipefail
BLOCK="${BLOCK:-6101}"  # 6101-6300, spent once this runs (D226)
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
FROM=$((BLOCK + 25 * SHARD))
cargo build --release --bin hippo_prior
mkdir -p "runs/shard-$SHARD"
./target/release/hippo_prior --long --from "$FROM" --seeds 25 --weight 0.5 --floor 0 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/hippo_prior.txt"
