#!/usr/bin/env bash
# Parked on main (D203, D243): fails closed unless an approved judge PR copies
# its held report script over report.sh and sets BLOCK.
set -euo pipefail
: "${BLOCK:?no seed block is allocated (D203); copy an approved held script over report.sh and set BLOCK only on an approved judge PR}"
echo "no active judge report is wired on main (D203); copy the approved held script over report.sh" >&2
exit 1
