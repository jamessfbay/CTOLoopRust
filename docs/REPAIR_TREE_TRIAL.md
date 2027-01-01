# Repairing ambiguous amendment matches

Run `bash scripts/check-synthesis.sh` in CTOLoopRust if the original replay
is unavailable. Pass its printed directory to
`bash scripts/check-repair-tree.sh target/synthesis.XXXXXXXX`.
This offline study requires the sibling checkouts, the same two local
archives as [synthesis](SYNTHESIS_TRIAL.md), a cached Rust toolchain and
PERFIT-Bench's NumPy environment. The new script uses an exclusive result
directory. It checks the predecessor journal before either experiment.
See [linkage](LINKAGE_TRIAL.md) for attribution, coverage and timing limits.

## Hypothesis and controls

The previous predictors offered too few distinct alternatives. The new
Rust learner partitions comparisons against the first-sale answer.
It considers every gain and loss in the 27 historical comparison flags,
plus relative order, two-option cases, filing-day gaps, shared first sale
and pending-sale flags. Same-day comparisons concern two *earlier* filings.
No same-day option is available relative to the amendment itself.

The learner splits mixed regions separately. It stops when a region is pure,
contains fewer than six comparisons, has no improving split with at least
three examples on each side, or reaches depth nine. Each split maximizes
the sum of squared positive masses divided by total mass in its children,
using a symmetric half-case prior and integer arithmetic. One version gives
every rival the same weight. The second divides the weight of a correct
incumbent among its rivals, rounding down in units of 1/1024 case. Four
depths and three strict score cutoffs form 12 policies per fit. Only a
unique top choice over the cutoff can replace the first-sale answer.
These cutoffs alter proposal generation only. All arms use the same paired
acceptance gate with the original controls, groups and six-look correction.

Each seed (7, 17, 27) uses the previous sampling function on 2011–13. In
each fit the 2014 tuning screen selects the most wins over first sale with
zero losses and at least one win, breaking ties by enumeration order. A null
selection means abstain. The benchmark parent is the matching seed's
previous 2015 experimental child, reconstructed against its pinned output.
That parent was never promoted. All six fits and their query scores were
recomputed in NumPy on this host. The three output policies are:

* Raw uses the tree choice directly.
* Retain defers to the existing parent wherever it already differs from
  first sale.
* Veto additionally requires a 2014 correction with no lost correct answer
  in the same leaf at the same depth and cutoff.

The latter two controls were introduced after observing development errors.
The following comparisons are exploratory. No row counts as an independent
replication. Different programs can produce identical answers.

| Policy | Distinct answer vectors across 72 settings | Distinct vectors with net gain vs paired parent in 2015 | Optimistically eligible setting/windows out of 432 | Settings eligible in all six |
| --- | ---: | ---: | ---: | ---: |
| Raw | 64 | 0 | 161 | 18 |
| Retain | 64 | 9 | 144 | 17 |
| Veto | 24 | 11 | 0 | 0 |

Vectors include the development and masked periods. A net gain compares a
vector to its own seed's parent. The last two columns assume each proposed
answer is correct, without scoring any of the 8,075 reserved cases.
Eligibility under this optimistic calculation establishes capacity only.
The intersection was empty. None of the nine net-positive retain settings
or 34 net-positive veto settings cleared even one optimistic window.
Counting repeated predictions as independent results would overstate the
evidence. The most any net-positive setting gained was two corrections.

Only two tuning screens selected a policy. On 2015 the weighted seed 17
selection won once and lost four times against the parent. The unweighted
seed 27 selection won twice and lost three times. Both retain and veto gave
0/0 and 1/0 respectively. Neither selected policy was eligible across the
reserved windows. The new model can generate more alternatives, but the
development losses and sparse safe corrections still preclude promotion.

## Cross-domain transfer

The separate ten-month hotel replay uses the earlier filing operator
credits. For each target month, train on records at least eight months old
and tune on the cohort four months earlier. An arm's outcome is eligible to
inform a routing decision only four months later. The local control inherits
the earlier local credit on that same cadence. Before fitting current arms,
select a filing prior only if its prior mature result strictly exceeded both
local and cold daily hits, without higher Brier error or feature checks.
Break ties by higher hits, lower loss, lower cost, then arm name. Without
such evidence use cold. Fit the selected prior first. Log all five arms to
measure the cost of exploration. The source trials, data preparation,
verification and inference are outside the feature check metric.

| Prior | Expected hits | Brier loss | Feature checks |
| --- | ---: | ---: | ---: |
| Cold | 841.363 | 0.176572 | 317,224,932 |
| Local | 840.446 | 0.177043 | 304,110,506 |
| Filing 7 | 842.839 | 0.177779 | 305,256,152 |
| Filing 17 | 828.305 | 0.178370 | 312,862,495 |
| Filing 27 | 843.654 | 0.176630 | 319,332,106 |

September 2016 through June 2017 covered 23,096 bookings and 2,176 slots.
Daily ties were allocated fractionally. All ten decisions stayed cold.
The selected fits used 317,224,932 checks and the whole experiment used
1,558,786,191 including those fits. The extra costs matter if comparison
arms must continue to supply feedback. No cross-domain benefit or production
savings has been established. Preserve the incumbent and the sealed answers.
