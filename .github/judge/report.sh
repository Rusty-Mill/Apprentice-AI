#!/usr/bin/env bash
# Reads every shard's curiosity.csv under runs/ together: the whole block
# 5901-6100 or nothing (card #444).
set -euo pipefail
cargo build --release --bin curiosity_judge
./target/release/curiosity_judge --merge runs --expect 5901-6100 | tee runs/report.txt
