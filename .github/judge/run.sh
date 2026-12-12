#!/usr/bin/env bash
# The judging run for this branch's PR. It fails closed: it needs BLOCK, the
# first seed of a 200-seed block Nano has allocated; the label-only workflow
# sets none, so a label or retry cannot spend a block (Nano's review of #107).
# History: 5101-5300 (#104, stopped, spent) and 5301-5500 (#107 run
# 49014800507, spent, D202) must never be used again.
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203)}"
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
FROM=$((BLOCK + 25 * SHARD))
cargo build --release --bin net_fix
mkdir -p "runs/shard-$SHARD"
./target/release/net_fix --seeds "$FROM-$((FROM + 24))" \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/net_fix.txt"
