# CTOLoopRust

**CTOLoopRust is the standalone Rust port of CTOLoop, a service for event-driven software delivery on GitHub.**

## What is CTOLoop?

CTOLoop is an event-driven, no-human-in-the-execution-loop software delivery service. It continuously watches governed GitHub state, starts isolated Codex and gstack workflows when an authorized event appears, and carries the work through analysis, code changes, validation, publishing, and optional production synchronization without someone supervising a terminal or chat session.

**No babysitting. No interactive agent session. GitHub is the control plane.** Repository policy, labels, validation commands, and protected paths are configured up front. Once an event satisfies that policy, CTOLoop executes the workflow, records the result, updates GitHub, and continues watching for the next event.

CTOLoop supports four primary workflows:

1. Answer read-only questions raised in GitHub Issues.
2. Review pull requests without modifying repository or GitHub state.
3. Diagnose failed GitHub Actions runs from bounded log context.
4. Turn an approved Issue into a validated candidate pull request.

For code changes, an optional native workflow layer adds bounded engineering playbooks, observable exit criteria, independent verification, and an append-only decision trail. The optional [governed delivery mode](https://github.com/jamessfbay/CTOLoop/tree/fb59ecced00bec7996be5ace5524c97229a3938d#governed-delivery) adds task dependencies, isolated competing candidates, validation receipts and restartable acceptance. The implementation runs inside CTOLoop and draws on [pstack](https://github.com/cursor/plugins/tree/main/pstack) and [b3ehive](https://github.com/weiyangzen/b3ehive).

CTOLoop does not pass production credentials to Codex. Target repositories own their CI and deployment policies; CTOLoop only invokes the commands explicitly configured for each repository.

## No-human, event-driven operation

CTOLoop is designed to run continuously as a daemon. GitHub state changes are its events and durable queue:

- An Issue receiving `agent:ready` triggers analysis and, when needed, an isolated implementation workflow.
- Passing all configured gates triggers commit, push, and pull-request creation.
- A merged CTOLoop pull request can enqueue a durable production job through the PR watcher. The scheduler also checks for missed merges.
- Failures are recorded in SQLite and reflected through GitHub labels and comments; the daemon keeps processing other configured repositories.

There is no human in the normal execution path. A human or another policy system may authorize work by applying a label, but nobody needs to remain online while it runs. If a task requires a genuine product decision, the pipeline stops safely and reports that input is required instead of guessing.

[Original Python CTOLoop](https://github.com/jamessfbay/CTOLoop/tree/fb59ecced00bec7996be5ace5524c97229a3938d)

## The Rust port

CTOLoopRust ships as a single `ctoloop` executable with bundled SQLite. It runs checks on your host with your project's build tools and uses GitHub CLI and Codex CLI for live delivery. The example configuration enables independent verification and a durable workflow that resumes from saved checkpoints after a restart. Auto-merge and production synchronization are opt-in. [Example configuration](config.example.toml) · [Migration from Python CTOLoop](#migrating-from-ctoloop)

The CLI also offers read-only PR review, diagnosis of failed GitHub Actions runs and local static security checks. An optional Telegram bot lets authorized users manage Issues and receive private updates for subscribed repositories. [PR review and CI diagnosis](#run-and-inspect-one-issue) · [Local security checks](#local-security-checks) · [Telegram bot](#manage-issues-from-telegram)

## How it works

An optional `[codex.read_only_runner]` profile in [the configuration example](config.example.toml)
routes only the named repository's PR review and CI diagnosis to LLM-Runner v1.
The profile must bind `["ctoloop", "owner/repo"]` and the configured model, with
`review` and `diagnosis` enabled. Use only an approved backend: diffs, issue data,
skills and bounded CI logs can leave the host. Runner failure does not silently
fall back to another model. CTOLoop retains response validation, implementation,
independent checks, PR publication and deployment control.

For independent evaluation, join the host's execution_results row with the
offline `llm-runner evidence` export using runner_request_id and runner_binding.
Check runner_receipt_sha256, runner_output_sha256 and runner_usage_tokens
against that export. The legacy output_sha256 hashes the complete CLI text,
not the structured output. Token counts are not dollar costs. Never treat the
model's verdict as an independent CI result.

```mermaid
flowchart TD
    A[Ready issue] --> B[Check author and labels]
    B --> Q[(SQLite queue and leases)]
    Q --> T{Read-only triage}
    T -->|Question| R[Post answer]
    T -->|Change| P[Define acceptance criteria and tasks]
    P --> W[Isolated Git worktrees]
    W --> V[Local checks and independent review]
    V -->|Retry with evidence| W
    V -->|Budget or policy stop| N[Needs input]
    V -->|Accepted tree| G[Commit, push and open PR]
    G --> H[Watch PR state and reviews]
    E[Explicit event or fallback poll] --> H
    H -->|Wake job| Q
    H -->|Merged and configured| D[Update production and verify health]
    V -.-> L[(Decisions, receipts and spend)]
    D -.-> L
```

The watcher sleeps between observations. An external event wakes the matching job, and the worker reads the current PR from GitHub before acting. Events can be delivered through the CLI. No inbound HTTP server is required. The default issue discovery mechanism is polling.

## Build and test locally

Use macOS or Linux, Git, Bash, a C compiler and stable Rust with Cargo, rustfmt and Clippy. The test suite creates temporary local Git repositories and uses fixtures for GitHub, Codex and Telegram.

```sh
git clone https://github.com/jamessfbay/CTOLoopRust.git
cd CTOLoopRust
./scripts/acceptance.sh
cargo run --locked --release --example durable
```

Cargo downloads missing dependencies on the first build. With the lockfile dependencies cached, use `CARGO_NET_OFFLINE=true ./scripts/acceptance.sh`. See [local acceptance](ACCEPTANCE.md) for coverage and limitations.

For the optional cross-project learning experiments, see the
[optimizer evolution study](docs/OPTIMIZER_EVOLUTION.md). It describes
the offline replay, performance measurements, and the evidence required
before an optimizer can be inherited.

## Offline operations and hotel trials

These development trials use LLM + RSI + HL. The LLM designs the search
rules. The local tools inherit winners and rank edits using measured
practice results. They run offline without a small language model, cached
language model scores or on-demand inference.

Run from this checkout with the existing PERFIT-Bench environment and
pinned local archives. Operations uses the sibling BI ranker. Hotel trials
use sibling NOX checks and Rust workers in `../LLM-KEE/target/release/`.
For a clean checkout or after updating LLM-KEE, build the matching workers
with the sibling's pinned Rust toolchain and cached Cargo dependencies.

```sh
(
  cd ../LLM-KEE &&
  cargo build --offline --locked --release \
    --bin kee-residual --bin kee-stage-editor --bin kee-stage-growth \
    --bin kee-confirm --bin kee-duel --bin kee-screen --bin kee-route
)
```

Debug builds do not refresh these release binaries. The current screen
worker accepts Fixed and Ridge. Route accepts an empty `readouts` array
for compatibility and returns empty `demand`. The hotel contest verifies
the selected fixed-index crossover with only `parent` and `seeds` in the
duel context. It checks the incumbent, decision and veto with `kee-confirm`
in the original stage order. No external ranking is required.

Run the development trials from this checkout.

```sh
py=../PERFIT-Bench/.venv/bin/python
"$py" -IB tools/operations_ab.py
"$py" -IB tools/hotel_compare.py
```

* **Operations** runs only the original rank-sum arm A on bank, churn and
  shoppers. Each of three rounds ranks six edits by hits and Brier loss,
  compares the top two with the parent on later validation rows, then
  inherits the winner. A retained parent widens the next menu. Each domain
  uses 18 early fits, nine late fits and one final fit on unchanged training
  rows. All three prediction vectors freeze before test grading.
* **Hotel** compares frozen, fixed top one, fixed top two and fixed/stall
  on both three-round panels. After the full first round, fixed/stall takes
  a second challenger only if none strictly improves both early metrics
  over the incumbent. Both properties lock selections before late feedback.
  Grading waits for all 12 cases to freeze.
* For additional hotel trials, use the same interpreter and `-IB` with
  `tools/screen_trial.py` for Fixed and Ridge, `tools/route_trial.py` for
  the combined comparison including Expand and LocalTie, or
  `tools/hotel_growth.py` for fixed/stall and rank-based expansion.
  Ridge uses only observed feedback from earlier rounds. Each command
  starts from local booking data and needs no input directory.
* Run `"$py" -IB tools/hotel_learning.py` for three generations of
  inherited editor search. See the [matched offspring results and replay](docs/HOTEL_LEARNING.md)
  and the [proposed L5 workplan](docs/L5_ROADMAP.md).

Each run prints a fresh directory under `target/` and a seal. Keep the
seal separately. To verify a run, set `run` and `seal` to its printed values
and repeat the same command with both flags. Operations replay uses

```sh
"$py" -IB tools/operations_ab.py --verify "$run" --expect-seal "$seal"
```

Replay checks inputs and recomputes receipts without writing to the run.
Run the focused checks with

```sh
"$py" -IB tools/test_operations_ab.py -v Rules Isolation
"$py" -IB tools/test_hotel_compare.py -v
"$py" -IB tools/test_hotel_growth.py -v
"$py" -IB tools/test_hotel_qwen4.py -v
"$py" -IB tests/test_hotel_transfer.py -v
"$py" -IB tests/test_stage_editor.py -v
```

For the optional receipt checks, pass the two verification flags to
`test_hotel_compare.py` with a controls run or to `test_hotel_growth.py`
with a growth run. Running `tools/test_operations_ab.py -v` without the
class names also recomputes the original A results.

The separate [hotel queue guard replay](docs/HOTEL_QUEUE_GUARD.md) reads
the sealed learning run in place. It tests an exploratory weekly queue
projection on all 12 exposed cases and prints the results to stdout.

Use `tools/test_hotel_compare.py` for current route and screen checks.
`tests/test_route.py` and `tests/test_screen.py` still supply retired score
arguments. The transfer unit tests cover chronology, masking and packing.
The historical route, screen and transfer receipt checkers depend on
retired inputs and cannot verify current runs. Use the matching current
trial command and its external seal for replay.

The [A/B study](docs/OPERATIONS_AB.md)
and [hotel comparisons](docs/HOTEL_COMPARE.md) are archival. Their old
seals apply only to those experiments. All panels have been used for
development and carry zero independent acceptance credit.

## Connect a repository

Live operation uses GitHub CLI (`gh`), Codex CLI and the target project's build tools. Issue images use `curl`. Run the worker under a dedicated OS account on a host suitable for executing the target's build and test commands.

Check `codex exec --help` for `--ephemeral`, `--output-schema`, `--output-last-message` and `--json`. If the CLI on your PATH is older, set `codex.executable` to a compatible binary. On macOS, one possible location is `/Applications/Codex.app/Contents/Resources/codex`.

1. Copy `config.example.toml` to `config.toml`. Set the repository, local checkout, base branch, worktree directory, Git author and validation commands. Select a model available to your Codex account. An empty model uses the CLI default.
2. Restrict who can apply the ready label. Set `automation.allowed_issue_authors` to restrict authors too. An empty list allows any author with a ready issue.
3. For interactive setup, uncomment `repositories.github.auth_config_dir` and choose a separate directory per account. Run `./auth.sh --list` and `./auth.sh 1` to authenticate and clone. For an existing checkout, you can use an authenticated CLI or specify `token_env` with the **name** of a repository-specific environment variable.
4. Run the checks below. `bootstrap` creates or updates GitHub labels. `watch` starts live processing and can publish branches, PRs and comments.

```sh
export PATH="$PWD/target/release:$PATH"
ctoloop doctor
ctoloop bootstrap
ctoloop watch
```

For background operation, use `./start.sh` and `./stop.sh` or adapt the supplied systemd unit. Use one supervisor per installation. SIGTERM stops polling and lets active work finish. The scripts accept `CTOLOOP_BIN`, `CTOLOOP_CONFIG`, `CTOLOOP_LOG_FILE`, `CTOLOOP_PID_FILE`, `CTOLOOP_START_TIMEOUT` and `CTOLOOP_STOP_TIMEOUT`. If no PID file exists, `stop.sh` checks the systemd unit named by `CTOLOOP_SYSTEMD_UNIT`, which defaults to `ctoloop-rust.service`. [Systemd unit](systemd/ctoloop-rust.service)

## Choose Codex, Google Antigravity or Grok Build from Telegram

The [private supervisor](docs/SUPERVISOR.md#choosing-the-cli) can run Telegram and authorized private GitHub Issue tasks with Codex, Google Antigravity or Grok Build CLI 2.x. In native mode, use `/cli status`, select a persistent chat default with `/cli grok`, `/cli antigravity` or `/cli codex`, or prefix a single task with `/grok`, `/agy` or `/codex`. Each provider retains its own conversation. Project sessions can use a different provider from Main. Codex remains the default.

Use the [mixed scheduling controls](docs/SUPERVISOR.md#mixed-scheduling) to configure Main, a project and its native Workers independently. For example, after installing and signing in to both CLIs, send each line separately.

```text
/cli main grok
/effort main high
/cli project CTOLoopRust codex
/model project CTOLoopRust gpt-6.3-astra
/effort worker CTOLoopRust medium
/workers CTOLoopRust 3
/cli status
```

Use `/models` to see configured model names. Worker CLI selection follows the project. Codex supports separate Worker defaults through `/model worker <project> <id>` and `/effort worker <project> <level>`. Telegram settings apply to new private tasks. GitHub Issues keep the TOML defaults.

Use a dedicated runtime. Native projects work in configured checkouts. The legacy supervisor uses detached worktrees.

## Manage Issues from Telegram

1. Create a bot and get its token. [BotFather guide](https://core.telegram.org/bots/tutorial#obtain-your-bot-token)
2. Add the following section to your config. Replace the example ID with your Telegram user ID. To look up your ID, start with `allowed_user_ids = []`, run the bot, and send `/id` in a private chat.

   ```toml
   [telegram]
   allowed_user_ids = [123456789]
   allow_issue_writes = false
   issue_poll_seconds = 60
   ```

3. Supply `CTOLOOP_TELEGRAM_BOT_TOKEN` in the bot process environment. Start it with the command below. It runs independently of `ctoloop watch` and uses `curl` and each repository's configured `gh` credentials. Run one polling process per token and use a bot with no active webhook. [Telegram long polling](https://core.telegram.org/bots/api#getupdates)

   ```sh
   ./target/release/ctoloop --config config.toml telegram
   ```

4. In a private chat, send `/repos` to confirm the configured repositories, `/issues` to check GitHub access, and `/subscribe` to receive notifications. To enable writes, set `allow_issue_writes = true`, give the GitHub account Issues write access, and restart the bot.

| Telegram command | Action |
| --- | --- |
| `/id`, `/help` | Find your Telegram user ID or see the command list |
| `/repos` | List configured repositories |
| `/issues closed 2` | List issues by state and page. Defaults to open issues, page 1 |
| `/issue 42` | Read issue details |
| `/activity 42 2` | Read page 2 of the issue's GitHub timeline |
| `/create Title \| Body` | Create an issue |
| `/comment 42 Text` | Post a comment |
| `/close 42`, `/reopen 42` | Change issue state |
| `/label 42 add bug`, `/assign 42 remove octocat` | Manage labels and assignees |
| `/subscribe`, `/unsubscribe`, `/subscriptions` | Manage private Issue notifications |

Add `--repo owner/repo` before the command's other arguments when multiple repositories are configured. For example, use `/issue --repo owner/repo 42` or `/subscribe --repo owner/repo`. Project commands require an allowlisted user in a private chat.

Subscriptions send summaries of new or changed issues with links. Polling can combine several changes to one issue into a single notification. Use `/activity` for individual timeline entries. Subscriptions, polling cursors and pending notifications persist in `state/runs.sqlite3` beside the config.

`ctoloop telegram --once` processes one batch of pending Telegram commands and issue notifications without waiting for new messages. If a write command loses its reply during a restart, check GitHub before sending the command again.

## Run and inspect one issue

```sh
ctoloop patch-issue --repository org/repo --issue 7
ctoloop drain --limit 1
ctoloop workflow-status --id issue:org/repo:7
ctoloop history
ctoloop history --run-id 1
ctoloop evidence --run-id 1
```

In durable mode, `once` discovers ready issues and `patch-issue` targets one ready issue. Both enqueue work. Run `drain` for a bounded batch of due jobs or leave `watch` running. A drained job can end in `needs_input`, `failed` or a scheduled retry. Check the job status before treating a batch as successful. With the runtime disabled, issue delivery runs synchronously.

Batch discovery counts newly accepted issues toward `max_issues_per_poll` and checks further pages for eligible work. An explicitly selected issue still has to pass its label and author checks.

For an active watch on PR 8, use a unique delivery key for each new event. Replaying a key is safe.

```sh
ctoloop workflow-event --id pr:org/repo:8 --key delivery-42 \
  --type github-pr --resource 'org/repo#8' --payload-json '{}'
ctoloop workflow-status --id pr:org/repo:8
```

| Operation | Command or setting |
| --- | --- |
| Review a PR locally | `ctoloop review-pr --pr 8 --json` |
| Check a PR for new npm supply-chain findings | `ctoloop review-pr --pr 8 --cloudflare-supply-chain --json` |
| Read an existing failed run on a project that uses Actions | `ctoloop diagnose-ci --run-id 42` |
| Post a report as a PR comment | Add `--pr 8 --publish` when the PR is not already specified |
| Synchronize a production checkout without running deployment hooks | `./update.sh org/repo` |
| Resume a stopped issue from its saved checkpoint | `ctoloop retry-issue --id issue:org/repo:7` |
| Resume a stopped deployment after resolving the cause | `ctoloop retry-production --id production:org/repo:8` |
| Inspect a connected repair policy and pending evaluations | `ctoloop rsi --repository org/repo status` |
| Configure multiple projects | Repeat `[[repositories]]` with unique checkout and worktree paths. Use `--repository org/repo` for targeted commands |

## Delivery controls

- **Local gates.** Configure validation as named argv arrays. Governed delivery freezes the commands, checks path ownership, records receipts against each candidate tree and reruns validation on the integrated tree. Protect validator sources with `frozen_paths`. The verifier runs separately in read-only mode.
- **Pull request evidence.** New pull requests list passing checks recorded for the published tree, along with any verification gaps and rollback risks reported by its independent verifier. The PR includes the local evidence run ID. Raw output, command arguments and per-criterion evidence stay on the worker. Jobs that resume from older checkpoints show the evidence available for that tree.
- **Bounded repair loop.** The example configuration allows up to three rounds per task. After the first failure, the next round uses the validation feedback to repair the candidate. After two failures, `workflow.looper` requires a different strategy and fresh evidence before starting a clean third round. The task pauses if replanning fails or all three rounds fail.
- **Optional planning.** Enable `workflow.blueprint` for dependency-ordered tasks with owned paths. Lean can check the dependency order. Enable `workflow.compete` for independent candidates selected by a numeric score or blind review. A scoring command must print exactly one line such as `SCORE: 12.5`.
- **Costs and reuse.** Set call, token and time limits in `workflow.budget`. Zero means unlimited. A token limit serializes model candidates and missing usage pauses the job. The example enables `workflow.knowledge` so later runs can use selected accepted and rejected outcomes from the same repository and playbook. Optional gstack guidance comes from local skill files.
- **gstack fallback.** When `fallback_to_codex` is enabled, a failed gstack PR review or CI diagnosis retries with plain Codex. Implementation stages run in separate worktrees and CTOLoop only integrates completed stages. A stage that needs user input pauses delivery. The native `cso` gate still applies before publication when configured.
- **Recovery.** SQLite transactions coordinate workers. Leases expire after a crash. Heartbeats renew ownership, while a separate stall timer tracks progress. Allow enough time for your slowest stage. Git tree and commit IDs let a retry check an existing branch or PR. Keep the checkout and its Git objects available while jobs are active.
- **PR status.** The watcher keeps the locally accepted commit SHA as its baseline. A different head stays in `head_changed` while the PR is open. With no production target, a merged PR is recorded as `pr-merged` in run history.
- **Production.** A configured production target enables synchronization after merge. Use a dedicated clean checkout for fast-forward updates or a separate checkout to copy tracked files. The copy validates the destination layout and stages the tracked files before updating live paths. Untracked paths that collide with a file-to-directory or directory-to-file change stop the copy. Keep production commands idempotent. Enable `durable_update` for checkpoints and `verify_after_update` for health checks. A failed health check does not roll back files.
- **GitHub checks.** The sample sets `github.observe_checks = false`. Older configurations that omit it still observe existing check results. No command dispatches a CI workflow. Other repositories may have their own automation triggered by pushes.

### Manage repair policies with PERFITRSI

Connect a repository to native PERFITRSI 0.13.0 to improve its repair policy across deliveries. CTOLoopRust continues to execute authorized Issues, validate changes and open pull requests. PERFITRSI selects and evaluates changes to the iteration limit and the point at which repair replans.

1. Failed deliveries on the active policy feed new experiments. PERFITRSI freezes a candidate and compares it with the current policy using paired replay and fresh shadow observations.
2. An independent reviewer approves the specific candidate and evidence before a canary starts. CTOLoopRust pins the selected policy per run and opens canary PRs as drafts.
3. Submit cumulative safety panels during longer canaries. PERFITRSI evaluates online evidence and confirms promotion or rollback against the host's recorded policy. When a canary expires, new Issues use the active policy even if the PERFITRSI worker is offline.

Set `repositories.rsi` for each repository you want to connect and register its baseline once. New live scopes require separate capture and receipt signers. Add `repositories.rsi.worker` to let `ctoloop watch` run the scheduler, set the host credential and use `ctoloop doctor` and `./start.sh`. The launcher reports readiness after startup checks pass. The project's evaluator supplies measured paired observations. [Registration example](examples/perfit-rsi.json) · [Setup, upgrade and evidence contract](PERFITRSI.md)

```bash
ctoloop rsi --repository org/repo status
```

The local integration test drives the native runtime through signed replay, shadow, approval, canary monitoring, rollback and promotion using synthetic evidence in temporary databases. [Reproduce the integration test](PERFITRSI.md#verify-the-integration-locally)

## Migrating from CTOLoop

Start with a new state directory or stop the old worker and back up its SQLite database before testing a copy. The database lives in `state/runs.sqlite3` beside the config. Relative checkout and worktree paths resolve from the working directory. Use absolute paths for services. The CLI accepts legacy single-repository TOML and multi-repository TOML.

History, evidence and watcher events have been exercised across both implementations. Rust can resume accepted tasks and production checkpoints from Python CTOLoop at `fb59ecc` when the saved policy matches the current configuration and the Git objects are available. A policy mismatch pauses recovery before publication or deployment. Keep one writer per installation. [Migration checks](ACCEPTANCE.md)

## Local security checks

```sh
ctoloop security-audit --revision HEAD --profile standard --json
```

The command checks committed content. It reports credential file paths and private-key markers without including the matched contents. It confirms private-key matches against Git blobs and verifies that advisory package names and versions appear in the pinned lockfile. Install `cargo-audit` and maintain a local RustSec checkout for dependency checks. The command uses `security_audit.advisory_db` or defaults to `~/.cargo/advisory-db`. Reports identify the database snapshot. [RustSec](https://rustsec.org/)

- `quick` checks credential paths and private-key markers.
- `standard` adds RustSec and checks whether tracked root Cargo settings enable HTTP debug logging. Known vulnerabilities and enabled debug logging fail the command. Advisory warnings appear in the report. [Cargo HTTP configuration](https://doc.rust-lang.org/cargo/reference/config.html#httpdebug)
- `deep` also treats RustSec warnings as findings.
- `--scope PATH` repeats for literal repository-relative paths. Include `Cargo.lock` explicitly to cover it in a scoped check. A whole-repository check with a root `Cargo.toml` reports a missing tracked lockfile as a finding.
- `--issue NUMBER --publish` posts an aggregate summary. Detailed results stay on the host.

Successful scans save `coverage-ledger.json`, `findings.json`, `run-metadata.json` and `REPORT.md` under `security_audit.state_root`, which defaults to `state/security-audits` beside the config. The ledger lists the checks that ran and any exclusions.

Enable `security_audit.enabled` to route an authorized issue with both `agent:ready` and `security:audit` to the local checks. The worker scans the fetched base branch, records the artifact path in `ctoloop evidence --run-id RUN_ID`, and posts an aggregate summary to the issue. Set `publish_issue_summary = false` to keep audit results local.

Append `"cso"` to `gstack.implementation_skills` and enable gstack to apply the `standard` checks to each final commit before it is pushed. Findings or an incomplete dependency check pause publication.

The native audit uses fixed static checks and a root Rust lockfile. Its artifacts use a separate schema from the upstream Cloudflare audit and cover the rules listed above.

### Run Cloudflare supply-chain checks

Use the repository skill `$cloudflare-static-audit` in Codex or run the checks directly through the CLI. This mode applies selected Cloudflare supply-chain controls to committed npm lockfiles and shrinkwrap files. It reports dependency downloads over HTTP, missing integrity metadata on recorded HTTP(S) URLs and Git dependencies without a pinned commit. The report includes the lockfile and package entry. [Cloudflare supply-chain guidance](https://github.com/cloudflare/security-audit-skill/blob/main/skills/security-audit/SUPPLY-CHAIN-AND-RELEASE.md)

```sh
ctoloop security-audit --profile quick --cloudflare-supply-chain --json
```

Set `security_audit.cloudflare_supply_chain = true` to include these checks in configured audits, including Issue-triggered runs. The coverage ledger lists the number of npm lockfiles checked in the selected Git scope.

Pass `--cloudflare-supply-chain` to `review-pr` to run the same rules on changed npm lockfiles. CTOLoop fetches the PR and its base into a temporary Git repository, verifies the commit IDs against GitHub, and checks the PR head against its merge base. It compares renamed lockfiles against their original paths when Git detects the rename. The scan reads committed blobs and runs without installing dependencies.

```sh
ctoloop review-pr --pr 8 --repository org/repo --cloudflare-supply-chain --json
```

The `cloudflare_supply_chain` JSON field contains the merge base, head commit, number of lockfiles checked and new findings. Use those findings alongside the read-only review verdict. Results stay local by default. With `--publish`, CTOLoop checks the PR revisions again and posts the review with the aggregate supply-chain result.

### Import Cloudflare audit reports

Use `security-audit-import` to add an existing Cloudflare run to CTOLoop history. The import reads the seven artifacts produced by Python CTOLoop. It checks the recorded commit against the local Git checkout and runs the original findings and coverage validators. Install Node.js and set `security_audit.skill_root` to a trusted Cloudflare skill installation when it differs from `~/.codex/skills/security-audit`. [Python CTOLoop artifact contract](https://github.com/jamessfbay/CTOLoop/blob/fb59ecced00bec7996be5ace5524c97229a3938d/src/ctoloop/security_audit.py#L22-L31)

```sh
ctoloop security-audit-import --directory ./archived-audit/run-1 --repository org/repo --revision HEAD --profile standard --json
ctoloop evidence --run-id 42
```

Use the run ID returned by the import with `evidence`. Use `--revision` to select an older commit when needed. Pass `--issue NUMBER` to associate the import with an issue in local history. Re-importing the same bundle for the same repository and issue reuses the run ID.

History preserves the source run's complete or incomplete status. SQLite stores the commit, profile, bundle digest and counts by verdict and coverage status. The original bundle remains the source for detailed findings. Validation checks the artifact schema and repository revision.

[MIT license](LICENSE)
