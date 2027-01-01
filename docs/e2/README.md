# E2 apprentice speech production & outbound LLM-swap mark (card #1737, D129, D145–D148, D239, D249, D253, D256, D278–D280, D287, D288)

Status: **`D4` lifted for `#1737` and `#1739` (`D279` `[stated]`); built off by default (`src/e2.rs`, `src/bin/e2.rs`, `D280`, `D287`), `D103` 200-seed marks & `101–110` tuning rule pinned before any run (`D13`), fresh block `8101–8300` allocated to `e2::Life::PINNED` (`D288`, NOT yet spent until its single label-gated judge run starts, `D14`)**. Builds directly on the Milestone `MC` grounded defaults (`D278`: `GroundedSettings::PINNED` and routes `25..=29` on by default in `Apprentice`, `life::Setting::default()`, and `Table::today()`, with `#1187` `Concepts` `cap = 80`, `#1191` `Words` `c2w` column-sum contrast `1.0`, `#1193` shared-attention `gaze`, `#1735` `Person` + stateless frozen-LLM `Translator`, `#1736` E1 sight comprehension, and `#1738` E3 remembered-map navigation all judged `met` on 200 fresh seeds each). Card `#1740` (rung-4 never-seen-world transfer) remains gated behind Milestone `M5` (`#1139`, `D150`, `D238`), and `src/caregiver.rs` remains strictly needs-only (`D44`).

## Why

Exchange E2 of [docs/conversation/README.md](../conversation/README.md) (`D145`, `D147`):
- **E1 & E3** proved inbound comprehension (`Word(u8) -> Concept -> Orient / Map Plan`): a person speaks, and the brain's learned `w2c` links steer sight and memory without any `Word -> Cell` table or LLM-side state (`D239`, `D272`, `D277`).
- **E2 (`#1737`)** closes the outbound loop (`Gaze Percept -> Net -> Concept -> Word(u8) -> Action::Say(Word) -> stateless frozen-LLM phrase`): when the apprentice attends to a target in shared attention, it chooses `Action::Say(Word)` from its own learned `c2w` weights, and the stateless frozen LLM phrases only that chosen discrete `Word(u8)` (`D129`, `D146`, `D239`).

## Body, sim & port semantics (`D50`, `D56`, `D57`, `D147`, `D280`, `D287`)

- **`body::Action::Say(Word)`**: uses existing `body::Word(pub u8)` (`0..=255`). Distinct from `Action::Cry(u8)` (`D51`, `D53`, `D147`: a cry carries innate need intensity + variant to a needs-only caregiver, never a learned referential symbol).
- **Rest-equivalent cost (`D57`)**: in `Sim::step`, `Action::Say(_)` has zero movement, zero extra energy toll, and zero food gain (`Event::Said`), paying only `basal_cost` (plus any fire-world `cold_cost`), identical to `Action::Rest` (`'t'` in `bin/dashboard` and `bin/mind`, preserving `'s'` for `slept`).
- **Stationary self-motion & `D56` wire stability**:
  - `physics::action_index` / `map_predicts` and `hippo::motor` map `Action::Rest | Action::Cry(_) | Action::Say(_) => 5` (stationary body step, keeping `physics::ACTIONS = 6`, `INPUTS = 42`, and `hippo::MOTORS = 6` unchanged).
  - `Heat::plan` maps `Action::Eat | Action::Cry(_) | Action::Say(_) => None`, and `Apprentice` `Tried::Say(Word)` credits `reward = felt - self.valence.rest` without mutating `self.valence.rest` (mirroring `Tried::Cry`).
  - `RandomAgent`, `ReflexAgent`, and `src/plug.rs` keep their 6-action wire protocol unchanged (`D56`).

## Routing seam & default isolation (`D1`, `D30`, `D74`, `D76`, `D280`, `D287`)

| # | Route | From | To | What | Not carried |
|---:|---|---|---|---|---|
| 30 | `Route::ConceptToSpeech` | `Language` | `Motor` | foveal `Concepts` -> `Words` `c2w` readout offering `Action::Say(Word)` to `choose` | no `Action::Say` option pushed; zero `Apprentice.rng` draw; silent behaviour byte-identical |

- `Route::ALL` becomes `[Route; 30]` (bit 29 inside `Table.routes: u32`, `30 <= 32`).
- **`Route::TODAY` (`[Route; 25]`), `Table::today()`, `Table::grounded()`, and `Table::legacy_mentor()` remain 100% unchanged** until `#1737`'s own later standalone `D1` default-flip PR (`D1`, `D15`, `D151`).
- `pub const fn Table::speaking() -> Self` (`TODAY_MASK | Route::ConceptToSpeech.bit()`) enables route 30 explicitly.
- **RNG & Routing Mark 3 invariant**: `Apprentice::choose` draws one `self.rng.unit()` tie-break jitter per entry in `options`. `Action::Say(word)` is pushed onto `options` **only** when `carries(Route::ConceptToSpeech)` holds, an E2 speech turn is active, and `Grounded` yields `Some(word)`. Thus:
  1. Default `Apprentice`, `Setting::default().mind(seed)`, and **all 7 golden hashes in `tests/golden.rs`** stay 100% byte-identical;
  2. An E2-configured `Apprentice` behind `Table::today()` (or with `Region::Language` or `Region::Motor` asleep) pushes zero `Say` options, consumes zero extra `Apprentice.rng` draws, and runs 100% byte-identically to default `Apprentice`.

## Strictly local production rule (`D2`, `D8`, `D16`, `D18`, `D33`, `D129`, `D147`, `D239`, `D287`)

- **Built-in turn timing, learned word choice (`docs/conversation/README.md`)**: v1 has no grammar, so *when* to speak is built in (a 1-step speaking turn prompt `Apprentice::prompt_say()` / `PersonEvent::PromptSay`, `:say` in `bin talk` and E2 probe snapshots, giving the speech option `say_urge = 10.0`; optional `spontaneous_rate` defaults to `0.0`), while *which* `Word(u8)` is 100% learned locally.
- **Shared-attention foveal readout**: on an awake step where `Route::ViewToConcepts` and `Route::ConceptToSpeech` carry:
  1. Compute `g_slot = gaze_index(&obs.view).0` -> `foveated_input(&obs.view, Observation::view_delta(g_slot), focus = 3.0, surround = 0.0)` -> `h_fov = net.hidden(&x_fov)` -> `c_fov = concepts.nearest(&h_fov)` (`D256`, read-only `nearest` before `concepts.win` so probes never mutate prototypes or self-teach).
  2. Score heard words in **`words.heard_order()` only** via `Words::produce_concept_turn` (`c2w` column-sum contrast `1.0`, `D253`). If `heard_order` is empty (`0` words ever heard), return `None` (`0` emissions; never invents an unspoken `Word(u8)`, `D147`).
  3. Select `argmax` over `heard_order`, breaking exact ties (`<= 1e-12`, including `0.0` ties after `Words::zero_all()` or `zero_word(w)`) uniformly over `tied` in `heard_order` via a dedicated salted turn stream (`seed ^ GROUNDED_SPEECH_SALT` mixed with `(step, speech_turns)`, drawn **only** when `tied.len() > 1`). Because `heard_order` is ordered by first-heard time and `(seed, step, speech_turns)` is independent of `Word(u8)` ids, tie-breaking is bit-for-bit invariant under any birth permutation of `Word(u8)` (`D147` relabel) and hits `1 / heard_count` chance under `Words::zero_all()`.
  4. Zero `Concept -> Cell` or `Word -> Cell` table exists anywhere in the learner.

## `TalkSession` outbound phrasing & bit-for-bit replay (`D146`, `D258`, `D259`, `D275`, `D287`, `Q90`)

- Existing inspection-only `:ask` (`PersonEvent::Ask`) remains unchanged (`T1`–`T6` backwards-compatible).
- New `:say` (`PersonEvent::PromptSay`, wired via `E3Mind::prompt_say()`) logs outside-input `TranscriptRecord::Prompt { step }` (with `#[serde(default)] e2: E2Config` on `TranscriptRecord::Header`).
- When `mind.act(&obs)` returns `Action::Say(word)`, `sim.step` logs `Action::Say(word)` / `Event::Said`, and `Person` renders `word` outbound through `translate_out(translator, token)` (enforcing `D146`'s fail-closed `CLOSED_CLASS` no-added-content guard) into display-only `TranscriptRecord::Said { step, word: word.0, rendered }`.
- `replay_session` consumes `Prompt`, ignores display-only `Said`, invokes **zero `Translator`**, and reconstructs `Action::Say(word)`, `Event::Said`, and all mind/world bits `f64::to_bits`-identically (`T7`, `Q90`).

## Pinned `D103` 200-seed marks (pinned before any run, `D13`, `D287`)

Two-world bush life (`life::bushes()`, `first = 3_000` on `seed`, `new = 1_000` on `seed + 10_000`, `Apprentice` with `GroundedSettings::PINNED` + `e2::Settings::PINNED` behind `Table::speaking()`), `ScriptedPerson` (`Target::Gaze`, 4-word `Word(u8)` vocab + 1 unspoken `Word`, no LLM in judged loop) paired per seed against `RandomPerson` (`D147`), probed on up to `MAX_CAT_PROBES = 25` evenly spaced cloned World 2 waking snapshots per present attended category `{Food, Wall, Hazard, Empty}` (`<= 100` snapshots/seed, calling `prompt_say()` on each clone and scoring `mind.act(&probe_obs) == Action::Say(vocab[cat])`, macro-averaged across categories present in World 2 with `Food` and `Wall` reported separately; zeroed/lesioned chance checks `M2b`, `M4.2`, `M4.4` evaluate `ZEROED_DRAWS_PER_CAT = 100` prompted turns per present category so `Binomial(100, 0.25) <= 0.45` holds at `> 4.7 sigma`):

1. **`M1` (`worst(M1a, M1b)`) — Behavioural E2 `Action::Say(Word)` production (`D145`)**:
   - `M1a`: honest macro accuracy `Interval::mean(&acc_honest).at_least(0.70)` (`>= 0.70` vs `0.25` 4-word chance).
   - `M1b`: paired lift `acc_honest - acc_random` `Interval::mean(&lift_random).at_least(0.20)`.
2. **`M2` (`worst(M2a, M2b)`) — `D239` outbound stateless frozen-LLM swap & zeroed-link leak**:
   - `M2a`: teach via `LivePerson` + `Translator A`, swap to stateless `Translator B` (`"i see {word}"`), phrase every emitted `Action::Say(w)` via `translate_out(&B, tok)` and re-parse via `translate_in(&B, &phrased)` -> round-trip accuracy `Interval::mean(&acc_swapped).at_least(0.70)`.
   - `M2b`: deterministic `200/200` `Words::zero_all()` with `Translator B` live in the outbound loop -> macro round-trip accuracy `<= 0.45` (`ZERO_LINK_CEILING`, around `0.25` chance).
3. **`M3` — World 1 -> World 2 frozen-link speech transfer (`D151`)**:
   - Freeze `(Net, Concepts, Words)` at `step = 3,000`; World 2 behavioural `Action::Say(Word)` lift `frozen_honest - frozen_random` `Interval::mean(&frozen_lift).at_least(0.15)`.
4. **`M4` — Deterministic `200/200` `D147` behavioural grounding + `S_4` symmetry (`5/5`)**:
   - `M4.1` Birth `Word(u8)` relabel `f64::to_bits` accuracy identity + isomorphic `Action::Say(perm[w])` actions + identical upbringing `sleeps`/`meals`;
   - `M4.2` Single-word lesion (`zero_word(Food)` & `zero_word(Wall)`): direct `f64::to_bits` non-lesioned `w2c`/`c2w` weight sparing (`D273`) with `0` unforced positive `production_score` on lesioned word, lesioned-category accuracy `<= 0.45`, bit-identical `Action::Say(w*)` on probes where unlesioned `honest` had positive `production_score` on `w* != lesioned`, and non-degraded non-lesioned category accuracy;
   - `M4.3` Unheard `Word` never spoken (`0` `Action::Say(unspoken)` emissions across upbringing and probes);
   - `M4.4` Scripted `Words::zero_all()` leak control (`<= 0.45`);
   - `M4.5` `24/24` `S_4` sensory-channel permutation invariance across all World 2 views (`D7`, `D8`, `D18`).
5. **`M5` (`worst(M5a, M5b)`) — Non-language guard & `D30` default-off bit-identity**:
   - `M5a`: `sleeps_e2 - sleeps_default` `Interval::mean(&sleep_diffs).at_most(0.50)`.
   - `M5b`: deterministic `200/200` `D30` default-off bit-identity (E2-configured `Apprentice` behind `Table::today()`, even with `prompt_say()`, emits `0` `Action::Say` actions and matches `Setting::default().mind(seed)` bit-for-bit; all 7 `tests/golden.rs` hashes unchanged).

**Strict `(a)->(d)` `D103` reading precedence** (printed only on the active allocated 200-seed judging block `8101..=8300` locked to `e2::Life::PINNED`, `D14`, `D288`): `(a)` `M4` or `M5b` `Missed` -> `Missed` (stop); `(b)` any of `M1, M2, M3, M5a` `Missed` -> `Missed` (fix forward, `D151`, stays off); `(c)` none `Missed` and any `Unclear` -> `Unclear` (stays off); `(d)` all `Met` -> `Met` (stays off until its own `D1` flip PR with Nano's OK).

## Pre-registered spent `101–110` tuning specification (`D287`)

1. Smoke `e2 --from 101 --seeds 2` (`101–102`).
2. Evaluate the 3-point grid `spontaneous_rate in {0.0, 0.02, 0.05}` at fixed `say_urge = 10.0` and fixed `concepts`/`words`/`gaze`/`e1`/`e3` `PINNED` settings across spent tuning seeds `101–110` (disclosing all 3 rows below; spent seeds only, no verdict).
3. Require `M2b = 10/10`, `M4 = 10/10`, `M5b = 10/10`, and `mean(sleep_diff) <= 0.50`, and pick the `spontaneous_rate` maximizing `min(mean(lift_random), mean(frozen_lift), mean(acc_swapped) - 0.25)`, breaking ties within `1e-9` toward **smaller** `spontaneous_rate`, frozen as `e2::Settings::PINNED` / `e2::Life::PINNED`.

## Disclosed spent `101–102` smoke & `101–110` tuning results (`D287`)

3-point `spontaneous_rate in {0.0, 0.02, 0.05}` grid at fixed `say_urge = 10.0` across spent tuning seeds `101–110` (spent seeds only, no verdict):

| `spontaneous_rate` | Mean spont `Say`s | `M1a` honest (`Food` / `Wall`) | `M1b` lift vs `RandomPerson` | `M2a` swap A->B (`M2b` leak, pass) | `M3` W1->W2 frozen lift | `M4` `5/5` `D147+S_4` | `M5a` `dslp` (`M5b` `D30`) | Pick objective `min(...)` |
|---|---:|---|---:|---|---:|---:|---|---:|
| **`0.00`** | **`0.0`** | **`1.000` (`1.000` / `1.000`)** | **`+0.800`** | **`1.000` (`0.255`, `10/10`)** | **`+0.750`** | **`10/10`** | **`+0.00` (`10/10`)** | **`0.750`** |
| `0.02` | `78.6` | `1.000` (`1.000` / `1.000`) | `+0.750` | `1.000` (`0.252`, `10/10`) | `+0.675` | `10/10` | `+0.50` (`10/10`) | `0.675` |
| `0.05` | `201.2` | `1.000` (`1.000` / `1.000`) | `+0.800` | `1.000` (`0.244`, `10/10`) | `+0.750` | `10/10` | `+3.00` (`10/10`) | `0.750` |

Frozen candidate (`e2::Settings::PINNED` / `e2::Life::PINNED`): **`spontaneous_rate = 0.00, say_urge = 10.0`** (ties within `1e-9` broken toward smaller `spontaneous_rate`; locked to allocated fresh block `8101..=8300` in `src/bin/e2.rs`, NOT yet spent, `D14`, `D288`).

Full `e2 --from 101 --seeds 10` output for frozen `e2::Life::PINNED` (`spontaneous_rate = 0.00`):

```text
seed spont cap words prbs says    hon   food   wall   rand   swap  sleak  frz_h  frz_r  dslp m2b  m4 m5b
  101  0.00   4     4  100    0  1.000  1.000  1.000  0.000  1.000  0.245  1.000  0.000  +0.0  ok  ok  ok
  102  0.00   4     4  100    0  1.000  1.000  1.000  0.500  1.000  0.268  1.000  0.500  +0.0  ok  ok  ok
  103  0.00   4     4  100    0  1.000  1.000  1.000  0.000  1.000  0.225  1.000  0.250  +0.0  ok  ok  ok
  104  0.00   5     4  100    0  1.000  1.000  1.000  0.000  1.000  0.263  1.000  0.000  +0.0  ok  ok  ok
  105  0.00   5     4  100    0  1.000  1.000  1.000  0.500  1.000  0.293  1.000  0.250  +0.0  ok  ok  ok
  106  0.00   5     4  100    0  1.000  1.000  1.000  0.000  1.000  0.242  1.000  0.000  +0.0  ok  ok  ok
  107  0.00   5     4  100    0  1.000  1.000  1.000  0.000  1.000  0.275  1.000  0.000  +0.0  ok  ok  ok
  108  0.00   5     4  100    0  1.000  1.000  1.000  0.500  1.000  0.227  1.000  0.250  +0.0  ok  ok  ok
  109  0.00   5     4  100    0  1.000  1.000  1.000  0.250  1.000  0.275  1.000  1.000  +0.0  ok  ok  ok
  110  0.00   5     4  100    0  1.000  1.000  1.000  0.250  1.000  0.235  1.000  0.250  +0.0  ok  ok  ok

marks (10 seeds, mean spontaneous_says 0.0):
  M1a honest macro Action::Say accuracy (>= 0.70): +1.000 [+1.000, +1.000] -> met  (food 1.000, wall 1.000)
  M1b lift vs RandomPerson (>= +0.20):            +0.800 [+0.680, +0.920] -> met
  M1  combined behavioural production:            met
  M2a D239 outbound swap A->B (>= 0.70):          +1.000 [+1.000, +1.000] -> met
  M2b D239 outbound zero_all (<= 0.45):           10/10 (mean 0.255) -> met
  M2  combined D239 outbound swap & leak gate:    met
  M3  W1->W2 frozen-link Action::Say lift (>= +0.15): +0.750 [+0.588, +0.912] -> met
  M4  D147 + S_4 5/5 behavioural grounding:       10/10 -> met
  M5a sleeps_e2 - sleeps_default (<= +0.50):      +0.000 [+0.000, +0.000] -> met
  M5b D30 Table::today() default-off bit-identity: 10/10 -> met
  M5  combined non-language & D30 guard:          met

reading: none (not an allocated 200-seed judging block)
```
