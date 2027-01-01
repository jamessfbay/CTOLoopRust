# Limiting training samples throughout learning

Local development diagnostic. Retain the original policy. Independent acceptance remains 0/3. Reuse the [previous study's](RESIDUAL_TRIAL.md) 28,519 historical development examples without holdout evaluation or production access.

The previous stress test subsampled only final fitting and used full practice history for selection. Here, sort issuers by hash within each half-year and select a quarter, half, three quarters or all before diagnosis, variant generation, practice selection, inheritance and fitting. Rotate four starting points per reduced fraction for 12 three-round trajectories starting from the same program. Keep annual development sets intact and withhold annual results from the learner. Overlapping subsets and shared years preclude independent replication.

Compare the parent with the practice-selected child each round. Also blend predictions using the retained fraction as child weight and the remainder for the parent, rounding to the nearest hundred-thousandth. A third approach blends only if pooled results over two recent practice periods beat the child on both hits and error. All branches inherit the same child program. Only final predictions differ. The earlier 11/36 for fixed rules has a different denominator from retraining here.

| Training fraction | Child improved both | Blend improved both | Practice-selected blend improved both |
|---|---:|---:|---:|
| 25% | 3/12 | 4/12 | 3/12 |
| 50% | 5/12 | 8/12 | 5/12 |
| 75% | 4/12 | 4/12 | 4/12 |
| Total | 12/36 | 16/36 | 12/36 |

Of 36 comparisons, 29 changed rules and 7 retained the parent. Count all. Against same-year parents, children averaged 0.767 extra hits and a case-weighted Brier reduction of 31.788 ×10⁻⁶. Fixed blending yielded 0.681 and 26.708 ×10⁻⁶. Practice selection never chose blending. Only one fixed-blend trajectory improved both metrics in all three rounds versus none for unblended children. Blends never fed the next round, so sustained learning efficiency remains unproven.

## Reproduction

From CTOLoopRust use kee-residual built per the [Rust guide](RESIDUAL_TRIAL.md), local Form D data and the sibling NOX verifier.

```bash
../PERFIT-Bench/.venv/bin/python -IB tests/test_residual_budget.py
../PERFIT-Bench/.venv/bin/python -IB tools/residual_budget.py
```

The script saves plans, trajectories, frozen digests and results under target/budget.*. Annual queries supply only week, issuer hash and fields. NumPy recomputes selected parent and child predictions for both practice periods and annual queries and checks gains and prediction digests. The 13th full-data control matched the prior freeze every round. Independent custody, actual costs and deployment receipts are absent.
