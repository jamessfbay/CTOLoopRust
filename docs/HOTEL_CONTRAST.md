# Hotel generator contrast

**Hold.** Contrast tied legacy on hits in all 12 exposed cases. It changed 1,918 of
14,102 scores, four booking weights and **two of 1,391 review slots**. Pooled Brier
fell by 0.000004390, with one case regression and zero strict joint wins. Neither new
operation reached an executed program. No promotion or independent acceptance.

| Step | Hits, both arms | Legacy Brier | Contrast Brier | Changed generators / programs / queues | Units per arm |
|---|---:|---:|---:|---:|---:|
| G1 | 214 | 0.172873684 | 0.172873684 | 2 / 0 / 0 | 196,655,304 |
| G2 | 224.5 | 0.165550821 | 0.165539639 | 2 / 2 / 2 | 266,304,708 |
| G3 | 121.916666 | 0.185863474 | 0.185863474 | 0 / 0 / 0 | 326,772,016 |
| Pooled | 560.416666 | 0.173049745154 | 0.173045355352 | 4 / 2 / 2 | 789,732,028 |

Each arm produced 360 distinct two-window prediction pairs summed within cases. Early
/ late counts were 360 / 360 for legacy and 359 / 360 for contrast. Both had 12
eligible practice edits. Legacy selected nine and contrast ten. No City case had an
eligible edit.

Of 144 contrast outputs absent from the corresponding legacy banks, 71 passed
screening. Two qualified and both entered G1 Resort generators. The downstream
contests discarded both. In G2 Resort, legacy executed a crossover using IDs 4 and 3.
Contrast selected IDs 4 and 1 and executed only the shared ID 4. One slot moved in
January and one in May 2017. January Brier rose by 0.000014240 and May Brier fell by
0.000117199. The difference came from dropping the legacy edit. Ten of twelve programs
still matched.

The common frozen control scored 554.416666 hits at Brier 0.172968102567. Both arms
gained six hits with higher loss. The separate inherited FIXED reference reproduced
559.416666 hits at 0.173050813040. Its inherited starts differ from the reset legacy
arm.

## Design

Both arms use [hotel learning](HOTEL_LEARNING.md) FIXED on City and Resort, with two
challengers per stage, hits first, low IDs first and the standard veto. **Both reset
to six zeros for each case.** Four historical starts inherited nonzero IDs. The reset
avoids reinterpreting IDs 2 and 3 and measures a single revision at each date. It
cannot establish cumulative learning.

Only generation varies. Rust contrast replaces IDs 2 and 3 with conditional fits that
also change shrinkage and rate. IDs 0, 1 and 4 stay identical. NOX checks every
contrast generation. The existing revision, shortlist, duel, confirmation, veto and
local fit checks apply.

Both arms measure 30 single-stage seeds on each of two settled practice windows. Each
screens 12 of 24 alternatives and may edit up to two stages. Both start and offspring
contest six singles and eight crossovers on both windows. Each arm pays for shared
fits and 52 candidates per case. Work counts training rows × 11 × distinct instruction
prefixes per batch. It excludes the separate historical replay, grading and
orchestration.

All six target months are masked together. The same chronological constructors and
settlement checks apply. The run freezes both arms and the historical predictions for
all 12 cases before grading. Each grade checks the query and both prediction locks. No
target grade enters selection. Hits use the top tenth of each booking-day bin, rounded
down, with fractional cutoff ties. Moved slots sum positive changes in per-booking
review weights. Brier pools integer squared errors over bookings × 10¹⁰.

Both arms used 377,888,896 acquisition, 385,810,524 review and 26,031,984 evaluation
units plus 624 candidates. All three proxies matched per case. Legacy discarded 598
candidates and contrast 597. These are logical counts, with no billing or runtime
claim.

## Local replay

Use the [hotel prerequisites](../README.md#offline-operations-and-hotel-trials),
sibling `LLM-KEE/target/release/kee-stage-contrast` and
`NOX/tools/operations/stage_contrast_review.py`. Run from CTOLoopRust. The first
invocation creates fresh receipts. The last two check the recorded run.

```sh
py=../PERFIT-Bench/.venv/bin/python
"$py" -IB tools/hotel_contrast.py
run=target/hotel-contrast.9zltb1mt
seal=9e1cc97a435c4cd665b59ee7e5e1f49d6ca822b1bfa9ea624161c0cf2c3baa29
"$py" -IB tools/hotel_contrast.py --verify "$run" --expect-seal "$seal"
"$py" -IB tools/test_hotel_contrast.py -v --verify "$run" --expect-seal "$seal"
```

`plan.json` pins the archive, Python version, sources and workers. The new freeze is
`88d80b01aba5ced5e4d5105657a934775db9d87c5804e22190478ac633b7c0d5`. Results SHA-256 is
`f2ca2381fcc22c7ace15a8f55ca547c4234f46f3b0f556f0fb98c12144f18f1c`. The runner
reconstructs the [historical freeze, results and
seal](HOTEL_LEARNING.md#reproduce-locally). The audit checks all 12 starting queries,
contests and grades against the [frozen controls](HOTEL_COMPARE.md).

Read-only replay matched all 38 files. All eight contrast tests and 29 historical
hotel tests passed. The offline Cargo run stopped at 32 supervisor tests denied
access to `/tmp` despite a checkout-local `TMPDIR`.
