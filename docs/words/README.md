# Word layer: two-way `Word ↔ Concept` slow links (card #1191, D249)

Status: **v1 design (`D249`), docs only (`D212`).** No code built yet and no
fresh seeds allocated or spent (`D14`, `D189`). When built, the word layer stays
**off by default** (`D1`, `D30`) so every existing `Apprentice` life,
`tests/golden.rs`, and `tests/routing.rs` remain bit-for-bit identical. Per
`D212`, the draft `D103` marks below become formally pinned in `#1191`'s build
PR before any run (`D13`).

## Why

Rung 2 (grounded words, `M4`) and the thin companion slice (`MC`, `D238`–`D240`)
require words whose meaning lives in **learned two-way weights to concept units**
(`D147`, `docs/conversation/README.md` § What "grounded" means in code):

- Today's `Apprentice` (`src/apprentice.rs`) keeps `told: HashMap<Pos, Word>` and
  `lexicon: HashMap<Word, Belief>` keyed directly on the 4 built-in `Cell` kinds
  (`D8`), one-way (`Word -> Belief`), with no concept layer and no `Concept -> Word`
  production direction.
- A frozen LLM (`D129`, `#1735`) sits outside the learner as a stateless
  translator across a discrete `Word(u8)` boundary (no embeddings, no notes file,
  `D146`, `D239`). Inside the brain, `Word(u8)` nodes start blank and earn their
  comprehension (`Word -> Concept`) and production (`Concept -> Word`) meaning
  solely by co-occurring with `Concepts` (`#1187`, `D217`–`D220`, `D248`).

## Scope boundary across `MC` / `M4` (`D148`, `D238`–`D240`, `D249`)

| Card | Owns | Leaves untouched / defers |
|---|---|---|
| `#1187` (`src/concepts.rs`) | Online competitive prototypes `c_0..c_{K-1}` over `Net::hidden` (`Settings::PINNED = { recruit: 2.0, cap: 80 }`, `D248`) | Behaviour (`Apprentice` holds none) |
| **`#1191` (`src/words.rs`, `src/bin/words.rs`)** | Off-by-default two-way slow associative links `Word(u8) <-> Concept`, grounding/lesion hooks (`zero_word`, `zero_all`, `clear`), and watched two-world `(Net, Concepts, Words)` harness | `Apprentice`'s `told`/`lexicon`, `WorldModel::hear`, `Table::today()`, gaze (`#1193`), `Person`/LLM (`#1735`), planner action (`#1736`/`#1738`) |
| `#1193` | Shared-attention gaze selection (caregiver growing into teacher) | Frozen-LLM `bin talk` (`#1735`) |
| `#1735` | `Person` trait (live `bin talk` + scripted driver), stateless local frozen-LLM translator, transcript + bit-for-bit replay test | Learning rules |
| `#1736` | E1 behavioural naming & comprehension + `D147` grounding + `D239` LLM-swap test | E2 `Action::Say` (stays in `M6`, `D240`) |
| `#1738` | E3 food word out of view → goes to remembered food on map (`Q92`) | E4 tasks & M5 transfer (`M6`, `D240`) |

## Representation and strictly local learning rule (`D2`, `D33`, `D47`, `D147`)

### 1. Discrete inputs and dynamic capacity
- **Word side:** reuses `crate::body::Word(pub u8)` (`0..=255`, fixed ceiling of
  `WORDS = 256` per life, `D146`). No strings, token tables, LLM embeddings,
  `Cell` kinds, or world ids ever enter `Words` (`D16`, `D18`, `D129`, `D147`).
- **Concept side:** dynamic indices `0..n_concepts` (`n_concepts <= cap`, using
  `concepts::Settings::PINNED` `recruit = 2.0, cap = 80` without retuning
  `Concepts`). Whenever `n_concepts` grows, each `w2c[w]` row extends with `0.0`
  and `c2w` appends `[0.0; 256]` rows (same lazy growth shape as `Clones::add_view`).
- **Relabel-invariant vocabulary tracking:** `heard: [bool; 256]` plus
  `heard_order: Vec<Word>` recording distinct words in first-heard order. Every
  scan or tie-break over candidate words iterates `heard_order` rather than
  `0u8..=255`, making weights, argmaxes, and forced-choice tie-breaks bit-for-bit
  invariant under any birth permutation of `Word(u8)` ids (`D147` relabel check).

### 2. Concept activity and optional eligibility trace
- Default `decay = 0.0`: winner-take-all `a_c = 1.0` on `id = Concepts::win`,
  `0.0` on `c != id` (matching `Concepts`'s own WTA rule, `D217`).
- Optional `decay in (0.0, 1.0)` (for 1–k step offsets between percept and
  utterance in `#1193`/`#1735`, reusing `D47`'s local trace shape):
  `trace[c] *= decay`, `trace[id] = 1.0`, entries `< 0.05` zeroed, and
  `a_c = trace[c] / sum_k trace[k]`.

### 3. Pre-gated two-way slow delta updates (`Settings { rate, decay }`)
- **Silent step (`heard == None`):** only `trace` updates; **no weights move**.
  Spoken associations persist across silent wandering and across world changes
  instead of decaying toward background base rates.
- **Spoken step (`heard == Some(Word(w))`):**
  1. If `!heard[w]`, set `heard[w] = true` and push `Word(w)` to `heard_order`.
  2. **Comprehension (`Word -> Concept`, row `w` only):**
     ```text
     for c in 0..n_concepts:
         w2c[w][c] += rate * (a_c - w2c[w][c])
     ```
     Row `w` tracks an exponential moving distribution `P(concept c | word w)`
     (summing to `1.0` after the first hearing since `sum_c a_c == 1.0`; unheard
     words keep all-zero rows).
  3. **Production (`Concept -> Word`, pre-gated by `a_c`):**
     ```text
     for c in 0..n_concepts where a_c > 0.0:
         let eff = rate * a_c;
         for w' in 0..256:
             let target = if w' == w { 1.0 } else { 0.0 };
             c2w[c][w'] += eff * (target - c2w[c][w'])
     ```
     Row `c` tracks `P(word w' | concept c)`. Because the update is pre-gated by
     `a_c`, steps where `Wall` or `Empty` concepts win (`~90%` of random or
     foraging steps) never depress or overwrite `Food` concepts' `c2w` rows.

**Locality (`QA.md` § Learners):** every directional synapse `(w -> c)` or
`(c -> w')` reads only its own pre-synaptic activity (`1` for spoken `w`, `a_c`
for concept `c`), its own post-synaptic target (`a_c` or `1_{w' == w}`), and its
own weight. No error signal or backward message crosses layers or units (`D2`,
`D33`; `Q11` not triggered).

## Module interface and downstream seam (`src/words.rs`, `Q92`)

- In `src/concepts.rs`: add a pure read-only lookup
  `Concepts::nearest(&self, hidden: &[f64]) -> Option<usize>` returning the
  nearest existing centroid (no recruitment, no count or centroid mutation).
- In `src/words.rs`: keep `Words` decoupled from `Observation`, `Action`, `Pos`,
  and `Memory`:
  - `Words::step(&mut self, winner: usize, n_concepts: usize, heard: Option<Word>)`
  - `Words::comprehend(&self, word: Word) -> Option<&[f64]>` (`None` if `!heard(word)`)
  - `Words::match_concept(&self, word: Word, id: usize) -> f64` and
    `Words::match_activity(&self, word: Word, activity: &[f64]) -> f64`
  - `Words::word_scores(&self, activity: &[f64]) -> Vec<(Word, f64)>` (in `heard_order`)
  - `Words::produce(&self, activity: &[f64]) -> Option<Word>` (`argmax` over
    `heard_order` when max score `> 0.0`, else `None` — can emit only heard words,
    `D147`)
  - `Words::produce_forced(&self, activity: &[f64], rng: &mut Rng) -> Option<Word>`
    (breaks exact ties uniformly across `heard_order` max-scorers so `zero_all`
    hits exact `1 / heard_count` chance)
  - Grounding & transfer hooks: `zero_word(&mut self, word: Word)` (`D147`
    single-word lesion, sparing shared concepts and other words),
    `zero_all(&mut self)` (`D147` leak control), `clear(&mut self)` (`D115`
    future `W` wipe arm).

**Downstream seam (`#1193`, `#1736` E1, `#1738` E3 / `Q92`):**
- **Sight (`#1193`, `#1736` E1):** probe `Net::hidden` on the attended or
  candidate-step view + `Concepts::nearest` → `Words::match_concept(word, id)`.
- **Memory out of view (`#1738` E3, `Q92`):** with **no** built-in
  `Concept -> Cell` or `Word -> Cell` table (`D147`), the planner can score
  remembered map squares against `Words::comprehend(food_word)` either by
  **(a)** recording episodic winning concept-id tag(s) on visited/viewed map
  squares in `Memory` (`Q92` interim lead), or **(b)** probing
  `Net::hidden` + `Concepts::nearest` over remembered 3×3 map belief
  neighbourhoods (`physics::map_predicts` shape). `Words` supports both unchanged.

## Draft marks and judging plan (`D103`, `D212` — to be pinned in build PR)

Watched two-world life (`first = 3,000` on `seed`, `new = 1,000` on
`seed + 10,000`, `concepts::Settings::PINNED` `recruit = 2.0, cap = 80`), paired
per seed against a **random-speaker control** (same word frequencies emitted at
random on its own `seed ^ salt` `Rng` stream so `Sim` draws stay untouched, `D51`,
`D147`):

1. **M1 comprehension (`Word -> Concept`):** on held-out 2-choice probes (target
   view with named kind vs distractor view without it, scored via `Concepts::nearest`
   and `Words::match_concept`), honest accuracy clears its pinned bar (`90%` CI
   via `Interval::mean`, e.g. `>= 0.80` matching `D145` E1 against `0.50` chance)
   **and** paired `honest − random` clears `> 0`.
2. **M2 production (`Concept -> Word`):** on probes of each named category,
   `Words::produce` matches the speaker's `Word` above its pinned bar (e.g.
   `>= 0.70` matching `D145` E2) **and** paired `honest − random` clears `> 0`,
   reporting `Food` and `Wall` separately so majority `Wall` cannot mask `Food`.
3. **M3 World 1 → World 2 retention/transfer (`D151`):** evaluating links frozen
   at `step = 3,000` on World 2 (`3,000..4,000`) probes without re-teaching beats
   the random-speaker control (`90%` CI `> 0`), alongside continued-learning
   World 2 scores.
4. **M4 grounding invariants (`D147`, deterministic `n/n`):**
   - *Relabel:* permuting the speaker's `kind -> Word(u8)` map at birth produces
     bit-identical comprehension and production scores (`f64::to_bits`).
   - *Single-word lesion:* `zero_word(w_food)` drops `Food` comprehension (`<= 0.55`)
     and production (`0.0`) to chance/zero while non-lesioned words stay unchanged.
   - *Unheard word:* `Word(250)` never spoken returns `comprehend == None` and is
     never emitted by `produce`.
   - *Leak control:* `zero_all()` drops 2-choice comprehension to chance
     (`[0.45, 0.55]`) and `produce_forced` to `1 / heard_count` chance.
5. **M5 watched/off byte-identity (`D30`):** per seed, `Net::params()` and
   `Concepts::list()` match bit-for-bit (`f64::to_bits`) with and without `Words`
   attached, and `tests/golden.rs` is unchanged.

**Seeds (`D13`, `D14`, `D189`):** smoke on spent `101–102`; tune `Settings.rate`
(e.g. `{0.02, 0.05, 0.10}` at `decay = 0.0`) on spent `101–110` only (every row
disclosed, no verdict); `BLOCKS = &[]` and `.github/judge/{run,report}.sh` stay
parked fail-closed (`D243`) until Nano directly approves a fresh 200-seed block.
