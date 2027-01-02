# Can selective feedback and early stopping improve the editor?

**Keep Guard as the reference.** On the reused Form D development panel,
confirmation had mixed effects. The updated Qwen checkpoint changed zero
of 12 annual predictions against its predecessor at the original cap.
A separate adaptive replay cut current-model fitting work by 18.23% while
preserving all 12 selected decisions. Independent generations remain 0/3.

## Why separate the interventions?

The [recency trial](RECENCY_TRIAL.md) found a single edit with conflicting
practice windows. It supplied the group's only preference edge. Simply
blocking the edit would leave that training signal intact.

[CoEvo-RSI](https://arxiv.org/abs/2612.06756) motivates allocating feedback
separately to the harness and model. [RRSI](https://arxiv.org/abs/2609.24972)
motivates constraining edits that may overfit practice. We tested a narrower
local rule. The two changes below were applied together for inheritance,
so their downstream effects cannot be separated by this replay.

1. Start from [Guard](FORKED_TRIAL.md) after its 2022 warmup. Preserve the
   original two-window comparison for every crossover. When no crossover
   wins, promote a winning single only if its late window strictly improves
   both hits and squared error over the parent. Otherwise keep the parent.
2. Omit all six prompt rotations of a vetoed group from preference training.
   Keep the measured pair feedback in search memory. Retest the vetoed
   program once in the next year's practice windows for diagnosis only.

Each direct comparison gives the previous and current Qwen3-1.7B-Q8_0
checkpoints the same parent, memory, seeds and practice data. Only the
current checkpoint determines descendants. The local run reloads each
new final-normalization update and rescans all groups. The prediction
digests are frozen before annual scoring. The NOX checker separately
reconstructs practice, proposals, decisions, supervision, losses, costs
and annual predictions from recorded logits and the local panel. It does
not independently rerun Qwen or establish custody.

## Development results

The 25%, 50%, 75% and 100% training subsets overlap. They share 28,519
annual cases across 2023–2025. Only the following comparisons changed
predictions relative to the original Guard trajectory. Positive changes
favor the new path. Hits are expected weekly top-decile hits summed over
the year, allowing fractional credit for ties.

| Year | Training share | Hit change | Mean Brier reduction |
|---|---:|---:|---:|
| 2023 | 75% | +3.416666 | +0.000029269 |
| 2024 | 75% | −9.000000 | −0.000168317 |
| 2024 | 100% | +0.500000 | −0.000098513 |
| 2025 | 75% | +4.000000 | +0.000015548 |
| 2025 | 100% | −0.500000 | −0.000180226 |

Only the 2023 75% group triggered the veto. The displaced program lost one
hit then gained two on the following practice windows, reducing error on
both. This probe cost an extra 3,687,651 fitting units. The two new training
updates reduced their own preference losses from 0.678308 to 0.648494 and
from 0.643626 to 0.570053. The latter had preference edges in only one group.
Loss reductions did not establish improvement on annual cases.

## Where the update mattered

Relative to the preceding checkpoint, seed ranks changed in 11/12 groups,
the set of proposed crossovers changed in 5/12 and the winning program
changed in 0/12 before the veto. The post hoc prefix replay held the original
eight-candidate history fixed. It did not train new descendants at each cap.

| Cap | Previous fitting units | Current fitting units | Current vs previous annual predictions |
|---:|---:|---:|---|
| 1 | 108,288,213 | 108,081,006 | 2023 at 25% lost 4 hits and raised error |
| 2 | 119,349,736 | 120,662,135 | Same loss plus 2025 at 50% gained 10 hits and reduced error |
| 4 | 142,236,292 | 141,554,611 | All equal |
| 8 | 210,289,761 | 208,939,984 | All equal |

A fixed cap of four missed the sixth candidate in the 2023 50% group
for both models. Instead, test four and stop if one qualifies. Otherwise
test the remaining four. Run the actual split fitting batches and charge
their prefix work. Compare against the original contest only after the
stopping decision. The replay checks the selected frame, decision, index,
veto and inherited memory. The unused ranking diagnostic may change.

| Current model | Early stops | Fixed eight | Adaptive |
|---|---:|---:|---:|
| 2023 | 2/4 | 55,248,182 | 46,342,758 |
| 2024 | 2/4 | 64,230,804 | 50,982,679 |
| 2025 | 2/4 | 89,460,998 | 73,529,379 |
| Total | 6/12 | 208,939,984 | 170,854,816 |

The older checkpoints also stopped early in 6/12 groups and used
172,151,133 units (18.14% less). Savings therefore come from scheduling.
A later candidate can beat an early qualifier on new data. This experiment
was designed after viewing these cases and gives no guarantee of parity.

Fitting units count diagnosis and practice training rows × 11 × distinct
program prefixes per batch. In line with the cost question raised by
[The RSI Tax](https://arxiv.org/abs/2611.13524), distinguish this proxy from
total cost. The main run took 194 seconds locally with 9,216 input tokens
across eight Qwen readout batches, including two reloads. Adaptive replay
reused the recorded offers. Fitting units exclude inference, retraining,
annual scoring, the archive probe and audit overhead. No claim about
end-to-end latency, billing or production performance follows.

## Reproduction

Use the model, readout executable and local assets of the
[forked trial](FORKED_TRIAL.md). Set FORK to its output folder. The
confirmation trial prints the new folder to use as OUT. Run from CTOLoopRust.

```sh
(cd ../LLM-KEE && cargo test --locked --offline --bin kee-confirm &&
  cargo build --locked --offline --release --bin kee-confirm)
py=../PERFIT-Bench/.venv/bin/python
"$py" -IB tests/test_confirm.py
"$py" -IB tools/confirm_trial.py "$MODEL" "$RUNNER" "$FORK"
"$py" -IB tests/check_confirm.py "$FORK" "$OUT"
"$py" -IB tests/confirm_budget.py "$FORK" "$OUT"
"$py" -IB tools/confirm_adaptive.py "$OUT"
```

The main freeze was
`be767496af0f83ff3b4a070ddbe52873489582eab8afd8fa56ed89d971ad3436`.
Both budget probes are outside that freeze. Before any promotion, fix the
stopping rule in advance and compare against full search on fresh groups,
charging all model calls and failures. No independent service, production
database, live traffic or rollout was used.
