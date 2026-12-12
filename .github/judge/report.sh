#!/usr/bin/env bash
# Reads every shard's net_fix.csv under runs/ together; exactly seeds 5301-5500.
set -euo pipefail
cargo build --release --bin net_fix
./target/release/net_fix --merge runs --seeds 5301-5500 | tee runs/report.txt
