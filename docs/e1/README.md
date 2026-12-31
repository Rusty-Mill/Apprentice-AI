# E1 behavioural directional comprehension & LLM-swap mark (card #1736, D145, D147, D239, D240, D260, D261, D263, D264)

**Status:** built off by default in `src/e1.rs` and `src/bin/e1.rs`, with exact `D103`
200-seed numeric bars pinned below (`D13`, `D212`, `D260`, `D261`, `D263`) and
`e1::Settings::PINNED = Settings { orient_gain: 1.0 }` selected on spent tuning seeds
`101–110` (`D263`). Authorized under `D240` (`[stated]`, lifting `D4` narrowly for
`#1735`, `#1736`, and `#1738` now that `#1187`, `#1191`, `#1193`, and `#1735` are
built). **Off by default** (`D1`, `D30`): `Apprentice` defaults, `Table::today()`,
`src/caregiver.rs` (`D44`), `src/mentor.rs`, `src/plug.rs` (`D56`),
`tests/golden.rs`, and `tests/routing.rs` remain untouched and byte-identical.

Fresh 200-seed judging block **`7101–7300` is allocated** to `e1::Life::PINNED`
(`D264`, **NOT yet spent** — spent once and only when its single 8-shard GitHub
judge run starts; locked in `src/bin/e1.rs` `BLOCKS`, held scripts
`.github/judge/e1-{run,report}.sh`, while `.github/judge/{run,report}.sh` remain
parked fail-closed on `main` per `D243`; next fresh `7301+`, `D14`, `D189`).

## Why

Cards `#1187` (`Concepts`), `#1191` (`Words`), `#1193` (`gaze`), and `#1735`
(`talk`) built the read-only perceptual-verbal stack and the stateless `Person` +
`Translator` harness. Card `#1736` is the **first behavioural card** of the thin
companion milestone `MC` (`D238`–`D240`, `docs/conversation/README.md` E1):

> **E1 Naming:** *"The person says a word for the thing both attend to (`#1193`'s
> gaze). Later, with the named thing and a distractor in view, the person says the
> word. → after the person says `W`, it steps toward the named thing in `>= 80%` of
> probes, above control (chance `50%`, one distractor)."*

And per Nano's `D239` constraint:

> **Swap test (acceptance):** *"teach it something, replace the LLM with a
> different one, ask again; it must still know … same word asked after swapping to
> a different frozen LLM, answer from the brain's learned links, the leak control's
> zeroed links must fail it."*

## Scope boundary across `MC` / `M4` / `M6` (`D148`, `D238`–`D240`, `D260`, `D261`)

| Card | Owns | Leaves untouched / defers |
|---|---|---|
| `#1187`–`#1193` | Read-only `Concepts` (`2.0 / 80`, `D248`), `Words` (`0.05 / 0.0 / 1.0`, `D253`), and `S_4`-symmetric `gaze` (`0.25 / 3.0 / 0.0`, `D256`) | Planner actions |
| `#1735` (`src/talk.rs`) | `Person` (`ScriptedPerson`, `RandomPerson`, `LivePerson`), stateless `Translator` (`LocalLlmTranslator` + `LexicalTranslator`), `WordTable`, `transcript.jsonl`, bit-for-bit replay (`D259`) | Learning rules & planner actions |
| **`#1736` (`src/e1.rs`, `src/bin/e1.rs`)** | Off-by-default `CompanionMind` behavioural E1 directional comprehension (`Agent::act`), balanced `{Food, Empty}` 2-choice probes, `D147` 4 grounding checks, `D239` stateless LLM-swap + leak mark, W1→W2 frozen transfer, upbringing `sleeps` guard (`D260`, `D261`, `D263`) | Default `Apprentice`, `Table::today()`, E3 out-of-view map lookup (`#1738`), `Action::Say` (`#1737` in `M6`) |
| `#1738` | E3 food word out of view → goes to remembered food on map (`Q92`, `D262`) | E4 tasks (`#1739`) & M5 transfer (`#1740`, both `M6`, `D240`) |

## Mechanism (`D2`, `D7`, `D8`, `D16`, `D18`, `D33`, `D147`, `D239`, `D260`, `D261`)

### 1. Cutting the legacy kind-keyed `told` / `lexicon` leak (`CompanionMind`)

`Apprentice::hear` (`src/apprentice.rs`) normally writes `(at, word)` into a legacy
mentor `told: HashMap<Pos, Word>` and 4-`Cell`-kind `lexicon: HashMap<Word, Belief>`
(`Route::Word`, `Route::ViewToWords`, `Route::WordToModel`, `Route::Meaning`).
`CompanionMind` (`src/e1.rs`, implementing `Agent`, off by default) wraps:
- `Learner` constructed via `Setting::default().mind(seed)` (`D244`) and routed
  through `Table::today().without(Route::Word).without(Route::WordToModel).without(Route::ViewToWords).without(Route::Meaning)`
  so `Apprentice.told`, `Apprentice.lexicon`, and `Memory::hear` stay **100% empty**
  while every default non-mentor brain route (`20` routes) runs unchanged; and
- `#1193`/`#1735`'s `(Net, foveal Concepts, Words)` stack at fixed pinned settings
  (`concepts::Settings::PINNED` `{ recruit: 2.0, cap: 80 }`, `words::Settings::PINNED`
  `{ rate: 0.05, decay: 0.0, contrast: 1.0 }`, `gaze::Settings::PINNED`
  `{ uniform_rate: 0.25, focus: 3.0, surround: 0.0 }`).

### 2. Shared-attention teaching (`Target::Gaze`) vs unpointed comprehension (`Target::Here`)

Because uniform 3x3 `Empty` views (`max_rarity == 0`) have pop-out gaze at
`GAZE_PRIORITY[0] = 4` (`(dx, dy) = (0, 0)`, whose resolved `Pos` equals
`obs.offset`), `CompanionMind` disambiguates pointed teaching from unpointed
comprehension queries explicitly via `hear_target(target: talk::Target, said: Said)`
(alongside `Agent::hear(at, said)` which treats `at == obs.offset` as
`Target::Here`, `D261`):

- **Shared-attention teaching (`Target::Gaze` / `Target::Offset`):** updates
  `Words::step(winner, n_concepts, Some(word))` (including uniform `Empty` views at
  `slot == 4`) while `Learner` acts by its normal drives (`pending_word = None`).
- **Unpointed comprehension query (`Target::Here`, zero coordinate hint):**
  - **Zero query self-teaching:** `Words::step` receives `None` so an unheard or
    `zero_all()`-wiped word never self-teaches onto pop-out gaze before choosing.
  - **1-step local contrastive word pull (`orient_gain >= 0.0`):** for each walkable
    cardinal `dir in Dir::ALL` (`obs.toward(dir) != Cell::Wall`):
    ```text
    x_dir = gaze::foveated_input(&obs.view, dir.delta(), focus, surround)
    h_dir = net.hidden(&x_dir)
    c_dir = concepts.nearest(&h_dir)
    r_dir = c_dir.map_or(0.0, |c| words.match_concept(w, c))
    bonus(dir) = orient_gain * (r_dir - mean_{d walkable} r_d)
    ```
    When any `bonus(dir) != 0.0`, `CompanionMind` passes `bonus` to
    `Apprentice::set_dir_bonus(bonus)` (consumed via `self.dir_bonus.take()` in
    `Apprentice::choose`, executing **zero float arithmetic** whenever `dir_bonus` is
    `None`, `D30`, `D261`).

### 3. Bias-free symmetric 2-choice E1 probe (`Chance <= 0.50`) & `D239` swap protocol

After two-world upbringing (`first = 3,000` steps in World 1 on `seed`,
`new = 1,000` steps in World 2 on `seed + 10,000`, `ScriptedPerson` naming
shared-attention gaze with **no LLM in the judged loop**, `D145`), `#1736` evaluates
a deterministic bank of `P = 40` (`20` `Food`-named + `20` `Empty`-named) cloned
snapshot probes (`Rng::new(seed ^ E1_PROBE_SALT)`, covering all `4 × 3 = 12` ordered
`(d_food, d_empty)` cardinal pairs):

- Each clone calls `new_world()` (`hippo.jump()`) and places `obs.offset` at an
  isolated unvisited coordinate `Pos { x: 1_000 + (p_idx as i32) * 50, y: 1_000 }`
  far beyond `horizon = 20` of any upbringing square (`D261`) at satiated energy
  (`energy = 80`, `hunger = 0.0`) on an `Empty` centre square with `Cell::Food` at
  `d_food`, `Cell::Empty` at `d_empty`, and `Cell::Wall` at the remaining 6 slots.
- On each of the `20` geometries, one cloned trial speaks `vocab[Food]`
  (`Target::Here`, scoring `1.0` iff `mind.act(&obs) == Action::Move(d_food)`) and a
  paired cloned trial speaks `vocab[Empty]` (`Target::Here`, scoring `1.0` iff
  `mind.act(&obs) == Action::Move(d_empty)`). Because `Apprentice::choose` selects
  among 6 actions (`Rest`, `Eat`, `Move × 4`), if `Graft::FELT`
  `mushroom.approach()` picks `Action::Eat` on fraction `p_non_move` of views when
  `dir_bonus` is `None`, any deterministic zero-link / word-deaf policy (`silent`,
  `unheard`, `zero_word`, `Words::zero_all()`) picks identical actions to `silent`
  and scores exact paired accuracy `(1 − p_non_move) × 0.50 == acc_silent in [0.00,
  0.50]` (`D263`).
- **`D239` Stateless Frozen-LLM Swap:** a parallel life on the same seed teaches
  shared-attention gaze through stateless `Translator A` (`"Look at the food!"`,
  `"That is a wall."`, `"Watch out for the hazard!"`, `"Here is empty."`), drops
  `Translator A`, and attaches a distinct stateless `Translator B` (`"please go to
  the food"`, `"now walk toward empty"`, sharing only harness `WordTable`) to
  translate all `40` probe prompts, scoring both swapped accuracy (`M2a`) and
  swapped `Words::zero_all()` leak-control accuracy (`M2b`).

## CLI (`src/bin/e1.rs`)

```sh
cargo run --release --bin e1 -- [--seed 101] [--gain G] [--llm-a CMD] [--llm-b CMD] [--out DIR]
cargo run --release --bin e1 -- --from 101 --seeds 2               # smoke
cargo run --release --bin e1 -- --from 101 --seeds 10 [--gain G] [--out DIR]
cargo run --release --bin e1 -- --merge DIR --from F --seeds 200   # fail-closed shard merge
```

## Pinned `D103` 200-seed marks (`D13`, `D103`, `D145`, `D147`, `D151`, `D239`, `D261`, `D263`)

1. **M1 E1 behavioural comprehension (`M1 = worst(M1a, M1b)`, `ScriptedPerson`, no LLM in judged loop, `D145`):**
   - **M1a honest step accuracy:** balanced `{Food, Empty}` 2-choice step accuracy
     (`40` probes/seed), `Interval::mean(&acc_honest).at_least(0.80)` (90% CI bottom
     `>= 0.80`; chance `<= 0.50`).
   - **M1b paired lift over `RandomPerson` control:** `lift_random = acc_honest −
     acc_random`, `Interval::mean(&lift_random).at_least(0.20)` (90% CI bottom
     `>= +0.20`).
2. **M2 `D239` stateless frozen-LLM swap & leak gate (`M2 = worst(M2a, M2b)`):**
   - **M2a swapped step accuracy (`Translator A -> Translator B`):**
     `Interval::mean(&acc_swapped).at_least(0.80)` (90% CI bottom `>= 0.80`).
   - **M2b swapped leak control (`Words::zero_all()` with `Translator B` in place,
     `D263`):** deterministic 2-way (`n/n -> Met`, `< n -> Missed`): per-seed
     balanced accuracy `<= 0.65` **and** `40/40` probe actions match the word-deaf
     `silent` baseline bit-for-bit.
3. **M3 World 1 → World 2 frozen-link behavioural transfer (`D151`):** snapshotting
   `(Net, Concepts, Words)` at `step = 3,000` (zero World 2 perceptual/concept/word
   updates), paired lift `frozen_lift = frozen_honest − frozen_random` on World-2-end
   probes, `Interval::mean(&frozen_lift).at_least(0.15)` (90% CI bottom `>= +0.15`).
4. **M4 four `D147` behavioural grounding invariants (`2-way: n/n -> Met, < n -> Missed`, `D261`, `D263`):**
   per seed all four hold:
   - `(1)` *Relabel:* bijective birth permutation of `Word(u8)` yields identical `40`
     probe actions and `f64::to_bits`-identical `acc_honest`.
   - `(2)` *Single-word lesion:* symmetric single-word lesion (`zero_word(vocab[Food])`
     on the `20` Food probes paired with `zero_word(vocab[Empty])` on the `20` Empty
     probes) yields balanced lesioned accuracy `<= 0.65` with `40/40` lesioned probe
     actions matching `silent` bit-for-bit, while spared-word actions match
     unlesioned actions bit-for-bit with spared accuracy `>= 0.80` and upbringing
     `sleeps`/`meals` bit-identical.
   - `(3)` *Unheard word:* unspoken `Word` outside `vocab` produces `40/40` probe
     actions identical to `silent` and balanced accuracy `<= 0.65`.
   - `(4)` *Scripted leak control:* `Words::zero_all()` on `ScriptedPerson` produces
     `40/40` probe actions identical to `silent` and balanced accuracy `<= 0.65`.
5. **M5 non-language upbringing guard & `D30` default-off bit-identity (`M5 = worst(M5a, M5b)`):**
   - **M5a upbringing `sleeps` guard (`docs/conversation § Marks`):** paired raw
     difference `sleep_diff = sleeps_e1 − sleeps_plain` (`plain` =
     `Setting::default().mind(seed)` across the exact same two worlds),
     `Interval::mean(&sleep_diffs).at_most(0.50)` (90% CI upper end `<= +0.50`).
   - **M5b default-off bit-identity (`D30`):** deterministic `n/n` check that silent
     `CompanionMind` at `orient_gain == 0.0` matches `Setting::default().mind(seed)`
     bit-for-bit (`sleeps`, `meals`, `surprise().to_bits()`, `believes(p)`), and
     `tests/golden.rs` and `tests/routing.rs` stay unchanged.

**Overall `D103` reading precedence** (printed only on an allocated 200-seed judging block):
1. `M4 == Missed || M5b == Missed` → **`Missed`** (`"regression: grounding or D30 bit-identity failed (stop)"`)
2. Any of `M1, M2, M3, M5a == Missed` → **`Missed`** (`"missed: E1 behavioural comprehension missed pinned mark(s); fix the piece (D151), stays off by default"`)
3. None `Missed` and any of `M1, M2, M3, M5a == Unclear` → **`Unclear`** (`"unclear: no mark missed, at least one 90% interval straddles its bar (D14, D151)"`)
4. All five `Met` → **`Met`** (`"met: E1 behavioural comprehension and D239 stateless LLM swap pass (#1736); stays off by default (D1)"`)

## Disclosed spent-seed smoke (`101–102`) & tuning grid (`101–110`, preview, no verdict; `D13`, `D261`, `D263`)

Pre-judging 6-action zero-link correction (`D263`): `D261` initially wrote `[0.35,
0.65]` on `M2b` and `M4.{2,3,4}` assuming 2 forced moves, whereas on spent seed
`110` `Graft::FELT` `mushroom.approach()` chose `Action::Eat` on `12/20` views when
`dir_bonus` was absent, giving `40/40` `silent`-identical actions at `acc = 0.200 <=
0.50` across every `orient_gain`. Before opening the PR or allocating any fresh
seeds, `D263` replaced the `0.35 <=` floor with `acc <= 0.65` + exact `40/40`
`silent`-action equality.

- **Smoke (`101–102`, `orient_gain = 1.0`, spent seeds, no verdict):** `M1a = 1.000`,
  `M1b = +0.500`, `M2a = 1.000`, `M2b = 2/2` (`mean 0.500`), `M3 = +0.500`,
  `M4 = 2/2`, `M5a = +0.000`, `M5b = 2/2`.
- **Tuning grid on spent seeds `101–110` (`concepts = 2.0 / 80`, `words = 0.05 / 0.0
  / 1.0`, `gaze = 0.25 / 3.0 / 0.0` fixed; no verdict):**

| `orient_gain` | `M1a` honest (`>= 0.80`) | `M1b` lift vs random (`>= +0.20`) | `M2a` `D239` swap (`>= 0.80`) | `M2b` swap leak (`<= 0.65` & `== silent`) | `M3` W1→W2 frozen lift (`>= +0.15`) | `M4` `D147` 4/4 | `M5a` `Δsleeps` (`<= +0.50`) | `M5b` `D30` | Pick objective `min(M1b, M3, M2a−0.5)` |
|---:|---|---|---|---|---|---|---|---|---:|
| `0.5` | `0.912 [0.853, 0.972]` | `+0.537 [+0.436, +0.639]` | `0.912 [0.853, 0.972]` | `10/10` (`mean 0.458`) | `+0.467 [+0.401, +0.534]` | `8/10` (`107`, `109` spared `< 0.80`) | `+0.000 [+0.000, +0.000]` | `10/10` | disqualified (`M4 8/10`) |
| **`1.0` (`PINNED`)** | **`1.000 [1.000, 1.000]`** | **`+0.613 [+0.524, +0.701]`** | **`1.000 [1.000, 1.000]`** | **`10/10` (`mean 0.458`)** | **`+0.512 [+0.496, +0.529]`** | **`10/10`** | **`+0.000 [+0.000, +0.000]`** | **`10/10`** | **`+0.500` (winner, smaller gain)** |
| `2.0` | `1.000 [1.000, 1.000]` | `+0.583 [+0.496, +0.669]` | `1.000 [1.000, 1.000]` | `10/10` (`mean 0.458`) | `+0.483 [+0.454, +0.511]` | `10/10` | `+0.000 [+0.000, +0.000]` | `10/10` | `+0.483` |
| `4.0` | `1.000 [1.000, 1.000]` | `+0.575 [+0.464, +0.686]` | `1.000 [1.000, 1.000]` | `10/10` (`mean 0.458`) | `+0.478 [+0.444, +0.511]` | `10/10` | `+0.000 [+0.000, +0.000]` | `10/10` | `+0.478` |
| `8.0` | `1.000 [1.000, 1.000]` | `+0.610 [+0.502, +0.718]` | `1.000 [1.000, 1.000]` | `10/10` (`mean 0.458`) | `+0.522 [+0.498, +0.547]` | `10/10` | `+0.000 [+0.000, +0.000]` | `10/10` | `+0.500` (tie → `1.0` smaller gain) |

`e1::Settings::PINNED` is frozen at `Settings { orient_gain: 1.0 }` (`e1::Life::PINNED`).
Fresh 200-seed judging block `7101–7300` is allocated and locked to `Life::PINNED` in
`src/bin/e1.rs` `BLOCKS` (`D264`, **NOT yet spent**; next fresh `7301+`, `D14`, `D189`).
