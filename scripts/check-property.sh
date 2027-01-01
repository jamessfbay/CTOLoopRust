#!/usr/bin/env bash
# Local only. The same pinned archive and environment as scripts/check-booking.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
py="${BOOKING_PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
work=$(mktemp -d target/property.XXXXXXXX)
echo "Development replay in $work"
(
 cd ../LLM-KEE
 cargo test --offline --locked --bin kee-booking --bin kee-booking-dense
 cargo build --offline --locked --release --bin kee-booking --bin kee-booking-dense
)
"$py" -B -m unittest discover -s tests -p test_booking.py
"$py" -B -m unittest discover -s tests -p test_property.py
"$py" -IB ../LLM-Runner/tools/booking_property.py "$work/journal.jsonl" > "$work/report.json"
"$py" -IB tools/verify_property.py "$work"
"$py" -IB tests/test_property.py "$work"
