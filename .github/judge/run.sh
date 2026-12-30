#!/usr/bin/env bash
# Wired on run-only judge PR (DO NOT MERGE): card #1983 walls re-judge with
# same-heading eligibility trace (`Life::TRACED`, D247) on allocated block
# 5701-5900 (D250). Requires BLOCK in env so tests/judge_scripts.rs fails
# closed without BLOCK.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D250); set BLOCK only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --bin walls
mkdir -p "runs/shard-$SHARD"
./target/release/walls --from "$FROM" --seeds 25 \
  --cap 100 --trace 1.0 --floor 0.0001 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/walls.txt"
