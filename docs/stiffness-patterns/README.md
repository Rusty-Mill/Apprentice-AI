# Stiffness on the pattern net (card #513, D226–D227)

The surprise-weighted rate (docs/evidence § Surprise-weighted rate) did not
show resistance to a noise burst. D197 named per-weight stiffness as the
fallback. This is it, as a new candidate under the same card family.

## Rule

Each weight and bias of the pattern net keeps its own running size Ω, the sum
of the absolute sizes of its own free updates. Every update is scaled by
`1 / (1 + λ·Ω / Ω̄)`, Ω̄ the mean Ω of that link, then Ω grows. Local: only
the weight's own updates and the error the predictive-coding step already
computes; no gradient crosses layers, no world label, no age counter
(D2, D33, D197). Unlike D34 there are no phases: it is always on.
`PatternNet::stiffness: Option<f64>`, off by default, byte-identical off
(D30). Measured with `unlearn --stiff λ`.

## Marks (pinned before any run, D13; restated from D199/D207, not recast)

Paired per seed, 90% interval, met only if all four hold, versus the same
code off. **M1** unlearn: steps for belief in regrowth at age 64 to fall
under 0.5 after 3,000 and 9,000 steps raised; upper end ≤ +25%. **M2** noise
burst: 60 barren steps after 3,000 raised; damage = belief before − belief at
the burst's end; upper end < 0. **M3** bush sleeps: no median rise over 10%
or 2 sleeps. **M4** home test: +0.25 wrong, upper 90%, raw (D15).

## Tuning, disclosed (spent seeds 101–110, one run per row, medians)

| λ | 3k raised: believed / belief | unlearn 3k | 9k raised: belief | unlearn 9k | 60-step burst drop |
|---|---|---|---|---|---|
| off | 9/10, 0.90 | 63 | 0.99 | 50 | 0.274 |
| 1 | 8/10, 0.89 | 68 | 0.95 | 79 | 0.137 |
| 3 | 8/10, 0.78 | 56 | 0.79 | 50 | 0.187 |
| 10 | 7/10, 0.67 | 76 | 0.68 | 66 | 0.036 |
| 30 | 6/10, 0.53 | 73 | 0.65 | 89 | −0.001 |

Not run: M3, M4, any interval. Ten seeds, medians, so a read, not a verdict.

## What it shows

- **Resistance is real and grows with λ**: the burst drop falls from 0.274
  to 0.036 at λ 10 and to zero at λ 30. The surprise rule never did this.
- **M1 and M2 pull against each other**: λ 3 stays inside M1 (56 and 50 vs
  63 and 50) but resists little (0.187); λ 10 resists well but unlearning
  is +21% (3k) and +32% (9k), past the +25% bar at 9k.
- **A second cost**: the belief itself is learned less firmly. At λ 10 only
  7/10 lives believe in regrowth after 3,000 steps (9/10 off), belief 0.67
  vs 0.90. Stiff weights brake the learning too, which M1 does not count
  (it reads only lives that believed).
- **Reading**: not met on tuning seeds; no λ passes M1 and M2 together.
  Nothing judged, no fresh seed spent, off by default. A miss means fix the
  piece (D151): the likely fix is a leak on Ω so early learning does not
  stiffen a weight for good; not yet run.
