# Matched editor replay

**Decision: keep the existing hotel model.** This retrospective diagnostic
measures whether the priority rule for trying new models improves. A training
schedule, an editor update and an independently accepted generation are
different units. No generation passed independent acceptance here.

Run `bash scripts/check-portfolio.sh` in CTOLoopRust with the sibling
checkouts, the cached Rust toolchain and PERFIT-Bench Python environment.
The script checks 173 worker submissions, including ten anchor replays.
It verifies ordered local commitments and rechecks the machine-specific
binaries separately. Conditional verification on a shared host provides no
independent custody.

## Why change the design

* [Waiting for Gödel](https://arxiv.org/abs/2612.06167) separates gains on
  the task from ability to improve a fixed target. Each editor here faces
  the same learner family, fitting rows, feedback cohort, protected query
  features, proposal limit and selection criterion.
* [Finite-budget theory of skill editing](https://arxiv.org/abs/2612.48676)
  motivates measuring the information in historical comparisons and the cost
  of using them. Its assumptions are unverified in these business domains.
* [Generalized context transfer](https://arxiv.org/abs/2608.28209) motivates
  transfer across incompatible feature spaces. Our implementation transfers
  ordinal comparisons. It does not reproduce the paper's neural architecture.
* [AIDE²](https://arxiv.org/abs/2609.26457) motivates holding evaluation
  families outside the search. These previously used hotel periods support
  development only. We did not open the reserved filing outcomes.

## Mechanism and limits

Use UCI bank, telecom churn and online shoppers in that order. Historical
source attribution and split definitions are in PERFIT-Bench/OPERATIONS.md
and ACCURACY_TRIAL.md. Only their fitting and validation splits contribute
scores. Do not infer a common historical clock across these archives.
The hotel replay follows [the booking data contract](BOOKING_TRIAL.md).
For each hotel month, training ends at least eight months earlier and
validation uses the cohort four months earlier. Use only property, arrival
weekday, month, booking lead, stay length, arrival day and booking weekday.

KEE learns bivariate frequency tables after training-only octile binning.
Twelve recipes combine four amounts of shrinkage toward the training mean
with three scales for the resulting deviation. For each validation task a
method receives one vote per competing method it beats on squared loss,
minus one per loss. Ties yield zero. Transfer only these twelve integers.
The editor orders by accumulated votes. A second editor greedily covers
sources underserved by earlier choices. The neutral prior uses a fixed
diverse order. Each editor actually tries at most three recipes, choosing
the lowest validation Brier score, breaking ties by recipe ID. NumPy replays
the entire recipe matrix separately. Evaluation scripts check the restricted
outputs and lock decisions before computing query metrics. An unrestricted
audit provides the exact mean over 220 uniformly chosen triples. The local
control receives older full audits after a four-month delay. Its extra
exploration is not free.

## Results on reused development months

September 2016 through June 2017 contained 23,096 bookings. All rankings use
the same 2,176 daily top-decile slots with fractional credit at ties. More
hits and lower Brier loss are preferable.

| Priority rule | Expected hits | Brier loss |
| --- | ---: | ---: |
| Frozen three | 822.022 | 0.181469 |
| Add bank | 821.560 | 0.181401 |
| Add telecom | 822.188 | 0.181503 |
| Add shoppers | 822.188 | 0.181503 |
| Complementary three, all sources | 822.188 | 0.181431 |
| Mean of all triples | 823.531 | 0.181495 |
| Older hotel experience, three | 826.380 | 0.181392 |
| Older hotel experience, one | 827.296 | 0.181275 |
| Existing residual model | 841.363 | 0.176572 |

The last two pooled revisions offered the same three methods in different
order. They chose method 4 each month. Across six source permutations and
both priority rules, no sequence achieved three successive strict hit gains
without Brier regression. The six orders reuse predictions. They are not
independent replications. Accumulating votes changes search order, not the
update algorithm itself.

In follow-up diagnostics, combining the residual model and complementary
three at weights 0.75 and 0.25 yielded 849.364 expected hits but raised
Brier loss to 0.176669. Using the latter only to resolve ties preserved
calibration and reduced hits to 835.4. Keep both variants offline.

## Search costs

The delayed stopping variant receives comparisons only from tried methods.
After two mature comparisons with the same strict winner it tests one
method on the next task. A single-method result cannot supply comparative
feedback. Against the full three-source arm it reduced 30 trials to 22
and retained the same ten winners. Candidate-feature-pair operations on
validation and query rows fell from 2,898,378 to 2,097,774. Each policy
also uses 5,114,340 shared training pair updates across the ten months.
The three source tasks incurred 336,453 training updates and 886,464
candidate-pair operations. The latter alone exceed the 800,604 saved in
one target replay. These counts exclude preprocessing, inference overhead,
review and source acquisition. They do not establish overall CPU savings.
Across the full study all hotel portfolio arms including audit consumed
48,124,398 candidate-pair operations. The existing model performed a
separate 317,224,932 binary feature checks, a different unit.

Use independent new cohorts, matched parent and child runs, signed cost
receipts and the NOX panel custody service for any confirmatory evaluation.
The exploratory comparisons here neither promote an editor nor authorize
live traffic.
