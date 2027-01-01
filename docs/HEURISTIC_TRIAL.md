# Choosing screening rules from historical feedback

This local experiment reuses [prior](REWRITE_TRIAL.md) Form D data and candidate generation. Increase expected amendment filings within 90 days among the weekly top 10% while reducing Brier error. Fractional ties count expected filings, not new customers.

## What the selector learned

LLM-KEE's Rust `kee-selector` chooses among four ranking rules. Equal weighting adds ranks for hit and error gains. Alternatives prioritize hits, error or the worse rank. Break ties in predefined order with equal weighting first.

1. Replay 6 candidates over 12 settled practice weeks. Predict joint improvement in the last 6 weeks from ranks in the first 6. This uses settled history. The 90-day outcomes were unavailable at week 6.
2. For each pair with one eventual success, award 1 for correct ordering and deduct 1 otherwise. Ignore other pairs. Round-only learning resets each round. Inheritance accumulates past scores and predictions from period one to two, comparing only the 3 finalists with second-period results.
3. Use the winning rule on all of period one. Lock the top three before reading period two. Replace the parent only for cumulative hit gains and lower error across both periods. Maximize hit gain then error reduction. Each method follows its own lineage.
4. Equal weights were the initial control. After observing differences concentrated in error-first selection, add a fixed error-first control. This exploratory addition needs new data. All methods select 3 of 6. Actual scans vary with shared computation.

Withhold annual labels from the selector until the full prediction batch is locked. NOX locally recomputes scores, shortlists and predictions with shared orchestration and data. The 2023–2025 panel covers 28,519 examples over 117 weeks. Each of two groups has 12 reduced-data trajectories with different training members and common evaluation targets, so comparisons are dependent.

## Reproduction

Run `bash scripts/check-heuristic.sh` from CTOLoopRust with sibling repositories, existing development data, PERFIT-Bench Python and offline Rust dependencies. Optionally supply prior halve and resample directories in order to check fixed controls. Each new `target/selector.*` holds the plan, group records, frozen digests and scores. No release or live routing occurs.

## Results

Each group has 36 comparisons across 12 trajectories of 3 rounds. Wins require higher annual hits and lower Brier than the method's own parent. Final columns compare matched years and groups. Positive values favor the method over fixed equal weights.

| Selector | Original wins | Regrouped wins | Mean hit change (original / regrouped) | Brier reduction ×10⁶ (original / regrouped) |
|---|---:|---:|---:|---:|
| Fixed equal | 10/36 | 12/36 | 0 / 0 | 0 / 0 |
| Round only | 10/36 | 12/36 | 0 / +0.231 | 0 / −2.335 |
| Inherit history | 11/36 | 13/36 | +0.252 / +0.481 | +3.794 / +6.010 |
| Fixed error first (post hoc) | 11/36 | 14/36 | +0.252 / +1.162 | +3.794 / +7.266 |

All four scanned about 274.0 million fields originally. Regrouping yielded 256.7 million each for equal and round-only, 257.1 million for inheritance and 259.6 million for fixed error first. Counts exclude rule scoring and process overhead and cannot determine time or cost. Adding the control preserved all 25 trajectories for the other three methods.

**Keep the default.** Inheritance slightly beat equal weighting but has no proven lead over fixed error first. Against the previous variable-slot hybrid search, it lost 0.869 / 1.509 mean hits, increased Brier by about 28.24 / 7.31 ×10⁻⁶ and saved about 1.9% / 4.8% of scans. Next test heuristic selection of rewrite positions and operators against fixed error first and hybrid search at equal budgets.

Neither reduced-data group achieved three consecutive dual-metric wins. All four full-data methods improved both metrics against their parents every round with identical predictions. Increasing learning efficiency remains unproven. Independent acceptance is 0/3. Production models, databases and traffic were untested.
