#!/usr/bin/env bash
# Reads every shard's hippo_prior.csv under runs/ together. Fails closed like
# run.sh: needs the BLOCK the shards used.
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203)}"
cargo build --release --bin hippo_prior
./target/release/hippo_prior --merge runs --block "$BLOCK" | tee runs/report.txt
