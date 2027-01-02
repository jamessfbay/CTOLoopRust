# Three revisions of the hotel candidate generator

**Do not promote.** Transfer between properties produced no strict wins
over direct parents. Reusing a property's own feedback produced one win
and one regression. Independent acceptance remains 0/3.

## What evolves

The Rust worker `kee-stage-editor` revises a six-instruction generator.
Each instruction controls one position of the residual learner. Given
the two mature diagnostic windows, it emits one edit per position. Start
with the [rate adjustment](HOTEL_TRANSFER.md). Alternatives reverse the
rate decision, adjust shrinkage in either direction, or change conditioning.
This is bounded search over 5⁶ generator configurations. The revision
algorithm itself is fixed. No Qwen updates or target labels enter revision.

Measure all 30 single edits against the unmodified learner on two settled
source windows. Protect incumbent edits that improve both measures on
both windows. Otherwise consider replacements with strictly better summed
hit and error gains than the incumbent and no regression on either late
measure. Rank by hit difference, error difference and earlier indices.
Inherit up to two replacements at distinct positions per round. An
unchanged generator earns no credit.

The main experiment uses the opposite hotel type for each revision and
carries each target's generator forward. Compare the child with the direct
parent, the initial rule and a reset rule learned from the same round
without history. Only the generator transfers. Restart the underlying
learner and search memory each time. Every target search evaluates all six
singles and eight crossovers in both practice windows, using fixed index
order. Only the original three shortlisted singles may use second-window
scores for selection. Target fitting work must match across all four arms.

Use the same 7,554 previously exposed development bookings and time filters
as the transfer experiment. Practice windows are May–June, August–September
and November–December 2016. Adjacent rounds can share diagnosis and practice
history. Exclude October 2016, January 2017 and April 2017 from all fitting,
revision and selection. Lock all prediction hashes before target scoring.
NOX local refits and a separate Python implementation check the Rust rules.
These remain same-host development checks.

## Direct comparisons

Entries give changes in expected top-decile cancellations identified and
mean Brier reduction. Positive values favor the child. Only the generator
using Resort practice changed. In the transfer experiment this generator
is applied to City. In the follow-up it is applied to Resort itself.
The reverse direction and the City-only generator stayed unchanged.

| Round | Generator from Resort practice | Transfer to City | Local Resort follow-up |
|---|---|---:|---:|
| 1 | 2 0 3 0 0 0 | −5 / −0.001634126 | 0 / 0 |
| 2 | 2 4 3 1 0 0 | −3 / +0.000324673 | +4 / +0.000307318 |
| 3 | 1 4 3 4 0 0 | 0 / 0 | −5 / −0.001249131 |

IDs 0 and 1 are the two rate rules, 2 and 3 are shrinkage rules and 4
changes conditioning. The follow-up also tried requiring both properties
to propose the identical change at a position. It made no edits in any
round. It cannot establish a benefit from adaptation.

The local Resort round-three crossover gained 4.205128 hits in early
practice and lost 0.615789 in late practice. A post hoc one-step veto
requiring positive hit and error gains in the late window keeps the
round-two gain and rejects the round-three loss relative to its parent.
The diagnostic compares each child to its recorded parent. This does not
verify a new three-generation trajectory or a prospective stopping rule.

## Costs and evidence

Source search consumed 184,932,726 fitting units across six groups.
One complete target arm took 94,409,502 diagnosis and practice units
plus 6,152,190 for evaluation. Units count training rows times eleven
fields times distinct program prefixes. Updating the generator adds
about 1.96 times the target practice work. Reusing a source table across
arms does not erase its acquisition cost. Timings, money and production
efficiency cannot be inferred from these units.

The main freeze is
`dbe399201b79906472b4d9ffcdbe1d4619129c33ddf63ca3d71da9c5d09da44f`.
The follow-up freeze is
`d6b6591d603ee0341f1460d2fc92a601a732163dcc8f2c7514d3dd6ab09e4a1a`.
The late veto is outside both freezes. No independent holdout was opened.

## Reproduction

Use the sibling release workers and pinned archive from the hotel study.
Run from CTOLoopRust. Set CROSS and LOCAL to the respective output
directories printed by the first and second experiments.

```sh
(cd ../LLM-KEE && cargo test --offline --locked --bin kee-stage-editor &&
  cargo build --offline --locked --release --bin kee-stage-editor)
py=../PERFIT-Bench/.venv/bin/python
"$py" -IB tests/test_stage_editor.py
"$py" -IB tools/stage_editor.py
"$py" -IB tests/check_stage_editor.py "$CROSS"
"$py" -IB tools/stage_local.py "$CROSS"
"$py" -IB tests/check_stage_local.py "$CROSS" "$LOCAL"
```
