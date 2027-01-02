# Three generations of hotel editor search

**Hold all three steps.** In a fresh offline run on 14,102 exposed bookings
and 1,391 slots, the child editors gained zero hits over their immediate
parents. Eleven of twelve prediction locks matched. Only June 2017 Resort
changed predictions, with unchanged hits and higher error. Independent
acceptance remains 0/3. See the separate [L5 workplan](L5_ROADMAP.md).

## What ran

Under LLM + RSI + HL the LLM designed the grammar and experiment. A local
search revised an inherited editor using measured history. No inference,
language-model scores, reserved data or target feedback entered search.
The archive loader checked SHA-256
`7c2ae42a7353905ea136e5c2287f17c92c5435826598bfbb8491c6f0c7b1fc06`.
The existing Hotel and Panel constructors enforce settlement and training
lag. All six target months were masked together before prediction.

| Step | Editor search history, 2016 | Current practice, old / extra | Targets, old / extra | Bookings / slots |
|---|---|---|---|---:|
| G1 | March–April old diagnosis, both hotels | May–June / June–July | Oct 2016 / Feb 2017 | 5,254 / 518 |
| G2 | G1 practice | Aug–Sep / Aug–Sep | Jan / May 2017 | 5,536 / 547 |
| G3 | G2 practice | Nov–Dec / Nov–Dec | Apr / June 2017 | 3,312 / 326 |

Each round has four cases in old City, old Resort, extra City, extra Resort
order. The panels share history, including practice months. The first
search uses a neutral diagnosis to generate seeds on the old diagnosis
windows. Later searches see exactly the preceding four practice banks.
Overlapping panels retain their own starting generators. These cases
cannot establish independence.

1. The editor is one of 24 rules. Choose one, two or all four challengers
   per stage, hits or error first for revision, low or high ID first on
   ties, and the standard veto or an additional early nonregression veto.
   G0 uses one, hits, low and the extra veto. Fixed always uses two, hits,
   low and standard. Rust `kee-screen` ranks narrow choices. Permuting
   metric and option order implements priority and tie changes in
   `kee-stage-editor`. Its original protections always apply. A stage
   winning both metrics in both windows is protected. Replacements must
   strictly improve both summed metrics with neither late metric worse.
   At most two stages change. The Python reference checks each revision.
2. Before current practice, replay the actual parent editor and each
   one-field mutation on prior banks. After a failed search, include
   two-field mutations. Score the resulting edits by summed single-edit
   microhit gains and integer error reductions relative to each bank's
   incumbent. This is a practice surrogate for joint performance. Protect
   both totals on every source and require both pooled totals to increase.
   The inherited priority and tie direction decide among eligible rules
   in grammar order. Retain the parent on failure. No grade chooses an
   editor, resets the chain or substitutes a previous winner.
3. Freeze the editor choice. All three editors receive one identical,
   fully measured bank of 30 Rust seeds on both settled windows. Selection
   restricts eligibility only. There are no random draws. Each starts from
   the previous **child's** generator for that panel and hotel, initially
   six zeros, and the same six-stage residual learner. The fixed policy
   gets the same accumulated learner state and evidence. This is a matched
   control, without a separate long-running fixed trajectory.
4. Contest the unchanged starting generator and each editor's offspring
   under the same stage evaluator. Each uses six singles drawn from the
   common bank and eight derived crossovers on both windows. Derived
   candidates can differ as a consequence of the edit. Apply the existing
   shortlist, Rust duel, confirmation, veto and NOX local fit checks.
   Require equal review and evaluation work. Bind the practice, rules,
   ancestry, query and prediction hashes. Freeze all twelve cases before
   calling the target grader. Check the query and both prediction locks
   again for each comparison.

## Decisions and measured results

| Step | Mutations / rejected | Inherited result | Practice hits, parent → child | Practice error reduction, parent → child |
|---|---:|---|---:|---:|
| G1 | 5 / 4 | Width 1 → 2 | 5 → 5.5 | 61,197,901,099 → 178,942,198,190 |
| G2 | 5 / 5 | Keep G1, widen next search | 12 → 12 | 40,250,004,613 → 40,250,004,613 |
| G3 | 14 / 13 | Width 2 → 4 and standard veto | 1 → 4 | 3,675,361,025 → 7,697,153,937 |

The G1 change altered the October Resort generator without changing its
prediction. G2 is a failed step even though its learner could still edit.
G3 changed the June Resort generator from `[0,0,0,4,0,0]` to
`[1,0,0,4,0,0]`. Hits tied and integer squared error rose by
10,411,985,313. The pooled G3 Brier loss rose by 0.000314371537 vs G2
on the same inputs. Relative to fixed, G2 lost 5.5 hits and reduced Brier
by 0.000278432747. G1 and G3 tied fixed on both metrics.

Hits use fractional ties at the top tenth of each booking-day bin,
truncated to microhits per hotel-month. Brier is pooled integer error
divided by bookings × 10¹⁰. Gain and reduction below compare each
offspring with the common **unedited start** on that round. The parent
rows are fresh revisions by the preceding editor. Positive reductions
favor the offspring. E is hit gain per million charged units including
search. E/case divides again by four hotel-months.

| Step | Editor | Hits | Brier loss | Hit gain | Brier reduction × 10⁶ | E | E/case |
|---|---|---:|---:|---:|---:|---:|---:|
| G1 | Parent G0 | 214 | 0.172873684 | 0 | +30.883 | 0 | 0 |
| G1 | Child | 214 | 0.172873684 | 0 | +30.883 | 0 | 0 |
| G1 | Fixed | 214 | 0.172873684 | 0 | +30.883 | 0 | 0 |
| G2 | Parent G1 | 219 | 0.165350566 | −1 | −11.234 | −0.003755097 | −0.000938774 |
| G2 | Child | 219 | 0.165350566 | −1 | −11.234 | −0.002777023 | −0.000694256 |
| G2 | Fixed | 224.5 | 0.165628999 | +4.5 | −289.666 | +0.016897936 | +0.004224484 |
| G3 | Parent G2 | 120.916666 | 0.185422975 | −1.5 | +281.758 | −0.004590356 | −0.001147589 |
| G3 | Child | 120.916666 | 0.185737347 | −1.5 | −32.614 | −0.003303763 | −0.000825941 |
| G3 | Fixed | 120.916666 | 0.185737347 | −1.5 | −32.614 | −0.004590356 | −0.001147589 |

Across all cases the child scored 553.916666 hits at Brier 0.172941509134,
the matched parents 553.916666 at 0.172867675739 and fixed 559.416666 at
0.173050813040. Paired parent comparisons had zero joint wins, zero joint
losses and one calibration regression. A tie on either metric fails strict
improvement. The development gate also requires changed rules, no case
regression against parent or fixed, strict pooled wins against both, and
positive gain on both metrics for each efficiency observation. Hit
efficiency must strictly increase overall, per case and per booking against
the matched parent and the preceding observation. G0 uses the G1 parent
row. It has zero hit gain, so there is no positive baseline. A larger
denominator on a negative gain earns no credit. A broken chain stays
broken. Later rows remain diagnostics.

## Cost ledger

| Step | Acquisition | Review | Target evaluation | Prior bank charge | Search replays | Child candidates / rejected | Child units |
|---|---:|---:|---:|---:|---:|---:|---:|
| G1 | 93,792,512 | 95,328,156 | 7,534,428 | 27,933,730 | 12 | 501 / 482 | 224,589,327 |
| G2 | 127,254,248 | 130,092,600 | 8,957,652 | 93,792,512 | 24 | 789 / 770 | 360,097,801 |
| G3 | 156,842,136 | 160,389,768 | 9,539,904 | 127,254,248 | 60 | 1,662 / 1,628 | 454,027,718 |

Fit work sums training rows × 11 × distinct instruction prefixes per
batch. The first three columns are identical per arm, including both
start and offspring contests even on cache hits. Each arm incurs 208
current candidates per round, four times 24 stage alternatives plus
two contests of 14 each per case. Rejected means unretained, including
vetoes. Parent rejected 199, 206 and 199. Fixed rejected 198, 202 and 197.
The child also pays the standalone cost of obtaining prior practice,
each mutation, and 24 alternatives for every editor-bank replay including
the incumbent. Of 24 mutations, 22 were unretained. Historical fits are
reused in execution and charged again for standalone search comparisons.

Units add logical fit work and candidate count. With current matched
work alone, child hit gain per million units was 0, −0.003755097 and
−0.004590356. The receipts also give fit-only rates, per-booking rates
and Brier reduction rates. These are development proxies. There is no
billing, attested utility, measured energy or complete runtime cost.
Grading, verification and orchestration overhead are outside the proxy.

## Reproduce locally

Use the existing offline [hotel prerequisites](../README.md#offline-operations-and-hotel-trials).
Run from CTOLoopRust. The first command creates a new ignored directory.
The replay and audit below refer to the recorded run.

```sh
py=../PERFIT-Bench/.venv/bin/python
"$py" -IB tools/hotel_learning.py
run=target/hotel-learning.g2afcn78
seal=65b4d1dc2fded4c731ab7d36de1fc88caedcdc7926b859dea1e9675e24cee006
"$py" -IB tools/hotel_learning.py --verify "$run" --expect-seal "$seal"
"$py" -IB tools/test_hotel_learning.py -v --verify "$run" --expect-seal "$seal"
"$py" -IB tools/test_hotel_compare.py -v
"$py" -IB tools/test_hotel_growth.py -v
checkdir=$(mktemp -d "$PWD/target/editor-rust.XXXXXXXX")
TMPDIR="$checkdir" cargo test --offline --locked > "$checkdir/cargo.log" 2>&1
```

The read-only replay reproduced all 23 files including the seal.
Prediction freeze SHA-256 was
`b4cd00d50195842500fcb004ae7f25989a496f462b04fc3aa7167f198d966a09`.
The results file SHA-256 was
`3a085a3144dc6793b054f63b7fe2464cbcb2366c5e49dc52e0dd42a6d58b2b43`.
An earlier incomplete directory `target/hotel-learning.7yyu5gpg` stopped
on source drift before grading when a pooling defect was corrected.
It contributes no result. All 11 new tests passed. The comparison and
growth suites each passed eight and skipped their optional historical
receipt test. Cargo stopped at the supervisor suite with 32 sandbox
denials under `/tmp` despite a checkout-local TMPDIR. The log is in
`target/editor-rust.oKpGk02e/cargo.log`. No protected tests were changed.
