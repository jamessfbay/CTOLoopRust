# Archived study — Does model screening improve the stage editor?

> **Historical evidence only.** The methods, recommendations and receipt
> hashes below describe the retired experiment. The current tools do not
> use small language models or their scores. See the
> [offline trial instructions](../README.md#offline-operations-and-hotel-trials).

**Fixed top-one screening led this comparison.** It produced
the highest expected hits and lowest Brier loss on this replay. The advantage
over Qwen top two disappeared on hits with a different tie break. No change
is approved for production. Independent acceptance remains 0/3.

## What was tested

Replay the [stage editor](STAGE_EDITOR.md) separately for City Hotel and
Resort Hotel using same-property feedback. October 2016, January 2017 and
April 2017 cover 7,554 previously exposed bookings. All three target months
are excluded from search, training and history. Each arm gets the same 745
review slots, the top tenth rounded down within each date bin. Fractional
ties give expected cancellations identified. These are retrospective
classification results with no measured incremental revenue.

The frozen baseline runs the heuristic learner with no generator rewrite.
Full search runs the Rust revision rule after scoring all 30 single edits
on both practice windows. The eight remaining arms run the same revision
and execution logic. First score all 30 edits on the early window. In each
of six stages always measure the incumbent again, plus either one or two
of the other four edits on the late window. The first round uses full
search for all updating arms. Later rounds inherit the previous generator
in each branch. The selection budgets apply to acquisition only. Target
practice always evaluates six singles and eight crossovers in both windows.

- Fixed ranks candidates by the sum of their early hit and calibration ranks.
- Ridge fits a 12-coefficient linear model with unit L2 penalty, including
  the intercept, from earlier observed comparisons. The label is eligibility
  for replacement before the two-change cap. Features are early ranks,
  signs against the incumbent, stage and operation identity. Training counts
  are 48 in round two and 60 or 72 in round three. This is a small tabular
  predictor. It is not a second language model.
- Qwen3-1.7B-Q8_0 ranks five edits and the unchanged program using their
  early ranks. Pool logits over six cyclic letter rotations. Restore edit
  identities, then omit the unchanged program and incumbent from the contest.
- Blend adds ridge and Qwen ordinal ranks with equal weight. Break ties by
  lower operation index across all four methods.

Lock both properties' selections before late practice. Only measured edits
become training observations. Unmeasured slots have exactly zero delta
against the incumbent in the Rust revision call and remain absent from
ridge training. Hash all target predictions before scoring. The checker
replays practice and target fits with NOX and ridge with NumPy. It reuses
the recorded logits and does not independently authenticate Qwen inference.

## Three rounds including cold start

Hit gain and Brier reduction are relative to the frozen baseline. Higher
is better in both columns. Work includes source acquisition, diagnosis,
target practice and evaluation. Savings use full search as the denominator.

| Method | Expected hits | Hit gain | Mean Brier reduction | Fitting units | Saved |
|---|---:|---:|---:|---:|---:|
| Frozen | 286.92 | 0 | 0 | 100,561,692 | — |
| Full | 289.92 | +3 | +0.000018548 | 285,494,418 | 0% |
| Fixed 1 | 294.92 | +8 | +0.000115449 | 245,307,645 | 14.08% |
| Ridge 1 | 287.92 | +1 | +0.000042465 | 245,307,645 | 14.08% |
| Qwen 1 | 287.92 | +1 | +0.000042465 | 245,307,645 | 14.08% |
| Blend 1 | 287.92 | +1 | +0.000042465 | 245,307,645 | 14.08% |
| Fixed 2 | 289.92 | +3 | +0.000020949 | 259,868,070 | 8.98% |
| Ridge 2 | 284.92 | −2 | −0.000041515 | 259,868,070 | 8.98% |
| Qwen 2 | 292.92 | +6 | +0.000102527 | 259,868,070 | 8.98% |
| Blend 2 | 287.92 | +1 | +0.000042465 | 259,868,070 | 8.98% |

All differences in hits and Brier loss came from Resort bookings in January
and April. Fixed 1 gained five then three expected hits. Full search gained
five then lost two. Fixed 1 reproduced the full editor's predictions in
three of four post-warmup groups. It avoided the April loss despite differing
from the full rule in two groups. Matching full search is a weak business
objective. The ridge label rewards a local practice improvement and does
not directly measure the selected program's future utility.

In a post hoc stress test, nine of 24 fixed top-one decisions tied at the
cutoff on the original path. Preferring lower index or better hit rank
gave +8 hits. Higher index or better calibration rank gave +6 and a mean
Brier reduction of 0.000104929. This is a small, dependent set of
comparisons. It does not establish a general advantage for any method.

## Costs

Fitting units count training rows × 11 fields × distinct program prefixes
per batch. They exclude screening and Qwen inference. Acquisition alone
fell 21.73% for top one or 13.86% for top two when including the first
round. Excluding warmup gives 28.29% and 18.04%, respectively. The same
candidate budget yielded identical fitting work across selectors.

One shared CPU Qwen readout took 298.22 seconds for 144 prompts and 7,200
input tokens on this host. This cost applies to a standalone Qwen or blend
run. The cross-arm replay reused identical work within each case. Its total
runtime cannot be read as the sum of independent arm runtimes.

Median wall seconds for three separate uncached replays were 2.993 frozen,
7.939 full, 7.078 fixed 1 and 7.038 ridge 1. Fixed 1 saved 10.85% against
full but used about 2.37 times the frozen runtime. Timings rotate execution
order and include Rust fitting, process startup, selection and scoring the
masked inputs. Data loading, the NOX fit cross-check and final grading are
excluded. The Qwen batch was timed separately. No production latency or
monetary cost is inferred.

## Historical receipt hashes

Readout freeze `7561c87a2ef3a79598bc030e5b853af74146398f841959bb98b9fa784eb0a016`.
Trial freeze `378f8217def3762c8335c9e51c7954c6d03ae64c6196e9b67901e133c8608c5d`.
Timing and tie stress tests are outside both freezes. No external holdout,
production database, release or live traffic was used.
