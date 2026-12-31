# Word layer: two-way `Word ↔ Concept` slow links (card #1191, D249, D252, D253, D255, D269)

Two-way slow associative links between discrete `Word(u8)` nodes and `Concepts`
units (`#1187`, `D217`–`D220`, `D248`, `D268`). **Read-only and off by default** (`D1`,
`D30`): `Apprentice`'s existing kind-keyed `told`/`lexicon`, `WorldModel::hear`,
`Table::today()`, `tests/golden.rs`, and `tests/routing.rs` remain completely
untouched and byte-identical. Tuned on spent `101–110` (`D252`, `D253`) and **judged
once on fresh `6701–6900` (`D255`, `D269`, run `52914941664`): `met`** (stays off by
default, `D1`, `D249`).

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
3. **Pre-gated two-way slow delta updates (`Settings { rate, decay, contrast }`):**
   - **Silent step (`heard == None`):** only `trace` updates; **no weights move**.
   - **Spoken step (`heard == Some(Word(w))`):**
     - Comprehension (`Word -> Concept`, row `w` only):
       `w2c[w][c] += rate * (a_c − w2c[w][c])` for `c in 0..n_concepts`.
     - Production (`Concept -> Word`, pre-gated by `a_c`):
       `c2w[c][w'] += (rate * a_c) * (1_{w' == w} − c2w[c][w'])` for `c` with
       `a_c > 0.0` and `w' in 0..256` (pre-gating by `a_c` stops high-base-rate
       `Wall`/`Empty` steps from erasing `Food` concepts' `c2w` rows).
4. **Per-word incoming dendritic column-sum contrast on `c2w` production (`D253`):**
   - Comprehension rows `w2c[w][c]` estimate `P(c | w)` and are naturally
     invariant to word utterance frequency (`Food` comprehension `0.771` even at
     `~2–3%` `Food` steps), whereas raw `c2w[c][w]` estimates `P(w | c) ∝ P(c | w)
     · P(w)` and lets a `~15–30×` `Wall` utterance prior dominate mixed concepts
     (`Food` production `0.000` at `contrast = 0.0`).
   - Post-synaptic word unit `w` normalizes incoming production drive `raw`
     (`c2w[c][w]` for a winning concept, or `sum_c a_c * c2w[c][w]` for an
     activity slice) by its own incoming dendritic column sum
     `col_sum(w) = sum_{c' = 0}^{n_concepts - 1} c2w[c'][w]`:
     - `contrast == 0.0`: `raw` (bit-for-bit identical to `D252`);
     - `contrast > 0.0` and `raw <= 0.0`: `0.0`;
     - `contrast == 1.0`: `raw / col_sum(w)`;
     - `contrast != 1.0`: `raw / math::powf(col_sum(w), contrast)` (`src/math.rs`
       pure-Rust `libm`, `D241`).
   - Strictly local (`D2`, `D33`, `QA.md § Learners` — post-synaptic dual of
     per-row outgoing sum normalization in `src/clones.rs`), adds **zero extra
     state vectors** to `Words`, and preserves all four `D147` grounding checks
     bit-for-bit (`M4 = 10/10`, `M5 = 10/10`).

## Run

Single-seed export:
```sh
cargo run --release --bin words -- --seed 101 [--rate R] [--decay D] [--contrast G] [--out DIR]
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

Initial `D252` pick at `contrast = 0.0`: `Settings { rate: 0.02, decay: 0.0, contrast: 0.0 }`
(`min` lift `+0.095`, `M4` `10/10`, `M5` `10/10`, but `Food` production `0.000`
and `M2a` `0.464 [+0.433, +0.494] -> missed` because ~15–30× higher `Wall`
utterance frequency dominated mixed concepts' `c2w` rows):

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

### Local `c2w` base-rate contrast comparison on spent seeds 101–110 (`D253`)

Before allocating any fresh 200-seed judging block (`D13`, `D14`, `D248`
precedent), four local post-synaptic / homeostatic `c2w` base-rate contrast
mechanisms were compared across 29 rows on spent seeds `101–110` (`decay = 0.0`,
`concepts::Settings::PINNED` `recruit = 2.0, cap = 80`; all `D252` pinned bars
unchanged):

- **`ColSum` (chosen, zero extra state):** `c2w[c][w] / (sum_{c'} c2w[c'][w])^g`
  (incoming dendritic column sum on word unit `w`).
- **`MeanFire` (+256-float state):** `c2w[c][w] / mean_fire[w]^g` (`1/n` online
  running-mean spoken share per word).
- **`FiringTrace` (+256-float state):** `c2w[c][w] / base[w]^g` (fast EMA trace
  `base[w] += rate * (1_{w'=w} − base[w])`; 20–50 step window over-weights recent
  corridors and collapses `Empty` production to `0.17–0.20`).
- **`HomeoDecay` (+256-float state):** plasticity-time depression scaled by
  `base[w']^g` (`Food` production remained `0.000–0.029`).

Full 29-row disclosed comparison on spent seeds `101–110` (preview, no verdict):

```
Plain rate=0.02            | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.464[0.433,0.494]->missed  M2b +0.191[+0.143]->unclear | M3 +0.095 (frozP +0.149) | FoodP 0.000 WallP 0.862 HazP 0.433 EmpP 0.512 | M4 10/10 M5 10/10
Plain rate=0.05            | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.490[0.446,0.533]->missed  M2b +0.212[+0.168]->unclear | M3 +0.094 (frozP +0.149) | FoodP 0.018 WallP 0.848 HazP 0.490 EmpP 0.528 | M4 10/10 M5 10/10
ColSum g=0.50 r=0.02       | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.542[0.508,0.577]->unclear M2b +0.252[+0.211]->met     | M3 +0.095 (frozP +0.180) | FoodP 0.142 WallP 0.762 HazP 0.504 EmpP 0.719 | M4 10/10 M5 10/10
ColSum g=0.75 r=0.02       | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.566[0.522,0.609]->unclear M2b +0.259[+0.225]->met     | M3 +0.095 (frozP +0.206) | FoodP 0.301 WallP 0.700 HazP 0.516 EmpP 0.700 | M4 10/10 M5 10/10
ColSum g=1.00 r=0.02       | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.566[0.511,0.621]->unclear M2b +0.252[+0.202]->met     | M3 +0.095 (frozP +0.198) | FoodP 0.389 WallP 0.639 HazP 0.517 EmpP 0.671 | M4 10/10 M5 10/10
ColSum g=0.50 r=0.05       | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.532[0.495,0.569]->unclear M2b +0.226[+0.190]->unclear | M3 +0.094 (frozP +0.179) | FoodP 0.099 WallP 0.783 HazP 0.514 EmpP 0.682 | M4 10/10 M5 10/10
ColSum g=0.75 r=0.05       | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.558[0.515,0.601]->unclear M2b +0.252[+0.218]->met     | M3 +0.094 (frozP +0.190) | FoodP 0.240 WallP 0.724 HazP 0.530 EmpP 0.690 | M4 10/10 M5 10/10
ColSum g=1.00 r=0.05       | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.597[0.530,0.665]->unclear M2b +0.301[+0.250]->met     | M3 +0.094 (frozP +0.187) | FoodP 0.373 WallP 0.663 HazP 0.507 EmpP 0.783 | M4 10/10 M5 10/10
ColSum g=1.15 r=0.05       | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.596[0.528,0.665]->unclear M2b +0.308[+0.254]->met     | M3 +0.094 (frozP +0.199) | FoodP 0.423 WallP 0.634 HazP 0.501 EmpP 0.767 | M4 10/10 M5 10/10
ColSum g=1.25 r=0.05       | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.594[0.525,0.664]->unclear M2b +0.305[+0.251]->met     | M3 +0.094 (frozP +0.202) | FoodP 0.425 WallP 0.624 HazP 0.501 EmpP 0.767 | M4 10/10 M5 10/10
MeanFire g=0.50 r=0.02     | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.553[0.511,0.596]->unclear M2b +0.252[+0.217]->met     | M3 +0.095 (frozP +0.180) | FoodP 0.161 WallP 0.763 HazP 0.540 EmpP 0.687 | M4 10/10 M5 10/10
MeanFire g=0.75 r=0.02     | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.568[0.515,0.622]->unclear M2b +0.268[+0.227]->met     | M3 +0.095 (frozP +0.208) | FoodP 0.299 WallP 0.707 HazP 0.553 EmpP 0.653 | M4 10/10 M5 10/10
MeanFire g=1.00 r=0.02     | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.576[0.513,0.639]->unclear M2b +0.264[+0.212]->met     | M3 +0.095 (frozP +0.206) | FoodP 0.453 WallP 0.620 HazP 0.538 EmpP 0.633 | M4 10/10 M5 10/10
MeanFire g=0.50 r=0.05     | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.530[0.477,0.582]->unclear M2b +0.223[+0.180]->unclear | M3 +0.094 (frozP +0.180) | FoodP 0.127 WallP 0.779 HazP 0.590 EmpP 0.541 | M4 10/10 M5 10/10
MeanFire g=0.75 r=0.05     | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.575[0.506,0.644]->unclear M2b +0.274[+0.227]->met     | M3 +0.094 (frozP +0.197) | FoodP 0.277 WallP 0.733 HazP 0.606 EmpP 0.593 | M4 10/10 M5 10/10
MeanFire g=1.00 r=0.05     | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.585[0.517,0.653]->unclear M2b +0.292[+0.242]->met     | M3 +0.094 (frozP +0.184) | FoodP 0.440 WallP 0.648 HazP 0.565 EmpP 0.614 | M4 10/10 M5 10/10
MeanFire g=0.75 r=0.10     | M1a 0.786[0.734] M1b +0.275[+0.211] | M2a 0.541[0.474,0.607]->unclear M2b +0.229[+0.191]->unclear | M3 +0.089 (frozP +0.190) | FoodP 0.240 WallP 0.754 HazP 0.638 EmpP 0.427 | M4 10/10 M5 10/10
MeanFire g=1.00 r=0.10     | M1a 0.786[0.734] M1b +0.275[+0.211] | M2a 0.563[0.486,0.639]->unclear M2b +0.270[+0.226]->met     | M3 +0.089 (frozP +0.194) | FoodP 0.298 WallP 0.699 HazP 0.620 EmpP 0.529 | M4 10/10 M5 10/10
ColAndFire g=1.00 r=0.05   | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.600[0.531,0.668]->unclear M2b +0.299[+0.247]->met     | M3 +0.094 (frozP +0.187) | FoodP 0.404 WallP 0.670 HazP 0.553 EmpP 0.702 | M4 10/10 M5 10/10
ColSum g=1.00 r=0.10       | M1a 0.786[0.734] M1b +0.275[+0.211] | M2a 0.574[0.524,0.624]->unclear M2b +0.271[+0.225]->met     | M3 +0.089 (frozP +0.201) | FoodP 0.250 WallP 0.708 HazP 0.498 EmpP 0.789 | M4 10/10 M5 10/10
FiringTrace g=0.50 r=0.02  | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.489[0.446,0.533]->missed  M2b +0.256[+0.194]->unclear | M3 +0.095 (frozP +0.139) | FoodP 0.677 WallP 0.642 HazP 0.462 EmpP 0.175 | M4 10/10 M5 10/10
FiringTrace g=0.75 r=0.02  | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.491[0.435,0.547]->missed  M2b +0.273[+0.210]->met     | M3 +0.095 (frozP +0.134) | FoodP 0.756 WallP 0.587 HazP 0.456 EmpP 0.171 | M4 10/10 M5 10/10
FiringTrace g=1.00 r=0.02  | M1a 0.785[0.726] M1b +0.263[+0.192] | M2a 0.469[0.403,0.535]->missed  M2b +0.245[+0.167]->unclear | M3 +0.095 (frozP +0.122) | FoodP 0.772 WallP 0.530 HazP 0.381 EmpP 0.204 | M4 10/10 M5 10/10
FiringTrace g=0.50 r=0.05  | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.500[0.449,0.551]->unclear M2b +0.261[+0.193]->unclear | M3 +0.094 (frozP +0.106) | FoodP 0.784 WallP 0.591 HazP 0.456 EmpP 0.177 | M4 10/10 M5 10/10
FiringTrace g=0.75 r=0.05  | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.479[0.418,0.539]->missed  M2b +0.256[+0.186]->unclear | M3 +0.094 (frozP +0.105) | FoodP 0.847 WallP 0.553 HazP 0.344 EmpP 0.187 | M4 10/10 M5 10/10
FiringTrace g=1.00 r=0.05  | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.466[0.400,0.531]->missed  M2b +0.225[+0.147]->unclear | M3 +0.094 (frozP +0.094) | FoodP 0.847 WallP 0.499 HazP 0.345 EmpP 0.187 | M4 10/10 M5 10/10
HomeoDecay g=0.50 r=0.05   | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.508[0.471,0.545]->missed  M2b +0.228[+0.188]->unclear | M3 +0.094 (frozP +0.166) | FoodP 0.018 WallP 0.822 HazP 0.503 EmpP 0.623 | M4 10/10 M5 10/10
HomeoDecay g=1.00 r=0.05   | M1a 0.782[0.723] M1b +0.269[+0.198] | M2a 0.506[0.470,0.543]->missed  M2b +0.228[+0.189]->unclear | M3 +0.094 (frozP +0.164) | FoodP 0.000 WallP 0.804 HazP 0.494 EmpP 0.665 | M4 10/10 M5 10/10
HomeoDecay g=1.00 r=0.10   | M1a 0.786[0.734] M1b +0.275[+0.211] | M2a 0.512[0.471,0.552]->unclear M2b +0.219[+0.171]->unclear | M3 +0.089 (frozP +0.166) | FoodP 0.029 WallP 0.811 HazP 0.517 EmpP 0.626 | M4 10/10 M5 10/10
```

Updated pre-judging pick (`D253`): **`Settings::PINNED = Settings { rate: 0.05,
decay: 0.0, contrast: 1.0 }`** (parameter-free exact `raw / col_sum(w)` contrast,
zero extra state on `Words`, lifting `Food` production `0.000 -> 0.373`, `M2a`
`0.464 -> 0.597 [0.530, 0.665]`, and `M2b` `+0.191 -> +0.301 [+0.250, +0.352] -> met`,
with `M4` `10/10` and `M5` `10/10`).

10-seed tuning preview for updated `Life::PINNED` (`--from 101 --seeds 10`, spent
seeds only, no verdict, `D14`, `D253`):

```
Life { concepts: Settings { recruit: 2.0, cap: 80 }, words: Settings { rate: 0.05, decay: 0.0, contrast: 1.0 }, first: 3000, new: 1000 }, seeds Some(101)..=Some(110)
 seed  units  compH  compR   liftC  prodH  prodR   liftP  frozH  frozR  foodC  foodP  gnd  id
  101     80  0.866  0.547  +0.318  0.649  0.232  +0.417  0.713  0.526  0.825  0.900   ok  ok
  102     80  0.732  0.496  +0.236  0.533  0.243  +0.289  0.662  0.475  0.864  0.273   ok  ok
  103     80  0.559  0.516  +0.043  0.415  0.303  +0.113  0.600  0.472  0.563  0.260   ok  ok
  104     80  0.848  0.491  +0.357  0.634  0.268  +0.366  0.699  0.557  0.840  0.358   ok  ok
  105     80  0.895  0.458  +0.437  0.897  0.532  +0.365  0.486  0.594    -      -     ok  ok
  106     80  0.768  0.454  +0.314  0.543  0.283  +0.259  0.642  0.487  0.669  0.041   ok  ok
  107     80  0.766  0.511  +0.255  0.511  0.260  +0.250  0.681  0.508  0.750  0.000   ok  ok
  108     80  0.636  0.555  +0.081  0.553  0.207  +0.346  0.568  0.641  0.842  0.526   ok  ok
  109     80  0.841  0.643  +0.198  0.555  0.357  +0.198  0.582  0.516  0.833  0.333   ok  ok
  110     80  0.907  0.456  +0.451  0.686  0.280  +0.406  0.687  0.601  0.917  0.667   ok  ok
marks (preview, not a verdict):
  M1a comprehension >= 0.75:             +0.782 [+0.723, +0.841] -> unclear
  M1b comp lift vs random >= 0.15:       +0.269 [+0.198, +0.340] -> met
  M1  comprehension combined (worst):    unclear
  M2a production >= 0.55:                +0.597 [+0.530, +0.665] -> unclear
  M2b prod lift vs random >= 0.20:       +0.301 [+0.250, +0.352] -> met
  M2  production combined (worst):       unclear
  M3  W1->W2 frozen comp lift >= 0.10:   +0.094 [+0.039, +0.150] -> unclear
  M4  D147 grounding checks (4/4):       10/10 -> met
  M5  watched bit-identical (D30):       10/10 -> met
reported (not scored): random comp 0.513, random prod 0.296; frozen comp 0.632 vs random 0.538; prequential W2 comp 0.781 prod 0.543
reported by kind: Food comp 0.789 prod 0.373; Wall comp 0.729 prod 0.663
reading: none (not a whole judging block)
```

## Judged result on 6701–6900 (`Life::PINNED` `contrast = 1.0`, D255, D269)

Judge run **`52914941664`** (`https://github.com/Rusty-Mill/Apprentice-AI/actions/runs/52914941664`,
draft run-only PR `#154`, left unmerged per `D203`, `D243`; PR runner head
`48d1eed01d52961a8bc097384dbfc8ecd4cb30c7`, tested merge candidate
`c16f1c6de0324a3e147f0e67f79a672711482abc` from `shard-0`), `200/200` seeds merged
(`6701–6900` **SPENT once**, `D14`), offline cross-OS Windows `--merge` byte-identical
to Linux `report.txt` (`D30`, `D241`). Candidate: `words::Life::PINNED`
(`concepts::Settings::PINNED` `{ recruit: 2.0, cap: 80 }`, `words::Settings::PINNED`
`{ rate: 0.05, decay: 0.0, contrast: 1.0 }`, `first = 3,000`, `new = 1,000`, marks
unrecast `D13`):

```text
marks (verdict):
  M1a comprehension >= 0.75:             +0.797 [+0.784, +0.809] -> met
  M1b comp lift vs random >= 0.15:       +0.328 [+0.313, +0.343] -> met
  M1  comprehension combined (worst):    met
  M2a production >= 0.55:                +0.626 [+0.611, +0.640] -> met
  M2b prod lift vs random >= 0.20:       +0.347 [+0.330, +0.363] -> met
  M2  production combined (worst):       met
  M3  W1->W2 frozen comp lift >= 0.10:   +0.124 [+0.113, +0.135] -> met
  M4  D147 grounding checks (4/4):       200/200 -> met
  M5  watched bit-identical (D30):       200/200 -> met
reported (not scored): random comp 0.469, random prod 0.279; frozen comp 0.642 vs random 0.518; prequential W2 comp 0.794 prod 0.586
reported by kind: Food comp 0.798 prod 0.404; Wall comp 0.712 prod 0.729
reading: met: word layer passes comprehension, production, transfer, grounding and bit-identity (#1191); stays off by default (D1, D249)
```

## Not done
Fresh judging block `6701–6900` is now **SPENT once** (`D269`, `.github/judge/{run,report}.sh`
remain parked fail-closed on `main` per `D203`, `D243`). Downstream `MC` pieces
(`#1193` `src/gaze.rs`, `#1735` `src/talk.rs`, `#1736` `src/e1.rs`, `#1738`
`src/e3.rs`) are built off by default; any `D1` default flip onto `Apprentice` is
its own PR with Nano's OK.
