#!/usr/bin/env bash
# Reads every shard's net_fix.csv under runs/ together against the exact block.
# Fails closed like run.sh: needs the same BLOCK the shards used.
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203)}"
cargo build --release --bin net_fix
./target/release/net_fix --merge runs --seeds "$BLOCK-$((BLOCK + 199))" | tee runs/report.txt
