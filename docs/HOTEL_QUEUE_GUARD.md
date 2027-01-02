# Hotel queue guard replay

**Hold.** The guard reproduced the previous exploratory gain of **one hit**
over the matched inherited parent. It finished **4.5 hits behind FIXED**.
Only June 2017 Resort changed, moving eight review slots across 16 bookings
and changing 17 scores. The 12 outcomes were previously seen. These panels
share practice history and cannot establish held-out generalization. No
promotion, accepted generation or default change follows from this result.

## Reproduce locally

Run from the checkout with the historical PERFIT-Bench environment, exposed
booking archive and sibling workers used by [hotel learning](HOTEL_LEARNING.md).
The additional dependencies are the prebuilt
`../LLM-KEE/target/release/kee-queue-guard`, its Rust source and
`../NOX/tools/operations/stage_contrast_review.py`. No network or model
inference is needed.

```sh
py=../PERFIT-Bench/.venv/bin/python
"$py" -IB tools/hotel_queue_guard.py
"$py" -IB tools/test_hotel_queue_guard.py -v
```

The replay reads `target/hotel-learning.g2afcn78` in place. It prints the
pregrade digest and then one JSON report with per-case decisions, costs,
checksums and pooled metrics. The focused tests include two complete runs.
The historical plan pins the Python version, historical sources and workers.
The loader verifies the archive hash. The replay checks the manifest against
`hotel_contrast.ANCHORS`, validates the freeze and practice-bank links, and
checks for input drift before and after grading. It fingerprints the new
worker, Rust source, NOX check and replay code separately.

| Check | SHA-256 |
|---|---|
| Historical seal | `65b4d1dc2fded4c731ab7d36de1fc88caedcdc7926b859dea1e9675e24cee006` |
| Pregrade predictions | `1675ffefc9c44489a4b61545d69be2ce8b2cab6d39373bceabf478c5ac561e2a` |
| Rust worker used here | `bfe57b7e025cc5091936a94eb0b15d525fa7aa22de84a01d22cee9ed82fe2323` |

## Observations

The population contains 14,102 bookings and 1,391 weekly review slots.
Each arm uses its own queue. Brier is mean squared error on probabilities.
Signed residual is mean predicted cancellation probability minus observed
cancellation rate. The queue columns weight each booking by its exact share
of a slot and divide by total slots. Full-population columns weight each
booking equally. The grader truncates fractional hits to microhits once
per case.

| Arm | Hits | Full Brier | Queue Brier | Full residual | Queue residual |
|---|---:|---:|---:|---:|---:|
| Matched parent | 553.916666 | 0.172867676 | 0.238342877 | −0.022429492 | +0.004414035 |
| Guard | 554.916666 | 0.172866982 | 0.238568328 | −0.022429422 | +0.003679629 |
| Separate inherited FIXED | 559.416666 | 0.173050813 | 0.239967200 | −0.023655774 | +0.000441052 |

Against the parent, full Brier fell by 0.000000694 while queue Brier rose
by 0.000225451. The queue residual moved closer to zero. Membership changed,
so these differences combine selection and score changes. They do not
establish a calibration improvement. An earlier diagnostic resetting both
[contrast arms](HOTEL_CONTRAST.md) to zero did not reproduce the hit gain.

## Frozen procedure

1. Mask all six target months together with `hotel_compare.masked`. Visit
   G1 through G3 in old City, old Resort, extra City, extra Resort order.
   Use each sealed start and parent rule. Only measured practice windows
   2 and 3 supply selection feedback. No historical result grades enter
   selection.
2. Consider all five IDs per stage in stage-major order. Protect stages
   positive on both metrics in both windows. Require strict improvement
   on both sums and no late loss against the starting ID. Enumerate start,
   legal singles and two-edit combinations on distinct stages. Sort stably
   by descending summed microhit gain then error reduction against start.
   Prepend parent and start and keep the first occurrence of each rule.
3. For every rule, take six bank seeds at indices `5*i + rule[i]`. Ask
   NOX for eight crosses with descending support 5 through 0 and empty
   memory. Greedily keep rules while distinct crosses plus retained rules
   stay at most 28 and practice fit work fits the two historical reviews.
   Keep both anchors. Batch distinct crosses in digest insertion order
   in chunks of eight, plus one standalone unedited reference per window.
4. Reuse measured singles. Keep three by early error reduction then hits,
   restoring stage order. Replay the contest and veto, checking both
   anchor reviews. A veto executes the unedited learner with zero gains.
   Require both sums to beat the executed parent strictly and be positive
   against the unedited learner, with neither late metric worse than the
   parent. Choose the highest actual summed hits then error reduction,
   retaining the first tie. Default to the parent.
5. For a challenger, refit both executed programs together on each practice
   window. Project the scores and require both summed gains against parent
   to be strictly positive with neither late delta negative. Otherwise
   fall back to parent. Both G2 Resort challenges failed on error. G3
   extra Resort passed. Nine cases had no challenge.
6. Apply the same projection to unlabeled target scores after fallback.
   Check parent and FIXED prediction locks. Freeze the ordered list of
   `[generation, panel, hotel, month, query_digest, parent_scores, projected_scores, passed]`.
   Only a failed projection sets `passed` false. Require the prior digest
   before loading sealed grades and grading all arms. Recheck labeled
   query identities and both historical control grades.

### Projection

The worker receives only integer parent scores, child scores and sorted
weekly IDs. Each week has at least ten rows and `k = floor(n/10)` slots.
Let `ca` and `cb` be the kth largest parent and child scores. Keep parent
scores if every booking has the same relation to the respective cutoffs.
Otherwise clamp `ca` to 1 through 99,999 as the pivot. Raise scores above
the child cutoff to at least pivot + 1, lower those below it to at most
pivot − 1, and set ties to the pivot. The Python reference checks every
integer. Exact fractional allocations and NOX `inspect_pair` with original
weekly IDs converted to strings verify the projected queue matches the
child, including cutoff ties.

### Work and rejections

Work is 11 times training rows times distinct program prefixes per batch.
Logical counts include cache hits. No case exceeded its packing cap,
review allowance including refits, or target allowance. The comparison
charges the historical bank once. The separate FIXED verification is
outside the guard's budget.

| Component | Program fits in replay | Logical work |
|---|---:|---:|
| Historical bank reused | 0 | 377,888,896 |
| Crosses and unedited references | 342 | 168,635,951 |
| Projection practice refits | 12 | 6,316,728 |
| Parent and surviving challenger targets | 13 | 13,846,932 |
| Guard including historical bank | 367 | 566,688,507 |
| Historical matched fit allowance | | 789,731,404 |
| Separate FIXED verification | 12 | 13,015,992 |

The replay itself accounts for 201,815,603 work including FIXED and
excluding the reused bank. Eight practice refits went to failed challenges.
Of 288 stage alternatives, 281 were absent from final rules. Of 72 distinct
rules summed across cases, 35 were skipped during packing and 25 of the
37 evaluated rules were discarded. Seven contests vetoed. Of 159 distinct
crosses, 154 were absent from final executed programs. These counts overlap.

The diagnostics were motivated by [selection-induced miscalibration](https://arxiv.org/abs/2611.22595)
and [matched budgets and held-out generalization](https://arxiv.org/abs/2607.12227).
The links identify the supplied research context. This offline replay
uses exposed development cases only.
