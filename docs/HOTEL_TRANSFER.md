# Archived study — Can the SEC editor transfer to hotel cancellations?

> **Historical evidence only.** The methods, recommendations and receipt
> hashes below describe the retired experiment. The current tools do not
> use small language models or their scores. See the
> [offline trial instructions](../README.md#offline-operations-and-hotel-trials).

Local development experiment. Keep the operating policy unchanged.
Three successive SEC updates produced **zero paired wins on both metrics**
across six hotel groups each. Independent acceptance remains 0/3.

## Design

Use the pinned [booking archive](BOOKING_TRIAL.md) from PERFIT-Bench.
Run the same baseline program separately for City Hotel and Resort Hotel
in October 2016, January 2017 and April 2017. The 7,554 bookings come from
months previously used in other development studies. They were outside the
[SEC confirmation experiment](CONFIRM_TRIAL.md). No claim of external
custody, unique guests, causal uplift or real-time historical availability
follows. The inputs are retrospective reservation records.

Exclude all three target months from every fit and practice window. Choose
the four most recent non-target months at least four months before the
target. Use the first two for diagnosis and the next two for selection.
Each individual fit uses earlier eligible months at least four months before
its own queries, with actual settlement dates checked. Use lead, stay and
calendar fields only. Evaluate the highest-scored 10% rounded down within
days 1–7, 8–14, 15–21 and 22–end, using fractional cutoff ties. Require
both more expected cancellations identified and lower mean Brier loss.

Compare fixed seed order, base Qwen3-1.7B-Q8_0 and three successive SEC
checkpoints on identical starting programs and groups. Use six rotations
per prompt. Reset search memory per group and never train on hotel targets.
Freeze model outputs and prediction digests before scoring. The local
checker replays from recorded logits using NOX fits and checks the month
boundaries against booking_months.split. This is a component transfer
test. It does not measure three generations of independent hotel learning.

## Results

Only April 2017 at City Hotel changed between adjacent checkpoints.
G1 gained 1.666667 expected hits over base but increased Brier loss by
0.000233593. G2 reversed that tradeoff and G3 matched G2. No run qualified
for early stopping after four candidates. Splitting G3 practice into two
groups of four increased work by 1.68% over the original full search.

| Ordering | Full work | Stop after four if eligible | Shared-prefix work |
|---|---:|---:|---:|
| Fixed | 115,597,482 | 114,723,158 | 97,575,830 |
| Base | 116,378,625 | 118,235,832 | 97,974,184 |
| G1 | 117,660,323 | 120,690,779 | 97,575,830 |
| G2 | 117,536,331 | 119,501,030 | 97,974,184 |
| G3 | 117,137,977 | 119,102,676 | 97,974,184 |

The follow-up packing algorithm reuses the first practice window's seed
parent score and fits all eight crossovers together. On the second window,
enumerate partitions of the parent, three finalists and eight crossovers
into two batches of at most eight. Minimize the total distinct instruction
prefixes across batches and restore original order before selection.
All 30 contests preserved both window scores, the winner, veto and memory.

Work counts fitting rows times 11 fields times distinct prefixes, including
diagnostics. G3 used 16.36% less. The median time over three paired passes
through all six G3 groups fell from 3.156 s to 2.749 s (12.9%). Alternate
execution order by group and repetition. Each timing uses fresh Rust worker
processes and includes diagnosis, seed scoring, batch planning, practice,
serialization and local selection. It excludes data loading, Qwen inference,
model training, target prediction and independent review. The full transfer
run took 104.65 s and used 7,200 readout tokens. The timings are local
observations and do not imply a drop in end-to-end charges.

## Search limits

A separate diagnostic evaluated all 720 possible seed rankings per group,
using unmodified Guard and confirmation gates. Five groups had eight legal
pairs and only one reachable final program. April City had 11 legal pairs
and two reachable programs. In each group the longest chain of strict
two-metric improvements from the base checkpoint's program was zero.
This bound applies to this parent, candidate generator, cap and selector.
It does not bound other architectures, or establish an aggregate impossibility.

## Expanding the candidate set

After inspecting the ceiling, switch to one learning-rate edit per stage.
Start from rate 2/4 at all six stages. Use 1/4 where either diagnostic
window shows a decline on either measure, and 3/4 elsewhere. All 15 pairs
are now legal. Keep the eight-candidate cap and rerun the fixed, base and
G3 arms with fresh offers. Check packed decisions against an unpacked
replay. This follow-up is exploratory and shares the same target cases.

| G3 vs original G3 | Expected hit change | Mean Brier reduction |
|---|---:|---:|
| October City | +6.153847 | +0.000542401 |
| October Resort | 0 | +0.000232657 |
| January City | +3.333333 | −0.000260173 |
| January Resort | −7 | +0.000113737 |
| April City | −0.75 | −0.000167243 |
| April Resort | +4 | +0.001016092 |
| All bookings | +5.737180 | +0.000133423 |

Sum fractional hit changes and weight Brier reductions by booking count.
The G3 arm consumed 79,544,344 fitting units. Base and G3 attained the same
hits and errors in each group under the new rule. Attribute the observed
aggregate improvement to the candidate change. Two groups improved on
both measures and one regressed on both. Retain the original operating
policy. A fresh review should compare distinct edit families directly,
including the model-free control, before allocating more budget to ranking.

## Historical receipt hashes

Local prediction freezes for the transfer and expanded trials were
`b4de427735a6e23499f87660a418bf4c25b147f1af5133a8de5fdf7c7c7ed959`
and `70abbbbc02e66b0284775f77c424a636a97da7f987ca84c7880b31a4adcd741e`.
Timing and ranking enumeration are separate diagnostics. Neither freeze
carries independent review signatures or production evidence.
