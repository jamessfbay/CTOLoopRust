# Transfer risk and learning windows

This round retains the original predictions. The long-window feature-pair model increased hits and lowered Brier loss on the 2024 Form D development data. Other tasks did not reproduce this improvement. Independent acceptance remains at 0/3.

## Scope of comparison

The two final solutions from the [three-step feature experiment](FEATURE_TRIAL.md) remain fixed at [1,6,7] and [6,7,13]. The experiment first reproduced the baseline and both solutions for the five original transfer groups, then added ten months of hotel cancellations. The development evaluations cover 66,004 records. Seven starting points reuse the same samples, and the analysis does not assume statistical independence across groups. Form D is scored weekly for the first 39 weeks, hotels by booking date, and email and Orange each as a single group. Each group uses the top 10% with expected hits for ties at the cutoff. Lower Brier loss is better.

The hotel task uses nine booking features and chronological monthly splits. For evaluation month t, the base model fits records through t−7, tunes on t−6, fits residuals on t−5 and selects corrections on t−4. Checks verify that all training outcomes settled before t and that the partitions do not overlap. The fitting windows and inputs differ from earlier hotel experiments, so comparisons use only this round's matched baseline. Email conversion and churn retain the original research partitions and data usage restrictions. No outreach impact or revenue is inferred.

## Round one — reducing harmful transfer

The Rust program kee-shift compares three selection rules in parallel on the same three candidates. `loss` maximizes the reduction in squared error on the calibration set. `joint` also requires an increase in expected hits on that set. `stable` further requires the sum of per-sample squared error reductions to exceed twice the square root of the sum of their squares. This heuristic limits the influence of a few samples and does not correct for temporal correlation or multiple comparisons. All rules may decline a correction. A separate additive model ranks fields by initial fit gain, updates residuals in order and tries three shrinkage strengths.

For 2024 Form D, both earlier solutions returned from approximately 75.90 hits to the original 81.04. For 2023, both still passed `stable` at 3/7 starts and ended at approximately 61.93 and 62.03 hits, below the original 62.27 and with higher Brier loss. For hotels, [6,7,13] rose from 856.72 under `loss` to 865.41 under `stable`, against an original 867.85. Stability screening reduced the damage. The additive model showed no consistent improvement.

## Round two — searching for feature pairs using remaining errors

Starting from the training mean, kee-boost scans all field pairs at each step and accumulates residual sums and sample counts in an 8 × 8 grid. It selects one pair by regularized residual sum of squares, scales its table corrections by 1/4, updates predictions and repeats the search. It runs 24 steps and compares penalties of 4, 32 and 256. The short window uses the original residual fitting block. The long window adds the earlier base fitting and tuning blocks. Only the base fitting block determines bin boundaries. Both windows exclude the current screening block and evaluation labels. Each window is fitted once. Seven starts share three candidates and compare them against their respective input predictions.

The table gives all business results for `joint`. Each cell shows expected hits and Brier loss. Hotel hits are summed over ten months and loss is weighted by record count.

| Development group | Original | Short window | Long window |
|---|---:|---:|---:|
| Email conversion | 17.00 / 0.008033 | Same as original | Same as original |
| Orange churn | 5.00 / 0.030753 | Same as original | 5.29 / 0.030769 |
| Form D 2023 | 62.27 / 0.041150 | 63.53 / 0.041702 | 63.00 / 0.041342 |
| Form D 2024 | 81.04 / 0.038705 | 76.48 / 0.038938 | 83.00 / 0.038652 |
| Form D 2025 | 81.56 / 0.037987 | Same as original | Same as original |
| Hotel cancellations | 867.85 / 0.177107 | 824.61 / 0.179650 | 861.82 / 0.177479 |

For hotels, long-window `joint` changed predictions only in September 2016 and April 2017. Hits increased by about 0.85 in the first month and fell by about 6.88 in the second. Brier loss rose in both. The report stores raw monthly metrics in `records`. Calibration rankings and loss alone cannot guarantee performance in the next period.

## Round three — eliminating repeated computation

Identical binned vectors start from the same value and enter the same cell at every step. Rust stores each vector's count and label sum and updates from the total residual to avoid rounding mean labels prematurely. NOX still recomputes each row and checks every selected field pair and prediction. The checker also compares candidate inputs, screening decisions and final metrics with the uncompressed results. Scan counts include only residual accumulation per field pair over training rows or merged vectors. They exclude binning, aggregation, lookups, baseline computation, auditing and process overhead.

| Window | Residual scans before merging | After merging | Reduction |
|---|---:|---:|---:|
| Short | 95,053,392 | 46,817,064 | 50.75% |
| Long | 1,059,120,072 | 489,307,320 | 53.80% |

Across both windows, all 30 fits and 2,160 field-pair selections passed row-by-row recomputation in NOX. Screening decisions, prediction inputs and evaluation metrics matched before and after compression in all 15 groups. Even after compression, the long window still required about 10.45 times as much work on this measure as the short window.

## Reproduction

Use the original local archives, prebuilt dependencies and verification code in the sibling NOX repository. Follow FEATURE_TRIAL.md to obtain the preceding output, then replace the example directories with the actual directories printed at each step.

```bash
bash scripts/check-shift.sh target/features.XXXXXXXX
bash scripts/check-boost.sh target/shift.XXXXXXXX
```

Both model comparisons use the same known development evaluations. Candidate counts and update steps match, but total compute budgets differ. These experimental stages do not establish recursive improvement across three learner generations. NOX runs on the same machine as the search process and cannot serve as external acceptance or production validation.

## Remaining gaps for L5 acceptance

Under the independent sample custody and paired measurement requirements in NOX/docs/META_LEARNING.md, all 66,004 development records are considered exposed and must stay out of future independent acceptance sets. The current 24 iterations select field pairs within a single model. The two training windows share development cases and lack externally signed cost records.

Independent acceptance requires one baseline record and three successive descendant records with the same frozen objective, evaluator and limits on candidates, experiments and compute. Each generation must be compared with its immediate parent on fresh cases using identical inputs, feedback and starts, including the costs of failed candidates. Both overall efficiency and per-case efficiency must increase consecutively. Real models, the production database, shadow traffic, canary rollout, promotion and rollback also require separate verification. This experiment leaves those criteria unchanged.
