# E3 out-of-view remembered-food map navigation & LLM-swap mark (card #1738, D145, D147, D239, D240, D262, Q92)

**Status:** docs-first v1 design (`D41`, `D212`, `D262`; resolves `Q92`), authorized
under `D240` (`[stated]`, lifting `D4` narrowly for `#1735`, `#1736`, and `#1738`
now that `#1187`, `#1191`, `#1193`, `#1735`, and `#1736` are built). **Off by
default** (`D1`, `D30`): `Apprentice` defaults, `Table::today()`,
`src/caregiver.rs` (`D44`), `src/mentor.rs`, `src/plug.rs` (`D56`),
`tests/golden.rs`, and `tests/routing.rs` remain untouched and byte-identical.

No code or seeds are run in this design PR (`D13`, `D14`, `D189`, `D212`); `#1738`'s
build PR (`src/e3.rs` + `src/bin/e3.rs`) pins the exact single `D103` estimator,
numeric bars, and `101–110` tuning grid before running any seeds.

## Why

Card `#1736` (`src/e1.rs`) showed behavioural comprehension **from sight** (1-step
orienting when the named thing is inside the 3x3 view). Card `#1738` is the final
card of the thin companion milestone `MC` (`D238`–`D240`, `docs/conversation/README.md`
E3):

> **E3 "Food" out of view:** *"The person says the food word while no food is in
> view; the apprentice goes to food it remembers. → the word reaches memory (maps),
> not only sight … steps to food after the food word `>= 30%` fewer than control.
> Probes only when food is out of view and on its map, and it isn't already heading
> there; hunger reported at each probe."*

And under `D147` and `D239`:
- **Zero built-in symbol or category cheats (`D16`, `D18`, `D147`):** no `Word ->
  Cell`, `Concept -> Cell`, or string table inside the mind; `Apprentice`'s legacy
  4-`Cell`-kind `told`/`lexicon` routes (`Route::Word`, `Route::WordToModel`,
  `Route::ViewToWords`, `Route::Meaning`) remain cut (`D260`).
- **Stateless frozen-LLM swap (`D239`):** teaching through stateless `Translator A`
  and swapping to stateless `Translator B` (`"find food"`, `"go to food"`) must
  still navigate to remembered out-of-view food, while `Words::zero_all()` with
  `Translator B` still in place must abolish the gain.

## Scope boundary across `MC` / `M4` / `M6` (`D148`, `D238`–`D240`, `D262`)

| Card | Owns | Leaves untouched / defers |
|---|---|---|
| `#1187`–`#1193` | `Concepts` (`2.0 / 80`, `D248`), `Words` (`0.05 / 0.0 / 1.0`, `D253`), `gaze` (`0.25 / 3.0 / 0.0`, `D256`) | Planner actions |
| `#1735` (`src/talk.rs`) | `Person`, stateless `Translator`, `WordTable`, `transcript.jsonl`, bit-for-bit replay (`D259`) | Learning rules & planner actions |
| `#1736` (`src/e1.rs`) | In-view E1 behavioural directional comprehension + `D239` swap (`D260`, `D261`) | Out-of-view map memory lookup |
| **`#1738` (`docs/e3`, next `src/e3.rs`, `src/bin/e3.rs`)** | Off-by-default E3 top-down sensory-imagery readout over `Memory`'s known squares (`Q92(b)`), decaying working-memory word goal trace into `Apprentice::plan`, strict out-of-view bush-world E3 probes, `D239` swap + `D147` / `forget_maps` grounding (`D262`) | Default `Apprentice`, `Table::today()`, E2 `Action::Say` (`#1737`), E4 tasks (`#1739`), M5 transfer (`#1740`, all held in `M6` per `D240`) |

## Mechanism (`Q92` resolved -> option `(b)`, `D2`, `D7`, `D8`, `D16`, `D18`, `D24`, `D33`, `D147`, `D262`)

### 1. Why top-down sensory-imagery readout over `Memory` (`Q92(b)`) beats episodic concept-id tags (`Q92(a)`)

In a bush world (`life::bushes()`, `Regrowth::InPlace { delay: 30 }`, `D24`), food
has stable places worth remembering on the map — but immediately after eating a bush,
the apprentice senses that square as `Cell::Empty`. A naive last-seen episodic
concept-id tag per square (`Q92(a)`) would immediately overwrite the eaten bush with
an `Empty` concept unless it duplicated sleep consolidation, meal replay, regrowth
timing, and context-map switching in a shadow coordinate store.

Instead, `Memory` (`src/memory.rs`) is already the apprentice's single spatial store:
- Sleep consolidation replays meal squares `meal_replays = 5` extra times so an eaten
  bush stays remembered as food in `Context.map`;
- `Patterns` (`Source::Pattern`) anticipates bush regrowth timing;
- Context recognition switches maps across worlds (`active`); and
- `Memory::forget_maps` (`carry::wipe` arm `M`, `D245`) wipes maps cleanly.

In `#1738`'s build PR, `Memory` gains a pure read-only accessor
`known_beliefs(&self) -> Vec<(Pos, Belief)>` returning active known wake-relative
squares where `explain(pos)` has `source != Source::Unknown`, **sorted
deterministically by `(pos.y, pos.x)`** so floating-point sums never depend on
`HashMap` `RandomState` (`D30`, `D241`).

### 2. `S_4`-symmetric sensory-imagery projection (`foveated_belief_input`)

Each known `(pos, belief)` (`belief: [f64; 4]` over the exact same 4 raw unlabelled
visual channels as `one_hot(cell)`) is projected into the foveal input space using
`gaze::Settings::PINNED` (`focus = 3.0, surround = 0.0`, `D256`):

```text
x_mem[0..16]  = 0.0   (or surround * known_neighbour_belief if surround > 0.0)
x_mem[16..20] = focus * belief
x_mem[20..36] = 0.0
x_mem[36..42] = one_hot(Action::Rest)

h_mem(pos) = net.hidden(&x_mem)
c_mem(pos) = concepts.nearest(&h_mem(pos))
r(word, pos) = c_mem(pos).map_or(0.0, |c| words.match_concept(word, c))
```

- **Zero `Cell` enum lookup, zero `Word -> Cell` or `Concept -> Cell` table, and
  `100%` invariance under all `4! = 24` `S_4` sensory-channel permutations.**

### 3. Local working-memory word goal trace into `Apprentice::plan` (`D2`, `D33`)

Because out-of-view food lies `>= 2` Chebyshev steps away around walls, a 1-step
directional bonus would expire before reaching the bush. When `CompanionMind` hears
an unpointed `Target::Here` utterance `word` (`Words::step(..., None)`, zero query
self-teaching):

1. It activates a local working-memory word trace `(active_word = Some(word),
   trace = 1.0)` that decays by `trace *= word_decay` after each step (`word_decay
   in (0.0, 1.0)`, cleared when `trace < 0.05` or on `Event::Ate`, `outcome.slept`,
   or `new_world()`).
2. On each step while `active_word` is active, across all `K` active known map
   squares `(pos_i, belief_i)` (`mean_known_r = (1 / K) * sum_i r(word, pos_i)`):
   ```text
   u_word(pos_i) = map_gain * trace * max(0.0, r(word, pos_i) - mean_known_r)
   ```
3. Non-zero `(pos_i, u_word(pos_i))` bonuses enter `Apprentice::plan`'s square
   utility via an off-by-default transient per-step map-bonus hook (`None` by
   default, zero float arithmetic when `None` so default `Apprentice` and
   `tests/golden.rs` remain bit-for-bit identical, `D30`).
4. `Apprentice::plan`'s Dijkstra search (`horizon = 20`, `discount = 0.97`)
   naturally routes around remembered walls (`b[Wall] > 0.5`), respects learned
   hazard `toll`, and hands off smoothly to `#1736`'s in-view `orient_gain` once the
   bush enters the 3x3 view. Whenever `word` is unheard, lesioned (`zero_word`), or
   wiped (`zero_all()`), or maps are wiped (`forget_maps`), `u_word == 0.0`
   everywhere and actions match the silent mind bit-for-bit.

## Bush-world upbringing & strict E3 probe protocol (`docs/conversation § Marks`, `D24`, `D145`, `D262`)

- **Two-world bush upbringing (`life::bushes()`, `Regrowth::InPlace { delay: 30 }`):**
  `first = 3,000` steps in World 1 on `seed`, then `new = 1,000` steps in World 2 on
  `seed + 10,000`, with `ScriptedPerson` naming shared-attention `Target::Gaze`
  (`Voice(0)`, **no LLM in the judged loop**, `D145`).
- **Identical trajectories & probe snapshots across arms:** Because upbringing uses
  only `Target::Gaze` teaching (`active_word = None`) and legacy mentor routes are
  cut, honest `ScriptedPerson` and `RandomPerson` arms follow **bit-for-bit identical
  `(Sim, Learner, Net, Concepts)` trajectories**, differing only in `Words`. Every
  candidate World 2 snapshot `(Sim_t, CompanionMind_t)` is therefore 100% identical
  across honest, `RandomPerson`, swapped, frozen, and lesioned arms.
- **Strict 3-part E3 probe eligibility filter (`docs/conversation § Marks`):** a
  World 2 snapshot at step `t` qualifies as an E3 probe iff:
  1. **Out of view:** `obs.view` contains zero `Cell::Food` (`Chebyshev distance >= 2`);
  2. **On its map and reachable:** at least one grid square `p` outside the 3x3 view
     currently holds `Cell::Food` in `sim.grid()` **and**
     `mind.believes(wake_rel(p)) == Some(Cell::Food)` within walkable shortest-path
     distance `<= 20` (`Drives::default().horizon`);
  3. **Not already heading there:** a silent step on a cloned mind does **not** pick
     a first move along any shortest walkable path toward any remembered food square
     (e.g. low/moderate hunger where curiosity pulls toward unexplored/stale squares),
     with **`hunger` recorded and reported at every probe** (`docs/conversation § Marks`).
- **Episode scoring (`MAX_PROBE_STEPS = 40`):** on each eligible cloned `(Sim,
  CompanionMind)` snapshot, deliver `vocab[Food]` unpointed (`Target::Here`) at probe
  step `0` and step up to `40` steps until the apprentice reaches/eats a `Cell::Food`
  square (`steps_to_food in 1..=40`, capped at `40` if unreached), comparing the
  honest mind against the paired `RandomPerson`-taught mind hearing `vocab[Food]` at
  probe step `0` (reporting silent and non-food distractor `vocab[Empty]`/`vocab[Wall]`
  baselines alongside).

## Planned CLI (`src/bin/e3.rs`, in `#1738`'s build PR)

```sh
cargo run --release --bin e3 -- [--seed 101] [--map-gain G] [--word-decay D] [--llm-a CMD] [--llm-b CMD] [--out DIR]
cargo run --release --bin e3 -- --from 101 --seeds 2               # smoke
cargo run --release --bin e3 -- --from 101 --seeds 10 [--out DIR]  # tuning preview + CSV
cargo run --release --bin e3 -- --merge DIR --from F --seeds 200   # fail-closed shard merge
```

## Draft `D103` marks (`D145`, `D212`, `D239`, `D262` — draft now; single estimator & exact bars pinned in `#1738` build PR before any run, `D13`)

1. **M1 E3 out-of-view steps-to-food reduction (`D145`, no LLM in judged loop):**
   steps to food after `vocab[Food]` `>= 30%` fewer than paired `RandomPerson`
   control (90% CI clearing the `30%` reduction bar, with raw step difference
   `steps_honest − steps_control` and mean probe `hunger` reported beside `%` per
   `D12` and `docs/conversation § Marks`, plus non-food distractor word check
   confirming `vocab[Empty]`/`vocab[Wall]` does not drive food navigation).
2. **M2 `D239` stateless frozen-LLM swap & leak gate (`M2 = worst(M2a, M2b)`):**
   - **M2a swapped E3 reduction (`Translator A -> Translator B`):** `>= 30%` fewer
     steps to food than control when `"please find food"` is translated by swapped
     `Translator B` (sharing only harness `WordTable`).
   - **M2b swapped leak control (`Words::zero_all()` with `Translator B` in place):**
     deterministic `n/n` check that zeroing `Words` abolishes the E3 reduction
     (matching silent `steps_to_food` bit-for-bit).
3. **M3 World 1 → World 2 frozen-link E3 transfer (`D151`):** freezing `(Net,
   Concepts, Words)` at `step = 3,000` (zero World 2 concept/word updates) still
   reduces `steps_to_food` on World 2's newly mapped bushes relative to frozen
   `RandomPerson`.
4. **M4 deterministic `n/n` `D147` grounding + map-dependence invariants:**
   - *Relabel (`D147` 1):* bijective birth `Word(u8)` permutation gives identical
     probe trajectories and `f64::to_bits`-identical `steps_to_food`.
   - *Single-word lesion (`D147` 2):* `zero_word(vocab[Food])` abolishes E3
     navigation (matches silent `steps_to_food` bit-for-bit) while sparing other
     words and upbringing `sleeps`/`meals`.
   - *Unheard word (`D147` 3):* unspoken `Word` matches silent `steps_to_food`
     bit-for-bit.
   - *Leak & map-wipe control (`D147` 4 + `D245`):* `Words::zero_all()` matches
     silent `steps_to_food` bit-for-bit, **and** wiping spatial memory via
     `Memory::forget_maps` when food is out of view abolishes E3 navigation above
     unmapped exploration (proving the word acts through `Memory`'s map).
5. **M5 upbringing `sleeps` non-regression guard (`sleeps_e3 − sleeps_plain` raw 90%
   CI upper end `<= +0.50`) & `D30` default-off bit-identity (`n/n`).**

## Seeds and governance (`D13`, `D14`, `D189`, `D212`, `D262`)

- **Design PR (now):** `docs/e3/README.md` + `docs/handoff/SPEC.md` only; zero seeds
  run.
- **Build PR (next):** pin single `D103` estimator and numeric bars in
  `docs/e3/README.md` before any run (`D13`), smoke spent `101–102`, tune
  `(map_gain, word_decay)` (keeping `#1187`/`#1191`/`#1193`/`#1736` `PINNED`
  settings fixed) on spent `101–110` only (all rows disclosed, no verdict), keep
  `BLOCKS = &[]` and `.github/judge/{run,report}.sh` parked fail-closed (`D243`).
- **Fresh 200-seed judging block:** none allocated; requires Nano's separate direct
  OK (`7101+`, `D14`, `D189`).
