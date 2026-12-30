# PERFITRSI repair policy runtime

CTOLoopRust hosts native [PERFITRSI](https://github.com/jamessfbay/PERFITRSI/blob/main/RUNTIME.md). PERFITRSI owns experiment rounds, evaluation thresholds, budget, approvals and release decisions. CTOLoopRust executes authorized GitHub Issues and records their policy versions and outcomes.

| Stage | Host behavior |
| --- | --- |
| Feedback and freeze | Forward failed deliveries on the active strategy. Confirm the parent and register a candidate and a frozen evidence snapshot. |
| Replay and shadow | Supply paired observations for the frozen snapshot. PERFITRSI evaluates acceptance, cost, elapsed time, repair attempts, contracts and violations. |
| Approval | An independent reviewer approves the exact current binding using a separate credential. |
| Canary | Route a stable percentage of new Issue runs to the candidate during the approved window. Canary PRs are drafts. |
| Promote or roll back | Read back the effective policy from SQLite. Expired canaries route new runs to the active policy even while the PERFITRSI worker is offline. |

The selected policy controls `max_iterations` and `replan_after_stalls`. The last round is the pause limit. Replanning requires a different strategy and new evidence. CTOLoop pins the policy across worker restarts and sources improvement decisions from PERFITRSI for connected runs. Existing delivery and validation policies still govern the GitHub work.

## Register a repository

Use native `rsi 0.15.0` or the previously supported `rsi 0.13.0` with the single-command runtime interface. Rebuild the host and run `python3 tests/perfit_runtime.py target/debug/ctoloop ../PERFITRSI/target/release/rsi` before rollout. Keep the SQLite database and CTOLoop state directory on a persistent filesystem private to the operator. The configured repository needs durable delivery, frozen validation, independent verification and manual merge. Existing delivery checkpoints finish under their original policy.

```toml
[repositories.rsi]
tenant = "your-org"
project = "your-repo"

[repositories.rsi.worker]
engine = "/opt/perfit-rsi/bin/rsi"
database = "state/perfit-rsi.sqlite3"
host_token_env = "CTOLOOP_RSI_HOST_TOKEN"
interval_seconds = 5

[repositories.rsi.signing]
source_key = "<capture-public-key-hex>"
receipt_key = "<receipt-public-key-hex>"
source_signer = "/opt/perfit-rsi/bin/sign-source"
receipt_signer = "/opt/perfit-rsi/bin/sign-receipt"
```

Set `RSI_BIN` and `RSI_DB` to absolute paths. Fill in the [sample registration](examples/perfit-rsi.json) with your project, registered reviewer ID and candidate rules. Supply distinct random owner, host and reviewer credentials of at least 24 bytes. For a new live scope, set the same two distinct Ed25519 public keys in the registration and CTOLoop config.

Each configured signer receives a JSON object on stdin with `message` and `capture`. It checks the capture against its own source or receipt policy and signs the exact UTF-8 bytes of `message`. It prints the 64-byte signature as hexadecimal on stdout. Keep private keys in the separate signer services. CTOLoop verifies each signature against the configured public key before saving a receipt, and PERFITRSI verifies it on ingestion. [Signed capture protocol](https://github.com/jamessfbay/PERFITRSI/blob/cf5418f89fa2d00e7e61a6c323d5ffcb954cdf2f/RUNTIME.md#signed-captures)

```bash
RSI_TOKEN="$RSI_OWNER" RSI_HOST_TOKEN="$RSI_HOST" RSI_REVIEW_TOKEN="$RSI_REVIEWER" \
  "$RSI_BIN" runtime "$RSI_DB" < examples/perfit-rsi.json

ctoloop rsi --repository your-org/your-repo init \
  --baseline repair-baseline-v1 --epoch install-1 |
  RSI_TOKEN="$RSI_HOST" "$RSI_BIN" runtime "$RSI_DB"
```

## Start the registered worker

Set the scheduler paths to the same binary and database used for registration. Relative paths resolve from the CTOLoop configuration directory. Use `CTOLOOP_RSI_HOST_TOKEN` for a single credential or a distinct name such as `CTOLOOP_RSI_HOST_TOKEN_REPAIR` for each repository. CTOLoop checks the engine version, host credential, signing keys and registered binding before starting the scheduler.

```bash
export CTOLOOP_RSI_HOST_TOKEN="$RSI_HOST"
ctoloop doctor
./start.sh
ctoloop rsi --repository your-org/your-repo status
```

The systemd service also uses `ctoloop watch`. Supply the host credential through the service environment. The same process stops the Issue worker and the PERFITRSI scheduler on shutdown. Send deliberate cost or regression signals with the native host credential. The runtime guide documents the owner, host and reviewer commands.

For an external scheduler, configure the repository scope without the `worker` section and run `ctoloop rsi advance` at an interval within the 30-second observation grace period.

```bash
RSI_TOKEN="$RSI_HOST" ctoloop rsi --repository your-org/your-repo advance \
  --engine "$RSI_BIN" --database "$RSI_DB"
```

## Measure and release

Use independently measured paired observations with the metrics in the [CTO profile example](https://github.com/jamessfbay/PERFITRSI/blob/cf5418f89fa2d00e7e61a6c323d5ffcb954cdf2f/examples/cto.json). Replay uses archived evidence. Shadow uses fresh executions. The project's evaluator supplies baseline counterfactuals and measured cost and contract evidence. In signed scopes each arm also supplies an immutable `source_record_id`. The native evaluator applies the configured gates and reports insufficient evidence when the panel cannot support a decision.

```bash
ctoloop rsi --repository your-org/your-repo status
ctoloop rsi --repository your-org/your-repo stage-panel < paired-evidence.json
```

A panel contains `snapshot`, `kind` (`replay`, `shadow` or `observed`) and `pairs`. Every pair uses the frozen ID in its `snapshot_id`. If the runtime reserves a resource quota, include measured `usage` with `cases`, `tokens` and `micros` on replay and shadow panels. Panel contents are immutable for a snapshot and phase. Use the native owner retry command to freeze a new snapshot after inconclusive evidence.

For an observed pair use `issue-N` as the case ID and `ctoloop-run-ID` as the candidate evidence ID. The host checks the run's repository, version, rollout round, time window and recorded acceptance result. Use the routes in host status and `ctoloop evidence --run-id ID` to source measurements. Stage online evidence in time for the observation deadline.

At approval, use the native `approve` or `deny` command with the registered reviewer ID, credential and current binding. During the example's long canary, the evaluator submits a new cumulative safety panel at least every 60 seconds. A safety panel contains `look_id`, `snapshot` and `pairs`. Keep the submitted rows unchanged and append new observations. CTOLoop cross-checks routed runs and adds scope, timing and allocation counts.

```bash
ctoloop rsi --repository your-org/your-repo monitor < safety-panel.json
```

The final observed panel includes the same unchanged prefix. A missed monitoring deadline or failed online check triggers rollback. Rollback restores the repair policy for future Issue runs. GitHub PRs and deployments follow their own repository policies.

## Upgrade from 0.11

Drain outstanding approvals and canaries before stopping writers. Back up both the runtime SQLite database and CTOLoop state, then update the configured engine. The native runtime migrates existing scopes and keeps prior job IDs and credentials. Existing unsigned registrations can continue in their recorded mode. To adopt signatures, enroll the two public keys with the native owner `configure` command while quiescent and add the matching signers to CTOLoop config. Run `ctoloop doctor` before restarting the scheduler. [Upstream upgrade instructions](https://github.com/jamessfbay/PERFITRSI/blob/cf5418f89fa2d00e7e61a6c323d5ffcb954cdf2f/RUNTIME.md#upgrade-and-operate)

## Verify the integration locally

```bash
python3 tests/perfit_runtime.py target/release/ctoloop ../PERFITRSI/target/release/rsi
```

The test uses temporary databases, disposable Ed25519 keys, an Ed25519-capable OpenSSL executable and synthetic paired observations. It drives the native worker through signed replay, shadow, approval, canary monitoring, rollback and a second round that promotes.

Pass the path to a native `rsi 0.11.0` binary as the third argument to also test migration of an unsigned registration and recovery of a pending receipt.
