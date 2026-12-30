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
