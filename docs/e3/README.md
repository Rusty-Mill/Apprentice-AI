# E3 out-of-view remembered-food map navigation & LLM-swap mark (card #1738, D145, D147, D239, D240, D262, D265, D266, D272, Q92)

**Status:** built off by default in `src/e3.rs` and `src/bin/e3.rs`, with exact `D103`
200-seed numeric bars, `D12` paired estimator, and the `101–110` `(map_gain,
word_decay)` tuning grid **pinned below before running any seeds** (`D13`, `D212`,
`D262`, `D265`; resolves `Q92`). Authorized under `D240` (`[stated]`, lifting `D4`
narrowly for `#1735`, `#1736`, and `#1738`). **Off by default** (`D1`, `D30`):
`Apprentice` defaults, `Table::today()`, `src/caregiver.rs` (`D44`),
`src/mentor.rs`, `src/plug.rs` (`D56`), `tests/golden.rs`, and `tests/routing.rs`
remain untouched and byte-identical.

Fresh 200-seed judging block **`7301–7500` is SPENT once** (`D266`, `D272`, judge run
`52914974480` on draft PR `#166`, left unmerged so `.github/judge/{run,report}.sh`
remain parked fail-closed on `main` per `D203`, `D243`): **pinned reading `met`**
(`M1 = -42.0% [-43.6%, -40.3%]`, `M2a = -42.0%`, `M2b = 200/200`, `M3 = -42.3%`,
`M4 = 200/200`, `M5a = +0.000`, `M5b = 200/200`; stays off by default, `D1`; next
unallocated fresh block remains `7501+`, `D14`, `D189`).

## Why

Card `#1736` (`src/e1.rs`) proved behavioural comprehension **from sight** (1-step
orienting when the named thing is inside the 3x3 view). Card `#1738` is the final
card of the thin companion milestone `MC` (`D238`–`D240`, `docs/conversation/README.md`
E3):

> **E3 "Food" out of view:** *"The person says the food word while no food is in
> view; the apprentice goes to food it remembers. → the word reaches memory (maps),
> not only sight … steps to food after the food word `>= 30%` fewer than control.
> Probes only when food is out of view and on its map, and it isn't already heading
> there; hunger reported at each probe."*

## Mechanism (`Q92` -> option `(b)`, `D2`, `D7`, `D8`, `D16`, `D18`, `D24`, `D33`, `D147`, `D262`, `D265`)

### 1. Deterministic `Memory::known_beliefs()` (`src/memory.rs`, `D30`, `D241`)

`Memory` (`src/memory.rs`) exposes a pure read-only accessor
`known_beliefs(&self) -> Vec<(Pos, Belief)>` collecting active wake-relative
candidate squares across `contexts[active].map.known()`, `fast.keys()`, `working`,
and `contexts[active].seen.keys()`, **sorted by `(pos.y, pos.x)` and deduplicated**,
retaining `(pos, belief)` where `explain(pos)` has `source != Source::Unknown`.
This reuses `Memory`'s sleep `meal_replays = 5`, `Patterns` regrowth anticipation,
context-map switching, and `Memory::forget_maps` (`D245`) with zero shadow
coordinate table and zero `HashMap` `RandomState` float-order dependence.

### 2. `S_4`-symmetric sensory-imagery projection (`foveated_belief_input`)

Each known `(pos, belief)` (`belief: [f64; 4]` over the 4 raw unlabelled sensory
channels) is projected into the 42-input foveated perceptual space at
`gaze::Settings::PINNED` (`focus = 3.0, surround = 0.0`, `D256`):

```text
x_mem[0..16]  = 0.0   (or surround * known_neighbour_belief if surround > 0.0)
x_mem[16..20] = focus * belief
x_mem[20..36] = 0.0
x_mem[36..42] = [0, 0, 0, 0, 0, 1]   (Action::Rest)

h_mem(pos) = net.hidden(&x_mem)
c_mem(pos) = concepts.nearest(&h_mem(pos))
r(word, pos) = c_mem(pos).map_or(0.0, |c| words.match_concept(word, c))
```

Zero `Cell` enum lookup, zero `Word -> Cell` or `Concept -> Cell` table, and `100%`
invariance under all `4! = 24` `S_4` sensory-channel permutations.

### 3. Local working-memory word goal trace into `Apprentice::plan` (`D2`, `D33`)

`E3Mind` (`src/e3.rs`, off by default, implementing `Agent` + `Mind`) wraps
`Learner` (`Setting::default().mind(seed).routed(e1::companion_table())`) +
`(Net, foveal Concepts, Words)` at fixed pinned settings (`concepts = 2.0 / 80`,
`words = 0.05 / 0.0 / 1.0`, `gaze = 0.25 / 3.0 / 0.0`, `e1.orient_gain = 1.0`,
`D248`, `D253`, `D256`, `D263`) plus `e3::Settings { map_gain, word_decay }`:

- Hearing an unpointed `Target::Here` utterance `w` (`Words::step(..., None)`, zero
  query self-teaching) sets `active_goal = Some((w, 1.0))` (decaying `trace *=
  word_decay` after each `act`, cleared below `0.05` or on `Event::Ate`,
  `outcome.slept`, or `new_world()`).
- While `active_goal = Some((w, trace))`:
  - Across `K` known squares `(pos_i, belief_i)`, squares with `r(w, pos_i) >
    mean_known_r` receive `u_word(pos_i) = map_gain * trace * (r(w, pos_i) -
    mean_known_r)` via transient `Apprentice::set_map_bonus` (set **only** when
    non-empty; `Apprentice.map_bonus` is `None` by default and cleared immediately
    after `plan(obs, hunger)`, executing **zero float arithmetic** when `None`,
    `D30`).
  - In-view walkable cardinals receive `e1.orient_gain * trace * (r_dir -
    mean_walkable_r)` via `Apprentice::set_dir_bonus` (set **only** when non-zero).

## Bush-world upbringing & strict E3 probe protocol (`docs/conversation § Marks`, `D24`, `D145`, `D265`)

- **Two-world bush upbringing (`life::bushes()`, `Regrowth::InPlace { delay: 30 }`):**
  `first = 3,000` steps on `seed`, then `new = 1,000` steps on `seed + 10,000`, with
  `ScriptedPerson` naming shared-attention `Target::Gaze` (**no LLM in the judged
  loop**, `D145`). Because upbringing uses only `Target::Gaze`, `(Sim, Learner, Net,
  Concepts)` trajectories and World 2 candidate snapshots are bit-identical across
  all arms.
- **Strict 3-part E3 probe eligibility filter (`docs/conversation § Marks`):** at
  World 2 step `t` (before `step_sim`), `(Sim_t, E3Mind_t)` qualifies iff:
  1. **Out of view:** `!obs.view.contains(&Cell::Food)` (Chebyshev distance `>= 2`);
  2. **On its map and reachable:** at least one grid square `p` outside the 3x3 view
     holds `Cell::Food` in `sim.grid()` **and**
     `mind.believes(wake_rel(p)) == Some(Cell::Food)` within walkable shortest-path
     distance `<= 20` on `sim.grid()`;
  3. **Not already heading there:** a silent action on a clone (`silent_clone.act(&obs)`)
     is **not** `Action::Move(dir)` decreasing walkable shortest-path distance toward
     any square `q` (`q != sim.pos()`) where `mind.believes(wake_rel(q)) ==
     Some(Cell::Food)`; `hunger` (`((80.0 - energy) / 80.0).clamp(0.0, 1.0)`) is
     recorded and reported at every probe.
- **Sampling & episode scoring (`MAX_PROBES_PER_SEED = 12`, `MAX_PROBE_STEPS = 40`):**
  select up to `12` evenly spaced snapshots `eligible[k * len / count]` per seed; on
  each cloned `(Sim, E3Mind)` snapshot, deliver the probe utterance (`Target::Here`)
  at probe step `0` and step up to `40` steps, recording `steps_to_food in 1..=40` =
  first step where `!outcome.slept && (outcome.event == Event::Ate ||
  sim.observe().here() == Cell::Food)` (else `40`), averaged across the seed's
  selected probes.

## CLI (`src/bin/e3.rs`)

```sh
cargo run --release --bin e3 -- [--seed 101] [--map-gain G] [--word-decay D] [--llm-a CMD] [--llm-b CMD] [--out DIR]
cargo run --release --bin e3 -- --from 101 --seeds 2               # smoke
cargo run --release --bin e3 -- --from 101 --seeds 10 [--map-gain G] [--word-decay D] [--out DIR]
cargo run --release --bin e3 -- --merge DIR --from F --seeds 200   # fail-closed shard merge
```

## Pinned `D103` 200-seed marks (pinned before any run, `D12`, `D13`, `D103`, `D145`, `D147`, `D151`, `D239`, `D265`)

1. **M1 E3 out-of-view steps-to-food reduction (`D12`, `D145`, no LLM in judged loop):**
   canonical `D12` paired geometric change
   `Interval::change(&steps_random, &steps_honest).at_most(-0.30)` (90% CI upper end
   `<= -0.30`, i.e. `>= 30%` fewer steps to food than paired `RandomPerson` control;
   paired raw step difference `Interval::mean(&(steps_honest - steps_random))`,
   `steps_silent`, non-food distractor `steps_distractor` (`vocab[Wall]`), and mean
   probe `hunger` reported alongside per `D12` and `docs/conversation § Marks`).
2. **M2 `D239` stateless frozen-LLM swap & leak gate (`M2 = worst(M2a, M2b)`):**
   - **M2a swapped E3 reduction (`Translator A -> Translator B`):**
     `Interval::change(&steps_random, &steps_swapped).at_most(-0.30)` when
     `"please go to the food"` is translated by swapped `Translator B` (sharing only
     harness `WordTable`).
   - **M2b swapped leak control (`Words::zero_all()` with `Translator B` in place):**
     deterministic 2-way (`n/n -> Met`, `< n -> Missed`): `steps_swapped_leak`
     matches `steps_silent` bit-for-bit (`f64::to_bits`) with identical probe action
     trajectories on every seed.
3. **M3 World 1 → World 2 frozen-link E3 transfer (`D151`):** snapshotting `(Net,
   Concepts, Words)` at `step = 3,000` (zero World 2 perceptual/concept/word updates
   while `Memory` maps World 2's bushes), paired change
   `Interval::change(&steps_frozen_random, &steps_frozen_honest).at_most(-0.15)` (90%
   CI upper end `<= -0.15`).
4. **M4 five deterministic `D147` + map-dependence grounding invariants (`2-way: n/n -> Met, < n -> Missed`):**
   per seed all five hold:
   - `(1)` *Relabel:* bijective birth permutation of `Word(u8)` gives
     `f64::to_bits`-identical `steps_honest` and identical probe action trajectories.
   - `(2)` *Single-word lesion:* `zero_word(vocab[Food])` matches `steps_silent` and
     silent probe action trajectories bit-for-bit while sparing non-`Food` weights
     (`f64::to_bits`) and upbringing `sleeps`/`meals`.
   - `(3)` *Unheard word:* unspoken `Word` outside `vocab` matches `steps_silent` and
     silent probe action trajectories bit-for-bit.
   - `(4)` *Scripted leak control:* `Words::zero_all()` matches `steps_silent` and
     silent probe action trajectories bit-for-bit.
   - `(5)` *Map-wipe dependence (`D245`, `D265`):* calling
     `Memory::forget_maps(Rates::default())` on each probe clone empties
     `known_beliefs()` (`0` map bonuses emitted for `vocab[Food]` at step `0`,
     matching map-wiped silent step-`0` action bit-for-bit; `steps_map_wiped`
     reported alongside).
5. **M5 non-language upbringing guard & `D30` default-off bit-identity (`M5 = worst(M5a, M5b)`):**
   - **M5a upbringing `sleeps` guard (`docs/conversation § Marks`):** paired raw
     difference `sleep_diff = sleeps_e3 − sleeps_plain` (`plain` =
     `Setting::default().mind(seed)` across the exact same two `life::bushes()`
     worlds), `Interval::mean(&sleep_diffs).at_most(0.50)` (90% CI upper end
     `<= +0.50`).
   - **M5b default-off bit-identity (`D30`):** deterministic `n/n` check that silent
     `E3Mind` at `map_gain == 0.0, orient_gain == 0.0` matches
     `Setting::default().mind(seed)` bit-for-bit (`sleeps`, `meals`,
     `surprise().to_bits()`, `believes(p)`), and `tests/golden.rs` and
     `tests/routing.rs` stay unchanged.

**Overall `D103` reading precedence** (printed only on an allocated 200-seed judging block):
1. `M4 == Missed || M5b == Missed` → **`Missed`** (`"regression: grounding or D30 bit-identity failed (stop)"`)
2. Any of `M1, M2, M3, M5a == Missed` → **`Missed`** (`"missed: E3 out-of-view map navigation missed pinned mark(s); fix the piece (D151), stays off by default"`)
3. None `Missed` and any of `M1, M2, M3, M5a == Unclear` → **`Unclear`** (`"unclear: no mark missed, at least one 90% interval straddles its bar (D14, D151)"`)
4. All five `Met` → **`Met`** (`"met: E3 out-of-view map navigation and D239 stateless LLM swap pass (#1738); stays off by default (D1)"`)

## Pre-registered `101–110` tuning rule (`D13`, `D265`)

- Keep `concepts::Settings::PINNED` (`2.0 / 80`), `words::Settings::PINNED`
  (`0.05 / 0.0 / 1.0`), `gaze::Settings::PINNED` (`0.25 / 3.0 / 0.0`), and
  `e1::Settings::PINNED` (`orient_gain = 1.0`) fixed.
- Smoke on spent seeds `101–102` first, then evaluate `(map_gain, word_decay) in
  {1.0, 2.0, 4.0} × {0.90, 0.95}` (`6` rows) on spent seeds `101–110` only (every
  row disclosed below, labelled spent seeds, no verdict).
- **Pick rule:** require `M2b`, `M4`, and `M5b` `10/10` and `mean(sleep_diff) <= 0.50`,
  then maximize `min(-change_m1.mid, -change_m2a.mid, -change_m3.mid)`, breaking
  ties toward **smaller** `map_gain` and **smaller** `word_decay`, frozen as
  `e3::Settings::PINNED` / `e3::Life::PINNED`.

## Disclosed spent-seed smoke & `101–110` tuning grid (preview, no card verdict, `D13`, `D14`, `D265`)

- **Smoke (`101–102`, spent seeds, `map_gain = 2.0, word_decay = 0.90`):**
  `eligible_seeds = 2/2` (`12.0` selected of `249.0` eligible World 2 snapshots/seed,
  `mean_hunger = 0.327`), `steps_honest = 5.79` vs `steps_random = 13.17`,
  `steps_silent = 14.62`, `steps_distractor(Wall) = 14.62`, `steps_swapped = 5.79`,
  `steps_map_wiped = 16.88`, `M1 = -52.2% [-53.7%, -50.6%]` (raw diff
  `-7.375 [-9.089, -5.661]` steps), `M2a = -52.2% [-53.7%, -50.6%]`, `M2b = 2/2`,
  `M3 = -50.0% [-57.2%, -41.6%]`, `M4 = 2/2`, `M5a = +0.000 [+0.000, +0.000]`,
  `M5b = 2/2`.
- **Pre-registered 6-row tuning grid on spent seeds `101–110` (`n = 10`, preview, no card verdict):**
  across every row, `eligible_seeds = 10/10` (`12.0` evenly spaced snapshots of
  `257.1` eligible World 2 snapshots/seed), `mean_hunger = 0.356`,
  `steps_silent = 15.04`, `M2b = 10/10`, `M4 = 10/10` (`5/5` grounding +
  `forget_maps` invariants), `M5a = +0.000 [+0.000, +0.000]`, and `M5b = 10/10`.

| `(map_gain, word_decay)` | `honest` | `random` | `distractor` | `map_wiped` | `M1` change (raw diff) | `M2a` swapped (`A -> B`) | `M3` frozen (`W1 -> W2`) | `min(-M1, -M2a, -M3)` |
|---|---:|---:|---:|---:|---|---|---|---:|
| `(1.0, 0.90)` | `8.11` | `14.59` | `15.36` | `21.47` | `-42.2% [-51.0%, -31.8%]` (`-6.483`) | `-42.2% [-51.0%, -31.8%]` | `-40.6% [-50.7%, -28.4%]` | `40.6%` |
| `(1.0, 0.95)` | `8.16` | `14.41` | `15.50` | `20.54` | `-41.1% [-50.1%, -30.5%]` (`-6.250`) | `-41.1% [-50.1%, -30.5%]` | `-41.2% [-51.1%, -29.3%]` | `41.1%` |
| **`(2.0, 0.90)` (`PINNED`)** | **`7.88`** | **`14.94`** | **`15.73`** | **`21.08`** | **`-44.5% [-53.2%, -34.3%]` (`-7.058`)** | **`-44.5% [-53.2%, -34.3%]`** | **`-41.8% [-51.9%, -29.5%]`** | **`41.8%`** |
| `(2.0, 0.95)` | `7.88` | `15.21` | `15.77` | `20.49` | `-45.5% [-53.9%, -35.6%]` (`-7.325`) | `-45.5% [-53.9%, -35.6%]` | `-41.7% [-51.9%, -29.3%]` | `41.7%` |
| `(4.0, 0.90)` | `7.86` | `15.34` | `15.78` | `20.85` | `-46.7% [-54.1%, -38.1%]` (`-7.483`) | `-46.7% [-54.1%, -38.1%]` | `-40.8% [-50.7%, -29.0%]` | `40.8%` |
| `(4.0, 0.95)` | `7.86` | `15.18` | `15.78` | `20.21` | `-46.4% [-53.0%, -38.8%]` (`-7.325`) | `-46.4% [-53.0%, -38.8%]` | `-40.1% [-49.9%, -28.4%]` | `40.1%` |

- **Frozen candidate & judged block (`D265`, `D266`, `D272`):**
  `e3::Settings::PINNED = Settings { map_gain: 2.0, word_decay: 0.90 }`
  (`e3::Life::PINNED`) maximizes `min(-change_m1.mid, -change_m2a.mid, -change_m3.mid) = 41.8%`
  while satisfying `M2b = 10/10`, `M4 = 10/10`, `M5b = 10/10`, and
  `mean(sleep_diff) = +0.000 <= 0.50`, locked to `BLOCKS = &[(7301..=7500, Life::PINNED)]`
  in `src/bin/e3.rs` (`D266`).

## Judged result on 7301–7500 (`Life::PINNED` `map_gain = 2.0, word_decay = 0.90`, D266, D272)

Judge run **`52914974480`** (`https://github.com/Rusty-Mill/Apprentice-AI/actions/runs/52914974480`,
draft run-only PR `#166`, left unmerged per `D203`, `D243`; PR runner head
`e853d43554080b1f62e181ac45692fea8ca95bdc`, tested merge candidate
`562ed3d2d5d3286c5bcaaef014604a13d6096957` from `shard-0`), `200/200` seeds merged
(`7301–7500` **SPENT once**, `D14`), offline cross-OS Windows `--merge` byte-identical
to Linux `report.txt` (`D30`, `D241`). Candidate: `e3::Life::PINNED` (`map_gain =
2.0, word_decay = 0.90`, marks unrecast `D13`; `199/200` seeds had eligible World 2
E3 snapshots, with seed `7445` having `0` eligible snapshots):

```text
e3: seeds 7301..=7500 (n=200, allocated 200-seed judging block, map_gain=2.00, word_decay=0.90)
  probes: eligible_seeds=199/200  mean_probes=11.9 (of 232.4 eligible)  mean_hunger=0.354
  steps (<= 40): honest=8.76  random=15.68  silent=16.36  distractor(Wall)=16.40  swapped=8.76  map_wiped=23.50  frozen_honest=8.66  frozen_random=15.66
  M1  E3 steps change vs random (bar <= -30%): -42.0% [-43.6%, -40.3%] -> met  (raw diff -6.928 [-7.321, -6.534] steps)
  M2a D239 swapped (A->B) change (bar <= -30%): -42.0% [-43.6%, -40.3%] -> met
  M2b D239 swapped zero_all leak == silent:   200/200 -> met  (M2 overall: met)
  M3  W1->W2 frozen-link change  (bar <= -15%): -42.3% [-44.0%, -40.5%] -> met
  M4  D147 + forget_maps grounding (5/5):     200/200 -> met
  M5a sleeps_e3 - sleeps_plain   (bar <= +0.50): +0.000 [+0.000, +0.000] -> met
  M5b D30 default-off bit-identity:           200/200 -> met  (M5 overall: met)
  card #1738 reading: met — met: E3 out-of-view map navigation and D239 stateless LLM swap pass (#1738); stays off by default (D1)
```

Fresh judging block `7301–7500` is now **SPENT once** (`D272`); `e3` stays off by
default (`D1`), and the next unallocated fresh high-water mark remains **`7501+`**
(`D14`, `D189`).
