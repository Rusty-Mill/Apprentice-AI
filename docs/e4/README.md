# E4 grounded tasks & caregiver-reward compliance (card #1739, D128, D129, D145–D148, D239, D278, D279, D287, D289)

Status: **`D4` lifted for `#1737` and `#1739` (`D279` `[stated]`); `Q28` settled `(a)` (`D128` `[stated]`: `Feed` or `Soothe` caregiver remedies after task completion); docs-first v1 design approved (`D289` `[default]`), off by default, zero fresh seeds allocated or spent, draft `D103` + `D239` marks below to be frozen with the `101–110` tuning grid before any run in `#1739`'s build PR (`D13`, `D212`)**. Builds directly on Milestone `MC`'s grounded defaults (`D278`: `GroundedSettings::PINNED` and routes `25..=29` on by default in `Apprentice`, `life::Setting::default()`, and `Table::today()`) and `#1737` (`D287`, `Action::Say(Word)` + `Route::ConceptToSpeech` #30). Card `#1740` (rung-4 never-seen-world transfer) remains gated behind Milestone `M5` (`#1139`, `D150`, `D238`), and `src/caregiver.rs` remains strictly needs-only (`D44`).

## Why

Exchange E4 of [docs/conversation/README.md](../conversation/README.md) (`D145`, `D147`, `D148` card 5):
- **Exchange**: *"The person says a word for a target kind (`Food`, `Wall`, `Empty`); the apprentice goes there. `Hazard` is never a target. A wall counts as reached when adjacent, not bumped. → acting on a word when the word, not a need, picks the goal."*
- **Why E1 (`#1736`) + E3 (`#1738`) alone are not enough**:
  1. **Learning *why* to take a non-food task (`D128`, `Q28 -> (a)`)**: E1 and E3 use fixed comprehension gains (`orient_gain = 1.0`, `map_gain = 2.0`) and only tested `Food` navigation (`E3`) or 1-step sight probes (`E1`). Walking up to `20` steps to a `Wall` or `Empty` square pays basal energy without intrinsic food value. Under `D128`, when the apprentice completes a task the person asked, the person delivers `caregiver::Remedy::Feed` or `caregiver::Remedy::Soothe` (`D51`), so the apprentice must locally learn from felt need relief (`D46`) whether obeying a speaker's task words pays — without turning `Signals.bonding` into a reward (`D76`) and without any built-in approval word (`D18`).
  2. **Standing adjacent to impassable `Wall` targets without bumping (`D8`, `D147`)**: `Apprentice::plan` never steps onto squares its own passability check treats as impassable (`obs.toward(dir) == Cell::Wall` in sight or `forecast[kind(Cell::Wall)] > 0.5` out of sight). Placing `map_bonus` directly on a believed `Wall` square is therefore invisible to `plan`, while E1's 1-step `orient` skips `Cell::Wall` neighbors. E4 needs an `S_4`-clean, table-free goal projection so impassable target squares attract the apprentice to **walkable cardinal neighbor squares (Manhattan distance `1`)** without ever bumping the wall.

## Routing seam & default isolation (`D1`, `D30`, `D44`, `D56`, `D74`–`D76`, `D289`)

| # | Route | From | To | What | Not carried |
|---:|---|---|---|---|---|
| 31 | `Route::RewardToLanguage` | `Prefrontal` | `Language` | signed `D46` reward + `D76` neuromod gain crediting per-`Voice` task compliance & activating E4 task-goal projection | zero compliance updates; E1/E3 path unchanged; zero extra `Apprentice.rng` draws |

- `Route::ALL` becomes `[Route; 31]` (bit 30 inside `Table.routes: u32`, leaving bit 31 spare).
- **`Route::TODAY` (`[Route; 25]`), `Table::today()`, `Table::grounded()`, `Table::speaking()`, and `Table::legacy_mentor()` remain 100% unchanged** until `#1739`'s own later standalone `D1` default-flip PR (`D1`, `D15`, `D151`).
- Explicit opt-in tables:
  - `pub const fn Table::tasks() -> Self` (`Table::today().with(Route::RewardToLanguage)`);
  - `pub const fn Table::conversing() -> Self` (`Table::today().with(Route::ConceptToSpeech).with(Route::RewardToLanguage)`).
- When `Route::RewardToLanguage` does not carry (or `Region::Prefrontal` or `Region::Language` is asleep), E4 task-compliance state and halo goal projection do nothing, consuming zero extra RNG draws and leaving `Setting::default().mind(seed)`, `src/caregiver.rs` (`D44`), `src/plug.rs` (`D56`), Routing Mark 3, and **all 7 golden hashes in `tests/golden.rs`** 100% byte-identical.

## Strictly local `D128` caregiver-reward compliance rule (`D2`, `D16`, `D18`, `D33`, `D46`, `D47`, `D51`, `D52`, `D76`, `D128`, `D289`)

1. **Per-speaker state (`Voice(u8)`)**:
   - Mirroring `Crier` (`D52`, `src/apprentice.rs`), `Grounded` carries the speaker's `Voice` on queued speech and `active_goal: Option<(Voice, Word, f64)>`, and maintains deterministic per-`Voice(u8)` arrays/maps:
     - `task_worth[voice]: f64` — learned energy-equivalent worth of following `voice`'s task words, **`0.0` at birth** (wiped in `forget_grounded` and `forget_own_values`, `D245`);
     - `task_trace[voice]: f64` — local eligibility trace decaying `*= trace_keep` each waking step (e.g. `trace_keep = 0.90` across E4's `20`-step task horizon).
2. **Exploratory bootstrap & local action-following trace**:
   - Just as `CryDrive.urge` (`D52`) gives a newborn enough pull to try crying and discover whether anyone answers, E4 provides a modest innate exploratory pull `base_gain` (tuned on spent `101–110`) on unpointed `Target::Here` speech (`Said { voice, word }`).
   - Effective goal gain for `voice` is:
     `effective_gain = (base_gain + worth_gain * task_worth[voice]).max(0.0)`.
   - In `choose`, when `active_goal` contributes a word-goal bonus `b_chosen` on the selected action exceeding the mean word-goal bonus `b_mean` across available actions, `task_trace[voice]` rises locally (`task_trace[voice] = (task_trace[voice] * trace_keep + credit).min(1.0)`).
3. **Felt relief from `Remedy::Feed` and `Remedy::Soothe` without `Action::Cry` RNG perturbation**:
   - `Remedy::Feed` (`sim.feed(caregiver::FEED)`) raises `outcome.energy` by `+30`, directly lifting `felt = f64::from(outcome.energy) - before`.
   - `Remedy::Soothe` (`discomfort -> 0.0`) relieves bodily discomfort (`Needs.discomfort`). To register felt discomfort relief in silent E4 lives **without** turning `.crying(...)` on (which would push `Action::Cry` options onto `choose` and shift `Apprentice.rng` tie-breaks, breaking `D30`), `Apprentice` tracks `(needs_before, needs_now)` via `Agent::sense(needs)` when `carries(Route::Needs)`, adding `comfort * (needs_before.discomfort - needs_now.discomfort)` (`comfort = CryDrive::default().comfort = 10.0`) to `felt` once in `feel` (unified with `Crier::relief()` so `0.0` when `sense` is unused and existing `caregiver` runs remain bit-for-bit identical).
4. **Three-factor local update & `D76` bonding-as-gain-only**:
   - On `feel(&outcome)` — after `Sim::step` and any `Person`-delivered `Remedy::{Feed, Soothe}` + `sense(needs)` — the existing signed forecast error `reward = felt - expected_valence` (`D46`, `Route::Felt` + `Route::Reward`) updates `task_worth[voice]` locally along `task_trace[voice]` when `carries(Route::RewardToLanguage)`:
     `neuromod::learn(&mut task_worth[voice], task_rate, gain, -reward, task_trace[voice])`.
   - `Signals.bonding` (raised by `Agent::tended()` on `Route::Tended` #19 and read through `Route::Gain` #20) acts **strictly as a neuromodulatory learning-rate multiplier** (`1.0 + bonding_gain * signals.bonding`, `D76`), **never** as a reward or utility term (`D128`), and no built-in approval word exists (`D18`).
   - When `Agent::tended()` fires while `Route::Tended` and `Route::RewardToLanguage` carry and `Region::Language` is awake (or on `Event::Ate`, `outcome.slept`, or `new_world()`), `active_goal` clears cleanly without passing any target kind, label, or coordinate into the brain (`D16`).
   - Under a **rewarding `Person`** (`D128`), post-completion `Feed`/`Soothe` remedies produce positive `reward`, driving `task_worth[voice] > 0` and strengthening compliance across `{Food, Wall, Empty}`. Under an **unrewarded (`Ignoring`) `Person`**, non-food `{Wall, Empty}` detours pay basal step costs (`reward <= 0`), leaving `task_worth[voice] <= 0` so non-food task compliance is not reinforced.

## `S_4`-symmetric `3×3` sight + map + impassable-neighbor halo projection (`D7`, `D8`, `D18`, `D147`, `D256`, `D262`, `D289`)

- **Allowed targets (`D145`, `D147`)**: `Person` issues tasks only for `{Food, Wall, Empty}`. `Hazard` is **never** requested by `Person`, and inside the brain there is zero `Word -> Cell` or `Concept -> Cell` lookup table.
- **Unified visible + remembered spatial resonance**:
  - Combine the current `3×3` `obs.view` (`body::VIEW = 3`, `9` squares scored via `foveated_input` at `focus = 3.0, surround = 0.0`) with out-of-view `model.known_beliefs()` (scored via `foveated_belief_input`, sorted deterministically by `(p.y, p.x)` with visible squares taking precedence when `Route::ViewToConcepts` carries and out-of-view squares gated by `Route::MapToConcepts`).
  - Each square `p` gets `r(w, p) = concepts.nearest(&net.hidden(&x_p)).map_or(0.0, |c| words.match_concept(w, c))`, which is `24/24` `S_4` sensory-channel permutation invariant (`D7`, `D8`, `D18`).
  - Mean-center across evaluated squares: `u(p) = effective_gain * trace * (r(w, p) - mean_r).max(0.0)`.
- **Impassable-neighbor cardinal halo (no `Cell::Wall` word special case)**:
  - Check whether square `p` is passable to `Apprentice::plan`'s own `D8` passability gate (`in_view_cell != Cell::Wall` when currently in `obs.view`, else `forecast(Route::ForecastToPlan, p)[kind(Cell::Wall)] <= 0.5`).
  - If `p` is **passable** (`Food`, `Empty`), project directly: `bonuses[p] = bonuses[p].max(u(p))`.
  - If `p` is **planner-impassable** (such as a `Wall`), `plan` will never step onto `p`; project `u(p)` onto every **passable cardinal neighbor `q` (`|p.x - q.x| + |p.y - q.y| == 1`)** via `bonuses[q] = bonuses[q].max(u(p))` (using `.max` rather than `+` so multi-wall corners do not outweigh straight walls), while keeping `obs.toward(dir) == Cell::Wall` blocked in `plan` and `orient`.
  - Result: on `Food` and `Empty` tasks `plan` walks **onto** the target square; on `Wall` tasks `plan` walks **cardinally adjacent (`|pos - wall|_1 == 1`)** and stops without `Event::Bumped` (`D147`).

## `TalkSession` (`bin talk`) remedy & `Q90` replay compatibility (`D146`, `D258`, `D259`, `D275`, `D287`, `D289`, `Q90`)

- Preserve `LivePerson`'s existing `:feed` and `:soothe` commands (`PersonEvent::Remedy(Remedy::{Feed, Soothe})`) and `TranscriptRecord::Remedy { step, phase, remedy }` JSONL schema (`docs/conversation/README.md § Safety`, keeping `T1`–`T7` backwards-compatible).
- Add `#[serde(default)] e4: E4Config` to `TranscriptRecord::Header`, run `TalkSession` behind `Table::conversing()`, compare `task_worth` / `task_trace` `f64::to_bits` in `matches_mind_bits`, and add `T8` proving that replaying a logged live session with E4 tasks + `:feed` / `:soothe` remedies via `replay_session` reconstructs the mind and world bit-for-bit with **zero `Translator` calls** (`Q90`).

## Draft `D103` + `D239` 200-seed judging marks (`D212` -> frozen before any run in `#1739` build PR, `D13`, `D289`)

Two-world bush life (`life::bushes()`, `first = 3_000` on `seed`, `new = 1_000` on `seed + 10_000`, `Apprentice` behind `Table::tasks()`), `ScriptedPerson` (`Target::Gaze` 4-word shared-attention naming + periodic rewarded E4 tasks across `{Food, Wall, Empty}` delivering `Remedy::Feed` when hungry or `Remedy::Soothe` when uncomfortable upon reaching the requested kind within `20` steps; `Hazard` never requested; `Wall` counted reached only when cardinally adjacent `|pos - wall|_1 == 1` with `0` wall bumps on the arrival step), evaluated on World 2 task probes (issued only when the apprentice is not already at the target kind and `>= 1` instance is in `3×3` view or on its map, macro-averaged across `{Food, Wall, Empty}` with per-kind completion rates and steps reported):

1. **`M1` (`worst(M1a, M1b, M1c)`) — Behavioural E4 task completion & `D128` caregiver-reward lift (`D128`, `D145`)**:
   - `M1a`: honest rewarded macro task completion within `20` steps, `90%` CI bottom `>= 0.70` (`D145`).
   - `M1b`: paired completion lift `honest_rewarded - random_person` (same remedies & word frequencies, shuffled words), `90%` CI bottom `>= +0.20`.
   - `M1c`: paired non-food (`{Wall, Empty}`) completion lift `honest_rewarded - honest_unrewarded` (`Ignoring` person: same honest word teaching, zero `Feed`/`Soothe` task remedies), `90%` CI bottom `> 0.0` (directly testing `D128` that need-meeting caregiver remedies make non-food tasks worth taking).
2. **`M2` (`worst(M2a, M2b)`) — `D239` stateless frozen-LLM swap & zeroed-link leak**:
   - `M2a`: teach & train tasks via `LivePerson` + `Translator A`, issue World 2 tasks via swapped stateless `Translator B` -> macro completion within `20` steps `90%` CI bottom `>= 0.70`.
   - `M2b`: deterministic `200/200` `Words::zero_all()` with `Translator B` live -> swapped completion lift over `RandomPerson` `<= +0.10` (no `Translator B` knowledge leak).
3. **`M3` — World 1 -> World 2 frozen-link task transfer (`D151`)**:
   - Freeze `(Net, Concepts, Words)` at `step = 3,000`; World 2 macro task completion lift over `RandomPerson` `90%` CI bottom `>= +0.15`.
4. **`M4` — Deterministic `200/200` `D147` grounding + `S_4` + task safety invariants (`6/6`)**:
   - `M4.1` Birth `Word(u8)` relabel `f64::to_bits` completion identity;
   - `M4.2` Single-word lesion (`zero_word(Food)` & `zero_word(Wall)`): direct `f64::to_bits` non-lesioned weight sparing (`D273`), lesioned-kind task lift drops to ungrounded control while non-lesioned task kinds remain non-degraded;
   - `M4.3` Unheard `Word` task produces `0.0` `active_goal` bonus / identical action to silent step;
   - `M4.4` Scripted `Words::zero_all()` leak control;
   - `M4.5` `24/24` `S_4` sensory-channel permutation invariance of spatial resonance `r(w, p)`;
   - `M4.6` Task safety: `0` `Hazard` tasks ever issued by `Person`, and `100%` of counted `Wall` task completions end cardinally adjacent (`|pos - wall|_1 == 1`) without `Event::Bumped` on arrival (`D147`).
5. **`M5` (`worst(M5a, M5b)`) — Non-language guard & `D30` default-off bit-identity**:
   - `M5a`: paired sleep guard `sleeps_e4 - sleeps_default` upper `90%` CI `<= +0.50` (and silent unrewarded `Table::tasks()` life verified at `0` extra sleeps so feeding cannot mask a sleep regression).
   - `M5b`: deterministic `200/200` `D30` default-off bit-identity (`Apprentice` behind `Table::today()` matches `Setting::default().mind(seed)` bit-for-bit; all 7 `tests/golden.rs` hashes unchanged).

**Strict `(a)->(d)` `D103` reading precedence** (printed only on an active allocated 200-seed judging block; `BLOCKS = &[]` in `#1739`'s build PR until Nano allocates a fresh `8301+` block after `101–110` tuning is disclosed, `D14`, `D288`): `(a)` `M4` or `M5b` `Missed` -> `Missed` (stop); `(b)` any of `M1, M2, M3, M5a` `Missed` -> `Missed` (fix forward, `D151`, stays off); `(c)` none `Missed` and any `Unclear` -> `Unclear` (stays off); `(d)` all `Met` -> `Met` (stays off until its own `D1` flip PR with Nano's OK).
