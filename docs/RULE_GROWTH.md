# Using practice feedback to change the next candidate set

Extend the [heuristic screening study](HEURISTIC_TRIAL.md) with a new candidate generator. Keep live defaults. All results reuse Form D development data offline. Reserved panels, production databases, live traffic and releases remain untouched.

## One iteration

1. CTOLoopRust collects diagnostics from two settled half-years. Each of six steps permits grouping, smoothing or learning rate edits. Original hybrid search produces six candidates. Round one has no inherited rules.
2. LLM-KEE's Rust `kee-rule-growth` extracts conditions from attempted edits. Group by action alone or combined with position, periods losing hits or periods increasing error. For example, if step 3 raises error twice, earlier learning rate edits under that condition can inform other positions. Create condition-action combinations on demand. Developers still define syntax and updates.
3. Score each condition separately per practice period. Compare candidates with and without it. For both hit and error gains score wins +1, losses −1 and ties 0. All six have first-period results. Only three finalists enter second-period comparisons. Simultaneous edits may reward correlated conditions. Scores lack causal interpretation.
4. Fixed updates use step 2. Dynamic steps start at 2, increasing by 1 for matching score signs, decreasing by 1 for opposite signs and staying unchanged if either is zero. Bound steps to 1–4. Add the summed round scores times the updated step to each condition weight. Replay history and reject wrong shortlists or broken parent chains. Restart each trajectory independently.
5. Rank legal single edits by summed weights. Keep the first four proposals and add one single edit and one double edit across positions and parameters. Merge equivalent first-step groupings. Batch two adds on-demand rewriting, opening these slots only after practice failed to improve both metrics. Otherwise keep all initial candidates. Rules still update every round.
6. Except for the historical variable-slot control, shortlist 3 by first-period error reduction then hit gain. Require strict cumulative gains on both metrics over two periods. Break ties by hit gain then error reduction. Use unlabeled annual queries and freeze all prediction digests before annual scoring.

## Experiment and checks

Run `bash scripts/check-rule-growth.sh` with sibling LLM-KEE, NOX and PERFIT-Bench, local Rust dependencies and existing data. Optionally supply prior selector, halve and resample directories in order to compare both historical controls record by record. Each run creates `target/growth.*`. NOX recomputes condition scores by cross-set pair comparisons and checks stage predictions with NumPy. Shared host, data and orchestration preclude independent acceptance.

The 2023–2025 panel covers 117 weeks and 28,519 development examples. Count amendments within 90 days among the weekly top 10%, weighting boundary ties proportionally. Two groups each contain 12 reduced-data trajectories with distinct training membership and shared annual targets. Each method adds 1 full-data path. All run 3 rounds. Observations are correlated. Post hoc methods need fresh validation.

- Original error-first uses six original proposals. Original hybrid allows variable retest slots.
- Fixed-retest hybrid keeps three hybrid proposals by error. This is the primary generator control.
- Zero weights replace two slots with deterministic tie order to separate changes in search space from learning.
- Fixed steps, dynamic steps and on-demand edits progressively add feedback. On-demand edits followed inspection of batch one.

## Local results

A win requires more annual hits and lower Brier than the method's own parent. Each reduced group has 36 comparisons and full data has 3. Scans estimate millions of prefix-shared field accesses during fitting, excluding scoring rules, process overhead, storage and actual model fees.

| Method | Original wins | Regrouped wins | Full wins | Reduced scans (original / regrouped) |
|---|---:|---:|---:|---:|
| Original error first | 11 | 14 | 3 | 273.967 / 259.561 |
| Original hybrid | 15 | 17 | 1 | 279.164 / 270.126 |
| Fixed-retest hybrid | 15 | 17 | 3 | 250.572 / 231.806 |
| Zero weights | 13 | 15 | 3 | 240.663 / 223.316 |
| Fixed step | 14 | 14 | 1 | 249.998 / 241.938 |
| Dynamic step | 14 | 14 | 1 | 247.999 / 240.888 |
| On demand | 14 | 15 | 3 | 247.306 / 232.029 |

**Retain fixed-retest hybrid as the main control.** Against original error first it saved 8.54% and 10.69% of scans, with same-year mean hit changes +1.688 and +0.301 and Brier reductions ×10⁶ of +38.359 and +9.434. Against original hybrid it saved 10.24% and 14.19% but hit changes were +0.819 and −0.528.

Dynamic versus fixed steps lost 0.031 mean hits and raised Brier by 2.461 ×10⁻⁶ originally, tying after regrouping. On-demand edits triggered 5 and 7 times with 1 and 2 selections. Against fixed-retest hybrid they lost 0.210 and 0.618 hits and raised Brier by 2.381 and 7.497 ×10⁻⁶. Full data triggered no edits and all three digests matched fixed-retest hybrid. Batch two reproduced all six earlier groups and both historical controls.

**Hold promotion.** After regrouping no method achieved three consecutive joint improvements on reduced data. Next pair new rules with displaced candidates and track losses from retest displacement separately. Recursive efficiency and actual cost gains remain unproven. Independent L5 acceptance is 0/3.

Final frozen digest `4bd091febdf36104ddcf30bb2d8be19cadb02615599de9d2cc400e0ceec5fd0c` includes local binary fingerprints and can vary across builds.
