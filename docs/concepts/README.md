# Concept layer (card #1187, D217-D220)

Inspectable categories over the physics network's hidden activity. **Read-only**:
a watcher learns concepts from the net's hidden layer; nothing reaches behaviour.
Off by default (the apprentice never holds one), so every existing output is
byte-identical (D30). No fresh seeds spent; tuned on spent 101-110 only (D14).

## What a concept is
`src/concepts.rs`: a prototype of hidden activity (centroid), a win count, birth
and last-win step. No name, no type (D7, D8); names are labels `c<id>` (D19).
Rule (local, online, no random draws, no backprop; D2, D33, D35): a step recruits
a concept when none is within `recruit` (squared distance), else the nearest moves
to the running mean of what it won. Never merges or deletes (forgetting stays
visible); `cap` stops recruiting. Input: `Net::hidden` of the physics net
(`physics::input`: view + action; two hidden layers of 64, as `bin network`),
trained on the same life. The learner never sees cells; the `Ledger` gets the
view only to score offline (D16).

## Run
`cargo run --release --bin concepts -- --seed 101 [--recruit 2] [--cap 40]`
writes `runs/concepts/concepts.json` (snapshot every 25 steps: per concept id,
name, wins, share, birth, last win, top-3 driving hidden units, majority truth,
purity, centroid) for the growth dashboard (#446; wiring is a later change).

## Marks (pinned before any judged run; none run yet)
Truth tables, offline only: *centre* (kind of the square stood on) and *view*
(commonest non-empty kind in the 3x3 view, or none).
1. **M1 purity.** Win-weighted purity under *view* truth beats the one-concept
   base rate (commonest truth's share), paired per seed, D12 reading; and at least
   one concept with a Food majority and one with a Wall majority. *Centre* purity
   is reported with its base rate, not scored (the centre is almost always empty).
2. **M2 stability.** Of later wins of a concept after 50 wins (`SETTLE`), the share
   keeping its anchored majority centre kind; reported per world change.
3. **M3 no regression.** Watched life is bit-identical to unwatched (test).

## Tuning on spent seeds 101-110 (disclosed; no verdict)
`recruit` 0.5 / 2 / 8 at cap 40. Chosen: **2, 40** (largest view-purity lift
without hitting the cap everywhere at 0.5). Recruit 2, view purity vs base,
seeds 101-110: 0.777/0.647, 0.728/0.582, 0.821/0.446, 0.850/0.503, 0.886/0.683,
0.697/0.563, 0.867/0.846, 0.794/0.680, 0.911/0.790, 0.773/0.641 (mean lift
+0.11). At recruit 8 the lift is +0.03. Centre purity 0.94-0.997 and stability
0.92-0.998, but centre base rate is high, so neither says much. Food/Wall majority
concepts exist in snapshots (inspect `majority`), not yet tallied per seed.

## Not done
Judging (needs a fresh block and Nano's direct word, Q88); dashboard wiring;
clone belief as an input; per-seed M1 interval.
