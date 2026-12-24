#!/usr/bin/env bash
# Held (not wired to the workflow; copy over run.sh to use). The completion
# net's judging run. Add the `judge` label to the PR to
# run it once on GitHub (long runs go there), in SHARDS parallel jobs of the
# seed block; `report.sh` then reads all shards together. Output: the
# `judge-N` artifacts (stdout plus runs/shard-N/) and the `report` artifact.
#
# Card #1189 flip (D206; Nano's order 2026-12-12 for the flip only): completion
# net on (default) vs off, marks pinned in docs/network § Prior. Block 6301-6500
# is allocated to this run (D227), but this script still needs BLOCK=6301 set
# by the caller (the guard in tests/judge_scripts.rs keeps a plain label run
# from building); the run-only judge PR sets it.
set -euo pipefail
SHARD="${SHARD:?SHARD (0-7) is set by the workflow}"
BLOCK="${BLOCK:?no seed block is allocated (D206); set BLOCK to its first seed only on the owner decision}"
FROM=$((BLOCK + 25 * SHARD))
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199)) shard $SHARD"
cargo build --release --bin prior
mkdir -p "runs/shard-$SHARD"
./target/release/prior --list "$FROM-$((FROM + 24))" \
  --out "runs/shard-$SHARD" | tee "runs/shard-$SHARD/prior.txt"
