#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). Card #1737
# E2 behavioural Action::Say(Word) speech production & D239 outbound stateless
# LLM-swap judge run (`Life::PINNED`, concepts recruit 2.0, cap 80; words rate
# 0.05, decay 0.0, contrast 1.0; gaze uniform_rate 0.25, focus 3.0, surround
# 0.0; e1 orient_gain 1.0; e3 map_gain 2.0, word_decay 0.90; e2
# spontaneous_rate 0.00, say_urge 10.0; D248, D253, D256, D263, D265, D280,
# D287). Block 8101-8300 is allocated to this run (D288), unspent until an
# approved judge PR copies this over run.sh and sets BLOCK=8101.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D288); set BLOCK to its first seed only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --locked --bin e2
mkdir -p "runs/shard-$SHARD"
./target/release/e2 --from "$FROM" --seeds 25 \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/e2.txt"
