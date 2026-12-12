#!/usr/bin/env bash
# The judging run for this branch's PR. It fails closed: it needs BLOCK, the
# first seed of a 200-seed block Nano has allocated; the label-only workflow
# sets none, so a new label-triggered run on this revision spends nothing
# (Nano's review of #107). This does NOT protect against a rerun of an old
# run: a rerun reuses that run's original SHA and script.
# Spent: 5101-5300 (#104, stopped) and 5301-5500 (run 49014800507 at SHA
# 042c92391df2898d1cf5426cee0e1568400122d3, D202): never rerun that run.
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203)}"
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
FROM=$((BLOCK + 25 * SHARD))
cargo build --release --bin net_fix
mkdir -p "runs/shard-$SHARD"
./target/release/net_fix --seeds "$FROM-$((FROM + 24))" \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/net_fix.txt"
