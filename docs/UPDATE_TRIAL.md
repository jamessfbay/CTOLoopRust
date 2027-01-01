# Transferring a delayed weight update

Keep the delayed local rule as the development baseline. Six source orders
produced zero sequences of three strict gains. One guarded sequence beat
the baseline at its endpoint on the hotel development set. The same rule
did not establish general transfer on the other domains.

## Replay

Run `bash scripts/check-update.sh` from CTOLoopRust with the sibling
checkouts and cached data, Rust dependencies and PERFIT-Bench Python
environment used for [the portfolio study](PORTFOLIO_TRIAL.md).
Build the two LLM-KEE workers first with `bash scripts/check-portfolio.sh`.
The update script builds only the local Rust editor. It writes a fresh
journal and report in target/update.*. NOX independently reconstructs
programs and forecasts with fractions on the same host. The final checker
pins sources, worker digests for the run, ordered events and the report.
This checks repeatability locally. It provides no external custody.

## What the editor learns

For anchor score A and portfolio score B, measure the cross product
sum((10000Y-A)(B-A)) and spread sum((B-A)^2) after labels mature. The
baseline clips their pooled ratio to [0,1] and uses it as the weight on B.
Zero spread returns A. Each new domain can append a step toward either
endpoint. The newest source's residual gradient sets direction. Try closing
1/16, 1/4 and 1/2 of the remaining gap, in that order. Keep the first best
strict reduction in summed domain-average Brier loss over the source prefix.
Log every attempt. A failed step leaves the program unchanged. Search
quantizes weights to millionths and loss changes to trillionths. Final
predictions use exact rational weights and round down to integer scores.

The guarded variant estimates the weight from all but the most recent
mature feedback block. The transferred formula must lower Brier loss on
that block to qualify for use. Refit on all available feedback and apply
the qualified formula or the baseline. This extra check was introduced
after inspecting the unguarded development results.

The same fit and tuning blocks feed the residual learner and the frozen
three-recipe portfolio. Hotel inputs use the original booking protocol
with four months of feedback delay. For bank, churn and shoppers, use
only training and validation from the existing loaders. Divide training
into roughly 60% fit, 20% tuning and 20% feedback. Churn uses grouped
hashing. The other two use archive order. Split feedback into two blocks
for the guard. The block indices in these three tasks are synthetic and
carry no historical availability claim. Validation supplies source
residuals or the destination score. For each destination evaluate both
orders of the other two sources. The search request excludes the destination.
The driver can access all development labels. Never treat these partitions
as independent or as newly collected evidence.

## Results

The 10 hotel months share 23,096 bookings and 2,176 daily queue slots.
Higher fractional expected hits and lower Brier loss are preferred.

| Model or update | Expected hits | Brier loss |
| --- | ---: | ---: |
| Residual anchor | 841.363 | 0.176572 |
| Delayed baseline | 863.364 | 0.176413 |
| Guarded bank | 862.452 | 0.176413 |
| Guarded bank then shoppers | 864.095 | 0.176280 |
| Guarded bank then shoppers then churn | 864.095 | 0.176284 |

That order was the only guarded endpoint beating the baseline on both
metrics. No unguarded endpoint did. Adding churn increased loss at equal
hits. In the other six cross-domain checks four unguarded endpoints raised
loss. All six guarded endpoints matched their local baseline, including
cases where a transfer would have helped one metric.

Reusing identical source prefixes reduced Rust domain-loss evaluations
from 216 to 132. Each of 15 distinct searches compares the incumbent
and three proposals. The cache key binds ordered moments and parent
program. NOX recomputes the full prefix for verification. The 16 prediction
commitments matched the uncached run. This saving excludes fitting,
inference, checking, and orchestration. A single lineage still pays for
all its searches. There is no claim of lower total runtime, paid compute
or higher learning efficiency across generations.

Independent acceptance remains 0/3. The search grammar and selection
algorithm remain fixed. Production requires independent custody, matched
parent runs on fresh panels, signed cost and runtime receipts, live model
and database evidence, shadow traffic, canaries, promotion and verified
recovery as described in NOX/docs/META_LEARNING.md. This replay does not
contact production or grant any release authority.
