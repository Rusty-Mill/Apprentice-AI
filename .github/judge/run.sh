#!/usr/bin/env bash
# Walls re-judge (card #1164, D217): the capped clone learner (`--cap 100`,
# Life::CAPPED) on fresh seeds 5501-5700, 8 shards of 25, judged once. Marks
# and life as pinned in docs/walls. Block allocated by Nano's "OK" in the
# project thread (2026-12-21), see D14 and the D row for this run. Never rerun
# an old run: a rerun reuses its SHA and script.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK=5501
FROM=$((BLOCK + 25 * SHARD))
cargo build --release --bin walls
mkdir -p "runs/shard-$SHARD"
./target/release/walls --from "$FROM" --seeds 25 --cap 100 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/walls.txt"
