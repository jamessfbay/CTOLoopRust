# Feasibility of three consecutive gains in learning efficiency

2026-12-31 · Local development diagnostic · Independent acceptance 0/3

Prioritize testing **up to two instruction edits per generation, protection for mature feedback and selection of improvers by offspring performance on matched tasks**. The exhaustive check below motivates this proposal. Independent acceptance across three generations remains unproven. Reserved filing outcomes stayed closed.

## Why change the search?

The [original](UPDATE_TRIAL.md) Rust searcher chose a direction from the latest source each round, tried three step sizes and could only append instructions. Using the same hotel development sample, two underlying predictions and four-month feedback delay, we relaxed source selection and enumerated every possible update formula. This diagnostic bounds the paths reachable under those conditions.

Each instruction has six values. Lengths zero through three yield 259 programs. The empty program is the delayed-weight baseline. Every step must strictly increase expected daily queue hits and lower Brier loss relative to its immediate parent. Use exact rationals for daily cutoff ties and integers for squared errors. Fix each protection mode throughout a path.

| Search with mature feedback protection | One step | Two steps | Three steps | Three-step paths deduplicated by full metric sequence |
|---|---:|---:|---:|---:|
| Append one instruction | 1 | 1 | 0 | 0 |
| At most one edit | 1 | 2 | 0 | 0 |
| At most two edits | 11 | 101 | 196 | 54 |
| Unrestricted switching, upper bound only | 68 | 756 | 3,145 | 493 |

Each insertion, deletion or substitution costs one edit. Without protection even unrestricted switching yielded no three-step path. With protection, two edits were the smallest feasible uniform cap for this dataset and grammar. Of 54 distinct metric sequences, 7 showed increasing hit gains and 0 showed increasing loss reductions. Simultaneous acceleration is an extra diagnostic outside NOX acceptance criteria.

This retrospective enumeration uses all development labels. Correlated paths cannot estimate independent replication or success probability. The searcher has yet to discover them without answers. Actual search charges are unknown. No program qualifies for direct promotion.

## Research evidence and limitations

| Source | Practical approach | Limits |
|---|---|---|
| [PESCO-RSI, Tables 2 and 5](https://arxiv.org/pdf/2612.11856#page=7) | Separate policy, proposer and meta-optimizer. Seal groups and retain fixed regression samples. Paired net utility increments for Lean policies v36 through v38 were 0.2174, 0.2387 and 0.2562. | The three gains concern task policies. Only one meta-optimizer comparison, m0 to m1, was reported. |
| [AIDE²](https://arxiv.org/abs/2609.26457) | Let selected search logic participate in the next rewrite and separate private scoring from search feedback. | Seven improvements occurred in one eight-day run. Each generation still needs independent measurement. |
| [ErrorBook-RSI](https://arxiv.org/abs/2612.16674) | Track new successes and new errors separately on development data, apply a local fix and protect earlier gains. | Use only development feedback. Never return acceptance case details to the learner. |
| [Looped-RSI, Table 3](https://arxiv.org/pdf/2612.47265#page=11) | Merge complementary experience across branches and assess improvers by offspring capability. | Best target-domain performance in transfer experiments cannot establish gains every generation. |
| [R³, Table 1](https://arxiv.org/pdf/2612.35479#page=8) | Measure improvers directly on repairs to the same target. | New-seed mean repair scores were 0.0633, 0.0591, 0.0615 and 0.0686. The final generation beat the initial one after an initial regression. |
| [Waiting for Gödel](https://arxiv.org/abs/2612.06167) and [equal-budget fixed search](https://arxiv.org/abs/2612.04773) | Compare improvers from the same starting point against a strong fixed searcher with accumulating memory. | Higher task scores or lower output costs alone cannot establish recursive improvement. |

These recent papers are preprints. The study reviewed public materials without independently reproducing the authors' experiments. See [RSI-Compass](https://github.com/hypervolve-ai/rsi-compass) for inner and outer loop isolation. Use [TabRepo](https://github.com/autogluon/tabarena/blob/main/tabrepo.md) precomputed predictions for development screening of cross-dataset update formulas only. Check availability and amendments against [historical SEC indexes](https://www.sec.gov/search-filings/edgar-search-assistance/accessing-edgar-data). Current archives alone cannot establish historical visibility.

## Next experiments

1. **Blind selection.** Keep three slots for the original append operation, up to two edits and a local repair synthesized from development failures and preserved gains. Preregister every attempt. Edit distance bounds change size only. Lock proposal, experiment and compute budgets too. Avoid hard-coding paths found by enumeration.
2. **Inherit the improver.** Candidates specify error grouping, rewrite selection and budget allocation. Freeze the scorer. Replay matched starting models and feedback each round. Compare parent and child improvers by net utility of their offspring. Include a fixed searcher with equal budget and memory. Promote one version at a time and never skip a failed generation.
3. **Isolate data.** Reserve hotels and reused historical tasks for development. Prepare four independent batches balanced for difficulty in advance under the same business objective. An independent custodian verifies entities, inputs, timing and visibility, releasing each batch once after candidate freeze. Existing [Form D diagnostics](DISCLOSURE_TRIAL.md) found that 94 of 117 v2 weeks could not satisfy both fixed quota and zero regressions. Check feasibility first. Preserve historical conclusions and thresholds.
4. **Score against the implementation.** NOX src/modules/learning/metaImprovement.ts defines efficiency as total attested gain divided by max(1, candidate count + actual compute cost). Count microdollars and all failed attempts. Require positive gains and strict increases in both total efficiency and efficiency per case every generation. Under src/lib/runtimeCustody.ts, a positive baseline and three improvements require four valid observations. On each fresh batch match the parent and candidate on objective, feedback, seed, evaluator and budget cap. Never splice historical best scores across invalid generations.
5. **Validate production separately.** NOX production evidence currently covers financial disclosures only. Require continuous real-model, PostgreSQL and independent acceptance records. Verify shadow, 10% and 50% canaries, promotion and recovery after live rollback separately. Experiments grant no release authority.

## Reproduction

Prepare local dependencies and data using the [original replay guide](UPDATE_TRIAL.md). Replace the second command's last argument with the directory created by the first.

```bash
bash scripts/check-update.sh
../PERFIT-Bench/.venv/bin/python -IB tools/update_capacity.py target/update.5OLJxd0f
```

Check source, binary and replay digests first. Rerun the Rust base predictor and enumerate updates with NOX's offline reference implementation. Recorded monthly hits and errors must match. The script outputs path counts only and leaves learning state untouched.
