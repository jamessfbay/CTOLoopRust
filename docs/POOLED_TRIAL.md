# Three model updates against their direct parents

All three updates lowered training loss on 28,519 reused SEC development cases. Only one of 12 annual comparisons changed the final program, raising hits and error together. **Dual-metric wins against the previous model were 0/12. Independent acceptance remains 0/3.** Retain the existing policy.

## Separating model and search effects

Reuse four [joint replay](UNIFIED_TRIAL.md) trajectories and candidate budgets with Qwen3-1.7B-Q8_0. Training subsets at 25%, 50%, 75% and 100% overlap and share annual evaluation samples. The four trajectories are dependent.

* Pretrain once using 2020 diagnostics and 2021 practice. Clear search history but keep updated weights. Each year select programs using two settled practice periods from the prior year. Practice in 2023 and 2024 also trains the next version. Reserve 2025 for evaluation. Lock proposals before second-period feedback. Remove annual labels and score after freezing all predictions.
* Compare three selectors with identical programs, candidates and search history each year. Heuristic ignores current model advice, base uses the immediate parent model and joint uses the update. All share joint history. The starting program measures total search gains. Only joint versus base isolates the current model change.
* Rust kee-pooled restores order after six rotations and averages scores. Compare three original finalists and one tested combination with two periods of evidence. Require the preferred option to improve on the parent and strictly beat its rival on both metrics. Exclude originals without retests. Minimize pairwise logistic loss with equal trajectory weights. Averaging two member scores cannot independently represent synergy.
* Update only 2,048 final RMSNorm parameters, limiting changes to 12% of each parent's absolute value per step. NOX recomputes preferences, approximate losses before and after optimization and actual loss after reload. Require a decrease after every reload. Preserve the original, then reload it and verify fingerprints and outputs.

## Local results

| Evaluation year | Training preferences | Training loss before → after reload | Ranking changes vs parent model | Combination changes | Final program changes | Joint gains vs parent program |
|---|---:|---:|---:|---:|---:|---:|
| 2023 | 19 | 0.66603 → 0.63201 | 4/4 | 0/4 | 0/4 | 1/4 |
| 2024 | 6 | 0.66339 → 0.62759 | 3/4 | 0/4 | 0/4 | 1/4 |
| 2025 | 4 | 0.72131 → 0.66943 | 2/4 | 1/4 | 1/4 | 2/4 |

Training samples differ by round. Compare losses within rows only. Full data beat the parent program all three years, but the parent model selected identical programs in the first two. In 2025 the full-data update gained about 2.33 fractional hits versus the parent model while increasing mean Brier by about 0.00002346. In 7/12 groups the top two edits targeted the same position and could not combine.

## Follow-up combination experiment

Freeze programs, histories and models for one-step comparisons. Score feasible combinations using first-period prediction differences δ between each candidate and its parent. The control sums member hit gains and squared error reductions. Add the cross term −2∑δᵢδⱼ to the experimental error reduction. This identity holds for unclipped additive predictions. Refit and test actual combinations. Maximize the weaker rank, then summed ranks, history and model preference. Both arms retain three of six candidates, one measured challenger and the original two-metric requirements.

The cross term changed 4/12 proposals versus addition alone. Two groups improved both metrics and 10 tied. Against the original joint policy, 9 tied, 2 traded gains and losses and 1 regressed on both. The design followed inspection of earlier results and cannot qualify as independent acceptance. Test a selector trained on measured combinations in a fresh time window, charging inference and every failed proposal.

## Reproduction and limits

Run `bash scripts/check-pooled.sh` from CTOLoopRust with the [joint replay](UNIFIED_TRIAL.md) dependencies. The script repeats the full model experiment, compares plans, proposals, weights, training and scores byte for byte, recomputes candidates, costs, predictions, losses and scores from development data, then runs the combination comparison. Results use a temporary directory under target. Clean up model copies afterward. Digests include local build fingerprints.

* Joint model freeze `7e96dd4f72b2f4fbef983a600fe90869ad4e73545f54cd61e4c589aba4c44269`.
* Combination control freeze `2c4e8dbc64eeafa801ded062a4d20c5ff033082cb46878de1062115a007fc54c`.

Repetition checks local reproducibility only. Independent service signatures, full-cost efficiency evidence and sustained production model and database records remain missing. No live shadow, canary, promotion or rollback occurred.
