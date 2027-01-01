# Two-instruction edits and searcher inheritance

Retain the original model. None of the tested searchers achieved three successive strict improvements in hotel development replay. Given the predictors, update formulas, seven starts, scoring and budget constraints, the three source tasks used for inheritance support at most two strict improvements.

## Two different experimental questions

The [previous diagnostic](THREE_GENERATIONS.md) counted paths between prediction formulas after seeing hotel outcomes. Its 196 paths establish feasibility for those formulas. Here we generate and freeze candidates on source domains before evaluating hotel development data. We also test whether the searcher itself produces better formulas from matched starting points.

The Rust searcher receives mature development feedback statistics. Register three distinct proposals each round, then submit the same list for scoring. Change the formula only when cumulative source Brier loss strictly decreases. Keep rejected proposals and losses by domain. NOX reconstructs proposals, losses, selection and corrections using fractional arithmetic on the same machine. Two-stage registration checks replay consistency without establishing external custody.

| Arm | Editing and inheritance |
|---|---|
| append | Append one instruction. Round choices and final scores matched earlier replay. |
| fixed | Use three fixed operation templates allowing edits to two trailing instructions at once. |
| evolved | Keep the best template. Replace the weakest with the best template's first step plus a correction directed by the source with the worst loss change relative to the parent. |
| gated | Recompare offspring of old and new searchers on development sources. Inherit only after passing safeguards. |
| reset | Score as in gated but always generate edits from fixed templates to control for inheritance of proposal ability. |

All inner loops evaluate three candidates and the same parent. Gated and reset share an outer budget with additional inheritance checks beyond the first three arms. Total compute and actual cost differ across arms. Paired tests reuse results for identical inputs and templates.

## Results

Evolve across all six orders of banking, telecom churn and online shopping. Evaluate each version at seven common starts over ten hotel months and 23,096 reservations. Starts include the empty program and six single instructions. Each monthly editing task uses data from five and four months earlier. Hotel predictions retain the four-month delayed update safeguard. Searchers never see current-month answers. Seven starts reuse the same historical development cases.

| Searcher | Mean expected hits over seven starts | Brier loss |
|---|---:|---:|
| Single append | 857.229 | 0.176315 |
| Initial two-instruction version | 859.692 | 0.176316 |
| Direct inheritance after three rounds | 858.787 | 0.176355 |
| Gated inheritance and reset control | 859.692 | 0.176316 |

All six direct lineages converged to the same final template. In 18 gated attempts, 9 regressed on at least one measure, 6 improved only loss and 3 tied completely. No promotion occurred. Reset and gated therefore remained identical, leaving long-term differences unresolved.

Two complete replays produced byte-identical reports. Each registered and verified 700 candidate triplets covering 54 basic searches, 72 gated and reset searches, 84 source validations and 490 paired hotel tests. Every arm scored 0/6 for three successive formula or searcher improvements.

## Why three gains are impossible on these source tasks

Pool results across seven starts per source. Require no regression on either metric for any source seen so far and strict improvement on both for at least one source. Allocate top 10% hits proportionally at ties and round down to millionths per start. Source validation queues cover the entire validation split. Hotel queues are daily.

1. One or two directional instructions yield 42 templates. Enumerate all ordered triples of distinct templates for 68,880 searchers. Starts have length at most one, so concatenation neither truncates nor conflicts. Cross-check four template sets against actual Rust execution on every source.
2. Retain full score vectors across sources and compare sequentially in arrival order. Only telecom churn can pass first. Distinct reachable vectors with fixed templates fell from 51 to 2 to 0. Allowing separate templates for overestimates and underestimates yielded 126, 24 and 0.
3. Let each start use its best retrospective triplet. A candidate can rank first only when at least two others have no lower loss. Include tie ordering and retain parent and feedback protections. Each banking and shopping start has one possible hit count. Only three telecom starts allow two values each. Exhaustive telecom combinations cap strict improvement depth at 2. Telecom alone supplies strict joint gains. Other sources cannot add a third.

This bound applies only here. Expand base predictors or add features that change queue order in development, then reassess feasibility. Preserve sealed validation data, prior results and production thresholds. No independent acceptance, continuous production model or database records, routing changes or releases occurred.

## Reproduction

Follow the [delayed-weight replay](UPDATE_TRIAL.md) instructions in CTOLoopRust. Supply the first command's output directory to the second.

```bash
bash scripts/check-update.sh
bash scripts/check-editor.sh target/update.5OLJxd0f
```

The script creates events.jsonl, report.json and capacity.json in a fresh target/editor.* directory. Capacity diagnostics return counts only and withhold retrospective paths from promotion.
