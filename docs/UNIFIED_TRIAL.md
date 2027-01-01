# Three rounds of joint Qwen and heuristic search replay

**Local integration works. Keep production policy unchanged.** Run [model updates](COUPLED_TRIAL.md) and [candidate combination search](PAIRED_DUEL.md) on the same chronologically settled tasks. The model helps generate one extra challenger. It cannot change the original three-of-six shortlist, joint improvement criteria or release permissions.

## Data flow

1. CTOLoopRust advances 25%, 50%, 75% and 100% training trajectories together by year with sampling offset zero. Each maintains its own parent and feedback while sharing one model. Training members overlap and annual evaluation sets match. The 2023–2025 panel has 28,519 development examples. Predict amendments within 90 days of initial filing. Follow up the weekly top 10% with fractional ties.
2. Generate six candidates from step losses in two earlier settled half-years. Rank first-period hit gains and error reductions separately. Supply only these six rank pairs to LLM-Runner's local Qwen3-1.7B. Rotate A through F six times, restore indexes and average scores to reduce letter bias. Lock prompts and challengers across all four paths before using second-period outcomes.
3. LLM-KEE's Rust kee-duel combines 0–5 model rank points with historical votes and combination results accumulated over two periods to merge two nonconflicting edits. Compare two same-parent controls, omitting current advice or substituting the frozen base model. Both reuse joint history. They measure current interventions without establishing three-round effects of independent evolution.
4. The original three-of-six rule selects finalists. The best original beating the parent on cumulative hits and error across both periods supplies supervision. Skip training examples without a winner. A challenger must strictly beat the winner on both measures or beat the parent when no winner exists. Carry forward the joint program, scores and combination results.
5. kee-coupled trains 2,048 final RMSNorm scales on supervision from six rotations. Bound each round's change to 12% of the parent parameter magnitude. NOX recomputes fits, combinations and decisions. Reload a temporary model copy per round, check loss, activation and parameter fingerprints, and require lower actual cross-entropy. Keep the original intact and reload the base to check initial outputs afterward. Abort without a passing report if training lacks qualifying samples or verification fails.
6. Predict using unlabeled annual queries. Score after freezing all paths. Rebuild selection from stored outputs and parameter deltas, checking each model digest, parent links, predictions and annual results. Same-host review lacks independent authority.

## Replay results

| Year | Rotated supervision examples | Training cross-entropy before and after reload | Proposals changed vs heuristic only | Final changes | Joint gains vs parent |
|---|---:|---:|---:|---:|---:|
| 2023 | 24 | 1.93477 → 1.87516 | 2/4 | 1/4 | 1/4 |
| 2024 | 18 | 1.90231 → 1.87040 | 4/4 | 0/4 | 1/4 |
| 2025 | 18 | 1.83943 → 1.81443 | 2/4 | 2/4 | 2/4 |

The full-data trajectory beat its direct parent in all three rounds. Updated and frozen models chose identical combinations and programs in eight comparisons across the last two years. Year one used the base. The third update passed reload checks but awaits a fourth period. Gains cannot be attributed to tuning. Developers define update formulas and limits. Recursive efficiency remains unproven. No independent unseen panels, production models, database, real traffic, live shadow, canary, promotion or rollback evidence. Independent acceptance is 0/3.

## Reproduction

Run `bash scripts/check-unified.sh` in CTOLoopRust. See COUPLED_TRIAL.md for local model, build and sibling requirements. Only existing local models and development data are read. Allow temporary disk space for validation copies. The freeze includes binary fingerprints and yielded `c3d9d375601ec79568c756c12a2af08801df9a3d472e908f3ede444ddf1d0fd4`. Temporary summary.json contains aggregates only. BI accepts only verified, digest-pinned summaries. Run `scripts/architecture_results.py --joint SUMMARY --check` from BI with PERFIT-Bench Python to check the static page. Public data excludes models, raw features, row labels and local paths.
