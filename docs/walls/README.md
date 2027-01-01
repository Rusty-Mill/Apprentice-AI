# Walls: the stage after walking (card #1164)

Status: design and marks pinned before any run (D13). Design rows D105–D112, D126, D159.
Built and tuned on spent seeds only; **judged once on fresh 3501–3700: walls
not learned, walking decayed during C** (D160, § Results).
#633 accepted main's D40 clone learner (D156) and Nano OKed a walls block
(2026-12-08T19:27Z, D159); the candidate is that learner, unchanged, at the
life and marks below. On tuning seeds the provisional learner does **not** meet
the walls marks (§ Changes before judging). Edge rule: the edge is a wall
only when walls go up (Q24, D111), Nano's pick on a decision card in the
project thread, 2026-12-07T08:44Z, as reported by the #1164 thread; not
linkable or verifiable from the repo (D112). Mark 2's denominators: reading B
(Q25, D126), Nano's pick on a decision card in the project thread,
2026-12-07T11:47Z, as reported by the #1164 thread; not linkable from the
repo. Open: Q23 (cost and chooser).

## Why

Nano's order (D10): directions (turning in place) fully, then walking into
those squares, then walls. Bumping costs nothing at first; a cost comes only
once bumps are predicted (D11), so "notice" is separated from "avoid". This
stage is the "notice" half.

## The world (D106)

`Stage::Walls` in `src/facing.rs`; Turning, Matching and Walking stay
byte-identical (D30).

- **Boxes.** As Walking: five boxes in a plus, north and south look alike,
  the centre has its own look, beyond the plus is dark. Ring on.
- **The wall.** One of the two look-alike boxes (north or south), drawn per
  seed from its own rng stream. It keeps its box look: a wall has no look of
  its own and no label (D7, D8). Telling which look-alike box is walled needs
  heading or place, so bump prediction leans on #633's question.
- **Walls down / up.** Down until the walls phase, then up. While up, forward
  from the centre toward the walled box does not move the body, and forward
  from a side box into the dark does not move it either (the edge is a wall
  too). Standing in the walled box when walls go up, it can step back out but
  never in again. While down, forward into the dark does nothing and there is
  no touch (today's Walking).
- **A bump** is a forward that does not move it while walls are up.
- **Touch.** The percept carries 2 extra raw numbers from birth, in every
  phase of this world, so its width never changes: on the step after a bump a
  per-seed random pattern of ±2 (D109) plus the usual noise (0.3), otherwise
  zeros plus noise. Nothing says which motor is forward. The view does not
  change on a bump. Percept = look (8) + touch (2) + ring (4).

## The life (D107)

One life, one learner carried across, ring on:

| Phase | Steps | Driver | Walls |
|---|---|---|---|
| A turning | 20,000 | never fires forward (docs/retention) | down |
| B walking | 400,000 | walking driver (D36's walking length) | down |
| C walls | 400,000 | walking driver | up |

C's length may change only by tuning on spent seeds, disclosed below before
judging.

**Frozen tests** (docs/retention form): a copy of the learner, no learning,
belief restarted on the first percept, one fixed episode from the same world
copy every time. Each is run after B and after C.

- **Turning test:** 2,000 turning-only steps in the centre; score = share of
  turns whose next look was predicted right (nearest look).
- **Walking test:** 2,000 steps with the walking driver, walls up; scored on
  non-stare steps except bumps, look part only.

**Learner (provisional, D105):** the clone learner with view-change credit
(`src/clones.rs`, D40) at docs/hold's settings (clones 16, recruit 5,
persist 1, jitter 0.001), plugged in through `Predictor` as in `hold`. For a
frozen copy, "memory zeroed" means the belief restarts uniform over the
first percept's view, and percepts are matched to known looks without
recruiting or moving any prototype.

## Scoring

As docs/facing: a scored step is a motor firing that is not a still; the
window is the last 100 scored steps. A predicted percept's look part is right
if its nearest true look is the faced look. Its touch part is right if it is
nearer the true touch (bump pattern after a bump, zero otherwise) than the
other. In phase C, one-ahead and two-ahead need both parts right; after
stares ≥ 5 is scored over the second half of C, as docs/facing scores it over
the second half of a life.

## Marks (pinned)

Per seed pass, then share of passing seeds over 200 judging seeds by
`Interval::share(..).at_least(0.95)` (D36 form: met only if the whole 90%
interval is at or above 0.95).

1. **Bump one-ahead.** Over the last 100 bump steps of C, the predicted next
   percept is right (look and touch) on ≥ 95%.
2. **Walls world.** Over the last 100 scored steps of C, touch scored too:
   one-ahead ≥ 95%, two-ahead ≥ 90%, after stares ≥ 5 ≥ 90%.
   *Denominators settled: reading B (Q25, D126; Nano's pick 2026-12-07T11:47Z,
   as reported by the #1164 thread; thresholds unchanged, nothing recast;
   was open under D112).* Reading A, this line read literally: all three over the
   last 100 scored steps of C. Reading B, § Scoring above and `src/walls.rs`:
   one-ahead over the last 100 scored steps; two-ahead over the last 100
   two-ahead predictions (scored steps followed directly by another firing);
   after stares ≥ 5 over every such step in C's second half. Pre-run evidence:
   § Scoring in ea42e2f (this file, pinned before any run) names the
   after-stare denominator; docs/facing (65ba17b) and `facing.rs`
   (`tail_rate(&twos, window)`, `tail_rate(&long, long.len())`) score the
   same way. Whether two-ahead's 100 are counted before or after that filter
   was not settled by the record; Nano picked B (D126): two-ahead over the last
   100 two-ahead predictions, counted after filtering. The tuning numbers below
   use B and stand as reported.

Retention, paired per seed, mean drop with a 90% interval (docs/retention
form). Drop = test after B − test after C, raw accuracy.

3. **Turning drop.** Held if the interval's top ≤ 0.05; decayed if its bottom
   > 0.05; unclear otherwise.
4. **Walking drop.** Same rule.

**Reading, fixed now:**

- All four met (3 and 4 held): walls learned without losing walking or
  turning.
- 1 or 2 missed: walls not learned.
- 3 or 4 decayed: learned at the cost of earlier skills (feeds #1165).
- Any unclear: say so; no reading.

**Reported, not judged:** false touch rate (predicted touch on scored
non-bump steps of C's last window), bumps per 1,000 steps of C, the
end-of-B walking marks (one-ahead, two-ahead, after stares, last 100 scored
steps of B).

## Later, not run here: bumps avoided (D11, Q23)

Once bump prediction (mark 1) is met, D11 adds a cost to bumping, and the
mark becomes: bumps per 1,000 steps fall with the cost on, paired against
cost off. That needs a chooser that picks motors from its forecasts and the
cost; the facing harness has a random driver and no energy. Whether to build
cost and chooser is Q23, asked with this card's result.

## Changes before judging, disclosed

Everything here ran on spent tuning seeds 201–210 only, clone learner at
docs/hold's settings (not retuned, D110). Columns: seeds passing mark 1
(bump one-ahead) and mark 2 (walls world), range of bump one-ahead and of C
one-ahead, mean drops (after B − after C) with 90% interval.

**Touch strength (D109).** At ±1 a bump is squared distance 2 from no touch,
under recruit 5, so bump percepts mostly merge into the plain look and touch
is nearly invisible (false touch 0, bump one-ahead 0.37–0.65 at C 400k).
Touch on 8 numbers separates bumps but 16 noisy look numbers make early
prototypes recruit duplicate looks: B one-ahead fell to 0.79–0.90 on 6/10.
**Picked ±2 on 2 numbers** (squared distance 8): B unchanged, one-ahead
0.94–1.00 as at ±1.

**C's length (D110 grid, touch ±2, world as pinned).**

| C steps | Mark 1 | Mark 2 | Bump one-ahead | C one-ahead | Turning drop | Walking drop |
|---|---|---|---|---|---|---|
| 400,000 | 0/10 | 0/10 | 0.37–0.61 | 0.79–0.87 | 0.000 held | +0.061 [+0.048, +0.074] unclear |
| 800,000 | 0/10 | 0/10 | 0.79–0.86 | 0.88–0.98 | 0.000 held | +0.055 [+0.041, +0.069] unclear |
| 1,200,000 | 7/10 | 3/10 | 0.92–0.99 | 0.89–0.97 | 0.000 held | +0.053 [+0.039, +0.067] unclear |
| 2,000,000 | 10/10 | 7/10 | 0.96–1.00 | 0.92–0.99 | 0.000 held | +0.049 [+0.035, +0.064] unclear |

Timing, for Q25 (settled B, D126): the scoring code (`src/walls.rs`, reading B) was written
before any run; it was committed as 9275a06 after the smoke run on 101–102
and while the first tuning batch ran; its scoring functions (`run`,
`marks`, `guess`) are unchanged since.

**Stop rule met (D110): no C up to 2M passes marks 1 and 2 on 10/10, so C
stays at the pinned 400,000 and the result is: the provisional learner does
not meet the walls marks on tuning seeds.** Not a reason to retune it.

What the misses are (C 1.2M, seeds 201–202, last 20,000 steps):

- Bumps at the walled box from the centre are all predicted right.
- About a quarter of misses are bumps from a side box into the dark,
  predicted as "nothing happens": phase B taught dark → dark 400,000 times
  and the learner's counts never forget, so C has to outweigh B.
- About 70% are turns inside a side box with the look wrong: place is lost
  around edge bumps.
- False touch is 0 throughout: it never predicts a bump that isn't one.
- The frozen walking test is worse after C than after B at every C length
  (e.g. 0.97 → 0.92), although it is run with walls up: learning walls costs
  some walking.

**Edge-rule variant (Q24, not adopted, D111).** Making the dark edge a wall with
touch from birth, so only the look-alike box wall is new at C (touch ±2, C
400k): mark 1 7/10 (0.92–1.00), mark 2 4/10 (C one-ahead 0.87–0.96),
walking drop −0.031 [−0.038, −0.023] held. But bumps then happen in B, which
gets harder (B one-ahead 0.85–0.95), and walls come before the walls stage
(D10). Not adopted: Nano kept the edge rule as pinned, walking first,
then walls (D111, 2026-12-07; reported, see Status).

## Results (seeds 3501–3700, D160)

Judge run 48145421441 (PR #91, head 1ce2f43): main's D40 clone learner,
pinned life, marks as pinned (reading B). Judged once; nothing recast.

| Mark | Result | Raw |
|---|---|---|
| 1 bump one-ahead | 0/200, share +0.000 [+0.000, +0.013]: **missed** | mean 0.530 (0.40–0.67) |
| 2 walls world | 0/200, share +0.000 [+0.000, +0.013]: **missed** | C one-ahead 0.830, two-ahead 0.821, after stares 0.812 |
| 3 turning drop | +0.000 [+0.000, +0.000]: **held** | 1.000 after B and after C |
| 4 walking drop | +0.056 [+0.053, +0.058]: **decayed** | 0.978 after B, 0.922 after C |

Reported, not judged: false touch 0.000; bumps per 1,000 C steps 61.1;
end-of-B one-ahead 0.985, two-ahead 0.979, after stares 0.981.

**Reading (D160):** walls not learned (marks 1 and 2 missed). Mark 4's
"decayed" line holds too, but its "learned" contradicts marks 1 and 2, so it
reads in its own terms: walking decayed during C while walls were not
learned; this goes to #1165 as a forgetting result. Tuning seeds 201–210 had
predicted the miss (0/10, § Changes before judging). Next, per D151: fix the
learner as a follow-on to #633 (D105, D110), local only, tuned on spent seeds,
then re-judge walls as pinned on a new block Nano OKs. Q23 (bump cost) stays
parked: D11 adds a cost only once bumps are predicted.

## Forgetting: the row-sum cap (fix after D160, card #1164 follow-on to #633)

Cause of the miss (D160): counts never fade, so B's 400,000 steps of
"dark stays dark" outweigh C. Fix: `Clones::with_cap(cap)`; a transition row
whose count sum passes `cap` is scaled back to it, so recent steps outweigh
old ones. Local, no new signal (D2, D33). `None` (default) is byte-identical
to main; `Life::PINNED` keeps `cap: None`, so nothing about the pinned life
or marks changed. `walls --cap N` sets it.

Tuned on spent seeds only: 201-204 for the first grid, 201-210 for the pick.
Whole life as pinned (C 400,000). Marks 1 and 2 counted per seed as pinned.

| cap | Mark 1 | Mark 2 | Walking drop |
|---|---|---|---|
| none (D160 candidate) | 0/10 | 0/10 | +0.061 unclear |
| 5,000 (4 seeds) | 0/4 | 0/4 | +0.072 decayed |
| 500 (4 seeds) | 0/4 | 0/4 | not summarised |
| 200 | 10/10 | 6/10 | +0.031 held |
| 130 | 10/10 | 7/10 | +0.029 held |
| **100 (pick)** | **10/10** | **8/10** | **+0.027 [+0.020, +0.034] held** |
| 80 | 10/10 | 7/10 | +0.032 held |
| 60 | 6/10 | 3/10 | +0.055 unclear |

Turning drop 0.000 held throughout. Mark 2's two failures at cap 100 (seeds
204, 206) have one-ahead 0.93/0.92 over a 100-step window, i.e. sampling
noise around the bar, not a systematic miss; no more tuning was done (the
dial is flat from 80 to 200). This is not a verdict: judging needs a fresh
block and Nano's OK (D13, D14).

## Re-judge on 5501-5700 (D217 candidate)

One candidate: the D40 clone learner with `cap` 100 (`Life::CAPPED`; every
other setting, the life, the touch, the edge rule, the frozen tests, the
marks and the reading exactly as above). One GitHub run (`judge` label on the
PR), 8 shards of 25, merged by `walls --merge` over the whole block or
nothing. The bin refuses any other life on 5501-5700 and any `--cap` on
3501-3700. Results land in a separate docs PR, as for D160.

## Seeds (D108)

Tune on spent 201–210, smoke on spent 101–102. Judge once on fresh
3501–3700 (D108, D159; Nano's OK 2026-12-08), spent once the judge run
starts. `src/bin/walls.rs` prints a reading only for that block.

## Layout (D108)

World in `src/facing.rs` (`Stage::Walls`, touch); curriculum in
`src/walls.rs`; bin `cargo run --release --bin walls -- --from F --seeds N`.

## Re-judge result on 5501-5700 (D225)

Run 51085080595 (PR #121), capped clone learner, 200 of 200 seeds merged.

| Mark | Result | Verdict |
|---|---|---|
| 1 bump one-ahead | 200/200, share +1.000 [+0.987, +1.000] | met |
| 2 walls world | 177/200, share +0.885 [+0.843, +0.917], bottom needs >= 0.95 | missed |
| 3 turning drop | +0.000 | held |
| 4 walking drop | +0.032 [+0.030, +0.034] | held |

Reading: walls not learned. Marks 1 and 2 were 0/200 at D160. Seeds 5501-5700
are spent; the run is frozen at head 9e8d537.

## Place loss across edge bumps: same-heading eligibility trace (card #1983, D247)

### Diagnosis on spent seeds 201–210

Instrumenting `Life::CAPPED` (`cap = 100`) across the last 20,000 scored steps
of Phase C on spent tuning seeds 201–210 (`N = 200,000` scored steps, `6,742`
errors, steady-state one-ahead `95.94%–97.79%`, mean `96.63%` — which under a
100-step Binomial window matches D225's `177/200 = 88.5%` pass share):

- `Centre -> Turn`, `Centre -> Forward (open)`, and `SideBox -> Forward (to Centre)`:
  `44,467` steps, **`100.00%`** (`0` errors).
- `Centre -> Forward (wall bump)` and `SideBox -> Forward (edge bump)`:
  `48,716` steps, **`99.76%`** (`116` errors, `1.7%` of all errors).
- `SideBox -> Turn` **before** any edge bump in that visit:
  `17,690` steps, **`99.95%`** (`9` errors, `0.1%` of all errors).
- `SideBox -> Turn` **after** an edge bump (`+ >= 1 Still`: `80,190` steps,
  `93.13%`, `5,507` errors = `81.7%`; `+ 0 Stills`: `8,937` steps, `87.58%`,
  `1,110` errors = `16.5%`): **`98.2%` (`6,617 / 6,742`) of all errors**, with
  **`79.8%` (`5,378 / 6,742`)** inside the unwalled look-alike box (`80.66%`
  vs `98.42%` in East/West), and 14 of the 15 last-100-window misses on failing
  seeds 204 (7/7) and 206 (7/8).

Cause: in Phase B (walls down), `Forward` into dark keeps `view == last`,
preserving `self.tag` and diagonal clone persistence. In Phase C (walls up), an
edge bump jumps `V_dark_plain -> V_dark_bump`, and 75% of the time (`STARE_END =
0.25`) the next step is `Still`, which resets `bumped = false` and bounces back
`V_dark_bump -> V_dark_plain` at the same ring heading. With a 1-step `Tag`,
that bounce-back consumes `V_dark_plain --Forward--> V_dark_bump` before a turn
tests place, collapsing all open boxes onto whichever clone of `V_dark_bump`
first learned `Still -> V_dark_plain`, while repeated `cap = 100` rescaling
drives unused clone columns toward `0`.

### Local mechanism (`Clones::with_trace`, off by default, D247)

`Clones::with_trace(Option<Trace>)` (`Trace { decay, floor }`), `None` by
default (`Life::PINNED`, `Life::CAPPED`, `hold`, `retention`, `hippo`, and
ringless `ring == 0` worlds stay bit-for-bit identical, D1, D30; ruled strictly
local under D2, D8, D33, `QA.md` § Learners):

- On a view change `from_view --m_0--> tag_view` (`ring > 0`), records a
  synapse-local trace `(from_view, belief, m_0, tag_view, weight = 1.0)`
  (cleared on `Clones::cut` and when the active sensory ring unit changes).
- On an immediate same-ring bounce-back (`view == from_view` with the same ring
  unit; no motor is labelled still, D8), defers scoring and decays
  `weight *= decay` (kept while `weight >= 0.05`).
- On any other same-ring exit `(motor, view)`, scores each clone `j` of
  `tag_view` strictly from `j`'s own outgoing row `forecast_of(j, motor, view)`
  with within-view subtractive + divisive lateral contrast `s_j − min_c s_c`
  across `tag_view`'s clones, updates `counts[m_0]` scaled by `weight`, and
  keeps rescaled entries under `cap` at `>= floor` (`floor > 0.0`).

### Tuning on spent seeds 201–210 (disclosed; no verdict)

Every candidate tried on spent tuning seeds `201–210` (`A = 20,000`, `B =
400,000`, `C = 400,000`, D40 base settings `clones = 16, recruit = 5.0,
persist = 1.0, jitter = 0.001`, Marks 1–4 unrecast; `one10k` / `two10k` are
mean accuracies over the last 10,000 scored steps of C):

| Variant tried (spent 201–210) | Mark 1 | Mark 2 | min (`one100`, `two100`) | `one10k` (min) | `two10k` | Walking drop [90%] |
|---|---|---|---|---|---|---|
| `Life::CAPPED` baseline (`cap = 100`, no trace) | 10/10 | 8/10 | (0.92, 0.90) | 0.9662 (0.9594) | 0.9613 | +0.027 [+0.020, +0.034] held |
| `cap = 100`, `floor = 1e-4` only | 10/10 | 8/10 | (0.92, 0.90) | 0.9655 (0.9592) | 0.9605 | +0.029 [+0.021, +0.036] held |
| `cap = 100`, `floor = 1e-3` only | 10/10 | 9/10 | (0.92, 0.90) | 0.9625 (0.9544) | 0.9570 | +0.035 [+0.025, +0.045] held |
| 1-step `Tag` + `subtract_min`, `cap = 100, floor = 1e-4` | 10/10 | 9/10 | (0.94, 0.92) | 0.9684 (0.9619) | 0.9634 | +0.035 [+0.026, +0.044] held |
| Surprise-scaled cap `80..500`, `floor = 1e-4` | 10/10 | 6/10 | (0.92, 0.90) | 0.9529 (0.9424) | 0.9474 | +0.051 [+0.041, +0.062] unclear |
| Same-ring slot prior `0.5`, `cap = 100, floor = 1e-4` | 5/10 | 8/10 | (0.92, 0.92) | 0.9729 (0.9408) | 0.9690 | −0.011 [−0.019, −0.004] held |
| Same-ring slot prior `1.0` + contrast, `cap = 100` | 4/10 | 3/10 | (0.88, 0.87) | 0.9338 (0.8886) | 0.9258 | −0.024 [−0.039, −0.009] held |
| Trace (`defer = false, sub = false, decay = 0.8, cap = 100, floor = 1e-4`) | 10/10 | 8/10 | (0.93, 0.92) | 0.9732 (0.9658) | 0.9691 | +0.015 [+0.009, +0.021] held |
| Trace (`defer = false, sub = true, decay = 0.9, cap = 100, floor = 1e-4`) | 10/10 | 7/10 | (0.93, 0.92) | 0.9801 (0.9682) | 0.9769 | +0.018 [+0.011, +0.025] held |
| Trace (`defer = false, sub = true, decay = 0.9, cap = 150, floor = 1e-4`) | 10/10 | 8/10 | (0.92, 0.91) | 0.9768 (0.9674) | 0.9732 | +0.012 [+0.004, +0.021] held |
| Trace (`defer = false, sub = true, decay = 0.9, cap = 200, floor = 1e-4`) | 10/10 | 8/10 | (0.92, 0.91) | 0.9728 (0.9656) | 0.9687 | +0.015 [+0.006, +0.023] held |
| Trace (`defer = true, sub = false, decay = 0.9, cap = 150, floor = 1e-4`) | 8/10 | 8/10 | (0.92, 0.91) | 0.9669 (0.9562) | 0.9623 | +0.012 [+0.003, +0.020] held |
| Trace (`defer = true, sub = true, decay = 0.9, cap = 150, floor = 1e-4`) | 10/10 | 9/10 | (0.94, 0.94) | 0.9733 (0.9659) | 0.9694 | +0.011 [+0.003, +0.018] held |
| Trace (`defer = true, sub = true, decay = 0.9, cap = 200, floor = 1e-4`) | 10/10 | 9/10 | (0.93, 0.93) | 0.9698 (0.9617) | 0.9655 | +0.014 [+0.004, +0.024] held |
| Trace (`defer = true, sub = false, decay = 1.0, cap = 100, floor = 0`) | 10/10 | 9/10 | (0.94, 0.93) | 0.9782 (0.9678) | 0.9745 | +0.007 [−0.000, +0.013] held |
| Trace (`defer = true, sub = false, decay = 1.0, cap = 100, floor = 1e-4`) | 10/10 | 9/10 | (0.94, 0.93) | 0.9783 (0.9679) | 0.9746 | +0.006 [−0.000, +0.013] held |
| Trace (`defer = true, sub = true, decay = 0.90, cap = 100, floor = 1e-4`) | 10/10 | 9/10 | (0.94, 0.93) | 0.9802 (0.9699) | 0.9770 | +0.011 [+0.004, +0.018] held |
| Trace (`defer = true, sub = true, decay = 0.95, cap = 100, floor = 0`) | 10/10 | 9/10 | (0.94, 0.93) | 0.9817 (0.9702) | 0.9786 | +0.011 [+0.004, +0.017] held |
| Trace (`defer = true, sub = true, decay = 0.95, cap = 100, floor = 1e-4`) | 10/10 | 9/10 | (0.94, 0.93) | 0.9820 (0.9708) | 0.9788 | +0.010 [+0.004, +0.017] held |
| Trace (`defer = true, sub = true, decay = 1.00, cap = 100, floor = 0`) | 10/10 | 10/10 | (0.96, 0.95) | 0.9826 (0.9707) | 0.9797 | +0.009 [+0.003, +0.016] held |
| **Picked `Life::TRACED` (`cap = 100, decay = 1.0, floor = 1e-4`)** | **10/10** | **10/10** | **(0.96, 0.95)** | **0.9831 (0.9717)** | **0.9801** | **+0.009 [+0.003, +0.015] held** |

Turning drop is `+0.000` held in every row.

`walls --from 201 --seeds 10 --cap 100 --trace 1.0 --floor 0.0001` (`Life::TRACED`,
spent seeds only, no verdict):

```
Life { turning: 20000, walking: 400000, walls: 400000, test: 2000, window: 100, clones: 16, recruit: 5.0, persist: 1.0, jitter: 0.001, cap: Some(100.0), trace: Some(Trace { decay: 1.0, floor: 0.0001 }) }, seeds Some(201)..=Some(210)
 seed   bump1  C one   two  stare5  B one   two  stare5  turnB turnC  walkB walkC  false  bumps/1k
  201  1.000  1.000 1.000 0.980  0.990 0.990 0.993  1.000 1.000  0.989 0.973  0.000    60.6
  202  1.000  1.000 1.000 0.975  1.000 1.000 0.996  1.000 1.000  1.000 0.981  0.000    61.0
  203  1.000  1.000 1.000 0.980  1.000 1.000 0.998  1.000 1.000  0.997 0.992  0.000    60.8
  204  0.970  0.990 0.990 0.983  1.000 1.000 0.991  1.000 1.000  1.000 0.997  0.000    61.1
  205  1.000  1.000 1.000 0.969  1.000 1.000 0.998  1.000 1.000  0.997 0.984  0.000    60.7
  206  1.000  0.960 0.960 0.973  1.000 1.000 0.999  1.000 1.000  0.991 0.983  0.000    60.7
  207  1.000  1.000 1.000 0.980  0.980 0.980 0.989  1.000 1.000  0.989 0.980  0.000    60.3
  208  0.980  0.970 0.950 0.973  1.000 1.000 0.994  1.000 1.000  0.992 0.987  0.000    60.8
  209  0.990  0.990 0.990 0.957  1.000 1.000 0.999  1.000 1.000  1.000 0.971  0.000    61.2
  210  0.980  1.000 1.000 0.983  0.990 0.980 0.995  1.000 1.000  0.985 1.000  0.000    61.0
1 bump one-ahead:  10/10 pass, share +1.000 [+0.787, +1.000]  (bottom >= 0.95): unclear
2 walls world:     10/10 pass, share +1.000 [+0.787, +1.000]  (bottom >= 0.95): unclear
3 turning drop:    +0.000 [+0.000, +0.000]  (held if top <= 0.05): held
4 walking drop:    +0.009 [+0.003, +0.015]  (held if top <= 0.05): held
reading: none (not a whole judging block)
```

Fresh judging block **`5701–5900`** was allocated to `Life::TRACED` (`D250`,
locked in `src/bin/walls.rs` `BLOCKS`, held scripts
`.github/judge/walls-traced-{run,report}.sh`) and judged **once** below (`D267`);
`Trace` remains off by default (`D1`).

## Re-judge result on 5701–5900 (#1983, `Life::TRACED`, D250, D267)

Judge run **`52914987443`** (`https://github.com/Rusty-Mill/Apprentice-AI/actions/runs/52914987443`,
draft run-only PR `#148`, left unmerged so `.github/judge/{run,report}.sh` remain
parked fail-closed on `main` per `D203`, `D243`; PR runner head
`3b8a6fa581466ac7248324bed06eafd42663a2fb`, tested merge candidate
`93246b511807221f24bb6db6d81cf20ef94b6f16` from `shard-0`), `200/200` seeds merged
(`5701–5900` **SPENT once**, `D14`), offline cross-OS Windows `--merge` byte-identical
to Linux `report.txt` (`D30`, `D241`). Candidate: `walls::Life::TRACED` (`cap =
Some(100.0)`, `trace = Some(Trace { decay: 1.0, floor: 0.0001 })`, all other
`D107` life settings and `D126` reading-B marks unchanged, `D13`):

| Mark | Result | Verdict |
|---|---|---|
| 1 bump one-ahead (`bottom >= 0.95`) | `200/200` pass, share `+1.000 [+0.987, +1.000]` | **met** |
| 2 walls world (`bottom >= 0.95`) | `192/200` pass, share `+0.960 [+0.930, +0.977]` | **unclear** |
| 3 turning drop (`held if top <= 0.05`) | `+0.000 [+0.000, +0.000]` | **held** |
| 4 walking drop (`held if top <= 0.05`) | `+0.007 [+0.005, +0.008]` | **held** |

Verbatim merged verdict lines (`walls --merge runs --from 5701 --seeds 200 --cap 100 --trace 1.0 --floor 0.0001`):

```text
1 bump one-ahead:  200/200 pass, share +1.000 [+0.987, +1.000]  (bottom >= 0.95): met
2 walls world:     192/200 pass, share +0.960 [+0.930, +0.977]  (bottom >= 0.95): unclear
3 turning drop:    +0.000 [+0.000, +0.000]  (held if top <= 0.05): held
4 walking drop:    +0.007 [+0.005, +0.008]  (held if top <= 0.05): held
reading: unclear: no reading
```

Reported diagnostics (not judged): `C` means `one-ahead = 0.9865 (min 0.890)`,
`two-ahead = 0.9844 (min 0.890)`, `after stares >= 5 = 0.9766 (min 0.878)`;
end-of-`B` means `one-ahead = 0.9969`, `two-ahead = 0.9958`, `after stares >= 5 =
0.9942`; `false touch = 0.000 (max 0.000)`; `bumps per 1,000 C steps = 61.13`.
The 8 non-passing seeds on Mark 2 (`5733, 5738, 5745, 5775, 5783, 5784, 5817,
5830`) split into 5 window-boundary seeds (`5745, 5775, 5784, 5817, 5830`: `C
one-ahead = 0.930–0.940`, `two-ahead = 0.920–0.940`, `stare5 = 0.959–0.980`) and 3
seeds whose Phase B walking prototype separation was already low before walls went
up (`5733, 5738, 5783`: `B one-ahead = 0.880–0.910`, `walkB = 0.824–0.851`).

**Reading (`D267`, unrecast `D13`):** **`unclear: no reading`**. Across the three
judged 200-seed blocks (`D160` uncapped `3501–3700` → `D225` `cap = 100` `5501–5700`
→ `D267` `Life::TRACED` `5701–5900`), Mark 2 rose from `0/200` (`+0.000`, *missed*)
→ `177/200` (`+0.885 [+0.843, +0.917]`, *missed*) → `192/200` (`+0.960 [+0.930,
+0.977]`, point share above `0.95` with 90% Wilson lower edge `0.930` straddling
`0.95`, *unclear*), while Mark 4's walking drop improved `8×` vs `D160` and `4.5×`
vs `D225` (`+0.056` *decayed* → `+0.032` *held* → `+0.007` *held*). Per `D1`, `D13`,
and `D14`, `5701–5900` is spent, `Trace` remains `None` by default, and any further
fix or re-judge on a new fresh block (`7501+`) requires Nano's OK (`D151`).

### Post-`D267` spent-facing-seed diagnosis & contrast-gated trace (`D281`)

To diagnose `D267`'s `192/200` (`+0.960 [+0.930, +0.977]`, *unclear* at `bottom >= 0.95`) Mark 2 boundary without touching any fresh seed (`D14`), `Life::TRACED` was evaluated across **`40` spent facing seeds** (`1..=30` and `201..=210`, `SPEC.md § Seeds`):

- `Life::TRACED` passed Mark 1 on `39/40` and Mark 2 on `39/40` (`97.5%`, matching `D267`'s `96.0%`).
- The sole Mark 2 miss across all `40` spent seeds was seed `9` (`bump1 = 1.000`, `C = (0.940, 0.930, 0.974)`, `B = (1.000, 1.000, 0.998)`, `walk = 0.992 -> 0.977`), which recruited **`7` clean prototypes with `0.00` prototype error on all 5 true box looks (`L0..L4`)** — disproving `CENTRE + DARK` prototype fusion (`0/40` seeds fused) and isolating `step_traced`'s flat-contrast fallback (`max_s <= min_s + 1e-6`), which injected uniform credit on dark-to-dark exits and rescaled/diluted place-specific counts under `cap = 100.0`.
- **Contrast-gated trace (`Trace.skip_flat = true`, `Trace::CONTRAST` / `walls::Life::CONTRAST`, `--skip-flat`)**: skips `self.add` whenever `max_s <= min_s + 1e-6` while retaining and decaying the trace (`Trace::TUNED` keeps `skip_flat: false` so `Life::TRACED` stays bit-for-bit reproducible; `Clones::new` and `Hippo` stay untouched, `D1`, `D30`).

Disclosed variants evaluated across spent `201–210` (`10` seeds) and all `40` spent facing seeds (`1..=30, 201..=210`, spent seeds only, no verdict):

| Variant tried (`1..=30, 201..=210`) | `201–210` M1 / M2 | All `40` M1 / M2 | Mean `C` `one-ahead` | Min `B` `one-ahead` | Walking drop [90%] | Disposition |
|---|---|---|---|---|---|---|
| `Life::TRACED` (`cap = 100, skip_flat = false`) | `10/10`, `10/10` | `39/40`, `39/40` | `0.9863` | `0.980` | `+0.008 [+0.005, +0.011]` held | `D267` baseline |
| **`V1` `Life::CONTRAST` (`cap = 100, skip_flat = true`)** | **`10/10`, `10/10`** | **`39/40`, `39/40`** | **`0.9870`** | **`0.980`** | **`+0.008 [+0.005, +0.011]` held** | **Adopted off by default (`D281`)** |
| `V2` `ProtoSplit` (`cap = 100, min_lr = 0.01, ema = 1.80, d = 2.60`) | `10/10`, `9/10` | `39/40`, `37/40` | `0.9843` | `0.900` | `+0.008 [+0.004, +0.011]` held | Rejected (degrades `B1` & `M2`) |
| `V3` `ProtoSplit + skip_flat` (`cap = 100`) | `10/10`, `9/10` | `39/40`, `37/40` | `0.9845` | `0.900` | `+0.007 [+0.004, +0.010]` held | Rejected |
| `V4` `ProtoSplit + skip_flat` (`cap = 150`) | `10/10`, `9/10` | `37/40`, `36/40` | `0.9793` | `0.900` | `+0.010 [+0.006, +0.014]` held | Rejected |
| `V5` `ProtoSplit + skip_flat + pow2` (`cap = 150`) | `10/10`, `9/10` | `40/40`, `36/40` | `0.9852` | `0.870` | `+0.003 [-0.002, +0.007]` held | Rejected |

Spent block `5701..=5900` is locked in fail-closed `SPENT_BLOCKS` alongside `3501..=3700` and `5501..=5700` (`src/bin/walls.rs`, `D14`, `D225`); `BLOCKS` is empty until Nano allocates a fresh `7701+` block.
