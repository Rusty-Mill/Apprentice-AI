# Concept layer (card #1187, D217–D220, D246, D248, D251, D268)

Inspectable categories over the physics network's hidden activity. **Read-only**:
a watcher learns concepts from the net's hidden layer; nothing reaches behaviour.
Off by default (the apprentice never holds one), so every existing output is
byte-identical (D30). Tuned on spent `101–110` (`D248`) and **judged once on fresh
`6501–6700` (`D251`, `D268`, run `52914931487`): `met`** (stays read-only and off by
default, `D1`, `D218`).

## What a concept is
`src/concepts.rs`: a prototype of hidden activity (centroid), a win count, birth
and last-win step. No name, no type (D7, D8); names are labels `c<id>` (D19).
Rule (local, online, no random draws, no backprop; D2, D33, D35): a step recruits
a concept when none is within `recruit` (squared distance), else the nearest moves
to the running mean of what it won. Never merges or deletes (forgetting stays
visible); `cap` stops recruiting. Input: `Net::hidden` of the physics net
(`physics::input`: view + action; two hidden layers of 64, as `bin network`),
trained on the same life (`FIRST_STEPS = 3,000` in World 1 on `seed`, then
`NEW_STEPS = 1,000` in World 2 on `seed + 10,000`). The learner never sees cells;
the `Ledger` gets the view only to score offline (D16).

## Run
Single-seed export (for the growth dashboard, #446; wiring is a later change):
```sh
cargo run --release --bin concepts -- --seed 101 [--recruit 2] [--cap 80]
```
writes `runs/concepts/concepts.json` (snapshot every 25 steps: per concept id,
name, wins, share, birth, last win, top-3 driving hidden units, majority truth,
purity, centroid).

Multi-seed evaluation and shard aggregation (`D246`):
```sh
cargo run --release --bin concepts -- --from 101 --seeds 2               # smoke
cargo run --release --bin concepts -- --from 101 --seeds 10 --out DIR    # tuning preview + CSV
cargo run --release --bin concepts -- --merge DIR --from F --seeds 200   # fail-closed shard merge
```

## Marks (pinned before any judged run, D13, D103, D219–D220, D246, D248)
Frozen candidate (`concepts::Life::PINNED`): `Settings { recruit: 2.0, cap: 80 }`
(updated from `cap: 40` before any fresh-seed allocation, `D248`), `first = 3,000`,
`new = 1,000`, `SETTLE = 50`. Offline truth tables at end of life (`step = 4,000`):
*centre* (kind of the square stood on) and *view* (commonest non-empty kind in the
3×3 view, or none). Every mark maps to a mutually exclusive, exhaustive
`Met` / `Unclear` / `Missed` verdict (90% intervals, D12, D103):

1. **M1 purity (`M1 = worst(M1a, M1b)`):**
   - **M1a view-purity lift (`>= +0.05`):** per seed, raw proportion lift
     `lift = purity(Truth::View) − base_rate(Truth::View)` in `[0, 1]`, scored
     across seeds by `Interval::mean(&lifts).at_least(0.05)` (`lo >= 0.05` →
     `Met`, `hi < 0.05` → `Missed`, else `Unclear`). *Centre* purity and its base
     rate are reported alongside, not scored (the centre is almost always empty).
   - **M1b Food- and Wall-majority concepts (`>= 0.80` seed share):** a seed
     passes iff at `step = 4,000` at least one concept has *view*-truth majority
     `Food` and at least one has *view*-truth majority `Wall`; scored across seeds
     by `Interval::share(hits, n).at_least(0.80)` (Wilson 90% CI: `lo >= 0.80` →
     `Met`, `hi < 0.80` → `Missed`, else `Unclear`). Concept counts and seed
     presence per majority kind (`Food`, `Wall`, `Hazard`, `Empty`) are reported.
   - **Combined M1:** `Met` iff both `M1a` and `M1b` are `Met`; `Missed` if either
     is `Missed`; `Unclear` otherwise.
2. **M2 stability (`>= 0.90`):** of later wins of a concept after `SETTLE = 50`
   wins, the share keeping its anchored majority *centre* kind
   (`Ledger::stability().unwrap_or(0.0)`), scored across seeds by
   `Interval::mean(&stabilities).at_least(0.90)` (`lo >= 0.90` → `Met`,
   `hi < 0.90` → `Missed`, else `Unclear`). Reported alongside (not scored):
   per-world-change centre stability (World 1 `0..3,000` vs World 2
   `3,000..4,000`) and *view*-truth post-`SETTLE` stability (`overall`, `w1`, `w2`).
3. **M3 no behaviour regression:** per seed, watched and unwatched network
   parameters match bit-for-bit (`f64::to_bits`, D30), deterministic 2-way verdict
   (`identical == n` → `Met`, `< n` → `Missed`), plus unit test
   `watching_leaves_the_life_unchanged` and unchanged `tests/golden.rs`.

**Overall reading (`D103` strict precedence, printed only on an allocated 200-seed
judging block):**
1. `M3 == Missed` → **Missed** (`regression: watcher altered the life (D30 bug, stop)`).
2. `M3 == Met` and (`M1 == Missed` or `M2 == Missed`) → **Missed** (`fix the piece, D151; stays read-only and off by default`).
3. `M3 == Met`, none `Missed`, and (`M1 == Unclear` or `M2 == Unclear`) → **Unclear**.
4. `M1 == Met`, `M2 == Met`, and `M3 == Met` → **Met** (`passes purity, stability and bit-identity; stays read-only and off by default, D1, D218`).

## Tuning on spent seeds 101–110 (disclosed; no verdict)

Initial `recruit` sweep at `cap = 40` (`D220`) picked `(2.0, 40)`. Before any
fresh 200-seed judging block was allocated (`BLOCKS = &[]`, `Q88`), diagnosing
the `7/10` `Food`-majority seed share at `(2.0, 40)` on spent `101–110` showed two
compounding bottlenecks:

1. **Early `cap = 40` ceiling saturation (`steps 155–577` of `4,000`):** because
   `Concepts::win` never merges or deletes and stops recruiting at `cap`, `cap = 40`
   filled in the first 4%–14% of life while the physics net's hidden units were
   still in early transient movement (`seed 104: step 280`, `seed 109: step 155`,
   `seed 110: step 354`). On seed `104`, all `86/86` `Food`-dominant steps occurred
   *after* `cap_at = 280` (`0` before); on seed `110`, `67/79` occurred after
   `cap_at = 354`; on seed `109`, `12/12` occurred after `cap_at = 155`.
2. **`RandomAgent` + `dominant(view)` crowding and tie-breaking:** border/interior
   walls and hazards outnumber the `5` single-tile food items for a non-seeking
   `RandomAgent`, and `Iterator::max_by_key` breaks 1-vs-1 `Food` (`2`) vs `Hazard`
   (`3`) ties in favour of `Hazard` (leaving only `12/4,000` `Food`-dominant steps
   on seed `109`).

Full 9-row `recruit × cap` grid on spent seeds `101–110` (`first = 3,000`,
`new = 1,000`, all `M3` bit-identity `10/10`, disclosed per `D13`, `D248`):

| `recruit` | `cap` | `M1a` view-purity lift `[90%]` | `M1b` `Food` & `Wall` seeds | `M2` centre stability `[90%]` | View-anchor stability | Mean units (`Food` / `Wall` / `Haz` / `None`) |
|--:|--:|---|---|---|---|---|
| `0.5` | `40` | `+0.134 [+0.082, +0.185]` | `8/10` (`+0.800 [+0.541, +0.931]`) | `+0.964 [+0.947, +0.981]` | `0.706` | `6.3 / 24.2 / 6.1 / 3.4` |
| `2.0` | `40` | `+0.172 [+0.116, +0.229]` | `7/10` (`+0.700 [+0.442, +0.873]`) | `+0.971 [+0.959, +0.983]` | `0.751` | `4.3 / 23.7 / 8.5 / 3.5` |
| `8.0` | `40` | `+0.074 [+0.018, +0.131]` | `1/10` (`+0.100 [+0.023, +0.348]`) | `+0.971 [+0.962, +0.980]` | `0.656` | `0.1 / 7.8 / 0.9 / 0.5` |
| `0.5` | `80` | `+0.180 [+0.129, +0.230]` | `8/10` (`+0.800 [+0.541, +0.931]`) | `+0.964 [+0.948, +0.981]` | `0.733` | `9.7 / 49.2 / 14.5 / 6.6` |
| `2.0` | `60` | `+0.204 [+0.151, +0.256]` | `9/10` (`+0.900 [+0.652, +0.977]`) | `+0.969 [+0.952, +0.986]` | `0.783` | `6.1 / 36.9 / 11.9 / 5.1` |
| **`2.0`** | **`80`** | **`+0.232 [+0.179, +0.284]`** | **`9/10` (`+0.900 [+0.652, +0.977]`)** | **`+0.978 [+0.968, +0.988]`** | **`0.812`** | **`8.7 / 47.5 / 17.7 / 6.1`** |
| `2.0` | `120` | `+0.260 [+0.202, +0.317]` | `10/10` (`+1.000 [+0.787, +1.000]`) | `+0.982 [+0.974, +0.991]` | `0.861` | `12.7 / 72.2 / 28.2 / 6.9` |
| `2.0` | `160` | `+0.273 [+0.215, +0.331]` | `9/10` (`+0.900 [+0.652, +0.977]`) | `+0.990 [+0.984, +0.996]` | `0.917` | `17.2 / 95.5 / 39.4 / 7.9` |
| `8.0` | `80` | `+0.074 [+0.018, +0.131]` | `1/10` (`+0.100 [+0.023, +0.348]`) | `+0.971 [+0.962, +0.980]` | `0.656` | `0.1 / 7.8 / 0.9 / 0.5` |

Chosen (`D248`): **`recruit = 2.0, cap = 80`** (`Settings::PINNED` / `Life::PINNED`),
lifting `M1b` from `7/10` → `9/10` (`M1a` `+0.172` → `+0.232`, `M2` `0.971` → `0.978`,
view-anchor stability `0.751` → `0.812`) without over-fragmenting into >100 units.

10-seed tuning preview for `Life::PINNED` (`--from 101 --seeds 10`, spent seeds
only, no verdict, `D14`, `D246`, `D248`):

```
Life { settings: Settings { recruit: 2.0, cap: 80 }, first: 3000, new: 1000 }, seeds Some(101)..=Some(110)
 seed  units  viewP  baseV   lift  centP  baseC  stabC  stab1  stab2  food wall  haz none  id
  101     80  0.868  0.647  +0.221  0.983  0.968  0.977  0.998  0.922     7   46   19    8  ok
  102     80  0.830  0.582  +0.248  0.992  0.979  0.996  0.994  0.998    11   47   14    8  ok
  103     80  0.839  0.446  +0.393  0.988  0.984  0.984  0.998  0.960    11   41   11   17  ok
  104     80  0.885  0.503  +0.382  0.948  0.940  0.937  0.974  0.891     3   38   38    1  ok
  105     80  0.909  0.683  +0.226  0.992  0.981  0.999  1.000  0.997    18   48    9    5  ok
  106     80  0.796  0.563  +0.233  0.980  0.949  0.976  0.969  0.984     9   47   20    4  ok
  107     80  0.900  0.846  +0.054  0.984  0.980  0.990  1.000  0.963    20   54    3    3  ok
  108     80  0.888  0.680  +0.208  0.993  0.985  0.993  0.996  0.988     7   47   16   10  ok
  109     80  0.913  0.790  +0.123  0.978  0.974  0.966  0.989  0.936     0   62   18    0  ok
  110     80  0.869  0.641  +0.228  0.967  0.940  0.961  0.992  0.910     1   45   29    5  ok
marks (preview, not a verdict):
  M1a view-purity lift >= 0.05:      +0.232 [+0.179, +0.284] -> met
  M1b food & wall concepts >= 0.80:  9/10 pass, share +0.900 [+0.652, +0.977] -> unclear
  M1  purity combined (worst):       unclear
  M2  centre stability >= 0.90:      +0.978 [+0.968, +0.988] -> met
  M3  watched bit-identical (D30):   10/10 -> met
reported (not scored): view purity 0.870 vs base 0.638; centre purity 0.980 vs base 0.968
reported stability: centre w1 0.991 w2 0.955; view-anchor overall 0.812 (w1 0.922 w2 0.627)
reported view-majority concepts (mean units / seeds>=1): Food 8.7 (9/10), Wall 47.5 (10/10), Hazard 17.7 (10/10), Empty 6.1 (9/10)
reading: none (not a whole judging block)
```

## Judged result on 6501–6700 (`Life::PINNED` `cap = 80`, D251, D268)

Judge run **`52914931487`** (`https://github.com/Rusty-Mill/Apprentice-AI/actions/runs/52914931487`,
draft run-only PR `#149`, left unmerged per `D203`, `D243`; PR runner head
`7d5cf9f514bcc793d402c743536268a74bd2a4c2`, tested merge candidate
`77e530d6bd31443eff0f1b343cf03e5ff7c64295` from `shard-0`), `200/200` seeds merged
(`6501–6700` **SPENT once**, `D14`), offline cross-OS Windows `--merge` byte-identical
to Linux `report.txt` (`D30`, `D241`). Candidate: `concepts::Life::PINNED`
(`Settings { recruit: 2.0, cap: 80 }`, `first = 3,000`, `new = 1,000`, `SETTLE = 50`,
marks unrecast `D13`):

```text
marks (verdict):
  M1a view-purity lift >= 0.05:      +0.231 [+0.215, +0.247] -> met
  M1b food & wall concepts >= 0.80:  177/200 pass, share +0.885 [+0.843, +0.917] -> met
  M1  purity combined (worst):       met
  M2  centre stability >= 0.90:      +0.978 [+0.976, +0.980] -> met
  M3  watched bit-identical (D30):   200/200 -> met
reported (not scored): view purity 0.868 vs base 0.637; centre purity 0.982 vs base 0.962
reported stability: centre w1 0.994 w2 0.955; view-anchor overall 0.810 (w1 0.901 w2 0.678)
reported view-majority concepts (mean units / seeds>=1): Food 7.5 (177/200), Wall 48.6 (200/200), Hazard 18.6 (195/200), Empty 5.4 (185/200)
reading: met: concept layer passes purity, stability and bit-identity (#1187); stays read-only and off by default (any dashboard or behaviour wiring is its own card/PR, D1, D218)
```

## Not done
Fresh judging block `6501–6700` is now **SPENT once** (`D268`, `.github/judge/{run,report}.sh`
remain parked fail-closed on `main` per `D203`, `D243`). Still separate: growth
dashboard wiring (`#446`); clone belief / believed-map as an extra concept input
(second half of `Q88`); any `D1` default flip onto `Apprentice` (needs its own PR
and Nano's OK).
