# Paired challenges that preserve original candidates

## Why change generation?

Review the [previous rewrite experiment](RULE_GROWTH.md). In 39 same-parent rounds with changed candidates, the fixed-retest hybrid selected a practice winner 30 times. Of those winners, 11 disappeared from new proposals, 3 missed retesting and 2 lost in final comparison. Count equivalent first-step changes together. These counts describe practice selection. Annual performance is separate.

## Learning and comparison

LLM-KEE's Rust `kee-duel` preserves the original 6-to-3 shortlist. At round start merge two of six programs with nonoverlapping edit positions into a challenger. Exclude combinations equivalent to the parent or an original. Candidate positions indicate generation order and can represent different operations across rounds.

- In each settled practice period compare observed candidates on hit gains and error reductions. Score wins +1 and losses −1. Add only the sign of the total to the position score.
- Update each tested pair's score separately by wins and losses on cumulative gains against the original winner or the parent when none qualifies. Untested pairs stay unchanged. Next round maximize the sum of both position scores and the pair score, breaking ties by index. Fixed control takes the first feasible pair.
- Retest by first-period error reduction then hit gain. Original winners must strictly improve both cumulative metrics over the parent. Rank qualifiers by hits then error reduction. Require the challenger to strictly beat the original winner on both. Each group inherits independently. Rust checks lists, parents and feedback coverage. NOX recomputes decisions from coordinate unions and ranks and refits stage predictions.

Batch one compared fixed pairs, learned pairs, learned pairs with no second-period regression and learned fallback only when originals failed. All retained 4 of 7 with a dedicated retest slot. Batch two added fixed and learned on-demand paths. Lock pairs first and fit both practice periods separately only when originals fail. Charge all extra work without original prefix sharing. These exploratory paths followed first-batch scoring.

## Data and evidence

Reuse 28,519 Form D examples over 117 weeks in 2023–2025 for amendments within 90 days. Count fractional ties in the weekly top 10%. Original and regrouped sets each contain 12 reduced-data paths of three rounds with different training members and identical annual targets. Add one full-data path. Within rounds compare against the same parent's original winner. Across policies allow different lineages.

Withhold annual labels until all prediction digests are frozen. Report challenger versus original annual scores separately. Exclude extra audits of unselected programs from policy cost. Count training rows × 11 × distinct prefixes per fit including challenger practice and annual parent-child evaluation. Exclude process overhead, verification and actual model costs. Reused development data and same-host review cannot establish independent acceptance.

## Reproduction

Run `bash scripts/check-duel.sh` from CTOLoopRust with sibling LLM-KEE, NOX and PERFIT-Bench, local data, cached Rust dependencies and PERFIT-Bench Python. Optionally append the prior growth directory then the first duel directory to compare frozen records, original candidates and results before and after additions. Verify separately with `../PERFIT-Bench/.venv/bin/python -IB tests/check_duel.py CURRENT_DIR PREVIOUS_DIR FIRST_BATCH_DIR`.

## Two three-round batches

A win requires more expected hits and lower Brier than the direct parent on identical annual samples. The first two columns each cover 36 comparisons and the third covers 3. The last two pool reduced-data groups relative to fixed-retest hybrid. Report audit costs separately.

| Policy | Original wins | Regrouped wins | Full wins | Reduced-data challenges | Scan increase |
|---|---:|---:|---:|---:|---:|
| Fixed-retest hybrid | 15 | 17 | 3 | 0 | 0 |
| Fixed pair | 14 | 15 | 2 | 72 | 11.55% |
| Learned pair | 14 | 18 | 2 | 72 | 10.71% |
| Learned with second-period confirmation | 14 | 17 | 2 | 72 | 11.08% |
| Always compute, use on failure | 15 | 18 | 3 | 72 | 13.07% |
| On-demand fixed | 16 | 18 | 3 | 19 | 6.01% |
| On-demand learned | 15 | 18 | 3 | 19 | 6.20% |

1. **Original candidates survived.** Check all six scores, three finalists and winner under matched parents. Batch two reproduced the initial five groups. Neither on-demand path triggered on full data. Three prediction digests matched the original.
2. **Selection limited gains.** Of 7 accepted learned challenges on reduced data, only 1 beat its same-parent original winner on both annual metrics. Another 15 rejected challengers did so. Annual labels support retrospective diagnosis only. Against the independently evolving original, mean hit changes were +0.192 and +0.121 and Brier reductions ×10⁶ were +5.432 and +9.709. Lineages explain differences from single-round pairs.
3. **On-demand computation reduced overhead.** Learned on-demand saved 6.08% versus always computing fallback but used 6.20% more scans than the original. Fixed on-demand gained just 0.0046 and 0.0004 mean hits with Brier reductions ×10⁶ of 2.325 and 16.967. Learned on-demand yielded −0.0185 and −0.0148 hits and reductions of 1.952 and 9.835. Additional annual audits used about 9 million scans for fixed on-demand, 10.36 million for learned on-demand and 37.50 million for regular learned pairs.
4. **Keep the default.** No regrouped reduced-data path won three successive rounds. Neither learned superiority over fixed pairs nor rising efficiency was established. Next split practice chronologically into proposal, calibration and validation periods to test detection of lasting gains. Never train directly on these annual comparisons.

Independent acceptance remains 0/3. Production models, databases, traffic, promotion and rollback are unverified. Batch two freeze `07cda0a78e92d321e91f65774d1276c1ede55ace987fc3fceb70c3bb84381e94` includes local build fingerprints.
