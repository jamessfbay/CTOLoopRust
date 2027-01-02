# Archived study — When should the editor call a language model?

> **Historical evidence only.** The methods, recommendations and receipt
> hashes below describe the retired experiment. The current tools do not
> use small language models or their scores. See the
> [offline trial instructions](../README.md#offline-operations-and-hotel-trials).

The study used fixed top one as its inexpensive comparator.
Stall-triggered Qwen gained the most expected hits,
but the additional months showed worse mean Brier loss than the frozen
baseline. No updating arm improved both metrics on those months. There
is no independent acceptance or release decision from this experiment.

## Design

Compare 13 policies on two three-round development replays of the pinned
[hotel data](HOTEL_TRANSFER.md). Each policy starts again at the beginning
of each replay. Use the [screening study](SCREEN_TRIAL.md) for the first
panel, including its frozen first-window scores and Qwen logits. The second
panel adds February, May and June 2017, which were absent from that comparison.
They were available to other hotel studies. Exclude all six target months
from the second panel's fitting, diagnosis and practice. The three practice
pairs are June–July, August–September and November–December 2016.
Every fit has a four-month minimum lag and checks actual settlement.
Booking records are not necessarily distinct guests. The panels share
history and provide no independent replications.

| Panel | Bookings | Review slots | Frozen expected hits | Frozen Brier |
|---|---:|---:|---:|---:|
| Original | 7,554 | 745 | 286.916666 | 0.168000147 |
| Additional | 6,548 | 646 | 267.500000 | 0.178699308 |

Hits are cancellations in the highest-scoring tenth of each date bin,
with fractional tie credit. This measures potential identification, not
saved bookings or revenue. Keep the original generator for Frozen. Every
updating policy performs full search for the first round, then inherits
its own generator per hotel type. Compare each child to its direct parent
again on the same target. Lock routes for both types before late feedback.
Only prior observed comparisons train the small ridge model. No model
receives target labels. Freeze predictions before grading. NOX fits,
NumPy ridge weights and a separate Python routing implementation check the
Rust results. This is same-host verification.

The Rust router requests stages before accepting Qwen scores. Fixed ranks
candidate edits by the sum of early hit and calibration ranks. Each stage
always rechecks its incumbent. Top one and two refer to additional challengers.
The six language prompts per requested stage rotate the five edits and the
unchanged program through each letter position. The model ranks proposed
edits and never changes the acceptance criteria.

- Local tie uses the ridge choice when it belongs to the tied leaders.
- Ask tie lets Qwen select among tied leaders only.
- Cascade asks Qwen only on a tie where ridge differs from fixed top one.
- Expand measures the first two tied leaders without a language model.
- Fallback asks Qwen for two alternatives only when no early challenger
  beats the incumbent on both metrics. Otherwise use fixed top one.

## Results

Hit differences and Brier reductions are relative to Frozen. Positive values
favor the candidate. The combined Brier reduction weights by bookings.
Prompts show demand for the original and additional panels respectively.
A direct win or loss requires both metrics to move in the same direction
against the immediate parent. The last column counts these across 12
property-month groups per arm. The other comparisons were mixed or tied.

| Policy | Original hits Δ | Additional hits Δ | Additional Brier reduction | Combined Brier reduction | Prompts | Direct wins / losses |
|---|---:|---:|---:|---:|---:|---:|
| Frozen | 0 | 0 | 0 | 0 | 0 / 0 | 0 / 0 |
| Full | +3 | 0 | −0.000207430 | −0.000086381 | 0 / 0 | 1 / 2 |
| Fixed 1 | +8 | +1 | −0.000271193 | −0.000064081 | 0 / 0 | 1 / 1 |
| Fixed 2 | +3 | 0 | −0.000207430 | −0.000085094 | 0 / 0 | 1 / 2 |
| Ridge 1 | +1 | 0 | −0.000207430 | −0.000073569 | 0 / 0 | 0 / 2 |
| Qwen 1 | +1 | −3.5 | −0.000043817 | +0.000002402 | 144 / 144 | 0 / 2 |
| Qwen 2 | +6 | 0 | −0.000048419 | +0.000032438 | 144 / 144 | 1 / 1 |
| Equal rank blend 1 | +1 | 0 | −0.000207430 | −0.000073569 | 144 / 144 | 0 / 2 |
| Local tie | +6 | 0 | −0.000207397 | −0.000040094 | 0 / 0 | 1 / 2 |
| Ask tie | +8 | 0 | −0.000207397 | −0.000034459 | 54 / 42 | 1 / 1 |
| Cascade | +8 | 0 | −0.000207397 | −0.000034459 | 18 / 30 | 1 / 1 |
| Expand | +6 | 0 | −0.000207397 | −0.000040094 | 0 / 0 | 1 / 2 |
| Fallback | +8 | +2.5 | −0.000174911 | −0.000019374 | 72 / 90 | 1 / 0 |

Fallback had no joint direct losses, but had a mixed outcome in May
and did not demonstrate continuous improvement. Qwen 2 improved both
combined metrics but failed to transfer the original improvement to the
additional panel. City outcomes did not change. Resort drove the differences.

## Costs and controls

Full search used 583,810,150 fitting units across panels, fixed top one
and cascade 503,436,604 each, and fallback 521,520,373. These count
diagnosis, acquisition, practice and target fitting in training rows times
eleven fields times distinct instruction prefixes. They exclude scoring
overhead, Qwen, and extra direct-parent diagnostic runs.

The dense Qwen3-1.7B-Q8_0 runs took 298.22 and 191.03 seconds for 144
prompts each. Re-executing only the cascade's requested prompts took
56.59 and 89.28 seconds for 18 and 30 prompts. All logits matched exactly.
The 83.33% prompt reduction is a count, not an end-to-end speedup.
Hardware contention and startup costs vary. Other policies use frozen
readouts and report routed demand only. Fallback required 162 prompts
instead of 288 (43.75% fewer). No standalone timing is claimed for fallback.

A post hoc control uses the identical stall trigger and number of
challengers, replacing Qwen ordering with fixed early ranks. Compare from
the same fallback parent and again over its own inherited trajectory.
Both controls matched the original panel and gained one additional-panel
hit versus Frozen. Fallback gained 2.5. The entire 1.5-hit difference
came from Resort in June. Equal fitting work does not equal total cost.
The control's additional Brier reduction was −0.000271225. Only a fresh
panel could confirm whether paying for this intervention is warranted.

## Historical receipt hashes

Original freeze `74717c1619b49b7ffd83c4c5671adda112ba4516209f72d6e30e31c400fedfea`.
Additional freeze `fea602bd82a938f5a83d9315c0a6497a1cb66f9e1ae89c72a61fba503ae20f4a`.
The budget control and sparse timing checks are separate diagnostics.
No production services, reserved outcomes or live traffic were used.
