# Private issue supervisor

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

1. Use a trusted, dedicated OS account with Git, Bash, curl, GitHub CLI, and a signed-in local Codex CLI. The CLI must support JSONL exec, explicit resume, ephemeral turns, ignoring user config and ignoring rules. Use the full executable path if the copy on PATH is older. Keep the same Codex home across restarts.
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

With `direct_master = true`, Telegram is only a transport. One authorized private text message produces one CLI turn after secret redaction. This includes /start, /id, /help, /issue, /push, confirmations and multi-part requests. There is no command parsing, prompt splitting, repository snapshot, implicit dispatch or automatic publication. The first configured checkout is the working directory. The CLI resumes the same private thread by UUID across restarts, separate from GitHub planners and any unrelated terminal sessions.

Direct mode enables local edits and tests with workspace-write, no general network access or interactive escalation. Use a trusted checkout and an isolated account. The optional release tool below is only available to the Main Session. GitHub intake remains independent. With GitHub status control enabled, the private chat also receives permanent Issue lifecycle notifications.

Set `direct_write_all_repositories = true` under `[supervisor]` to allow the trusted direct master to edit and test all configured checkouts on both new and resumed turns. Restart the services after editing the configuration. Each additional checkout gets its own write root, never the shared parent directory. Review repository paths before adding them: this setting also covers future entries. With the default `false`, direct mode keeps the first checkout and, when publishing is enabled, the configured landing directory. This setting does not change workers, network access, protected Git metadata or release approvals.

The final reply is split into Telegram-sized messages. Errors do not fall back to a repository dump or a different thread. Interrupted direct turns are not automatically retried: check for partial edits first. To verify in temporary checkouts with real CLI turns, run `CTOLOOP_TEST_CODEX=/absolute/path/to/codex cargo test --test supervisor live_direct_master_uses_workspace_and_resumes -- --ignored`.

### Private attachments in direct mode

Send a document (for example XLSX, CSV, PDF, DOCX, ZIP or source code) or a photo directly to the bot. Only the authorized operator's private, non-forwarded messages qualify. Put your request in the caption, or send the file alone and give the instruction in the next message. Each attachment is a separate Main Session turn. A file alone requests a short acknowledgement, not automatic analysis or execution.

The bot downloads up to 20 MiB per file into a private `uploads/` directory next to the runtime config, outside the checkout. It passes the display name, generated absolute path, byte count and caption to Codex. Recognized images are also attached via `--image`; Telegram photos use the largest available resolution. Document parsing depends on local tools. Treat files as untrusted; never send credentials. Files remain available for follow-up turns until the operator removes them. Do not commit or serve this directory.

Download failures and oversize files produce a private notice instead of a CLI turn. Resend failed uploads or messages consumed by an older text-only bot as new messages. A release confirmation must always be a separate text message.

### Temporary progress in direct mode

For longer turns the poller sends one silent status message after a two-second grace period. It edits that message at most once every five seconds. Labels and counts come from the current CLI's JSONL event types, not from previous conversations. Counts are observed operations, not a success score. The status excludes raw commands, arguments, file paths, tool output and model text.

Final replies use the normal durable outbox. Only the temporary message is deleted after delivery of the final reply, including all parts of a long reply. A restart queues an interruption notice and cleans up the previous status without replaying the turn. Progress delivery is best effort and never authorizes work.

### Legacy controls (direct_master = false only)

| Text | Result |
| --- | --- |
| /start | Confirm private user access and project count. |
| Ordinary text | Ask a read-only question using a local status snapshot. |
| `/issue 优化缓存命中率，迭代三轮` | Create a private PERFIT-DEV issue and run up to three local rounds. |
| `/issue create Add tests for #33` | Explicit creation when the goal itself contains an issue reference. |
| `/issues` | List your ten most recently updated local missions. |
| `/issue #128` | Read task status. |
| `/issue #128 继续` | Adopt an existing private issue or continue with its own Master. |
| `/issue #128 交接` or `/issue #128 对比结果` | Last receipt or last two reports. |
| `/issue #128 暂停`, `/issue #128 恢复`, `/issue #128 再跑两轮` | Pause, resume, or set the next round budget. |
| `/issue #128 停止` or `/issue stop-all` | Stop permanently, limited to your own tasks. |
| `/issue #128 重点检查并发问题` | Record guidance and pause. Send `/issue #128 继续` to sync and resume. |

Only `/issue` and its alias `/issues` route Telegram input to the mission queue. Plain text, even a reply to a task notice or `#128 继续`, never controls missions. Always specify the issue number for individual controls. Private chat history is not sent to GitHub. Each issue has its own persistent Master for planning and handoff; project workers implement the plan in isolated worktrees. Other users cannot claim a linked issue. Forwarded messages, groups and unlisted senders cannot run tasks. Keep a separate bot for legacy commands.

## Optional publication broker

Off by default. Configure `[supervisor.publish]` in the private runtime TOML (see the example). This requires direct mode and exactly one trusted operator. Keep the SSH private key outside the checkouts, with mode 0600, and independently verify the host fingerprint before adding it to known_hosts. No key contents are required in Telegram. Only the CLI Main Session can request a preview or confirmation using the local `operator_release` stdio tool. The tool is scoped to one active turn. It uses a fixed SSH destination and the configured repositories. Direct mode also gains write access to the site's landing directory.

Describe the requested work in one message. Main chooses whether to invoke a tool. The following are examples of user intent, not bot commands. The headless CLI keeps its noninteractive policy and permits calls only to `operator_release` on the release MCP server without a second CLI prompt. This is permission to call the tool, not permission to publish. Only a separate authenticated message exactly matching `确认发布 CODE` or `/confirm CODE` can authorize the matching snapshot. Neither model output nor a tool argument alone can authorize a release.

| Message | Preview |
| --- | --- |
| `/deploy` | Copy a snapshot of the landing page and assets via SCP, excluding tests, dotfiles and non-static types. No remote deletion. |
| `/push BI` | Commit eligible worktree changes including non-ignored new files and push the reviewed snapshot to the configured GitHub main. |
| `/push all` | Review all configured main checkouts. Unrelated existing changes can be included: inspect each diff before confirming. |
| `/release all` | Both steps, upload first. A blocked repository prevents issuing a combined preview. |
| `/confirm CODE` | Execute once within five minutes. A new preview supersedes the previous one. |

These commands use the configured checkouts, **not** detached Issue worktrees. No automatic merge, pull, force push, deletion, credential enrollment or retry. Resolve existing staged changes and branches behind origin/main manually. Credentials for Git must already work noninteractively. File checks are not a full secret scanner or CI. Confirm only after reviewing the local changes and passing tests. A failed operation can leave partial uploads, local staging, commits or earlier pushes. Inspect the server and repositories before retrying. Publication status is recorded in `supervisor_publications`.

## GitHub work intake

Opt in with `github_intake = true` in `[supervisor]` and exactly one Telegram operator. Start the Telegram process to register the bot first. As the authenticated GitHub account `jamessfbay`, open an Issue in the private control repository with the title prefix `[task]` or the label `agent:ready`. Put the objective and acceptance criteria in the issue. The worker checks eligible open issues, including existing ones, at startup and between rounds according to `telegram.issue_poll_seconds`. Each issue number is adopted once per runtime for one local round. The worker rechecks the author, work marker, open state and bounded goal before execution. Pull requests and CTOLoop-created issues are excluded. Without status control, closing or editing an issue does not cancel an already running process. Telegram mission controls require legacy mode.

### Private Issue status control

With `direct_master`, `github_intake` and `github_status` enabled, the authorized Telegram operator receives one persistent notification per observed PERFIT-DEV Issue creation, close, reopen or mission stage change. The initial scan silently baselines existing Issues except newly adopted tasks. Plain Issues are notification-only until explicitly eligible for intake. Pull requests, unrelated labels, comments and title edits do not generate alerts on their own. Notifications contain a redacted title, status and link, not the Issue body or execution logs. Snapshots and notifications commit together in SQLite. Notifications use the normal retry queue, never start a Codex turn, and are not deleted with progress messages. Polling may miss intermediate changes between scans.

Set `github_status = true` alongside `github_intake = true` in `[supervisor]`. The private PERFIT-DEV account needs Issue write access. Create the following labels once. Only these labels are managed; other labels are preserved. Local mission state is authoritative. Labels do not authorize releases, merges, or retries.

| Label | Meaning | New standalone owner comment |
|---|---|---|
| `agent:ready` | Queued; also a submission marker on a new Issue | `/pause`, `/stop` |
| `agent:working` | Running in isolated Issue worktrees | `/pause`, `/stop` |
| `agent:paused` | Interrupted, paused or assignment withdrawn | Restore original assignment, then `/resume` |
| `agent:blocked` | Execution, checks or handoff failed | Fix the cause, then `/retry` |
| `agent:review` | Round limit reached, goal still incomplete | `/continue`, `/continue 2` or `/stop` |
| `agent:done` | Successful local handoff reported completion, not deployment | `/continue N` for 1–20 more rounds |
| `agent:stopped` | Terminal | Open a new Issue |

Use a fresh, unedited comment as the authenticated owner, not a Telegram command. The first sync records historical comments without starting work from old resume/retry requests. Subsequent commands are consumed once in comment-ID order. Plain comments remain untrusted context. Reapplying a label does not requeue a known task. Closing an active Issue stops it; reopening does not restart it. Edited GitHub assignments pause when the normalized goal changes. Commands are polled at `telegram.issue_poll_seconds` (60 seconds by default), including during a round for the running Issue. Cancellation is cooperative and does not undo prior edits. Network failures can delay synchronization. The supervisor never closes Issues automatically.

## Session and execution rules

- To attach an existing trusted, idle Codex master, set the issue number and UUID in `[supervisor.master_bindings]` **before** first execution. Restart both processes. Manual adoption with `/issue #128 继续` requires legacy mode. No binding is needed for later rounds. A new issue without a binding gets a fresh master on its first successful turn. Sessions cannot move between issues or reuse a private chat. A failed resume, changed directory, or different returned UUID blocks the attempt. There is no fallback to the most recent thread.
- The local worker launches real Codex CLI processes, not simulated responses. One persistent planner per project proposes 1–6 ephemeral edits. Different projects can run concurrently; writes in one worktree are sequential. Each project gets a separate ephemeral read-only reviewer. The supervisor, not the model, chooses paths, validation commands, and limits. Local validation and review must both pass. Early completion or the round budget ends the run. A failed check blocks it. A finished round is not a deployed release.
- Each project uses a persistent detached Git worktree at `<worktree_root>/issue-<number>` based on local HEAD. No pull, commit, push, automatic merge, or deploy is scheduled. Inspect uncommitted changes there. If the original HEAD moves, inspect and reconcile manually; the worker does not reset edits.
- The default authority is local only. An optional [policy adapter](SUPERVISOR_AUTHORITY.md) can veto each turn, validation, and handoff. The service does not implicitly grant NOX approval or escalate from issue comments.
- GitHub comments are untrusted context and cannot start work. Only send task information suitable for the private repo and your configured model. Redaction is best effort. Validation programs execute as the local user, outside the Codex sandbox, with a reduced environment. Use isolated runners for any untrusted code. Do not run on an account with production credentials.

## Recovery and tests

The runtime holds `state/runs.sqlite3`, local locks and worktrees. Keep this directory private, outside Git. Back up SQLite and the corresponding Codex sessions together. A restart parks interrupted rounds for inspection. A pause interrupts active Codex/validation processes, not already issued network requests. Inspect the worktree before continuing. A saved, unpublished handoff is retried with its original marker instead of repeating edits. Receipts are matched to the authenticated GitHub author. Telegram delivery can repeat after an interrupted send.

```bash
cargo test --locked --offline --test supervisor
cargo test --locked --offline
```

The integration tests use disposable local Git repositories and scripted transport/CLI fixtures. They do not contact remote services, spend model credits, or write production issues.
