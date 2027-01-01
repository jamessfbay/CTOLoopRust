# Does less training data improve the review queue?

**Decision: keep rule 7.** None of the three annual proposals met the
replication gate. They therefore share a parent. Three attempts do not
establish three successive generations of learning.

[Aggregate results and implementation pins](../tests/fixtures/formd-review-v1.json)
are reproducible with the sibling repositories NOX, LLM-KEE, PERFITRSI and
PERFIT-Bench, Python 3.11+, curl and the cached locked Rust toolchain.

```sh
bash scripts/check-disclosures.sh             # download the exact archive if absent
bash scripts/check-disclosures.sh --offline   # reuse a verified local copy
```

The check fails on drift. An exact reproduction of a held result is a
successful check. It leaves a fresh journal in the ignored target directory.

## Source and disclosure time

Weio, [US Private Fundraises: SEC Form D Filings](https://huggingface.co/datasets/weio-ops/sec-form-d/tree/4c185803226e8adb1891935e8fa452e1a6d06357),
CC BY 4.0 per publisher, derived from [SEC Form D data](https://www.sec.gov/data-research/sec-markets-data/form-d-data-sets)
and EDGAR filings. We used only the public offerings archive, verified against
the Git LFS SHA-256. The derived analysis filters records, groups issuers and
calculates aggregate scores. No raw offering rows are included in Git.
The snapshot contains 792,865 filings and 366,020 distinct primary CIKs
with original notices. The provider reports completeness through 2026-12-23.

The target is a D/A in this snapshot for the same primary CIK during the
90 calendar days **after** the close of the observation week. This includes
amendments to other offerings by the same issuer. A zero means no matching
record in that interval. The target measures amendment workload, not success,
failure or returns. Filing dates have day precision. They cannot prove an
intraday publication time or the historical availability of every corrected
field in today's archive. CIKs separate legal issuers, not corporate families.
The test is a historical holdout within this campaign, not externally certified
unseen data. The first scored run exhausted these windows for future tuning.

## Protocol fixed before the first score

Plan SHA-256 `c6ef97972dee3961197636f027b7d293bf4340be681e760d1b4851ef26d2275b`.

* Keep the earliest original D per primary CIK in the archive. Split issuers
  by the first bit of SHA-256 over `formd-v1/<numeric CIK>`. Zero selects
  the test partition. An issuer cannot appear in training and testing, or
  in two test windows. The source and date coverage were checked before scoring.
* In each test year use 39 seven-day blocks starting January 1. The remaining
  days let all labels mature before the next challenge. Using 52 blocks would
  have included 38,512 queries but overlapped the feedback period. The final
  plan covers 28,519 distinct test issuers, including 1,176 later D/A cases.
* Use the first 84 days of each of the eight preceding half-years for training.
  Each half-year's outcomes settle before the next one begins. Each proposal
  uses the most recent floor(20n/21) labels. The Rust worker fits smoothed
  category rates for industry, offering duration and indefinite amount flags
  (the last two form one category). It selects from nine rules by squared loss
  on three earlier blocks and excludes previous proposals. Only a replication
  decision can update the parent. This is a bounded rule search.
* Select floor(10% of each week's eligible filings), breaking ties by hashed
  issuer. Measure hits, precision, Brier score and the difference in hits
  against the full parent per 1,000 candidate training rows. This measures
  label efficiency. It does not account for computation or financial cost.
* A candidate needs positive inner gain, more hits and lower Brier against
  the uniform prior, full parent and same-budget parent. The existing PERFITRSI
  paired gate compares issuer-level correctness of review selection against
  later D/A presence, grouped by week. It rejects losses and uses a one-sided
  group sign test corrected for three rounds. A loss can be a false positive
  or a missed amendment. Equal queue sizes make zero individual losses a
  stringent condition. We did not relax it. The three-round gate additionally
  requires positive, strictly rising extra hits per 1,000 training rows.

| Year | Test CIKs | Review slots | Parent hits | Same-budget hits | Proposal hits | Extra / 1k | Adjusted p vs parent |
|---|---:|---:|---:|---:|---:|---:|---:|
| 2023 | 9,247 | 908 | 45 | 50 | 48 | 0.1283 | 1.00 |
| 2024 | 9,275 | 909 | 62 | 63 | 64 | 0.0823 | 0.75 |
| 2025 | 9,997 | 984 | 62 | 61 | 65 | 0.1197 | 1.00 |

Across 2,801 slots the proposals found 177 cases versus 169 for the full
parent and 174 at the same budget. The first proposal lost two hits against
the same-budget parent. The last two had negative inner gains. All three had
individual regressions. Future studies need newly locked issuers and windows.

## Independent scoring process

NOX runs `tools/operations/disclosure_accept.py` as a one-campaign service over
stdin/stdout. The CTOLoopRust client runs the Rust worker separately with an
empty environment. The worker sees only labeled training features and unlabeled
queries. It never receives accession numbers, CIKs, test outcomes or file paths.
The service independently recomputes rule scores, validation losses, budget
and the winning rule from the declared training request. Each response is
bound to the prior receipt, query order and protocol. The service flushes a
commitment before computing test scores and opens the journal exclusively.
The controller verifies the chain. Each subsequent replay uses a new journal.

Both processes share a host and filesystem. Access isolation, independently
owned keys, append-only external storage and production attestations remain
unverified. This service never signs a production challenge. The client can
start another local session. Replays cannot count as new generations.

To review a *new* study, inspect `python3 -I -B ../NOX/tools/operations/disclosure_accept.py --freeze`
and retain its digest under independent control before scoring. Use
`python3 -I -B tools/disclosure_trial.py --lock DIGEST --journal NEW_LOG --output NEW_REPORT`.
Keep the previous release and reports intact. The existing NOX live checks
in `docs/CUSTOMER_ROLLOUT_ACCEPTANCE.md` apply separately. No public issuer,
simulation or historical replay can count as a customer decision.

## Adaptive review trial and feasibility audit

**Decision: hold all three edits.** Keep the original rule and preserve the
2026 window. The [aggregate report](../tests/fixtures/formd-adaptive-v2.json)
pins the v2 plan and implementation. The original source and attribution above
also apply here. Reproduce with the same verified archive and sibling trees.

```sh
bash scripts/check-adaptive.sh
bash scripts/check-disclosure-capacity.sh
python3 -IB tools/disclosure_feasibility.py --preflight
```

The two shell checks should exit 0. The last command reads the pinned
[capacity report](../tests/fixtures/formd-capacity-v2.json) and source
versions without opening the archive. Exit 2 means the fixed-capacity design
failed a necessary condition on previously consumed cases. Use this
diagnostic before committing any new data to that design. It has no release
authority and cannot predict a future cohort's outcomes.

### What changed

The two development passes used the already exposed 2023–25 windows. The
first found 206 amendments versus 169 for the full parent. The second aligned
training and query labels to the same 90-day interval after **each week**
and found 216 versus 167. Training still uses twelve weeks per semester.
Both the training labels and the comparator changed. These numbers are
exploratory. The first protocol is superseded and has no retained replay pin.

Before scoring 2016–18, we froze the second protocol under SHA-256
`5df3c1383890688e4f946a7496bda571e0d6c00d0f24357f57988a72e3f082d3`.
These windows are earlier than development, so the result tests cross-period
transfer and cannot demonstrate forward performance. No test issuer is used
in the training arm. The archive and reviewer share a host with the learner.
The windows are now consumed.

The Rust learner starts with rule 7 and fits a sequence of up to six residual
corrections per round. Each edit selects a feature and regularization schedule
using three earlier expanding folds. A held first edit is excluded from future
extensions of that parent. Only replication can transfer the whole program.
NOX replays the selected steps, predictions, label budgets and validation
losses and runs the unchanged scoring function. The proof covers the declared
path, not global optimality. The compute cost of searching 24 edits per step
is additional. The matched comparison controls label count, not CPU time.

| Year | Issuers | Slots | Full parent | Matched | Candidate | Extra hits / 1,000 training labels | Weeks worse than parent |
|---|---:|---:|---:|---:|---:|---:|---:|
| 2016 | 6,050 | 585 | 41 | 41 | 60 | 1.5143 | 8 |
| 2017 | 6,238 | 605 | 37 | 36 | 54 | 1.2735 | 4 |
| 2018 | 7,201 | 702 | 55 | 54 | 73 | 1.2758 | 10 |

All three candidates improved Brier score and total hits against all controls.
All three lost individual cases. The gains do not rise consecutively, and
these are three proposals from one parent. No candidate was promoted.

### Why more tuning cannot pass these historical windows

A correct baseline decision forces agreement under the zero-loss rule.
Any positive chosen by any baseline must be chosen. Any negative rejected
by any baseline must be rejected. The largest safe queue therefore contains
all positives plus negatives selected by **every** control. If the required
size falls outside this interval, its distance to the interval is the minimum
number of distinct cases that must regress against at least one control,
even with perfect knowledge of outcomes. Small exhaustive tests verify the
bound. This diagnostic is calculated only after scoring and produces no
suggested assignments.

The fixed quota made 117 of 117 original weeks and 94 of 117 v2 weeks
infeasible. The minimum across v2 is 512 distinct regressions. Keep the
strict gate. For a future study, first test feasibility on settled development
data and use a separate task with compatible business constraints. Never
relabel these windows as fresh or change a recorded verdict.

## Comparing the search algorithms on development data

Run `bash scripts/check-optimizer.sh` in CTOLoopRust. The script verifies the
[reserved issuer summary](../tests/fixtures/formd-reserve-v1.json), runs the
gate and Rust tests, and compares all non-timing fields of the
[paired replay](../tests/fixtures/optimizer-dev-v1.json). It requires the
original verified archive and the NOX, LLM-KEE, LLM-Runner, PERFIT-Bench
and PERFITRSI checkouts. It makes no network call.

We used the controlled comparison in [AIDE², §3.6](https://arxiv.org/html/2609.26457v1#S3.SS6)
to separate the search procedure from the solution it finds. The distinction
between search feedback and selection data in [AIRA₂](https://arxiv.org/html/2603.26499v2)
also motivates reserving separate panels. These are research design choices.
The papers do not validate the present system.

Every arm starts from the same industry prior and gets the same rows, feature
order and six-step search limit. The seeds 7, 17 and 27 each select an
approximately 95% subsample of training rows, independent of their labels.
All three use the same previously exposed test cases per year. These are
sensitivity checks, not nine independent test sets.

* The reference is the frozen v2 Rust implementation.
* The indexed implementation shares category counts between two regularization
  schedules. All nine complete reply digests match the reference.
* The adaptive implementation penalizes edits that hurt an earlier temporal
  fold. It increases the penalty after disagreement and decreases it after
  agreement. It changed seven of nine programs. Across the repeated exposures,
  hits fell from 630 to 627. No arm qualified for replication or inheritance.

Two local runs totaled 10.088 seconds of reference worker CPU versus 1.194
seconds indexed. Adding measured runner and reviewer CPU gives 19.691 versus
10.855 seconds. This includes process input, fitting, search and independent
scoring within each arm. It excludes shared archive preparation, compilation
and frame preparation. Durations are machine-specific. No matched production
training budget or three-generation efficiency result follows from them.

### Reserved metadata

Weio SEC Form D source and license as above. After deduplicating the first
original filing per numeric CIK across the archive, we retained the v1 low
hash half from weeks 0–12 and 26–38 of 2020, 2021 and 2022. The 91-day gap
allows 90 days for outcomes to settle. The six sets have 21,638 distinct
issuers and 78 weeks. No D/A outcome was scored in this inventory. The source
is historical, prior development used later calendar years, and related
corporate entities may have different CIKs. An independent reviewer must
establish provenance, family separation and access history before using them.
Do not use the infeasible quota design or treat these digests as evidence of
external custody, model improvement or deployment.

### Three feedback rounds on previously opened development data

Run `bash scripts/check-branch.sh` from CTOLoopRust with the pinned local
archive and offline Rust dependencies. It writes a fresh attempt journal and
report under `target/branch-review.*`. It checks the aggregate fixture with
LLM-CLAW, validates time and identity splits with LLM-KG and checks the local
feedback lineage with LLM-MemShare. These checks establish local consistency.
The runner and reviewer share a machine. There is no independent custody,
external authorization or production measurement.

Both Rust policies start each year from the same fixed parent and use the
same three training subsamples and residual edits. After each held branch
proposal, both policies exclude its first edit in that seed's later rounds.
The greedy arm uses one first choice. The branch arm expands two to four
distinct feature choices and divides the second-step budget among them.
Both are capped at 144 expansions and six accepted edits per run. Feedback
changes search breadth and the veto list. No candidate weights are inherited.
The reviewer reconstructs the traversal from reported losses and recomputes
the chosen path, predictions and verdict. Unselected losses remain worker
reports. An eligible candidate stops the experiment for separate replication.

| Year | Width | Greedy hits | Branch hits | Greedy Brier | Branch Brier |
|---|---:|---:|---:|---:|---:|
| 2023 | 2 | 188 | 191 | 0.04139175 | 0.04138141 |
| 2024 | 3 | 224 | 222 | 0.03870762 | 0.03873258 |
| 2025 | 4 | 220 | 225 | 0.03819931 | 0.03820013 |

Hits are summed over three repeated evaluations per issuer. There are 28,519
unique evaluation CIKs. Brier scores are unweighted means over seeds. Across
nine runs per policy, the branch policy used 1,263 expansions versus 1,287,
increased hits by six and worsened mean Brier from 0.03943289 to 0.03943804.
All 18 decisions were holds. Replays from different working directories
matched the frozen report after excluding timings. In the scripted replay,
worker CPU was 685,290 µs for branch and 680,426 µs for greedy. Reviewer CPU
including process handling was 4,716,126 µs and 4,793,400 µs respectively.
Shared data loading, frame preparation and compilation are excluded.
The per-policy CPU limit is checked after each attempt, including errors.
The 30-second timeout applies to each worker. Timing varies between replays.

Keep the fixed parent. The next development comparison should isolate the
effect of vetoes with a fixed-width control, and test temporal calibration
before spending any unseen cases. The six reserved windows remain unscored.
The existing fixed-quota feasibility problem remains open. A new objective
would require separate preregistration and cannot retroactively pass these runs.

### Width and feedback controls on the same three development years

Run `bash scripts/check-factor.sh` from CTOLoopRust. The offline script
builds the Rust worker, runs the regression tests and replays all 54 cells
in rotating order and in reverse order. The previous two-policy replay is
available through `bash scripts/check-branch.sh`. The scripts write separate
reports and attempt journals under `target`. The ledger checker binds each
start and completion to the corresponding trial, checks CPU accumulation and
verifies the canonical report after removing timings. The recorded aggregate
is in `tests/fixtures/factor-dev-v1.json`.

The schedule fixes the width at 2, 3 and 4 in calendar order. Enabling the
veto removes first edits from earlier held branch proposals for the same
seed. Both controls are assigned independently. The frozen history and all
nine old chain digests are checked before use. No other seed's history is
passed to the worker. The candidate starts from the same fixed parent in
every cell. This measures two changes to the search procedure on known data.
It does not establish a learned width policy or recursive inheritance.

| Width | Prior veto | 2023 | 2024 | 2025 | Hits | Mean Brier |
|---|---|---:|---:|---:|---:|---:|
| 1 | off | 188 | 224 | 218 | 630 | 0.03943361 |
| 1 | on | 188 | 224 | 220 | 632 | 0.03943289 |
| 2 | off | 191 | 222 | 218 | 631 | 0.03943298 |
| 2 | on | 191 | 223 | 221 | 635 | 0.03943136 |
| 2, 3, 4 | off | 191 | 222 | 222 | 635 | 0.03943894 |
| 2, 3, 4 | on | 191 | 222 | 225 | 638 | 0.03943804 |

Hits sum repeated exposures to the same 28,519 CIKs at three training
subsamples. Mean Brier weights the nine year and seed pairs equally. The
veto did not change scheduled hits in 2024. Compared with width 1 with the
same veto, the schedule improved 8 weeks and worsened 7 weeks that year,
losing two hits overall. The width-2 veto arm recovered one of them. No
policy dominated on all years. In the two scripted replays, worker CPU
totaled 1.255 s for width 1 with veto and 1.366 s for the schedule with veto.
These are local timings and exclude data preparation and reviewer work.

The diagnostic score mixes 75% of each raw prediction with 25% of the
smoothed training rate from the last two settled semesters. All weekly
rankings stayed identical. For the scheduled veto arm Brier improved in 2023
and deteriorated in 2024 and 2025. The diagnostic did not affect selection or
the gate. The original reviewer returned hold for all 54 cells. Reversing
execution order reproduced the full deterministic report.

Keep the parent fixed. Before testing any new policy on fresh data, require
an independent reviewer to bind accession-level sources and corporate
families, verify the disclosure dates and check that the preregistered
objective can be met at the intended review capacity. The CIK-derived
source identifier here only establishes issuer separation. No reserved
outcomes, independent service or live traffic were used for scoring.
