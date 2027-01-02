# Archived study — Hotel search growth with Qwen3-1.7B

> **Historical evidence only.** The methods, recommendations and receipt
> hashes below describe the retired experiment. The current tools do not
> use small language models or their scores. See the
> [offline trial instructions](../README.md#offline-operations-and-hotel-trials).

**Qwen changed the search but did not improve predictions.** In seven of eight
post-initial hotel rounds it expanded a different pair of stages from the
fixed strategy. All four updating arms produced identical child prediction
locks on every hotel-month. The least expensive updating control by fit work
was `fixed_stall`, which used no model.

The local run in `target/hotel-growth.wvazzmgd/` covered both development
panels, 14,102 bookings and 1,391 slots. It made four CPU runner calls,
174 logical prompt requests and **132 actual decodes** of the Q8_0 GGUF.
The model weights stayed fixed. There was no 4B inference or ridge ranking.

## Measured comparisons

| Arm | Hits | Brier loss | Fit work | Logical prompts | Decodes |
|---|---:|---:|---:|---:|---:|
| Frozen | 554.416666 | 0.172968102567 | 205,921,254 | 0 | 0 |
| Direct parent diagnostic | 560.416666 | 0.172920333908 | 205,921,254 | 0 | 0 |
| All stale, fixed_stall | 564.916666 | 0.172987476855 | 514,897,801 | 0 | 0 |
| All stale, fallback | 564.916666 | 0.172987476855 | 514,897,801 | 126 | 90 |
| Two stale, need_fixed | 564.916666 | 0.172987476855 | 517,564,421 | 0 | 0 |
| Two stale, need_qwen | 564.916666 | 0.172987476855 | 516,566,721 | 48 | 42 |

The updating arms gained 10.5 hits over frozen and 4.5 over their immediate
parents. Combined Brier loss was worse by 0.000019374287 and 0.000067142947,
respectively. Only January 2017 Resort improved both measures over its
parent. No case worsened both. The old panel's calibration improvement
did not carry through to the extra panel. The unrounded updating Brier
loss was 0.17298747685455254.

After freezing all predictions, the tool verified the previous comparison
in `target/hotel-controls.b8qjlmfl/` against the externally supplied seal
`12d8fef7a5bcaa6a23fc3f21a25b7453e91d69173d7c71887602b11dd52e6a45`.
All 12 growth fallback child locks and all 12 corresponding parent locks
matched the prior fallback. All 12 frozen locks matched prior frozen.
Prior fallback charged 521,520,373 fit work and 162 logical prompts.
Growth fallback saved 6,622,572 fit work and 36 logical prompts at the
same predictions. The prior logical count describes demand on previously
available scores. It gives no measurement of unique decodes in that run.

Compared with `need_fixed`, `need_qwen` saved 997,700 fit work and required
42 decodes. It used 1,668,920 more fit work than `fixed_stall`. There is no
evidence here of a net compute saving from using the model.

## Round and panel results

All updating arms also had identical direct parent locks to one another in
each case. Each pair below gives hits and Brier loss. Parent means contesting
the inherited generator on the same hotel and month before its new revision.

| Panel and month | Bookings / slots | Frozen | Direct parent | Updated |
|---|---:|---:|---:|---:|
| Old 2016-10 | 2,371 / 233 | 92 / 0.170845789247 | 92 / 0.170845789247 | 92 / 0.170845789247 |
| Old 2017-01 | 3,317 / 328 | 129 / 0.154374384168 | 130 / 0.154355635488 | 134 / 0.154237600243 |
| Old 2017-04 | 1,866 / 184 | 65.916666 / 0.188605527549 | 68.916666 / 0.188381311556 | 68.916666 / 0.188381311556 |
| Old total | 7,554 / 745 | 286.916666 / 0.168000147339 | 290.916666 / 0.167936528539 | 294.916666 / 0.167884698660 |
| Extra 2017-02 | 2,883 / 285 | 122 / 0.174597720544 | 122 / 0.174597720544 | 122 / 0.174541439495 |
| Extra 2017-05 | 2,219 / 219 | 90 / 0.181757954687 | 90 / 0.181757954687 | 90.5 / 0.182434219225 |
| Extra 2017-06 | 1,446 / 142 | 55.5 / 0.182183222426 | 57.5 / 0.182049711206 | 57.5 / 0.182049711206 |
| Extra total | 6,548 / 646 | 267.5 / 0.178699308095 | 269.5 / 0.178669824707 | 270 / 0.178874218834 |

Fit work was equal for frozen and parent contests, and separately equal for
both all-stale arms. Prompt columns give logical prompts / first-seen decodes.
The global cache assigns a repeated input's cost to its first occurrence
in round, phase, panel, hotel, stage and rotation order. The old panel runs
first in each phase. All controls and parent diagnostics used zero prompts.

| Panel and month | Frozen or parent | Each all-stale arm | need_fixed | need_qwen | Fallback prompts | Strategy prompts |
|---|---:|---:|---:|---:|---:|---:|
| Old 2016-10 | 23,462,274 | 66,346,808 | 66,346,808 | 66,346,808 | 0 / 0 | 0 / 0 |
| Old 2017-01 | 34,617,000 | 83,335,956 | 84,170,416 | 84,170,416 | 36 / 36 | 12 / 12 |
| Old 2017-04 | 42,482,418 | 101,221,846 | 101,637,250 | 101,221,846 | 24 / 24 | 12 / 12 |
| Old total | 100,561,692 | 250,904,610 | 252,154,474 | 251,739,070 | 60 / 60 | 24 / 24 |
| Extra 2017-02 | 27,969,018 | 78,876,996 | 78,876,996 | 78,876,996 | 0 / 0 | 0 / 0 |
| Extra 2017-05 | 34,908,126 | 84,007,154 | 85,008,506 | 84,841,614 | 48 / 24 | 12 / 12 |
| Extra 2017-06 | 42,482,418 | 101,109,041 | 101,524,445 | 101,109,041 | 18 / 6 | 12 / 6 |
| Extra total | 105,359,562 | 263,993,191 | 265,409,947 | 264,827,651 | 66 / 30 | 24 / 18 |

Hits use fractional tie credit at the top tenth of each booking-day bin,
truncated to microhits per case. Brier divides total integer squared error
by bookings times 10¹⁰. Work sums acquisition, raw contest review and
evaluation costs per arm, even when identical fits were shared. Separate
parent rows charge review and evaluation only. The update cost excludes
that diagnostic, model inference, verification and grading. Fit work does
not measure elapsed time or energy.

## Decisions and timing

The historical version of `tools/hotel_growth.py` loaded `hotel_qwen4.py` through `runpy`. Its existing
chain supplies `hotel_compare.py`, `stage_editor.py`, `screen_readout.py`,
`screen_trial.py`, `route_trial.py`, the booking factories and NOX checks.
The script binds private function globals for growth generation, the 2048
header and the receipt prefix. Earlier scripts remain unchanged.

1. Each panel, hotel and arm starts independently with six global zero
   IDs. Frozen keeps them. Updating arms search all four legacy challengers
   per stage in round one. A stage becomes stale only if its last revision
   kept the global ID and the minimum of the previous incumbent's two
   hit and two calibration gains was nonpositive.
2. Before creating the current lanes, `need_fixed` and `need_qwen` rank all
   six prior incumbents. For each metric add early and late gains, then
   count how many stages have strictly larger totals. Higher ranks indicate
   greater need. Fixed chooses up to two stale stages by descending sum of
   those ranks. Qwen sees the six rank pairs in six cyclic rotations whenever
   any stage is stale. It chooses up to two stale stages by descending
   pooled score. Both break ties by lower stage ID. The prompt begins
   “Hotel cancellations. Which stage needs more search? Higher ranks mean
   worse prior hits and calibration.” The eligibility filter is local.
   Both all-stale arms expand every stale stage.
3. Call Rust growth `Menu` with only the selected flags set. For expanded
   rows missing grouping ID 4, replace the last entry with 4. Other rows
   retain the worker's fresh menu, including any inherited high ID.
   Generate five columns and transpose into 30 distinct stage-major seeds.
   Measure early practice and map each incumbent to its local position.
4. After round one, `kee-route` requests fallback when no challenger
   strictly improves both early metrics over the incumbent. Fixed selection
   takes the leader, or two leaders at a stall, by summed strict ranks.
   Only `fallback` substitutes Qwen's top two nonincumbents at stalls.
   It uses the existing five-option early prompts plus unchanged. Both
   strategy arms use fixed selection downstream.
5. Freeze all four hotel plans before any late feedback. Measure just
   the incumbent and selected options using the same seeds. The screen
   revision masks unobserved options with incumbent scores, checks Rust
   against the reference, then maps local choices back to global IDs.
   Contest both inherited and revised rules using growth generation with
   the existing stage editor, NOX fit comparison, veto and control checks.
6. The development loader verifies the archive. The prediction path gets
   copies with all six target months' labels removed. Query rows have three
   fields. The prediction freeze covers both panels before prior comparison
   and target grading. No target scores informed this policy.

The following stage IDs are zero-based and listed in rank order. The
strategy arms shared the same eligible sets at each decision in this run.

| Panel | Round | Hotel | Eligible | Fixed | Qwen |
|---|---:|---|---|---|---|
| Old | 2 | City | 0 1 2 3 4 | 4 0 | 0 3 |
| Old | 2 | Resort | 1 3 4 5 | 4 5 | 4 3 |
| Extra | 2 | City | 0 1 2 3 4 | 4 1 | 0 4 |
| Extra | 2 | Resort | 0 1 2 5 | 0 2 | 5 0 |
| Old | 3 | City | 0 1 2 3 4 5 | 2 1 | 3 4 |
| Old | 3 | Resort | 0 2 3 5 | 3 2 | 0 5 |
| Extra | 3 | City | 0 1 2 3 4 5 | 2 1 | 3 4 |
| Extra | 3 | Resort | 0 2 3 5 | 0 2 | 0 2 |

In both final City cases the strategy arms finished with different generator
rules, `[0,6,0,0,0,0]` for fixed and `[0,0,0,0,7,0]` for Qwen. Their
contest predictions still matched. Separately, fallback changed the
unordered challenger pair at eight of 21 stalls versus fixed_stall.

## Historical receipt and inputs

The recorded seal for `target/hotel-growth.wvazzmgd` was
`8c7bd86a1f492d61af1bd54d316832e306adcfef8c5037e7f93bde79417334f9`.

| Local input | SHA-256 |
|---|---|
| `$HOME/.cache/huggingface/hub/models--Qwen--Qwen3-1.7B-GGUF/snapshots/90862c4b9d2787eaed51d12237eafdfe7c5f6077/Qwen3-1.7B-Q8_0.gguf` | `061b54daade076b5d3362dac252678d17da8c68f07560be70818cace6590cb1a` |
| `../LLM-Runner/target/route-logits.FKYlrcds/qwen_logits` | `1d58394fb3d7781c980f12095a357bf95e5d9f53d9412b82ed9184f050ef031f` |
| `../LLM-KEE/target/release/kee-stage-growth` | `a8f3d6a25121d233b13de0788d17588755f3a6db7863164c0ecbfda94da82215` |
| `../LLM-KEE/src/bin/kee-stage-growth.rs` | `f4dfa0974c2b625b323493e028b88a2181281ebc064fb93213faaa9d3fd1b87f` |
| `tools/hotel_growth.py` | `40b9e44f567ce6189f3b7358ea5eaf809ce78b866f2dd68c92feeb9cb9b62cd1` |

The snapshot symlink must resolve to the pinned Hugging Face blob. The
runner header must specify width 2048 and IDs 32 through 37, followed by
one row of six finite logits per input. OpenMP warned about setting the
size of a temporary file. All four processes exited successfully with the
expected headers and row counts. Round two decoded 24 strategy and 60
fallback lines. Round three decoded 18 strategy and 30 fallback lines.

### Evidence retained in the run directory

* `plan.json` binds runtime, source and worker hashes, model, panel order
  and policy. Policy digest is `3e3a0f92a8c6dc5432faebf04640012bde027c1f86d555b1acee13dd1755f9d8`.
* Each `*-ask.json` records practice inputs, frames, original option order,
  offsets and global indices. Nonempty batches retain exact `*-stdin.txt`
  and `*-stdout.jsonl`. Identical prompt bytes share one decode globally.
  Every logical rotation still contributes to the mean raw logit for its
  original option. Only fallback drops the unchanged option after pooling.
* `r*-strategy.json` precedes current practice. `r*-selection.json` includes
  menus, seeds, costs, early scores, stalls and choices. Each `*-case-*.json`
  binds the selection to late measurements, contests, query and prediction
  locks. Case indices 0–5 alternate City then Resort within each panel.
* `freeze.json` contains `78ba126f931a7fd6ef03287146fc19c66f6b9f9b06b6e6528d81fd2baa902400`.
  `results.json` includes parent then child grades, summaries and individual
  lock comparisons. Its SHA-256 is `71e25c17046f8cb2788cc6fc6a8c4685b1907f8afe197ca2a5dbe5e59d3d8c68`.
* `seal.json` binds all other files. Read-only replay regenerated the plans,
  decisions and grades with the retained raw responses, matching all 36
  files and the external seal above. It launches no model. The seal is a
  digest of the file manifest, not a signature or an independent attestation.

All 12 focused tests passed, including independent reconstruction of pooled
logits and checks of masking, ancestry, input rejection and freeze order.
The repository Rust suite reached the existing supervisor tests, where 32
failed on sandbox-denied temporary paths under `/tmp`. The fixture clears
the environment, including the checkout-local `TMPDIR`. A supervisor-only
rerun reproduced the failures. Protected tests were left unchanged.

These are previously examined development panels with shared history.
The run grants no independent credit, accepts zero generations and
authorizes no production use. Local replay needs the pinned inputs and
the retained target directories.
