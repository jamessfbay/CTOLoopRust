# Recovering missing amendment links

**Decision: retain the parent.** Three development proposals share one parent.
Zero generations advanced. The [review queue study](DISCLOSURE_TRIAL.md) has
a different outcome and its decision stands.

The business task is to reconstruct a missing reference for filing review.
Given an amendment with its previous accession hidden, pick exactly one earlier
filing. Only an exact accession match earns credit. This measures link recovery.
It cannot establish financial returns, purchase intent or saved analyst hours.

## Reproduce offline

From CTOLoopRust run `bash scripts/check-linkage.sh`. Use sibling checkouts,
a cached locked Rust toolchain, and Python 3.11+ with NumPy (tested with
3.13 and NumPy 2.6.0). The default interpreter is in PERFIT-Bench/.venv.
Set PYTHON to an absolute interpreter path to override it. The script requires
the existing PERFIT-Bench/data/disclosure/offerings.csv.gz, SHA-256
`b41e49d0dd3ef0bfa34286c9c31023bae132e1bf2e1c8d5766a14850d1b3cff6`.

Source: Weio, [US Private Fundraises: SEC Form D Filings](https://huggingface.co/datasets/weio-ops/sec-form-d/tree/4c185803226e8adb1891935e8fa452e1a6d06357),
CC BY 4.0 per publisher. Derived from SEC filings. We filtered the historical
archive, encoded comparisons and aggregated results. No raw rows are published.
Filing dates have day precision. This snapshot cannot establish when a
correction was available or separate affiliated entities with different CIKs.

## What was compared

* PERFIT-Bench selects each primary CIK's first eligible D/A from 2011 onward,
  with 2–64 candidates from strictly earlier dates, most recent first.
  The limit retains the newest 64. Same-day filings are excluded. A missing
  answer remains in the denominator. Cases and candidate documents are disjoint.
* LLM-Runner sends masked comparisons to LLM-KEE. Search uses 15,329 cases
  from 2011–14 with forward validation on 2013 and 2014. The parent fits one
  equality field and falls back to the newest filing. All fits chose first sale
  date. Candidate methods append a fitted rule with up to two or three tests,
  optionally requiring a unique match. Eight methods use loss penalties of
  4 or 16. A separate four-method search vetoes any loss during fitting.
  Search ranks by inner wins minus four times losses. The best inner scores
  were 0, 0 and −2. Exploratory scoring confers no acceptance.
* The first arm has twelve equality tests. The second adds original filing
  type and two age bands (335–395 and 275–455 days). The third uses these
  features with the training veto. Paired fits use the same deterministic
  approximately 80% subsets for seeds 7, 17 and 27. NOX separately recomputes
  search, rules and predictions in NumPy on this host.
* PERFITRSI evaluates each half year in 13 time groups. All seeds must clear
  the paired gate against recency, sale date and the parent. Requirements
  include at least ten discordant pairs, no lost correct answers and a
  one-sided group sign test with a six-look correction. Repeated exploration
  on 2015 makes these diagnostics unsuitable as confirmatory tests.

## Results

Each seed gave the same counts. Counts below are for one pass, without pooling seeds.

| 2015 development | H1 hits / 1,437 | H2 hits / 1,237 | Wins vs parent | Losses vs parent |
| --- | ---: | ---: | ---: | ---: |
| Newest filing | 1,271 | 1,088 | — | — |
| Parent / first sale date | 1,290 | 1,108 | 0 | 0 |
| Original | 1,294 | 1,107 | 6 | 3 |
| Expanded | 1,294 | 1,107 | 6 | 3 |
| Expanded with training veto | 1,290 | 1,108 | 0 | 0 |

Of 276 parent errors, 28 correct links were absent from the candidates.
In 219 further cases a newer candidate satisfied every original test satisfied
by the true filing. Added features reduced that number to nine. The optimistic
upper bound therefore rose from 29 to 239 potentially recoverable errors.
That bound allows different rules for every case. The learned rule did not
change. The training veto selected no additional rule for any seed.

For the 8,075 cases across 2016–18, the pipeline skipped target extraction
and scoring. Against the parent, even perfect answers on every changed
prediction could add at most **0, 0, 2, 2, 0, 1** wins in chronological
half years for either of the first two proposals. The veto changed none.
Every window fails even this upper bound. Feature access and local archive
custody preclude claiming an independent blind test. No cases after 2018
were constructed. Future development should test how to choose among
competing matches on earlier folds before opening any fresh evaluation.

## Evidence boundary

The report digest is
`c9f0465cbec53da88f159391dc97524a5344245389146d94cc6f8b2bd025cf55`
(SHA-256 of canonical JSON without the trailing newline). The script checks
source pins, the local binary digest in the event log, event order and report
bytes in a new target/linkage.* directory. CPU and elapsed times vary and are
excluded from the digest. They are process totals, unsuitable for comparing
per-generation learning efficiency. These local checks do not authenticate
an independent reviewer. No real model service, production database, traffic,
promotion or rollback was tested. An L5 claim still requires three accepted
successors with strictly increasing efficiency on fresh, independently held
panels and the separately authorized production evidence.

## Follow-up experiment with field differences

Run `bash scripts/check-contrast.sh` with the same cached inputs. This is
development on the same dated archive credited above. It preserves the original
case order, answer boundary, parent, paired fit seeds, groups and decision
thresholds. No reserved answers were scored. The original replay remains
separately reproducible with `bash scripts/check-linkage.sh`.

The Rust learner compares each proposed filing with the parent's answer. Each comparison records fields
gained and lost. The training table counts correct alternatives and counts
each threatened correct parent answer at most once per pattern. A switch
requires exactly one qualifying alternative. Ties keep the parent.
Training support ranges over 2, 5 and 10 and loss penalties over 4, 16 and
100001. Selection maximizes wins minus four losses across forward validation
in 2013 and 2014, breaking ties by fewer losses and then enumeration order.

The 27-field arm adds equality tests for six nonzero financial or count fields,
four text fields, and two comparisons for nondecreasing amount sold and
investor count. The adaptive arm chooses among nine subsets of the 27 fields
using the same validation objective. Each subset retains the first sale bit.
NOX independently reconstructs the training tables, inner scores and every
prediction using a second implementation in the same local environment.

| 2015 wins / losses vs parent | Seed 7 | Seed 17 | Seed 27 | Largest possible wins in any masked half year vs parent |
| --- | ---: | ---: | ---: | ---: |
| Original 12 fields | 0 / 0 | 0 / 0 | 0 / 0 | 2 |
| 15 with timing and filing type | 0 / 0 | 1 / 0 | 0 / 0 | 2 |
| All 27 fields | 0 / 0 | 0 / 0 | 0 / 0 | 0 |
| Adaptive subset | 0 / 0 | 1 / 0 | 1 / 3 | 3 |

**Hold all four.** The best possible paired result against the parent in
each masked window falls short of ten discordant pairs. There is no basis
to open the labels. The adaptive search selected different subsets for
each seed. Seed 27 gained two without loss on the inner folds but lost three
in the first half of 2015, then gained one in the second half. A useful
next experiment is to test whether the same decision rule survives changes
in training support across years before considering it for a fresh panel.
No seed is an independent replication of another seed on the same cases.

The original contrast report digest was
`ddc4258234b5ffc4d1a5fb8f516c52f245c6b578ff673019d640d57ac7b791d9`.
The replay checks this digest and the ordered journal, including every fit
input and output. The machine-specific binary digest is checked against
the current executable separately. Both checks are local. No candidate
was inherited and no per-generation efficiency increase was established.

## Performance and search coverage

Use the same offline inputs from the previous section. Run the scripts from CTOLoopRust.

```sh
bash scripts/check-contrast.sh
../PERFIT-Bench/.venv/bin/python -IB tools/time_contrast.py
../PERFIT-Bench/.venv/bin/python -IB ../BI/scripts/decision_performance.py
```

The current contrast report digest is
`7a200ac68c2b9cd9fa7996e2528586e52a47027cd033610d3e2ad8726b7c944c`.
Three source digests changed. The checker validates the current complete report
and its journal. It also separately compares all fields except the source map,
and all twelve fit inputs, predictions and recomputations, against digests
taken from the original experiment before optimization.

Rust updates its tables only after the current fold has been scored. For each
projection a bit represents each of the nine support and penalty settings.
A second qualifying option clears the switch for that setting, including
duplicate options. NOX separately groups equal comparisons with frequency
weights and evaluates each distinct accepted set once per fold. CTOLoopRust
partitions each query by half year once.

| Local adaptive comparison | Reference median | Optimized median |
| --- | ---: | ---: |
| Rust subprocess, including startup and pipes | 45.73 ms | 22.44 ms |
| NOX recomputation | 468.29 ms | 111.63 ms |

LLM-Runner ran reference, optimized, optimized, reference per seed with
identical input bytes. All responses were byte-identical. Each median uses
six observations across the same three seeds. Timing excludes data preparation
and the final gate. These measurements do not establish production latency or
a learning efficiency gain across successive generations.

### Can any selection of the existing answers pass?

LLM-KG groups exact prediction vectors, preserving option ambiguity.
Across the 81 parameter combinations per seed, the numbers of different
vectors on development plus masked queries were 13, 13 and 14. In total
161 of 243 runs returned the parent unchanged. PERFITRSI computes the
upper bound by taking the union of positions changed by any of the 243
vectors, counting each position once. Even a hypothetical chooser that
knew the correct answer cannot gain on an unchanged position.

| 2016–18 half years, chronological | H1 2016 | H2 2016 | H1 2017 | H2 2017 | H1 2018 | H2 2018 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Most changes by a single policy | 5 | 3 | 6 | 5 | 2 | 4 |
| Union of changed cases | 10 | 5 | 12 | 8 | 5 | 6 |
| Groups reachable by the union | 6 | 5 | 8 | 5 | 5 | 5 |

No individual policy meets the ten-pair minimum in any window. The union
also fails in five windows due to insufficient cases or time groups.
Seven winning groups are necessary with zero losses and six corrected looks.
The remaining window proves no gain. None of the 8,075 answers was scored.
A future learner must be able to propose answers outside the union of these
fixed predictions. The audit supplies no authority to open fresh labels.
