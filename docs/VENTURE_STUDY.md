# Venture snapshot study

All 12 comparisons held the existing policy. Seven of the eleven measurable
candidates had a better Brier score than the full-history prior. Every window
had fewer than ten time groups with known labels. The last YC window had only
three known outcomes. No candidate advanced to a replication trial.

The [frozen report](../tests/fixtures/venture-rust.json) binds the source
versions, twelve sets of metrics and prediction digests, decisions and lineage.
The 70,270 raw rows came from four public Kaggle snapshots. After eligibility
filters, 40,078 queries entered the twelve test windows, of which 6,890 had a
known binary status. These totals count source records across distinct tasks.
They cannot be interpreted as unique companies or a pooled prediction metric.

## Replay from CTOLoopRust

Use the ten sibling checkouts, Python 3.11+, curl, the LLM-KEE Rust toolchain
and its cached locked dependencies. Cargo runs offline. The default command
retrieves missing public ZIPs. It requires no service token.

```sh
bash scripts/check-venture.sh
bash scripts/check-venture.sh --offline
bash scripts/check-venture.sh --refresh
```

Refresh checks the current publisher metadata against the allowlist in
`PERFIT-Bench/venture-sources.json`. A changed source needs separate review.
See `PERFIT-Bench/VENTURE.md` for attribution, field mapping and limitations.
No schedule, production traffic, database writes, publication or deployment
are involved. Hashes establish reproducibility, not publisher identity.

To inspect the plan for a new study run
`python3 -I -B tools/venture_study.py --freeze`. Review source, cohort cuts,
metric definitions and code changes **before** examining new outcomes. Save the
reviewed digest independently. Run with `--offline --lock <digest> --output
<new-file>` to create a separate report. Never replace the comparison file
during a check. Microtimings and RSS go to stderr outside the deterministic report.

## Results

Windows start at the listed cohort and end before the next cut. The final window
extends through the source snapshot. The candidate columns use only labeled
queries. Coverage includes unknown outcomes in the denominator. PR-AUC is
stepwise average precision with tied thresholds grouped. Precision at ten
breaks ties by hashed entity key. Smaller Brier scores are better.

| Source | Start | Scored / queries | Coverage | Prior Brier | Candidate Brier | PR-AUC | P@10 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Crunchbase | 2007 | 1955 / 8480 | 23.05% | .3096 | .2889 | .6191 | .90 |
| Crunchbase | 2010 | 2096 / 16302 | 12.86% | .3093 | .2739 | .5928 | .60 |
| Crunchbase | 2013 | 990 / 12807 | 7.73% | .3467 | .2098 | .2965 | .00 |
| Startup | 2005 | 313 / 313 | 100% | .2231 | .2239 | .6878 | .60 |
| Startup | 2008 | 168 / 168 | 100% | .2222 | .2156 | .7812 | .70 |
| Startup | 2010 | 116 / 116 | 100% | .2880 | .3042 | .5154 | .60 |
| YC | 2011 | 22 / 108 | 20.37% | .2863 | .2775 | .8208 | .80 |
| YC | 2012 | 17 / 149 | 11.41% | .2495 | .2263 | .6980 | .50 |
| YC | 2013 | 3 / 226 | 1.33% | — | — | — | — |
| Product Hunt | 2024-01 | 376 / 452 | 83.19% | .1881 | .1991 | .7297 | .70 |
| Product Hunt | 2024-07 | 446 / 514 | 86.77% | .1883 | .1890 | .7401 | .60 |
| Product Hunt | 2025-01 | 388 / 443 | 87.58% | .1656 | .1654 | .7885 | .90 |

Crunchbase lacks founding dates on 15,221 rows. Startup has 923 rows and
922 distinct IDs. YC uses company names, which can collide. Product Hunt
excludes 334 unknown, redirected and parked outcomes from binary scoring.
Operating companies stay unresolved. Each source is assessed separately.
Some companies may occur in multiple sources. Selection and censoring can
strongly bias recorded status. The 2013 Crunchbase cohort illustrates the
risk of using Brier alone, with zero exits among the top ten scored cases.

## Evaluation boundary

* PERFIT-Bench checks archive and CSV pins before parsing. LLM-KG checks
  entity separation and cohort order. LLM-Runner runs independent sources
  concurrently, preserving the order of the source registry.
* The controller sends LLM-KEE only earlier labeled rows and two-feature query
  vectors. The Rust worker compares nine smoothed category rules on the last
  three earlier cohorts, updating counts incrementally. It uses the latest
  floor(20n/21) training records for selection and the candidate. The other
  arms use a full-history prior, full-history parent and equal-budget parent.
  This controls labeled rows, not total compute.
* BI evaluates probabilities after the controller binds the predictions to
  their ordered keys. PERFITRSI tests paired hits at 0.5 by cohort. NOX
  requires all three comparisons to pass, positive inner gain, strictly
  improved Brier and no decrease in average precision or P@10. A failed
  recipe cannot be retried within a source. Only a replication decision
  changes the next offline parent. LLM-CLAW verifies receipts during replay.
  LLM-MemShare checks the source lineage with no review grants. Raw records
  and strategies are never exported to a shared store.
* Cohort cuts were chosen after inspecting group sizes. Final statuses lack
  sufficient historical disclosure times. This is retrospective classification.
  It cannot validate a seven-day forecast or historical feature availability.
  BI's separate v2 synthetic acceptance tests cover point-in-time ingestion.
* The windows have one to six scored time groups each. PERFITRSI requires
  at least ten with five cases each and at least 100 scored cases overall.
  Future trials need more independently supported cohorts, without splitting
  groups to meet the threshold. They also need dated historical snapshots,
  an independent evaluator and three consecutive gains in learning efficiency
  on unseen data. This fixed rule search does not establish recursive learning.
  Production shadowing, canary, promotion, rollback and sustained operation
  with real models and databases remain unverified.

## Local resource measurements

Single runs on Darwin arm64, CPython 3.14.3, release Rust binary and cached
ZIPs. Each row ran `study` in a fresh process and matched its frozen result.
Timing covers CSV verification through evaluation. RSS is the process peak,
including loaded modules. The child value is the largest single child peak.

| Source | Seconds | Controller MiB | Child MiB |
|---|---:|---:|---:|
| Crunchbase | .731 | 85.55 | 6.59 |
| Startup | .044 | 29.48 | 2.23 |
| YC | .026 | 29.20 | 2.12 |
| Product Hunt | .277 | 30.44 | 2.42 |

One two-worker run took 1.02 seconds with 85.8 MiB controller peak, compared
with 157.5 MiB before streaming CSV decoding and reusing categorical strings.
The incremental Rust fit changed floating-point addition order. Inner gains
changed by less than 1e-14 and all predictions, metrics and decisions matched.
Replay with one, two and four workers reproduced the final frozen report.
These samples do not establish a throughput guarantee.
