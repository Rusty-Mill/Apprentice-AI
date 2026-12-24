#!/usr/bin/env bash
# Reads every shard's retention.csv under runs/ together: the whole block
# 3701-3900 or nothing (D226).
set -euo pipefail
cargo build --release --bin retention
./target/release/retention --clones --merge runs --expect 3701-3900 | tee runs/report.txt
