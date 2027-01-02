# Does recent practice improve the next editor?

This local follow-up to the [forked trial](FORKED_TRIAL.md) reuses the same
28,519 Form D development cases. The 2024 full-data result suggested this
rule after inspection. The comparison is exploratory and contributes zero
independent generations.

## Design

The original Rust contest still requires the unweighted two-window totals
to beat the incumbent on both expected weekly top-decile hits and squared
error reduction. The new Rust selector checks each eligibility flag against
those totals before ranking qualified candidates. Compare early + late with
early + 2 × late for both metrics. At each prefix of 1, 2, 4 and 8, rank
by hit gain then error reduction, retaining the earliest tie. Replace the
prior prefix winner only if both ranking scores improve. A Python reference
checks both choices. An empty eligible set keeps the original fallback.

Within each year and training fraction, cross two Qwen checkpoints
(immediate predecessor and current) with both rankings. Both checkpoints
see the same input program, history, practice windows, six seed programs
and shortlist. They may propose different pairs. The model contrast holds
the ranking rule fixed. The ranking contrast holds the model fixed.
Compare the resulting trajectory separately against the original Guard
trajectory using its own inherited program. Different candidate indices
can denote the same program.

Only the updated model with recent weighting determines subsequent history.
The trial verifies that warmup and 2023 choices match the original Guard
path before reusing those checkpoints. It rebuilds the selected comparison,
pair credit and child program at the 2024 fork. The new comparison adds
one preference edge in the full-data group. Retrain the shared 2,048 final
normalization parameters over all four fractions, then reload the GGUF and
regenerate 2025 proposals for every fraction. Training loss fell from
0.718385 to 0.684582 within this update. The training examples changed,
so this loss is not directly comparable with the original path's loss.

Annual labels remain outside the search and training calls. The trial
locks prediction digests before annual grading. The checker reconstructs
the ordinal decisions, inherited state and preference loss and refits
annual predictions with the NOX implementation. Both run on the same host.
Work measures practice and diagnosis only, in training rows × 11 × distinct
program prefixes. It excludes annual comparisons, Qwen inference, training,
verification and monetary charges. The four training subsets overlap.

## Results and decision

**Keep the original policy.** With recent weighting held fixed, the current
and previous models produced identical annual predictions in all 12 groups.
Only one group improved when changing just the ranking rule. Both checkpoints
selected the same new program there. The following year reversed the benefit.

| Year | Full-data path vs original Guard, expected hit change | Mean Brier reduction | Previous / current practice and diagnosis units across four fractions |
|---|---:|---:|---:|
| 2023 | 0 | 0 | 55,505,109 / 55,248,182 |
| 2024 | +2.833333 | +0.000094906 | 75,831,459 / 75,555,392 |
| 2025 | −15.000000 | −0.000090121 | 82,700,211 / 81,077,117 |

The other nine trajectory comparisons were unchanged. Across all fractions,
the current model used 211,880,691 fitting units versus 214,036,779 for the
previous one. Candidate limits matched but prefix sharing changed actual work.
There were no consecutive independent efficiency improvements.

### Where the 2025 regression came from

In the full-data group, the original trajectory kept its starting program.
The new branch entered 2025 with 11.388889 fewer hits and a mean Brier
advantage of 0.000009711 relative to that original program. All eight
crossovers then failed the practice gate. The selected single edit lost
another 3.611111 annual hits and raised mean Brier by 0.000099832 against
its own starting program. Simply reordering eligible crossovers could not
have changed this last decision.

An extra post hoc check costing 5,636,510 fitting units refitted the
displaced 2024 alternative on both 2025 practice windows. Against the
inherited program it gained 0.666667 and 4.5 hits, but the combined
squared error rose. A strict two-metric gate would still have rejected it.
The selected single edit gained 1.333333 hits in early practice and lost
1.166667 in late practice. A useful next control is to require confirmation
of single edits in the later window. That would address only the final
edit in this case. The larger inherited loss needs a separate test.

Across the three observed single-edit promotions, the two with late-window
hit losses (75% in 2023 and 100% in 2025) regressed on both annual metrics.
The one with late-window gains on both metrics (25% in 2025) also improved
on both annual metrics. These are three exposed observations. Rejecting the
2023 edit would change the trajectory and requires a fresh replay before
claiming any multi-year benefit.

The local development freeze was
`60fd659de83355bbe679cbbf6510985c4d22ee9739141fc78ee923760d99d04e`.
The post hoc check is outside the freeze. There was no independent review
service, live traffic, production database validation or rollout in this run.

## Reproduction

Use the local assets from the [forked trial](FORKED_TRIAL.md), including
its output directory as `FORK`. Set `MODEL` and `RUNNER` as in that study.
Set `OUT` to the directory printed by the recency trial before running
the checker. From CTOLoopRust run these commands.

```sh
(cd ../LLM-KEE && cargo test --locked --offline --bin kee-recency &&
  cargo build --locked --offline --release --bin kee-recency)
py=../PERFIT-Bench/.venv/bin/python
"$py" -IB tests/test_recency.py
"$py" -IB tools/recency_trial.py "$MODEL" "$RUNNER" "$FORK"
"$py" -IB tests/check_recency.py "$FORK" "$OUT"
```
