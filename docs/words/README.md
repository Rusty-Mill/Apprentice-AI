# Word layer: two-way `Word ↔ Concept` slow links (card #1191, D249, D252)

Two-way slow associative links between discrete `Word(u8)` nodes and `Concepts`
units (`#1187`, `D217`–`D220`, `D248`). **Read-only and off by default** (`D1`,
`D30`): `Apprentice`'s existing kind-keyed `told`/`lexicon`, `WorldModel::hear`,
`Table::today()`, `tests/golden.rs`, and `tests/routing.rs` remain completely
untouched and byte-identical. No fresh seeds spent; tuned and previewed on spent
`101–110` only (`D14`).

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
  solely by co-occurring with `Concepts` (`#1187`, `Settings::PINNED = { recruit:
  2.0, cap: 80 }`, `D248`).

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

1. **Discrete inputs and dynamic capacity:**
   - **Word side:** reuses `crate::body::Word(pub u8)` (`0..=255`, `WORDS = 256`).
     No strings, token tables, LLM embeddings, `Cell` kinds, or world ids ever
     enter `Words` (`D16`, `D18`, `D129`, `D147`).
   - **Concept side:** dynamic indices `0..n_concepts` (`<= cap = 80`), lazily
     growing `w2c[w]` columns and `c2w` rows with `0.0` as `Concepts` recruits.
   - **Relabel-invariant vocabulary tracking:** `heard: [bool; 256]` plus
     `heard_order: Vec<Word>` recording distinct words in first-heard order. Every
     scan or tie-break over candidate words iterates `heard_order` rather than
     `0u8..=255`, making weights, argmaxes, and forced-choice tie-breaks bit-for-bit
     invariant under any birth permutation of `Word(u8)` ids (`D147` relabel check).
2. **Concept activity and optional eligibility trace:**
   - Default `decay = 0.0`: winner-take-all `a_c = 1.0` on `id = Concepts::win`,
     `0.0` on `c != id` (`D217`).
   - Optional `decay in (0.0, 1.0)` (`D47` local trace shape for 1–k step offsets
     in `#1193`/`#1735`): `trace[c] *= decay`, `trace[id] = 1.0`, entries `< 0.05`
     zeroed, `a_c = trace[c] / sum_k trace[k]`.
3. **Pre-gated two-way slow delta updates (`Settings { rate, decay }`):**
   - **Silent step (`heard == None`):** only `trace` updates; **no weights move**.
   - **Spoken step (`heard == Some(Word(w))`):**
     - Comprehension (`Word -> Concept`, row `w` only):
       `w2c[w][c] += rate * (a_c − w2c[w][c])` for `c in 0..n_concepts`.
     - Production (`Concept -> Word`, pre-gated by `a_c`):
       `c2w[c][w'] += (rate * a_c) * (1_{w' == w} − c2w[c][w'])` for `c` with
       `a_c > 0.0` and `w' in 0..256` (pre-gating by `a_c` stops high-base-rate
       `Wall`/`Empty` steps from erasing `Food` concepts' `c2w` rows).

## Run

Single-seed export:
```sh
cargo run --release --bin words -- --seed 101 [--rate R] [--decay D] [--out DIR]
```
writes `runs/words/words.json` (per-word learned concept links and World 2 probe
scores) and prints a summary table.

Multi-seed evaluation and shard aggregation (`D252`):
```sh
cargo run --release --bin words -- --from 101 --seeds 2               # smoke
cargo run --release --bin words -- --from 101 --seeds 10 --out DIR    # tuning preview + CSV
cargo run --release --bin words -- --merge DIR --from F --seeds 200   # fail-closed shard merge
```

## Marks (pinned before any run, D13, D103, D212, D249, D252)

Watched two-world life matching `#1187` (`first = 3,000` in World 1 on `seed`,
`new = 1,000` in World 2 on `seed + 10,000`, `RandomAgent`, physics net,
`concepts::Settings::PINNED` `recruit = 2.0, cap = 80`). Four offline view
categories (`Food`, `Wall`, `Hazard`, `Empty`/all-empty; `Words` never sees cells
or categories, `D16`) mapped per seed via `Rng::new(seed ^ VOCAB_SALT)` to 4
distinct `Word(u8)` symbols (reserving an unspoken `Word` outside the 4). Paired
per seed against a **random-speaker control** whose World 1 and World 2 utterance
streams are Fisher-Yates shuffled within each world (`Rng::new(seed ^
RANDOM_SPEAKER_SALT)` — exact same words and per-world word counts at random,
`D147`).

Settled World 2 (`steps 3,000..4,000`) probes map each World 2 step's `hidden_t`
via read-only `Concepts::nearest`, macro-averaged equally across present categories
so majority `Wall` (`~64%`) cannot mask `Food` (`~2–3%`) (`Food`, `Wall`, and
prequential World 2 scores reported alongside). Every mark maps to a mutually
exclusive, exhaustive `Met` / `Unclear` / `Missed` verdict (`90%` intervals, `D12`,
`D103`):

1. **M1 comprehension (`M1 = worst(M1a, M1b)`):** per present category `k` with
   `>= 1` non-`k` World 2 distractor, each target step is paired deterministically
   (`Rng::new(seed ^ PROBE_SALT)`) with a distractor step (`1.0` if
   `match_concept(vocab[k], c_target) > match_concept(vocab[k], c_distract)`, `0.0`
   if `<`, `0.5` if `|diff| <= 1e-12`; chance `0.50`):
   - **M1a honest accuracy (`>= 0.75`):** `Interval::mean(&comp_honest).at_least(0.75)`.
   - **M1b lift over random speaker (`>= +0.15`):** paired `comp_honest − comp_random`,
     `Interval::mean(&comp_lift).at_least(0.15)`.
2. **M2 production (`M2 = worst(M2a, M2b)`):** per World 2 step of category `k`,
   `1.0` if `produce_concept(c_t) == Some(vocab[k])` else `0.0` (4-word chance `0.25`):
   - **M2a honest accuracy (`>= 0.55`):** `Interval::mean(&prod_honest).at_least(0.55)`.
   - **M2b lift over random speaker (`>= +0.20`):** paired `prod_honest − prod_random`,
     `Interval::mean(&prod_lift).at_least(0.20)`.
3. **M3 World 1 → World 2 frozen transfer (`>= +0.10`, `D151`):** snapshotting
   `(concepts_w1, frozen_w1)` at `step = 3,000` (zero World 2 concept or word
   updates), paired comprehension lift `frozen_honest − frozen_random` across
   World 2 clears `Interval::mean(&frozen_lift).at_least(0.10)`.
4. **M4 grounding invariants (`D147`, deterministic `n/n` → `Met`, `< n` → `Missed`):**
   per seed, all four hold simultaneously:
   - *Relabel:* bijective birth permutation of `Word(u8)` yields bit-identical
     (`f64::to_bits`) honest comprehension and production scores.
   - *Single-word lesion:* `zero_word(vocab[Food])` zeroes `vocab[Food]` links
     (`match_concept == 0.0` and `0` `vocab[Food]` emissions across all concepts;
     World 2 `Food` comprehension `0.50` within `1e-12` and production `0.0` when
     present) while leaving all non-lesioned weights and `Wall`/`Hazard`/`Empty`
     comprehension bit-identical (`f64::to_bits`) and non-lesioned production
     non-degraded (`prod_after + 1e-12 >= prod_before`).
   - *Unheard word:* an unspoken `Word` returns `!heard`, `comprehend == None`, and
     `0` emissions across all concepts.
   - *Leak control:* `zero_all()` drops macro comprehension to `0.50` (`±1e-12`),
     `produce` to `None` (`0.0`), and 400 balanced `produce_forced` draws
     (`Rng::new(seed ^ LEAK_SALT)`) to within `±0.10` of `1 / heard_count`.
5. **M5 watched/off bit-identity (`D30`, deterministic `n/n` → `Met`, `< n` → `Missed`):**
   per seed, watched `(Net, Concepts, Words)` matches unwatched `concepts::life`
   bit-for-bit (`f64::to_bits`) on `Net::params()` and `Concepts::list()`, and
   `tests/golden.rs` and `tests/routing.rs` are unchanged.

**Overall reading (`D103` strict precedence, printed only on an allocated 200-seed
judging block):**
1. `M5 == Missed` or `M4 == Missed` → **Missed** (`regression or grounding bug, stop`).
2. `M4 == Met` and `M5 == Met`, and any of `M1`, `M2`, `M3` `== Missed` → **Missed**
   (`fix the piece, D151; stays off by default`).
3. `M4 == Met` and `M5 == Met`, none `Missed`, and any of `M1`, `M2`, `M3`
   `== Unclear` → **Unclear**.
4. `M1`–`M5` all `Met` → **Met** (`passes comprehension, production, transfer,
   grounding and bit-identity; stays off by default, D1`).

## Tuning on spent seeds 101–110 (disclosed; no verdict)

Pre-registered `rate × decay` grid on spent seeds `101–110` (`first = 3,000`,
`new = 1,000`, `concepts::Settings::PINNED` `recruit = 2.0, cap = 80`; pick rule:
require `M4` and `M5` `10/10`, then maximize `min(mean(comp_lift), mean(prod_lift),
mean(frozen_lift))`, ties broken toward slower `rate` and `decay = 0.0`, `D252`):

| `rate` | `decay` | `M1a` comp `[90%]` | `M1b` comp lift `[90%]` | `M2a` prod `[90%]` | `M2b` prod lift `[90%]` | `M3` W1→W2 frozen lift `[90%]` | `min` lift | `M4` / `M5` |
|--:|--:|---|---|---|---|---|--:|---|
| **`0.02`** | **`0.0`** | +0.785 [+0.726, +0.845] -> unclear | +0.263 [+0.192, +0.334] -> met | +0.464 [+0.433, +0.494] -> missed | +0.191 [+0.143, +0.240] -> unclear | +0.095 [+0.041, +0.149] -> unclear | **`+0.095`** | `10/10` / `10/10` |
| `0.05` | `0.0` | +0.782 [+0.723, +0.841] -> unclear | +0.269 [+0.198, +0.340] -> met | +0.490 [+0.446, +0.533] -> missed | +0.212 [+0.168, +0.256] -> unclear | +0.094 [+0.039, +0.150] -> unclear | `+0.094` | `10/10` / `10/10` |
| `0.1` | `0.0` | +0.786 [+0.734, +0.837] -> unclear | +0.275 [+0.211, +0.339] -> met | +0.485 [+0.445, +0.525] -> missed | +0.199 [+0.164, +0.235] -> unclear | +0.089 [+0.038, +0.140] -> unclear | `+0.089` | `10/10` / `10/10` |
| `0.2` | `0.0` | +0.777 [+0.726, +0.829] -> unclear | +0.266 [+0.201, +0.331] -> met | +0.494 [+0.444, +0.544] -> missed | +0.202 [+0.166, +0.237] -> unclear | +0.088 [+0.032, +0.143] -> unclear | `+0.088` | `10/10` / `10/10` |
| `0.02` | `0.5` | +0.766 [+0.718, +0.814] -> unclear | +0.241 [+0.186, +0.295] -> met | +0.464 [+0.433, +0.494] -> missed | +0.184 [+0.138, +0.231] -> unclear | +0.077 [+0.019, +0.135] -> unclear | `+0.077` | `10/10` / `10/10` |

Chosen (`D252`): **`Settings::PINNED = Settings { rate: 0.02, decay: 0.0 }`**
(`min` lift `+0.095`, `M4` grounding `10/10`, `M5` bit-identity `10/10`).

10-seed tuning preview for `Life::PINNED` (`--from 101 --seeds 10`, spent seeds
only, no verdict, `D14`, `D252`):

```
Life { concepts: Settings { recruit: 2.0, cap: 80 }, words: Settings { rate: 0.02, decay: 0.0 }, first: 3000, new: 1000 }, seeds Some(101)..=Some(110)
 seed  units  compH  compR   liftC  prodH  prodR   liftP  frozH  frozR  foodC  foodP  gnd  id
  101     80  0.871  0.512  +0.359  0.553  0.250  +0.303  0.726  0.535  0.839  0.000   ok  ok
  102     80  0.768  0.515  +0.253  0.529  0.250  +0.279  0.673  0.456  0.773  0.000   ok  ok
  103     80  0.561  0.529  +0.033  0.393  0.259  +0.134  0.606  0.485  0.547  0.000   ok  ok
  104     80  0.867  0.481  +0.385  0.421  0.156  +0.265  0.687  0.542  0.840  0.000   ok  ok
  105     80  0.883  0.508  +0.375  0.497  0.499  -0.002  0.455  0.547    -      -     ok  ok
  106     80  0.761  0.458  +0.303  0.521  0.250  +0.271  0.643  0.562  0.669  0.000   ok  ok
  107     80  0.750  0.551  +0.199  0.454  0.250  +0.204  0.679  0.498  0.750  0.000   ok  ok
  108     80  0.633  0.583  +0.050  0.384  0.250  +0.134  0.572  0.644  0.816  0.000   ok  ok
  109     80  0.852  0.608  +0.244  0.432  0.250  +0.182  0.583  0.501  0.833  0.000   ok  ok
  110     80  0.906  0.476  +0.429  0.452  0.309  +0.142  0.684  0.582  0.875  0.000   ok  ok
marks (preview, not a verdict):
  M1a comprehension >= 0.75:             +0.785 [+0.726, +0.845] -> unclear
  M1b comp lift vs random >= 0.15:       +0.263 [+0.192, +0.334] -> met
  M1  comprehension combined (worst):    unclear
  M2a production >= 0.55:                +0.464 [+0.433, +0.494] -> missed
  M2b prod lift vs random >= 0.20:       +0.191 [+0.143, +0.240] -> unclear
  M2  production combined (worst):       missed
  M3  W1->W2 frozen comp lift >= 0.10:   +0.095 [+0.041, +0.149] -> unclear
  M4  D147 grounding checks (4/4):       10/10 -> met
  M5  watched bit-identical (D30):       10/10 -> met
reported (not scored): random comp 0.522, random prod 0.272; frozen comp 0.631 vs random 0.535; prequential W2 comp 0.781 prod 0.470
reported by kind: Food comp 0.771 prod 0.000; Wall comp 0.725 prod 0.862
reading: none (not a whole judging block)
```

## Not done
Judging on a fresh 200-seed block (requires Nano's direct word, `D14`, `D189`;
`BLOCKS = &[]` and `.github/judge/{run,report}.sh` stay parked fail-closed per
`D243`); shared-attention gaze naming (`#1193`); `Person` harness and stateless
local frozen-LLM front end (`#1735`); behavioural E1 comprehension + `D239` swap
test (`#1736`); behavioural E3 out-of-view map navigation (`#1738`, `Q92`).
