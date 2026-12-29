#!/usr/bin/env bash
# Parked on main (D203, D243): fails closed unless an approved judge PR copies
# its held script over run.sh and sets BLOCK to the allocated block's first
# seed. Never rerun a spent block (D14).
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203); copy an approved held script over run.sh and set BLOCK only on an approved judge PR}"
echo "no active judge run is wired on main (D203); copy the approved held script over run.sh" >&2
exit 1
