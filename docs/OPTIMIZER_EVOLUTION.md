# Learning which rules to search

The offline runner proposes changes to the algorithm that generates six
search rules. It keeps the original if a comparison fails. It does not
modify the NOX runtime or publish releases.

See the separate [company and product status study](VENTURE_STUDY.md) for the four-source Rust evaluation.

## Measured outcome

UCI Bike Sharing, 350 previously studied days. A hit is one chosen hour
with at least 400 rentals. The data are public and already seen during
development. Each attempt uses a different time window.

| 2012 | Parent rows | Candidate rows | Original hits | Candidate hits | Gains / losses | Verdict |
|---|---:|---:|---:|---:|---:|---|
| Jan–Apr | 305 | 290 | 70 | 70 | 0 / 0 | Hold |
| May–Aug | 416 | 396 | 112 | 113 | 6 / 5 | Hold |
| Sep–Dec | 539 | 513 | 97 | 97 | 0 / 0 | Hold |

All windows contain sparse seven-day blocks. The middle window also
regressed on five individual days. The three attempts left the original
optimizer in place. No window was dropped. An extra hit in aggregate
does not establish recursive gains.

## Reproduce

Run `bash scripts/check-kee.sh` for the standalone native build and tests.
If a sibling LLM-KEE checkout contains the search worker, the check also
compares the two Rust source files byte for byte. With the offline siblings
and public panel present, use `bash scripts/check-kee.sh --replay` to verify
both frozen reports and run the integration tests. Set `CARGO_NET_OFFLINE=true`
to use only cached dependencies.

Use Rust 1.89+ and Python 3.11+ in CTOLoopRust alongside NOX, PERFIT-Bench,
PERFITRSI and the supporting LLM repositories. The only learning engine here
is the pinned LLM-KEE Rust worker in `engines/kee-search`. The launcher checks
the worker against its source, manifest and Cargo.lock on every request.
Rebuild it after changing any of those inputs. Missing and stale binaries
stop the study. No installed Python KEE package or sibling learner is loaded.

The public fixture is PERFIT-Bench/results/meta-bike-v1.json. Compare the
frozen plan with the one in tests/fixtures/optimizer-rust.json before running.
Use a new journal for a new implementation. BI preserves the earlier study.

```sh
cargo build --locked --release --manifest-path engines/kee-search/Cargo.toml
cargo test --locked --manifest-path engines/kee-search/Cargo.toml
python3 -B tools/meta_evolution.py --freeze
python3 -B tools/meta_evolution.py --lock 78400c19f77bba559010d6fce19831bab082e859c4a4c78f45c773ab2c8e059b \
  --journal /tmp/ctoloop-optimizer-rust.sqlite \
  --check tests/fixtures/optimizer-rust.json
python3 -B tools/benchmark_evolution.py
python3 -B tools/search_replay.py --check tests/fixtures/switch-rust.json
python3 -B -m unittest discover -s tests -p 'test_meta_evolution.py'
```

Omit `--check` to print a report. A successful check means the report
reproduces, even when every verdict is hold. The optional journal uses
NOX checkpoints. A rerun recomputes predictions and rejects any divergence
before continuing. Use a private journal path for non-public inputs. Protect
the original pins, grant store and journal separately from the worker.

## What changes and what stays fixed

1. PERFIT-Bench supplies a complete outcome vector per case. NOX checks
   LLM-CLAW receipts, LLM-KG case/source uniqueness and time splits. Each
   inner training split must settle before its validation examples begin.
2. The inherited algorithm is an ordered six-slot schedule. Slots 0–5
   reference LLM-KEE's original search operators, 6–11 its adaptive ones.
   Each operator generates a rule from the current history. One edit replaces
   one slot with an unused operator. Previously tried schedules cannot recur.
   The first round considers 36 edits. Three prior 28-row validation folds
   rank each schedule. An inner tie with the incumbent blocks advancement.
3. A separate Rust worker receives only settled training contexts, rewards
   and the schedule history. CTOLoop checks the edit and reruns the Rust worker with caching disabled. LLM-Runner
   evaluates four arms with six rules each. CTOLoop's search audit recomputes
   scores, winning rules and choices. The journal binds predictions to the
   input and previous receipt before NOX scores the outer window.
4. The candidate sees at most floor(20 × parent rows / 21). Compare it
   against the original at full history, the current parent at its own
   budget, and the parent using the candidate's shorter history. PERFITRSI
   must request replication on all three comparisons. Only then is the new
   schedule and reduced history fraction inherited by the next offline round.
   A hold resets the streak. Later rounds can use earlier settled feedback.
   Rows are a sample budget, not total compute cost. The outer evaluation
   excludes proposal search from its six-rule count.
5. BI publishes the historical report and separate timing samples for local
   review. Neither file is a credential. The worker and evaluator still share
   a machine and trusted code. Process separation is not a security boundary.

## New panels and L5 evidence

Use `--panel PATH --pin DIGEST --freeze` to inspect a new plan. The digest
is NOX's SHA-256 of canonical JSON. Use the same input arguments with
`--lock REVIEWED_LOCK --grants PATH --journal PATH` to run. External panels
must satisfy NOX's full-feedback schema. LLM-MemShare requires transitive
review grants for panel, learner and campaign, bound to the panel digest,
plan.versions.learner and the new plan lock, respectively. Recipient is
`nox-meta`. The public exemption applies only to the pinned example.

For a prospective study reserve independently collected, non-overlapping
windows of complete weeks before observing results. Allow at least 265
settled initial examples so the reduced candidate can form the inner folds.
Report every round, including failures. Use a separately controlled verifier
to check provenance, per-generation costs and positive efficiency gains.
The offline runner cannot attest to novelty or issue production approvals.
NOX's signed generation chain, live shadow, 10% and 50% canaries, actual
model and database operation, recovery and rollback still need live evidence.

## Historical Python timings

The historical benchmark compared a fresh six-rule search per edit with split-local
reuse of identical rule scores and choices. The second comparison replaces
full-history scans with a bounded 28-day window on the earlier
[switching replay](SEARCH_REPLAY.md). Each path warms up once. Twenty
paired runs alternate order and compare outputs. Raw samples are in
BI/landing/assets/optimizer-timing.json.

| Local operation | Median before | Median after | Ratio |
|---|---:|---:|---:|
| First neighborhood, 36 edits | 361.76 ms | 43.13 ms | 8.39× |
| Switching replay, 350 days | 31.27 ms | 2.91 ms | 10.74× |

The historical timing excludes startup and I/O. The current native benchmark includes process startup and JSON transport.
The ratios describe separate components and cannot be multiplied together.
