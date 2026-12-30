# Phase 2 transfer acceptance

Development only, for FinQA and SWE retrieval. This is a consistency check,
not signed CI or a production gate. Matching caller-supplied hashes do not
authenticate the scorer, prove provenance, or verify the reported hits.

Run `python3 -I tools/transfer_accept.py` (Python 3.11+, standard library).
Send one JSON object on stdin:

```json
{
  "rows": [
    {"id":"01","group":"train-A","hits":{"baseline":0,"lexical":1,"structure":0,"hybrid":1,"coverage":1}}
  ],
  "expected": [{"id":"01","group":"train-A"}],
  "submission": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
  "receipt_submission": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
  "held_out_groups": ["test-B"]
}
```

Use exactly these fields. The nonempty batch must match `expected` in order.
IDs and groups are opaque nonempty strings. IDs must be unique; groups may
repeat but must not be held out. Hits must be integer 0 or 1 for all five
arms. Both submission fields must be identical lowercase SHA-256 hex strings.

Stdout is one JSON object. Exit 0 returns
`{"accepted":true,"score_hash":"<sha256>","cases":1}` for this example.
The digest covers only `rows`, in order, serialized with Python
`json.dumps(rows, sort_keys=True, separators=(",", ":"), ensure_ascii=True)`
and encoded as ASCII. Exit 1 returns `{"accepted":false,"error":"<reason>"}`.

Tests: `python3 -B -m unittest discover -s tests -p test_transfer_accept.py -v`.
