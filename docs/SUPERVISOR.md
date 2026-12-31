# Private issue supervisor

CTOLoopRust owns the integration. Use a **dedicated Telegram bot and state directory** for this mode. The supervisor uses only [jamessfbay/PERFIT-DEV](https://github.com/jamessfbay/PERFIT-DEV) for GitHub handoffs. It does not clone the control repository or require code there. No change to the normal PR worker is required.

```text
allowed private chat -> telegram process -> SQLite inbox / outbox
                                              |
                              supervise process (one local lock)
                                              |
                 private issue body + last ten comments + local guidance
                                              |
                                  Codex master (read-only)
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
4. Provide the worker with `CTOLOOP_CONTROL_GITHUB_TOKEN` (prefer a token limited to read metadata and read/write Issues on PERFIT-DEV) or an authenticated `gh` account. Use a stable GitHub identity for receipt recovery. Provide **only the Telegram process** with `CTOLOOP_TELEGRAM_BOT_TOKEN`. Never put tokens in chat, TOML, or source files. Use one long poller per bot, without a webhook.
5. Run `bash scripts/supervisor.sh check`. This checks the CLI flags, checkout presence, and private repository visibility and Issues setting. It does not verify Telegram delivery, model access, or GitHub write permissions.
6. Run each in its own terminal or under a process manager:

   ```bash
   bash scripts/supervisor.sh telegram
   ```

   ```bash
   bash scripts/supervisor.sh supervise
   ```

   Append `--once` for one poll or at most one queued round. These are **live** commands, not dry runs. In bounded mode poll Telegram again after a round to deliver its notices. Do not run the legacy delivery service using this configuration.

## Chat

Send text directly in a private chat. Parsing is deterministic; no language model grants permissions.

| Text | Result |
| --- | --- |
| 优化缓存命中率，迭代三轮 | Create a private Issue, run up to three local rounds. |
| 创建任务 为解析器补回归测试 | Explicit new task. English: `new task Add parser tests`. |
| #128 继续 | Adopt an existing private issue or resume its paused task. |
| 查看进度 / 交接 / 对比结果 | Show status, last receipt, or last two reports. Send one phrase at a time. |
| 暂停 / 恢复 / 再跑两轮 | Interrupt, resume, or set the next round budget from the completed count. |
| 停止 / 停止所有任务 | Stop permanently, limited to your own tasks. |
| 重点检查并发问题 | Record guidance and pause. Send 继续 to sync and resume. |

Reply to the bot's task message or include a single issue number to target a task. If multiple tasks match, the bot asks you to choose. Other users cannot claim a linked issue. Forwarded messages, groups and unlisted senders cannot run tasks. This mode replaces legacy slash commands and subscriptions, except for numeric ID lookup. Keep a separate bot if you need the legacy interface.

## Session and execution rules

- To attach an existing trusted, idle Codex master, set the issue number and UUID in `[supervisor.master_bindings]` **before** first execution. Restart both processes and send `#128 继续`. No binding is needed for later rounds. A new issue without a binding gets a fresh master on its first successful turn. Sessions cannot move between issues. A failed resume, changed directory, or different returned UUID blocks the attempt. There is no fallback to the most recent thread.
- The local worker launches real Codex CLI processes, not simulated responses. One persistent planner per project proposes 1–6 ephemeral edits. Different projects can run concurrently; writes in one worktree are sequential. Each project gets a separate ephemeral read-only reviewer. The supervisor, not the model, chooses paths, validation commands, and limits. Local validation and review must both pass. Early completion or the round budget ends the run. A failed check blocks it. A finished round is not a deployed release.
- Each project uses a persistent detached Git worktree at `<worktree_root>/issue-<number>` based on local HEAD. No pull, commit, push, automatic merge, or deploy is scheduled. Inspect uncommitted changes there. If the original HEAD moves, inspect and reconcile manually; the worker does not reset edits.
- The default authority is local only. An optional [policy adapter](SUPERVISOR_AUTHORITY.md) can veto each turn, validation, and handoff. The service does not implicitly grant NOX approval or escalate from issue comments.
- GitHub is shared context, **not a command queue**. New comments are read before each round; an issue comment by itself cannot start the worker. Only send task information suitable for the private repo and your configured model. Redaction is best effort. Validation programs execute as the local user, outside the Codex sandbox, with a reduced environment. Use isolated runners for any untrusted code. Do not run on an account with production credentials.

## Recovery and tests

The runtime holds `state/runs.sqlite3`, local locks and worktrees. Keep this directory private, outside Git. Back up SQLite and the corresponding Codex sessions together. A restart parks interrupted rounds for inspection. A pause interrupts active Codex/validation processes, not already issued network requests. Inspect the worktree before continuing. A saved, unpublished handoff is retried with its original marker instead of repeating edits. Receipts are matched to the authenticated GitHub author. Telegram delivery can repeat after an interrupted send.

```bash
cargo test --locked --offline --test supervisor
cargo test --locked --offline
```

The integration tests use disposable local Git repositories and scripted transport/CLI fixtures. They do not contact remote services, spend model credits, or write production issues.
