# Daily hotel review experiment

**Keep the incumbent.** Two new rules were evaluated in ten chronological
updates on the same public development archive as [the original trial](BOOKING_TRIAL.md).
The property specialist improved expected hits at both hotels. Its overall
advantage over the incumbent is uncertain and it finished 1.55 hits behind
the strongest historical comparator. The learned blend trailed both. No
customer intervention or economic return was measured.

## Reproduction

Run `bash scripts/check-property.sh` from CTOLoopRust with the same sibling
checkouts, local archive, cached Rust dependencies and Python 3.13 environment
as the original trial. It writes into a fresh directory under target. The
verifier checks the report against a fixed SHA-256 and both panels against
the original worker's input and prediction digests. To also reproduce the
original experiment and its separate monthly screens run
`bash scripts/check-booking.sh`. The original control log is now mandatory.

LLM-KG checks every booking month, line identity and repeated source before
either run. PERFIT-Bench supplies identical chronological splits. The archive
contains no immutable reservation ID. The distinct panel keeps the last row
per full-row digest, refitting from the start. This cannot resolve revisions
or provide independent unseen evaluation.

Each panel initializes on eight months. Learning uses only complete months
at least four calendar months old with outcomes settled before the cutoff.
LLM-MemShare checks the purpose, recipient, plan, eligible dates and parent
chain for this public replay. These checks do not issue customer grants.
LLM-Runner sends only compressed training counts, features without outcomes
and delayed rewards to Rust. NOX independently recomputes policy weights,
predictions, daily allocations and rewards within the local evaluator.
Independent production acceptance is still outstanding.

## Rules and results

BI computes each property's daily share of the incumbent queue, including
fractional ties, then reranks within that capacity. The specialist scores
the six existing experts by property precision minus property Brier loss.
Each month's contribution is scaled by slots / (slots + 50). Zero capacity
provides no signal. The learner discounts past weights in log space with
decay 0.95 and rate 12. The blend applies decay 0.85 and rate 30 to the same
property rewards for uniform, pooled long memory and specialist predictions.
The five prior policies were retained as controls. The shared queue column
shows how much allowing capacity transfers changes the result.

| Policy | Fixed City | Fixed Resort | Fixed total | Shared total | Brier | Distinct fixed |
|---|---:|---:|---:|---:|---:|---:|
| Incumbent | 720.50 | 83.73 | 804.23 | 804.23 | 0.177933 | 659.59 |
| Uniform | 749.63 | 78.83 | 828.45 | 847.30 | 0.177180 | 698.37 |
| Recent | 746.31 | 83.16 | 829.46 | 845.13 | 0.177336 | 692.44 |
| Long | 759.59 | 81.62 | 841.21 | 864.74 | 0.177596 | 676.31 |
| Prior adaptive | 742.42 | 85.16 | 827.58 | 839.11 | 0.177373 | 681.23 |
| Specialist | 751.83 | 87.83 | 839.66 | 847.47 | 0.177650 | 708.43 |
| Blend | 747.28 | 84.83 | 832.11 | 844.23 | 0.177381 | 689.99 |

| Period | Mature feedback months | Rows | Incumbent | Long | Specialist | Blend |
|---|---:|---:|---:|---:|---:|---:|
| Sep 2016 | 5 | 2,588 | 66.99 | 55.74 | 62.07 | 57.15 |
| Oct | 6 | 2,371 | 84.06 | 87.91 | 90.00 | 90.67 |
| Nov | 7 | 2,249 | 78.87 | 73.06 | 69.57 | 70.57 |
| Dec | 8 | 2,162 | 99.15 | 100.74 | 105.87 | 98.07 |
| Jan 2017 | 9 | 3,317 | 110.54 | 130.29 | 128.92 | 130.71 |
| Feb | 10 | 2,883 | 107.67 | 125.50 | 115.00 | 123.00 |
| Mar | 11 | 1,995 | 71.86 | 71.32 | 71.36 | 72.13 |
| Apr | 12 | 1,866 | 66.82 | 67.74 | 65.45 | 62.17 |
| May | 13 | 2,219 | 67.27 | 72.08 | 78.25 | 76.47 |
| Jun | 14 | 1,446 | 51.00 | 56.83 | 53.17 | 51.17 |

The specialist beat the incumbent in six of ten months. PERFITRSI's 2,000
paired two-month moving-block draws give a descriptive 95% interval of
−0.09 to +3.72 extra hits per 100 reviews. Dropping any single month gives
+0.92 to +2.28. The distinct panel improves by 48.84 expected hits in 1,877
slots, with a descriptive interval of +0.17 to +4.49 per 100. Neither analysis
corrects for development reuse or choosing among multiple policies.

## Compute and evidence

LLM-KEE shares 21 unique prefix tables across 30 update sites. The paired
benchmark alternates ABBA and BAAB by month with the same input and checks
exact output parity. Each of 36 panel-months logs four comparator invocations
and a separate dense invocation with both new policies enabled. LLM-CLAW
checks all 432 events against the fixed report. For an archived measurement,
pass the retained digest as the second argument to
`tools/verify_property.py WORKDIR [JOURNAL_SHA256]`. Fresh run times vary.
Local digests detect drift and do not attest the operator or machine.

The first raw evaluation measured 359,580 µs for 20 original worker calls
and 221,407 µs for 20 equivalent dense calls. Ten combined property calls
used 116,935 µs. Orchestration and review used 5,843,432 µs. Worker time
includes startup and serialization. This comparison excludes compilation,
archive loading and warmup. The reviewer dominates end-to-end compute.
Journal SHA-256 for this run was
`43fa601a5b9ccd14430cf84050454a556d268ada3c19246b7acb78a8fee60bac`.

A fresh replay reproduced the complete report byte for byte. Its raw
evaluation measured 378,144 µs versus 256,098 µs for the same 20 calls per
implementation. Across the two runs this reduced worker CPU by 32.3–38.4%.
The second journal digest was
`3821e51fdc2362eda0e2247ee39e5f1b4a024014a871919e0e2f9cb20ab1721d`.

These monthly updates leave the learning algorithm fixed. L5 still requires
three parent-linked learning-rule improvements on independent unseen data,
independent sustained acceptance with real models and production storage,
and verified live Shadow, Canary, promotion and recovery.
