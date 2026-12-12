# Fixing network replay (card #1722)

Nano's order (2026-12-11, brain rule D151): `net_replay` is not parked. Fix it,
then turn it on. This PR is the fix, **off by default and byte-identical**;
the flip is its own PR (D1).

## Why it missed (docs/sleep-net, docs/fair-mix)

Teaching the patterns' network a *budget* of the day's most surprising
entries lost nothing at home and halved barren sleeps, but raised bush sleeps
(+41%) and barren false hopes (+1,986%). Two causes, found in earlier work:

1. **Surprises are mostly changes**, so a network fed surprises learns "it
   changes". A fair split (`fair_mix`: budget shared between changes and
   non-changes in the day's proportions) fixed false hopes (66 -> 2).
2. **A budget starves regrowth.** The network learns a fixed step per sample,
   so seeing a third of the samples means learning a third as fast. Fair mix
   left bush sleeps up (+126%).

## The fix

`Recall::net_boost: Option<f64>` (default `None`). With a network budget,
each taught sample of a group (changes, non-changes) learns `group size /
group taught` times as hard (importance weighting), at most the cap, and
never below 1. Rehearsed samples and confirmations keep the plain rate.
The tuned setting (now `Recall::default`; `Recall::all_entries()` is the old behaviour): budget 200, rehearsal 64,
`fair_mix` on, `net_boost` 1.25.

## Tuning (spent seeds 101-110 only; means, A = today's default)

| Setting | bush taught | bush sleeps | barren sleeps | barren hopes | home wrong@100 |
|---|---|---|---|---|---|
| A | 35,911 | 4.5 | 4.8 | 4.3 | 0.6 |
| fair, budget 144 | 13,675 | 6.8 | 3.7 | 11.1 | 0.6 |
| + boost 2 | 14,565 | 14.6 | 5.7 | 22.4 | 0.3 |
| + boost 4 (or 8, 16) | 25,965 | 118.9 | 73.7 | 3.7 | 0.3 |
| + boost 1.25 | 13,536 | 5.1 | 4.8 | 8.6 | 0.3 |
| fair, budget 216 | 18,166 | 5.6 | 5.2 | 4.6 | 0.5 |
| **budget 200 + boost 1.25** | **17,128** | **5.0** | **4.1** | **4.7** | **0.2** |
| budget 216 + boost 1.25 | 18,106 | 5.1 | 5.0 | 5.1 | 0.6 |
| budget 200, rehearsal 96, boost 1.25 | 19,227 | 5.7 | 3.8 | 6.3 | 0.4 |

What it shows: a boost is a rate, and the network is near the edge of
stability at rate 0.2 with firm hidden units: from about 2x it overshoots and
the life collapses (bush sleeps 119, meals halved). The fix is mostly *more
samples* (budget 200 keeps work at about -52%) with a small boost for the rest.
Ten seeds are few; the judging run decides.

## Marks, pinned before any judging run (D13)

Fixed setting F against today's default A, paired seed by seed,
`apprentice::judge` (90% interval; met only if all of it is on the right
side), on a fresh seed block that **has not been chosen**: see Status.

1. **Less work.** Patterns taught in the bush world: at most -50% (typical change).
2. **Sleeps do not rise.** Bush sleeps and barren sleeps, each at most +10%.
3. **Home test is a hard limit (D15).** Wrong answers after 100 steps: raw
   mean difference upper bound at most +0.25.

Reported, not judged: bush and barren meals, barren false hopes (marks
reward meals and sleeps, never penalise false hopes, Nano 2026-10-30), raised sleeps.

This is measurement, not permission (D151): a pass or a miss does not by itself
flip the default; a miss means fix the piece.

## Run

`cargo run --release --bin net_fix -- --seeds 101-110` (tuning; prints the marks
on those seeds), `--merge DIR` reads shard CSVs.

`--merge DIR --seeds LIST` reads shard CSVs strictly: exact header, finite
metrics, a known arm, and exactly the planned seeds each with one A and one F
(tested on synthetic fixtures only).

## Flip (own PR, D1)

`Recall::default` now has network replay on: budget 200, rehearsal 64,
`fair_mix`, `net_boost` 1.25. Nano OK'd the flip, a fresh seed block and a new
branch ("Both", 2026-12-12). Bins from earlier slices (`sleep_net`,
`fair_mix`, ...) whose "A: today's default" arm meant network-learns-everything
now see the new default; their recorded results stand as history. Five golden
hashes and three unit fixtures that mean "learn every entry" were re-pinned
(`Recall::all_entries()`).

## Judging (done once; 5301-5500 spent)

Treatment F (`Recall::fixed_net()`, which `Recall::default()` now equals; one
canonical configuration) against reference A (`Recall::all_entries()`), marks
above, 200 seeds 5301-5500.

**Receipt (do not rerun):** GitHub run 49014800507, checked out at commit
`042c92391df2898d1cf5426cee0e1568400122d3`, where the judge script hardcodes
5301-5500; 8 shards and one report. Rerunning that run would reuse its
original SHA and ref and so spend the block again: **it must not be rerun.**
The receipt stays as it is. The `BLOCK` guard in `.github/judge` protects only
new label-triggered runs on later revisions; it does not stop a rerun of the
historical run. 5101-5300 (stopped, #104) and 5301-5500 are spent.

| Mark | Result | Verdict |
|---|---|---|
| 1. patterns taught (bush) <= -50% | -52% [-52%, -51%] | met |
| 2. bush sleeps <= +10% | +15% [+10%, +20%] | unclear (not established) |
| 3. barren sleeps <= +10% | +8% [+1%, +15%] | unclear (not established) |
| 4. home wrong@100 raw upper <= +0.25 | -0.065 [-0.149, +0.019] | met |

Met: the taught-pattern and home marks. Not established: the bush and barren
sleep marks. Reported: bush meals -1% [-1%, -1%], barren meals +1% [-0%, +1%],
barren false hopes 3.2 -> 4.3 (+8% [-9%, +28%]), raised sleeps +10% [+7%, +12%].

Reading: sleeps drift up by about a tenth, not the +41% seen before the fix.
These results are historical evidence, separate from merge approval; the
flip's review is separate from judging authorization. The sleep marks being
unclear means the piece is fixed forward (D151), not dropped.
