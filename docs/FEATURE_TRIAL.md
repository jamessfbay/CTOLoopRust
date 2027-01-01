# Three-step feature rewrites and cross-domain replay

**Keep the original predictions. Independent acceptance remains at 0/3.** Of six source orders, only telecom churn → banking → online shopping produced three consecutive improvements. Four paths ended in just two distinct solutions. Across five transfer evaluation groups, none of the 50 comparisons involving all ten frozen combinations both increased expected hits in the top 10% and reduced Brier loss.

## What improved during development

The [previous experiment](EDITOR_TRIAL.md) supported at most two steps with the existing update formula and starting points. This experiment changed the candidate space and increased the search budget. Rust fits residuals on the first half of historical feedback and selects fields for each method using a penalized sum of squared residuals. Methods use a single field, two fields, a field and a score, a field and model disagreement, the distance between two binned fields, or a field and the direction of disagreement. Each method uses shrinkage strengths of 4, 32 and 256. Selecting three method–strength pairs gives 816 combinations. The second half of the feedback selects the correction with the lowest Brier loss. If loss does not strictly improve, the input predictions stand.

Each source yields 18 candidates. Parents and children are compared at the same seven starting points. Results are aggregated over seven runs for each source added so far. A regression on either metric rejects the child, and at least one source must improve on both. The seven starting points share samples. Hit counts are expectations under random tie breaking, truncated to six decimal places at each start. The banking, telecom and shopping development sets contain 8,238, 615 and 549 records and yield 1, 30 and 48 distinct hit counts across combinations, respectively.

| Search method | Work per round | Longest improvement streak |
|---|---|---:|
| Rank by tuning loss, reset or inherit | Select one proposal per replacement position and take the first that passes in order | 1 |
| Consider both development hits and loss, reset or inherit | Check the same three proposals | 2 |
| Retain every passing path | Check all 45 single replacements for each surviving parent | 3 |

Retaining branches required 1,485 parent–child checks. For the successful order, the three rounds checked 45, 270 and 135 transitions. Of these, 6, 3 and 4 passed, leaving 6, 2 and 2 distinct combinations. A separate exhaustive check of all 816 combinations verified the reachable counts per round. The last two methods use development scores directly for screening. All methods use development results to decide inheritance. Search costs differed, so the results cannot establish an improvement in learning efficiency.

For example, the combination IDs progressed from [0,4,8] to [0,4,6], [0,6,7] and [6,7,13]. Telecom hits rose from 45.57 to 46.30 and then 46.65 in the first two steps. Banking results stayed unchanged in step two. In step three, shopping hits rose from 11.66 to 12.00 and Brier loss fell from 0.171576 to 0.170896. The uncorrected shopping model scored 13.00 hits. Improving on each parent does not guarantee beating the original model.

## Transfer checks after freezing

All paths were registered after search and before loading transfer tasks. Each task received only a frozen combination of three candidates and refitted its local parameters. The table compares the original predictions with the two final solutions, averaged over seven starting points. Lower Brier loss is better.

| Development task | Records | Original hits / Brier | [1,6,7] | [6,7,13] |
|---|---:|---:|---:|---:|
| Email conversion | 13,226 | 17 / 0.008033 | Same as original | Same as original |
| Orange churn | 1,163 | 5 / 0.030753 | Same as original | Same as original |
| Form D 2023 | 9,247 | 62.27 / 0.041150 | 59.51 / 0.041257 | 59.61 / 0.041254 |
| Form D 2024 | 9,275 | 81.04 / 0.038705 | 75.90 / 0.038870 | 75.90 / 0.038870 |
| Form D 2025 | 9,997 | 81.56 / 0.037987 | Same as original | Same as original |

Both final solutions reverted to the original predictions at all seven starts for email, Orange and 2025 filings. All runs for 2023 and 2024 filings applied corrections and regressed on both metrics. Lookup counts estimate only feature computation and cannot be converted into end-to-end latency or cost.

- Hillstrom uses only the original training and validation partitions. Orange uses the first ten principal components from the original training half and regroups the samples. The loader verifies the complete files. Both datasets support historical classification research only. They establish neither incremental outreach effects nor profit or commercial usage rights. See EMAIL_TRIAL.md and RETENTION_TRIAL.md in PERFIT-Bench. No customer details, lists or models were released.
- Form D covers only the 2023–2025 development years. Historical training and evaluation use separate issuers. For each of the first 39 weeks of each year, the top 10% contribute expected hits for amendments within 90 days. The first four half-year periods fit bins and category frequencies, the next two tune parameters, and the last two fit and screen corrections, respectively. Training outcomes had matured before the evaluation year. Historical holdouts were kept out of selection and acceptance.
- NOX recomputes feature selection, predictions and inheritance decisions on the same host. This development replay provides no evidence from an independent acceptance service, a production database or live traffic.

## Local reproduction

Use the existing local PERFIT-Bench data, a virtual environment with NumPy, release builds of LLM-KEE's kee-synthesize and kee-portfolio, and the output directory from the [update experiment](UPDATE_TRIAL.md). Run `bash scripts/check-update.sh` first to obtain that directory. Then run the following commands from CTOLoopRust, substituting the actual paths.

```bash
bash scripts/check-features.sh target/update.XXXXXXXX
```

The script builds three Rust programs offline and writes events.jsonl and report.json in a new subdirectory of target/features. The checker verifies sources, binary digests, registration order, combination replacements, per-step metrics and transfer conclusions. The digests pin the regression samples for this round. They provide no external timestamp or independent attestation.
