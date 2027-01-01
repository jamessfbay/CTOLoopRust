# Ten delayed-feedback development rounds

From CTOLoopRust run `bash scripts/check-booking.sh` with the sibling checkouts,
offline Rust dependencies and the existing PERFIT-Bench hotel archive.
The default interpreter is PERFIT-Bench's local virtual environment. To
override, set BOOKING_PYTHON to an absolute Python 3.13 executable with NumPy.
The recorded replay used Python 3.13.2 and NumPy 2.6.0.

## Data and time boundaries

The [TidyTuesday hotel extract](https://github.com/rfordatascience/tidytuesday/tree/main/data/2020/2020-02-11)
derives from [Antonio, de Almeida and Nunes](https://doi.org/10.1016/j.dib.2018.11.126).
The source SHA-256 is fixed by PERFIT-Bench/booking_months.py. Infer the
booking date from arrival minus lead time. Restrict lead to 0–60 days and
stays to 1–21 nights. Check status dates against the booking and departure
dates. A four-calendar-month lag keeps even the last booking of a training
month beyond the 81-day horizon. Reject the whole run on an immature batch.

History starts July 2015. January to August 2016 initialize the learner.
Ten evaluation months follow in calendar order. Each month, fit on every
eligible complete month and replay only mature feedback from earlier runs.
LLM-KG checks the source-group split. LLM-MemShare checks local ancestry.
The worker receives grouped training counts, unlabeled calendar features
and delayed rewards. The review process retains outcomes. A frozen input
and prediction digest precede each score in the journal.

The algorithm fits six hierarchical rate estimators. The incumbent matches
BI's five-field hierarchy. The other estimators change ordering, smoothing
or time resolution. Each mature month's reward is pooled daily precision
minus Brier loss. Recent and long-memory rules apply decay 0.4 and 0.95
with learning rate 12. A second exponential update with decay 0.85 and
rate 30 weights the fixed, recent and long-memory rules. NOX recomputes
both sets of weights and predictions from the original rows. All policies
use the same training history. The Rust worker evaluates them jointly.

| Month | Train | Evaluated | Daily slots | Incumbent hits | Adaptive hits | Change |
|---|---:|---:|---:|---:|---:|---:|
| 2016-09 | 23,810 | 2,588 | 246 | 66.99 | 56.78 | −10.21 |
| 2016-10 | 25,354 | 2,371 | 225 | 84.06 | 86.17 | +2.11 |
| 2016-11 | 27,056 | 2,249 | 211 | 78.87 | 72.84 | −6.04 |
| 2016-12 | 29,137 | 2,162 | 205 | 99.15 | 105.53 | +6.38 |
| 2017-01 | 31,725 | 3,317 | 318 | 110.54 | 129.78 | +19.24 |
| 2017-02 | 34,096 | 2,883 | 275 | 107.67 | 125.67 | +18.00 |
| 2017-03 | 36,345 | 1,995 | 186 | 71.86 | 71.32 | −0.54 |
| 2017-04 | 38,507 | 1,866 | 172 | 66.82 | 63.00 | −3.82 |
| 2017-05 | 41,824 | 2,219 | 208 | 67.27 | 75.03 | +7.76 |
| 2017-06 | 44,707 | 1,446 | 130 | 51.00 | 53.00 | +2.00 |

Daily results allocate ties uniformly. Changes use unrounded values. The
existing BI and NOX screening rules use monthly top-decile rankings with
2,000 paired resamples of booking days. PERFITRSI separately summarizes
daily-queue precision differences with 2,000 two-month moving-block draws.
Both intervals are descriptive and conditional on these fitted policies.
See BI/docs/BOOKING_REVIEW.md for the business decision and sensitivity checks.

## Reproducibility and limitations

The script leaves an exclusive directory under target/booking.* containing
the main journal, report and post-hoc controls. The checker verifies ordered
timestamps by cohort, input/output digests, reported costs and external
reference digests for the local fixture and control summary. LLM-CLAW checks
content integrity. The recorded scripted replay took 0.186 worker CPU seconds,
6.700 reviewer CPU seconds and 7.743 seconds elapsed across the ten scored
months, excluding warmup, archive loading, build and sensitivity checks.
These are joint local costs. They do not establish per-policy efficiency.

The extract lacks immutable booking identities and amendment histories.
Several periods have appeared in prior experiments. The local review code
shares the machine with the learner. No independent custody, new test
windows, production traffic, causal business outcome or L5 proof is claimed.
All ten BI and NOX decisions were holds. Keep the existing routing policy.
