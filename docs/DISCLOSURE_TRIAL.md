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
