# Concept layer (card #1187, D217–D220, D246)

Inspectable categories over the physics network's hidden activity. **Read-only**:
a watcher learns concepts from the net's hidden layer; nothing reaches behaviour.
Off by default (the apprentice never holds one), so every existing output is
byte-identical (D30). No fresh seeds spent; tuned and previewed on spent 101–110
only (D14).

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
cargo run --release --bin concepts -- --seed 101 [--recruit 2] [--cap 40]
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

## Marks (pinned before any judged run, D13, D103, D219–D220, D246)
Frozen candidate (`concepts::Life::PINNED`): `Settings { recruit: 2.0, cap: 40 }`,
`first = 3,000`, `new = 1,000`, `SETTLE = 50`. Offline truth tables at end of life
(`step = 4,000`): *centre* (kind of the square stood on) and *view* (commonest
non-empty kind in the 3×3 view, or none). Every mark maps to a mutually exclusive,
exhaustive `Met` / `Unclear` / `Missed` verdict (90% intervals, D12, D103):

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
`recruit` 0.5 / 2 / 8 at cap 40. Chosen: **2, 40** (largest view-purity lift
without hitting the cap everywhere at 0.5). At recruit 8 the lift was +0.03.

Smoke (`--from 101 --seeds 2`) and 10-seed tuning preview (`--from 101 --seeds 10`,
spent seeds only, no verdict, `D14`, `D246`, committed after pinning the `D103`
bars above):

```
Life { settings: Settings { recruit: 2.0, cap: 40 }, first: 3000, new: 1000 }, seeds Some(101)..=Some(110)
 seed  units  viewP  baseV   lift  centP  baseC  stabC  stab1  stab2  food wall  haz none  id
  101     40  0.776  0.647  +0.129  0.970  0.968  0.959  0.990  0.902     6   24    5    5  ok
  102     40  0.728  0.582  +0.146  0.981  0.979  0.981  0.973  0.998     8   23    5    4  ok
  103     40  0.821  0.446  +0.375  0.984  0.984  0.985  0.995  0.965     3   26    2    9  ok
  104     40  0.850  0.503  +0.347  0.957  0.940  0.950  0.976  0.900     0   18   21    1  ok
  105     40  0.885  0.683  +0.202  0.997  0.981  0.998  0.999  0.998    10   19    7    4  ok
  106     40  0.697  0.563  +0.134  0.963  0.949  0.966  0.960  0.980     5   22   12    1  ok
  107     40  0.867  0.846  +0.021  0.984  0.980  0.986  0.994  0.967     7   31    2    0  ok
  108     40  0.794  0.680  +0.114  0.991  0.985  0.992  0.994  0.986     4   20    8    8  ok
  109     40  0.911  0.790  +0.121  0.974  0.974  0.971  0.993  0.925     0   31    9    0  ok
  110     40  0.773  0.641  +0.132  0.942  0.940  0.922  0.951  0.867     0   23   14    3  ok
marks (preview, not a verdict):
  M1a view-purity lift >= 0.05:      +0.172 [+0.116, +0.229] -> met
  M1b food & wall concepts >= 0.80:  7/10 pass, share +0.700 [+0.442, +0.873] -> unclear
  M1  purity combined (worst):       unclear
  M2  centre stability >= 0.90:      +0.971 [+0.959, +0.983] -> met
  M3  watched bit-identical (D30):   10/10 -> met
reported (not scored): view purity 0.810 vs base 0.638; centre purity 0.974 vs base 0.968
reported stability: centre w1 0.983 w2 0.949; view-anchor overall 0.751 (w1 0.834 w2 0.579)
reported view-majority concepts (mean units / seeds>=1): Food 4.3 (7/10), Wall 23.7 (10/10), Hazard 8.5 (10/10), Empty 3.5 (8/10)
reading: none (not a whole judging block)
```

## Not done
Judging on a fresh 200-seed block (requires Nano's direct word, Q88, D14, D189;
`.github/judge/run.sh` and `report.sh` stay parked fail-closed per D243 until a
block is allocated); dashboard wiring (#446); attaching concepts to `Apprentice`
for the word layer (#1191); clone belief as an extra input (Q88).
