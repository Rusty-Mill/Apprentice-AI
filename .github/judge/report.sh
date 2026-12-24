#!/usr/bin/env bash
# Reads every shard's prior.csv under runs/ together: the whole block
# 6301-6500 or nothing (D227).
set -euo pipefail
export BLOCK=6301
exec bash .github/judge/prior-report.sh
