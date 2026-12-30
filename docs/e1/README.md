# E1 behavioural directional comprehension & LLM-swap mark (card #1736, D145, D147, D239, D240, D260)

**Status:** docs-first v1 design (`D41`, `D212`, `D260`), authorized under `D240`
(`[stated]`, lifting `D4` narrowly for `#1735`, `#1736`, and `#1738` now that
`#1187`, `#1191`, `#1193`, and `#1735` are built). **Off by default** (`D1`, `D30`):
`Apprentice` defaults, `Table::today()`, `src/caregiver.rs` (`D44`),
`src/mentor.rs`, `src/plug.rs` (`D56`), `tests/golden.rs`, and `tests/routing.rs`
remain untouched and byte-identical.

No code or fresh seeds yet (`D13`, `D14`, `D189`, `D212`); `#1736`'s build PR adds
`src/e1.rs` and `src/bin/e1.rs`, pins exact `D103` numeric bars before any run,
and tunes on spent `101–110` only.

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

## Scope boundary across `MC` / `M4` / `M6` (`D148`, `D238`–`D240`, `D260`)

| Card | Owns | Leaves untouched / defers |
|---|---|---|
| `#1187`–`#1193` | Read-only `Concepts` (`2.0 / 80`, `D248`), `Words` (`0.05 / 0.0 / 1.0`, `D253`), and `S_4`-symmetric `gaze` (`0.25 / 3.0 / 0.0`, `D256`) | Planner actions |
| `#1735` (`src/talk.rs`) | `Person` (`ScriptedPerson`, `RandomPerson`, `LivePerson`), stateless `Translator` (`LocalLlmTranslator` + `LexicalTranslator`), `WordTable`, `transcript.jsonl`, bit-for-bit replay (`D259`) | Learning rules & planner actions |
| **`#1736` (`docs/e1`, next `src/e1.rs`, `src/bin/e1.rs`)** | Off-by-default `CompanionMind` behavioural E1 directional comprehension (`Agent::act`), balanced `{Food, Empty}` 2-choice probes, `D147` 4 grounding checks, `D239` stateless LLM-swap + leak mark, W1→W2 frozen transfer, upbringing `sleeps` guard | Default `Apprentice`, `Table::today()`, E3 out-of-view map lookup (`#1738`), `Action::Say` (`#1737` in `M6`) |
| `#1738` | E3 food word out of view → goes to remembered food on map (`Q92`) | E4 tasks (`#1739`) & M5 transfer (`#1740`, both `M6`, `D240`) |

## Mechanism (`D2`, `D7`, `D8`, `D16`, `D18`, `D33`, `D147`, `D239`, `D260`)

### 1. Cutting the legacy kind-keyed `told` / `lexicon` leak (`CompanionMind`)

`Apprentice::hear` (`src/apprentice.rs`) normally writes `(at, word)` into a legacy
mentor `told: HashMap<Pos, Word>` and 4-`Cell`-kind `lexicon: HashMap<Word, Belief>`
(`Route::Word`, `Route::ViewToWords`, `Route::WordToModel`, `Route::Meaning`).
Leaving those four legacy routes active in `#1736` would violate `D147`:
1. `lexicon` stores a 4-`Cell`-kind `Belief` outside `Concepts` and `Words`;
2. `told` requires a pointed target coordinate `at`; and
3. `Words::zero_all()` would not wipe `lexicon`, breaking the leak control.

`CompanionMind` (in `src/e1.rs`, implementing `Agent`, off by default) wraps:
- `Learner` constructed via `Setting::default().mind(seed)` (`D244`) and routed
  through `Table::today().without(Route::Word).without(Route::WordToModel).without(Route::ViewToWords).without(Route::Meaning)`
  so `Apprentice.told`, `Apprentice.lexicon`, and `Memory::hear` stay **100% empty**
  while every default non-mentor brain route (`20` routes: drive, curiosity, maps,
  sleep, dream, patterns, hippo, neuromod, felt mushroom) runs unchanged; and
- `#1193`/`#1735`'s `(Net, foveal Concepts, Words)` stack at fixed pinned settings
  (`concepts::Settings::PINNED` `{ recruit: 2.0, cap: 80 }`, `words::Settings::PINNED`
  `{ rate: 0.05, decay: 0.0, contrast: 1.0 }`, `gaze::Settings::PINNED`
  `{ uniform_rate: 0.25, focus: 3.0, surround: 0.0 }`).

### 2. Shared-attention teaching (`Target::Gaze`) vs unpointed comprehension (`Target::Here`)

- **Shared-attention teaching (`Target::Gaze`, `at != obs.offset` or gaze-aligned):**
  During upbringing, `Person` follows the apprentice's overt pop-out gaze `g_t`
  (`Voice(0)`, `Word(u8)`), updating `Words::step(winner, n_concepts, Some(word))`
  while `Learner` acts by its normal drives (hunger, curiosity, learned pain/wall
  avoidance).
- **Unpointed comprehension utterance (`Target::Here`, `at == obs.offset` `(0, 0)`):**
  When the person speaks a word `w` with **no coordinate hint** (`at == obs.offset`):
  - **Zero query self-teaching:** `Words::step` receives `None` on that query so an
    unheard or `zero_all()`-wiped word never self-teaches onto whatever happens to
    sit at pop-out gaze `g_t` before choosing an action.
  - **1-step local contrastive word pull (`orient_gain >= 0.0`):** `CompanionMind`
    holds `pending_word = Some(w)` for the current `act(&obs)` call only (cleared
    immediately when `act` returns). For each walkable cardinal `dir in Dir::ALL`
    (`obs.toward(dir) != Cell::Wall`):
    ```text
    x_dir = gaze::foveated_input(&obs.view, dir.delta(), focus, surround)
    h_dir = net.hidden(&x_dir)
    c_dir = concepts.nearest(&h_dir)
    r_dir = c_dir.map_or(0.0, |c| words.match_concept(w, c))
    bonus(dir) = orient_gain * (r_dir - mean_{d walkable} r_d)
    ```
    `bonus(dir)` enters `Apprentice::choose` via a minimal off-by-default
    per-direction bonus hook (`Option<[f64; 4]>` defaulting to `None`, so default
    `Apprentice` and `tests/golden.rs` stay bit-for-bit identical, `D30`).
  - **Locality & pain safety (`D2`, `D33`):** `bonus(dir)` is a pure forward
    readout + lateral subtractive mean-centering across the 4 cardinal motor options
    (`Q11` not triggered). Learned `toll` pain avoidance on `Cell::Hazard` remains
    active, and `bonus(dir) == 0.0` whenever `orient_gain == 0.0`, `pending_word ==
    None`, `w` is unheard, `zero_word(w)` was called, or `Words::zero_all()` wiped
    the word layer.

### 3. Bias-free symmetric 2-choice E1 probe (`Chance = 0.50`) & `D239` swap protocol

Because `Learner::act` observes `obs.view` before choosing (and `Memory`/`completer`
novelty differs behind `Food` vs `Empty` even when `hunger == 0.0`), naive
`Food`-only probes would let a word-deaf `Learner` step toward visible `Food` ~95%
of the time from raw sight alone — defeating both `RandomPerson` and `Words::zero_all()`.

Instead, after two-world upbringing (`first = 3,000` steps in World 1 on `seed`,
`new = 1,000` steps in World 2 on `seed + 10,000`, `ScriptedPerson` naming
shared-attention gaze with **no LLM in the judged loop**, `D145`), `#1736` evaluates
a deterministic bank of `P = 40` (`20` `Food`-named + `20` `Empty`-named) cloned
snapshot probes (`Rng::new(seed ^ E1_PROBE_SALT)`, cloning `CompanionMind` per probe
so probes never perturb life state or `sleeps`):

- Each probe places the cloned mind at satiated energy (`energy = setpoint = 80`,
  `hunger = 0.0`) on an `Empty` centre square with **two walkable cardinal
  corridors** — one holding `Cell::Food` (`d_food`), one holding `Cell::Empty`
  (`d_empty`), and the remaining two cardinals holding `Cell::Wall` (cycled across
  all `4 × 3 = 12` ordered `(d_food, d_empty)` cardinal pairs).
- On each geometry:
  1. **Food probe:** speak `vocab[Food]` unpointed (`Target::Here`) and score `1.0`
     iff `mind.act(&obs) == Action::Move(d_food)` else `0.0`.
  2. **Empty probe:** on an identical fresh clone of the mind and geometry, speak
     `vocab[Empty]` unpointed (`Target::Here`) and score `1.0` iff
     `mind.act(&obs) == Action::Move(d_empty)` else `0.0`.
- **Exact `50.0%` word-deaf baseline:** Any policy whose action does not depend on
  which word was spoken (including a 100% `Food`-seeker, `Words::zero_all()`, or an
  unheard word) scores `(p_food + (1 − p_food)) / 2 = 0.50` exact expectation!

**`D239` Stateless Frozen-LLM Swap Protocol (additive mark):**
On the same seed, a parallel text-taught life teaches shared-attention gaze through
stateless **`Translator A`** (phrasing set A, e.g. `"look at the food"`, `"see that
empty space"`), drops `Translator A`, attaches a different stateless
**`Translator B`** (different phrasing/model, e.g. `"go to food"`, `"find empty"`,
zero shared state or notes file, sharing only the harness `WordTable`) to translate
all `40` E1 probe prompts, and scores both **(a) swapped accuracy** and **(b)
swapped `Words::zero_all()` leak-control accuracy** with `Translator B` still in
place (`D239`).

## Planned CLI (`src/bin/e1.rs`, in `#1736`'s build PR)

```sh
cargo run --release --bin e1 -- --seed 101 [--gain G] [--llm-a CMD] [--llm-b CMD] [--out DIR]
cargo run --release --bin e1 -- --from 101 --seeds 2               # smoke
cargo run --release --bin e1 -- --from 101 --seeds 10 --out DIR    # tuning preview + CSV
cargo run --release --bin e1 -- --merge DIR --from F --seeds 200   # fail-closed shard merge
```

## Draft `D103` marks (`D145`, `D212`, `D239`, `D260` — draft now; exact bars pinned in `#1736` build PR before any run, `D13`)

1. **M1 E1 behavioural comprehension (`M1 = worst(M1a, M1b)`, no LLM in loop, `D145`):**
   - **M1a honest step accuracy:** balanced `{Food, Empty}` 2-choice step accuracy,
     draft 90% CI bottom `>= 0.80` (chance `0.50`).
   - **M1b lift over `RandomPerson` control:** paired `honest − random_person`,
     draft bottom `>= +0.20`.
2. **M2 `D239` stateless frozen-LLM swap & leak gate (`M2 = worst(M2a, M2b)`):**
   - **M2a swapped step accuracy (`Translator A -> Translator B`):** draft 90% CI
     bottom `>= 0.80`.
   - **M2b swapped leak control (`Words::zero_all()` with `Translator B` in place):**
     deterministic `n/n` check that per-seed balanced accuracy falls into
     `[0.35, 0.65]` (failing `>= 0.80`, proving `Translator B` has zero route to the
     answer).
3. **M3 World 1 → World 2 frozen-link behavioural transfer (`D151`):** freezing
   `(Concepts, Words)` at `step = 3,000` (zero World 2 updates), paired E1 step
   lift `frozen_honest − frozen_random_person`, draft bottom `>= +0.15`.
4. **M4 four `D147` grounding invariants (deterministic `n/n` → `Met`, `< n` → `Missed`):**
   - *Relabel (`D147` 1):* bijective birth `Word(u8)` permutation yields identical
     probe actions and `f64::to_bits`-identical accuracy.
   - *Single-word lesion (`D147` 2):* symmetric single-word lesion (`zero_word(vocab[Food])`
     on Food probes + `zero_word(vocab[Empty])` on Empty probes) drops lesioned-word
     accuracy into `[0.35, 0.65]` chance while keeping spared-word actions
     bit-identical (`>= 0.80`) and upbringing `sleeps`/`meals` bit-identical.
   - *Unheard word (`D147` 3):* unspoken `Word` yields `[0.35, 0.65]` balanced
     chance (matching silent actions bit-for-bit).
   - *Leak control (`D147` 4):* `ScriptedPerson` `Words::zero_all()` drops balanced
     accuracy into `[0.35, 0.65]` chance.
5. **M5 non-language guard & `D30` default-off bit-identity (`M5 = worst(M5a, M5b)`):**
   - **M5a upbringing `sleeps` guard (`docs/conversation § Marks`):** paired raw
     difference `sleeps_E1 − sleeps_plain`, draft 90% CI upper end `<= +0.50`.
   - **M5b default-off bit-identity (`D30`):** deterministic `n/n` check that
     `orient_gain == 0.0` / plain `Learner` matches `Setting::default().mind(seed)`
     bit-for-bit, and `tests/golden.rs` and `tests/routing.rs` are unchanged.

## Seeds and governance (`D13`, `D14`, `D189`, `D212`, `D260`)

- **Design PR (now):** `docs/e1/README.md` only; zero seeds run.
- **Build PR (next):** pin final numeric bars in `docs/e1/README.md` before any run
  (`D13`, `D212`), smoke spent `101–102`, tune `orient_gain` on spent `101–110` only
  (all rows disclosed, no verdict), keep `BLOCKS = &[]` in `src/bin/e1.rs` and
  `.github/judge/{run,report}.sh` parked fail-closed (`D243`).
- **Fresh 200-seed judging block:** none allocated; requires Nano's separate direct
  OK (`7101+`, `D14`, `D189`, `D257`).
