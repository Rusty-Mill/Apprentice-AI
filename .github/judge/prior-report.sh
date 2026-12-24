#!/usr/bin/env bash
# Held (not wired). Reads every shard's prior.csv under runs/ together (D206, judged once), on
# the same BLOCK the shards used; the exact seed set is checked.
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D206)}"
echo "candidate $(git rev-parse HEAD 2>/dev/null || echo unknown) block $BLOCK-$((BLOCK + 199))"
cargo build --release --bin prior
./target/release/prior --merge runs --expect "$BLOCK-$((BLOCK + 199))" | tee runs/report.txt
