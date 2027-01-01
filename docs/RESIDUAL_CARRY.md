# Reusing practice feedback and inheriting weighted predictions

**Use fast replay as the local control. Weighted inheritance remains experimental. Independent acceptance is 0/3.** Reuse [low-sample development data](RESIDUAL_BUDGET.md) without reserved panels, production traffic or external billing. Select by practice expected hits and Brier loss.

## Fast replay

The original flow diagnosed the parent on two periods and compared six proposals with it on two others. Those practice periods become the next round's diagnostic periods. Within one trajectory cache seven prediction sets for the selected program, covering the industry prior and six updates. Check periods and inherited program digest before reuse. Clear caches on sample or branch changes.

Annual scoring needs only the direct parent and selected child. Fully compute and charge all practice candidates. Remove outcome fields before annual evaluation and score only after freezing every trajectory. NOX independently refits diagnostic periods in NumPy and checks practice gains, selection, annual predictions and workload.

| Training sample | Comparisons | Original field scans | Fast field scans | Reduction |
|---|---:|---:|---:|---:|
| 25% to 75% | 36 | 485,147,278 | 331,831,786 | 31.6% |
| Full | 3 | 72,157,613 | 51,028,054 | 29.3% |
| Total | 39 | 557,304,891 | 382,859,840 | 31.3% |

Sum training rows × 11 fields × distinct program prefixes per fit. Count each field once per step although table construction and scoring reread data. Originally each year required two diagnostic periods, two practice periods and eight annual programs. Fast replay computes diagnostics only in year one, retains all practice proposals and evaluates only selected annual pairs. Counts exclude process communication, blending, independent checks and actual payments. Less work alone cannot establish successive efficiency gains.

## Weighted inheritance

Previously only final outputs were blended. Now retain the program sequence and blend each step by sample fraction. For q/4 use integer division of ((4−q) × old + q × proposed + 2) by 4. Next round use blended step errors to target six rewrites of the latest program. Compare cumulative two-period gains against the blended parent. Inherit only strict improvements on both metrics. Full samples retain only the new program. Keep at most four programs per trajectory, fitting in batches above request limits.

| Reduced-data round | Fast wins over own parent | Weighted wins over own parent | Mean weighted minus fast hits in same year | Corresponding Brier reduction ×10⁶ |
|---|---:|---:|---:|---:|
| 2023 | 2/12 | 3/12 | −0.054 | +5.963 |
| 2024 | 5/12 | 8/12 | +0.783 | −13.506 |
| 2025 | 5/12 | 4/12 | −2.316 | −46.039 |

Winning requires higher expected hits and lower error. Across three rounds weighted inheritance won 15/36 against its own parents versus 12/36 for fast replay. Different parents require direct comparisons too. Weighted inheritance lagged on both metrics in round three and increased reduced-data scans by about 12.7%. Neither approach improved both metrics for three consecutive reduced-data rounds in any trajectory. Full-data paths matched exactly. Keep weighted inheritance optional.

## Reproduction

Use the [original environment](RESIDUAL_TRIAL.md) with local Form D archives, offline Rust dependencies and sibling LLM-KEE, NOX and PERFIT-Bench. Run from CTOLoopRust. Omitting the directory regenerates the old control first.

```bash
bash scripts/check-carry.sh target/budget.y2ct0zvi
```

For fast replay only, build both Rust binaries and run the following.

```bash
../PERFIT-Bench/.venv/bin/python -IB tools/residual_fast.py
```

Fast replay used `target/fast.pn5ey5uh` and the comparison used `target/carry.1i0kf92h`. Directory names are generated at runtime. Verify as follows.

```bash
../PERFIT-Bench/.venv/bin/python -IB tests/check_carry.py target/carry.1i0kf92h target/budget.y2ct0zvi target/fast.pn5ey5uh
```

The verifier uses a separate numerical implementation but shares development panels and scoring functions with the learner. All results are developmental. No production authorization was issued.
