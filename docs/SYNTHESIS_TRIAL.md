# Failure-driven learner synthesis

Run `bash scripts/check-synthesis.sh` in CTOLoopRust with the sibling projects,
offline Rust dependencies and PERFIT-Bench's Python environment with NumPy.
Input provenance and limitations are in [linkage](LINKAGE_TRIAL.md) and
[booking](BOOKING_TRIAL.md). Results describe reused historical development
data. No blind labels, production actions or independent attestations.

## Learning process

LLM-KEE synthesizes a sequence of residual fitting instructions. A step
specifies how to reweight mistakes and how many binary tests to learn jointly.
Refitting a sequence on new data learns different tests and leaf updates.
At each split the estimator maximizes the sum over cells of squared weighted
residual totals divided by cell weight plus eight, with integer division.
A leaf applies three quarters of the regularized residual mean on a 0–1000
scale. Predictions start at 500 and are clipped after each step.

A strict tuning loss improvement extends the current program. Rejection
removes the edit from the current prefix and unlocks deeper partitions.
Loss reductions without fewer classification mistakes reduce operator credit
and open extra interaction levels, up to six. Credit is a bounded vector of
twelve signed integers. It changes proposal order on subsequent tasks. No
model table or feature name is transferred. This is program synthesis within
a bounded grammar. It cannot rewrite the search implementation.

Each fit has twelve proposals and at most 48 split levels, failures included.
The feature check counter sums training rows times tested fields at every
split. It excludes preparation, updates, prior discovery and independent
recomputation. End-to-end worker time is reported separately. Neither is a
complete metered production cost. An independently implemented NumPy replay
in NOX checks every table, score, decision and credit update on the same host.
The checker pins the ordered journal and normalized report, excluding elapsed
times and separately checking the local executable against its recorded hash.

## Filing choices

The initial pointwise prototype never changed the incumbent in the masked
windows. The current version trains on pairwise differences against the
first-sale control. Fit only when the true link is one of the two choices.
A unique alternative must score above 500. Ties retain the control.

In the cold and inherited comparison, each year from 2013 through 2015 uses
earlier years through year minus two for fitting and the immediately prior
year for tuning. Sampling uses seeds 7, 17 and 27 on training cases only.
The inherited arm starts cold in 2013. Its 2015 wins/losses against first
sale were 5/0, 5/1 and 4/2. Even the most active inherited proposal changed
at most nine predictions in any 2016–18 half year. All 8,075 answers stayed
masked. The existing support, no-loss and significance requirements stand.

### Parent and child under identical limits

A separate branch learns the first credit vector on 2011 H1 with H2 as the
tuning fold. In 2013 compare cold versus this vector. For each following year
the old child prior becomes the parent prior, and the child's updated vector
becomes the new child prior. Each pair refits on identical dated inputs.
No scores on the evaluation year enter that year's search. All descendants
are hypothetical, including those following a failed parent comparison.

Net additional correct answers over first sale per million feature checks,
reported as parent → child on the development year.

| Seed | 2013 | 2014 | 2015 |
| --- | --- | --- | --- |
| 7 | 0.145 → 0.141 | 0.427 → 0.334 | 0.144 → 0.170 |
| 17 | 0.435 → 0.108 | 0.069 → 0.314 | 0.344 → 0.460 |
| 27 | 0.000 → 0.255 | 0.411 → 0.444 | 0.521 → 0.163 |

Five of nine paired diagnostics improved. No seed improved all three times.
Seed 27 lost five previously correct decisions in 2015 H1. Keep the incumbent.
The sign gate is evaluated per half year. Reused cases, prior exploration,
uncounted overhead and local custody preclude claims of confirmed improvement.

## Hotel transfer

Each month uses a tuning cohort four months earlier and training history
another four months behind tuning. Score the daily top decile with fractional
ties. Compare cold, local credit and three filing priors learned through
2014. The exploratory screen uses the tuning cohort alone, before computing
month scores. Require more hits with no worse Brier loss or feature count
than cold. Charge all four candidate fits to the screen, including cold.
The local history arm runs separately. The screen was designed after viewing
earlier development results on these months.

| Month | Selected | Cold hits | Screen hits | Cold Brier | Screen Brier | Screen checks |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 2016-09 | cold | 75.539 | 75.539 | 0.186063 | 0.186063 | 73,652,040 |
| 2017-01 | filing 17 | 110.621 | 111.043 | 0.157792 | 0.159777 | 126,835,870 |
| 2017-05 | cold | 78.697 | 78.697 | 0.185525 | 0.185525 | 161,067,825 |

January's ranking improved slightly while calibration loss increased. The
screen consumes more computation than cold. No general transfer benefit,
routing change or revenue improvement is established. Confirmed generations
remain zero.

## Why the parent stays in place

The final audit reconstructs the 2015 parent and child requests and checks
their predictions against the pinned journal. It applies all 12 child edits
per seed to their actual program prefixes, including rejected edits. For
each of the 36 proposals in each of the six reserved half years it assumes
the most favorable possible outcome for every answer. None of the 216
candidate/window combinations meets all paired requirements, even under
this assumption. No target is read to compute these bounds.

Even if a selector could use a different edit on each case, the maximum
numbers of distinct answers changed from the immediate parent are as follows.

| Seed | 2016 H1 | H2 | 2017 H1 | H2 | 2018 H1 | H2 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 7 | 7 | 6 | 11 | 8 | 5 | 7 |
| 17 | 7 | 4 | 11 | 6 | 4 | 2 |
| 27 | 7 | 3 | 14 | 7 | 4 | 6 |

Five of six windows cannot meet the ten-pair minimum for any seed.
A new selection rule restricted to these outputs cannot resolve that
deficit. A future experiment needs different candidate answers. No evidence
here licenses scoring the remaining window, changing the gate or deploying.
