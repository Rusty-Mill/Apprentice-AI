# Talk harness: `Person`, stateless local frozen-LLM verbal region, and replay (card #1735, D129, D146, D239, D240, D258, D259, D275)

**Status:** built **off by default** (`src/talk.rs`, `src/bin/talk.rs`,
`tests/talk_sandbox.rs`, `D258`, `D259`, and upgraded in `D275` so `TalkSession`
drives `e3::E3Mind` for live E1 sight comprehension and live E3 remembered-food map
navigation on `:here <text>` queries), authorized under `D240` (`[stated]`, lifting
`D4` narrowly for `#1735`, `#1736`, and `#1738`). **Default `Apprentice` untouched**
(`D1`, `D30`): `Apprentice`, `Setting::default().mind(seed)`, `src/caregiver.rs`
(`D44` needs-only caregiver), `src/mentor.rs`, `src/plug.rs` (`D56` foreign-agent
wire protocol), `Table::today()`, `tests/golden.rs`, and `tests/routing.rs` remain
completely untouched and byte-identical.

Spends **zero fresh judging seeds** (`D74`, `D148`): `#1735` / `D275` is harness and
integration verification only, gated on deterministic cross-OS mechanical and safety
tests (`T1`–`T6` in `src/talk.rs` and `tests/talk_sandbox.rs`).

## Why

Thin companion milestone `MC` (`D238`–`D240`) and rung-4 conversation (`docs/conversation/README.md`,
`D145`–`D148`) need one shared harness that lets either a **scripted driver** (in
judged runs, with **no LLM in the loop**, `D145`) or **Nano at a terminal** (`cargo
run --release --bin talk`) exchange words with the brain while keeping two hard
architectural invariants:

1. **Knowledge lives in the brain, never in the LLM (`D129`, `D146`, `D239`):**
   A frozen local LLM serves only as a **stateless verbal translator** across an
   opaque `Word(u8)` boundary — zero embeddings, zero conversation history, zero
   notes file, zero sight of the world, maps, or `Concepts`. Teaching something
   through frozen LLM A, swapping to frozen LLM B, and asking again must still
   retrieve the brain's learned links (`D239` swap test), and `Words::zero_all()`
   must drop answers to chance with the LLM still in place (`D147` leak control).
2. **Resume by bit-for-bit replay without re-running the LLM (`docs/conversation § Safety`, `D30`, `Q90`):**
   The apprentice writes nothing; the harness logs every authoritative outside
   input (`(voice, Word(u8), at)`, caregiver remedies, dial turns, world switches)
   to `DIR/transcript.jsonl` alongside display-only text and changed-only word-link
   deltas. Replaying that log on the same seed — with **no `Translator` attached** —
   must rebuild `Sim`, `Learner`, `Net`, `Concepts`, and `Words` bit for bit
   (`f64::to_bits`).

## Scope boundary across `MC` / `M4` / `M6` (`D148`, `D238`–`D240`, `D258`)

| Card | Owns | Leaves untouched / defers |
|---|---|---|
| `#1187` (`src/concepts.rs`) | Competitive prototypes over `Net::hidden` (`Settings::PINNED = { recruit: 2.0, cap: 80 }`, `D248`, `6501–6700` allocated `D251`) | Behaviour |
| `#1191` (`src/words.rs`) | Two-way slow links `Word(u8) <-> Concept` + dendritic `c2w` contrast (`Settings::PINNED = { rate: 0.05, decay: 0.0, contrast: 1.0 }`, `D253`, `6701–6900` allocated `D255`) | Gaze, `Person`/LLM, planner action |
| `#1193` (`src/gaze.rs`) | `S_4`-symmetric gaze pop-out, cortical-magnification `foveated_input`, caregiver `Voice(0)` naming (`Settings::PINNED = { uniform_rate: 0.25, focus: 3.0, surround: 0.0 }`, `D256`, `6901–7100` allocated `D257`) | `Person`/LLM, planner action |
| **`#1735` (`src/talk.rs`, `src/bin/talk.rs`)** | `Person` trait (`ScriptedPerson`, `RandomPerson`, `LivePerson`), `bin talk`, stateless local `Translator` (`LocalLlmTranslator` + `LexicalTranslator`), fail-closed content guards, harness `WordTable`, `transcript.jsonl` + changed-link delta log, bit-for-bit replay (`Q90`) | Learning rules (`D148` card 1), planner E1 step (`#1736`), planner E3 map step (`#1738`), `Action::Say` (`#1737`, stays in `M6`) |
| `#1736` | E1 behavioural directional comprehension & naming + `D147` grounding + `D239` LLM-swap mark | E2 `Action::Say` (`M6`, `D240`) |
| `#1738` | E3 food word out of view → goes to remembered food on map (`Q92`) | E4 tasks (`#1739`) & M5 transfer (`#1740`, both `M6`, `D240`) |

## Architecture (`D129`, `D146`, `D239`, `D258`)

### 1. `Person` trait and caregiver-voice inter-step harness (`D44`, `D51`, `D98`, `D128`, `D146`, `D244`)

The person is **the caregiver growing into the teacher** (`D146`), speaking in
`gaze::TEACHER_VOICE = Voice(0)` using existing `body::Word(pub u8)` and
`body::Said { voice: Voice(0), word }` (`src/body.rs`). The harness drives `Sim`,
`Learner` (built via `dials.setting(Setting::default()).mind(seed)` so `Hippo` and
per-life `Dream::seed` match `D98` and `D244`), and the attached `(Net, foveal
Concepts, Words)` stack (`PINNED` settings from `D248`, `D253`, `D256`) between
steps — never on `src/plug.rs`'s foreign-agent pipe (`D56`):

```rust
/// How an utterance picks the square passed to `Agent::hear(at, said)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    /// Shared attention: the apprentice's current pop-out gaze slot (`#1193`).
    Gaze,
    /// Explicit egocentric `(dx, dy)` offset relative to the agent's current square.
    Offset { dx: i32, dy: i32 },
    /// Body square `(0, 0)` (used for out-of-view E3 utterances with no in-view referent).
    Here,
}

/// One outside input from the person before or after a world step.
#[derive(Debug, Clone, PartialEq)]
pub enum PersonEvent {
    Utterance {
        target: Target,
        word: Word,
        /// Optional harness-only surface token & raw text for display logging.
        token: Option<String>,
        text: Option<String>,
    },
    Remedy(caregiver::Remedy),
    TurnDial(dials::Change),
}

pub trait Person {
    fn before_step(&mut self, step: u64, sim: &Sim, obs: &Observation) -> Result<Vec<PersonEvent>, TalkError>;
    fn after_step(&mut self, step: u64, sim: &Sim, outcome: &Outcome) -> Result<Vec<PersonEvent>, TalkError> {
        let _ = (step, sim, outcome);
        Ok(Vec::new())
    }
}
```

Per awake step `step`:
1. `Person::before_step` emits `0..k` `PersonEvent`s (`phase = "before"`):
   - `TurnDial` updates `Dials` via `Dials::turn` (`src/dials.rs`) and logs `Turned`.
   - `Utterance` resolves `Target` to world square `at`, computes wake-relative
     `rel = at.shift(-wake_origin.x, -wake_origin.y)` (`wake_origin` resets on
     `outcome.slept` and at new-world starts), delivers
     `learner.hear(rel, Said { voice: Voice(0), word })`, queues `word` for the
     foveal `Words::step`, and logs `heard`.
2. Visual perception runs `gaze::gaze_index(&obs.view)` →
   `gaze::foveated_input(&obs.view, g_delta, focus, surround)` → read-only
   `Net::hidden(&x_fov)` → `Concepts::win(&h_fov, step)` on **every** awake step
   (`D256`), then `Words::step(winner, n_concepts, heard_word)` (`None` on silent
   steps moves zero weights, `D249`), recording any changed `w2c`/`c2w` entries by
   `f64::to_bits`.
3. `Learner` acts (`learner.act(&obs)`), `sim.step(action)` advances, `Net` learns
   world physics on non-sleep steps, `learner.feel(&outcome)` runs, and
   `Person::after_step` handles post-step remedies/utterances (`phase = "after"`,
   supporting `Remedy::{Feed, Soothe}` in the schema from v1 per `docs/conversation
   § Safety` and `D128`).

Two `Person` implementations ship in `#1735`:
- **`ScriptedPerson` & `RandomPerson` (`D51`, `D145`, `D147`):** pure Rust on
  `Rng::new(seed ^ PERSON_SALT)` (`Sim` RNG untouched, no world id sent, `D16`),
  emitting `Word(u8)` directly with **no LLM in any judged loop**, paired with
  `RandomPerson` (same spoken steps and per-world word counts Fisher-Yates shuffled
  via `Rng::new(seed ^ RANDOM_PERSON_SALT)`).
- **`LivePerson` (`bin talk`):** reads line-oriented commands / free English text
  from stdin (or a scripted text reader in tests):
  - Blank line or `:step [N]` advances `1` (`N`) silent steps;
  - `:at DX DY <text>` speaks `<text>` about offset `(dx, dy)` (default plain
    `<text>` uses `Target::Gaze` shared attention; `:here <text>` uses
    `Target::Here` `(0, 0)`);
  - `:feed`, `:soothe`, `:dial <name> <val>`, `:world <seed>`, `:ask` (queries
    `Words::produce_concept(c_fov)` and renders through `Translator::render_word`
    for inspection without mutating weights), `:quit`.

### 2. Stateless local frozen-LLM verbal region (`Translator` + `WordTable`, `D30`, `D129`, `D146`, `D239`)

`Cargo.toml` stays at **zero new crate dependencies** (`libm`, `serde`,
`serde_json`, `D30`). The verbal boundary is a strictly stateless trait:

```rust
/// Stateless verbal translator across the discrete word boundary (`D129`, `D239`).
/// Implementations take `&self` and single utterances/tokens only: no history,
/// no notes file, no world/concept state, and no embeddings ever cross.
pub trait Translator {
    /// Extracts normalized lowercase content-word tokens from one utterance.
    fn extract_words(&self, text: &str) -> Result<Vec<String>, TranslateError>;
    /// Phrases one chosen content-word token using only `token` + closed-class function words.
    fn render_word(&self, token: &str) -> Result<String, TranslateError>;
}
```

Two offline, zero-network backends implement `Translator`:
1. **`LocalLlmTranslator` (real local frozen LLM over bounded JSONL subprocess pipe):**
   - Reuses `src/plug.rs`'s battle-tested sandbox pattern: spawns a local frozen-LLM
     command (`--llm-cmd "<runner> <readonly-weights>"`), clears the environment
     (`env_clear()` keeping only minimal runtime lookup paths plus
     `HF_HUB_OFFLINE=1`, `TRANSFORMERS_OFFLINE=1`, `LLAMA_OFFLINE=1`), enforces
     per-call `DEADLINE` and `MAX_LINE = 64 * 1024`, and kills/reaps on `Drop`.
   - Wire protocol (one independent stateless JSON line per call; runner holds
     **zero** conversation history or KV-cache carry across calls, temperature `0`):
     ```text
     -> {"extract": "Look at the food!"}
     <- {"words": ["food"]}

     -> {"render": "food"}
     <- {"text": "there is food"}
     ```
   - Swapping `--llm-cmd` from frozen model A to frozen model B replaces the LLM
     with zero change to the brain (`D239` swap test).
2. **`LexicalTranslator` (deterministic zero-weight in-process backend):**
   - Normalizes ASCII case/punctuation, strips a frozen closed-class English
     function-word & conversation-framing set `CLOSED_CLASS` (`"a"`, `"an"`, `"the"`,
     `"is"`, `"are"`, `"this"`, `"that"`, `"there"`, `"here"`, `"it"`, `"at"`, `"to"`,
     `"in"`, `"on"`, `"of"`, `"look"`, `"see"`, `"find"`, `"go"`, `"where"`, `"what"`,
     etc.), and renders `token` through a configurable function-word template (e.g.
     `"there is {token}"` vs `"it is {token}"`).
   - Runs deterministically in CI with no multi-GB weights download or GPU, and
     provides an immediate second `Translator` partner for `D239` swap testing.

**Hard harness content guards (`D146`, enforced outside `Translator` on every backend):**
- **Input guard:** normalizes surface words in `text` and verifies every token
  returned by `extract_words(text)` appears in `text`'s normalized word set (or deterministic
  regular singularization matching a word in `text`), rejecting/filtering any
  hallucinated content word not present in the person's utterance.
- **Output guard:** tokenizes `render_word(token)` and verifies every word belongs
  to `{token} ∪ CLOSED_CLASS` (with `token` appearing at least once), rejecting any
  rendered phrase that injects unrequested content words.

**Harness-only `WordTable` (`0..=255`, `D146`, `D147`, `D239`):**
- Maps distinct normalized content tokens first-come per life to opaque
  `Word(0)..=Word(255)` (with an optional bijective `[u8; 256]` birth permutation
  for `D147` relabel checks; returns `Err(TalkError::VocabularyFull)` past 256).
- Lives **strictly inside the harness** (logged in `transcript.jsonl` for display
  and cross-sitting `D239` LLM swaps; **never** passed into `Learner`, `Concepts`,
  or `Words`).

### 3. JSONL transcript, changed-link delta log, and bit-for-bit replay (`D30`, `D146`, `Q90`)

The apprentice writes nothing. The harness writes `DIR/transcript.jsonl` (one
self-tagged JSON object per line):

```json
{"kind":"header","version":1,"seed":101,"world_seed":101,"dials":{...},"concepts":{"recruit":2.0,"cap":80},"words":{"rate":0.05,"decay":0.0,"contrast":1.0},"gaze":{"uniform_rate":0.25,"focus":3.0,"surround":0.0}}
{"kind":"heard","step":0,"phase":"before","voice":0,"word":0,"at":{"x":0,"y":-1},"token":"food","text":"look, food"}
{"kind":"step","step":0,"action":"North","event":"Ate","energy":99,"slept":false,"gaze":1,"concept":0}
{"kind":"links","step":0,"w2c":[[0,0,0.05]],"c2w":[[0,0,0.05]]}
{"kind":"dial","step":10,"phase":"before","dial":"curiosity","value":0.5,"from":0.2,"to":0.5}
{"kind":"remedy","step":15,"phase":"after","remedy":"Soothe"}
{"kind":"world","step":3000,"world_seed":10101}
```

- **Authoritative replay inputs:** `header`, `heard` (`step`, `phase`, `voice`,
  `word`, `at` only — `token` and `text` are ignored!), `remedy`, `dial`, and
  `world`.
- **Display & study records (ignored by replay):** `step`, `links` (**changed
  `w2c`/`c2w` entries only** per step, compared by `f64::to_bits`, serialized with
  lossless round-trip floats), and `said` (reserved for M6 `#1737` `Action::Say`).
- **`replay_session(transcript_path)` (`Q90`):** runs with **no `Translator`
  parameter or process**, feeding the logged authoritative inputs on `header.seed`
  and asserting bit-for-bit identity (`f64::to_bits`) on `Net::params()`,
  `Concepts::list()`, `Words` (`w2c`/`c2w`), and `Learner`/`Sim` state (`pos`,
  `energy`, `place`, action stream).

## Run (`src/bin/talk.rs`)

```sh
cargo run --release --bin talk -- [--seed 101] [--steps 10000] [--llm-cmd "CMD..."] [--template "there is {word}"] [--dials FILE] [--out runs/talk]
cargo run --release --bin talk -- --replay runs/talk/transcript.jsonl
cargo run --release --bin talk -- --llm-cmd "target/release/talk --stub-llm"   # local JSONL pipe smoke
```

## Deterministic acceptance gates (`T1`–`T5`, zero fresh seeds, `D146`, `D148`, `D239`, `D258`, `Q90`)

1. **`T1` No-added-content (in & out):** unit tests verifying `extract_words` +
   input guard never emit a token absent from the person's text (including an
   adversarial hallucinating mock `Translator`), and `render_word` + output guard
   emit only the chosen word token plus `CLOSED_CLASS` function words.
2. **`T2` Statelessness & `D239` two-translator swap:** teach category words on a
   watched life through Translator A (phrasing set A), swap to a fresh stateless
   Translator B (different phrasing/template, zero shared state with A), query the
   same English content words, verify bit-identical `Word(u8)` concept retrieval
   above random control, and verify `Words::zero_all()` drops retrieval to chance
   with Translator B still in place.
3. **`T3` Scripted-vs-translator parity (`docs/conversation § Marks`):** running
   canonical scripted naming sentences through `Translator + WordTable` produces a
   `Word(u8)` stream bijectively equivalent — and `f64::to_bits`-identical on all
   comprehension/production scores under `D147` birth relabeling — to
   `ScriptedPerson`.
4. **`T4` Live-session bit-for-bit replay (`Q90`):** a multi-turn `LivePerson`
   session on spent seed `101` exercising speech, silent steps, `:dial`, `:feed`/
   `:soothe`, sleep, and `:world` writes `transcript.jsonl` (verifying `links` logs
   changed entries only) and `replay_session` (with **no `Translator`**) rebuilds
   `Sim`, `Learner`, `Net::params()`, `Concepts::list()`, and `Words` bit-for-bit
   (`f64::to_bits`).
5. **`T5` Subprocess sandboxing & default-off bit-identity (`D1`, `D30`):**
   `LocalLlmTranslator` enforces `DEADLINE`, `MAX_LINE`, closed-pipe failure, and
   cleared/offline env (as `src/plug.rs` tests do), and `tests/golden.rs` and
   `tests/routing.rs` remain byte-identical.
6. **`T6` Live `E3Mind` E1 + E3 companion execution & replay (`D275`):**
   `TalkSession` drives `e3::E3Mind` (`e1::companion_table()`, `orient_gain = 1.0`,
   `map_gain = 2.0, word_decay = 0.90`): pointed utterances teach `Words`, unpointed
   `:here <text>` queries (including after swapping `Translator A -> Translator B`)
   steer E1 directional choice and E3 remembered-map navigation with zero `Words`
   link self-teaching, backwards-compatible `#[serde(default)]` `e1`/`e3` header
   configs and optional `target` on `heard` records deserialize v1 transcripts, and
   `replay_session` rebuilds `E3Mind` (including `active_goal` trace bits) bit-for-bit
   with no `Translator`.
