#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). Card #1902
# active-memory gate store-consistency & periodic-nap judge run (`Gate::TUNED`:
# threshold 0.05, span 18, nap_every 96, sync_confirmed true; D71, D284).
# Block 7701-7900 is allocated to this run (D285), unspent until an approved
# judge PR copies this over run.sh and sets BLOCK=7701.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D203, D285); set BLOCK to its first seed only on an approved judge PR}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --locked --bin gate
mkdir -p "runs/shard-$SHARD"
./target/release/gate --judge --range "$FROM-$((FROM + 24))" \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/gate.txt"
