# Three development generations of binning frequent values

**Hold promotion. Independent acceptance is 0/3.** Changing input encoding across generations reduced prediction error on Criteo advertising data. The experiment cannot establish three successive gains in the learning algorithm's efficiency at equal cost.

## Data and comparisons

Use ADS_TRIAL.md and criteo_data.py in the sibling PERFIT-Bench checkout. Diemert et al.'s anonymized Criteo Uplift v2.1 sample is licensed CC BY-NC-SA 4.0 and used only for offline research. The adapter checks the full archive and table. Only the original training partition's 8,387,900 rows enter the experiment. Validation and test partitions stay outside fitting, search and scoring.

- Group by complete raw combinations of f0 through f11. Fit and determine cutoffs on bucket 0 with 1,397,397 rows. Split buckets 1 and 2 into three search groups with 932,193, 932,478 and 932,053 rows.
- Lock each method's entire path before comparing each generation with its immediate parent on buckets 3, 4 and 5 respectively. These contain 1,397,485, 1,396,419 and 1,399,875 rows, totaling 4,193,779. Raw combinations never span buckets but binned ones can overlap. Time and customer separation are unverified. Methods reuse development data.
- Rust pools counts for identical encodings and compares 66 field pairs at each of 24 updates. For each field either use eight quantile bins or isolate the mode and partition remaining values into seven quantiles. Try 12 single-field switches per round. Humans specify search rules and optimizer.
- Conversion is primary. Visit prediction reuses the encoding with a separate fit. A second target on the same records cannot establish transfer across businesses. Predict with only the 12 inputs. Hits count expected positives in the top 10%, weighting boundary ties proportionally. Brier is mean squared probability error. Require strict gains on both for development improvement. No incremental advertising return can be inferred.

## Method one — select by conversion in the current search group

Choose the lowest Brier among candidates passing both criteria. The sequence changed f4, f11 and f2. Hit changes subtract parent from child. Brier reductions subtract child from parent. Both should be positive.

| Generation | Conversion hit change and approximate interval | Conversion Brier reduction ×10⁶ | Visit hit change and approximate interval | Visit Brier reduction ×10⁶ | Search residual scans |
|---|---:|---:|---:|---:|---:|
| G1 | −8.38 [−28.74, 11.98] | 137.37 | +3.43 [−119.20, 126.06] | 47.64 | 99,953,568 |
| G2 | +4.22 [−13.72, 22.15] | 31.89 | +12.25 [−56.45, 80.96] | 9.60 | 137,054,016 |
| G3 | +1.65 [−18.57, 21.87] | 6.37 | +88.86 [−17.22, 194.94] | 272.12 | 158,544,144 |

Hash raw features into 128 groups, drop each group in turn, recompute ranking cutoffs and rescale hits to original sample size. Intervals use paired differences ± 1.96 jackknife standard errors for sensitivity only. No adjustment covers multiple selections, training variation or campaign clustering. First-generation visits improved on both metrics in only 85/128 omissions.

Count the parent and all failed candidates. Scans equal compressed combinations × 66 × 24. Initial CPU times for packing and fitting were about 1.87, 1.94 and 2.11 seconds, excluding binning, scoring and review. Workloads varied across rounds.

### Fixed encoding controls

Rank each row separately within three scoring buckets, sum hits and weight Brier by record count. Fixed f11 was a post hoc comparison. Restarting single-field search each round chose f4, f11 and f4.

| Fixed method | Conversion hits | Conversion Brier | Visit hits | Visit Brier | Residual scans per fit |
|---|---:|---:|---:|---:|---:|
| Original | 10595.25 | 0.002696660 | 149980.61 | 0.031379904 | 5,483,808 |
| f11 only | 10620.70 | 0.002560218 | 150008.61 | 0.031357337 | 6,410,448 |
| Method one G3 | 10606.31 | 0.002518442 | 150481.32 | 0.031065722 | 12,762,288 |
| All 12 fields | 10612.27 | 0.002509552 | 152273.26 | 0.030468870 | 91,531,440 |

Changing all fields cost about 7.17 times as much per fit as method one G3, yet less than its three searches combined, and beat G3 on all four aggregates. Using f11 alone gave the most conversion hits. Distinguish initial search cost from repeated fitting cost when selecting controls.

## Method two — screen conversions and visits jointly

After method one, select by the smallest relative gain across four metrics. Fit both targets for each change without matching computation. Round one chose f9. Round two retained the parent because nothing passed, so it produced no new generation. Round three added f2. Conversion hit changes were −28.68, 0 and +7.52. Visit changes were +64.02, 0 and +194.96.

## Method three — cap residual scans and protect the weakest group

This exploration followed both earlier results. Use all three search groups every round. Precompute compressed combination counts, budget for the parent first and add candidates in ascending scan order. Cap each round at method one's initial 99,953,568 scans. Maximize the minimum relative improvement in hits and Brier across groups. Reject any non-improvement. Cache only identical training splits, targets and encodings. Charge full budget for reuse.

All 8 third-round candidates failed, retaining G2. A follow-up blended each candidate's conversion prediction with the parent at candidate weights of 25%, 50% and 75%. Apply the same selection rule to 24 blends. Lock selection before scoring full replay. The last row compares this follow-up directly with G2.

| Round | Choice | Expected conversion hits, parent → child | Approximate hit change interval | Brier reduction ×10⁶ | Visit hit change |
|---|---|---:|---:|---:|---:|
| G1 | f11 | 3451.585 → 3467.007 | [−8.12, 38.97] | 144.820 | −2.68 |
| G2 | Add f5 | 3572.394 → 3573.066 | [−4.54, 5.88] | 1.504 | −7.11 |
| Original G3 | Unchanged | 3584.631 → 3584.631 | [0, 0] | 0 | 0 |
| Follow-up G3 | 25% G2 and 75% model adding f2 | 3584.631 → 3584.849 | [−19.07, 19.51] | 6.864 | +88.77 |

Scoring groups differ across rows. Compare only within each parent-child pair. All three conversion point estimates improved on the follow-up path, but every hit interval included zero. Only 82/128 third-round omissions preserved both gains. None of this qualifies as three independent passes.

| Round | Budgeted models including parent | New fits | Charged scans | Actual scans |
|---|---:|---:|---:|---:|
| G1 | 13 | 13 | 99,953,568 | 99,953,568 |
| G2 | 11 | 9 | 91,542,528 | 79,648,272 |
| G3 | 9 | 6 | 91,653,408 | 68,031,216 |

Conversion search used 247,633,056 actual scans, down 37.4% from method one's 395,551,728. Before cache savings it charged 283,149,504. Blends reuse fitted models but add selection and scoring work and require two models at inference. Scan counts exclude cost estimation, cross-group scoring, visit models, verification and blending. They cannot establish end-to-end speedup. The method changed features and prediction combinations while leaving the learning algorithm itself fixed.

## Local reproduction and acceptance limits

Use sibling NOX and PERFIT-Bench with data/criteo-v2.1.csv.gz, DuckDB 2.0.1 and NumPy in the latter. Default to PERFIT-Bench/.venv/bin/python or set PYTHON. Cache Rust dependencies locally. Run from the CTOLoopRust root.

```bash
bash scripts/check-atoms.sh
```

The script runs Rust formatting, tests, Clippy, offline builds and synthetic Python tests. New atoms, paired-atoms and robust-atoms directories under target each contain events.jsonl, report.json and timing.json. Supply the three printed paths in order to tests/check_atoms.py. Pinned report and log digests check regressions. Timing checks cover only structure and finite nonnegative values.

NOX tools/operations/atoms_review.py recomputes training steps and scores on the same host. Independent signatures, continuous production model and database records, shadow, canary, promotion and rollback evidence remain absent. Prespecify blend rules and total cost for the next independent trial. Use isolated data from fresh sources and controls covering f11 alone, all fields, reset search and two models at equal inference cost.
