# Learning policy search with equal candidate budgets

Retain the original model. Independent acceptance is 0/3. Two business orderings produced the same three-step path, with all strict gains coming from shopping development data. None of 15 transfer groups achieved three consecutive increases in expected hits alongside lower Brier loss.

## Design

The [earlier experiment](TRANSFER_SHIFT.md) trained feature-pair models at three regularization levels. Retain its long window, seven starting points and dual-metric historical calibration rule. Each of three candidates uses 24 steps varying the penalty for repeated field pairs, step size and regularization schedule. Each position has 27 rules for 19,683 combinations. Index rules lexicographically by three parameters ranging from 0 to 2.

Compute calibration and evaluation only on development sources. Fit 27 triplets per source, then reuse predictions and selection evidence by position. NOX recomputes unmerged training rows on the same host. Combinations are dependent. The bank's 22,240 fitting rows contain just one distinct raw input vector, rising to 6 in calibration and 30 in development evaluation. Preserve time boundaries.

Add one source each step while keeping prior sources. Aggregate seven starts separately per source. Neither metric may regress and at least one source must improve strictly on both. Each of three searches allows 79 combination evaluations per stage including parent reevaluation. Reset and single-branch inheritance check 78 changes each. Multi-branch retains up to three distinct parents, distributing remaining slots round-robin and terminating failed branches immediately. Budgets count uncached logical scans. Equal end-to-end costs remain unproven.

## Why this cannot count toward three-generation acceptance

Across six orders, reset improved at most once and single-branch inheritance twice. Both shopping-first orders produced this same multi-branch path.

| Combination | Expected shopping hits | Shopping Brier |
|---|---:|---:|
| 0,0,0 | 11.5714 | 0.176900 |
| 0,0,16 | 12.8571 | 0.176648 |
| 0,0,25 | 13.2857 | 0.176534 |
| 0,19,25 | 13.4286 | 0.176453 |

Banking and telecom gained nothing on this path. Single-branch reached the same endpoint in two steps. An extra step provides no efficiency evidence. Branching was designed after seeing earlier development results. It reused scored versions and locked new ones before replay. All data are developmental.

Compare the endpoints below. The initial model uses the previous long window. Hotel totals cover ten months.

| Transfer task | Initial → final hits | Initial → final Brier |
|---|---:|---:|
| Email conversion | 17.00 → 17.00 | 0.008033 → 0.008033 |
| Orange churn | 5.29 → 5.57 | 0.030769 → 0.030753 |
| Form D 2023 | 63.00 → 58.50 | 0.041342 → 0.041292 |
| Form D 2024 | 83.00 → 78.93 | 0.038652 → 0.038664 |
| Form D 2025 | 81.56 → 82.70 | 0.037987 → 0.037979 |
| Hotel cancellation | 861.82 → 864.13 | 0.177479 → 0.177957 |

## Local reproduction

Reuse prior files and dependencies and supply output directories from check-update.sh and check-boost.sh. The script creates two replay records under target. Pinned digests check local regressions only. External signatures, real model and production database evidence, releases and rollbacks remain separate requirements.

```bash
bash scripts/check-policy-trial.sh target/update.XXXXXXXX target/boost.XXXXXXXX
```
