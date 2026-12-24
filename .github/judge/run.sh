#!/usr/bin/env bash
# Forgetting across stages (card #1165, D226): the clone learner's life
# (turning 20,000, walking 400,000, walls 400,000, plus controls K1 and K2) on
# fresh seeds 3701-3900, 8 shards of 25, judged once. Marks and reading as
# pinned in docs/retention § Clones (D120). Block reserved by D122, allocated
# for this run by the coordinator on Nano's "ok, allocate" (2026-12-24, see
# D226 for the provenance). Never rerun an old run: a rerun reuses its SHA.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK=3701
FROM=$((BLOCK + 25 * SHARD))
cargo build --release --bin retention
mkdir -p "runs/shard-$SHARD"
./target/release/retention --clones --from "$FROM" --seeds 25 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/retention.txt"
