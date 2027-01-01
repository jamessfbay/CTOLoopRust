# Three-generation search and regrouped replication

**Continue testing reduced-data hybrid search without replacing the original. Independent acceptance is 0/3.** Average hits and Brier improved in both reduced-data groupings. Three successive gains failed to replicate after regrouping. On full data, fixed halving preserved predictions with 16.2% fewer scans. These findings apply to different settings.

## Replay setup

Reuse [fast replay's](RESIDUAL_CARRY.md) 28,519 Form D examples, 117 evaluation weeks in 2023–2025 and temporal isolation. Select the top 10% per period with fractional ties to estimate amendment workload within 90 days. Rotate four starting points for each quarter, half and three-quarter sample. Across 12 reduced-data paths compare parents and children 36 times plus three full-data comparisons. Leave holdouts unchanged.

Allow six candidates per round. Diagnose on two earlier settled half-years and lock selection after two practice half-years. Retain the parent unless both cumulative hit gain and squared error reduction are positive. Each method inherits independently. The original targets the worst error and varies grouping, smoothing and learning step separately. Compare each path directly with the original under matched rounds and samples. Score annual labels after freezing all predictions.

## First three rounds

- **Distributed rewrites** rank hit losses and error increases for six steps over two half-years and sum four ranks. Allow two proposals per step and per parameter type. Merge equivalent industry groupings at step one first.
- **Historical feedback** adds earlier successes and failures per setting. Count joint gains as success and no gains on either metric as failure. Mixed results score zero. Adjust ranks with smoothed attempt counts.
- **Rule recombination** combines distinct edits from the previous practice programs with the largest hit and error gains. Resolve conflicts in both orders. Deduplicate within the six shared slots.

These methods beat their parents on both metrics 15, 15 and 16 times versus 12 for the original. Yet all three lost average hits and increased error directly against the same-year original. Win counts alone obscure different parent quality.

## Second three rounds

Reuse original generation and vary second-period allocation. **Fixed halving** retains the top three by summed first-period ranks. **Adaptive screening** also keeps any remaining candidate strictly improving either metric. **Hybrid search** prioritizes original grouping and step candidates, fills six distinct slots with distributed rewrites, then screens adaptively. Use only first-period results to shortlist and count rejected candidates' costs.

| Method | Reduced-data parent wins | All three wins | Mean hit change vs same-year original | Brier reduction ×10⁶ | Million scans |
|---|---:|---:|---:|---:|---:|
| Original | 12/36 | 0/12 | 0 | 0 | 331.83 |
| Distributed | 15/36 | 2/12 | −1.617 | −10.461 | 255.81 |
| Historical feedback | 15/36 | 1/12 | −1.350 | −17.681 | 259.03 |
| Recombination | 16/36 | 1/12 | −0.530 | −12.936 | 258.27 |
| Fixed halving | 10/36 | 0/12 | −0.718 | −11.442 | 273.97 |
| Adaptive | 11/36 | 0/12 | −0.579 | −9.381 | 299.49 |
| Hybrid | 15/36 | 2/12 | +0.404 | +20.592 | 279.16 |

Weight Brier reductions by sample size. Higher is better. Count training rows × 11 fields × distinct program prefixes per fit for each standalone path. Hybrid saved 15.9% of reduced-data scans across years. On full data, hybrid lost 0.50 and 2.33 hits against direct parents in rounds two and three with higher errors. Fixed halving matched all three original full-data prediction digests while reducing scans from 51,028,054 to 42,754,888. This saving cannot establish reduced-data quality.

## Third three rounds

Freeze original, halving and hybrid methods. Reorder each half-year's training rows by issuer hash with fixed string rewrite-replication-v1. Preserve group sizes, timing and annual evaluation samples. Repeat diagnosis, selection and inheritance.

| Method | Reduced-data wins | Three successive gains | Mean same-year hit change | Brier reduction ×10⁶ | Million scans |
|---|---:|---:|---:|---:|---:|
| Original | 17/36 | 0/12 | 0 | 0 | 314.62 |
| Fixed halving | 12/36 | 0/12 | −0.482 | −6.184 | 256.67 |
| Hybrid | 17/36 | 0/12 | +1.509 | +7.140 | 270.13 |

Regrouped hybrid saved 14.1% of scans. Round three gained +2.941 mean hits and reduced Brier by 24.485 ×10⁻⁶ versus the original. Round one still regressed on Brier. Groups overlap and reuse development data. Business metric wins cannot establish successive learning efficiency gains at equal billed budgets. Independent attestations, payments, production model and database verification, releases and rollbacks are missing.

## Local reproduction

Prepare the [previous](RESIDUAL_CARRY.md) local archives and offline dependencies. Run these scripts from CTOLoopRust.

```bash
bash scripts/check-rewrite.sh
```

Rust handles learning, rewrites and staged selection. NOX recomputes predictions with NumPy. Batch one also has a separate replay program. Batches two and three share orchestration but replace numerical and selection implementations. Local checks do not qualify as independent acceptance. Scripts create fresh directories and the first two batches check original control consistency. Summarize these directories as follows.

```bash
../PERFIT-Bench/.venv/bin/python -IB tests/compare_rewrites.py target/rewrite.2dxi4f8y target/halve.wfhqyou4 target/resample.4_msabvw
```
