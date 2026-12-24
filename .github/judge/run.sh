#!/usr/bin/env bash
# Curiosity judging (card #444): progress curiosity C against R, fresh seeds
# 5901-6100, 8 shards of 25, judged once. Marks pinned in docs/curiosity.
# Block allocated by Nano's "ok, allocate" (2026-12-24), see D14 and the D
# row for this run. Never rerun an old run: a rerun reuses its SHA and script.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK=5901
FROM=$((BLOCK + 25 * SHARD))
cargo build --release --bin curiosity_judge
mkdir -p "runs/shard-$SHARD"
./target/release/curiosity_judge --range "$FROM-$((FROM + 24))" \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/curiosity.txt"
