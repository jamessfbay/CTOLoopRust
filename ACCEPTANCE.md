# Local acceptance for 0.1.0

The release build was exercised on macOS with Rust 1.91.1 and Git 2.23.0 on December 11, 2026. All validation ran locally. This repository contains no GitHub Actions workflow.

## Reproduce the release checks

```sh
./scripts/acceptance.sh
```

The script checks Bash syntax and Rust formatting, runs Clippy on all targets with warnings treated as errors, builds the locked release binary, runs release tests and executes a durable queue example. The example uses a temporary SQLite database and reopens it between events.

| Suite | Passed | Coverage |
| --- | ---: | --- |
| [Policy](tests/policy.rs) | 90 | Configuration, response contracts, dependency graphs, ownership, scores, image rules, process control, PR state and tracked file synchronization |
| [Runtime](tests/runtime.rs) | 14 | Concurrent claims, deadlines, recovery, stale lease rejection, event replay, late notifications, budgets and production ordering |
| [Flows](tests/flows.rs) | 33 | Real CLI, local Git worktrees and bare remotes, scripted GitHub and Codex responses, publication recovery, review, health checks and launchers |
| **Total** | **137** | **0 failed, 0 ignored** |

The interrupted-delivery test kills a real worker after a local push, expires the lease in the test database and restarts the CLI. It checks that the job finishes with one implementation invocation. A separate test simulates a lost PR creation response and verifies that the restart reuses the PR. The two parallel candidate tests also passed ten consecutive release runs after serializing Git worktree registration and removal.

## Additional migration checks

The comparison used [CTOLoop at fb59ecc](https://github.com/jamessfbay/CTOLoop/commit/fb59ecced00bec7996be5ace5524c97229a3938d). These checks ran separately from the native test suite.

- Created a temporary database using Python CTOLoop, read its history and evidence with Rust, woke a waiting PR through the Rust CLI twice with the same delivery key and checked that Python saw one event and a pending job.
- Created a second database with Rust, compared column names, declared types and nullability for all nine tables, then wrote a Python run and read it from Rust.
- Ran the original five authentication and four script tests in a temporary directory against the Rust launchers. The update tests used the new release executable path. All nine passed.
- Ran the Rust doctor with local Git and GitHub fixtures and the actual bundled Codex CLI for help and login status. No model request was made.

## Boundaries

The tests use temporary production directories and local test doubles for external services. They do not establish behavior with live issue delivery, model availability, a real PR merge, remote image downloads, systemd, Lean or production infrastructure. Long waits were tested by advancing stored deadlines. There was no multi-day soak test. The original Python suite and this suite have different coverage.

## Local security checks

The subsequent security update adds seven flow tests, bringing the native total to 144. They cover checks pinned to a commit, redacted evidence, scope handling, missing lockfiles, issue routing and publication gates. The publication tests use local Git remotes and a deterministic `cargo-audit` fixture.

A separate run used `cargo-audit` 0.22.1 and RustSec snapshot `9af89d8`. The original lockfile matched [RUSTSEC-2026-0459](https://rustsec.org/advisories/RUSTSEC-2026-0459.html) in bundled SQLite. After updating `libsqlite3-sys` from 0.30.1 to 0.39.1, the check matched zero known vulnerabilities across 136 locked packages. The [chrono maintenance advisory](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) remains visible as a warning in the standard profile.

The checks exercise known Rust advisories and selected credential rules. Coverage excludes the upstream Cloudflare and gstack agent audit workflows, discovery of new vulnerabilities and deployment testing.
