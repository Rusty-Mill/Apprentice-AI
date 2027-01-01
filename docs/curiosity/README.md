# Curiosity as learning progress (card #444)

Design D164 (rescope) and D165 (smallest form); open question Q37 (does a
never-seen block need an exploration bonus beyond staleness). Off by default;
with it off every output is byte-identical (D30; checked: `staged_grid`
stdout and CSVs, main 173e7da vs this branch). A default change is its own
PR with Nano's OK (D1, D151). Nothing here is judged on fresh seeds.

## What is built

- `src/curiosity.rs`: `Progression`. The apprentice's own dead-reckoned frame
  is cut into square blocks (default 4 x 4, no world id, D16). Each viewed
  square's prediction error is charged to *that square's* block and read
  through `staging::Progress` against a base-rate control (what a predictor
  that ignores the square would say: running kind frequencies, +1 smoothing).
  A noise block normalises to about 1 and shows no fall. **Gain** = the fall
  in normalised error between the last two windows, floored at 0
  (`Progress::gain`, read-only; `record` untouched). Per-block windows are 40
  observations, checked every 10.
- `Apprentice::curious(Curiosity)`: the planner's novelty becomes
  `weight * gain(block of target) * (1 - hunger) + staleness`. The entropy
  term is replaced, not added to (it is what keeps noise attractive). The
  gate is the existing `hunger` (0 at or above setpoint 80), so there is no
  new threshold; the one new weight is `Curiosity::weight` (default 5).
- `WorldModel::observe_with` reports each square's error; `observe` is
  unchanged in value and order.
- `bin curiosity`: bush lives with and without progress curiosity, then again
  with a noise fixture (every sensing in one block replaced by a random
  one; the fixture lives in the bin, not in `sim::Config`).
- The neuromod reward tie (#1597) is a later PR under the same card (D165).

## Marks (pinned before any judging run, D13)

Hard, deterministic, in the test suite:
1. Prefers a block it is learning to a noise block (`progress_curiosity_prefers_learnable_to_noise`).
2. Leaves a mastered block: its utility falls to an unseen block's
   (`progress_curiosity_leaves_a_mastered_region`).
3. Switches to food as hunger rises: at hunger 0 the learning block beats
   known food, at hunger 1 food beats it (`hunger_switches_progress_curiosity_to_food`).
4. Off by default and byte-identical when off.

Reported against the revisit-1/128 default as a reference, never a gate
(D151, CLAUDE.md): bush sleeps and meals; steps in the noise block. For the
later judging card, on fresh seeds only with Nano's OK: adapting to a
changed world and not forgetting (docs/changing-world), and the D15 home
test as a hard limit on any default flip (+0.25 wrong, upper 90%, raw).

## Tuning (disclosed; spent seeds 101-110, 3,000 bush steps, reported only)

Weight is the only knob tuned; block 4 and windows 40/10 are first guesses.
Pick rule: the smallest weight tried that does not cost meals more than it
saves noise visits. Means over 10 seeds, reference/progress:

| weight | sleeps | meals | steps in noise block | in its twin block |
|---|---|---|---|---|
| 5 | 11.3 / 12.0 | 192.3 / 190.1 | 595 / 529 (-11%) | 254 / 230 (-9%) |
| 15 | 11.3 / 16.6 | 192.3 / 182.6 | 595 / 505 | 254 / 225 |
| 40 | 11.3 / 19.1 | 192.3 / 177.6 | 595 / 491 | 254 / 239 |

(Rerun after Codex's review of the first push: the control is now each
block's own sighting counts, so sightings elsewhere cannot fake progress;
regression test `sightings_elsewhere_do_not_make_a_stationary_block_look_like_learning`.)

The noise block is the reference's most visited block (not the start's), its
twin the second most. **Weight 5 is kept.** More weight costs more sleeps and meals
and avoids noise only a little better.

## Reading, honestly

On spent seeds the drive avoids the noise block only modestly (-11% of steps,
-9% in the twin too: the drive is not yet noise-specific here) and
costs about 0.7 sleeps and 2.2 meals per 3,000 steps against the revisit
reference. Mark 1 holds at the unit level (the planner's choice); in a real
run the noise block is also visited for staleness and on the way elsewhere.
This is a reference for a fix, not a verdict (D151): the likely levers are
block size, windows, and Q37 (an exploration bonus for never-seen blocks).

## Judging (card #444, pinned before the run, D13)

Candidate: `Curiosity::default()` (weight 5, block 4, windows 40/10) as built
in PR #93, nothing recast. R = the same mind without it
(`Setting::from(Recall::default())`, felt mushroom on as default), C = R plus
`Apprentice::curious`. Paired seed by seed, D12 (geometric mean of (x+1)/(b+1),
90% interval, raw difference beside each %), 200 fresh seeds **5901-6100**
judged once by `bin curiosity_judge` (8 shards of 25, label `judge`).

Lives per seed: the changing-world lives of docs/changing-world (20,000 bush
steps, then F = all food moves or W = half the walls move, then 10,000
steps) and the noise fixture of `bin curiosity` (3,000 bush steps, the
reference's busiest block replaced by random sensings, its second busiest as
the twin). Eight marks, none a headline, mutually exclusive by construction:

1. F steps to adapt <= +10%.
2. F sleeps in steps 1-2,000 <= +10%.
3. F meals in steps 1-2,000 >= -10%.
4. F sleeps in steps 8,001-10,000 <= +10% (the long-term cost).
5. W steps to adapt <= +10%.
6. W sleeps in steps 1-2,000 <= +10%.
7. Steps in the noise block <= -10% (the drive is not drawn to noise).
8. Steps in its twin block <= +10% (the avoidance is specific to the noise).

Met = the whole 90% interval clears the bar; missed = it all falls short;
else unclear. Reported, never a gate (D151): bush sleeps and meals over 3,000
steps, as raw and %.

**Reading**: all eight met -> a default flip may be offered, in its own PR
with Nano's OK and the D15 home test (hard limit, not run here). Any missed
or unclear -> stays off; the miss names the piece to fix (D151: block size and
windows for 7/8, Q37 for a never-seen block, weight for 1-6), then a new card
and a new block. Nothing is dropped.

**Tuning disclosure** (spent seeds 101-110, 3,000 bush steps, means R/C of
sleeps, meals, noise-block steps, twin steps): the PR #93 default
12.6/14.0, 190.6/186.9, 635.7/477.2, 406.1/465.9. Tried and not adopted:
window 20 (14.8, 185.7, 572.4, 329.4); window 80 (13.5, 188.0, 539.6,
405.8); block 2 (23.9, 168.4, 348.8, 518.5); block 8 (14.6, 185.9, 543.7,
477.5). Window 80 looks the most noise-specific (noise -15%, twin 0%) but
its gain is within what 10 seeds can show, so the default stays and
candidate selection is not made on 10 seeds. `bin curiosity` gained
`--block/--window/--check` for this; the fixture moved to `src/noise.rs`.

## Results (2026-12-24, judge run 51513717479, PR #126 head e422a4c, seeds 5901-6100 SPENT)

200 of 200 seeds, 8 shards, report job green. Offline re-check: the shard
artifacts merged by hand give a byte-identical report; 400 rows = 200 seeds x 2
arms exactly, no duplicate or missing row. After Codex's P2 the merge also
rejects a repeated seed-arm row within a file (test
`a_duplicated_seed_arm_row_fails_closed`); the frozen run is unchanged.

| mark | C vs R (typical change, 90%) | raw C - R | verdict |
|---|---|---|---|
| 1. F steps to adapt <= +10% | +6.8% [-0.0, +14.1] | +17.41 [-15.24, +50.07] | unclear |
| 2. F sleeps 1-2,000 <= +10% | +30.6% [+22.2, +39.5] | +1.09 [+0.78, +1.40] | **missed** |
| 3. F meals 1-2,000 >= -10% | -1.5% [-2.0, -1.1] | -2.16 [-2.81, -1.51] | met |
| 4. F sleeps 8,001-10,000 <= +10% | +5.5% [-1.2, +12.7] | +0.23 [+0.01, +0.44] | unclear |
| 5. W steps to adapt <= +10% | -11.4% [-22.2, +0.9] | -433.43 [-806.07, -60.79] | met |
| 6. W sleeps 1-2,000 <= +10% | +29.4% [+16.5, +43.6] | +0.77 [-0.05, +1.58] | **missed** |
| 7. noise-block steps <= -10% | -14.6% [-22.1, -6.5] | -192.35 [-227.65, -157.05] | unclear |
| 8. twin-block steps <= +10% | +9.8% [+1.6, +18.7] | -4.33 [-23.29, +14.64] | unclear |

Reported only: bush sleeps (3,000 steps) +16.4% [+13.3, +19.5], raw +2.31;
bush meals -2.8% [-3.2, -2.5], raw -5.35.

**Reading (pinned): a mark missed -> stays off; fix the piece (D151).**
Not dropped, nothing flipped. What the numbers say: curiosity does not hurt
adapting (marks 3, 5 met, 1 and 4 unclear at the +10% edge) and does draw
away from noise (-14.6%, raw -192 steps, but the interval's upper end sits at
-6.5%, short of -10%). Its cost is sleeps: about +1 per 2,000 steps right
after a change and +2.3 per 3,000 bush steps, because exploring spends
energy while hungry-ish. The lever is the hunger gate (`1 - hunger`) or a
smaller weight, then a new card and a new block (needs Nano's OK).

## Seeds

#444's judging block **5901-6100 is spent**. Next fresh from this card:
none allocated. #1189 (PR #92) holds 4301-4500.

## Post-`D230` hunger-gated fix on spent `101–110` (card #1998, `D283`)

`D230` (`5901–6100`, **SPENT**) showed learning-progress curiosity cleared adaptation (`M3` `F` meals `-1.5%` *met*, `M5` `W` steps `-11.4%` *met*) and pulled away from noise (`-14.6%`), while missing solely on immediate post-change sleeps (`M2` `F` sleeps `+30.6%`, `M6` `W` sleeps `+29.4%`) because linear `1 - hunger` at `weight = 5.0` kept exploring while moderately hungry (`hunger = 0.4..0.7`).

`Curiosity` adds strictly local `hunger_power: i32` (`1` in `Curiosity::default()` so historical `D165`/`D230` behaviour stays bit-for-bit identical; `Curiosity::TUNED = { weight: 3.0, block: 4, window: 40, check: 10, hunger_power: 4 }`), scaling `c.bonus(at)` in `Apprentice::novelty` by `(1 - hunger)^hunger_power` (`crate::math::powi`, `D241`). All 4 deterministic unit marks hold unchanged (`(1 - 0)^4 = 1` at `hunger = 0`, `(1 - 1)^4 = 0` at `hunger = 1`, `0` gain on noise and mastered blocks), and `src/bin/curiosity_judge.rs` locks spent `5901..=6100` in fail-closed `SPENT_BLOCKS` (`D14`, `D225`).

Disclosed `3,000`-step bush + noise grid on spent seeds `101–110` (spent seeds only, no verdict):

| Candidate (`101–110`, `3,000` bush steps) | `bush_sleeps` (reported) | `bush_meals` (reported) | `M7` noise steps (`<= -10%`) | `M8` twin steps (`<= +10%`) |
|---|---|---|---|---|
| `D230` `Curiosity::default()` (`w = 5.0, p = 1, win = 40`) | `+10.2% [-2.0%, +24.0%]` | `-2.3%` | `-1.4% [-44.0%, +73.6%]` | `+15.9% [-26.7%, +83.3%]` |
| `Grid-1` (`w = 3.0, p = 3, win = 40`) | `+2.9% [-6.8%, +13.7%]` | `-1.0%` | `-2.2% [-33.2%, +43.2%]` | `+10.7% [-10.3%, +36.5%]` |
| **`Grid-2` `Curiosity::TUNED` (`w = 3.0, p = 4, win = 40`)** | **`+8.0% [-2.4%, +19.5%]`** | **`-1.5%`** | **`-42.4% [-68.7%, +5.9%]`** | **`-2.7% [-13.2%, +8.9%]`** |
| `Grid-3` (`w = 4.0, p = 4, win = 80`) | `-1.3% [-14.4%, +13.8%]` | `-0.5%` | `-10.9% [-33.5%, +19.3%]` | `+11.5% [-15.4%, +47.0%]` |
| `Grid-4` (`w = 2.5, p = 4, win = 80`) | `-0.8% [-11.3%, +11.0%]` | `-1.1%` | `+12.6% [-25.0%, +69.2%]` | `+16.9% [-15.3%, +61.2%]` |

Full `20,000 + 10,000` `Change::Food` and `Change::Walls` adaptation suite (`Marks 1–6`, unrecast `D229` bars) on spent seeds `101–110`:

| Candidate (`101–110`, `20k + 10k`) | `M1` `F` adapt (`<= +10%`) | `M2` `F` sleeps 1–2k (`<= +10%`) | `M3` `F` meals 1–2k (`>= -10%`) | `M4` `F` sleeps 8k–10k (`<= +10%`) | `M5` `W` adapt (`<= +10%`) | `M6` `W` sleeps 1–2k (`<= +10%`) |
|---|---|---|---|---|---|---|
| **`Curiosity::TUNED` (`w = 3.0, p = 4, win = 40`)** | `+18.5% [-10.1%, +56.0%]` | **`+0.9% [-19.6%, +26.6%]`** | **`+0.3% [-1.1%, +1.7%]`** | **`-15.4% [-27.3%, -1.6%]`** | **`-17.2% [-35.0%, +5.5%]`** | **`-26.1% [-50.0%, +9.3%]`** |
| `Grid-3` (`w = 4.0, p = 4, win = 80`) | `-7.0% [-24.3%, +14.2%]` | `+16.2% [-17.7%, +64.1%]` | `-1.2% [-3.3%, +0.9%]` | `+47.0% [-3.5%, +124.0%]` | `-44.9% [-68.1%, -4.8%]` | `-39.2% [-57.5%, -12.9%]` |

`Curiosity::TUNED` stays **off by default** (`Apprentice.curious: None`, `D1`, `D30`), with `D229`'s 8 pinned marks unrecast (`D13`) and fresh judging block **`7901–8100`** (`200` seeds, **NOT yet spent** until Nano attaches `judge` to its run-only judge PR, `D14`) allocated under `D285` (`.github/judge/curiosity-tuned-{run,report}.sh`, `BLOCKS = &[(7901..=8100, Curiosity::TUNED)]` in `src/bin/curiosity_judge.rs`).
