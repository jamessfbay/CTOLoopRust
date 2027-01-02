# Archived study — Operations A/B on three development panels

> **Historical evidence only.** The methods, recommendations and receipt
> hashes below describe the retired experiment. The current tools do not
> use small language models or their scores. See the
> [offline trial instructions](../README.md#offline-operations-and-hotel-trials).

**Only shoppers gained hits with Qwen.** B gained 22 expected hits in
472 slots and reduced Brier loss. Bank hits tied while Brier worsened.
Churn converged to identical probabilities. These are reused development
panels with zero acceptance credit.

| Domain | Arm | Expected hits / slots | Precision | Brier loss |
|---|---|---:|---:|---:|
| Bank | A | 543.7235772357724 / 823 | 0.6606604826680101 | 0.26694941762862945 |
| Bank | B | 543.7235772357724 / 823 | 0.6606604826680101 | 0.27090249869482536 |
| Churn | A and B | 48 / 63 | 0.7619047619047619 | 0.08078303261427315 |
| Shoppers | A | 126 / 472 | 0.2669491525423729 | 0.16575768387712425 |
| Shoppers | B | 148 / 472 | 0.3135593220338983 | 0.1644935444669248 |

| B − A | Hits | Precision | Brier | Changed scores | Positive block deletions |
|---|---:|---:|---:|---:|---:|
| Bank | 0 | 0 | +0.003953081066195907 | 8238/8238 | 0/10 |
| Churn | 0 | 0 | 0 | 0/630 | 0/10 |
| Shoppers | +22 | +0.04661016949152541 | −0.0012641394101994552 | 4725/4725 | 10/10 |

Deleting one block gave zero precision differences on bank and churn.
Shopper differences ranged from +0.042249417249417276 to +0.05725235849056609.

## Decisions

All nine unordered shortlists differed by policy. Seven late winners
differed. Letters are local to each menu. Each cell gives ranked letters,
the two policies in that order, then the winning letter and policy.
P retains the parent. Digits index fields from one in the following orders.
The number after the slash is smoothing.

* Bank uses success, failure, previous, pdays.
* Churn uses complaints, calls, sms, tenure, failures, distinct, seconds.
* Shoppers uses ProductRelated, ProductRelated_Duration, Administrative,
  Administrative_Duration, Informational, Informational_Duration, weekend.

| Round | A rank sum | B Qwen |
|---|---|---|
| Bank 1 | CF 4321/20 1234/10 → F 1234/10 | CA 4321/20 2341/20 → P 1234/20 |
| Bank 2 | CA 4321/10 2341/10 → P 1234/10 | AF 3412/20 3412/80 → P 1234/20 |
| Bank 3 | FA 3412/2 3412/10 → P 1234/10 | BA 4231/20 4123/20 → P 1234/20 |
| Churn 1 | FB 1234567/10 2134567/20 → F 1234567/10 | FA 1234567/10 2345671/20 → F 1234567/10 |
| Churn 2 | FB 1234567/5 2134567/10 → F 1234567/5 | EB 1234567/20 2134567/10 → P 1234567/10 |
| Churn 3 | FD 1234567/2 123456/5 → F 1234567/2 | CD 123457/10 1234567/2 → D 1234567/2 |
| Shoppers 1 | ED 1234567/40 123456/20 → E 1234567/40 | DC 123456/20 7654321/20 → C 7654321/20 |
| Shoppers 2 | ED 1234567/80 123456/40 → E 1234567/80 | ED 7654321/40 765432/20 → D 765432/20 |
| Shoppers 3 | CD 7654321/80 123456/80 → D 123456/80 | DE 76543/20 765432/40 → E 765432/40 |

## Protocol fixed before grading

Both arms share Main's LLM-designed proposal grammar. B alone uses a local
model for shortlisting. The search is bounded to three feedback rounds.
Each arm starts from its domain's primary order at smoothing 20 and inherits
only its own late winner. There is no online training or separate online
large model in execution or replay.

* The pinned PERFIT loaders verify the three archives. Bank and churn use
  `operations_trial.split`. Shopper months remain Feb–Sep, Oct and Nov–Dec.
  Only validation is halved. Bank keeps source order. Churn and October
  shoppers group equal full feature maps, sort by the SHA-256 digest of
  `["operations-ab-v1", features]` and cut nearest half, earlier on ties.
  Train / early / late / test sizes were 24712 / 4119 / 4119 / 8238,
  1905 / 307 / 308 / 630 and 7056 / 274 / 275 / 4725 respectively.
* The stride is one plus consecutive parent retentions. In order, rotate
  left by the stride, swap the first and stride-offset fields (restore all
  missing fields in primary order instead if incomplete), reverse, drop the
  stride-th field from the end, multiply or floor-divide smoothing by
  2 raised to the stride (minimum one). Positions wrap. Skip empty orders,
  the parent and duplicates. On a stall skip prior offers and parents too.
  Fill to six using rotations of edited, primary and restored orders with
  higher, lower then current smoothing. The runner source hash in
  `protocol.json` fixes the exact enumeration.
* BI's `operations_rank.fit_predict` fits only the original train rows.
  `operations_trial.capacity` gives fractional expected hits at floor(n/10)
  slots. Brier is mean squared probability error. Each early rank is one
  plus the count strictly better on that metric. A takes the two lowest
  sums. B sees only these integer pairs in a fixed prompt, rotated through
  A–F six times. The runner checks width 2048, IDs 32–37 and six finite
  logits per reply. B takes the two largest inverse-mapped mean raw logits.
  No rows, policy names or generated text enter this exchange.
* All six plans are saved before any late evaluation in a round. Only the
  parent and two picks compete on late hits, then lower Brier. Exact ties
  favor the parent, then earlier original letter. Shortlist ties also use
  earlier letters. All trajectories and six prediction vectors are frozen
  before test grading. Sensitivity deletes one of ten blocks without
  refitting or reselection, chronological for bank and full-feature hash
  for the others, using `operations_trial.sensitivity`.

The panels have been used for development before. They are **not independent
tests**. Reusing both validation halves permits overfitting. Block deletion
is descriptive and cannot establish generalization or causal impact.
No reserved or production data, acceptance credit or deployment authorization.

## Cost and local verification

Each arm used 18 early fits, 9 late fits and one final fit per domain,
84 fits per arm. A used zero model calls. B used nine local Qwen3-1.7B
Q8_0 CPU invocations, six real decodes each, with no prompt cache.
The 54 decodes cost 211.065377876 seconds including process and model
startup (bank 51.704281167, churn 80.649564917, shoppers 78.711531792).
Other work through grading took 9.508324624 seconds across both arms.
Total wall time through sealing was 220.58290075 seconds. OpenMP warned
about temporary file sizing. Every batch exited successfully.

The original receipt in `target/operations-ab.z2imypuy` has seal
`53ce196e97aa45629a2921355f56074dd3b289e4d554e65f59211287abec9d8f`.
Current checks compare the splits, plans, decisions, final policies,
predictions and grades with hashes derived from arm A of this receipt.

Read-only replay took 14.946534375 seconds with zero decodes. It rechecked
the inputs and reproduced the split digests, prompts, plans, decisions,
predictions, grades, sensitivity and manifest. All 12 focused tests passed.
The receipt preserves raw stdin and stdout per decision. Logits and timing
are recorded observations. Replay checks their integrity against the
external seal and recomputes downstream results. The seal is SHA-256 of
the canonical manifest without its trailing newline, not a signature.

* `protocol.json` binds code, archives, Python, model and executable hashes.
* `freeze.json` binds all pre-grade files with
  `870deacef3f0ea4af4d77f0b7ebcf98d86d426b5793ce8452e471b0b3a062380`.
* `results.json` SHA-256 is
  `65ec78abe56deda5f78cf70013feb0cca50a5f33878603846b58232af5624273`.
