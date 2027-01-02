# Archived study — On-demand Qwen3-4B hotel comparison

> **Historical evidence only.** The methods, recommendations and receipt
> hashes below describe the retired experiment. The current tools do not
> use small language models or their scores. See the
> [offline trial instructions](../README.md#offline-operations-and-hotel-trials).

The offline run in `target/hotel-qwen4.u88egb4u/` measured four controls
on 14,102 bookings with 1,391 review slots. It made **zero model calls**.
The optional `fallback4` arm has no measured quality, throughput or latency
result. Its first demand requires 48 prompts on old and 60 on extra.
The complete weighted run requires **162–174 prompts** under the assumptions
below.

## Measured controls

| Panel | Arm | Hits | Δ hits vs frozen | Brier loss | Work | Parent wins / losses |
|---|---|---:|---:|---:|---:|---:|
| old | frozen | 286.916666 | 0 | 0.168000147339 | 100,561,692 | 0 / 0 |
| old | fixed1 | 294.916666 | +8 | 0.167884698660 | 245,307,645 | 1 / 0 |
| old | fixed2 | 289.916666 | +3 | 0.167979198128 | 259,868,070 | 1 / 1 |
| old | fixed_stall | 294.916666 | +8 | 0.167884698660 | 253,764,676 | 1 / 0 |
| extra | frozen | 267.500000 | 0 | 0.178699308095 | 105,359,562 | 0 / 0 |
| extra | fixed1 | 268.500000 | +1 | 0.178970500802 | 258,128,959 | 0 / 1 |
| extra | fixed2 | 267.500000 | 0 | 0.178906737725 | 272,689,384 | 0 / 1 |
| extra | fixed_stall | 268.500000 | +1 | 0.178970533286 | 267,755,697 | 0 / 1 |
| combined | frozen | 554.416666 | 0 | 0.172968102567 | 205,921,254 | 0 / 0 |
| combined | fixed1 | 563.416666 | +9 | 0.173032183586 | 503,436,604 | 1 / 1 |
| combined | fixed2 | 557.416666 | +3 | 0.173053196801 | 532,557,454 | 1 / 2 |
| combined | fixed_stall | 563.416666 | +9 | 0.173032198669 | 521,520,373 | 1 / 1 |

Both fixed1 and fixed_stall gained nine hits over frozen. Frozen had
the lowest combined Brier loss. The extra panel reversed the old panel's
Brier improvements. The panels share historical data and have been studied
before. These development results cannot establish independent replication,
business value or production readiness.

The old panel covers October 2016, January and April 2017 (7,554 bookings,
745 slots). The extra panel covers February, May and June 2017 (6,548
bookings, 646 slots). Each round runs City then Resort. The original
`Hotel` and `Panel` constructors preserve their maturity checks, training
exclusions and unlabeled target queries.

Hits count cancellations captured in the top tenth of each booking-day bin
with fractional tie credit and case-level microhit truncation. Brier loss
divides summed integer squared error by bookings times 10¹⁰. A parent win
requires more hits and lower error than the same arm's immediate parent
on that hotel-month. Losses require both to worsen. Work sums acquisition,
raw contest review and evaluation costs using the shared reporter. It
excludes parent diagnostics, the full late diagnostic, model inference
and grading. It is a fit-work count, with no conversion to elapsed time.

## Routing and feedback

Each arm starts with six zero edits independently per panel and hotel.
Frozen keeps that rule. Every updating arm measures all four challengers
per stage in round one, with no prompts. Later rounds inherit only that
arm's own previous rule for that hotel.

* `fixed1` and `fixed2` take one or two early leaders from fixed-mode
  `kee-screen`. Rank is the sum of the counts of strictly lower scores
  across the two metrics. Lower edit IDs win ties.
* `fixed_stall` asks `kee-route` for fallback demand and uses fixed2 on
  those stages, fixed1 elsewhere. It matches the challenger budget for
  a given stall pattern. Different inherited rules can change future
  demand and fit work.
* `fallback4` asks the same worker with its own early scores and current
  parent. A stage stalls exactly when no challenger beats the incumbent
  strictly on **both** metrics. Equality on either metric fails that
  challenger's test. Only stalled stages receive model scores.

Both hotels' asks are recorded before inference. A nonempty panel-round
runs one process with one line per rotation, in hotel, stage, rotation
order. Empty batches skip the runner. Each demanded stage uses all six
rotations, even for repeated strings. The shared balanced pool maps each
letter back to its option and averages its six logits. Discard the unchanged
option, then return exactly one five-value row per requested stage to
`kee-route` in request order. The second call must reproduce the demand.
It selects two nonincumbent edits by descending logit at stalls and the
fixed leader elsewhere. No dense inference, learned ranker, external
scores or other model enters this experiment.

The joint selection file precedes any late observation for either hotel.
`hotel_compare.lock_case` rechecks early evidence, observes the incumbent
and selected edits, and applies the shared screen revision and editor
contest. Missing late evidence remains null and is treated as identical
to the incumbent for revision. At most two stages change. Both panels'
parent and child prediction hashes are frozen before `hotel_compare.grade`
checks the queries and scores. `hotel_compare.report` pools the grades.

## Pre-inference demand

Stage IDs are zero-based. Round one costs zero prompts. The first demand
comes from round two using the real cold child. The last column includes
all three rounds, with six prompts per stage.

| Panel | Hotel | Round 2 stages | First prompts | Round 3 stages | All prompts |
|---|---|---|---:|---|---:|
| old | City | 0, 1, 2, 3 | 24 | 0, 3, 4 | 42 |
| old | Resort | 0, 1, 2, 5 | 24 | [3] or [1, 3] | 30–36 |
| extra | City | 0, 1, 2, 3 | 24 | 0, 3, 4 | 42 |
| extra | Resort | 0, 1, 2, 3, 4, 5 | 36 | [0, 2] or [0, 1, 2] | 48–54 |

Old totals 72–78 and extra totals 90–96. Together the first demands
cost 108 prompts and the remaining demands cost 54–66. These counts
describe possible model calls. All measured control prompt counts are zero.

After the prediction freeze, fresh lanes remeasure full round-two late
practice evidence. The diagnostic checks overlap with actual observations.
It enumerates each unordered pair among four challengers independently
at every stall and keeps fixed1 elsewhere. This gives 1,296 combinations
for each four-stall case and 46,656 for the six-stall case. The reference
revision masks all other challengers and counts each reachable child.
The Rust worker checks one witness per distinct child. The diagnostic
asks the router for round-three demand under each such child. It never
feeds full evidence back to an arm.

Bounds assume per-option measurements are invariant to batch composition
and allow any pair independently. Shared prompts and a deterministic
model can constrain combinations further. The counts carry no probability
or accuracy estimate.

## Retired weighted protocol

The proposed weighted run specified Qwen3-4B-Q8_0, width 2560, letter
IDs 32 through 37 and executable SHA-256
`1d58394fb3d7781c980f12095a357bf95e5d9f53d9412b82ed9184f050ef031f`.
The controls below needed no weighted run. The 4B entry point has been
retired, including on-demand inference.

## Inputs and receipts

Only the following two files per old output directory are read. Both
`prompts.json` files have SHA-256
`85fdd6c944e94499c4f48484a249378cc00127acb1a3928e8c767e148318068d`.
The tool regenerates all 144 prompt frames per panel and checks equality.
Early blocks are recomputed from the verified booking archive before use.

| Directory | SHA-256 of early.json |
|---|---|
| `target/screen-qwen.sqpkbp5d` | `922a09d37cfe548994caacefd7d89e1b4655556878af845e8d36ee17af48fe9d` |
| `target/route-panel.prpilkbb` | `378eba882e0d6e88b702c6e7cbff6fdd37dec6dca0f6008ab4746a712f959fd6` |

* `plan.json` binds the mode, input hashes, runtime, source and worker
  fingerprints and optional provenance.
* Weighted rounds 2 and 3 record `*-ask.json` with frames, demand, indices
  and stdin digest. Nonempty requests also retain exact `*-stdout.jsonl`.
  `*-selection.json` records both hotels' plans, including pooled readouts
  when used. Cases 0–5 record the selection digest, feedback, work,
  contest, query and prediction locks.
* `freeze.json` commits to the pre-grade filename-to-SHA-256 map.
  `*-diagnostic.json` records the separate full evidence and reachable
  rules. `results.json` contains grades in parent-child order, round and
  panel summaries, combined totals and prompt bounds.
* `seal.json` covers every other file. Keep its digest independently.
  Replay recomputes the decisions and grades and compares every receipt
  byte. This supports local reproducibility without a signature or an
  independent attestation of model execution.

| Reference run | SHA-256 |
|---|---|
| Tool | `5d066d6c45587cee92b0f9918d9f06d8fc7b2b2471d9a983dc35c7d744a00366` |
| Prediction freeze | `d89cbf8a245db0f14971ca12f5afb54b5114172e7760266fd421be3d3b93efb9` |
| Results file | `7262e8a413e46cf843adf02a680fa741082aa4c5dcc76d1e2380403dc4529ba4` |
| Final seal | `4fe8199f159b7cde514a21d008f1a7a7abedb9954a74b2868b02923b30b91bdb` |
