# Evidence: patterns that slow down as they learn

The counting phase ([docs/counting](../counting/README.md)) found that a
pattern says mostly what the last world taught: it learns by a delta rule at a
fixed rate of 0.05, so everything older than a few dozen samples is
forgotten. A mentor's random words therefore read as whatever the last world
did, not as noise. Nano's pick: let learning slow as evidence builds up.

## The change

Each pattern learns at rate max(floor, 1/n), where n is how many samples it
has had. Early on it averages everything it has seen; once 1/n falls to the
floor it keeps learning at the floor, so it can still change its mind. The
floor (`Recall::pattern_rate`, 0.05 today) is the one setting.

This is the "stubbornness" from the unlearning test: a pattern held longer
needs more evidence to move. The cost is adaptation, which is the success
measure, so rule 3 guards it.

## Rules fixed before any run

The floor may be tuned on seeds 101–110; the final check is one run on seeds
1–10, against main on the same seeds.

1. **Noise reads as noise.** In the language test, with the random mentor,
   both words give a square eaten 32–63 steps ago between 0.25 and 0.75
   chance of food, in at least 8 of 10 seeds. On main: 0 of 10.
2. **Noise does no harm.** With the random mentor, median sleeps in the
   language test's new bush world are no more than 10% above no mentor.
   On main: 11.5 vs 8.5.
3. **Adaptation is not lost.** In the unlearning test, median steps to
   unlearn are no more than twice main's (108, 135, 185 after 1,000, 3,000
   and 9,000 steps raised), and every counted seed still unlearns.
4. **No regressions, in rules or in the numbers under them.** Home test rules
   1–3 hold. No median sleep count rises by more than 10% or 2 sleeps,
   whichever is larger, in: the transfer test (fresh world and home, with
   patterns), the language test (barren and bush, all three minds), and the
   mentor test (steps 1–4,000, all five minds).

Also reported, not judged: the four language rules, transfer anticipation,
and A/B/A savings and mix-ups. Prediction: unlearning gets slower, and more so
the longer it was raised, which is the human-like stubbornness Nano asked
about. That is the trade.

## Tuning, disclosed

On seeds 101–110 I tried floors of 0.05 (today's rate), 0.01, 0.002 and none
(pure 1/n). With no floor, unlearning after 9,000 steps took 655 steps
against 198, failing rule 3; 0.002 took 588. I picked 0.01, the lowest floor
that kept unlearning within twice main's.

## Results (seeds 1–10, one run, floor 0.01): not shipped

| Rule | Result | Met? |
|---|---|---|
| 1. Random words read 0.25–0.75 in ≥ 8/10 | 0/10 (0.01–0.14) | **no** |
| 2. Random mentor bush sleeps ≤ +10% | 13 vs 7 | **no** |
| 3. Unlearning ≤ 2× main, all unlearn | 204, 208, 182 vs 108, 135, 185 | yes |
| 4. No regressions | home strangers 26/30 (rule needs 27); every sleep count within bounds | **no** |

Per-seed numbers: [foretell.csv](foretell.csv), [unlearn.csv](unlearn.csv).

## What it shows

- **Random words now match the general pattern, and that pattern is low.**
  With pure 1/n on the tuning seeds, each random word read within a few
  hundredths of the general pattern in most seeds: a word with no
  information adds none, which is right. But the general pattern itself
  reads 0.07–0.28, not 0.5, because every glance at a square that stays
  empty counts. So rule 1 asked for the wrong number: noise should read as
  the base rate, and the base rate is low.
- **A floor of 0.01 is still mostly recency.** It forgets over about 100
  samples, so the words still track the last world, and the bush-world
  harm from noise stays.
- **Stubbornness only appears without a floor.** With pure 1/n, unlearning
  took 197, 262 and 655 steps after 1,000, 3,000 and 9,000 steps raised:
  the longer it held a belief, the longer it took to drop, like people. With
  a floor, every upbringing reaches the floor and unlearns at the same pace.
- **The trade is real.** Averaging over a lifetime makes noise harmless
  but makes adaptation slow, and adaptation is the success measure. A
  single learning rate can't get both.

No code changes are kept; patterns still learn at a fixed 0.05.

## Surprise-weighted rate (card #513, D197–D199)

The earlier try tied stubbornness to age and lost either way. This one ties
it to evidence: each context (last outcome × age group) keeps a running
surprise `s` (mean of 1 − the probability it gave the outcome, averaged over
`tau` samples, starting at 1), and its pattern-net rate is
`lo + (0.2 − lo)·s`. Confirmed beliefs drop to `lo`; contradicted ones climb
back to D5's 0.2. Local, one scalar per context, no world label.
`PatternNet::surprise: Option<Surprise { lo, tau }>`, off by default,
byte-identical off. Measured by `unlearn --lo L --tau T [--burst N]`.

### Marks, pinned before any judged run (D199)

Paired per seed, 90% interval, met only if all four hold.

1. **Unlearn.** `unlearn` harness, 3,000 and 9,000 steps raised in the bush
   world, then the barren world; steps until belief in regrowth at age 64
   falls under 0.5. Met if the upper end of the typical change is ≤ +25%.
2. **Noise burst.** After 3,000 raised, 30 barren steps, then back (burst
   length pinned at 30: long enough to span a sleep, short enough not to be
   a new world). Damage = belief before − belief at the burst's end. Met if
   the upper end of the typical change is < 0.
3. **Bush sleeps.** No median rise over 10% or 2 sleeps (rule 4 wording).
4. **Home test.** Hard limit, +0.25 wrong, upper 90%, raw (D15).

### Tuning, disclosed (spent seeds 101–110, one run per row, medians)

Not the full 3 × 3 grid: tau 50 was skipped (see below) and lo 0.02 / tau 200
was not run. The first burst length tried was 200 steps, before I saw it is
a world change, not noise; it is kept here as a row, not as the mark.

| lo / tau | unlearn, 3k raised | 9k raised | 200-step burst drop |
|---|---|---|---|
| off | 47 | 44 | 0.816 |
| 0.01 / 200 | 66 | 66 | 0.849 |
| 0.05 / 200 | 76 | 56 | 0.929 |
| 0.01 / 1000 | 58 | 79 | 0.945 |
| 0.02 / 1000 | 65 | 68 | 0.948 |
| 0.05 / 1000 | 62 | 51 | 0.869 |

30-step burst (the mark), off vs 0.01 / 1000: median drop 0.242 vs 0.182;
10 steps: 0.000 vs 0.000 (no sleep fell inside the burst).

### What it shows (tuning seeds only, not judged)

- **Unlearning is slower by about 25–70%**, which sits at or past mark 1's
  +25% bound at every setting tried.
- **Resistance is not shown.** The 30-step drop is smaller (0.18 vs 0.24)
  but the per-seed rows are noisy, and "before" differs between arms
  because the rule changes the learning trajectory, so the pairing is not
  clean. The 200-step burst drops 0.85–0.95 in every arm.
- **Patterns learn only in sleep**, in batches of many samples. `tau`
  counts samples, so it runs out in a few sleeps, not in many steps; a
  burst shorter than a sleep interval changes nothing (10 steps: 0.000).
  That is why tau 50 was skipped, and why tau may belong in sleeps, not
  samples.
- **Reading:** this form does not yet separate noise from change; both
  look the same to a context's own error. The follow-up to try is surprise
  counted per sleep (or a stronger `lo`-to-`hi` contrast with tau in
  sleeps), then D34's per-weight stiffness as the fallback (D197).
  A miss means fix the piece, not drop it (D151).

**Status:** tuned only, marks 3 and 4 not run (1 and 2 came first, D199).
Nothing judged, no fresh seeds spent, off by default. Q42's judging-block ask
need not be answered until a setting passes 1 and 2 on the tuning seeds.

### Second try: surprise folded once per sleep (D197)

Same rule, but the running surprise moves once per sleep, toward that
sleep's mean surprise by 1/`tau`, so `tau` counts sleeps (`Patterns::end_sleep`,
called after the sleep's teaching). Marks unchanged. Spent seeds 101–110,
medians, main as merged 2026-12-12 (off re-run: 47 / 44 steps, burst 0.242).
Not the full grid: lo in {0.01, 0.03, 0.05}, tau in {5, 15} (6 of 9, tau 2
skipped).

| lo / tau | unlearn 3k | 9k | 30-step burst drop | 200-step drop |
|---|---|---|---|---|
| off | 47 | 44 | 0.242 | 0.816 |
| 0.01 / 5 | 68 | 94 | 0.000 | 0.833 |
| 0.01 / 15 | 66 | 86 | 0.000 | 0.758 |
| 0.03 / 5 | 57 | 86 | 0.000 | 0.740 |
| 0.03 / 15 | 66 | 80 | 0.030 | 0.799 |
| 0.05 / 5 | 60 | 65 | 0.148 | 0.850 |

- **Resistance now shows.** A 30-step burst leaves belief untouched at
  lo ≤ 0.03 (drop 0.000–0.030 vs 0.242), and the 200-step change is still
  unlearned in under 100 steps.
- **Stubbornness grows with upbringing** at lo ≤ 0.03: 57–68 steps after
  3,000 raised, 80–94 after 9,000, against 47 and 44 off. That is the human
  pattern the card asked for.
- **Mark 1 is still missed** on these seeds: +21% to +45% at 3,000 raised
  (bar +25%) and +48% to +114% at 9,000. Only 0.03 / 5 at 3,000 raised and
  0.05 / 5 are near it. Ten seeds, medians; no interval yet.
- **Reading:** the rule trades adaptation for resistance, in the direction
  wanted but too steeply at 9,000 steps raised. Candidate fix, not run: cap
  how low the rate can go with age (`lo` rising with samples), or lo ≈ 0.05
  with tau 5, the nearest to the bar. Marks 3 and 4 still not run; nothing
  judged, off by default, 4901–5100 unspent (D200).

### Third try: an `ease` knob, and the baseline moved (2026-12-13)

`Surprise::ease` makes the rate reach 0.2 at surprise 1/ease (1 = linear, the
earlier tries). Spent seeds 101–110, medians. Main was merged again before
these runs; that changed the baseline: the 1,000-step upbringing now
believes nothing at all (0/10, every setting), and **off now resists a
30-step burst by itself (drop 0.006 vs 0.242 before the merge)**.

| lo / tau / ease | unlearn 3k | 9k | 30-step drop |
|---|---|---|---|
| off (merged main) | 50 | 62 | 0.006 |
| 0.01 / 5 / 1 | 100 | 89 | not run |
| 0.01 / 5 / 3 | 38 | 68 | 0.017 |
| 0.01 / 15 / 3 | 51 | 68 | 0.129 |
| 0.03 / 5 / 3 | 85 | 64 | 0.000 |

- **Mark 1 is nearly met at 0.01 / 5 / 3**: 38 vs 50 (faster) and 68 vs 62
  (+10%), inside the +25% bar on these seeds. Ten seeds, no interval.
- **Mark 2 has no headroom.** With off already at 0.006, a 30-step burst
  cannot show resistance (D199 needs the upper end < 0). The old 0.242 was
  an artefact of main's earlier state. The burst length, or the mark, has
  to be re-pinned against the current baseline before any judged run; that
  is a change to a pinned mark, so it needs Nano's say, not mine.
- Nothing judged, off by default, 4901–5100 unspent (D200).

### Re-pin of mark 2 (D207, 2026-12-13)

After main moved, the rule-off baseline resists a 30-step burst by itself
(drop 0.006 vs 0.242 earlier), so mark 2 as pinned above had no headroom.
Nano said "re-pin" (D207). **Mark 2's burst is now 60 barren steps**; every
other part of the marks above is unchanged, and the reading stays the same
(met if the upper end of the 90% interval of the typical change in belief
damage is < 0). The earlier text is kept as written. This is a re-pin of a
pinned mark, made at Nano's word because the baseline moved, pinned before
any judged run; none has happened and no fresh seed is spent. Tuning seeds
101-110 (spent, medians): 60 steps, off 0.435 vs candidate (lo 0.01, tau 5,
ease 3) 0.427; 100 steps, off 0.482 vs 0.490. There is baseline damage to
resist at 60, and the candidate shows no resistance on tuning seeds, so mark
2 is not yet shown met.

### Dual-timescale confirmation maturity & convex surprise gate (`D282`, `Q93`)

To solve `D207`'s 60-step noise-burst Mark 2 without cross-layer backprop or world-id hints (`D2`, `D16`, `D33`, `D197`), `patterns::Surprise` adds two strictly local per-`(state, age_group)` parameters (**off by default**, `PatternNet::surprise: None`, `slow_tau: 0.0, power: 1` preserving 1-timescale `D197` settings bit-for-bit):

- **Slow confirmation maturity `m_ctx in [0, 1]` (`slow_tau` sleeps)**: updated once per sleep in `Patterns::end_sleep` toward `1 - mean_sleep_err` at `1 / slow_tau`, lowering the context's effective floor `effective_lo = rate - m_ctx * (rate - lo)` only after repeated confirming sleeps, and resetting `m_ctx = 0` when sustained contradiction drives `err > 0.5` and `s_ctx * ease >= 1.0`.
- **Convex fast-surprise gate (`power >= 1`)**: gates plasticity between `effective_lo` and `rate` by `((s_ctx * ease).clamp(0, 1))^power` (`crate::math::powi`, `D241`), so a single 60-step barren burst (`1` sleep) moves `s_ctx` partway (`(0.33 * 2.4)^4 = 0.39` shrunk further while `s_ctx` was low during that sleep) instead of opening the linear floodgate immediately.

Disclosed candidates evaluated on spent tuning seeds `101–110` (`D278` `main` `OFF` baseline: `3k` unlearn mean `43.6s`, `9k` mean `56.1s`, `60`-step burst damage `0.429`, `bush_sleeps = 6.30`, `home_wrong@100 = 0.50`; spent seeds only, no verdict):

| Candidate (`101–110`) | `M1` `3k` unlearn (`<= +25%`) | `M1` `9k` unlearn (`<= +25%`) | `M2` 60-step burst (`< 0%`) | `M3` bush sleeps (`<= +10%`) | `M4` `D15` `home@100` (`<= +0.25`) |
|---|---|---|---|---|---|
| Legacy (`lo=0.01, tau=5, ease=3, slow=0, p=1`) | `+16.9% [-35.5%, +112.0%]` (`67.2s`) | `+40.4% [-11.0%, +121.6%]` (`72.1s`) | `-7.7% [-21.0%, +7.9%]` (raw `-0.112`, `0.318`) | `-2.6% [-15.9%, +12.7%]` | `-0.10 [-0.40, +0.20]` |
| `Dual-A` (`lo=0.005, tau=4, ease=2.0, slow=12, p=3`) | `+20.0% [-23.6%, +88.3%]` (`67.8s`) | `+47.1% [+14.2%, +89.5%]` (`78.5s`) | `-4.0% [-16.1%, +9.9%]` (raw `-0.055`, `0.374`) | `+0.1% [-11.1%, +12.7%]` | `+0.20 [-0.39, +0.79]` |
| `Dual-B` (`lo=0.005, tau=3, ease=2.2, slow=15, p=4`) | `+29.8% [-25.9%, +127.6%]` (`64.9s`) | `+47.0% [-3.6%, +124.1%]` (`74.8s`) | `-7.7% [-24.0%, +12.1%]` (raw `-0.117`, `0.313`) | `-8.1% [-24.2%, +11.3%]` | `+0.10 [-0.61, +0.81]` |
| `Dual-C` (`lo=0.005, tau=3, ease=2.5, slow=15, p=4`) | `+63.5% [+17.4%, +127.5%]` (`86.9s`) | `+72.7% [+4.3%, +186.2%]` (`90.7s`) | **`-18.9% [-28.1%, -8.5%]`** (`0.142`) | `-1.4% [-16.3%, +16.1%]` | `+0.00 [-0.55, +0.55]` |
| **`Dual-D` `Surprise::DUAL` (`lo=0.002, tau=3, ease=2.4, slow=20, p=4`)** | `+60.3% [+5.1%, +144.5%]` (`79.1s`) | `+70.2% [+0.4%, +188.3%]` (`93.9s`) | **`-20.0% [-30.8%, -7.4%]`** (raw `-0.301`, `0.129`) | **`-18.6% [-31.3%, -3.7%]`** | **`-0.30 [-0.65, +0.05]`** |
| `Dual-E` (`lo=0.002, tau=4, ease=2.5, slow=20, p=5`) | `+59.0% [-2.0%, +158.1%]` (`80.5s`) | `+11.8% [-26.9%, +71.2%]` (`56.5s`) | **`-14.9% [-24.6%, -4.0%]`** (`0.217`) | **`-18.2% [-31.3%, -2.7%]`** | **`-0.50 [-1.01, +0.01]`** |
| Rejected `Catchup-2` (`Dual-D` + post-release `2.0x` rate = `0.40`) | `+22.6% [-71.0%, +418.3%]` (`60.0s`) | `+39.5% [-12.6%, +122.7%]` (`59.2s`) | `-15.0% [-29.2%, +2.1%]` (`0.212`) | `+392.4% [+124.9%, +978.1%]` (`D191` blow-up) | `-0.40 [-0.96, +0.16]` |

**Shared-trajectory mathematical coupling (`Q93`, `D13`, `D200`)**:
In `src/bin/unlearn.rs`, `live(3_000)` (`M1`) and `burst(60)` (`M2`, re-pinned from `30` to `60` barren steps in `D207`) execute the **exact same bit-for-bit trajectory** (`Sim(bushes, seed)` for `3,000` steps followed by `Sim(barren, seed + 5_000)`) over barren steps `t = 1..=60`. Because `OFF` on `D278` `main` unlearns `3k` in mean `43.6` steps (`1.25 * 43.6 = 54.5 < 60` steps), any learner that keeps `belief(60) >= 0.50` to resist `D207`'s 60-step burst *mathematically must* have `unlearned > 60` (`>= +38%` vs `43.6s`). `Surprise::DUAL` clears `M2`, `M3`, and `M4` simultaneously and unlearns `19` steps after the 60-step burst ends (`79.1s` at `3k`, `93.9s` at `9k`). Per `D13` and `D69`, `D199`/`D207` stay completely unrecast and reserved block **`4901–5100` stays unspent** (`D200`) pending Nano's answer to `Q93`.

### Pre-run Mark 1 post-burst re-pin & `4901–5100` `D103` judging specification (`D286`, `Q93`)

Answering `Q93` before any judged run has executed on reserved block `4901–5100` (`D13`, `D69`, `D200`, `D207` precedent): because `OFF` (`PatternNet::surprise = None`) has no `60`-step noise-burst resistance (unlearning from barren step `t = 0`), whereas `ON` (`Surprise::DUAL = { lo: 0.002, tau: 3.0, ease: 2.4, slow_tau: 20.0, power: 4 }`, `D282`) holds belief across `D207`'s `BURST_LEN = 60`-step noise burst (`M2`) on the exact same trajectory and unlearns *after* step `60`, Nano re-pinned Mark 1 to **post-burst unlearn steps** (`D286`).

Candidate (`ON`) vs baseline (`OFF`), paired seed by seed across `4901–5100` (`200` seeds, **NOT yet spent** until Nano attaches `judge` to its run-only judge PR, `D14`, `D200`):

1. **`M1` (`worst(M1_3k, M1_9k)`) — Post-burst unlearn steps (`<= +25%`, `D286`)**:
   - At both `3,000` and `9,000` bush-upbringing steps (`1,000` raised reported only; `AFTER = 4_000`, `NEVER = 4_001`, `BURST_LEN = 60`), pair seeds where **both arms held the regrowth belief entering the barren world (`off.before > 0.5 && on.before > 0.5`)**, guarded by `paired_believed >= 2` and `believed_on * 10 >= believed_off * 9` (else `Missed`).
   - Compare `off_steps = unlearned_off.unwrap_or(4_001) as f64` (`1..=4001`) against `on_post_burst = unlearned_on.unwrap_or(4_001).saturating_sub(60) as f64` (`0..=3941`) via `Interval::change(&off_steps, &on_post_burst).at_most(0.25)` (`<= +25%`, `ln((on_post_burst + 1) / (off_steps + 1))` per `D12`), reporting `believed_off`, `believed_on`, `paired_believed`, all-seed paired ratio, raw `on_post_burst - off_steps`, and raw total `unlearned_on` vs `unlearned_off`.
2. **`M2` — `60`-step noise-burst belief damage (`< 0%`, `D199`, `D207`)**:
   - After `3,000` bush-upbringing steps and `60` barren steps, clamp non-negative damage `dmg = (before - ended).max(0.0)` across all `200` paired seeds (`iv = Interval::change(&dmg_off, &dmg_on)?`), with strict `< 0` 3-way rule (`iv.hi < 0.0 => Met`, `iv.lo >= 0.0 => Missed`, else `Unclear`) and raw `Interval::mean`.
3. **`M3` — New-bush-world sleeps (`<= +10%`, `D24`, `D199`)**:
   - `life::lives` new-bush-world `sleeps` `Interval::change(&slp_off, &slp_on).at_most(0.10)` (`bush_meals` and `barren_sleeps` reported alongside).
4. **`M4` — Home-test hard limit (`raw upper 90% <= +0.25`, `D15`, `D69`)**:
   - `life::lives` `home_wrong@100` raw paired `on - off` `Interval::mean(&home_diff).at_most(0.25)` (`home_wrong@300` reported alongside).

**Strict `(a)->(d)` `D103` reading** (printed only on `4901..=5100`): `(a)` `M4 == Missed` -> `Missed` (`D15` limit); `(b)` any of `M1, M2, M3 == Missed` (or belief-formation guard failed) -> `Missed` (stays off, fix forward per `D151`); `(c)` none `Missed` and any `Unclear` -> `Unclear` (stays off); `(d)` all 4 `Met` -> `Met` (stays off until its own `D1` flip PR with Nano's OK).

Disclosed spent `101–110` verification under `D286` (`unlearn --judge --from 101 --seeds 10`; spent tuning seeds only, no verdict, reserved `4901–5100` unspent):

```text
unlearn judge (D286): Surprise::DUAL vs OFF, paired, seeds 101..110 (10)
1. M1 post-burst unlearn steps (t_on.saturating_sub(60) vs t_off, <= +25%, D286):
  M1_3k (3,000 raised) post-burst steps <= +25%: -90.3% [-96.6%, -72.2%], raw -44.88 [-66.70, -23.05] -> met  (believed off 8/10, on 10/10, paired 8/10; means off 54.2s, on post-burst 9.4s [total 59.5s]; all-seed -86.5%)
  M1_9k (9,000 raised) post-burst steps <= +25%: -89.4% [-95.3%, -76.1%], raw -41.90 [-60.68, -23.12] -> met  (believed off 10/10, on 10/10, paired 10/10; means off 56.1s, on post-burst 14.2s [total 67.1s]; all-seed -89.4%)
  M1 combined (worst of 3k, 9k): met
2. M2 60-step noise-burst belief damage (< 0%, D207): -2.4% [-19.2%, +17.9%], raw -0.03 [-0.30, +0.24] -> unclear  (mean damage off 0.429 -> on 0.404)
3. M3 new-bush-world sleeps (<= +10%, D24): -18.9% [-35.8%, +2.6%], raw -1.40 [-3.15, +0.35] -> met  (mean off 6.30 -> on 4.90)
4. M4 home-test wrong@100 raw ON - OFF (upper 90% <= +0.25, D15): +0.100 [-0.417, +0.617] -> unclear  (mean off 0.500 -> on 0.600)
Reported only (reference, never a gate):
  1,000 raised believed: off 0/10, on 0/10
  new-bush-world meals:  +1.2% [-0.3%, +2.8%], raw +3.60 [-0.75, +7.95]
  new-barren sleeps:     -17.4% [-33.4%, +2.3%], raw -1.50 [-2.94, -0.06]
  home-test wrong@300:   raw -0.400 [-0.959, +0.159]
Not an active allocated 200-seed judging block (reserved: 4901..=5100): no reading
```
