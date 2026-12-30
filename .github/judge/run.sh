#!/usr/bin/env bash
# Wired on run-only judge PR (DO NOT MERGE): card #1187 concept-layer judge run
# (`Life::PINNED`, recruit 2.0, cap 80, D246, D248) on allocated block
# 6501-6700 (D251). Requires BLOCK in env so tests/judge_scripts.rs fails
# closed without BLOCK.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D251); set BLOCK only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --bin concepts
mkdir -p "runs/shard-$SHARD"
./target/release/concepts --from "$FROM" --seeds 25 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/concepts.txt"
