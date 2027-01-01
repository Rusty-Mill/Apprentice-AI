# E2 apprentice speech production & outbound LLM-swap mark (card #1737, D129, D145–D148, D239, D249, D253, D256, D278–D280)

Status: **`D4` lifted for `#1737` and `#1739` (`D279` `[stated]`); v1 design recorded (`D280` `[default]`, draft `D103` marks per `D212`, zero fresh seeds allocated or spent, off by default per `D1`, `D30`)**. Builds directly on the Milestone `MC` grounded defaults (`D278`: `GroundedSettings::PINNED` and routes `25..=29` on by default in `Apprentice`, `life::Setting::default()`, and `Table::today()`, with `#1187` `Concepts` `cap = 80`, `#1191` `Words` `c2w` column-sum contrast `1.0`, `#1193` shared-attention `gaze`, `#1735` `Person` + stateless frozen-LLM `Translator`, `#1736` E1 sight comprehension, and `#1738` E3 remembered-map navigation all judged `met` on 200 fresh seeds each). Card `#1740` (rung-4 never-seen-world transfer) remains gated behind Milestone `M5` (`#1139`, `D150`, `D238`), and `src/caregiver.rs` remains strictly needs-only (`D44`).

## Why

Exchange E2 of [docs/conversation/README.md](../conversation/README.md) (`D145`, `D147`):
- **E1 & E3** proved inbound comprehension (`Word(u8) -> Concept -> Orient / Map Plan`): a person speaks, and the brain's learned `w2c` links steer sight and memory without any `Word -> Cell` table or LLM-side state (`D239`, `D272`, `D277`).
- **E2 (`#1737`)** closes the outbound loop (`Gaze Percept -> Net -> Concept -> Word(u8) -> Action::Say(Word) -> stateless frozen-LLM phrase`): when the apprentice attends to a target in shared attention, it chooses `Action::Say(Word)` from its own learned `c2w` weights, and the stateless frozen LLM phrases only that chosen discrete `Word(u8)` (`D129`, `D146`, `D239`).

## Body, sim & port semantics (`D50`, `D56`, `D57`, `D147`, `D280`)

- **`body::Action::Say(Word)`**: uses existing `body::Word(pub u8)` (`0..=255`). Distinct from `Action::Cry(u8)` (`D51`, `D53`, `D147`: a cry carries innate need intensity + variant to a needs-only caregiver, never a learned referential symbol).
- **Rest-equivalent cost (`D57`)**: in `Sim::step`, `Action::Say(_)` has zero movement, zero extra energy toll, and zero food gain (`Event::Said`), paying only `basal_cost` (plus any fire-world `cold_cost`), identical to `Action::Rest`.
- **Stationary self-motion & `D56` wire stability**:
  - `physics::action_index` / `map_predicts` and `hippo::motor` map `Action::Rest | Action::Cry(_) | Action::Say(_) => 5` (stationary body step, keeping `physics::ACTIONS = 6`, `INPUTS = 42`, and `hippo::MOTORS = 6` unchanged).
  - `Heat::plan` maps `Action::Eat | Action::Cry(_) | Action::Say(_) => None`, and `Apprentice` `Tried::Say(Word)` credits `reward = felt - self.valence.rest` without mutating `self.valence.rest` (mirroring `Tried::Cry`).
  - `RandomAgent`, `ReflexAgent`, and `src/plug.rs` keep their 6-action wire protocol unchanged (`D56`).

## Routing seam & default isolation (`D1`, `D30`, `D74`, `D76`, `D280`)

| # | Route | From | To | What | Not carried |
|---:|---|---|---|---|---|
| 30 | `Route::ConceptToSpeech` | `Language` | `Motor` | foveal `Concepts` -> `Words` `c2w` readout offering `Action::Say(Word)` to `choose` | no `Action::Say` option pushed; zero `Apprentice.rng` draw; silent behaviour byte-identical |

- `Route::ALL` becomes `[Route; 30]` (bit 29 inside `Table.routes: u32`, `30 <= 32`).
- **`Route::TODAY` (`[Route; 25]`), `Table::today()`, `Table::grounded()`, and `Table::legacy_mentor()` remain 100% unchanged** until `#1737`'s own later standalone `D1` default-flip PR (`D1`, `D15`, `D151`).
- `pub const fn Table::speaking() -> Self { Self::today().with(Route::ConceptToSpeech) }` enables route 30 explicitly.
- **RNG & Routing Mark 3 invariant**: `Apprentice::choose` draws one `self.rng.unit()` tie-break jitter per entry in `options`. `Action::Say(word)` is pushed onto `options` **only** when `carries(Route::ConceptToSpeech)` holds, an E2 speech turn is active, and `Grounded` yields `Some(word)`. Thus:
  1. Default `Apprentice`, `Setting::default().mind(seed)`, and **all 7 golden hashes in `tests/golden.rs`** stay 100% byte-identical;
  2. An E2-configured `Apprentice` behind `Table::today()` (or with `Region::Language` or `Region::Motor` asleep) pushes zero `Say` options, consumes zero extra `Apprentice.rng` draws, and runs 100% byte-identically to default `Apprentice`.

## Strictly local production rule (`D2`, `D8`, `D16`, `D18`, `D33`, `D129`, `D147`, `D239`)

- **Built-in turn timing, learned word choice (`docs/conversation/README.md`)**: v1 has no grammar, so *when* to speak is built in (a 1-step speaking turn prompt `Apprentice::prompt_say()` / `PersonEvent::PromptSay`, `:say` in `bin talk` and E2 probe snapshots, giving the speech option a fixed turn urge above routine move/eat/rest; optional `spontaneous_rate` defaults to `0.0`), while *which* `Word(u8)` is 100% learned locally.
- **Shared-attention foveal readout**: on an awake step where `Route::ViewToConcepts` and `Route::ConceptToSpeech` carry:
  1. Compute `g_slot = gaze_index(&obs.view).0` -> `foveated_input(&obs.view, Observation::view_delta(g_slot), focus = 3.0, surround = 0.0)` -> `h_fov = net.hidden(&x_fov)` -> `c_fov = concepts.nearest(&h_fov)` (`D256`, read-only `nearest` so probes never mutate prototypes).
  2. Score heard words in **`words.heard_order()` only** via `c2w` column-sum contrast `1.0` (`D253`). If `heard_order` is empty (`0` words ever heard), return `None` (`0` emissions; never invents an unspoken `Word(u8)`, `D147`).
  3. On a prompted E2 turn with non-empty `heard_order`, select `argmax` over `heard_order`, breaking exact ties (`<= 1e-12`, including `0.0` ties after `Words::zero_all()` or `zero_word(w)`) uniformly over `tied` in `heard_order` via a dedicated salted stream `Rng::new(seed ^ GROUNDED_SPEECH_SALT)` (drawn only when `tied.len() > 1`). Because `heard_order` is ordered by first-heard time, tie-breaking is bit-for-bit invariant under any birth permutation of `Word(u8)` ids (`D147` relabel) and hits exact `1 / heard_count` chance under `Words::zero_all()`.
  4. Zero `Concept -> Cell` or `Word -> Cell` table exists anywhere in the learner.

## `TalkSession` outbound phrasing & bit-for-bit replay (`D146`, `D258`, `D259`, `D275`, `Q90`)

- Existing inspection-only `:ask` (`PersonEvent::Ask`) remains unchanged (`T1`–`T6` backwards-compatible).
- New `:say` (`PersonEvent::PromptSay`) logs outside-input `TranscriptRecord::Prompt { step }` (with `#[serde(default)] e2: E2Config` on `TranscriptRecord::Header`).
- When `mind.act(&obs)` returns `Action::Say(word)`, `sim.step` logs `Action::Say(word)` / `Event::Said`, and `Person` renders `word` outbound through `translate_out(translator, token)` (enforcing `D146`'s fail-closed `CLOSED_CLASS` no-added-content guard) into display-only `TranscriptRecord::Said { step, word: word.0, rendered }`.
- `replay_session` consumes `Prompt` (and other outside inputs), ignores display-only `Said`, invokes **zero `Translator`**, and reconstructs `Action::Say(word)` and all mind/world bits `f64::to_bits`-identically (`Q90`).

## Draft `D103` 200-seed marks (`D212` — draft now; pinned in `#1737`'s build PR before any run, `D13`)

Two-world bush life (`first = 3_000` on `seed`, `new = 1_000` on `seed + 10_000`, `GroundedSettings::PINNED` + `Table::speaking()`), `ScriptedPerson` (`Target::Gaze`, 4-word `Word(u8)` vocab + 1 unspoken `Word`, no LLM in judged loop) paired per seed against `RandomPerson` (`D147`), probed on cloned World 2 snapshots macro-averaged over `{Food, Wall, Hazard, Empty}` present in World 2 (`Food` and `Wall` reported separately):

1. **`M1` (`worst(M1a, M1b)`) — Behavioural E2 `Action::Say(Word)` production (`D145`)**:
   - `M1a`: honest macro accuracy `Interval::mean(&acc_honest).at_least(0.70)` (`>= 0.70` vs `0.25` 4-word chance).
   - `M1b`: paired lift `acc_honest - acc_random` `Interval::mean(&lift_random).at_least(0.20)`.
2. **`M2` (`worst(M2a, M2b)`) — `D239` outbound stateless frozen-LLM swap & zeroed-link leak**:
   - `M2a`: teach with `Translator A`, swap to stateless `Translator B`, phrase every emitted `Action::Say(w)` via `translate_out(&B, tok)` and re-parse via `translate_in(&B, &phrased)` -> round-trip accuracy `Interval::mean(&acc_swapped).at_least(0.70)`.
   - `M2b`: deterministic `200/200` `Words::zero_all()` with `Translator B` live in the outbound loop -> accuracy falls to chance (`<= 0.45` around `0.25`).
3. **`M3` — World 1 -> World 2 frozen-link speech transfer (`D151`)**:
   - Freeze `(Concepts, Words)` at `step = 3,000`; World 2 behavioural `Action::Say(Word)` lift `frozen_honest - frozen_random` `Interval::mean(&frozen_lift).at_least(0.15)`.
4. **`M4` — Deterministic `200/200` `D147` behavioural grounding + `S_4` symmetry (`5/5`)**:
   - `M4.1` Birth `Word(u8)` relabel `f64::to_bits` accuracy identity + isomorphic `Action::Say(perm[w])` actions + identical upbringing `sleeps`/`meals`;
   - `M4.2` Single-word lesion (`zero_word(Food)` & `zero_word(Wall)`): direct `f64::to_bits` non-lesioned `w2c`/`c2w` weight sparing (`D273`), lesioned-category accuracy `<= 0.45` (`0` unforced positive scores), bit-identical `Action::Say(w*)` on probes where unlesioned `honest` chose `w* != lesioned` with non-degraded non-lesioned category accuracy, and identical upbringing `sleeps`/`meals`;
   - `M4.3` Unheard `Word` never spoken (`0` `Action::Say(unspoken)` emissions);
   - `M4.4` Scripted `Words::zero_all()` leak control (`<= 0.45`);
   - `M4.5` `24/24` `S_4` sensory-channel permutation invariance (`D7`, `D8`, `D18`).
5. **`M5` (`worst(M5a, M5b)`) — Non-language guard & `D30` default-off bit-identity**:
   - `M5a`: `sleeps_e2 - sleeps_default` `Interval::mean(&sleep_diffs).at_most(0.50)`.
   - `M5b`: deterministic `200/200` `D30` default-off bit-identity (`Setting::default().mind(seed)` and E2 behind `Table::today()` bit-identical to `main`, all 7 `tests/golden.rs` hashes unchanged).
