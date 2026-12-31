# Brain pieces: defaults audit (card #1722, D151)

Rule (Nano, 2026-12-07, D151): the brain is the architecture, not a
candidate on trial. A brain piece is on by default once it breaks nothing.
The quick learner (plain, table or baseline learner) is a reference number,
never a gate. Pieces are judged on long-run measures: lasting learning,
adapting to a changed world, not forgetting. A miss means fix the piece,
not drop it. "Breaks nothing" still includes the home-test limit (D15) and
no-regression on baseline sleeps and meals. Each flip is its own PR with
Nano's OK (D1); this card flips nothing. Marks already pinned stand (D13, D69).

Audit of `main` at 70d6156 (code defaults read from `Recall::default`,
`Drives::default`, `Setting::from`, `Table::today`). Refreshed 2026-12-18 at
9c1ff5f: see "Refresh" below; rows above it that say "on once" are now on.

## Already on
Revisit 1/128 (D72), patterns network (D5), neuromod gain `Modulation::TUNED`
(D82), felt-taught mushroom `Graft::FELT` (D94), 24 routes in `Table::today()`.

## Off by default

| Piece | Turn on now? | What it breaks / what is missing | Fix card |
|---|---|---|---|
| Active-memory gate (`Recall::gate`) | Not yet | Re-judged and missed (D73): no-regressions mark failed. Diary −88%, barren sleeps halve, home test −17% wrong. Harm: false hopes with network patterns (1.7 → 19.6). | None. Needs one (fair mix is the lead). |
| Completion-net prior (`Recall::completion`) | **On (D206)** | Broke nothing on 4301-4500 (D171: no mark missed; surprise -3% unclear, barren sleeps +9% unclear). Flipped on Nano's order; measurement on hold (D206). See docs/network § Prior. | A miss in a later measurement becomes a fix card (blend by map confidence). |
| Dreaming (`Recall::dream`, docs/dream) | **On (D216)** | Built off (#110, D214), flipped on Nano's word 2026-12-17 before any judged run; marks pinned in docs/dream, not yet judged (a fresh block needs his OK, next 5501+). Teaches only the completion net; does nothing with it off. | A miss in the later judge run becomes a fix card (D151). Q49: harnesses outside `Setting::mind` dream on one fixed stream. |
| Fair mix (`Recall::fair_mix`) | Not yet | Removes false hopes, but bush sleeps rise (PR #24). | None. Needs one: keep the fair order, recover bush sleeps. |
| Map replay budget (`replay_budget`) | On once PR #102 merges (runtime default only, D204) | Replays −73%, nothing lost (PR #23); judged under old rules. Merge and a fresh seed block wait on Nano's direct OK (D189); 5101-5300 and 5301-5500 are spent. | None. A miss means fix forward (D151). |
| Network replay (`net_replay`) | On from the #1722 flip PR (#107); judged, marks 2 and 3 not met, fix forward (fix merged in PR #104; D201, D203) | Missed the pinned marks (docs/sleep-net): bush sleeps +41% [+29%, +54%] (+48% [+36%, +60%] with the map budget), barren false hopes +1,986% (+1,358%). Barren sleeps −52%. | Fix built in PR #104 (`Recall::net_boost`, `fixed_net()`, D191), marks pinned in docs/net-fix/README.md (D192). Flip is its own PR (D1, D201); judged once on seeds 5301-5500 (spent, run 49014800507), marks in docs/net-fix/README.md (D202, D203): taught -52% met; bush sleeps +15% [+10%, +20%] unclear; barren sleeps +8% [+1%, +15%] unclear; home wrong@100 -0.065 [-0.149, +0.019] met; reported bush meals -1%, barren meals +1%, barren false hopes 3.2 to 4.3 (+8%), raised sleeps +10%. Marks 2 and 3 not met: fix forward, never drop (D151). Merging the flip PR is a separate review from judging authorization (D1). Run 49014800507 (SHA 042c92391df2898d1cf5426cee0e1568400122d3) is never rerun: a rerun reuses its SHA and ref. The fail-closed BLOCK guard covers only new label-triggered runs on corrected revisions. `Recall::fixed_net()` is the canonical treatment, equal to `Recall::default()`; `all_entries()` is the reference. Bush and barren sleep marks not established. |
| Stiffness (`hold_stiffness`) | Not in the grid apprentice | All 3 marks met (D34), but it exists only in the facing and retention harness. | #1165 (forgetting with clones), #1185 (clones in grid) |
| Clone learner (hold a fact, #633) | **Yes (flip PR, Nano's card #1722 order 2026-12-11)** | Hippocampus occupant: its forecast is the soft prior (w 0.5, floor 0) for never-sighted squares (D181), `Recall::clone_prior`; set `None` for a plain baseline. Judging runs after the flip as measurement, not permission (D151). Walls first-visit loss after a world change is the known miss (+26%, unclear on spent 101–110); fix forward. | #1185 walls-loss fix, #1164 |
| Look merging (merge 0.5) | No | Code never merged: PR #84 closed unmerged (D154). Judged met on 3301–3500, but the longer life carried it (D152). | #1184 |
| Staged waking (D85) | Off; not in the design | Plumbing only: byte-identical, no behaviour judged. Every region is on from the start (docs/brain § 1, D208), so nothing waits to flip it. | None. |
| Caregiver, mentor, language, trust, peers | Per D44 | Mentor and peer work is parked (D4); needs-only caregiver allowed from day one (D44). Not a defaults question until D4 lifts; D240 lifts it for #1735, #1736, #1738 only. | #531, M4 (#1138) |
| Walls stage, seasons world | n/a | Worlds, not brain pieces; off so existing worlds stay byte-identical (D30). | #1164, #1708 |

## Open cards with a beat-the-baseline gate
Read as of 2026-12-07. Reworded or flagged for Nano; card edits are Nano's
to approve (Mill Board writes are not made from this card).
- **#1185 clones in grid apprentice**: "Judge against the hand-coded apprentice (D28)". Flag: under D151 the hand-coded apprentice is a reference, not a gate; replace with long-run measures (D28's benchmark applies to the D7 concept-stripping track only).
- **#444 curiosity**: "revisit 1/128 is the baseline any new curiosity drive is judged against (D26)". Flag: keep as a reference; gate on adaptation, lasting learning, and no regression on sleeps.
- **#1221 barren structure**: "beats a newborn and a pure patroller". Flag: these are controls, not the quick learner; keep, but a miss means fix.
- **#1194 signals**: "cooperating pairs beat silent pairs". Flag: a control, keep; a miss means fix.
- **#1184, #511, #513, #518, #1187, #1189, #1191, #1193**: baseline wording is "no regression in baseline sleeps" or a ceiling comparison, which D151 keeps. No change.

## Refresh (2026-12-18, main 9c1ff5f)
Read from `Recall::default()` (`fixed_net()` plus map budget 144, completion
net, dreaming) and `Recall::clone_prior`.

| Piece | State now |
|---|---|
| Map replay budget 144 | On (D204) |
| Network replay fix (`net_replay`, `net_boost`) | On (via `fixed_net`) |
| Fair mix | On (via `fixed_net`; the "Off" row above is stale) |
| Clone learner prior | On (card #1722 order) |
| Completion net prior | On (D206) |
| Dreaming | On (D216) |
| Active-memory gate | **Off, and it breaks something.** Preview on spent seeds 101-110, today's defaults, gate on vs off: diary writes -88% and naps -96% (met); bush sleeps +140% [+90%, +203%] and barren sleeps +41% [+15%, +73%] (missed); barren false hopes -73% (met); home wrong@100 +18% unclear. Not a judged verdict (tuning seeds), but the sleeps regression the D73 re-judge found is still there, and fair mix did not fix it. Needs a fix, not a flip. |
| Stiffness | Not in the grid apprentice (#1165, #1796) |
| Look merging | Not built (PR #84 closed, D154) |
| Staged waking | Dropped (D208) |
| Landmarks (`Recall::landmarks`) | **Held off by Nano's call (D188)**: all D168 marks met, but it trades strangers right 537 to 528/600 for changed-home 180 to 189/200. A later flip is a new ask, own PR |
| Warmth learner (docs/fire) | Off, **not judged** (built on spent seeds only, walls-first gate waived for the build, D204); no measured safety yet. Not on a route |
| Caregiver, mentor, language, peers | Parked (D4, D44); #1735, #1736, #1738 allowed by D240 |

Open lead for the gate: fewer naps means fewer consolidations, so the
apprentice reaches zero energy more often (sleeps up while naps fall 96%).
A fix would keep the small diary but still consolidate (e.g. a time-based nap
when the diary is empty of surprises). Needs a Mill Board fix card; no fresh
seeds are spent on it until Nano allocates a block.

## Refresh (2026-12-25, main 25870ce, card #1987)
Read from `Recall::default()` (src/memory.rs), `Apprentice::with_model`
(modulation `Modulation::TUNED`, mushroom `Graft::FELT`). Supersedes the
tables above where they differ.

| Piece | Default now |
|---|---|
| Revisit 1/128, patterns network, neuromod gain, felt mushroom, 24 routes | On (D72, D5, D82, D94/D95) |
| Network replay fix (`fixed_net`: fair mix, boost 1.25, budget 200/64) | On |
| Map replay budget 144 | On (D204) |
| Clone-forecast prior | On |
| Completion-net prior | On (D206); re-judged on 6301-6500, marks met (PR #129) |
| Dreaming | On (D216) |
| Active-memory gate | **Off, breaks sleeps** (bush +140%, barren +41% on 101-110). Fix card #1902 |
| Curiosity | **Off, breaks sleeps** (F +30.6%, W +29.4%, 5901-6100, D230). Fix card #1998 (hunger gate or smaller weight; a new seed block needs Nano's OK) |
| Stiffness | Not in the grid apprentice. Clone learner forgets nothing (#1165, PR #124, 3701-3900), so nothing to switch on there; pattern-net stiffness (#1796/#513, PR #127) tuned, marks not met |
| Look merging | Not built (PR #84 closed, D154) |
| Staged waking | Dropped (D208) |
| Caregiver, mentor, language, peers | Parked (D4, D44) |

The felt mushroom is already on (D94/D95); the "stays off until #1702" line
in card #1987's scope predates that and is stale. Apart from the explicit holds above (gate and curiosity break sleeps; landmarks held
by Nano, D188; warmth unjudged), no piece that breaks nothing is still
off, so this audit flips nothing. Cards #1189
and #1165 are done; their "default change needs Nano's OK" and "fresh
block" wording is superseded by D151/#1722 (measurement, not permission).

## Refresh (2026-12-31, main 4e8a19c, Milestone `MC` & `#1983` audit, D267–D273)
Audit after the six 200-seed judge runs (`D267`–`D272`, PR #167) and `#1736`'s
`M4.2` lesion-sparing fix-forward (`D273`). Flips nothing (`D1`).

| Piece | Default now | Judged status & `D151` flip gate |
|---|---|---|
| `#1187` Concept layer (`src/concepts.rs`, `cap = 80`) | Off (read-only watcher) | **Judged `met` on `6501–6700`** (run `52914931487`, `D268`: `M1a +0.231`, `M1b 177/200 +0.885`, `M2 +0.978`, `M3 200/200`). Second half of `Q88` (clone-belief/map input) open, non-blocking. |
| `#1191` Word layer (`src/words.rs`, `contrast = 1.0`) | Off (read-only links) | **Judged `met` on `6701–6900`** (run `52914941664`, `D269`: `M1`–`M5` all `met`, `4/4` `D147` grounding `200/200`). |
| `#1193` Shared-attention gaze (`src/gaze.rs`) | Off | **Judged `met` on `6901–7100`** (run `52914952804`, `D270`: `M1a`/`M2a +1.000`, misaligned-gaze lifts `+0.458` / `+0.771`, `5/5` `D147 + S_4` `200/200`). |
| `#1735` `Person` + stateless frozen-LLM `talk` (`src/talk.rs`) | Off (`bin talk` harness) | Plumbing + `T1`–`T5` deterministic verification gates passed (`D258`, `D259`; spends 0 fresh seeds). |
| `#1736` E1 behavioural comprehension (`src/e1.rs`, `orient_gain = 1.0`) | Off (`CompanionMind`) | **Judged `missed` on `7101–7300`** (run `52914962302`, `D271`: `M1a`/`M2a +0.998`, `M1b +0.525`, `M2b 200/200`, `M3 +0.538`, `M5a +0.000`, `M5b 200/200` all `met`; `M4` `199/200` on seed `7170`'s coupled `>= 0.80` floor). **`M4.2` fixed forward in `D273`** (`10/10` on spent `101–110`). Optional pre-flip re-judge on `7501–7700` or post-flip measurement (`D151`). |
| `#1738` E3 remembered-food map navigation (`src/e3.rs`, `map_gain = 2.0, word_decay = 0.90`) | Off (`E3Mind`, wraps full `#1187`–`#1736` stack) | **Judged `met` on `7301–7500`** (run `52914974480`, `D272`: `M1 -42.0%`, `M2a -42.0%`, `M2b 200/200`, `M3 -42.3%`, `M4 200/200`, `M5a +0.000`, `M5b 200/200`). |
| `#1983` Clone eligibility trace (`Clones::with_trace`) | Off (`None`; outside `MC`, `M1` walls) | **Judged `unclear` on `5701–5900`** (run `52914987443`, `D267`: Mark 1 `200/200` `met`, Mark 2 `192/200` `+0.960 [+0.930, +0.977]` `unclear` at `bottom >= 0.95`, Mark 3 `+0.000` `held`, Mark 4 `+0.007` `held`). Not in `Hippo`; stays off. |
| `#1737` E2 `Action::Say`, `#1739` E4 tasks, `#1740` M5 transfer | Parked (`D4`, `D240`) | Held in `M6` (`D240` lifted `D4` narrowly for `#1735`, `#1736`, `#1738` only; `src/caregiver.rs` remains needs-only per `D44`). |

### Milestone `MC` integration & default-flip checklist (`D1`, `D15`, `D74`, `D151`, `D239`, `D240`)

1. **Target A — `bin talk` interactive companion integration (`src/talk.rs`, `#1735` + `#1736` + `#1738`):**
   - `TalkSession` currently runs plain `Learner` alongside a passive `(Net, Concepts, Words)` watcher (`orient_gain = 0, map_gain = 0`).
   - Wiring `E3Mind` (`e1::companion_table()`, `orient_gain = 1.0`, `map_gain = 2.0, word_decay = 0.90`, with `#[serde(default)]` transcript header fields so v1 logs replay bit-for-bit) into `TalkSession` makes live `:here <word>` queries drive E1 sight comprehension and E3 remembered-food navigation (`D239`) **without** touching default `Apprentice`, `Setting::default().mind(seed)`, `Table::today()`, `tests/golden.rs`, or `tests/routing.rs` (own PR with Nano's OK, `D1`).
2. **Target B — Core `Apprentice` / `Setting::default().mind(seed)` / `Table::today()` default flip:**
   - **Routing & legacy mentor routes `6..=9` (`D74`–`D76`, `D83`, `D147`, `D260`):** `Table::today()` carries legacy 4-`Cell`-kind mentor routes (`ViewToWords`, `Word`, `WordToModel`, `Meaning`), which `CompanionMind`/`E3Mind` cut (`D260`) so kind-keyed `told`/`lexicon` cannot leak around `Words::zero_all()` (`D147`). Folding grounded `(Net, foveal Concepts, Words, gaze, E1/E3)` into `Apprentice` requires an off-by-default routing plumbing PR first (`D75` pattern) and Nano's `D1` call on replacing legacy routes `6..=9` in `Table::today()` while keeping `tests/routing.rs` mark 3 (`Table::today()` == unrouted `Apprentice`) and isolating `bin/mentor` on an explicit legacy `Table`.
   - **RNG isolation, silent-life `D30` identity & `carry::wipe` (`D30`, `D51`, `D244`, `D245`):** keep `concepts::net` on its own salted `Rng` so `Sim`/`Apprentice`/`Dream`/`Hippo` streams never shift; keep `dir_bonus = None` and `map_bonus = None` on silent steps (zero float arithmetic in `choose`/`utility`); measure per-step `42-32-37` `Net` + `80`-concept compute across long-life bins; and reset `(Net, Concepts, Words)` in `carry::wipe` `Arm::Full` (`D245`).
   - **`D151` / `D15` "breaks nothing" check on spent `1–200` (`D196` precedent):** verify `D15` home-test `wrong@100` upper 90% CI `<= +0.25` and baseline bush/barren `sleeps` and `meals` non-regression on spent `1–200` (re-pinning `tests/golden.rs` on spent `SEED = 101` only if `experiment_episodes`'s mentor episode changes).
   - **`D1` standalone PR & Nano's explicit OK:** every default flip (and any `#1736` pre-flip re-judge on `7501–7700`, `D14`) lands in its own PR with Nano's OK.
