# Comparing an improver with its direct parent on identical feedback

**Keep the existing policy. Independent acceptance is 0/3.** This trial implemented bounded rule self-editing. On Form D development history, using newly learned rules to select each successor yielded exactly the same models as always using the initial rule. Promotion remains unsupported.

## Architecture

1. LLM-KEE `src/bin/kee-reflex.rs` runs offline in Rust. Prediction requests contain training features and labels, unlabeled query features and action ID only. Rewrite requests accept gain matrices for the six preceding settled periods, inner and outer programs and rewrite method. Both reject extra fields.
2. CTOLoopRust `tools/recursive_trial.py` schedules feedback by business time. Record candidates, rejections, programs, actions and input and prediction digests per decision. Score annual development only after freezing all three years of predictions. Scores never drive state transitions. Retain hypothetical branches after failure to diagnose behavior. Never splice them into an approved lineage.
3. NOX `tools/operations/recursive_review.py` recomputes binned counts and smoothed probabilities in NumPy, reconstructs paths using rank counts and calculates weekly top 10% expected hits and Brier squared error. Abort on discrepancies. Same-host checks lack independent custody and signature authority and cannot write production acceptance.
4. Use only DEV from sibling PERFIT-Bench formd_history.py and formd_panel.py. Keep the 2016–2018 holdout unscored. See the [disclosure study](DISCLOSURE_TRIAL.md) for provenance, attribution, revisions and disclosure limits. Predict whether the same issuer files D/A within 90 days after the observation week to estimate subsequent filing workload.

## How rules edit themselves

Fit on up to eight prior half-years. Start with smoothed industry probability. For each of 11 other fields estimate frequencies alone and crossed with industry, shrinking toward industry probability with 32 prior observations. Blend at 25%, 50% and 75% for 67 actions including baseline. Unseen categories fall back to the prior. Round scores to the nearest hundred-thousandth.

Development feedback covers the first 12 weeks of each half-year from early 2020 through late 2024. Admit feedback in the next period after 90-day labels mature. Round weekly 10% quotas down and allocate boundary ties proportionally. Record hit gain per slot and squared loss reduction per case versus industry each period. Separate annual query and training issuers under the original protocol.

- Six nonnegative integer weights summarize total, worst and latest values of each gain over two periods. Score each dimension by options beaten minus options ahead. Highest weighted score wins with lower ID breaking ties.
- Compare each parent against six rewrites. First increase one weight. If none pass, next round increase both hit and loss weights across different horizons. Over six consecutive periods use the first two to predict the third and roll forward for four evaluations. Require strict joint gains in four-period totals to replace the parent. Otherwise retain it.
- The current outer rule scores rewrites. The chosen program selects the annual model and passes to the next round. The fixed outer control freezes only the rewrite selector. Other controls reset each round, restrict rewrites to one term, freeze the initial rule, use a fixed quarter blend or use industry alone. Each of six starts emphasizes just one term.
- Global selection ranks all records together. An extra grouped experiment separates Pooled Investment Fund filings from other industries. Change one group at a time in historical comparisons while keeping the other at industry baseline. At prediction, select separate models and merge scores into one weekly queue without changing quotas. Grouping doubles editing work, so equal total cost remains unverified.

## Results and attribution

Three years contain 9,247, 9,275 and 9,997 issuers, totaling 28,519. Six starts reuse 117 development weeks, correlating the 18 comparisons. Joint improvement means strictly higher annual expected hits and lower Brier. Joint regression means fewer hits and higher Brier.

| Method vs control | Both improved | Both unchanged | Both regressed | Other |
|---|---:|---:|---:|---:|
| Global vs direct parent | 2 | 12 | 4 | 0 |
| Grouped vs direct parent | 1 | 14 | 2 | 1 |
| Global vs fixed outer | 0 | 18 | 0 | 0 |
| Grouped vs fixed outer | 0 | 18 | 0 | 0 |
| Global vs reset | 3 | 13 | 2 | 0 |
| Grouped vs reset | 1 | 11 | 4 | 2 |

Global gains in 2023 came from the latest-hit start with 11.67 more hits and 0.000215 lower Brier. In 2024 the worst-period hit start added 12.48 hits and lowered Brier by 0.000115. All 2025 starts tied their parents. Grouping yielded only one improvement in 2023. No start improved both metrics for three successive years.

### How often could the outer rule choose?

Count distinct action IDs after both development gates. Different programs may produce the same model.

| Feedback scope | Zero actions | One | At least two | At least two with changed outer rule | Final selection differed from fixed outer |
|---|---:|---:|---:|---:|---:|
| Global | 6 | 8 | 4 | 0 | 0 |
| Pooled investment funds | 11 | 1 | 6 | 1 | 0 |
| Other industries | 15 | 3 | 0 | 0 | 0 |

Only 1 of 54 decisions had both a changed outer rule and distinct actions. A synthetic test with identical candidates and history led the two rules to choose 43 and 35, verifying the branch without establishing business gains.

Starting with cumulative Brier alone, no single-term edit passed in any year. An additional screen examined all 4,095 nonzero combinations of six weights from 0 to 3. Against that start, 0, 584 and 603 combinations passed both historical criteria by year, but only 0, 36 and 8 changed the next action. This retrospective capacity check cannot guide selection or promotion. Next deduplicate proposals by behavior and introduce updates capable of changing weekly queue cutoffs, preserving budgets and thresholds.

## Reproduction and limits

Run from the CTOLoopRust root using the shared Rust toolchain, cached dependencies and PERFIT-Bench's local data and NumPy environment. To verify separately, supply the first command's printed directory to the second.

```bash
bash scripts/check-recursive.sh
../PERFIT-Bench/.venv/bin/python -IB tests/check_recursive_trial.py target/recursive.65gdudvu
```

A fresh target directory contains report.json, events.jsonl and timing.json. Normalized report digest `195e7ffd9009470e2c6e2a1b9a33a8d2661dbad896f91cc2abbdbf3c39cf5f8f`. Check all 216 rewrite and 13 prediction requests individually. Host call times omit preparation, recomputation and full scoring. Controls share precomputed predictions, so timing cannot represent actual spend per arm.

NOX production acceptance stayed unchanged. Four independent valid observations, actual cost receipts, sustained real model and database operation, shadow, canary, promotion and rollback verification remain outstanding.
