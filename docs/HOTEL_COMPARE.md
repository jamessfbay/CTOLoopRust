# Archived study — Five-way hotel development replay

> **Historical evidence only.** The methods, recommendations and receipt
> hashes below describe the retired experiment. The current tools do not
> use small language models or their scores. See the
> [offline trial instructions](../README.md#offline-operations-and-hotel-trials).

The comparison policy and real controls are frozen. **No real Qwen3-4B
readouts were available.** Only the control rows below are measured model
results. The other three arms have been exercised with test doubles.

This extends [the routing trial](ROUTE_TRIAL.md) on the same development
bookings. Both panels share historical data and prior analyses. They cannot
establish independent replication, production readiness or a release decision.

## Frozen decision policy

The primary arms run in the following order. Top two means two challengers
in addition to the remeasured incumbent at each of six generator stages.

1. `qwen2` uses the pinned Qwen3-1.7B-Q8_0 top two.
2. `qwen4_top2` uses the supplied Qwen3-4B top two.
3. `replace` first takes the 1.7B top two. When the fixed early leader is
   absent from that pair, request 4B for that stage and **replace the entire
   pair** with its top two. Otherwise keep both initial choices.
4. `fallback4` is the 4B + RSI + HL arm. Use the existing two-phase Rust
   fallback. If any challenger strictly beats the incumbent on both early
   metrics, use fixed top one. Otherwise request 4B top two. Equality on
   either metric fails the joint improvement test.
5. `fixed2` takes two early leaders without a language model or ridge.

The remaining arms are `fixed1`, `fallback` (the identical stall policy
using 1.7B), and `frozen` (original generator throughout). Controls-only mode
runs primary arms 1 and 5 plus these three controls. None uses ridge.

Start each panel with six zeros per hotel and arm. In round one every
updating arm measures all four challengers at each stage with zero prompts.
Thereafter inherit the previous generator separately by arm and hotel.
At each stage fixed ranking sums the counts of strictly lower scores on
each early metric among all five edits. Qwen ranking uses descending pooled
logits. Rust excludes the incumbent from picks and resolves ties by lower
edit index. The unchanged prompt option is discarded after pooling.

Both hotels' plans go to disk before either receives late practice feedback
for the round. The plan records each requested stage per model, including
the initial pair and fixed leader for replacement. Only requested language
scores enter a decision. For the rectangular Rust screen request, unused
rows contain zeros and their picks are discarded. Rust fallback asks for its
stage list before receiving exactly those rows.

The existing screen observer measures only the incumbent and selected
challengers on the late window. Missing feedback remains null in receipts.
For Rust Revise an unmeasured edit duplicates its incumbent's scores, so
it cannot improve. Revision can change up to two stages. The common stage
editor contest applies the same generation, review, confirmation and veto
to every rule. Each direct parent also predicts the same target. Both
panels' predictions are locked before any target is graded.

## Panels and scoring

| Panel | Diagnosis | Practice | Target | Bookings | Slots |
|---|---|---|---|---:|---:|
| old | Mar–Apr 2016 | May–Jun 2016 | Oct 2016 | 2,371 | 233 |
| old | Jun–Jul 2016 | Aug–Sep 2016 | Jan 2017 | 3,317 | 328 |
| old | Aug–Sep 2016 | Nov–Dec 2016 | Apr 2017 | 1,866 | 184 |
| extra | Apr–May 2016 | Jun–Jul 2016 | Feb 2017 | 2,883 | 285 |
| extra | Jun–Jul 2016 | Aug–Sep 2016 | May 2017 | 2,219 | 219 |
| extra | Aug–Sep 2016 | Nov–Dec 2016 | Jun 2017 | 1,446 | 142 |

Use the original Hotel and additional Panel constructors. Fitting has a
four-month minimum lag and checks actual settlement. The old panel excludes
its three targets and the extra panel excludes all six targets from fitting,
diagnosis and practice. Case order is City then Resort in each round.

For each hotel and month, take the highest predicted tenth (rounded down)
in each booking-day bin (1–7, 8–14, 15–21, remainder). Allocate fractional
credit at ties. The grader truncates the total to microhits once per case.
These are expected cancellations identified for review, with no estimate
of saved bookings or revenue. Hit deltas subtract Frozen. Divide summed
squared integer errors by ten billion times the number of bookings to get
Brier loss. Reduction subtracts the arm's loss from Frozen's loss. Pool
numerators and bookings across cases. A direct win requires more hits and
lower error than the immediate parent on that hotel-month. A loss requires
both to worsen. Mixed or tied comparisons count toward neither.

Work sums the last column of acquisition costs, review raw costs and
target evaluation costs, as in `tests/report_route.py`. Each fit charges
training rows × eleven fields × distinct instruction prefixes. Exclude
extra parent diagnostics, language inference and scoring overhead. Demand
counts six prompts per requested stage per model, even for cached readouts.
These counts do not measure latency or the cost of generating dense inputs.

## Local controls

All 12 case comparisons matched the pinned runs for every control, including
plans, feedback masks, costs, child receipts, parent locks and both grades.
All 4B prompt counts here are zero. Positive Brier reductions favor the arm.

| Panel | Arm | Hits | Δ hits | Brier reduction | 1.7B prompts | Work | Wins / losses |
|---|---|---:|---:|---:|---:|---:|---:|
| old | qwen2 | 292.916666 | +6 | +0.000102527 | 144 | 259,868,070 | 1 / 1 |
| old | fixed2 | 289.916666 | +3 | +0.000020949 | 0 | 259,868,070 | 1 / 1 |
| old | fixed1 | 294.916666 | +8 | +0.000115449 | 0 | 245,307,645 | 1 / 0 |
| old | fallback | 294.916666 | +8 | +0.000115449 | 72 | 253,764,676 | 1 / 0 |
| old | frozen | 286.916666 | 0 | 0 | 0 | 100,561,692 | 0 / 0 |
| extra | qwen2 | 267.500000 | 0 | −0.000048419 | 144 | 272,689,384 | 0 / 0 |
| extra | fixed2 | 267.500000 | 0 | −0.000207430 | 0 | 272,689,384 | 0 / 1 |
| extra | fixed1 | 268.500000 | +1 | −0.000271193 | 0 | 258,128,959 | 0 / 1 |
| extra | fallback | 270.000000 | +2.5 | −0.000174911 | 90 | 267,755,697 | 0 / 0 |
| extra | frozen | 267.500000 | 0 | 0 | 0 | 105,359,562 | 0 / 0 |
| combined | qwen2 | 560.416666 | +6 | +0.000032438 | 288 | 532,557,454 | 1 / 1 |
| combined | fixed2 | 557.416666 | +3 | −0.000085094 | 0 | 532,557,454 | 1 / 2 |
| combined | fixed1 | 563.416666 | +9 | −0.000064081 | 0 | 503,436,604 | 1 / 1 |
| combined | fallback | 564.916666 | +10.5 | −0.000019374 | 162 | 521,520,373 | 1 / 0 |
| combined | frozen | 554.416666 | 0 | 0 | 0 | 205,921,254 | 0 / 0 |

There were 14,102 bookings and 1,391 review slots. Frozen Brier was
0.172968103. The top-two 1.7B arm gained hits only on the old panel.
Every updating control had higher Brier loss on the extra panel.

## Historical controls and test doubles

The reference controls were recorded in `target/hotel-controls.b8qjlmfl`.
The former supplied-score interface expected 144 rows per panel, six
rotations per stage. The prompt files shared SHA-256
`85fdd6c944e94499c4f48484a249378cc00127acb1a3928e8c767e148318068d`.
The study did not establish the provenance of supplied scores.

### Receipt format and anchors

`plan.json` records policy, arm order, runtime, input hashes and source
fingerprints. Each panel's raw supplied bytes are copied once. The panel
plans use round indices 0–2 and cases use indices 0–5. Each case commits
to the plan for that hotel, months, query population, feedback, work,
chosen generator, contest receipts and parent and child prediction hashes.
`freeze.json` is the SHA-256 of the canonical map from all pre-grade file
names to byte hashes. The grader checks the query and both prediction
hashes before scoring. In `results.json`, grades are ordered parent then
child. Read `summary.panels.old.rounds`, `summary.panels.extra.rounds`,
each panel's `total` and `summary.combined` in the listed `arms` order.

The earlier route freezes exclude grades. The comparison separately pins
both prior results files and rechecks the route seals and all control
grades. The new `seal.json` covers every other file including results.
Hashes use SHA-256 and canonical JSON uses sorted keys and compact separators.
Verification checks the manifest, reruns from the pinned sources and raw
snapshots, and compares every file byte for byte without writing to the run.
Retain the expected seal separately to detect substitution of an entire
run. These are same-host reproducibility checks, without a signature or
independent attestation.

| Reference | SHA-256 |
|---|---|
| Old panel freeze | `7561c87a2ef3a79598bc030e5b853af74146398f841959bb98b9fa784eb0a016` |
| Extra panel freeze | `21d0d8402ed791e2c3b8a8ce5f16d9257615e1005b0433919a9643ecf943cd3d` |
| Old route freeze | `74717c1619b49b7ffd83c4c5671adda112ba4516209f72d6e30e31c400fedfea` |
| Extra route freeze | `fea602bd82a938f5a83d9315c0a6497a1cb66f9e1ae89c72a61fba503ae20f4a` |
| Old route results file | `3147b743916d82b9a5fb9f0a7b21265119ef11af48d2fc429e5d8f41915f9a5d` |
| Extra route results file | `1f52e06f64eb7a257f33e48bc72edbd79c56d11dda4bddea8cf9ba478101a879` |
| Comparison policy | `b8ca32c366728025687d921a44345ee7f1b3771dbe7c5fd5f00fc18bc0d1402a` |
| Comparison tool | `a4fddb6bf2f06332effa40c7604cb8b7cfe8a6b576226bb6e7df05b789525b8f` |
| Controls prediction freeze | `5df42fb061fb686bcae874f4f9a43bbe4fbf20a1e7913312c62802781ab400d3` |
| Controls results file | `d3d97e3601bb20c7ce662bce3ac6685d3b9af8e55fb476c0959750c0413ec6d9` |
| Controls final seal | `12d8fef7a5bcaa6a23fc3f21a25b7453e91d69173d7c71887602b11dd52e6a45` |

### Test fixture verification only

The local **TEST DOUBLES ONLY** run in
`target/hotel-TEST-DOUBLES._gvbfqn7` used identical synthetic inputs for
both panels. Its prediction freeze is
`d9d428ae561fdca5b1bbec7ad17679bf039e1c5adf17fadb912c36aae397c0b0`.
The fixture supplied no evidence of 4B quality. Its seal was
`55915e411f77ff18a390a5c2f33d720d2e7b4746a65d5f608e1937b0b47c6104`.
