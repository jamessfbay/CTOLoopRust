# Does changing challenger selection change the next editor?

**Local development replay only.** This follows the [fixed-parent budget study](BUDGET_CASES.md).
Each arm now rebuilds its own training feedback, Qwen weights, memory and program lineage.
The same public Form D development cases have been used before. None qualify for independent acceptance.

## Design

Each arm starts with Qwen3-1.7B-Q8_0 and uses four overlapping training fractions
(25%, 50%, 75% and 100%). The annual evaluation samples are shared.
In 2022, warm up the model and the selector score using settled practice.
Reset the program and pair memory for 2023. Check that all arms enter 2023
with identical weights, prompts and proposals. Carry each branch forward independently
through 2025. Keep annual labels out of training and freeze predictions before grading.

For each group, retain six original edits and retest three. Order feasible
pairs by pooled model support, cumulative votes and pair credit. Test up to
eight pairs against the same parent on two practice windows. A pair must
improve both cumulative hit count and squared error over the best qualifying
single edit, or over the parent when no single edit qualifies.

- **Hits** takes the highest hit gain among eligible pairs, breaking ties by error reduction.
- **Guard** examines prefixes of 1, 2, 4 and 8. At each prefix it replaces
  its choice only if the hit leader strictly improves both metrics.
- **Adaptive** starts with Hits. To estimate ranking stability, each method
  picks from all challengers on the first practice window alone. Each metric
  that favors Guard on the second window contributes +1, each loss contributes
  −1 and ties contribute zero. Sum these votes across fractions and past rounds.
  Use Guard in the next round when the cumulative balance is positive.
  This proxy includes challengers that may later fail the two-window eligibility
  test. It does not estimate the value of the final promotion decision directly.

When no pair passes, use the original finalist or parent and train on the
first rejected comparison. Otherwise train on the selected comparison.
The [pooled update](POOLED_TRIAL.md) changes 2,048 final normalization weights.
Rust computes candidate decisions and fits. The local NOX routines recompute
decisions, stage predictions and preference losses. The checker also runs the
prior model and its previous selector on the adaptive arm's current program,
practice data and memory. These extra comparisons never update either arm.

## Local results

All three arms selected identical programs, accumulated identical memory and
produced identical weight snapshots. Adaptive used Guard in all three scored
years. The cumulative proxy scores after warmup and each scored year were
2, 2, 3 and 5. The updates reduced training loss from 0.68282 to 0.65038,
0.66399 to 0.63836 and 0.68869 to 0.65345 on their respective batches.

| Year | Groups with multiple eligible pairs | Joint wins over starting program for that year | Fitting units per arm |
|---|---:|---:|---:|
| 2023 | 0/4 | 0/4 | 61,260,551 |
| 2024 | 1/4 | 2/4 | 81,447,674 |
| 2025 | 1/4 | 2/4 | 83,759,148 |

Each arm used 226,467,373 fitting units over the three scored years and
44,586,168 in warmup. Units count training rows × 11 × distinct program
prefixes per batch, including annual readout in scored years. They exclude
model inference, model training, separate audits and review. Equal units
do not establish equal end-to-end costs. Repeated fractions share cases
and cannot be counted as independent replications.

## Direct editor comparisons

The updated adaptive editor changed the ordered candidate list in 7/12
comparisons and the candidate set in 4/12. It changed annual predictions
once and improved both metrics **0/12** times relative to its immediate
predecessor. In the full-data 2024 comparison, the updated editor lost
0.5 expected hits and reduced mean Brier loss by 0.000098513. The older
and newer editors used 209,810,678 and 209,277,684 diagnosis and practice
units respectively. Three paired comparisons differed in work despite
equal candidate limits. No end-to-end efficiency gain is established.

The audit also scored all four unselected eligible alternatives in the
two groups offering a choice, at an additional 4,235,418 fitting units.
Only candidate index 5 in the full-data 2024 group beat the selected
program on both annual metrics, adding 2.833333 expected hits and reducing
mean Brier loss by 0.000094906. In the second practice window it gained
3 hits while the chosen program lost 1. Its first window had lost 2 hits.
The selector favored the higher cumulative hit gain. A future experiment
could test whether recent-window performance predicts transfer across
new groups. These exposed cases cannot independently validate that idea.

Keep the existing policy. Independent acceptance remains at 0/3.

## Reproduction

Use the local assets and release binaries specified in
[the pooled trial](POOLED_TRIAL.md). Set `MODEL` to the pinned local GGUF,
`RUNNER` to the compiled Qwen readout binary and `FOLDER` to the first
directory printed by the trial. From CTOLoopRust run the following commands.

```sh
py=../PERFIT-Bench/.venv/bin/python
"$py" -IB tests/test_forked.py
"$py" -IB tools/forked_trial.py "$MODEL" "$RUNNER"
"$py" -IB tests/check_forked.py "$MODEL" "$RUNNER" "$FOLDER"
```

The checker writes a separate directory. The main development freeze was
`4762730620cc4d6b67bb5c48eff20518744eb43b6599f95be805ea8b316b0f8a`.
The paired audit freeze was
`d0d4183d49bd5d5f5e57efb5ce79e36260d59b647c565250c3d4d708bad522f9`.
Build artifacts affect digest values. These local records supply no production
authorization or independent custody.
