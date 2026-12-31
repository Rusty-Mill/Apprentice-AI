# Shared-attention gaze naming (card #1193, D240, D254, D256, D257, D270)

Bottom-up channel-invariant gaze pop-out, cortical-magnification foveated 3×3
percept projection, and caregiver-voice (`Voice(0)`) shared-attention naming on
top of `Concepts` (`#1187`, `D248`, `D268`) and `Words` (`#1191`, `D249`, `D252`,
`D253`, `D269`). **Read-only and off by default** (`D1`, `D30`): `Apprentice`,
`src/caregiver.rs` (`D44` needs-only caregiver), `src/mentor.rs`, `src/plug.rs`,
`Table::today()`, `tests/golden.rs`, and `tests/routing.rs` remain completely
untouched and byte-identical. Marks and tuning rule pinned before any run (`D13`,
`D212`, `D256`), tuned on spent `101–110` (`D14`), and **judged once on fresh
`6901–7100` (`D257`, `D270`, run `52914952804`): `met`** (stays off by default, `D1`,
`D254`).

## Why

Card `#1191` (`src/words.rs`, `D249`, `D252`, `D253`) built the pure two-way
`Word(u8) <-> Concept` slow associative learner over unshifted whole-view
`Net::hidden` features named on every step by dominant view truth. Two structural
gaps sit between `#1191` and behavioural word comprehension/memory (`#1735` →
`#1736` E1 → `#1738` E3):

1. **Joint attention vs background flood:** An unselective speaker naming every
   whole view by dominant non-empty cell floods utterances with background `Wall`
   (`~64%` of steps vs `~2–3%` `Food`, because `3 Wall` along an edge always
   outnumbers `1 Food`). Under shared attention, the apprentice's own bottom-up
   centre-surround pop-out selects the *rarest* feature slot `g in 0..9` in its 3×3
   view (`1 Food` has `rarity = 8 > 3 Wall`'s `rarity = 6`, with zero built-in
   `Cell::Food` preference!), and a caregiver-growing-into-teacher (`D146`) follows
   that overt gaze and names what sits at `g`.
2. **Spatial disambiguation within one 3×3 view (`#1736` E1):** When one 3×3 view
   contains both a named target (`Food` to the `North`) and a distractor (`Hazard`
   to the `East`), a single whole-view prototype cannot tell which direction holds
   the referent of a heard `Word(u8)`. Shifting the attended square `delta =
   (dx, dy)` to foveal `Observation::CENTER = 4` with cortical magnification
   `(focus, surround)` lets the *same* `Net::hidden -> Concepts -> Words` stack both
   learn from gaze-aligned speech and scan candidate directions `dir.delta()` during
   comprehension — with zero `Cell` labels or new network weights (`D16`, `D18`,
   `D147`).

## Scope boundary across `MC` / `M4` (`D148`, `D238`–`D240`, `D254`, `D256`)

| Card | Owns | Leaves untouched / defers |
|---|---|---|
| `#1187` (`src/concepts.rs`) | Online competitive prototypes over `Net::hidden` (`Settings::PINNED = { recruit: 2.0, cap: 80 }`, `D248`, `6501–6700` allocated `D251`) | Behaviour (`Apprentice` holds none) |
| `#1191` (`src/words.rs`) | Off-by-default two-way slow links `Word(u8) <-> Concept` + dendritic `c2w` column-sum contrast (`Settings::PINNED = { rate: 0.05, decay: 0.0, contrast: 1.0 }`, `D249`, `D252`, `D253`, `6701–6900` allocated `D255`) | Gaze selection, `Person`/LLM, planner action |
| **`#1193` (`src/gaze.rs`, `src/bin/gaze.rs`)** | Channel-invariant bottom-up gaze pop-out, cortical-magnification foveated 3×3 percept projection into `(Net::hidden, Concepts, Words)`, caregiver-voice shared-attention teacher (`Voice(0)`, `Said`), paired random-word & misaligned-gaze controls | `Apprentice`, `src/caregiver.rs` (`D44`), `src/mentor.rs`, `Person`/frozen-LLM (`#1735`), planner step (`#1736`/`#1738`) |
| `#1735` | `Person` trait (live `bin talk` + scripted driver), stateless local frozen-LLM translator, transcript + bit-for-bit replay test | Learning rules |
| `#1736` | E1 behavioural directional comprehension & naming + `D147` grounding + `D239` LLM-swap test | E2 `Action::Say` (stays in `M6`, `D240`) |
| `#1738` | E3 food word out of view → goes to remembered food on map (`Q92`) | E4 tasks & M5 transfer (`M6`, `D240`) |

## Mechanism (`D7`, `D8`, `D16`, `D18`, `D51`, `D146`, `D147`, `D254`, `D256`)

### 1. Caregiver growing into teacher (`D44`, `D51`, `D146`)

- Speaks in caregiver `Voice(0)` (`TEACHER_VOICE`) using existing `body::Word(pub u8)`
  and `body::Said { voice: Voice(0), word }` (`src/body.rs`), leaving
  `src/caregiver.rs` untouched (`D44`).
- Draws a per-seed 4-word `Word(u8)` vocabulary from `0..=255` via
  `Rng::new(seed ^ GAZE_VOCAB_SALT)` (reserving `>= 1` unspoken `Word` outside the
  4 for `M4.3`) and runs teacher speech gating on `Rng::new(seed ^ GAZE_SALT)` so
  `Sim`'s RNG stream is never touched (`D16`, `D51`).

### 2. Channel-permutation-invariant apprentice gaze pop-out (`D7`, `D8`, `D18`)

- Given the 9 four-unit one-hot feature slices `f_0..f_8` of `obs.view`:
  `rarity(i) = 9 - |{ j in 0..9 : f_j == f_i }|` (`0..=8`; `0` iff all 9 slots match).
- **Exact `S_4` symmetry:** Permuting the 4 cell channels by any of the `4! = 24`
  bijections leaves all pairwise equalities `f_j == f_i` and every `rarity(i)`
  unchanged (`zero` built-in `Cell::Food` preference).
- **Deterministic body-centric tie-break (`GAZE_PRIORITY`):** `Observation::CENTER = 4`
  first, then cardinals `[1, 3, 5, 7]`, then corners `[0, 2, 6, 8]`.

### 3. Shared attention vs two paired controls

- When `max_i rarity(i) > 0`, the honest teacher names the attended square `at =
  sim.pos().shift(dx, dy)`; when `max_i rarity(i) == 0` (all 9 squares identical),
  it speaks with probability `uniform_rate in [0.0, 1.0]`.
- Foveal `Concepts::win(&h_fov, t)` runs passively on **every** awake step `t`
  (shared across all three arms so no speaker timing leaks into `Concepts`), while
  `Words::step(winner, n_c, heard)` receives `Some(word)` on spoken steps and `None`
  on silent steps (`D249`).
- Paired per seed on the exact same life against:
  1. **Random-word control (`D147`):** exact same spoken steps and gaze targets,
     with World 1 and World 2 spoken word slices Fisher-Yates shuffled within each
     world (`Rng::new(seed ^ RANDOM_SPEAKER_SALT)`).
  2. **Misaligned-gaze control (`D254`):** exact same spoken steps and apprentice
     gaze `g`, but the teacher picks a random *other* in-view square `g_other != g`
     (`Rng::new(seed ^ MISALIGNED_GAZE_SALT)`) and honestly names `g_other`.

### 4. Cortical-magnification foveated 3×3 percept (`foveated_input`, `D254`, `D256`)

During `Net::learn`, `obs.view[4]` (`Observation::CENTER`) is never `Cell::Wall`,
so `W_1[:, 16 + kind(Wall)]` stays at `1/sqrt(42)` birth scale while peripheral
slots `j != 4` grow. `foveated_input(view, delta, focus, surround)` shifts `delta =
(dx, dy)` onto foveal `CENTER = 4` with purely geometric retinal eccentricity
scalars `(focus, surround)` (`S_4`-symmetric, zero `Cell` labels or new `Net`
weights, reducing to unmagnified `D254` at `(1.0, 1.0)`):
- Foveal centre `j = 4` (`(ox, oy) = (0, 0)`): `one_hot(view[attended]) * focus`.
- In-horizon periphery `j != 4` (`|dx + ox| <= 1 && |dy + oy| <= 1`):
  `one_hot(view[src]) * surround`.
- Outside the 3×3 sight horizon (`|dx + ox| > 1 || |dy + oy| > 1`): `[0.0; 4]`
  (never peeking at `Sim::grid()`, `D16`).
- Action units: neutral `Action::Rest` (`[0, 0, 0, 0, 0, 1]`, `INPUTS = 42`) →
  read-only `Net::hidden(&x_fov)` → foveal `Concepts` (`2.0 / 80`, `D248`) →
  `Words` (`0.05 / 0.0 / 1.0`, `D253`), applying identically to `#1736` E1
  `dir.delta()` directional scans and `#1738` E3 map lookups (`Q92`).

## Run

```sh
cargo run --release --bin gaze -- --seed 101 [--uniform U] [--focus F] [--surround S] [--out DIR]
cargo run --release --bin gaze -- --from 101 --seeds 2               # smoke
cargo run --release --bin gaze -- --from 101 --seeds 10 --out DIR    # tuning preview + CSV
cargo run --release --bin gaze -- --merge DIR --from F --seeds 200   # fail-closed shard merge
```

## Marks (pinned before any run, D13, D103, D212, D254, D256)

Watched two-world life (`first = 3,000` on `seed`, `new = 1,000` on `seed + 10,000`,
`RandomAgent`, physics `Net`, `concepts::Settings::PINNED` `{ recruit: 2.0, cap: 80 }`,
`words::Settings::PINNED` `{ rate: 0.05, decay: 0.0, contrast: 1.0 }`). Settled
World 2 (`steps 3,000..4,000`) probes macro-average equally across present cell
categories `0..4` (`Food`, `Wall`, `Hazard`, `Empty`; `Food`, `Wall`, `E1 >= 0.80`
diagnostic, and prequential World 2 scores reported alongside):

1. **M1 spatial in-view cardinal 2-choice comprehension (`M1 = worst(M1a, M1b, M1c)`,
   precursor to `#1736` E1):** Per category `k` and each World 2 view holding `>= 1`
   cardinal `d_t` of kind `k` and `>= 1` cardinal `d_d` of kind `!= k` (one
   `(d_t, d_d)` pair drawn deterministically via `Rng::new(seed ^ GAZE_PROBE_SALT)`),
   compare `match_concept(vocab[k], nearest(hidden(foveated_input(view, d_t.delta()))))`
   against `d_d` (`1.0` if `>`, `0.0` if `<`, `0.5` if `|diff| <= 1e-12`; chance `0.50`):
   - **M1a honest accuracy (`>= 0.75`):** `Interval::mean(&comp_honest).at_least(0.75)`.
   - **M1b lift over random-word (`>= +0.15`):** `Interval::mean(&comp_lift_random).at_least(0.15)`.
   - **M1c lift over misaligned-gaze (`>= +0.10`):** `Interval::mean(&comp_lift_misaligned).at_least(0.10)`.
2. **M2 foveated 4-way production (`M2 = worst(M2a, M2b, M2c)`):** Across all World 2
   steps grouped by attended cell kind `k = cat(view[g_t])` (probe set invariant to
   `uniform_rate`), `1.0` if `produce_concept(c_fov_t) == Some(vocab[k])` else `0.0`
   (4-word chance `0.25`):
   - **M2a honest accuracy (`>= 0.55`):** `Interval::mean(&prod_honest).at_least(0.55)`.
   - **M2b lift over random-word (`>= +0.20`):** `Interval::mean(&prod_lift_random).at_least(0.20)`.
   - **M2c lift over misaligned-gaze (`>= +0.10`):** `Interval::mean(&prod_lift_misaligned).at_least(0.10)`.
3. **M3 World 1 → World 2 frozen spatial transfer (`>= +0.10`, `D151`):** Freezing
   foveal `Concepts` and `Words` at `step = 3,000` (zero World 2 updates), paired
   spatial comprehension lift `frozen_honest − frozen_random` clears
   `Interval::mean(&frozen_lift).at_least(0.10)`.
4. **M4 grounding & `S_4` symmetry invariants (`D147`, `D7`, `D18`; deterministic
   `n/n` → `Met`, `< n` → `Missed`):** Per seed, all five hold simultaneously:
   birth `Word(u8)` relabel `f64::to_bits` identity; `zero_word(vocab[Food])`
   single-word lesion sparing non-lesioned words; unspoken `Word` `None`/`0`
   emissions; `zero_all()` leak control (`0.50` comprehension, `None` `produce`,
   `1 / heard_count ± 0.10` `produce_forced`); and `24/24` `S_4` channel-permutation
   invariance of `gaze_from_features` across every distinct 3×3 view in the seed's
   life.
5. **M5 watched/off bit-identity (`D30`; deterministic `n/n` → `Met`, `< n` →
   `Missed`):** Per seed, watched `Net::params()` matches unwatched `concepts::life`
   bit-for-bit (`f64::to_bits`), and `tests/golden.rs` and `tests/routing.rs` are
   unchanged.

**Overall reading (`D103` strict precedence, printed only on an allocated 200-seed
judging block):** `M5 == Missed` or `M4 == Missed` → **Missed** (`stop`); else any
of `M1, M2, M3 == Missed` → **Missed** (`fix forward, D151`); else any `Unclear` →
**Unclear**; else all five `Met` → **Met** (`stays off by default, D1`).

## Tuning on spent seeds 101–110 (disclosed; no verdict, D13, D14, D256)

Pre-registered 9-row `(focus, surround) × uniform_rate` grid on spent seeds `101–110`
(`concepts::Settings::PINNED` `{ recruit: 2.0, cap: 80 }`, `words::Settings::PINNED`
`{ rate: 0.05, decay: 0.0, contrast: 1.0 }`; pick rule: require `M4 == 10/10` and
`M5 == 10/10`, then maximize worst-case mean margin above the 7 quantitative bars
`min(M1a−0.75, M1b−0.15, M1c−0.10, M2a−0.55, M2b−0.20, M2c−0.10, M3−0.10)`, ties
broken toward `(1.0, 1.0)` and lower `uniform_rate`, `D256`):

| `(focus, surround)` | `uniform` | `M1a` spatial comp `[90%]` | `M1b` / `M1c` lift | `M2a` foveated prod `[90%]` | `M2b` / `M2c` lift | `M3` frozen lift `[90%]` | `FoodC` / `FoodP` | `min` bar margin | `M4` / `M5` |
|---|--:|---|---|---|---|---|---|--:|---|
| `(1.0, 1.0)` | `0.00` | +0.780 [+0.756, +0.804] -> met | `+0.284` / `+0.314` | +0.758 [+0.692, +0.824] -> met | `+0.460` / `+0.507` | +0.131 [+0.101, +0.162] -> met | `0.887` / `0.788` | `+0.030` | `10/10` / `10/10` |
| `(1.0, 1.0)` | `0.25` | +0.794 [+0.767, +0.821] -> met | `+0.340` / `+0.326` | +0.929 [+0.894, +0.965] -> met | `+0.694` / `+0.613` | +0.166 [+0.133, +0.199] -> met | `0.887` / `0.788` | `+0.044` | `10/10` / `10/10` |
| `(1.0, 1.0)` | `1.00` | +0.794 [+0.767, +0.821] -> met | `+0.312` / `+0.328` | +0.934 [+0.898, +0.970] -> met | `+0.652` / `+0.619` | +0.191 [+0.150, +0.232] -> met | `0.887` / `0.814` | `+0.044` | `10/10` / `10/10` |
| `(3.0, 0.25)` | `0.00` | +0.973 [+0.955, +0.992] -> met | `+0.326` / `+0.410` | +0.927 [+0.876, +0.978] -> met | `+0.620` / `+0.765` | +0.386 [+0.331, +0.441] -> met | `1.000` / `1.000` | `+0.176` | `10/10` / `10/10` |
| `(3.0, 0.25)` | `0.25` | +1.000 [+0.999, +1.000] -> met | `+0.468` / `+0.414` | +1.000 [+1.000, +1.000] -> met | `+0.679` / `+0.735` | +0.502 [+0.440, +0.563] -> met | `1.000` / `1.000` | `+0.250` | `10/10` / `10/10` |
| `(3.0, 0.25)` | `1.00` | +0.999 [+0.998, +1.000] -> met | `+0.503` / `+0.362` | +1.000 [+1.000, +1.000] -> met | `+0.585` / `+0.684` | +0.587 [+0.511, +0.663] -> met | `1.000` / `1.000` | `+0.249` | `10/10` / `10/10` |
| `(3.0, 0.0)` | `0.00` | +0.994 [+0.985, +1.004] -> met | `+0.431` / `+0.449` | +0.980 [+0.947, +1.013] -> met | `+0.550` / `+0.830` | +0.517 [+0.409, +0.625] -> met | `1.000` / `1.000` | `+0.244` | `10/10` / `10/10` |
| **`(3.0, 0.0)`** | **`0.25`** | +1.000 [+1.000, +1.000] -> met | `+0.584` / `+0.425` | +1.000 [+1.000, +1.000] -> met | `+0.642` / `+0.775` | +0.595 [+0.526, +0.663] -> met | `1.000` / `1.000` | **`+0.250`** | `10/10` / `10/10` |
| `(3.0, 0.0)` | `1.00` | +1.000 [+1.000, +1.000] -> met | `+0.545` / `+0.357` | +1.000 [+1.000, +1.000] -> met | `+0.572` / `+0.675` | +0.668 [+0.573, +0.762] -> met | `1.000` / `1.000` | `+0.250` | `10/10` / `10/10` |

Chosen (`D256`): **`Settings::PINNED = Settings { uniform_rate: 0.25, focus: 3.0, surround: 0.0 }`** (`min` margin above all 7 pinned bars `+0.250`, `Food` spatial comprehension `1.000`, `Food` foveated production `1.000`, `M4` `10/10`, `M5` `10/10`).

10-seed tuning preview for `Life::PINNED` (`--from 101 --seeds 10`, spent seeds
only, no verdict, `D14`, `D256`):

```
Life { concepts: Settings { recruit: 2.0, cap: 80 }, words: Settings { rate: 0.05, decay: 0.0, contrast: 1.0 }, gaze: Settings { uniform_rate: 0.25, focus: 3.0, surround: 0.0 }, first: 3000, new: 1000 }, seeds Some(101)..=Some(110)
 seed  units  said%  compH  compR  compM  prodH  prodR  prodM  frozL  foodC  foodP  gnd  id
  101      4   88.1  1.000  0.736  0.346  1.000  0.500  0.000  +0.575  1.000  1.000   ok  ok
  102      5   84.5  1.000  0.438  0.761  1.000  0.250  0.750  +0.572  1.000  1.000   ok  ok
  103      4   66.1  1.000  0.525  0.749  1.000  0.250  0.250  +0.644  1.000  1.000   ok  ok
  104      4   96.9  1.000  0.503  0.608  1.000  0.250  0.250  +0.501  1.000  1.000   ok  ok
  105      4   83.4  1.000  0.028  0.511  1.000  0.250  0.250  +0.735  1.000  1.000   ok  ok
  106      4   89.5  1.000  0.303  0.741  1.000  0.250  0.500  +0.312  1.000  1.000   ok  ok
  107      4   95.3  1.000  0.443  0.568  1.000  0.250  0.000  +0.738  1.000  1.000   ok  ok
  108      5   85.2  1.000  0.261  0.544  1.000  0.500  0.000  +0.738  1.000  1.000   ok  ok
  109      4   99.2  1.000  0.487  0.467  1.000  0.750  0.000  +0.537  1.000  1.000   ok  ok
  110      7   94.4  1.000  0.438  0.457  1.000  0.326  0.250  +0.598  1.000  1.000   ok  ok
marks (preview, not a verdict):
  M1a spatial comp >= 0.75:              +1.000 [+1.000, +1.000] -> met
  M1b comp lift vs random >= 0.15:       +0.584 [+0.487, +0.681] -> met
  M1c comp lift vs misaligned >= 0.10:   +0.425 [+0.352, +0.498] -> met
  M1  spatial comprehension (worst):     met
  M2a foveated prod >= 0.55:             +1.000 [+1.000, +1.000] -> met
  M2b prod lift vs random >= 0.20:       +0.642 [+0.553, +0.732] -> met
  M2c prod lift vs misaligned >= 0.10:   +0.775 [+0.646, +0.904] -> met
  M2  foveated production (worst):       met
  M3  W1->W2 frozen comp lift >= 0.10:   +0.595 [+0.526, +0.663] -> met
  M4  D147 + S_4 symmetry checks (5/5):  10/10 -> met
  M5  watched bit-identical (D30):       10/10 -> met
reported (not scored): E1 >=0.80 ref met; spoken 88.2%; comp rnd 0.416 mis 0.575; prod rnd 0.358 mis 0.225; frozen 1.000 vs rnd 0.405; preq W2 comp 1.000 prod 0.998
reported by kind: Food comp 1.000 prod 1.000; Wall comp 1.000 prod 1.000
reading: none (not a whole judging block)
```

## Judged result on 6901–7100 (`Life::PINNED`, D257, D270)

Judge run **`52914952804`** (`https://github.com/Rusty-Mill/Apprentice-AI/actions/runs/52914952804`,
draft run-only PR `#157`, left unmerged per `D203`, `D243`; PR runner head
`093ddaba52c386cdb9c2af5409639bca6af57f69`, tested merge candidate
`1185afb5a68af57ab5a4b8b85f041ff69c3e75a3` from `shard-0`), `200/200` seeds merged
(`6901–7100` **SPENT once**, `D14`), offline cross-OS Windows `--merge` byte-identical
to Linux `report.txt` (`D30`, `D241`). Candidate: `gaze::Life::PINNED`
(`concepts = { recruit: 2.0, cap: 80 }`, `words = { rate: 0.05, decay: 0.0,
contrast: 1.0 }`, `gaze = { uniform_rate: 0.25, focus: 3.0, surround: 0.0 }`,
`first = 3,000`, `new = 1,000`, marks unrecast `D13`):

```text
marks (verdict):
  M1a spatial comp >= 0.75:              +1.000 [+1.000, +1.000] -> met
  M1b comp lift vs random >= 0.15:       +0.511 [+0.494, +0.527] -> met
  M1c comp lift vs misaligned >= 0.10:   +0.458 [+0.444, +0.472] -> met
  M1  spatial comprehension (worst):     met
  M2a foveated prod >= 0.55:             +1.000 [+1.000, +1.000] -> met
  M2b prod lift vs random >= 0.20:       +0.670 [+0.643, +0.697] -> met
  M2c prod lift vs misaligned >= 0.10:   +0.771 [+0.747, +0.796] -> met
  M2  foveated production (worst):       met
  M3  W1->W2 frozen comp lift >= 0.10:   +0.530 [+0.513, +0.547] -> met
  M4  D147 + S_4 symmetry checks (5/5):  200/200 -> met
  M5  watched bit-identical (D30):       200/200 -> met
reported (not scored): E1 >=0.80 ref met; spoken 87.6%; comp rnd 0.489 mis 0.542; prod rnd 0.330 mis 0.229; frozen 0.993 vs rnd 0.463; preq W2 comp 1.000 prod 0.999
reported by kind: Food comp 1.000 prod 1.000; Wall comp 1.000 prod 1.000
reading: met: shared-attention gaze passes spatial comprehension, foveated production, transfer, grounding/symmetry and bit-identity (#1193); stays off by default (D1, D254)
```

## Not done
Fresh judging block `6901–7100` is now **SPENT once** (`D270`, `.github/judge/{run,report}.sh`
remain parked fail-closed on `main` per `D203`, `D243`). Downstream `MC` pieces
(`#1735` `src/talk.rs`, `#1736` `src/e1.rs`, `#1738` `src/e3.rs`) are built off by
default; any `D1` default flip is its own PR with Nano's OK.
