# Training Qwen and selecting rules by prediction action

Keep the original model after local historical replay. Independent acceptance is 0/3. Domain-specific hits and Brier improved in the first two rounds and stayed flat in the third. Global predictions regressed in round one. Reused development years cannot demonstrate efficiency on unseen data.

## Problem addressed

The [previous experiment](COUPLED_TRIAL.md) rotated six rules through A–F but the model still favored F. Now give each distinct prediction action one prompt with scope, field, blend fraction and six ranks for cumulative, worst and recent performance on two metrics. Higher ranks are better. A and B always indicate good and bad. Rank by their next-token score difference. Count identical actions once and break ties by lower ID. Wording and field preferences remain possible.

Generate menus for the parent and six rewrites each round. Parent Qwen scores each action on practice tasks. Require positive cumulative hit gains and error reductions for eligible rules. Rank by mean win-loss score against other distinct actions. Retain the original if none qualify. The selected rule influences subsequent candidates.

LLM-KEE's Rust kee-preference compares actions pairwise per practice task. Preferred actions must strictly beat both industry baseline and opponent on both metrics. Weight every task with valid pairs equally. Minimize logistic loss on preferred minus opposing scores. Update only 2,048 final RMSNorm scales of Qwen3-1.7B Q8_0 for up to 24 steps, limiting changes to 12% relative to the parent. NOX recomputes pairs and endpoint losses for the approximate objective. Reload full GGUF each generation and require lower actual pairwise loss. Carry forward weights and selected rule.

## Observations

| Development year | Settled practice | Tasks with pairs | Pairs | Practice loss before → after reload | Increased rule weight |
|---|---|---:|---:|---:|---|
| 2023 | 2021–2022 | 11/12 | 33 | 0.6818 → 0.6780 | Worst hits |
| 2024 | 2023 | 2/6 | 2 | 0.6451 → 0.6251 | Recent error reduction |
| 2025 | 2024 | 5/6 | 6 | 0.5985 → 0.5623 | Worst error reduction |

Practice tasks vary. Compare losses only within rows. Training and reload used 220 prompts and 9,680 input tokens. The original-model control added 95 prompts and 4,184 input tokens. Sample counts or time to target quality at matched total budgets remain unmeasured.

Replay 28,519 Form D filings over 117 development weeks. Select up to 10% weekly with fractional ties. Domain-specific predictions combine funds and other industries under one quota. Compare each column to the same-year direct parent. Larger hit gains and Brier reductions are better.

| Year | Domain rule-only hits | Model-only hits | Joint hits | Joint Brier reduction ×10⁶ | Global joint hits | Global Brier reduction ×10⁶ |
|---|---:|---:|---:|---:|---:|---:|
| 2023 | +2.441 | 0 | +2.441 | +45.034 | −13.744 | −216.561 |
| 2024 | 0 | +8.134 | +9.926 | +23.334 | 0 | 0 |
| 2025 | 0 | 0 | 0 | 0 | 0 | 0 |

First-round domain gains came from rules. Of 39 weeks, 12 improved and 17 worsened on hits. Second-round weights changed the fund action. The model alone reduced Brier by 38.039 ×10⁻⁶, exceeding the joint update. Only two supervised pairs informed that round. Cross-domain generalization remains unproven.

## Why round three stalled

- Restoring the initial model on fixed inputs still selected rules 3, 6 and 4. Only one round-three practice action changed. Reverse replay with the initial model yielded a maximum round-one A/B score difference of 0. Each decision also enumerated 720 positional permutations of existing scores without 720 new calls.
- Pairing parent and six rewrites with old and new weights gave 14 combinations per round but only 4, 5 and 2 distinct global/fund/other action sets. Changing weights affected 0, 5 and 0 rules respectively.
- The three selected round-three menus matched the parent exactly. The sole alternative lost 0.220 expected domain hits and increased Brier by about 57.76 ×10⁻⁶. This diagnosis cannot justify retrospective selection using annual scores.

Detect duplicate candidates during practice, expand predictor types and retain a frozen equal-budget control. Keep reused years for diagnosis only. Independent acceptance service, production database, shadow traffic, canaries, promotion and rollback remain unverified.

## Local reproduction

Use [previous dependencies](COUPLED_TRIAL.md) and run from CTOLoopRust. Omit the final argument to regenerate prior history.

```bash
bash scripts/check-preference.sh target/recursive.65gdudvu
```

target/preference.* retains raw decisions, logs, timings, three 8 KiB parameter sets, four score groups, frozen controls and candidate diagnostics. Reconstruct model digests, pairs, rules, decisions and log order before scoring. Local logs and review cannot replace independent acceptance. Compare two runs' parameter digests, scores, actions and controls as follows.

```bash
../PERFIT-Bench/.venv/bin/python -IB tests/check_preference.py target/recursive.65gdudvu target/preference.wcilfgud target/preference.i9s26gur
```
