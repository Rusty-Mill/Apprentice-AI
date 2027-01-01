//! Clones: a learned map of hidden states that holds a fact across steps.
//!
//! Each *view* (a learned look prototype, plus which ring unit is active
//! when there is a ring) owns a fixed number of hidden *clones*. A belief
//! over clones is carried from step to step by the fired motor's
//! transition weights and narrowed to the clones of the view it then sees.
//! Two clones of one view can stand for two places that look alike, so the
//! belief holds what the view alone can't.
//!
//! Learning is local (docs/hold, QA.md § Learners):
//! - **Looks.** A new prototype is recruited when no prototype is within
//!   `recruit` (squared distance); otherwise the nearest moves to the
//!   running mean of what it has matched.
//! - **Same view.** A step that keeps the view adds belief-before ×
//!   weight to each transition count into the view's clones (normalised).
//! - **View change (view-change credit).** A step that changes the view
//!   leaves the same product as a tag on each synapse into the new view's
//!   clones. When the view next changes, each of those clones scores its own
//!   forecast of that change from its own outgoing weights, and the tag
//!   becomes a count change in proportion to it. No signal passes through
//!   other clones or back over time.
//!
//! Counts start at `persist` on the diagonal for every motor (things tend to
//! stay as they are; no motor is labelled still) plus tiny random counts
//! (`jitter`) to break symmetry. Weights are counts over their row's sum.
//! Pure; no I/O.

use crate::rng::Rng;

/// Fixed settings, disclosed in docs/hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Noisy look numbers at the front of a percept.
    pub look: usize,
    /// One-hot ring units after them (0 for none).
    pub ring: usize,
    pub motors: usize,
    /// Hidden clones per view.
    pub clones: usize,
    /// Squared distance beyond which a percept recruits a new look.
    pub recruit: f64,
    /// Starting count on each clone's own transition, every motor.
    pub persist: f64,
    /// Largest starting random count on every other transition.
    pub jitter: f64,
}

/// Settings for the optional same-heading view-change eligibility trace
/// (card #1983, D247, D281, `docs/walls` § Place loss across edge bumps).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trace {
    /// Multiplicative decay on each same-ring view change (`0.0..=1.0`).
    pub decay: f64,
    /// Minimum count kept on each column when a row is scaled back to `cap`.
    pub floor: f64,
    /// Skip `add` when within-view target-clone contrast vanishes
    /// (`max_s <= min_s + 1e-6`), preventing flat dark-to-dark exits from
    /// diluting place-specific counts under `cap` (D281).
    pub skip_flat: bool,
}

impl Trace {
    /// Candidate tuned on spent seeds 201-210 and judged once on 5701-5900 (D247, D267).
    pub const TUNED: Self = Self {
        decay: 1.0,
        floor: 1e-4,
        skip_flat: false,
    };

    /// Contrast-gated follow-up candidate evaluated on spent facing seeds 1-30 and 201-210 (D281).
    pub const CONTRAST: Self = Self {
        decay: 1.0,
        floor: 1e-4,
        skip_flat: true,
    };
}

/// Smallest trace weight kept across same-ring view changes (D247).
const TRACE_MIN_WEIGHT: f64 = 0.05;
/// Upper bound on active same-ring traces so memory stays O(1) even at `decay = 1.0`.
const MAX_TRACES: usize = 32;

/// A view-changing step awaiting the next change to credit it.
#[derive(Debug, Clone, PartialEq)]
struct Tag {
    belief: Vec<f64>,
    motor: usize,
    view: usize,
}

/// A same-heading view-change trace entry (D247).
#[derive(Debug, Clone, PartialEq)]
struct TraceTag {
    from_view: usize,
    belief: Vec<f64>,
    motor: usize,
    view: usize,
    weight: f64,
}

/// The learner: looks, transition counts, belief.
#[derive(Debug, Clone, PartialEq)]
pub struct Clones {
    s: Settings,
    /// Look prototypes and how many percepts each has matched.
    looks: Vec<(Vec<f64>, u64)>,
    /// View id → (look, ring unit), in order of first sight.
    views: Vec<(usize, usize)>,
    /// Per motor, rows of transition counts over all clones.
    counts: Vec<Vec<Vec<f64>>>,
    /// Per motor, each row's sum.
    sums: Vec<Vec<f64>>,
    /// Over all clones; empty before the first percept.
    belief: Vec<f64>,
    view: Option<usize>,
    tag: Option<Tag>,
    traces: Vec<TraceTag>,
    /// Largest row sum; a row that grows past it is scaled back down, so
    /// old counts fade (docs/walls § Forgetting). `None`: counts never fade.
    cap: Option<f64>,
    /// Optional same-heading view-change eligibility trace (card #1983, D247).
    trace: Option<Trace>,
    rng: Rng,
}

impl Clones {
    pub fn new(s: Settings, seed: u64) -> Self {
        Self {
            s,
            looks: Vec::new(),
            views: Vec::new(),
            counts: vec![Vec::new(); s.motors],
            sums: vec![Vec::new(); s.motors],
            belief: Vec::new(),
            view: None,
            tag: None,
            traces: Vec::new(),
            cap: None,
            trace: None,
            rng: Rng::new(seed),
        }
    }

    /// Fades old counts: a transition row whose sum passes `cap` is scaled
    /// back to it, so recent steps outweigh old ones (docs/walls).
    pub fn with_cap(mut self, cap: Option<f64>) -> Self {
        self.cap = cap;
        self
    }

    /// Enables the same-heading view-change eligibility trace (card #1983, D247).
    /// `None` (default) and ringless worlds (`ring == 0`) keep the 1-step tag.
    pub fn with_trace(mut self, trace: Option<Trace>) -> Self {
        self.trace = trace;
        self
    }

    /// Clones so far.
    pub fn size(&self) -> usize {
        self.views.len() * self.s.clones
    }

    /// Views seen so far.
    pub fn views(&self) -> usize {
        self.views.len()
    }

    /// Belief over clones now (empty before the first percept).
    pub fn belief(&self) -> &[f64] {
        &self.belief
    }

    /// `belief` carried one step by `motor`'s weights.
    pub fn forecast(&self, belief: &[f64], motor: usize) -> Vec<f64> {
        let mut out = vec![0.0; self.size()];
        for (i, &b) in belief.iter().enumerate().filter(|&(_, &b)| b > 0.0) {
            let (row, sum) = (&self.counts[motor][i], self.sums[motor][i]);
            for (o, &c) in out.iter_mut().zip(row) {
                *o += b * c / sum;
            }
        }
        out
    }

    /// The percept of the view `belief` puts most weight on: its look
    /// prototype, then its ring unit. Zeros when it knows no view.
    pub fn expected(&self, belief: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.s.look + self.s.ring];
        let mass = |v: usize| -> f64 { belief[self.span(v)].iter().sum() };
        let Some(best) = (0..self.views.len()).max_by(|&a, &b| mass(a).total_cmp(&mass(b))) else {
            return out;
        };
        let (look, unit) = self.views[best];
        out[..self.s.look].copy_from_slice(&self.looks[look].0);
        if self.s.ring > 0 {
            out[self.s.look + unit] = 1.0;
        }
        out
    }

    /// Transition weights (count over its row's sum) among the first `n`
    /// clones, for each of `motors` in turn, row by row: for measuring how
    /// far learning moved what it already knew (docs/retention § Clones).
    /// Changes nothing.
    pub fn weights(&self, n: usize, motors: &[usize]) -> Vec<f64> {
        let n = n.min(self.size());
        let mut out = Vec::with_capacity(motors.len() * n * n);
        for &m in motors {
            for (row, &sum) in self.counts[m].iter().zip(&self.sums[m]).take(n) {
                out.extend(row[..n].iter().map(|&c| c / sum));
            }
        }
        out
    }

    /// Count mass on transitions among the first `n` clones, for each of
    /// `motors`, less the `persist` prior on their own transitions (the
    /// jitter prior, at most `jitter` per entry, is left in). Changes
    /// nothing.
    pub fn mass(&self, n: usize, motors: &[usize]) -> f64 {
        let n = n.min(self.size());
        let counted: f64 = motors
            .iter()
            .flat_map(|&m| self.counts[m].iter().take(n))
            .map(|row| row[..n].iter().sum::<f64>())
            .sum();
        counted - self.s.persist * (n * motors.len()) as f64
    }

    /// Whether it has seen anything yet.
    pub fn started(&self) -> bool {
        self.view.is_some()
    }

    /// Sees its first percept: belief spread over that view's clones.
    pub fn start(&mut self, percept: &[f64]) {
        let view = self.observe(percept);
        self.belief = self.uniform(view);
        self.view = Some(view);
    }

    /// Fired `motor`, then saw `next`: learns, and moves the belief on.
    /// Before [`Clones::start`], it starts on `next` instead.
    pub fn step(&mut self, motor: usize, next: &[f64]) {
        let Some(last) = self.view else {
            self.start(next);
            return;
        };
        let view = self.observe(next);
        let forecast = self.forecast(&self.belief, motor);
        if view == last {
            let credit = self.credit_into(&self.belief, motor, view, |_| 1.0);
            self.add(motor, credit);
        } else if let Some(tr) = self.trace.filter(|_| self.s.ring > 0) {
            self.step_traced(tr, last, motor, view);
        } else {
            if let Some(tag) = self.tag.take() {
                let own = |j: usize| self.forecast_of(j, motor, view);
                let credit = self.credit_into(&tag.belief, tag.motor, tag.view, own);
                self.add(tag.motor, credit);
            }
            self.tag = Some(Tag {
                belief: self.belief.clone(),
                motor,
                view,
            });
        }
        self.belief = self.narrow(forecast, view);
        self.view = Some(view);
    }

    /// Restarts the belief on `percept`, learning nothing: uniform over
    /// its view's clones, or empty if it shows no known view. For a frozen
    /// copy whose memory is zeroed (docs/walls).
    pub fn restart(&mut self, percept: &[f64]) {
        self.view = self.known(percept);
        self.belief = match self.view {
            Some(v) => self.uniform(v),
            None => vec![0.0; self.size()],
        };
    }

    /// The look prototypes of every view, weighted by `belief`'s mass on
    /// it and normalised; zeros when `belief` holds no mass (docs/hippo
    /// step 2). Changes nothing.
    pub fn mix(&self, belief: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.s.look];
        let mut total = 0.0;
        for v in 0..self.views.len() {
            let mass: f64 = belief[self.span(v)].iter().sum();
            total += mass;
            for (o, p) in out.iter_mut().zip(&self.looks[self.views[v].0].0) {
                *o += mass * p;
            }
        }
        if total > 0.0 {
            out.iter_mut().for_each(|o| *o /= total);
        }
        out
    }

    /// The largest share of `belief` any one view holds, from 0 to 1.
    /// Changes nothing.
    pub fn top_share(&self, belief: &[f64]) -> f64 {
        let masses: Vec<f64> = (0..self.views.len())
            .map(|v| belief[self.span(v)].iter().sum())
            .collect();
        let total: f64 = masses.iter().sum();
        if total <= 0.0 {
            return 0.0;
        }
        masses.iter().copied().fold(0.0, f64::max) / total
    }

    /// [`Clones::restart`], also dropping the pending view-change credit: for
    /// a learner that jumps (sleeps, respawns) and goes on learning, so no
    /// credit crosses the jump (docs/hippo).
    pub fn cut(&mut self, percept: &[f64]) {
        self.tag = None;
        self.traces.clear();
        self.restart(percept);
    }

    /// Fired `motor`, then saw `next`: moves the belief on as
    /// [`Clones::step`] does, learning nothing (no count, prototype, look
    /// or view changes). A percept showing no known view leaves the
    /// forecast as the belief.
    pub fn track(&mut self, motor: usize, next: &[f64]) {
        let forecast = self.forecast(&self.belief, motor);
        self.view = self.known(next);
        self.belief = match self.view {
            Some(v) => self.narrow(forecast, v),
            None => forecast,
        };
    }

    /// The known view of `percept`: nearest look within `recruit`, with
    /// its ring unit. Changes nothing.
    fn known(&self, percept: &[f64]) -> Option<usize> {
        let (sense, ring) = percept.split_at(self.s.look);
        let (look, d) = self.nearest(sense)?;
        if d > self.s.recruit {
            return None;
        }
        let unit = active(ring);
        self.views.iter().position(|&v| v == (look, unit))
    }

    /// The view of `percept`, recruiting a look or a view if new; trains
    /// the matched look.
    fn observe(&mut self, percept: &[f64]) -> usize {
        let (sense, ring) = percept.split_at(self.s.look);
        let look = match self.nearest(sense) {
            Some((l, d)) if d <= self.s.recruit => {
                let (proto, n) = &mut self.looks[l];
                *n += 1;
                let rate = 1.0 / *n as f64;
                for (p, x) in proto.iter_mut().zip(sense) {
                    *p += rate * (x - *p);
                }
                l
            }
            _ => {
                self.looks.push((sense.to_vec(), 1));
                self.looks.len() - 1
            }
        };
        let unit = active(ring);
        match self.views.iter().position(|&v| v == (look, unit)) {
            Some(v) => v,
            None => self.add_view(look, unit),
        }
    }

    fn nearest(&self, sense: &[f64]) -> Option<(usize, f64)> {
        self.looks
            .iter()
            .map(|(p, _)| p.iter().zip(sense).map(|(a, b)| (a - b).powi(2)).sum())
            .enumerate()
            .min_by(|a: &(usize, f64), b| a.1.total_cmp(&b.1))
    }

    /// Adds a view's clones: new columns on every row, then new rows.
    fn add_view(&mut self, look: usize, unit: usize) -> usize {
        self.views.push((look, unit));
        let (old, new) = (self.size() - self.s.clones, self.size());
        for m in 0..self.s.motors {
            for i in 0..old {
                for _ in old..new {
                    let c = self.s.jitter * self.rng.unit();
                    self.counts[m][i].push(c);
                    self.sums[m][i] += c;
                }
            }
            for i in old..new {
                let row: Vec<f64> = (0..new)
                    .map(|j| {
                        let c = self.s.jitter * self.rng.unit();
                        if i == j { c + self.s.persist } else { c }
                    })
                    .collect();
                self.sums[m].push(row.iter().sum());
                self.counts[m].push(row);
            }
        }
        self.belief.resize(new, 0.0);
        if let Some(tag) = &mut self.tag {
            tag.belief.resize(new, 0.0);
        }
        for t in &mut self.traces {
            t.belief.resize(new, 0.0);
        }
        self.views.len() - 1
    }

    /// Clone `j`'s own forecast that `motor` shows `view`.
    fn forecast_of(&self, j: usize, motor: usize, view: usize) -> f64 {
        let row = &self.counts[motor][j];
        row[self.span(view)].iter().sum::<f64>() / self.sums[motor][j]
    }

    /// Credit for each transition from `belief` by `motor` into `view`'s
    /// clones, each target weighted by `score`, normalised to sum 1.
    /// Entries are (from, to, amount).
    fn credit_into(
        &self,
        belief: &[f64],
        motor: usize,
        view: usize,
        score: impl Fn(usize) -> f64,
    ) -> Vec<(usize, usize, f64)> {
        let span = self.span(view);
        let scores: Vec<f64> = span.clone().map(&score).collect();
        let mut credit = Vec::new();
        for (i, &b) in belief.iter().enumerate().filter(|&(_, &b)| b > 0.0) {
            let (row, sum) = (&self.counts[motor][i], self.sums[motor][i]);
            for (j, s) in span.clone().zip(&scores) {
                credit.push((i, j, b * row[j] / sum * s));
            }
        }
        let total: f64 = credit.iter().map(|c| c.2).sum();
        if total <= f64::MIN_POSITIVE {
            return Vec::new();
        }
        credit.iter().map(|&(i, j, x)| (i, j, x / total)).collect()
    }

    fn step_traced(&mut self, tr: Trace, last: usize, motor: usize, view: usize) {
        let last_ring = self.views[last].1;
        let next_ring = self.views[view].1;
        let mut next_traces = Vec::new();
        for mut entry in std::mem::take(&mut self.traces) {
            if self.views[entry.view].1 != last_ring {
                continue;
            }
            if view == entry.from_view && next_ring == last_ring {
                entry.weight *= tr.decay;
                if entry.weight >= TRACE_MIN_WEIGHT {
                    next_traces.push(entry);
                }
                continue;
            }
            let raw: Vec<f64> = self
                .span(entry.view)
                .map(|j| self.forecast_of(j, motor, view))
                .collect();
            let min_s = raw.iter().copied().fold(f64::INFINITY, f64::min);
            let max_s = raw.iter().copied().fold(0.0_f64, f64::max);
            let span_start = self.span(entry.view).start;
            if max_s > min_s + 1e-6 {
                let credit: Vec<(usize, usize, f64)> = self
                    .credit_into(&entry.belief, entry.motor, entry.view, |j| {
                        (raw[j - span_start] - min_s).max(0.0)
                    })
                    .into_iter()
                    .map(|(i, j, x)| (i, j, x * entry.weight))
                    .collect();
                self.add(entry.motor, credit);
            } else if !tr.skip_flat {
                let credit: Vec<(usize, usize, f64)> = self
                    .credit_into(&entry.belief, entry.motor, entry.view, |j| {
                        raw[j - span_start]
                    })
                    .into_iter()
                    .map(|(i, j, x)| (i, j, x * entry.weight))
                    .collect();
                self.add(entry.motor, credit);
            }

            entry.weight *= tr.decay;
            if entry.weight >= TRACE_MIN_WEIGHT && next_ring == self.views[entry.view].1 {
                next_traces.push(entry);
            }
        }
        if next_traces.len() >= MAX_TRACES {
            next_traces.drain(..next_traces.len() + 1 - MAX_TRACES);
        }
        next_traces.push(TraceTag {
            from_view: last,
            belief: self.belief.clone(),
            motor,
            view,
            weight: 1.0,
        });
        self.traces = next_traces;
    }

    fn add(&mut self, motor: usize, credit: Vec<(usize, usize, f64)>) {
        let floor = self
            .trace
            .filter(|_| self.s.ring > 0)
            .map_or(0.0, |t| t.floor);
        for (i, j, x) in credit {
            self.counts[motor][i][j] += x;
            self.sums[motor][i] += x;
            if let Some(cap) = self.cap.filter(|&c| self.sums[motor][i] > c) {
                let k = cap / self.sums[motor][i];
                if floor > 0.0 {
                    let mut new_sum = 0.0;
                    for c in &mut self.counts[motor][i] {
                        *c = (*c * k).max(floor);
                        new_sum += *c;
                    }
                    self.sums[motor][i] = new_sum;
                } else {
                    self.counts[motor][i].iter_mut().for_each(|c| *c *= k);
                    self.sums[motor][i] = cap;
                }
            }
        }
    }

    /// `forecast` kept to `view`'s clones and normalised; uniform over them
    /// when the forecast gave the view nothing.
    fn narrow(&self, forecast: Vec<f64>, view: usize) -> Vec<f64> {
        let span = self.span(view);
        let total: f64 = forecast[span.clone()].iter().sum();
        if total <= f64::MIN_POSITIVE {
            return self.uniform(view);
        }
        let mut out = vec![0.0; forecast.len()];
        for j in span {
            out[j] = forecast[j] / total;
        }
        out
    }

    fn uniform(&self, view: usize) -> Vec<f64> {
        let mut out = vec![0.0; self.size()];
        for j in self.span(view) {
            out[j] = 1.0 / self.s.clones as f64;
        }
        out
    }

    fn span(&self, view: usize) -> std::ops::Range<usize> {
        view * self.s.clones..(view + 1) * self.s.clones
    }
}

/// Index of the active (largest) ring unit; 0 with no ring.
fn active(ring: &[f64]) -> usize {
    (0..ring.len())
        .max_by(|&a, &b| ring[a].total_cmp(&ring[b]))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            look: 2,
            ring: 0,
            motors: 2,
            clones: 4,
            recruit: 0.5,
            persist: 1.0,
            jitter: 0.001,
        }
    }

    #[test]
    fn recruits_a_view_per_distinct_look_and_merges_near_ones() {
        let mut c = Clones::new(settings(), 1);
        c.step(0, &[1.0, 1.0]);
        c.step(0, &[1.1, 0.9]);
        c.step(0, &[-1.0, 1.0]);
        assert_eq!(c.views(), 2);
        assert_eq!(c.size(), 8);
        let total: f64 = c.belief().iter().sum();
        assert!((total - 1.0).abs() < 1e-12);
    }

    #[test]
    fn ring_unit_splits_views_of_one_look() {
        let s = Settings {
            ring: 2,
            ..settings()
        };
        let mut c = Clones::new(s, 1);
        c.step(0, &[1.0, 1.0, 1.0, 0.0]);
        c.step(0, &[1.0, 1.0, 0.0, 1.0]);
        assert_eq!(c.views(), 2);
        let p = c.expected(c.belief());
        assert_eq!(&p[2..], &[0.0, 1.0]);
    }

    #[test]
    fn track_moves_the_belief_and_learns_nothing() {
        let mut c = Clones::new(settings(), 1);
        c.step(0, &[1.0, 1.0]);
        c.step(0, &[-1.0, 1.0]);
        let mut frozen = c.clone();
        frozen.restart(&[1.0, 1.0]);
        let before = frozen.clone();
        frozen.track(0, &[-1.0, 1.0]);
        assert_eq!(frozen.counts, before.counts);
        assert_eq!(frozen.looks, before.looks);
        assert_eq!(frozen.views, before.views);
        let on: f64 = frozen.belief()[c.span(1)].iter().sum();
        assert!((on - 1.0).abs() < 1e-12);
        frozen.track(0, &[9.0, 9.0]);
        assert_eq!(frozen.views(), 2);
    }

    #[test]
    fn weights_are_row_shares_of_the_first_clones() {
        let mut c = Clones::new(settings(), 1);
        c.step(0, &[1.0, 1.0]);
        c.step(0, &[-1.0, 1.0]);
        let w = c.weights(4, &[0, 1]);
        assert_eq!(w.len(), 2 * 4 * 4);
        assert!(w.iter().all(|&x| x > 0.0 && x < 1.0));
        assert_eq!(c.weights(99, &[1]).len(), 8 * 8);
        assert!(c.weights(4, &[]).is_empty());
        let fresh = Clones::new(settings(), 1);
        assert_eq!(fresh.mass(4, &[0]), 0.0);
        let before = c.mass(8, &[0]);
        c.step(0, &[-1.0, 1.0]);
        assert!((c.mass(8, &[0]) - before - 1.0).abs() < 1e-9);
    }

    #[test]
    fn cap_fades_old_counts_and_none_keeps_them() {
        let run = |cap| {
            let mut c = Clones::new(settings(), 1).with_cap(cap);
            for _ in 0..50 {
                c.step(0, &[1.0, 1.0]);
            }
            c
        };
        let (free, capped) = (run(None), run(Some(5.0)));
        assert!(free.sums[0][0] > 8.0);
        assert!((capped.sums[0][0] - 5.0).abs() < 1e-9);
        let w: f64 = capped.counts[0][0].iter().sum();
        assert!((w - 5.0).abs() < 1e-9);
    }

    #[test]
    fn expected_is_zero_before_any_view() {
        let c = Clones::new(settings(), 1);
        assert_eq!(c.expected(&[]), vec![0.0, 0.0]);
    }

    /// A ring of four places A B A C; motor 0 moves on, motor 1 stays.
    /// From an A, what comes next depends on which A it is, which only the
    /// view before it told. After learning, moves from either A are
    /// predicted: the belief holds which A it is through the stays.
    #[test]
    fn learns_to_tell_look_alikes_apart() {
        let looks = [[1.0, 1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]];
        let mut c = Clones::new(settings(), 3);
        let mut rng = Rng::new(9);
        let mut at = 0;
        c.step(1, &looks[at]);
        let (mut hits, mut moves) = (0, 0);
        for t in 0..4_000 {
            let motor = if rng.chance(0.4) { 0 } else { 1 };
            let guess = c.expected(&c.forecast(c.belief(), motor));
            if motor == 0 {
                at = (at + 1) % 4;
            }
            if t >= 3_000 && motor == 0 {
                moves += 1;
                hits += usize::from(guess == looks[at]);
            }
            c.step(motor, &looks[at]);
        }
        assert!(hits as f64 > 0.95 * moves as f64, "hits {hits} of {moves}");
    }

    #[test]
    fn trace_off_and_ringless_match_plain_clones_bit_for_bit() {
        let mut rng = Rng::new(77);
        let steps: Vec<(usize, [f64; 4])> = (0..300)
            .map(|_| {
                let m = rng.below(2);
                let l = if rng.chance(0.5) { 1.0 } else { -1.0 };
                let r = if rng.chance(0.5) {
                    [1.0, 0.0]
                } else {
                    [0.0, 1.0]
                };
                (m, [l, -l, r[0], r[1]])
            })
            .collect();

        let s_ring = Settings {
            ring: 2,
            ..settings()
        };
        let mut plain = Clones::new(s_ring, 5).with_cap(Some(10.0));
        let mut explicit_none = Clones::new(s_ring, 5).with_cap(Some(10.0)).with_trace(None);
        for &(m, ref p) in &steps {
            plain.step(m, p);
            explicit_none.step(m, p);
        }
        assert_eq!(plain, explicit_none);

        // Ringless (`ring == 0`) ignores `trace` and matches plain 1-step Tag.
        let mut plain_ringless = Clones::new(settings(), 5).with_cap(Some(10.0));
        let mut traced_ringless = Clones::new(settings(), 5)
            .with_cap(Some(10.0))
            .with_trace(Some(Trace::TUNED));
        for &(m, ref p) in &steps {
            plain_ringless.step(m, &p[..2]);
            traced_ringless.step(m, &p[..2]);
        }
        assert_eq!(plain_ringless.counts, traced_ringless.counts);
        assert_eq!(plain_ringless.belief, traced_ringless.belief);
    }

    #[test]
    fn trace_defers_same_ring_bounce_and_expires_on_ring_change_or_cut() {
        let s = Settings {
            look: 2,
            ring: 2,
            motors: 3,
            clones: 4,
            recruit: 0.2,
            persist: 1.0,
            jitter: 0.001,
        };
        let v0 = [1.0, 0.0, 1.0, 0.0]; // ring 0 (plain)
        let v1 = [-1.0, 0.0, 1.0, 0.0]; // ring 0 (bump)
        let v2 = [0.0, 1.0, 0.0, 1.0]; // ring 1 (turned: target A)
        let v3 = [0.0, -1.0, 0.0, 1.0]; // ring 1 (turned: target B)

        let tr = Trace {
            decay: 0.8,
            floor: 1e-3,
            skip_flat: false,
        };
        let mut c = Clones::new(s, 7).with_cap(Some(5.0)).with_trace(Some(tr));
        // Recruit all four views: 0=v0(r0), 1=v1(r0), 2=v2(r1), 3=v3(r1).
        c.start(&v0);
        c.step(0, &v1);
        c.step(2, &v2);
        c.step(2, &v3);
        assert_eq!(c.views(), 4);

        // Set equal baseline outgoing rows for v1's clones (4..8) on motor 2, then give
        // clone 4 higher forecast into v2 (span 8..12) so lateral contrast `s_j - min_s`
        // zeroes clones 5..8 and gives all credit to clone 4.
        for j in 4..8 {
            c.counts[2][j].fill(0.01);
            c.counts[2][j][j] = 1.0;
            if j == 4 {
                c.counts[2][j][8] = 4.0;
            }
            c.sums[2][j] = c.counts[2][j].iter().sum();
        }

        c.cut(&v0);
        assert!(c.traces.is_empty());

        // Step v0 --m0--> v1 (ring 0 -> ring 0), then bounce back v1 --m1--> v0 (ring 0 -> ring 0).
        let before_m0 = c.counts[0].clone();
        c.step(0, &v1);
        assert_eq!(c.traces.len(), 1);
        c.step(1, &v0);
        // Bounce-back `v0 -> v1 -> v0` at same ring defers scoring `m0` and decays weight to 0.8!
        assert_eq!(
            c.counts[0], before_m0,
            "bounce-back must defer scoring v0->v1"
        );
        assert_eq!(c.traces.len(), 2);
        assert!((c.traces[0].weight - 0.8).abs() < 1e-12);

        // Now turn v0 --m2--> v2 (ring 0 -> ring 1): scores the deferred v0->v1 trace toward clone 4,
        // and expires all ring-0 traces leaving only the new v0->v2 trace!
        c.step(2, &v2);
        let gain_clone4: f64 = (0..4).map(|i| c.counts[0][i][4] - before_m0[i][4]).sum();
        let gain_others: f64 = (0..4)
            .flat_map(|i| (5..8).map(move |j| (i, j)))
            .map(|(i, j)| c.counts[0][i][j] - before_m0[i][j])
            .sum();
        assert!(
            (gain_clone4 - 0.8).abs() < 1e-12 && gain_others.abs() < 1e-12,
            "contrastive trace must credit clone 4 ({gain_clone4}) over min-forecast clones ({gain_others})"
        );
        assert_eq!(
            c.traces.len(),
            1,
            "ring-0 traces must expire on turn to ring 1"
        );

        // Verify `cut` clears traces and `floor` clamping under `cap = 5.0` keeps rescaled rows >= `floor`.
        c.cut(&v2);
        assert!(c.traces.is_empty());
        for _ in 0..40 {
            c.step(2, &v2);
        }
        assert!(
            (8..12).any(|r| c.counts[2][r].iter().all(|&x| x >= tr.floor)),
            "rescaled rows under cap must clamp entries to >= floor"
        );
    }

    #[test]
    fn flat_contrast_exit_leaves_counts_untouched_when_skip_flat_is_on() {
        let s = Settings {
            look: 2,
            ring: 2,
            motors: 3,
            clones: 4,
            recruit: 0.2,
            persist: 1.0,
            jitter: 0.001,
        };
        let v0 = [1.0, 0.0, 1.0, 0.0];
        let v1 = [-1.0, 0.0, 1.0, 0.0];
        let v2 = [0.0, 1.0, 0.0, 1.0];

        let run = |skip_flat: bool| {
            let tr = Trace {
                decay: 0.9,
                floor: 1e-4,
                skip_flat,
            };
            let mut c = Clones::new(s, 11).with_cap(Some(10.0)).with_trace(Some(tr));
            c.start(&v0);
            c.step(0, &v1);
            c.step(2, &v2);
            // Give every clone of v1 (4..8) identical outgoing forecast into v2 (8..12)
            // so `max_s == min_s` (zero within-view contrast).
            for j in 4..8 {
                c.counts[2][j].fill(0.25);
                c.sums[2][j] = c.counts[2][j].iter().sum();
            }
            c.cut(&v0);
            let before = c.counts[0].clone();
            c.step(0, &v1);
            c.step(2, &v2);
            (before, c.counts[0].clone())
        };

        let (before_flat, after_flat) = run(false);
        assert_ne!(
            before_flat, after_flat,
            "skip_flat=false injects uniform fallback credit on zero-contrast exit"
        );
        let (before_skip, after_skip) = run(true);
        assert_eq!(
            before_skip, after_skip,
            "skip_flat=true must skip count dilution when max_s <= min_s + 1e-6"
        );
    }
}
