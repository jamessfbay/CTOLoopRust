# Supervisor authority: local NOX adapter contract

This is a CTOLoop subprocess protocol, not a NOX API or evidence of live
approval. The supervisor only recognizes `attachment`, `plan`, `work`, `review`, `verify`
and `handoff`. A policy can narrow this set, never grant commit, push,
deployment or other operations.

The optional `attachment` operation authorizes one GitHub file URL from the
verified assignment before planning. Its input is the URL, not credentials.
The resulting local reference and content digest accompany subsequent turns.

With `[supervisor].authority_command = []` (default), a valid step returns
`local-only:<step_hash>`. This is a local audit label, not a policy grant.
To require a policy decision for **every** step, configure an operator-owned
adapter. Example paths only:

```toml
[supervisor]
authority_command = ["/opt/ctoloop/bin/local-policy", "--policy", "/etc/ctoloop/policy"]
```

The executable must be absolute. Arguments are literal, with no shell or
substitution. The process starts in `/` with the inherited environment
cleared and a five-second timeout. Keep the executable, dependencies,
configuration and policy records outside agent-writable paths. Use absolute
paths and no secrets in argv. This is trusted code, **not a sandbox**:
use a local-only adapter and enforce any required isolation on the host.
Command failure, timeout or invalid output denies the step without fallback.

## Request

One newline-terminated UTF-8 JSON object on stdin. Only the six fields
below are sent. No prompt, issue body, worktree content, report, credential
or raw input digest is passed.

```json
{
  "issue": 42,
  "attempt": 3,
  "role": "worker:1",
  "operation": "work",
  "step_hash": "22294a9800b94c68ab8c7414fc9898b1e36f0707dc8f0c8a58ed437b2b6d4983",
  "expires_at": 1060
}
```

- `issue` and `attempt` are positive signed 64-bit integers. `role` is a
  supervisor identifier, never free text. Identifiers match `[A-Za-z0-9._:/-]{1,128}` in full.
- The caller hashes the exact step input with SHA-256 to obtain `input_hash`
  (64 lowercase hex characters). `step_hash` is SHA-256, also lowercase hex,
  over the following UTF-8 fields joined by a single LF, **no final LF**:
  `ctoloop.supervisor.v1`, decimal issue, decimal attempt, role, operation,
  input_hash. The example uses the input bytes `fixture` with no newline.
- `expires_at` is the request time in whole Unix seconds plus 60. It bounds
  the decision to start this step, not the runtime of the step. The example
  uses a synthetic clock at 1000 and is expired.

## Decision

To deny, exit nonzero. To allow, exit zero and write exactly one UTF-8 JSON
object of at most 4096 bytes to stdout. Echo all six fields unchanged and
add only boolean `allow: true` and an opaque, non-secret `authority_ref`
identifier. The `local-only:` prefix is reserved. Example **test fixture**:

```json
{
  "issue": 42,
  "attempt": 3,
  "role": "worker:1",
  "operation": "work",
  "step_hash": "22294a9800b94c68ab8c7414fc9898b1e36f0707dc8f0c8a58ed437b2b6d4983",
  "expires_at": 1060,
  "allow": true,
  "authority_ref": "test:42"
}
```

Missing, duplicate, extra, mistyped or mismatched fields, a false decision,
trailing data, or a response outside `[expires_at - 60, expires_at)` all
fail closed. Diagnostics are not decisions. The returned reference is for
audit, not a reusable credential.

## Strict adapter example

Pseudocode for a deployment with an independently verified local NOX grant
store. The store and verifier are installation-specific, not provided by
CTOLoop. Never generate an approval just by echoing the request.

```text
on any error or uncertain result: exit 1
r = parse_exact_request(stdin)  # reject duplicates, unknown fields and wrong types
require now < r.expires_at <= now + 60
key = (r.issue, r.attempt, r.role, r.operation, r.step_hash)
g = require_one_verified_local_grant(configured_policy_scope, key)
require g.key == key and g.decision == "allow" and not g.revoked
require g.valid_from <= now < r.expires_at <= g.valid_until
require g.reference is a valid non-reserved identifier
enforce any usage limits atomically, or deny
write_json(stdout, { ...r, allow: true, authority_ref: g.reference })
exit 0
```

Scope the store to one trusted supervisor deployment and control repository:
issue numbers are not globally unique. The step hash is deterministic, not
a signature or nonce. The adapter must enforce revocation and any single-use
rules; the bridge does not cache decisions or consume grants.
