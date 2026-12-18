# Dreaming: practice runs made from what it already knows

**Status: built, on by default (`Recall::default()` has
`dream: Some(Dream::default())`, D216); marks pinned, not yet judged.**
Nano said yes to drafting it (voice, 2026-12-17), then chose to build
straight away and merge the design as written (D213). The build (D214)
adds the code, unit tests, `bin dream` and the pinned marks below; no seeds
are spent. Nano then said "Dreaming should be on by default" (2026-12-17,
D216); the flip is its own PR stacked on the build (D1) and reverts with
`dream: None` in `Recall::default()`. It is on ahead of any judged run; the
marks below still stand for one, on a fresh block only with his OK.
Umbrella card: #707 (wake/sleep loop); sleep work sits inside the
brain design (#1596, docs/brain).
Decisions: D209-D216; open items Q45-Q49.

## Why

The brain fact check compared the apprentice's sleep with Google's
"Language Models Need Sleep" (Behrouz et al., 2026, arXiv 2606.03979). The
paper has two halves: consolidation (NREM: fast memory distilled into slow
weights) and dreaming (REM: the model makes its own samples, filters them,
learns from them). The apprentice has only the first half:

- The diary is replayed into the slow per-world maps, at most 144 entries
  a sleep (docs/sleep, D157, D204); meals are replayed extra times.
- Squares replayed as expected grow stiffer; the rest decay toward the
  prior (`Memory::consolidate`).
- The patterns network learns a fair mix of the day plus 64 rehearsed
  samples kept from earlier days (docs/net-fix, D201).
- The completion net is the map's prior for unseen squares (D206). It
  learns only while awake, from first sightings in the world it is in.

What is missing is the dream: practice on things the world did not serve
today. Two gaps follow from that:

1. **Older worlds fade from the shared nets.** The completion net is one
   net carried across every world, taught only by today's world. Nothing
   reminds it of earlier worlds.
2. **It only ever learns layouts it was shown.** Pieces it knows from
   different worlds are never put together.

## Every region on from the start

Nano's rule (2026-12-17, D208, landed in PR #108, remind-me mem_082fac32): every
brain region is on from birth, like a real brain. Dreaming follows it. It runs from the first sleep, with no stage
gate, and never reads `staging::Stages`. A young apprentice dreams little
because its maps hold little; that is the only throttle. Dreaming lives in
the hippocampus occupant (`memory.rs`). It needs no new route: it rides
route `Slept` (Body to Hippocampus), so `Table::today()` is unchanged, as
for the replay budget (D158, D209).

## What a dream is

A short walk through a believed map, made only of squares that were
really seen. It is called from `Memory::sleep`, after the night's
consolidation, so it runs in full sleeps only. `consolidate` also runs on
forced naps (a full diary, not rest) and on every map switch; neither
dreams.

1. **Pick a map.** Three dreams in four come from a map other than the one
   lived in today, when there is one, so older worlds get practised.
2. **Pick a start.** A known square of that map, the stiffer the likelier
   (well-confirmed ground first).
3. **Walk.** Each step moves to a random neighbouring known square. A walk
   is 8 steps; a sleep has 8 dreams, so at most 64 dreamed squares.
4. **Recombine (splice).** At each step, with chance 1 in 4, if another
   map has a known square whose 3x3 neighbourhood matches this one exactly
   (same most-likely kind on all nine squares), the walk jumps there and
   goes on in that map. The result is a layout no world served, built only
   from pieces it has seen. This is the "mix known concepts into new
   practice runs" part.

## How it filters

A dreamed square becomes a teaching sample only if:

- it and all eight neighbours are squares some map actually saw. Nothing
  filled in from the prior or by the completion net itself, so the net is
  never taught its own guesses;
- the map is sure of it: its most likely kind holds at least 0.8;
- it is not in today's diary (today is taught by being awake). The diary
  is copied before `consolidate` empties it, and this check applies only to
  the map active at sleep, since positions repeat across maps (D210).

There is no filter by "surprise". docs/sleep-net showed that teaching only
surprises tilts a learner toward "things change"; dreamed samples keep the
kinds in whatever mix the maps hold.

## What learns from it

**Version 1 teaches one learner: the completion net.** Each kept sample
teaches it the square's kind from its eight neighbours, at half the waking
rate. Awake, the target is the one-hot kind sensed; in a dream it is the
map's belief (a soft target). `Completer::learn` takes no weight, so it
gets a small weighted twin over the existing `Net::learn_weighted`. Dreamed
samples in one sleep are capped at the first sightings the net learned
from since the last full sleep (a new counter; `traffic.firsts` counts the
whole life), so dreams never outweigh the world.

One mismatch to watch: awake, the net learns at first sightings, where some
neighbours are often unknown; the filter only ever shows it all eight
known (Q48).

Dreams teach nothing else:

- **Maps, diary, stiffness, decay:** a dream cannot create, confirm or
  refresh a belief about a real square. Decay stays as it is, so stale
  ground still sends a curious apprentice back to look.
- **Patterns network:** dreams carry no time, so they cannot say how
  squares change.
- **Valence, drives, mushroom:** a dream has no felt outcome; the only
  number it could offer is the apprentice's own guess.
- **Clone learner:** left out of v1 (Open questions 2).

The rule behind all of this: a store is never taught from samples it
generated. A map dreams; the completion net learns. The map does not learn
from its own dream.

## How it avoids forgetting

- Dreams favour older maps, so today's world does not overwrite what the
  completion net learned of earlier ones (generative replay).
- Dreams never touch the stores they come from.
- Dreams are capped and taught at half rate, after the real night's work.

## How to judge it

Step 0, a preview on spent seeds 101-110 with no verdict, gating nothing
(D213, D215): does the completion net forget? Raise it in world A, then B, then back to
A, and compare its first-sighting loss on A's squares before and after B.
`Memory` already counts first sightings and their loss (`traffic.firsts`,
`traffic.first_loss_milli`). It is mark 1's harness, arm N, built in
`bin dream`; if it shows no forgetting, splices (mark 2) still have to earn
their keep.

Marks, **pinned in the build PR before any run (D13)**. Arms: **N**
the runtime default without dreams, **R** dreams without splices, **D**
dreams with splices (the runtime default since D216);
paired seed by seed, read from the 90% interval (D12, `apprentice::judge`).
All come from `bin dream` (`cargo run --release --bin dream`), which prints
each verdict:

- Mark 1's measure, `back_a_loss`: a fresh apprentice lives the first two
  upbringing worlds before a bush test (`life::upbringing`), A then B, then
  A again, `WORLD_STEPS` each; log-loss per first sighting (nats) in the
  stay back in A.
- Mark 2's measure, `new_world_loss`: the same log-loss in the bush test
  world of `life::life`, which the apprentice has never seen.
- Mark 3's measures: `life::life`'s home test wrong answers after 100 steps
  (`home.0`), bush test sleeps per 1,000 steps and barren test sleeps.

1. **Forgets less.** First-sighting loss back in world A, D against N: at
   most -3%.
2. **Recombining helps.** First-sighting loss in a never-seen world, D
   against R: at most -2%.
3. **Breaks nothing (D151, D15).** Home test wrong answers after 100 steps,
   raw upper end at most +0.25; bush sleeps and barren sleeps, each at most
   +10%, D against N.

Reported, not judged: dreams per sleep, splices per dream, share of
dreamed squares filtered out (all from the A, B, back-to-A life;
`Memory::dreams`), run time.

Seeds: tune on spent 101-110 only, one knob at a time; judge once on a
fresh block only with Nano's OK (next fresh 5501+). `bin dream` refuses
to live any seed outside 101-110, whether named by `--seeds`, `--from` or
`--list`, before any work; `--merge` keeps its own `--expect` check. Under D151 a miss means
fix the piece, not drop it. It went on by default on Nano's word before
any judged run (D216, its own flip PR per D1); a judged run is measurement,
not permission (D151).

## Settings (on by default, D216)

`Recall::dream: Option<Dream>`, `Some(Dream::default())` in
`Recall::default()` (D216); `None` in `all_entries()` and `fixed_net()`, and
byte-identical when off (D30). Its random draws come only when it is on, from its own stream; with
`completion` off it does nothing.

| Field | Start value | Meaning |
|---|---|---|
| `per_sleep` | 8 | dreams per full sleep |
| `length` | 8 | steps per dream |
| `elsewhere` | 0.75 | share of dreams from a map not lived in today |
| `splice` | 0.25 | chance per step of jumping to a matching place in another map |
| `sure` | 0.8 | least confidence for a dreamed square to teach |
| `weight` | 0.5 | dream rate as a share of the waking rate |
| `seed` | set per life by the bin | the dream's own random stream, so arms pair seed by seed (D214) |

## Open questions

1. ~~**When to build (Nano's call).**~~ **Resolved (D213):** Nano chose
   to build now, off by default, and let the marks decide ("So, build
   straight away and yes, merge it", voice 2026-12-17). Step 0 stays as a
   preview reading that gates nothing (D215). This supersedes, for dreaming
   only, his #707 hold of 2026-12-10 ("build nothing ... Replay/sleep build
   only if the #1165 judge ... shows forgetting stiffness doesn't fix"); the
   build PR's contents are D214.
2. **Clone learner (Q45).** Should dreamed walks also teach the clone
   learner (next view from view and move)? Left out of v1 because it is a
   world model too, and dreams carry the map's biases into it.
3. **Patterns rehearsal (Q46).** Later, could dreams of older maps replace
   the patterns network's 512 kept raw samples?
4. **Action practice (Q47).** Rehearsing plans inside a dream (Dream-RSI
   style) needs a model of outcomes the apprentice does not have. Out of v1.
5. **Hidden neighbours (Q48).** Should some dreamed samples hide
   neighbours, to match what the net sees awake?

## Fits recorded decisions

| Decision | Position |
|---|---|
| D1 flips need Nano | agrees: built off (#110), flipped on in its own PR on his word (D216) |
| D2 local learning | agrees: `Completer::learn` is a local update |
| D13, D14 marks first, seeds once | agrees: marks pinned in the build PR |
| D15 home test limit | agrees: mark 3 |
| D16 never tell the world | agrees: maps are the apprentice's own contexts, no world id |
| D30 byte identity off | agrees |
| D151 brain rule | agrees: on from birth, judged on lasting learning and forgetting; on by default before its "breaks nothing" read, on Nano's word (D216, as D206) |
| D208 (landed, PR #108), all regions on | agrees: no stage gate |
| #707 prompt and 2026-11-03 note (not Nano's ruling), replay real transitions first | partly departs: squares are all real sightings, but splices make layouts never seen; mark 2 (R against D) isolates them |
| #707 ruling, Nano 2026-12-10, build nothing yet | superseded for dreaming by D213 (Nano, 2026-12-17: build now, off by default); still holds for other #707 work |
