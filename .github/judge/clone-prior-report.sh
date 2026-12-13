#!/usr/bin/env bash
# Held (not wired to the workflow; copy over report.sh to use). Reads every
# shard's hippo_prior.csv under runs/ together; fails closed: needs the BLOCK
# the shards used, and the binary accepts exactly that 200-seed set.
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203)}"
cargo build --release --bin hippo_prior
./target/release/hippo_prior --merge runs --block "$BLOCK" | tee runs/report.txt
