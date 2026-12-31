# Should we switch hours?

Keep the original search for this study. On the same 350 complete UCI Bike
Sharing days in 2012, its chosen hour reached 400 rentals on 279 days.
Refreshing evidence daily prevented ten of the proposed search's fifteen
losses, but also gave up nine of its ten gains.

| Policy | Switches | Gains vs original | Losses vs original | Hits |
| --- | ---: | ---: | ---: | ---: |
| Original (B) | 0 | 0 | 0 | 279 |
| All proposals (D) | 191 | 10 | 15 | 274 |
| Check once per period | 0 | 0 | 0 | 279 |
| Check daily | 61 | 1 | 5 | 275 |

## Reproduce locally

Use Python 3.11+ from CTOLoopRust with NOX, PERFIT-Bench, PERFITRSI and
the LLM repositories checked out as siblings. Use the original pinned
`PERFIT-Bench/results/meta-bike-v1.json` described in NOX's
`docs/META_LEARNING.md`. The script checks the panel and campaign lock.
The lock identifies the source searches, not the follow-up selector.

```sh
cargo build --locked --release --manifest-path engines/kee-search/Cargo.toml
python3 -B -m unittest discover -s tests -p 'test_search*.py'
python3 -B tools/search_replay.py --check tests/fixtures/switch-rust.json
```

Omit `--check` to print the report. The check compares the complete saved
bytes. A match confirms reproducibility, not a favorable outcome. BI's
architecture tests also compare the original and proposed hit sequences
against the earlier four-arm study.

## What was compared

For each four-month window, recompute the two expanding-history searches
from scratch with six rules each. Neither gets evaluation labels. Both keep
their proposed hours fixed throughout that window. The extra selector compares
the two hours on the previous 28 calendar days, counting only settled days of
the same type (work or non-work). With fewer than five comparable days, a tie
or a loss, keep the original hour. One selector freezes the evidence at the
start of each window. The other refreshes it before each day's decision.
Both require historical outcomes for **both** hours, even the unchosen one.

The largest concentration of losses was the noon-to-5 pm switch on 29
non-workdays in September–December (two gains, eight losses). We inspected
the earlier results before designing this check. All results are exploratory.
The original seven-day block checks are reported per policy, with no new
correction for testing several policies. Every comparison stayed on hold.
The daily policy uses extra feedback and computation. These figures do not
establish learning efficiency, independent generalization or production gains.

Before trying a different threshold, freeze the selector and compare it with
an original search refreshed on the same schedule and budget. Use independent,
complete weeks with full hourly observations. Keep all preselected weeks,
including losses.
