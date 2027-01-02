# Private issue supervisor

## Native Codex transport

For one trusted operator, configure these keys under the existing `[supervisor]` section, then restart both services:

```toml
direct_master = true
native_codex = true
max_concurrent_issues = 5
direct_write_all_repositories = true
# Required if github_intake is enabled:
github_status = true
```

Telegram text and authorized private Issue rounds each start at their own persistent Main thread in [Codex App Server](https://developers.openai.com/codex/app-server/). For repository work, Main plans the task and assigns an objective to each affected project with `run_projects`. It can also use native sub-agents to help with planning. Simple conversation can stay in Main.

1. Main submits independent projects in one call so their sessions can run in parallel. For dependent projects, it can collect the earlier results first and dispatch the next project in a separate call. The `max_projects` limit applies to the entire Main turn.
2. Each project opens a fresh Codex CLI session in its configured checkout. Its coordinator uses Codex's native sub-agent tools to split the objective, start workers, collect their handoffs, and close them. Independent work can run concurrently. `max_workers_per_project` configures Codex's concurrent sub-agent limit for the project (default 6).
3. Main combines the project reports and sends one reply to Telegram or hands the result back to the Issue. The ephemeral project CLI process and its native sub-agents exit after collection, cancellation or timeout. A handoff records reported work and checks for review.

- Main dispatches project work before acquiring its own write lease. CTOLoop acquires a checkout lease before opening a writable project session, and Codex's sub-agents inherit that session's sandbox. Each project's write scope covers its checkout. The first checkout is writable by default. Writes in additional projects require `direct_write_all_repositories = true`. Project sessions run without escalation or network access.
- The project dispatch tool works on resumed Main threads. Project sessions inherit the Main deadline and stop signal. The optional release tool stays on direct Telegram Main.
- Each chat and each Issue resumes its own stored thread, not an open editor conversation. One sequential Telegram Main runs independently of up to `max_concurrent_issues` Issue Main turns (default 5, range 1-32). A single GitHub poller owns command cursors, labels and intake even at capacity. Set `issue_poll_seconds = 10` under `[telegram]` for a ten-second interval between polls (default 60). This is polling, not a webhook. Newly eligible Issues are queued in SQLite; the oldest queued Issue gets the next free slot after status reconciliation. A stopped attempt must exit before that Issue can restart. The `--once` command remains sequential.
- Main starts read-only. It requests write directories together through `request_permissions` for direct local actions. Only writes within configured roots qualify for an automatic turn grant. Checkout leases last until the corresponding session exits. Waiting for a busy checkout counts against the turn timeout. Stop or restart releases local process locks.
- Approved unsandboxed commands can address arbitrary paths. They need exclusive access to all configured checkouts for that command; if busy, the request is refused. Release confirmation checks the target checkout locks before executing. Locks coordinate this supervisor and its release broker, not independent editors, uncooperative external tools or other state directories.
- Use a trusted Codex profile and trusted repositories. Live web search and native delegation are enabled. MCP comes from local Codex configuration, not the VS Code UI. The child process does not inherit arbitrary service secrets; integrations requiring environment credentials or a GUI may be unavailable. Check configured MCP servers and local rules before enabling: MCP services may have independent access outside the shell sandbox.
- Shell networking starts disabled. Codex can request escalation. Read the command, paths and scope before accepting in the authorized private chat. A command approval is single-use; explicit permission grants may cover the rest of that turn. Unknown requests, unsupported forms, unrelated threads, stale buttons, cancellations and timeouts (at most five minutes) fail closed. A supervisor restart invalidates pending requests.
- Keep publication confirmation separate. Only direct Main gets the optional release broker. An Issue, a tool permission click or an attachment is not a release confirmation. Confirm on the broker preview. No force pushes.
- To revert, wait for idle, set `native_codex = false` and restart both processes. Inspect local edits before switching; no changes are transferred back into old worktrees.

## Legacy execution diagram (native_codex = false)

CTOLoopRust owns the integration. Use a **dedicated Telegram bot and state directory** for this mode. The supervisor uses only [jamessfbay/PERFIT-DEV](https://github.com/jamessfbay/PERFIT-DEV) for GitHub handoffs. It does not clone the control repository or require code there. No change to the normal PR worker is required.

```text
private Telegram text -> SQLite inbox / outbox -> personal Codex CLI Master

Legacy /issue only       ----> mission queue
                                    |
private GitHub assignments -> supervise process (one local lock)
                                              |
                 private issue body + last ten comments + local guidance
                                              |
                                  Issue Master (read-only)
                                     /                 \
                       project thread A             project thread B
                        workers 1..6                 workers 1..6
                         validation                   validation
                     independent review           independent review
                                     \                 /
                             same master -> handoff receipt
                                     |                |
                           private issue comment   Telegram notice
```

## Setup

1. Use a trusted, dedicated OS account with Git, Bash, curl, GitHub CLI, and a signed-in local Codex CLI. The CLI must support JSONL exec, explicit resume, ignoring user config and ignoring rules. Use the full executable path if the copy on PATH is older. Keep the same Codex home across restarts.
2. From the CTOLoopRust source checkout:

   ```bash
   cargo build --release --locked
   bash scripts/supervisor.sh init
   ```

   The launcher creates `../CTOLoopRuntime/config.toml` from [the example](../examples/supervisor.toml) without replacing an existing file. Set `CTOLOOP_SUPERVISOR_HOME` to an absolute path to use another directory. The launcher changes into that directory first. Repository paths resolve against the **working directory**, state against the **configuration directory**.
3. Set `telegram.allowed_user_ids` to the trusted numeric Telegram user IDs. The empty example fails closed. Set `codex.executable`. Configure only trusted repositories, each with a unique worktree root outside all checkouts and at least one local acceptance command. The first checkout is the read-only master working directory. Do not reorder it while missions are active. Use frozen validator paths. Preinstall dependencies for offline validation.
4. Set the value of `CTOLOOP_TELEGRAM_BOT_TOKEN` in the runtime directory's `.env` (mode 600). Run `init` again to add a missing file without replacing existing settings. Only the launcher's `telegram` mode reads this key, as literal text, unless it is already set in the environment. Restart that process after editing. Direct binary invocation still requires an exported token. Use one long poller per bot, without a webhook.

   Provide the worker with `CTOLOOP_CONTROL_GITHUB_TOKEN` (prefer a token limited to read metadata and read/write Issues on PERFIT-DEV) or an authenticated `gh` account. Use a stable GitHub identity for receipt recovery. Never put tokens in chat, TOML, or source files.
5. Run `bash scripts/supervisor.sh check`. This checks the CLI login and flags, checkout presence, and private repository visibility and Issues setting. It does not spend a model turn or test Telegram delivery or GitHub write permissions. The worker checks login on startup. If signed out, start in a trusted local terminal to see the device verification URL and code. A detached service fails closed: use the configured executable with `login --device-auth` locally and restart. Do not send login codes through Telegram, GitHub or logs.
6. Run each in its own terminal or under a process manager:

   ```bash
   bash scripts/supervisor.sh telegram
   ```

   ```bash
   bash scripts/supervisor.sh supervise
   ```

   Append `--once` for one poll or at most one queued round. These are **live** commands, not dry runs. In bounded mode poll Telegram again after a round to deliver its notices. Do not run the legacy delivery service using this configuration.

## Chat

Send text directly in a private chat. Only private messages from allowlisted users are accepted. By default, chat is read-only and uses a bounded local Git snapshot. To grant one trusted operator local CLI access, set `direct_master = true` under `[supervisor]` and restart both processes.

With `direct_master = true`, the poller handles `/sessions`, `/close` and `/cancel` locally, even while Codex is busy. Other authorized private text (including /start, /id, /help, /issue, /push and confirmations) goes to one CLI turn after secret redaction. The first configured checkout is the working directory. The CLI resumes the same private thread by UUID across restarts, separate from GitHub planners and any unrelated terminal sessions.

### Running sessions

After a valid Allow or Decline click, Telegram removes only the corresponding Codex permission prompt. The button acknowledgement and execution result are independent of deletion; transient deletion failures are retried without replaying the authorization.

- Native Telegram Main and working Issues show the turn's total agents and the subset that are native sub-agents. Each CLI session lists its own sub-agents (Main advisors or project workers). `已启动` counts distinct child thread IDs observed this turn. `执行中` counts those still active according to the latest Codex events. A follow-up can reactivate an existing child without increasing the started count. A project exit clears its active count. A zero means no matching events have been observed. The bot abbreviates thread IDs and refreshes the same message.
- `/sessions` lists this operator's active Telegram and Issue Main turns, elapsed time, progress, thread suffix if known and the number of queued Issues. For native turns with progress tracking it shows the same per-session counts and thread IDs. Only Main turns are independently selectable with `/close`.
- `/close` shows a five-minute menu. Each button stops one specific run. `/close S12` uses the same run handle; `/close main` and `/close #4` target the current private or Issue turn respectively. A completed run handle is never reassigned.
- Stopping interrupts the current Codex process, not the supervisor. It does not erase history, close GitHub Issues, discard queued chat messages or undo edits. A subsequent message resumes the private conversation. Wait for the final stop notice; active publications cannot be stopped from the menu.

### Stop an Issue from Telegram

In an authorized private chat, select `/cancel` from the slash menu. Pick a numbered button to stop the corresponding local Issue and its Workers. Up to 20 running, queued, paused or blocked tasks appear. Buttons expire after five minutes and cannot target a changed attempt. Alternatively send `/cancel 52` or `/cancel #52` to stop that Issue directly. No task is inferred from free text, replies, or the most recent chat. Stopping preserves the worktree, does not close GitHub or roll back changes, and does not interrupt private Master chat. A stop request is not confirmation of Worker exit. With Issue notifications enabled the final stopped status follows after the active turns exit.

Legacy direct mode enables local edits and tests with workspace-write, no general network access or interactive escalation. Use a trusted checkout and an isolated account. The optional release tool below is only available to the Main Session. GitHub intake remains independent. With GitHub status control enabled, the private chat also receives temporary Issue progress and permanent results.

Set `direct_write_all_repositories = true` under `[supervisor]` to allow the trusted direct master to edit and test all configured checkouts on both new and resumed turns. Restart the services after editing the configuration. Each additional checkout gets its own write root, never the shared parent directory. Review repository paths before adding them: this setting also covers future entries. With the default `false`, direct mode keeps the first checkout and, when publishing is enabled, the configured landing directory. This setting does not change workers, network access, protected Git metadata or release approvals.

The final reply is split into Telegram-sized messages. Errors do not fall back to a repository dump or a different thread. Interrupted direct turns are not automatically retried: check for partial edits first. To verify in temporary checkouts with real CLI turns, run `CTOLOOP_TEST_CODEX=/absolute/path/to/codex cargo test --test supervisor live_direct_master_uses_workspace_and_resumes -- --ignored`.

### Private attachments in direct mode

Send a document (for example XLSX, CSV, PDF, DOCX, ZIP or source code) or a photo directly to the bot. Only the authorized operator's private, non-forwarded messages qualify. Put your request in the caption, or send the file alone and give the instruction in the next message. Each attachment is a separate Main Session turn. A file alone requests a short acknowledgement, not automatic analysis or execution.

The bot downloads up to 20 MiB per file into a private `uploads/` directory next to the runtime config, outside the checkout. It passes the display name, generated absolute path, byte count and caption to Codex. Recognized images are also attached via `--image`; Telegram photos use the largest available resolution. Document parsing depends on local tools. Treat files as untrusted; never send credentials. Files remain available for follow-up turns until the operator removes them. Do not commit or serve this directory.

Download failures and oversize files produce a private notice instead of a CLI turn. Resend failed uploads or messages consumed by an older text-only bot as new messages. A release confirmation must always be a separate operator action.

### Temporary progress in direct mode

For longer turns the poller sends one silent status message after a two-second grace period. It edits that message at most once every five seconds. Counts are observed operations, not a success score. Below the operation and timer, direct chat and working Issues show the first sentence of the latest eligible public Codex update (up to 60 characters including the ellipsis, plus the speaker for Issues). Only live CLI `item.completed` events with `type=agent_message` and `phase=commentary` qualify. No rollout replay, raw tool events, reasoning, unphased messages or final answers are used for this snippet. Updates containing detected credentials, URLs or common local paths are skipped. The filters are best effort; use only a trusted private chat. The temporary snippet is cleared when the status finishes and is not added to the Issue journal.

Final replies use the normal durable outbox. Only the temporary message is deleted after delivery of the final reply, including all parts of a long reply. A restart queues an interruption notice and cleans up the previous status without replaying the turn. Progress delivery is best effort and never authorizes work.

### Legacy controls (direct_master = false only)

| Text | Result |
| --- | --- |
| /start | Confirm private user access and project count. |
| Ordinary text | Ask a read-only question using a local status snapshot. |
| `/issue Improve the cache hit rate for three rounds` | Create a private PERFIT-DEV issue and run up to three local rounds. |
| `/issue create Add tests for #33` | Explicit creation when the goal itself contains an issue reference. |
| `/issues` | List your ten most recently updated local missions. |
| `/issue #128` | Read task status. |
| `/issue #128 continue` | Adopt an existing private issue or continue with its own Master. |
| `/issue #128 handoff` or `/issue #128 compare results` | Last receipt or last two reports. |
| `/issue #128 pause`, `/issue #128 resume`, `/issue #128 run two rounds` | Pause, resume, or set the next round budget. |
| `/issue #128 stop` or `/issue stop-all` | Stop permanently, limited to your own tasks. |
| `/issue #128 focus on concurrency issues` | Record guidance and pause. Send `/issue #128 continue` to sync and resume. |

Only `/issue` and its alias `/issues` route Telegram input to the mission queue. Plain text, even a reply to a task notice or `#128 continue`, never controls missions. Always specify the issue number for individual controls. Private chat history is not sent to GitHub. Each issue has its own persistent Master for planning and handoff; project workers implement the plan in isolated worktrees. Other users cannot claim a linked issue. Forwarded messages, groups and unlisted senders cannot run tasks. Keep a separate bot for legacy commands.

## Optional publication broker

Off by default. Configure `[supervisor.publish]` in the private runtime TOML (see the example). This requires direct mode and exactly one trusted operator. Keep the SSH private key outside the checkouts, with mode 0600, and independently verify the host fingerprint before adding it to known_hosts. No key contents are required in Telegram. Only the CLI Main Session can request a preview or confirmation using the local `operator_release` stdio tool. The tool is scoped to one active turn. It uses a fixed SSH destination and the configured repositories. Direct mode also gains write access to the site's landing directory.

Describe the requested work in one message. Main chooses whether to invoke a tool. The following are examples of user intent, not bot commands. Permission to call the tool is not permission to publish. Only a verified broker preview receives **Confirm release** and **Cancel** buttons. Telegram checks the private operator, bot, message and pending snapshot. Confirm queues the corresponding one-time `/confirm CODE` for Main; Telegram does not execute the release. Cancel revokes the preview. Neither model output nor a tool argument alone can authorize a release.

The five-minute window starts at preview creation. Main must claim the confirmation before expiry and the snapshot must still match. After either click, replacement or expiry, the bot queues every part of the preview for deletion and keeps the final result. A delayed or failed Telegram deletion cannot make an old button valid again.

| Message | Preview |
| --- | --- |
| `/deploy` | Copy a snapshot of the landing page and assets via SCP, excluding tests, dotfiles and non-static types. No remote deletion. |
| `/push BI` | Commit eligible worktree changes including non-ignored new files and push the reviewed snapshot to the configured GitHub main. |
| `/push all` | Review all configured main checkouts. Unrelated existing changes can be included: inspect each diff before confirming. |
| `/release all` | Both steps, upload first. A blocked repository prevents issuing a combined preview. |
| **Confirm release** | Confirm once within five minutes. A new preview supersedes the previous one. The exact command `/confirm CODE` and its Chinese equivalent are still supported. |

These commands use the configured checkouts, **not** detached Issue worktrees. No automatic merge, pull, force push, deletion, credential enrollment or retry. Resolve existing staged changes and branches behind origin/main manually. Credentials for Git must already work noninteractively. File checks are not a full secret scanner or CI. Confirm only after reviewing the local changes and passing tests. A failed operation can leave partial uploads, local staging, commits or earlier pushes. Inspect the server and repositories before retrying. Publication status is recorded in `supervisor_publications`.

## GitHub work intake

Opt in with `github_intake = true` in `[supervisor]` and exactly one Telegram operator. Start the Telegram process to register the bot first. As the authenticated GitHub account `jamessfbay`, open an Issue in the private control repository with the title prefix `[task]` or the label `agent:ready`. Put the objective and acceptance criteria in the issue. The worker checks eligible open issues, including existing ones, at startup and between rounds according to `telegram.issue_poll_seconds`. Each issue number is adopted once per runtime for one local round. The worker rechecks the author, work marker, open state and bounded goal before execution. Pull requests and CTOLoop-created issues are excluded. Without status control, closing or editing an issue does not cancel an already running process. Telegram mission controls require legacy mode.

### Automatic intake and private attachments

With intake and status enabled, set `github_auto_from` to the first Issue number to accept without a prefix or label. Only open Issues authored by the authenticated owner qualify. Existing open Issues at or above that number are included. Below that number the explicit markers still work. Create and apply the `discussion` label before submission to exclude discussion-only Issues, even with an explicit marker. Adding it during execution pauses the assignment at the next check; remove it and comment `/resume` to restart. Comments never create assignments.

Set `github_attachments = true` for up to five GitHub-hosted files (20 MiB each) from the verified assignment, never comments. The supervisor downloads from `https://github.com/user-attachments/files/…` with the control credential or local gh login. Only an allowlisted HTTPS storage redirect is followed without credentials. The local Issue Master, project planner, workers and reviewer receive the file path, byte count and SHA-256. Files persist in private `issue-uploads/` beside the runtime configuration; exclude it from version control and remove files manually when finished. Office files require `unzip`. An attachment failure blocks the round. No general network access, spreadsheet links, macros or release permissions are granted to agents.

### Private Issue status control

With `direct_master`, `github_intake` and `github_status` enabled, Telegram edits one silent progress message per active Issue, independent of private chat. Queued and working states share this message. It shows the latest role and operation category, not commands or tool output. Paused or unassigned open Issues have a temporary notice for about one minute. Completed, blocked, stopped, closed and review-required results stay in chat. When available they include the redacted handoff summary. The bot removes a visible progress message only after delivering the corresponding result. Fast runs can skip the temporary message entirely.

The initial scan silently baselines existing Issues except newly adopted tasks. Plain Issues are notification-only until explicitly eligible for intake. Pull requests, unrelated labels, comments and title edits do not generate alerts on their own. Snapshots and notifications commit together in SQLite. Notifications never start a Codex turn. Polling may miss intermediate changes between scans.

Set `github_status = true` alongside `github_intake = true` in `[supervisor]`. The private PERFIT-DEV account needs Issue write access. Create the following labels once. Only these labels are managed; other labels are preserved. Local mission state is authoritative. Labels do not authorize releases, merges, or retries.

| Label | Meaning | New standalone owner comment |
|---|---|---|
| `agent:ready` | Queued; also a submission marker on a new Issue | `/pause`, `/stop` |
| `agent:working` | Running in isolated Issue worktrees | `/pause`, `/stop` |
| `agent:paused` | Interrupted, paused or assignment withdrawn | Restore original assignment, then `/resume` |
| `agent:blocked` | Execution, checks or handoff failed | Fix the cause, then `/retry` |
| `agent:review` | Round limit reached, goal still incomplete | `/continue`, `/continue 2` or `/stop` |
| `agent:done` | Successful local handoff reported completion, not deployment | `/continue N` for 1–20 more rounds |
| `agent:manual-done` | GitHub closed as completed, without a verified local handoff | Reopen, then comment `/resume` after the paused label appears |
| `agent:stopped` | Terminal | Open a new Issue |

Use a fresh, unedited comment as the authenticated owner, not a Telegram command. The first sync records historical comments without starting work from old resume/retry requests. Subsequent commands are consumed once in comment-ID order. Plain comments remain untrusted context. Reapplying a label does not requeue a known task. Closing as completed records GitHub completion separately unless the local handoff already passed. Other closures stop active work. Reopening never automatically restarts a task. Edited GitHub assignments pause when the normalized goal changes. Commands are polled at `telegram.issue_poll_seconds` (60 seconds by default), including during a round for the running Issue. Cancellation is cooperative and does not undo prior edits. Network failures can delay synchronization. The supervisor never closes Issues automatically.

## Session and execution rules

The planner, detached worktree and independent validation rules below apply only when `native_codex = false`. Native mode retains the identity and thread binding rules.

- To attach an existing trusted, idle Codex master, set the issue number and UUID in `[supervisor.master_bindings]` **before** first execution. Restart both processes. Manual adoption with `/issue #128 continue` requires legacy mode. No binding is needed for later rounds. A new issue without a binding gets a fresh master on its first successful turn. Sessions cannot move between issues or reuse a private chat. A failed resume, changed directory, or different returned UUID blocks the attempt. There is no fallback to the most recent thread.
- The local worker launches real Codex CLI processes. One persistent planner per project proposes 1–6 edits. Different projects can run concurrently; writes in one worktree are sequential. Each worker and independent read-only reviewer starts a fresh, logged CLI session. Only planners resume their previous thread in a subsequent round. The supervisor chooses paths, validation commands and limits. Local validation and review must both pass. Early completion or the round budget ends the run. A failed check blocks it. A finished round is not a deployed release.
- Each project uses a persistent detached Git worktree at `<worktree_root>/issue-<number>` based on local HEAD. No pull, commit, push, automatic merge, or deploy is scheduled. Inspect uncommitted changes there. If the original HEAD moves, inspect and reconcile manually; the worker does not reset edits.
- The default authority is local only. An optional [policy adapter](SUPERVISOR_AUTHORITY.md) can veto each turn, validation, and handoff. The service does not implicitly grant NOX approval or escalate from issue comments.
- GitHub comments are untrusted context and cannot start work. Only send task information suitable for the private repo and your configured model. Redaction is best effort. Validation programs execute as the local user, outside the Codex sandbox, with a reduced environment. Use isolated runners for any untrusted code. Do not run on an account with production credentials.

## Follow an issue locally

From the checkout run `bash scripts/supervisor.sh logs 2` to follow the last 40 lines and new
events for PERFIT-DEV #2. Ctrl+C stops the viewer, not the mission. When upgrading a
running supervisor, this command follows the latest 40 local turns via read-only SQLite
until the timeline exists (state, round, attempt, role, turn status, start, finish). Under the runtime
configuration directory, `logs/issues/2/` contains:

- `timeline.log`: UTC observations across projects. The prefix records round, attempt, SQLite turn ID, role and operation.
- `master.jsonl`, `BI-project.jsonl`, `BI-worker-1.jsonl`, `BI-verify.jsonl` and `BI-review.jsonl`:
  append-only per-role events across retries, including the CLI thread ID when available.
- `summary.md`: local turn index and handoff link refreshed after dispatch and on startup.
  A returned turn is not proof that the project passed validation or was released.

Run `bash scripts/supervisor.sh sessions 2` (requires jq) to list native Codex rollout paths by turn and attempt.
The lookup uses the same CODEX_HOME as the service, defaulting to ~/.codex. Old ephemeral sessions
cannot be reconstructed. Native rollouts may contain private prompts, code and command output;
keep them local. They are never forwarded to Telegram or copied into the journal.

The timeline assigns local IDs (C1, C2, ...) to exact commands within one CLI turn. IDs
restart with each turn. It flags three identical consecutive commands, three consecutive
unsuccessful command results, or 120 seconds without a CLI event. These are diagnostic
signals only: a search can return 1 when nothing matched, and a long test can be silent.
Observation intervals are not command durations. Only an explicit reviewer verdict
indicates review success; returning from a step alone is not acceptance.

Use `bash scripts/supervisor.sh stats 2` for counts by attempt (jq required). Token totals
include only turns with reported usage; cached input is part of input, not an extra charge.
Exit counts include validation commands when logged. Snapshot-only history is excluded.

The journal records operation categories, observed durations, exit codes when reported, thread IDs
and token counts, not raw commands, prompts, output, reasoning, attachment contents or private chats.
Malformed or oversized CLI lines (>128 KiB) are marked skipped. On startup issues without a timeline
receive labeled SQLite history snapshots, not reconstructed CLI activity. Logging is best effort;
an unavailable journal never retries work. Keep these private files outside Git and rotate archived
issues according to your local retention policy.

## Recovery and tests

The runtime holds `state/runs.sqlite3`, local locks and worktrees. Keep this directory private, outside Git. Back up SQLite and the corresponding Codex sessions together. A restart parks interrupted rounds for inspection. A pause interrupts active Codex/validation processes, not already issued network requests. Inspect the worktree before continuing. A saved, unpublished handoff is retried with its original marker instead of repeating edits. Receipts are matched to the authenticated GitHub author. Telegram delivery can repeat after an interrupted send.

```bash
cargo test --locked --offline --test supervisor
cargo test --locked --offline
```

The integration tests use disposable local Git repositories and scripted transport/CLI fixtures. They do not contact remote services, spend model credits, or write production issues.
