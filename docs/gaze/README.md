# Shared-attention gaze naming (card #1193, D240, D254)

**Status:** docs-first v1 design (`D41`, `D212`), authorized under `D240` (`[stated]`,
lifting `D4` narrowly for `#1735`, `#1736`, `#1738` *"with `#1187`, `#1191`, `#1193`
first"*). **Off by default** (`D1`, `D30`): `Apprentice`, `src/caregiver.rs` (`D44`
needs-only caregiver), `src/mentor.rs`, `src/plug.rs`, `Table::today()`,
`tests/golden.rs`, and `tests/routing.rs` remain untouched and byte-identical.
No code or fresh seeds yet (`D13`, `D14`, `D189`); `#1193`'s build PR adds
`src/gaze.rs` and `src/bin/gaze.rs`, pins exact `D103` numeric bars before any run
(`D212`), and tunes on spent `101–110` only.

## Why

Card `#1191` (`src/words.rs`, `D249`, `D252`, `D253`) built the pure two-way
`Word(u8) <-> Concept` slow associative learner over unshifted whole-view
`Net::hidden` features named on every step by dominant view truth. Two structural
gaps sit between `#1191` and behavioural word comprehension/memory (`#1735` →
`#1736` E1 → `#1738` E3):

1. **Joint attention vs background flood:** An unselective speaker naming every
   whole view floods utterances with background `Wall` (`~64%` of steps vs `~2–3%`
   `Food`) and speaks when nothing salient stands out in view. Under shared
   attention, the apprentice's own bottom-up gaze selects one square `g in 0..9` in
   its 3×3 view, and a caregiver-growing-into-teacher (`D146`) follows that overt
   gaze and names what sits at `g`.
2. **Spatial disambiguation within one 3×3 view (`#1736` E1):** When one 3×3 view
   contains both a named target (say `Food` to the `North`) and a different
   distractor (`Hazard` to the `East`), a single whole-view prototype cannot tell
   which direction holds the referent of a heard `Word(u8)`. Shifting the attended
   square `delta = (dx, dy)` to foveal `Observation::CENTER = 4` (masking unseen
   outside-horizon slots to `[0.0; 4]`) lets the *same* `Net::hidden -> Concepts ->
   Words` stack both learn from gaze-aligned speech and scan candidate directions
   `dir.delta()` during comprehension — with zero `Cell` labels or new network
   weights (`D16`, `D18`, `D147`).

## Scope boundary across `MC` / `M4` (`D148`, `D238`–`D240`, `D254`)

| Card | Owns | Leaves untouched / defers |
|---|---|---|
| `#1187` (`src/concepts.rs`) | Online competitive prototypes over `Net::hidden` (`Settings::PINNED = { recruit: 2.0, cap: 80 }`, `D248`, `6501–6700` allocated `D251`) | Behaviour (`Apprentice` holds none) |
| `#1191` (`src/words.rs`) | Off-by-default two-way slow links `Word(u8) <-> Concept` + dendritic `c2w` column-sum contrast (`Settings::PINNED = { rate: 0.05, decay: 0.0, contrast: 1.0 }`, `D249`, `D252`, `D253`) | Gaze selection, `Person`/LLM, planner action |
| **`#1193` (`docs/gaze`, next `src/gaze.rs`, `src/bin/gaze.rs`)** | Channel-invariant bottom-up gaze pop-out, foveated 3×3 percept projection into `(Net::hidden, Concepts, Words)`, caregiver-voice shared-attention teacher (`Voice(0)`, `Said`), paired random-word & misaligned-gaze controls | `Apprentice`, `src/caregiver.rs` (`D44`), `src/mentor.rs`, `Person`/frozen-LLM (`#1735`), planner step (`#1736`/`#1738`) |
| `#1735` | `Person` trait (live `bin talk` + scripted driver), stateless local frozen-LLM translator, transcript + bit-for-bit replay test | Learning rules |
| `#1736` | E1 behavioural directional comprehension & naming + `D147` grounding + `D239` LLM-swap test | E2 `Action::Say` (stays in `M6`, `D240`) |
| `#1738` | E3 food word out of view → goes to remembered food on map (`Q92`) | E4 tasks & M5 transfer (`M6`, `D240`) |

## Mechanism (`D7`, `D8`, `D16`, `D18`, `D51`, `D146`, `D147`, `D254`)

### 1. Caregiver growing into teacher (`D44`, `D51`, `D146`)

- Speaks in caregiver `Voice(0)` using existing `body::Word(pub u8)` and
  `body::Said { voice: Voice(0), word }` (`src/body.rs`) — no new speech primitives,
  no strings or embeddings (`D129`), and no edits to `src/caregiver.rs` (the
  default needs-only caregiver of `D44` stays completely untouched).
- Draws a per-seed 4-word `Word(u8)` vocabulary from `0..=255` via
  `Rng::new(seed ^ GAZE_VOCAB_SALT)` (reserving `>= 1` unspoken `Word` outside the
  4 for the `D147` unheard-word invariant) and runs its own speech/control decisions
  on `Rng::new(seed ^ GAZE_SALT)` so `Sim`'s RNG stream is never touched (`D16`,
  `D51`).

### 2. Channel-permutation-invariant apprentice gaze pop-out (`D7`, `D8`, `D18`)

The apprentice must earn what each cell kind means without built-in preferences
(`D7`, `D8`, `D18`): gaze selection **cannot** prefer `Cell::Food` over `Cell::Wall`,
`Cell::Hazard`, or `Cell::Empty`.

- Given the 9 four-unit one-hot feature slices `f_0..f_8` of the 3×3 egocentric
  view (`SQUARES = 9`, `KINDS = 4` in `src/physics.rs`), local centre-surround
  pop-out scores each view slot `i in 0..9` solely by 0/1 feature-slice equality
  across the 9 slots:
  ```text
  count(i)  = |{ j in 0..9 : f_j == f_i }|
  rarity(i) = 9 - count(i)                    // in 0..=8; 0 iff all 9 squares match
  ```
- **Exact `S_4` symmetry:** Permuting the 4 cell kinds by any of the `4! = 24`
  bijections permutes the 4 channels of every `f_i` identically, leaving all
  pairwise equalities `f_j == f_i` and every `rarity(i)` unchanged. Thus a lone
  `Empty` square among 8 `Wall`s pops out with the exact same `rarity = 8` as a
  lone `Food` square among 8 `Empty`s.
- **Deterministic body-centric tie-break:** Ties in `rarity(i)` break strictly by
  proximity to the body's own square `Observation::CENTER = 4`:
  1. centre: `4` (`(0, 0)`),
  2. cardinals: `[1, 3, 5, 7]` (`North`, `West`, `East`, `South`),
  3. corners: `[0, 2, 6, 8]` (`NW`, `NE`, `SW`, `SE`).
  `gaze_index(&obs.view) -> usize` returns the winning `g in 0..9`, with
  egocentric offset `delta = (dx, dy) = Observation::view_delta(g)`.

### 3. Shared attention vs two paired controls

On each step, the honest teacher observes the apprentice's overt gaze `g`
(`delta = (dx, dy)`), looks at world square `at = sim.pos().shift(dx, dy)`, and
checks the channel-invariant uniform-view speech gate:
- If `max_i rarity(i) > 0` (at least one square in view stands out from its
  neighbours), the teacher speaks `vocab[cat(sim.grid().get(at))]`.
- If `max_i rarity(i) == 0` (all 9 squares in the 3×3 view are identical, e.g. an
  all-empty open patch), the teacher speaks with probability `uniform_rate in
  [0.0, 1.0]` on `Rng::new(seed ^ GAZE_SALT)` (`0.0` = silent on uniform views;
  tuned on spent `101–110` before pinning in `#1193`'s build PR).
- When speaking, the utterance carries wake-relative target position and caregiver
  voice `(at.shift(-start.x, -start.y), Said { voice: Voice(0), word })` (`QA.md
  § Agent interface`). `Concepts` and `Words` receive only the foveated sensory
  hidden state and `Option<Word>` — never `at`, `Cell`, or world id (`D16`, `D147`).

Every seed runs two paired controls on the **exact same two-world life** and
apprentice gaze trajectory:
1. **Random-word control (`D147`):** Same spoken steps and gaze targets, with the
   honest teacher's World 1 (`0..first`) and World 2 (`first..first+new`) spoken
   word vectors Fisher-Yates shuffled within each world via
   `Rng::new(seed ^ RANDOM_SPEAKER_SALT)` (exact same words and per-world word
   counts at random, preserving birth-relabel bit-identity).
2. **Misaligned-gaze control:** Same spoken steps and apprentice gaze `g`, but
   whenever the teacher speaks, it picks a random *other* in-view square
   `g_other in {0..9} \ {g}` via `Rng::new(seed ^ MISALIGNED_GAZE_SALT)` and
   honestly names `sim.grid().get(sim.pos().shift(dx_other, dy_other))`. Comparing
   honest shared attention against misaligned gaze tests whether **joint focus on
   the same square** improves word grounding over unaligned in-view speech.

### 4. Foveated 3×3 percept & bridge to `#1736` (E1) and `#1738` (E3)

`foveated_input(view: &[Cell; 9], delta: (i32, i32)) -> Vec<f64>` (`LEN =
physics::INPUTS = 42`) shifts `view` so attended offset `delta = (dx, dy)` lands at
foveal `Observation::CENTER = 4`:
- For each foveal slot `j in 0..9` with offset `(ox, oy) = Observation::view_delta(j)`:
  - Let `(sx, sy) = (dx + ox, dy + oy)`.
  - If `sx.abs() <= 1 && sy.abs() <= 1` (inside the body's 3×3 sight horizon),
    emit `one_hot(view[((sy + 1) * 3 + (sx + 1)) as usize])` (`4` floats).
  - Otherwise (`sx.abs() > 1 || sy.abs() > 1`, outside the body's current 3×3
    sight), emit `[0.0; 4]` — **never** reading `Sim::grid()` beyond `obs.view`
    (`D16`).
- Append `Action::Rest`'s 6-unit action slice (`[0.0, 0.0, 0.0, 0.0, 0.0, 1.0]`)
  so the 42-float vector feeds read-only `Net::hidden(&x_fov)` without mutating
  `Net`, followed by foveal `Concepts` (`concepts::Settings::PINNED`
  `{ recruit: 2.0, cap: 80 }`, `D248`) and `Words` (`words::Settings::PINNED`
  `{ rate: 0.05, decay: 0.0, contrast: 1.0 }`, `D253`).

This single sensory pathway feeds downstream `MC` cards without any `Word -> Cell`
or `Concept -> Cell` lookup table (`D16`, `D147`, `D239`):
- **`#1736` (E1 in-view directional comprehension):** On hearing `word`, scan
  `Dir::ALL`: for each `dir`, compute `h_dir = net.hidden(&foveated_input(&obs.view,
  dir.delta()))`, find `c_dir = concepts.nearest(&h_dir)`, and score
  `words.match_concept(word, c_dir)` to step toward the named square even when a
  distractor of another kind sits in the same 3×3 view.
- **`#1738` (E3 out-of-view map memory, `Q92`):** Compatible with both `Q92(a)`
  (tagging map square `offset + delta` with its winning foveal concept id `c_fov`
  when attended, then scoring remembered squares by `words.match_concept(word,
  c_tag)`) and `Q92(b)` (synthesizing a 3×3 belief patch around a remembered map
  square `[map.predict(q + o)]` into `Net::hidden` → `Concepts::nearest` →
  `Words::match_concept`).

## Planned CLI (`src/bin/gaze.rs`, in `#1193`'s build PR)

```sh
cargo run --release --bin gaze -- --seed 101 [--uniform U] [--rate R] [--decay D] [--contrast G] [--out DIR]
cargo run --release --bin gaze -- --from 101 --seeds 2               # smoke
cargo run --release --bin gaze -- --from 101 --seeds 10 --out DIR    # tuning preview + CSV
cargo run --release --bin gaze -- --merge DIR --from F --seeds 200   # fail-closed shard merge
```

## Draft `D103` marks (`D212` — draft now; exact bars pinned in `#1193` build PR before any run, `D13`)

Watched two-world life matching `#1187` and `#1191` (`first = 3,000` on `seed`,
`new = 1,000` on `seed + 10,000`, `RandomAgent`, physics `Net`, foveal
`Concepts::new(concepts::Settings::PINNED)`, `Words::new(words::Settings::PINNED)`).
Settled World 2 probes macro-average equally across present cell kinds (`Food` and
`Wall` reported separately alongside prequential World 2 scores):

1. **M1 spatial in-view 2-choice comprehension (`M1 = worst(M1a, M1b, M1c)`,
   precursor to `#1736` E1):** Across World 2 views that hold a square of kind `k`
   in one cardinal direction `dir_target` and a square of a different kind `k' != k`
   in another cardinal direction `dir_distract`, compare
   `match_concept(vocab[k], nearest(hidden(foveated_input(view, dir_target.delta()))))`
   against `dir_distract` (`1.0` if `>`, `0.0` if `<`, `0.5` on `<= 1e-12` tie;
   chance `0.50`):
   - **M1a honest accuracy:** draft 90% CI bottom `>= 0.80` (matching `D145` E1's
     80% in-view naming bar).
   - **M1b lift over random-word control:** paired `honest − random_word`, draft
     bottom `>= +0.15`.
   - **M1c lift over misaligned-gaze control:** paired `honest − misaligned_gaze`,
     draft bottom `>= +0.10`.
2. **M2 foveated 4-way production (`M2 = worst(M2a, M2b, M2c)`):** Across attended
   World 2 squares of kind `k`, `1.0` if `produce_concept(c_fov) == Some(vocab[k])`
   else `0.0` (4-word chance `0.25`; `Food` and `Wall` reported separately):
   - **M2a honest accuracy:** draft bottom `>= 0.55`.
   - **M2b lift over random-word control:** paired `honest − random_word`, draft
     bottom `>= +0.20`.
   - **M2c lift over misaligned-gaze control:** paired `honest − misaligned_gaze`,
     draft bottom `>= +0.10`.
3. **M3 World 1 → World 2 frozen spatial transfer (`D151`):** Freezing foveal
   `Concepts` and `Words` at `step = 3,000` (zero World 2 concept or word updates),
   paired World 2 spatial comprehension lift `frozen_honest − frozen_random_word`,
   draft bottom `>= +0.10`.
4. **M4 grounding & symmetry invariants (`D147`, `D7`, `D18`; deterministic `n/n`
   → `Met`, `< n` → `Missed`):** Per seed, all five hold simultaneously:
   - *Relabel (`D147` 1):* bijective birth permutation of `Word(u8)` gives
     bit-identical (`f64::to_bits`) honest spatial comprehension and production.
   - *Single-word lesion (`D147` 2):* `zero_word(vocab[Food])` drops `Food` spatial
     comprehension to `0.50` (`±1e-12`) and `Food` production to `0.0` while
     leaving non-lesioned weights and comprehension `f64::to_bits`-identical and
     non-lesioned production non-degraded.
   - *Unheard word (`D147` 3):* unspoken `Word` returns `!heard`, `comprehend ==
     None`, and `0` emissions.
   - *Leak control (`D147` 4):* `zero_all()` drops spatial comprehension to `0.50`
     (`±1e-12`), `produce` to `None`, and 400 balanced `produce_forced` draws to
     `1 / heard_count ± 0.10`.
   - *`S_4` channel-permutation symmetry (`D7`, `D18`):* across all `4! = 24`
     permutations of the 4 one-hot cell channels, `gaze_from_features` selects the
     exact same view index `g in 0..9`.
5. **M5 watched/off bit-identity (`D30`; deterministic `n/n` → `Met`, `< n` →
   `Missed`):** Per seed, watched `(Net, foveal Concepts, Words)` leaves
   `Net::params()` bit-for-bit identical (`f64::to_bits`) to unwatched
   `concepts::life`, and `tests/golden.rs` and `tests/routing.rs` remain unchanged.

## Seeds and governance (`D13`, `D14`, `D189`, `D212`, `D254`)

- **Design PR (now):** `docs/gaze/README.md` only; zero seeds run.
- **Build PR (next):** pin final numeric bars in `docs/gaze/README.md` before any
  run (`D13`, `D212`), smoke spent `101–102`, tune `uniform_rate` (and check
  `Words` `decay`) on spent `101–110` only (all rows disclosed, no verdict), keep
  `BLOCKS = &[]` in `src/bin/gaze.rs` and `.github/judge/{run,report}.sh` parked
  fail-closed (`D243`).
- **Fresh 200-seed judging block:** none allocated; requires Nano's separate direct
  OK (`6701+`, `D14`, `D189`, `D251`).
