# Routing: one table for who talks to whom

**Status: picked by Nano 2026-12-04 (D74); first cut per D75.** Builds
`docs/brain` § 2, the one piece of the approved proposal (D44) no build card
covered. Off by default (D1), local only (D2). No fresh seeds.

`docs/brain` § 2: regions talk only through one routing table: who may send
what to whom, and which stage must be awake. Today the routes are implicit in
`src/apprentice.rs`; the table makes them explicit and testable.

## Today's routes (read from `src/apprentice.rs`, main 0412acd)

Regions use the brain names of `docs/brain` § Term to module. "Body" is the
world's side of the `Agent` port (`Observation`, `Outcome`, `Needs`, `Said`).

| # | From | To | What | Where |
|---|---|---|---|---|
| 1 | Body | Sensory | the view | `act`: `model.observe(obs)` |
| 2 | Sensory | Prefrontal | forecast of a square | `learn_volatility`, `novelty`, `food`, `toll` via `model.predict` |
| 3 | Body | Prefrontal | energy, as hunger | `hunger(obs.energy)` |
| 4 | Sensory | Neuromod | surprise | `neuromod.sense(surprise, _)` |
| 5 | Prefrontal | Neuromod | hunger, as need | `neuromod.sense(_, hunger)` |
| 6 | Body | Language | the view, to check told squares | `check_told` |
| 7 | Mentor | Language | a word about a square | `hear`: `told.insert` |
| 8 | Mentor | Sensory | a word about a square | `hear`: `model.hear` |
| 9 | Language | Motor | a told square's learned meaning | `utility`: `meaning(word)` |
| 10 | Sensory | Motor | forecasts along each path | `plan`, `utility` |
| 11 | Prefrontal | Motor | valence, hunger, novelty | `choose`, `plan` |
| 12 | Body | Caregiver | needs | `sense`: `crier.now` |
| 13 | Caregiver | Motor | each cry's learned worth, loudness | `choose` |
| 14 | Body | Hippocampus | slept | `feel`: `model.sleep()` |
| 15 | Body | Sensory | fed at a square | `feel`: `model.fed(at)` |
| 16 | Body | Prefrontal | energy felt after acting | `feel`: valence delta rule |
| 17 | Prefrontal | Neuromod | reward (forecast error) | `feel`: `neuromod.outcome` |
| 18 | Prefrontal | Caregiver | reward, to credit cries | `feel`: `crier.learn` |
| 19 | Caregiver (outside) | Neuromod | tended | `tended`: `neuromod.bond()` |
| 20 | Neuromod | Prefrontal | the signals, as a gain on valence learning | `feel`: `gain(Route::Gain)` |
| 21 | Neuromod | Caregiver | the signals, as a gain on cry-worth learning | `broadcast`: `gain(Route::GainToCry)` |

Routes 20 and 21 came with docs/neuromod-routes (D76) and joined
`Table::today()` when the gain went on by default (D82, D83).

Hippocampus sits inside the model (`memory.rs` behind `WorldModel`), so its
routes to Sensory are internal to `M` today and stay so in a first cut.

Two facts the table makes visible:

- **Neuromod sent nothing** when this table was first drawn. Routes 20 and
  21 now carry the signals to two learners (docs/neuromod-routes).
- **Staging and the fast learner are not in this brain.** Staged waking
  (`staging.rs`) runs in the facing world with Sight and Memory; the
  mushroom learner (`mushroom.rs`) runs standalone (Q17). Nothing in the grid
  apprentice is staged.

## Shape (first cut, built)

- `src/routing.rs`: `Region` (the brain names above), `Route` (one variant
  per row above; `Route::ends` gives its two regions) and `Table` (two bit
  sets: routes listed, regions awake). A route carries when it is listed
  and both its ends are awake. `Table::today()` lists all 24 (19 at first, 21 after D83, 24 after D95), all awake;
  `without(route)` and `asleep(region)` build the rest.
- `Apprentice::routed(table)` puts an apprentice behind a table. Without
  one (the default) every route carries, so today's code path is untouched.
  Each call site in the table above asks `carries` first.
- No region reads another's internals: every call site is already a narrow
  read or a call; the table names it and does not reshape it.
- Nothing in the grid can put a region to sleep yet (no grid `Progress`),
  so "every region awake" in mark 3 is how things already are; the asleep
  path is covered by unit tests only.

### What an uncarried route delivers

| Route | Not carried |
|---|---|
| 1 View | model not updated; surprise 0 |
| 2, 10 forecasts | uniform belief (knows nothing) |
| 3 Hunger | hunger 0 |
| 4 Surprise, 5 Need | that input to the signals is 0 |
| 6 ViewToWords | told squares not checked; meanings unchanged |
| 7 Word, 8 WordToModel | the word is not stored / not given to the model |
| 9 Meaning | a told square gains no food from its word |
| 11 Values | planner skipped; every option but a cry is worth 0 (ties broken by the usual jitter) |
| 12 Needs | the cry keeps its last needs |
| 13 Cry | no cry is offered |
| 14 Slept | no sleep replay |
| 15 Fed | the model is not told of the meal |
| 16 Felt | nothing learned from the outcome; no reward sent |
| 17 Reward, 18 RewardToCry | the signals / the cries get no reward |
| 19 Tended | no bonding pulse |
| 20 Gain, 21 GainToCry | that learner learns at the plain rate (gain 1) |

## Later cards under D74 (not this one)

Each off by default, in its own PR, with its own pinned marks (D75):

- **Staged waking in the grid** (D85): built, off by default, and not part
  of the design (every region is on from the start, docs/brain § 1, D208);
  see § Staged waking below.
- **Mushroom learner as a region** (D86): built, off by default; see
  § Mushroom route below.
- **Neuromod to learners** (docs/neuromod-routes, D76–D78): routes that carry the four signals into a
  learner's gain (docs/neuromod's shared rule). Built (PR #66) and on by
  default (D82).

## Marks (pinned before any judged run)

1. Unit tests: a route the table does not carry delivers what the table
   above says; a sleeping region neither sends nor receives.
   `cargo test --release --lib -- routing apprentice`
2. Table off: judged outputs byte-identical to main (smoke 101–102, then the
   PR #19 lives on 1–100, 111–210; all spent, D14/D67). Commands, on main
   and on this branch, then compare:
   - `cargo test --release --test golden -- --include-ignored` (hashes
     pinned on seed 101)
   - `cargo run --release --bin gate -- --judge --out DIR > stdout.txt`,
     then `diff` the two stdouts and `diff -r` the two DIRs.
3. Table on, `Table::today()`, every region awake: byte-identical too. This
   shows the table describes the brain as it is and changes no behaviour.
   `cargo test --release --test routing`: a mentor life and a caregiver
   life on seed 101 compared in full (`Debug` text of every step, final
   signals, cry worths) with and without the table; a table missing a route
   must differ, so the check is not vacuous.

No fresh seeds: nothing here is judged on learning. Judging an assembled
brain on learning is a later card with its own pinned marks (D12–D14) and
the next fresh block (2501+, D71).

## Results (2026-12-04, PR #64)

1. Met: unit tests pass (`routing`, `apprentice`).
2. Met: golden hashes unchanged; `gate --judge` on main 0412acd and on the
   PR head 79db500 printed the same stdout and wrote identical files (judge
   workflow run 47376783035, "mark 2 met").
3. Met: `tests/routing.rs` passes.

## Staged waking (D74 step 3, D85)

**Not part of the design.** Every region is on from the start (docs/brain
§ 1, D208). This section records the off-by-default switch that was built;
nothing in the design turns it on.

`staging::Stages` sets which regions are awake, so `asleep` comes from
the wake rule (docs/staging), not by hand. Stages, in wake order
(the order docs/brain § 1 gave before D208): (1) Sensory + Motor, (2) Prefrontal, (3) Hippocampus,
(4) Language. Body, Mentor, Neuromod and Caregiver are awake from birth.
No new regions or routes: a sleeping stage's routes deliver what § What an
uncarried route delivers says. One more thing a sleeping Prefrontal does:
it learns no volatility (a cut route 2 alone still does, from a uniform
forecast, as before).

**Gate.** One `staging::Progress` with `Rule::default()` (#1599, not
re-tuned) on the top awake stage, restarted when a stage wakes. Error and
control, measured the same way:

| Top stage | Error | Control |
|---|---|---|
| 1 Sensory + Motor | model surprise (`WorldModel::observe`) | per view square, running mean of the kind seen |
| 2 Prefrontal | reward² (valence forecast error, each felt outcome) | (felt − running mean of felt)² |
| 3 Hippocampus | model surprise | as stage 1 |
| 4 Language | none: nothing left to wake | |

Mastered or stuck wakes the next stage; noise-limited wakes nothing. The
stage update runs last in `act` (surprise) and `feel` (reward), and a stage
woken there takes effect at the start of the next `act`, so the current
action and its outcome are routed as they began.

**Switch.** `Apprentice::staged(Stages::new(rule))`; `Stages::always(rule)`
has every stage awake at step 0. `None` (default) is today's code path.
Without a table, stages gate `Table::today()`. Staging stays off: the design
has every region on from the start (D208). Turning it on by default would be
a D1 change in its own PR with Nano's OK.

### Marks (pinned before any run)

Not judged on learning (D74): no fresh seeds; next fresh stays 2701+.

1. Unit tests: a sleeping stage's state stays bit-identical (valence,
   volatility, words and meanings, no sleep replay) and is not consulted;
   stages only move forward and the logs stay in step order; pure noise
   (error equal to its control) wakes nothing.
   `cargo test --release --lib -- staging apprentice`
2. Staging off: byte-identical to main, as routing mark 2 (golden hashes;
   `gate --judge` on spent 1–100, 111–210; smoke 101–102).
3. `Stages::always` behind `Table::today()` (and with no table):
   byte-identical to no staging. `cargo test --release --test routing`, the
   mentor and caregiver lives on seed 101; a staged-from-birth life must
   differ, so the check is not vacuous.

Reported, not marked: the wake log (D66 format, world `grid`) of staged
bush lives on spent seeds 101–110, `cargo run --release --bin staged_grid`.

### Results (2026-12-06, PR #68)

1. Met: unit tests pass (`staging`, `apprentice`).
2. Met: golden hashes unchanged; `gate --judge` on main f5e871c and on
   head 5866424 printed the same stdout and wrote identical files (judge
   run 47586553026, "mark 2 met").
3. Met: `tests/routing` passes (always-awake = no staging, with and
   without `Table::today()`; staged from birth differs).

Reported (same run, spent 101–110, 20,000 bush steps, staged from birth vs
always awake): all four stages woke on every seed, every wake `mastered`;
Prefrontal at 2,500–3,000, Hippocampus 5,504–6,012, Language 8,004–8,512.
Staged lives slept more and ate less: mean sleeps 113.3 vs 25.7, meals
1,300 vs 1,490. Not a mark; judging staged learning is a later card.

## Mushroom route (D74 step 4, D86)

The #1600 learner (`src/mushroom.rs`, docs/mushroom) as a region of the
grid apprentice. No new world and no cue: it reads the current 3×3 view,
one-hot per square (9 × 4 kinds = 36 features, 0/1, walls included), so it
can key on the arrangement around a square, which kind-keyed `Valence`
cannot.

- **What it judges**: eating here. It codes the view seen when `choose`
  scores `Eat`, and learns only after a tried `Eat`, from that view.
- **Reward**: the broadcast `Signals.reward` as `Neuromod::outcome` left it
  after `broadcast` (the valence forecast error for `Eat(kind)`), divided by
  `Drives::scale`, at rate `Drives::learning`, gain 1.0. A fully forecast
  meal sends 0 and changes nothing.
- **Readout**: `weight × drive` (drive in [−1, 1]) added to the `Eat`
  option's value. Not into `plan`, not into `Valence`.
- **Region**: `Region::Mushroom`, in staging stage 2 with Prefrontal.
- **Switch**: `Apprentice::mushroom(Wiring { shape, weight, seed })`;
  `None` (default) is today's code path. Defaults, not tuned: #1600's shape
  (5,000 units, 250 active, fan-in 3), weight 1.0; the caller passes
  `seed` (life seed ^ 0x6b65_6e79). `forget_values` restores a fresh
  learner.

| # | From | To | What | Not carried |
|---|---|---|---|---|
| 22 ViewToMushroom | Body | Mushroom | the view | no code, no learning, drive 0 |
| 23 RewardToMushroom | Neuromod | Mushroom | reward (forecast error; felt with `Teach::Felt`, D87) | weights unchanged |
| 24 Approach | Mushroom | Motor | approach drive for eating here | drive not added; it still learns |

`Route::ALL` is 24. Since D94 and D95 the felt-taught mushroom
(`Graft::FELT`) is on by default and `Route::TODAY` and `Table::today()`
list all 24, so a default apprentice behind today's table still lives as
one with no table. A plain arm names the mushroom off
(`Apprentice::without_mushroom`, or `Setting { mushroom: None, .. }`).

### Marks (pinned before any run)

Not judged on learning (D74): no fresh seeds; next fresh stays 2701+.

1. Unit tests, `cargo test --release --lib -- mushroom routing apprentice
   staging`: `over(.., FEATURES, ..)` equals `new`; reward 0 leaves every
   weight bit-identical; only active units change and weights stay in
   [0, 1]; it learns only after `Eat`; each of routes 22–24 cut changes only
   what its row says; `Mushroom` asleep (staged or by hand) carries none of
   22–24 and its weights stay bit-identical; weight 0 gives the same actions
   as no mushroom; `forget_values` restores the fresh learner.
2. Mushroom off: byte-identical to main 5fd9e07: golden hashes;
   `gate --judge` stdout and `--out` DIR (spent 1–100, 111–210; smoke
   101–102); `mushroom --judge` (spent 1701–1900) and `staged_grid` (spent
   101–110) stdout identical too (they cover `over` and the `STAGES`
   change). `staged_grid`'s CSV files name stage 2 `Prefrontal+Mushroom`
   now; that label is the only expected difference there.
3. Mushroom on behind `Table::today()`: byte-identical to no mushroom,
   `cargo test --release --test routing`, the mentor and caregiver lives on
   seed 101; with routes 22–24 added (or no table) the life must differ, so
   the check is not vacuous.

Reported, not marked: spent 101–110 bush lives, mushroom on (no table) vs
off: meals, sleeps, `Eat` choices the mushroom term changed, share of
weights moved. `cargo run --release --bin mushroom_grid`.

### Results (2026-12-06, PR #69)

1. Met: unit tests pass (`mushroom`, `routing`, `apprentice`, `staging`).
2. Met: golden hashes unchanged; `gate --judge` stdout and every output
   file, `mushroom --judge` and `staged_grid` stdout identical to main
   5fd9e07 on head d7d9ad2 (judge run 47597773458, "mark 2 met").
3. Met: `tests/routing` passes (behind `Table::today()` = no mushroom; with
   routes 22–24 carried, or no table, the life differs; weight 0 = none).

Reported (same run, spent 101–110, 20,000 bush steps, mushroom on with no
table vs off): the mushroom as wired starves the apprentice. Mean meals
789.5 vs 1,489.7 (−700.2, −47%), sleeps 390.7 vs 25.7 (+365.0, ~15×),
futile eats 4.8 vs 56.7 (−51.9, −92%); weights moved 7.7–11.3%. Worse on
all 10 seeds. Not a mark. Likely cause, not checked: eat slots start at
+25 (optimism), so meals and empty eats alike come out as negative
reward; the rule only depresses weights, so approach weights shared by
look-alike views fall and cannot recover, and with weight 1.0 the drive
(±1) outweighs the kind slot's eat value (≤ ~1). Shape and weight are
untuned #1600 defaults (D86).

## Grounded language and map-imagery routes (D74, D276, on by default D278)

Routing-table plumbing (`D75`, `D276`, flipped on by default in `D278`) placing
the Milestone `MC` grounded stack (`#1187` foveal `Concepts` over a 42-32-37
physics `Net`, `#1191` two-way `Words`, `#1193` shared-attention `gaze`,
`#1736` E1 in-view orienting, and `#1738` E3 remembered-map navigation) inside
`Apprentice` behind five explicit routes (`25..=29`) between existing `Region`s:

- **Default isolation (`D1`, `D30`)**: `Route::TODAY` and `Table::today()`
  remain the exact 24 routes of today's brain, and `Apprentice::with_model`
  (`Setting::default().mind(seed)`) keeps `grounded: None`. `Grounded` seeds
  its physics `Net` from `seed ^ GROUNDED_NET_SALT` (`D51`), never drawing
  from `Apprentice`'s tie-break RNG, and trains transitions on the next
  waking `act(&next_obs)` after a non-sleeping `feel` so `Agent` and
  `src/plug.rs` stay unchanged (`D56`).
- **Opt-in switches**: `Apprentice::grounded(seed, GroundedSettings::PINNED)`
  installs the occupant; `Table::grounded()` takes `Table::today()`, cuts
  legacy 4-`Cell`-kind mentor routes `6..=9` (`ViewToWords`, `Word`,
  `WordToModel`, `Meaning`, which otherwise leak around `Words::zero_all()`,
  `D147`, `D260`), and carries routes `25..=29`. `Apprentice::forget_grounded`
  restores the fresh birth state (`carry::wipe` and `bin/decline` `Arm::Full`,
  `D245`).

| # | From | To | What | Not carried |
|---|---|---|---|---|
| 25 ViewToConcepts | Body | Language | waking 3×3 view and transition into grounded `Net` and foveal `Concepts` | `Net` and `Concepts` unchanged; no sight orienting |
| 26 WordToConcepts | Mentor | Language | pointed speech into `Words` (`w2c`/`c2w`); unpointed `:here` into `active_goal` trace | `Words` unchanged; `active_goal` untouched |
| 27 ConceptToOrient | Language | Motor | E1 contrastive in-view directional pull into `choose` (`dir_bonus`) | no directional pull added; `Concepts`/`Words` still learn |
| 28 MapToConcepts | Hippocampus | Language | `WorldModel::known_beliefs()` projected into concept-word resonance | map beliefs do not reach `Language`; sight-only E1 still works |
| 29 ConceptToPlan | Language | Motor | E3 contrastive map-goal utility bonus into `plan` (`map_bonus`) | no map utility bonus added to `plan` |

`Route::ALL` is 29 (fitting inside `Table`'s `u32` route mask). Since `D278`,
`GroundedSettings::PINNED` is on by default in `Apprentice::with_model` and
`Setting::default()` (with `Apprentice::without_grounded` and
`Setting { grounded: None, .. }` for ungrounded baselines), `Route::TODAY` and
`Table::today()` (`== Table::grounded()`) list the 25 grounded default routes
(`1..=5, 10..=29`, with `Apprentice::carries` defaulting `table: None` to
`Table::today()`), and `Table::legacy_mentor()` (`Route::LEGACY_MENTOR`, 24
routes `1..=24`) preserves legacy cell-kind `Mentor` routes `6..=9`.

### Marks

No fresh seeds (`D74`, `D276`):

1. Unit tests (`cargo test --release --lib -- routing apprentice carry`):
   `Table::today()` carries none of 25–29; `Table::grounded()` cuts 6–9 and
   carries 25–29; each of 25–29 cut stops only its row; `Language` asleep
   freezes `Net`, `Concepts`, `Words`, and `active_goal` bit-for-bit;
   `Hippocampus` asleep stops `MapToConcepts` while sparing sight-only
   `ConceptToOrient`; `forget_grounded` (and `carry::wipe` `Arm::Full`)
   restores the birth occupant.
2. Grounded off (`grounded: None`, default): golden hashes and all existing
   `tests/routing.rs` checks byte-identical to `main`.
3. Grounded on behind `Table::today()`: byte-identical to `mentored(None)`
   and `raised(None)` on spent seed 101 (`tests/routing.rs`), while behind
   `Table::grounded()` taught words drive E1 directional orienting and E3
   out-of-view map navigation and cutting `ConceptToOrient`,
   `MapToConcepts`, or `ConceptToPlan` abolishes its channel.

### Spent `1–200` `D15` / `D151` break-nothing & runtime check (`D277`)

Evaluated across spent baseline seeds `1..=200` (`n = 200`, zero fresh seeds)
at `main` `dc644002413d2411c84c274947cb9ea556363329`, comparing reference `A`
(`Setting::default().mind(seed)`) against
`Setting::default().mind(seed).grounded(seed, GroundedSettings::PINNED).routed(Table::grounded())`
over canonical bush life (`4 × 1,000` upbringing + `4,000` bush), barren life
(`4 × 1,000` upbringing + `2,000` barren), and 5-trial `home_test` (`3,000`
home + `5 × 300` trials) under three conditions:
`G_silent` (silent life), `G_taught` (continuous `ScriptedPerson`
shared-attention `Target::Gaze` speech), and `G_queried` (`Target::Gaze`
teaching + unpointed `:here Food` queries every 50 steps during bush, barren,
and home trials):

| Measure (`1..=200`, 90% CI) | `A` (`Setting::default()`) | `G_silent` (`Table::grounded()`) | `G_taught` (`Target::Gaze`) | `G_queried` (`Target::Gaze` + `:here Food`/50) |
|---|---:|---:|---:|---:|
| Bit-identical seeds vs `A` | — | **`200/200`** | **`200/200`** | — (active goal pulls) |
| **`D15` `home_wrong@100`** (`upper <= +0.250`) | `0.320` | **`0.320`** (`+0.000 [+0.000, +0.000]`, **pass**) | **`0.320`** (`+0.000 [+0.000, +0.000]`, **pass**) | **`0.305`** (`-0.015 [-0.073, +0.043]`, **pass**) |
| `home_wrong@300` (reported) | `0.595` | `0.595` | `0.595` | `0.560` |
| `strangers_home@100` (reported) | `0.190` | `0.190` | `0.190` | `0.175` |
| **`bush_sleeps`** | `8.91` | **`8.91`** (`+0.00% [+0.00%, +0.00%]`) | **`8.91`** (`+0.00% [+0.00%, +0.00%]`) | **`9.27`** (`+5.48% [+1.39%, +9.73%]`) |
| **`barren_sleeps`** | `7.82` | **`7.82`** (`+0.00% [+0.00%, +0.00%]`) | **`7.82`** (`+0.00% [+0.00%, +0.00%]`) | **`8.05`** (`+2.71% [-2.62%, +8.33%]`) |
| `raised_sleeps` | `28.68` | `28.68` (`+0.00%`) | `28.68` (`+0.00%`) | `28.68` (`+0.00%`) |
| `bush_meals` | `285.75` | `285.75` (`+0.00%`) | `285.75` (`+0.00%`) | `285.25` (`-0.16% [-0.47%, +0.15%]`) |
| `barren_meals` | `139.04` | `139.04` (`+0.00%`) | `139.04` (`+0.00%`) | `138.75` (`-0.13% [-0.98%, +0.73%]`) |
| `barren_hopes` (reported) | `22.11` | `22.11` (`+0.00%`) | `22.11` (`+0.00%`) | `28.36` (`+33.41%`, checks commanded food) |
| `bush_taught` | `17,646.59` | `17,646.59` (`+0.00%`) | `17,646.59` (`+0.00%`) | `17,678.76` (`+0.20%`) |
| Mean concepts / heard words | `0 / 0` | `6.7 / 0.00` | `6.7 / 4.00` | `6.9 / 4.00` |
| CPU runtime (`ms/seed`, vs `A`) | `44,564.5 ms` (`1.00x`) | **`46,989.1 ms` (`1.05x`, `+5.4%`)** | **`47,159.9 ms` (`1.06x`, `+5.8%`)** | **`49,088.4 ms` (`1.10x`, `+10.2%`)** |
