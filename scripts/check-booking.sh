#!/usr/bin/env bash
# Requires the existing local hotel archive and a Python 3.13 environment with NumPy.
set -euo pipefail
cd "$(dirname "$0")/.."
py="${BOOKING_PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
work=$(mktemp -d target/booking.XXXXXXXX)
echo "Development reports and journals in $work"
(
  cd ../LLM-KEE
  cargo test --offline --locked --bin kee-booking
  cargo build --offline --locked --release --bin kee-booking
)
"$py" -B -m unittest discover -s tests -p test_booking.py
(cd ../BI/services/api && "$py" -B -m unittest discover -s tests -p test_operations_rank.py &&
  "$py" -B -m unittest discover -s tests -p test_decision_router.py)
(cd ../PERFIT-Bench && "$py" -B -m unittest test_accuracy_metrics test_hotel_data test_hotel_trial)
(cd ../PERFITRSI && "$py" -B -m unittest discover -s tests -p test_accuracy_pairs.py)
(cd ../NOX && "$py" -B -m unittest tools.operations.test_accuracy_gate)
"$py" -IB ../LLM-Runner/tools/booking_rounds.py "$work/attempts.jsonl" > "$work/report.json"
"$py" -IB tools/booking_controls.py "$work/controls.jsonl" > "$work/controls.json"
"$py" -IB tools/booking_verify.py "$work"
