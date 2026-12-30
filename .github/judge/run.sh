#!/usr/bin/env bash
# Wired on run-only judge PR (DO NOT MERGE): card #1193 shared-attention gaze
# judge run (`Life::PINNED`, concepts recruit 2.0, cap 80; words rate 0.05,
# decay 0.0, contrast 1.0; gaze uniform_rate 0.25, focus 3.0, surround 0.0;
# D248, D253, D254, D256) on allocated block 6901-7100 (D257).
# Requires BLOCK in env so tests/judge_scripts.rs fails closed without BLOCK.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D257); set BLOCK only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --bin gaze
mkdir -p "runs/shard-$SHARD"
./target/release/gaze --from "$FROM" --seeds 25 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/gaze.txt"
