# Local dual loop for Qwen and executable selection rules

**Three local development cycles completed. Retain the original model. Independent acceptance is 0/3.** Updated weights changed subsequent choices. Business replay lacked sustained gains and exposed strong position bias. The harness covers predictor selection only. Training updates only Qwen's final RMSNorm.

## Reproduction

Run from CTOLoopRust with sibling LLM-KEE, LLM-Runner, NOX and PERFIT-Bench, existing Form D data, NumPy, cached Rust dependencies and a C++ toolchain with llama.cpp headers. This run used CPU on Apple Silicon, libllama 0.4.1 and GGML 0.24.0. Set QWEN_GGUF, LLAMA_PREFIX and PYTHON as needed. No downloads or server API. Reserve about 5 GB of temporary space. Optionally supply a verified earlier development replay directory.

```bash
bash scripts/check-coupled.sh target/recursive.65gdudvu
```

Without arguments run the [three-generation replay](RECURSIVE_TRIAL.md) first. Create coupled.* build and joint.* results directories under target. Each of three gN.f32 files holds an 8,192-byte full final scale vector requiring the same base model. Remove reload copies on normal completion. Accept only Qwen3-1.7B-Q8_0 GGUF with SHA-256 `061b54daade076b5d3362dac252678d17da8c68f07560be70818cace6590cb1a`. Fixed offsets cannot transfer to other exports.

## How the loops interact

1. CTOLoopRust tools/coupled_trial.py verifies prior development replay and uses settled hits and losses for 67 prediction actions. Keep annual labels out of training workers. Both stages reuse Form D snapshots. See the [disclosure study](DISCLOSURE_TRIAL.md) for use and date limitations.
2. LLM-KEE src/bin/kee-coupled.rs proposes six edits to a parent's six weighted ranks. Emphasize cumulative, worst or recent hits or calibration across two periods. Each program picks one of 67 predictors. Qwen receives two historical ranks per candidate. Global, pooled investment fund and other industry observations within a period correlate.
3. LLM-Runner tools/qwen_readout.cpp loads the full model with llama.cpp, clearing context between prompts. Return actual A–F next-token scores, final hidden state, six dequantized embedding rows and scales. Current Qwen uses mean scores to select and inherit one edit with positive cumulative gains over the industry baseline on both measures.
4. Supervise with settled tasks. Keep only trajectories beating industry on both measures. If the original choice passes, retain it or correct it without regressing either metric. Otherwise prioritize hit gain then error reduction. Skip tasks without qualifiers. Supervision consists of short decision traces without free-text reasoning or tool-chain distillation.
5. Rust backpropagates six-way cross-entropy into 2,048 output_norm.weight parameters for up to 24 steps, limiting changes to 12% per parameter per round relative to the parent. Freeze attention, feedforward layers and shared embeddings. Use approximate gradients from dequantized values. NOX tools/operations/coupled_review.py recomputes proposals, approximate objectives and loaded results. Require lower loss on selected examples after reload with unchanged input activations and shared vocabulary rows. Abort failed runs.
6. A new process loads the updated model to generate trajectories and select the next edit. Cross parent and child models with parent and child programs every round. tools/coupled_score.py rebuilds full GGUF digests before scoring the frozen chain. tools/coupled_control.py separately reconstructs G1 and G2, checks next-round scores individually and compares G0 on identical candidates.

## Three rounds

Training loss uses six actual llama.cpp scores after reload. Compare only within rows with matched targets. Training sets differ across rounds. Reloading the original model for first-round prompts reproduced original scores.

| Cycle | Mature training periods | Selected traces | Training loss before → after | Sixth weight of new program |
|---|---|---:|---:|---:|
| G1 | 2021–2022 | 11/12 | 1.5021 → 1.4166 | 2 |
| G2 | 2023 | 4/6 | 1.1330 → 0.9031 | 6 |
| G3 | 2024 | 6/6 | 1.3922 → 1.1817 | 14 |

All three chose F, emphasizing recent calibration. Restoring only G0 weights with fixed candidates switched rounds two and three to A. Inherited weights changed 2 and 4 of 6 practice actions respectively. This local substitution did not replay a separate frozen lineage from inception.

### Business results

Report expected hit changes versus parents after merging domain predictions into one weekly top 10% queue with fractional ties. Global predictions matched across all four variants in each of three years.

| Development year | Program only | Model only | Both | Joint Brier reduction ×10⁶ |
|---|---:|---:|---:|---:|
| 2023 | +3.65 | −2.23 | −2.23 | −50.51 |
| 2024 | 0 | −5.88 | −5.88 | +1.32 |
| 2025 | 0 | 0 | 0 | 0 |

Two complete local runs matched parameters, actions, scores and frozen controls. Lower training loss cannot establish business value. Year-one program gains reversed when new weights were added. Local promotion stopped. Production databases, independent acceptance, billing, shadow, canary, deployment and live rollback remain untested.

## Position bias and additional branch

tools/coupled_rotation.py kept final-round tasks and candidates fixed across six rotations. Original G3 chose F on all 18 calls. Letter bias could explain some changes. Scheduling skill remains unproven.

tools/coupled_balanced.py restarts at G2. Use six rotations per trace, map scores back before averaging and invert label positions correspondingly. The 6 tasks yielded 36 training inputs, each letter occurring 6 times. Rotation start did not affect aggregates. This costs extra inference and leaves arbitrary permutation invariance untested.

- New G3 chose C, changing [0,1,0,0,0,6] to [0,1,8,0,0,6]. Training loss fell from 1.9981 to 1.9087. Raw selections with both updates still chose F 16/18 times.
- Global 2025 scores tied. The grouped queue gained about 5.86 hits with 16 weeks improved and 11 regressed. Brier rose 0.00004497, failing the joint criterion. Program-only changes matched the joint result. Model-only tied. This third-round branch cannot supersede the full experiment.
- Pass target/joint.7je7m7yp and target/joint.phmnhgw3 in order to tests/check_coupled.py to compare original and full rerun. The first directory's balanced.iv6tdalk contains predictions, indexes for 36 supervised samples, model digests and a separate development report. These local temporary artifacts stay outside commits.
