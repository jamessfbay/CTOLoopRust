# Rewriting learning rules at failing stages

**Historical development replay raised expected hits and lowered prediction error in three consecutive rounds. Independent acceptance remains 0/3.** Gains per unit of computation fell each round. Smaller training sets produced unstable results. Keep the production policy unchanged.

Reuse the [previous round's](PREFERENCE_TRIAL.md) 28,519 development examples from 2023–2025. Select the top 10% weekly with fractional ties. Predict whether the same issuer files D/A within 90 days after observation week. Hits reflect filing workload. See the [disclosure study](DISCLOSURE_TRIAL.md) for provenance, permissions and date limitations. The 2016–2018 and 2020–2022 holdouts remained closed. This separate Rust learner branch added no Qwen training or online calls.

## Changes

LLM-KEE's `src/bin/kee-residual.rs` starts from an industry prior and fits residuals in six steps. Each compares 11 fields grouped alone, within industry or by the previous winning field. Remove the current row's residual when evaluating corrections, then estimate the selected update using the whole training group. Parameters control grouping, smoothing and step size. Earlier steps and industry priors still fit the training fold. Final evaluation uses separate issuers.

In each round diagnose step errors on the first two of four settled half-years. Rewrite the worst step first and also target the following step if both periods worsened. Generate six rewrites. Practice on the last two half-years. Require strict cumulative gains over the parent on both metrics. Rank by hits then error reduction and retain the parent if none qualify. Withhold annual results until all three programs and predictions are frozen.

The inherited program governs subsequent fitting and correction. The outer six-rewrite generator stays fixed. Round one grouped step six by the previous field. Round two did the same at step four. Round three reduced the first step from 1/2 to 1/4. Seven programs produced six distinct vectors in round three because both conditional groupings default to industry before any field is selected.

## Same-year pairs

Score 39 weeks annually with a global queue. Parent and child share priors, training data and queries. Each program scans 11 fields at each of six steps. Reset repeats search from the original program with the same two diagnostic periods, two practice periods, six proposals and history. The searches start identically in year one.

| Development year | Parent → child hits | Hit change | Brier reduction ×10⁶ | Weeks improved / regressed | Inheritance minus reset hits |
|---|---:|---:|---:|---:|---:|
| 2023 | 59.50 → 62.17 | +2.67 | +29.010 | 9 / 8 | 0 |
| 2024 | 80.50 → 84.00 | +3.50 | +3.066 | 11 / 11 | +1.57 |
| 2025 | 90.83 → 92.33 | +1.50 | +106.482 | 11 / 12 | +15.33 |

One-sided weekly sign-test tail probabilities excluding ties against each direct parent were approximately 0.500, 0.584 and 0.661. Weeks may correlate and development data recurs. No significant sustained advantage emerged. Reduce final fitting to 25%, 50% and 75% with four issuer-hash rotations per period and fixed chosen programs. Only 11 of 36 overlapping comparisons improved hits and Brier together, split 5, 2 and 4 by round. Selection still used full practice history.

## Efficiency and verification limits

Rust reuses field groupings and common prefixes within a request, clearing them at the next batch. Two three-round runs took 3.434 and 3.145 seconds before optimization and 1.469 and 1.493 afterward. Times cover main subprocess calls and communication, excluding loading, independent recomputation, reset and stress tests. Host timing varies. Full decision traces, prediction digests, reset controls, stress tests and scores matched before and after.

| Year | Nominal field-row combinations | After sharing | Extra hits per million shared-work combinations |
|---|---:|---:|---:|
| 2023 | 31,613,406 | 9,596,796 | 0.278 |
| 2024 | 38,865,816 | 22,581,218 | 0.155 |
| 2025 | 40,848,192 | 39,979,599 | 0.038 |

Sum candidate fields × training rows during fitting, including failed proposals and local controls. Rewriting step one in round three minimized reusable work. Counts omit group construction, queries and acceptance, with no payment receipts. NOX formal efficiency divides attested gains by candidate count plus actual cost. It requires a valid baseline and three consecutive increases in total and per-case efficiency. This study lacks independently held unseen data, attestations, billing, continuous production model, database and acceptance-service evidence, and live release or rollback results.

## Local reproduction

Use sibling LLM-KEE, NOX and PERFIT-Bench, cached Form D data, Rust and NumPy. Run from CTOLoopRust.

```bash
bash scripts/check-residual.sh
```

`tools/residual_trial.py` writes frozen records. A separate local NumPy process in `NOX/tools/operations/residual_review.py` reconstructs every step and candidate and checks logs before scoring. Data handling and scoring remain shared. Reset and stress diagnostics consume only frozen plans. Tests cover retaining parents without gains, reversing annual labels without changing selection, consistent caches and rejecting forged acceptance.

The optimized report `target/residual.lz5d4vzi/frozen.json` has SHA-256 `53e6a2b88ef293d5a80deeabf053a000760bc32e04d030c1548810d3123da474` including local binary versions. Repeating the main experiment yielded an identical file byte for byte. Compare reproduction directories with `tests/check_residual.py` excluding timings.
