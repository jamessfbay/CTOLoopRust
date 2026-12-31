# Phase 3: local Remotion verification

Development only. Run `node tools/repair_verify.mjs` with Node 24 on PATH.
Production (`NODE_ENV=production`) and `NOX_DEPLOY_LEARNING=1` are rejected.
This is a local function check, not the official Remotion harness or a deployment gate.

Send one UTF-8 JSON object (at most 64 KiB) on stdin. Select exactly these
three fields from Runner's output:

```json
{"strategy":"unchanged","candidate":"<complete TypeScript source>","candidate_sha256":"<lowercase hex>"}
```

Each strategy is bound to one reviewed SHA-256 of the raw UTF-8 source,
including whitespace. The verifier also pins the raw bytes of
`../PERFIT-Bench/data/repair-checks.json`. Both pins are checked before
stripping the known imports and TypeScript types. No dataset scripts are
loaded. VM calls have a 250 ms timeout and no host callbacks; the pins,
not the VM, prevent arbitrary code execution.

Exit 0 emits one JSON object with `strategy`, `candidate_sha256`,
`upstream` (13 booleans in file order), `invariants` (six booleans), and
`checks_sha256`. Invariant order: even dimensions, scaled even dimensions,
scaled odd dimensions, unscaled odd dimensions, fractional image passthrough,
fractional VP9 passthrough. A mismatch or codec exception scores false.
Invalid requests, pin failures and verifier errors exit 1 with `{"error":"..."}`.

| Strategy | Upstream | Invariants |
| --- | ---: | ---: |
| unchanged | 6/13 | 4/6 |
| scaled_even | 8/13 | 5/6 |
| always_even | 13/13 | 6/6 |

Tests (Python 3.11+, Node 24, local benchmark data):
`python3 -B -m unittest discover -s tests -p test_repair_verify.py -v`.

## Independent paired Go recheck

`python3 -I -B tools/repair_pair.py` reads one UTF-8 JSON packet (2 MiB max)
with exactly `plan`, `task`, `controls`, `baseline`, `candidate`. The sibling
LLM-Runner/tools/paired_repair.py binds the plan and ordered tasks to an
externally frozen manifest; see its tools/repair_run.md. Standalone checks
do not authenticate a manifest. Use `--fingerprint` before freezing to bind
the checker and its go_regression.py and go_suite.py dependencies.

- Controls: `original` and `regression`, each a run with integer `exit`
  (0 or 1) and `log` (Go test NDJSON string). Task package selectors:
  `.`, `./parse`, `./mage`.
- Each arm repeats `snapshot_sha256`, `scope`, `model`, `verifier_sha256`,
  `budget` from the plan and `case` from the task. Also supply `role`
  (baseline or candidate), corresponding `policy_sha256`, distinct `run_id`,
  `artifact_sha256`, `assisted: false`, `usage` and `test` (same run format).
  Budget and usage require positive integer `calls`, `tokens`, `elapsed_ms`
  capped at 64, 200000, 3600000 respectively. Usage cannot exceed budget.
  Hashes are lowercase SHA-256 hex.
- Both arms must execute all passing or failing control tests. The checker
  derives outcomes from test events, not submitted scores. Success emits
  both receipts with test digests, the packet digest and regression names.
  Invalid evidence exits nonzero without a receipt.

This reuses the Go attempt checker, treating its two slots as independent
arms, not sequential retries. Trusted capture must establish isolation,
artifact identity, lack of assistance and usage. Logs can be forged; no
checkout is executed, no signature issued and no RSI panel staged.

Tests: `python3 -B -m unittest discover -s tests -p test_repair_pair.py`.
