# Which decisions benefit from a larger search budget?

**Prioritize more candidates for replenishment backtests.** Recheck email on fresh randomized data. Keep smaller baselines for retention and SEC. Report dollars, retention rates, hits and inventory costs separately. Only local candidate counts and training sample sizes increased. Paid limits stayed fixed. Additional LLM tokens were untested.

## Framework comparison first

Reuse frozen Qwen outputs, parents, six base candidates, shortlists and histories from the [three-update trial](POOLED_TRIAL.md). Compare within each year's 25%, 50%, 75% and 100% training paths. Prerank feasible combinations by model rank, historical votes and combination scores. Each budget takes a prefix of the same order. Require challengers to beat the original winner on cumulative hits and squared error across two practice periods. Rank qualifiers by hit gain then error reduction. Level 0 retains original screening only. Withhold annual labels until all predictions are locked before scoring 2023–2025.

| Challenge limit per round | Actual challenges across 12 groups | Million fitting units | Decisions changed vs level 1 | Joint wins vs parent program | Joint wins vs level 1 |
|---:|---:|---:|---:|---:|---:|
| 0 | 0 | 117.31 | 2 | 4 | 0 |
| 1 | 12 | 141.17 | 0 | 4 | 0 |
| 2 | 24 | 155.16 | 1 | 3 | 0 |
| 4 | 48 | 182.68 | 3 | 2 | 1 |
| 8 | 96 | 263.20 | 8 | 3 | 2 |
| 15 | 140 | 331.57 | 8 | 3 | 2 |

The maximum level had 8–14 valid combinations per group. Against level 1, 2 groups improved both metrics and 3 worsened both. On full data the three-year trajectory fell from 3/3 joint wins against the parent program to 0/3. Only single-step challenge counts varied. Subsequent rounds reused original history. Overlapping paths are dependent. Comparisons across budgets cannot demonstrate equal-budget recursive gains.

Estimate each budget independently. Sum training rows × distinct prefixes × 11 for diagnosis, practice including rejected candidates and annual parent-child fits. Each batch allows seven edits and one parent. This excludes model training, inference and review and measures neither wall time nor actual spend.

## Two real randomized cases

The assistant wrote rule templates. LLM-KEE's Rust program learns scores for seven binary conditions from training. Each score is the mean incremental signal difference between rows satisfying and failing the condition. Set it to zero for groups under 30 rows. Try all conditions first, then predefined subsets. Choose the list with the highest summed validation signal per budget, breaking ties by earlier order. Inference needs only features, integer weights and deterministic ties without further model calls.

Run 1, 4, 16 and 64 candidates separately for training fractions of 25%, 50% and 100%, holding validation, holdout and outreach rates fixed. Four orderings check sensitivity only. The table uses prespecified order 0 and full training. Freeze all weights and list digests before holdout scoring. NOX returned hold for all 96 settings. Development previously exposed these holdouts. Approximate individual 95% intervals lack multiple-comparison correction.

| Candidates | Incremental email spending per slot, USD | vs equal-size random, USD | Two-month retention gain, percentage points | vs equal-size random, percentage points |
|---:|---:|---:|---:|---:|
| 1 | 1.337 | +0.355 | 2.536 | +2.170 |
| 4 | 1.337 | +0.355 | 1.074 | +0.708 |
| 16 | 1.337 | +0.355 | 2.429 | +2.063 |
| 64 | 1.891 | +0.909 | 2.201 | +1.835 |

With 64 candidates and training increasing from 25% to 50% to 100%, incremental email spend was $0.995, $0.995 and $1.891. Retention changed by −1.977, −2.317 and +2.201 percentage points. Scaling was nonmonotonic. Median full-data Rust fitting and validation times across four orders rose from 20.57 to 38.85 ms for email and 7.87 to 10.12 ms for retention. These include startup and serialization, excluding loading, review and inference. Host load affects timing.

### Hillstrom email

Reuse PERFIT-Bench's profile-disjoint split of 37,358 training, 13,226 validation and 13,416 holdout participants with 1,341 slots. Select the menswear email theme without implying recipient gender. Each randomized arm has probability 1/3. Estimate incremental spending per slot as 3 × two-week spending × (theme assignment indicator − no-email assignment indicator). The other theme contributes zero.

64 candidates produced 39 distinct validation lists. In the chosen ranking below, indicators equal 1 when true and 0 otherwise.

```text
Priority = 63 × [historical spending ≥ $300]
         + 21 × [raw recency ≤ 6]
       + 18 × [newbie = 1]
       +  2 × [mens = 1]
```

Take the top 10%, breaking ties by email-tie-v1 row-number digest. Of these, 446 received the matching email and 448 received none. Estimated incremental spend versus no email was $1.891 per slot [0.178, 3.605], about $2,536.50 over 1,341 slots. Gains versus equal-size random selection were $0.909 [−0.738, 2.556] per slot and versus 1 rule $0.554 with paired interval [−0.500, 1.608]. Both comparisons allow losses. Estimate net contribution as incremental spending × gross margin − contact cost − additional computing cost. Margins and expenses are missing. No coupons or actual profit evidence.

### Orange Belgium outbound calls

Profile hashes split 11,896 people into 3,965 fitting, 1,983 validation and 5,948 holdout with 1,189 slots. Inputs indicate whether each of seven anonymous principal components is positive. Estimate two-month retention as weighted churn without assignment minus churn with assignment. Comparing 64 rules with 1 yielded −0.335 percentage points [−3.024, 2.354] paired. Assignment cannot guarantee contact. Local noncommercial research only. No lists or fitted models exported.

## UCI Online Retail replenishment simulation

Take 51 complete weeks from the first Online Retail II sheet starting 2009-12-07 and Online Retail starting 2010-12-06. Keep noncancelled positive-price, positive-quantity items with five-digit codes and optional letter suffixes. Select the top 100 by volume among items selling in at least 12 of the first 20 weeks. Select rules over 12 weeks and roll forward over the final 19. Select separately by year. The earlier year adds a historical check at the same retailer without establishing cross-retailer transfer.

Use sales as demand. Replenish immediately at week start, carry surplus and lose unmet demand without backorders. Start validation and testing separately at zero inventory. Round up mean sales over 2, 4, 8 or 12 weeks times a multiplier plus mean absolute deviation times a safety factor. Order the positive part of target minus stock. The grid contains 64 candidates. Charge 4 per missing unit and 1 per unit held at week end. Real inventories, unmet demand, lead times and unit costs are unavailable.

| Period | Cost with 1 rule | 4 rules | 16 rules | 64 rules | Reduction with 64 | Items saving cost |
|---|---:|---:|---:|---:|---:|---:|
| 2010 | 898,956 | 834,565 | 834,565 | 815,579 | 9.27% | 79/100 |
| 2011 | 793,616 | 713,112 | 704,170 | 702,101 | 11.53% | 83/100 |

Baseline replenishment uses the last four weeks' mean. The 64-rule searches chose 1.25 times the 4- and 12-week means respectively, rounded up. Shortfalls fell 25.00% and 24.18%, but inventory unit-weeks rose 59.16% and 41.77%. Removing the top-saving item still saved 77,906 and 83,943 simulated units. Reselecting with shortage penalty 2 reduced costs by only 0% and 2.98%. At 8, reductions reached 24.34% and 31.33%. Verify actual cost ratios and capacity before expanding search.

## Reproduction

Run `bash scripts/check-budget-cases.sh` in CTOLoopRust for both randomized cases and both replenishment years offline. Prepare the [pooled trial](POOLED_TRIAL.md) and pass its output directory as the sole argument to replay SEC first. Use verified sibling data and PERFIT-Bench's virtual environment. Each trial saves its plan, frozen digest and scores under target, with timings separate. No network, customer contact, ordering or production activity.

Frozen digests vary with build artifacts.

| Comparison | SHA-256 |
|---|---|
| SEC | 501a17cd3b98302c53ffcc82e0742e8978224a7654298b6f11ba05d2523739e7 |
| Randomized cases | 00ef19a9b016dbb37636eaab1768b34a48e5ab57658cd358d0ce28e0f8ae554d |
| 2010 replenishment | e075b2a6263a4568be0160bd5cf2adb7ac67fdda664a8abe51b02e99218acb65 |
| 2011 replenishment | 2451d4c59274cb9fa3a0dc2a67bd0202828b557ed69a0d341552a6cd9673e25d |
