#!/usr/bin/env bash
# Reads every shard's walls.csv under runs/ together: the whole block 5501-5700
# or nothing (D217).
set -euo pipefail
cargo build --release --bin walls
./target/release/walls --from 5501 --seeds 200 --cap 100 --merge runs | tee runs/report.txt
