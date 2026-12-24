#!/usr/bin/env bash
# Wired as report.sh for this PR only (measurement run, 6101-6300). Reads every
# shard's hippo_prior.csv under runs/ together; fails closed: needs the BLOCK
# the shards used, and the binary accepts exactly that 200-seed set.
set -euo pipefail
BLOCK="${BLOCK:-6101}"
cargo build --release --bin hippo_prior
./target/release/hippo_prior --merge runs --block "$BLOCK" | tee runs/report.txt
