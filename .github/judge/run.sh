#!/usr/bin/env bash
# Completion prior re-judge (card #1189, D227): today's default with the
# completion net off (N) vs as shipped (P) on fresh seeds 6301-6500, 8 shards
# of 25, judged once. Marks as pinned in docs/network § Prior (D162, D171).
# Block allocated under Nano's "ok, allocate" (2026-12-24), see D227. Never
# rerun: a rerun reuses its SHA and script.
set -euo pipefail
export BLOCK=6301
exec bash .github/judge/prior-run.sh
