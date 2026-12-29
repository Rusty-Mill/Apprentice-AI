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

## Not done
Judging on a fresh 200-seed block (requires Nano's direct word, Q88, D14, D189;
`.github/judge/run.sh` and `report.sh` stay parked fail-closed per D243 until a
block is allocated); dashboard wiring (#446); attaching concepts to `Apprentice`
for the word layer (#1191); clone belief as an extra input (Q88).
