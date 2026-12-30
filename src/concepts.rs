//! Concepts: inspectable categories over the physics network's hidden
//! activity (card #1187, D217-D220, D246, D248). Read-only: a concept layer
//! *watches* a life; nothing it learns reaches behaviour.
//!
//! A concept is a prototype of hidden activity: a centroid, a win count and
//! birth/last-win steps. No concept is named or typed (D7, D8): names are
//! labels (`c<id>`), never claims (D19). Learning is local and online, the
//! rule `clones.rs` uses for looks: a step recruits a concept when none is
//! within `recruit` (squared distance), else the nearest moves to the
//! running mean of what it has won. No random draws, no backprop. Units are
//! never merged or deleted, so forgetting stays visible.
//!
//! Ground truth (the cells in view) goes only to the [`Ledger`], which
//! scores concepts offline; [`Concepts`] never sees it (D16).

use std::thread;

use serde::Serialize;

use crate::agent::{Agent, RandomAgent};
use crate::body::Action;
use crate::model::{BY_KIND, KINDS, kind};
use crate::network::{Learning, Net, NetError};
use crate::physics::{INPUTS, OUTPUTS, input, target};
use crate::sim::{Config, Sim, SimError};
use crate::world::Cell;

/// Default steps in World 1 (`seed`) and World 2 (`seed + 10_000`) (D218-D220).
pub const FIRST_STEPS: usize = 3_000;
pub const NEW_STEPS: usize = 1_000;

/// Fixed settings, disclosed in docs/concepts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Squared distance beyond which a step recruits a new concept.
    pub recruit: f64,
    /// Most concepts; past it the nearest always wins.
    pub cap: usize,
}

impl Settings {
    /// Settings chosen on spent seeds 101-110 (D220, updated to cap 80 in D248).
    pub const PINNED: Self = Self {
        recruit: 2.0,
        cap: 80,
    };
}

/// One run's settings and phase lengths, shared by every seed (D246, D248).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Life {
    pub settings: Settings,
    pub first: usize,
    pub new: usize,
}

impl Life {
    /// The frozen candidate for card #1187 (D217-D220, D246, D248).
    pub const PINNED: Self = Self {
        settings: Settings::PINNED,
        first: FIRST_STEPS,
        new: NEW_STEPS,
    };
}

/// One category: what it is centred on and how often it has won.
#[derive(Debug, Clone, PartialEq)]
pub struct Concept {
    pub centroid: Vec<f64>,
    pub wins: u64,
    pub born: u64,
    pub last: u64,
}

/// The learner. Sees hidden activity only.
#[derive(Debug, Clone, PartialEq)]
pub struct Concepts {
    s: Settings,
    list: Vec<Concept>,
}

fn dist(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum()
}

impl Concepts {
    pub fn new(s: Settings) -> Self {
        Self {
            s,
            list: Vec::new(),
        }
    }

    pub fn list(&self) -> &[Concept] {
        &self.list
    }

    /// Nearest learned concept to `hidden` without recruiting or changing
    /// counts or centroids (D249, D252); `None` before any concept exists.
    pub fn nearest(&self, hidden: &[f64]) -> Option<usize> {
        self.list
            .iter()
            .enumerate()
            .map(|(i, c)| (i, dist(&c.centroid, hidden)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Learns from `hidden` at `step`; returns the concept it fell under.
    pub fn win(&mut self, hidden: &[f64], step: u64) -> usize {
        let nearest = self
            .list
            .iter()
            .enumerate()
            .map(|(i, c)| (i, dist(&c.centroid, hidden)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let id = match nearest {
            Some((i, d)) if d <= self.s.recruit || self.list.len() >= self.s.cap => i,
            _ => {
                self.list.push(Concept {
                    centroid: hidden.to_vec(),
                    wins: 0,
                    born: step,
                    last: step,
                });
                self.list.len() - 1
            }
        };
        let c = &mut self.list[id];
        c.wins += 1;
        c.last = step;
        let n = c.wins as f64;
        for (w, x) in c.centroid.iter_mut().zip(hidden) {
            *w += (x - *w) / n;
        }
        id
    }
}

/// Wins after which a concept's majority is anchored for the stability score.
pub const SETTLE: u64 = 50;

/// Per-concept truth tallies, indexed by [`kind`]; offline scoring only.
#[derive(Debug, Clone, Default, PartialEq)]
struct Row {
    centre: [u64; KINDS],
    /// Most common non-empty kind in view; the last slot is "all empty".
    dominant: [u64; KINDS + 1],
    /// Majority centre kind once settled, and later wins that kept/broke it.
    anchor: Option<usize>,
    kept: u64,
    later: u64,
    kept_w1: u64,
    later_w1: u64,
    kept_w2: u64,
    later_w2: u64,
    /// Diagnostic view-truth anchor once settled (reported alongside M2, D246).
    anchor_view: Option<usize>,
    kept_view: u64,
    later_view: u64,
    kept_view_w1: u64,
    later_view_w1: u64,
    kept_view_w2: u64,
    later_view_w2: u64,
}

fn majority(t: &[u64]) -> Option<usize> {
    (0..t.len()).filter(|&k| t[k] > 0).max_by_key(|&k| t[k])
}

/// The cells of a view that are not empty, most common first kind.
fn dominant(view: &[Cell]) -> Option<usize> {
    let mut t = [0u64; KINDS];
    view.iter()
        .filter(|&&c| c != Cell::Empty)
        .for_each(|&c| t[kind(c)] += 1);
    majority(&t)
}

/// Which hidden truth a step is scored on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Truth {
    /// The kind of the square the body stands on.
    Centre,
    /// The commonest non-empty kind in view, or none.
    View,
}

impl Truth {
    fn tally(self, r: &Row) -> &[u64] {
        match self {
            Self::Centre => &r.centre,
            Self::View => &r.dominant,
        }
    }
}

/// Hidden ground truth, kept apart from the learner.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ledger {
    rows: Vec<Row>,
}

fn ratio(kept: u64, later: u64) -> Option<f64> {
    (later > 0).then_some(kept as f64 / later as f64)
}

impl Ledger {
    /// Notes that concept `id` won on a step whose view was `view`.
    pub fn record(&mut self, id: usize, wins: u64, view: &[Cell]) {
        self.record_at(id, wins, view, true);
    }

    /// [`Ledger::record`] tagging whether the step fell in World 1 (`in_first`)
    /// or after the world change (`!in_first`), for per-world stability reporting.
    pub fn record_at(&mut self, id: usize, wins: u64, view: &[Cell], in_first: bool) {
        if self.rows.len() <= id {
            self.rows.resize(id + 1, Row::default());
        }
        let r = &mut self.rows[id];
        let centre = kind(view[view.len() / 2]);
        let dom = dominant(view).unwrap_or(KINDS);
        if let Some(a) = r.anchor {
            r.later += 1;
            let hit = u64::from(a == centre);
            r.kept += hit;
            if in_first {
                r.later_w1 += 1;
                r.kept_w1 += hit;
            } else {
                r.later_w2 += 1;
                r.kept_w2 += hit;
            }
        }
        if let Some(av) = r.anchor_view {
            r.later_view += 1;
            let hit_v = u64::from(av == dom);
            r.kept_view += hit_v;
            if in_first {
                r.later_view_w1 += 1;
                r.kept_view_w1 += hit_v;
            } else {
                r.later_view_w2 += 1;
                r.kept_view_w2 += hit_v;
            }
        }
        r.centre[centre] += 1;
        r.dominant[dom] += 1;
        if r.anchor.is_none() && wins >= SETTLE {
            r.anchor = majority(&r.centre);
        }
        if r.anchor_view.is_none() && wins >= SETTLE {
            r.anchor_view = majority(&r.dominant);
        }
    }

    /// Win-weighted share of steps that match their concept's majority
    /// truth under `truth`; `None` before any step.
    pub fn purity(&self, truth: Truth) -> Option<f64> {
        let (hit, all) = self.rows.iter().fold((0, 0), |(h, a), r| {
            let t = truth.tally(r);
            (
                h + t.iter().max().copied().unwrap_or(0),
                a + t.iter().sum::<u64>(),
            )
        });
        (all > 0).then_some(hit as f64 / all as f64)
    }

    /// Purity of one concept holding everything: the commonest truth's share.
    /// A concept layer must beat it to say anything.
    pub fn base_rate(&self, truth: Truth) -> Option<f64> {
        let mut t = [0u64; KINDS + 1];
        for r in &self.rows {
            for (a, b) in t.iter_mut().zip(truth.tally(r)) {
                *a += b;
            }
        }
        let all: u64 = t.iter().sum();
        (all > 0).then(|| t.iter().max().copied().unwrap_or(0) as f64 / all as f64)
    }

    /// Of later wins of settled concepts, the share that kept the centre anchor.
    pub fn stability(&self) -> Option<f64> {
        let (kept, later) = self
            .rows
            .iter()
            .fold((0, 0), |(k, l), r| (k + r.kept, l + r.later));
        ratio(kept, later)
    }

    /// Centre-anchor stability restricted to World 1 (`true`) or World 2 (`false`).
    pub fn stability_in(&self, in_first: bool) -> Option<f64> {
        let (kept, later) = self.rows.iter().fold((0, 0), |(k, l), r| {
            if in_first {
                (k + r.kept_w1, l + r.later_w1)
            } else {
                (k + r.kept_w2, l + r.later_w2)
            }
        });
        ratio(kept, later)
    }

    /// Diagnostic view-anchor stability over all post-[`SETTLE`] wins (D246).
    pub fn stability_view(&self) -> Option<f64> {
        let (kept, later) = self
            .rows
            .iter()
            .fold((0, 0), |(k, l), r| (k + r.kept_view, l + r.later_view));
        ratio(kept, later)
    }

    /// Diagnostic view-anchor stability in World 1 (`true`) or World 2 (`false`).
    pub fn stability_view_in(&self, in_first: bool) -> Option<f64> {
        let (kept, later) = self.rows.iter().fold((0, 0), |(k, l), r| {
            if in_first {
                (k + r.kept_view_w1, l + r.later_view_w1)
            } else {
                (k + r.kept_view_w2, l + r.later_view_w2)
            }
        });
        ratio(kept, later)
    }

    /// Concept counts by view-truth majority (`Food`, `Wall`, `Hazard`, `Empty`/all-empty).
    pub fn view_majority_counts(&self, total_concepts: usize) -> [usize; 4] {
        let mut counts = [0usize; 4];
        for id in 0..total_concepts {
            match self.rows.get(id).and_then(|r| majority(&r.dominant)) {
                Some(k) if k == kind(Cell::Food) => counts[0] += 1,
                Some(k) if k == kind(Cell::Wall) => counts[1] += 1,
                Some(k) if k == kind(Cell::Hazard) => counts[2] += 1,
                _ => counts[3] += 1,
            }
        }
        counts
    }
}

/// One concept as a page reads it.
#[derive(Debug, Clone, Serialize)]
pub struct Card {
    pub id: usize,
    /// A label, `c<id>`: never a claim (D19).
    pub name: String,
    pub wins: u64,
    pub share: f64,
    pub born: u64,
    pub last: u64,
    /// Hidden units with the largest centroid values, strongest first.
    pub drivers: Vec<usize>,
    /// Commonest non-empty kind in view across its wins ("None": all empty), and its share.
    pub majority: Option<String>,
    pub purity: f64,
    pub centroid: Vec<f64>,
}

/// The concepts at one moment.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub step: u64,
    pub purity: Option<f64>,
    pub purity_view: Option<f64>,
    pub base_view: Option<f64>,
    pub stability: Option<f64>,
    pub cards: Vec<Card>,
}

fn drivers(centroid: &[f64]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..centroid.len()).collect();
    idx.sort_by(|&a, &b| centroid[b].total_cmp(&centroid[a]));
    idx.truncate(3);
    idx
}

/// Watches a life: learner, ledger and snapshots every `every` steps.
#[derive(Debug, Clone)]
pub struct Watcher {
    concepts: Concepts,
    ledger: Ledger,
    every: u64,
    split: Option<u64>,
    pub snapshots: Vec<Snapshot>,
}

impl Watcher {
    pub fn new(s: Settings, every: u64) -> Self {
        Self {
            concepts: Concepts::new(s),
            ledger: Ledger::default(),
            every,
            split: None,
            snapshots: Vec::new(),
        }
    }

    /// Marks `first` as the step where World 1 ends and World 2 begins.
    pub fn with_split(mut self, first: u64) -> Self {
        self.split = Some(first);
        self
    }

    /// One step: `hidden` goes to the learner, `view` only to the ledger.
    pub fn step(&mut self, step: u64, hidden: &[f64], view: &[Cell]) {
        let id = self.concepts.win(hidden, step);
        let in_first = self.split.is_none_or(|first| step < first);
        self.ledger
            .record_at(id, self.concepts.list[id].wins, view, in_first);
        if self.every > 0 && (step + 1).is_multiple_of(self.every) {
            self.snapshots.push(self.snapshot(step + 1));
        }
    }

    pub fn concepts(&self) -> &Concepts {
        &self.concepts
    }

    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    pub fn snapshot(&self, step: u64) -> Snapshot {
        let total: u64 = self.concepts.list.iter().map(|c| c.wins).sum();
        let cards = self
            .concepts
            .list
            .iter()
            .enumerate()
            .map(|(id, c)| {
                let row = self.ledger.rows.get(id);
                let top = row.and_then(|r| majority(&r.dominant));
                let n = row.map_or(0, |r| r.dominant.iter().sum::<u64>());
                Card {
                    id,
                    name: format!("c{id}"),
                    wins: c.wins,
                    share: c.wins as f64 / total.max(1) as f64,
                    born: c.born,
                    last: c.last,
                    drivers: drivers(&c.centroid),
                    majority: top
                        .map(|k| BY_KIND.get(k).map_or("None".into(), |c| format!("{c:?}"))),
                    purity: top
                        .zip(row)
                        .map_or(0.0, |(k, r)| r.dominant[k] as f64 / n.max(1) as f64),
                    centroid: c.centroid.clone(),
                }
            })
            .collect();
        Snapshot {
            step,
            purity: self.ledger.purity(Truth::Centre),
            purity_view: self.ledger.purity(Truth::View),
            base_view: self.ledger.base_rate(Truth::View),
            stability: self.ledger.stability(),
            cards,
        }
    }
}

/// One seed's offline summary at `step = first + new`, for judging and CSV export (D246).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeedRow {
    pub seed: u64,
    pub concepts: usize,
    pub purity_view: Option<f64>,
    pub base_view: Option<f64>,
    pub purity_centre: Option<f64>,
    pub base_centre: Option<f64>,
    pub stability: Option<f64>,
    pub stability_w1: Option<f64>,
    pub stability_w2: Option<f64>,
    pub stability_view: Option<f64>,
    pub stability_view_w1: Option<f64>,
    pub stability_view_w2: Option<f64>,
    pub food_concepts: usize,
    pub wall_concepts: usize,
    pub hazard_concepts: usize,
    pub empty_concepts: usize,
    pub bit_identical: bool,
}

impl SeedRow {
    /// M1a per-seed raw view-purity lift over the one-concept base rate.
    pub fn view_lift(&self) -> f64 {
        self.purity_view.unwrap_or(0.0) - self.base_view.unwrap_or(0.0)
    }

    /// M1b per-seed pass: at least one Food-majority and one Wall-majority concept.
    pub fn has_food_and_wall(&self) -> bool {
        self.food_concepts >= 1 && self.wall_concepts >= 1
    }
}

/// Everything a life can go wrong with.
#[derive(Debug)]
pub enum Error {
    Net(NetError),
    Sim(SimError),
    Panicked,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Net(e) => write!(f, "{e:?}"),
            Self::Sim(e) => write!(f, "{e:?}"),
            Self::Panicked => write!(f, "a worker thread panicked"),
        }
    }
}

impl std::error::Error for Error {}

/// The physics network as `bin network` shapes it (docs/network): two
/// hidden layers of 64, local predictive coding.
pub fn net(seed: u64) -> Result<Net, Error> {
    let pc = Learning::PredictiveCoding {
        rounds: 20,
        step: 0.2,
        precision: 100.0,
    };
    Net::new(&[INPUTS, 64, 64, OUTPUTS], 0.05, pc, seed).map_err(Error::Net)
}

/// Lives `first` steps in a world and `new` in another (seed + 10000) with
/// a random body, training the network on what happens. A watcher, if
/// given, is shown the hidden activity and view before each step; it never
/// changes the life. Returns the network's parameters at the end.
pub fn life(
    seed: u64,
    first: usize,
    new: usize,
    mut watch: Option<&mut Watcher>,
) -> Result<Vec<f64>, Error> {
    let mut net = net(seed)?;
    let mut body = RandomAgent::new(seed);
    let mut t = 0u64;
    for (world, steps) in [(seed, first), (seed + 10_000, new)] {
        let mut sim = Sim::new(Config::default(), world).map_err(Error::Sim)?;
        for _ in 0..steps {
            let obs = sim.observe();
            let action: Action = body.act(&obs);
            let x = input(&obs, action);
            if let Some(w) = watch.as_deref_mut() {
                w.step(t, &net.hidden(&x), &obs.view);
            }
            let outcome = sim.step(action);
            t += 1;
            if outcome.slept {
                continue;
            }
            let next = sim.observe();
            let change = f64::from(outcome.energy) - f64::from(obs.energy);
            net.learn(&x, &target(&next, change));
        }
    }
    Ok(net.params())
}

fn same_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// Runs watched and unwatched lives on `seed` under `run` and collects the
/// offline [`SeedRow`] summary and M3 bit-identity check (D246).
pub fn evaluate(run: &Life, seed: u64) -> Result<SeedRow, Error> {
    let mut w = Watcher::new(run.settings, 0).with_split(run.first as u64);
    let watched = life(seed, run.first, run.new, Some(&mut w))?;
    let plain = life(seed, run.first, run.new, None)?;
    let concepts = w.concepts().list().len();
    let ledger = w.ledger();
    let [
        food_concepts,
        wall_concepts,
        hazard_concepts,
        empty_concepts,
    ] = ledger.view_majority_counts(concepts);
    Ok(SeedRow {
        seed,
        concepts,
        purity_view: ledger.purity(Truth::View),
        base_view: ledger.base_rate(Truth::View),
        purity_centre: ledger.purity(Truth::Centre),
        base_centre: ledger.base_rate(Truth::Centre),
        stability: ledger.stability(),
        stability_w1: ledger.stability_in(true),
        stability_w2: ledger.stability_in(false),
        stability_view: ledger.stability_view(),
        stability_view_w1: ledger.stability_view_in(true),
        stability_view_w2: ledger.stability_view_in(false),
        food_concepts,
        wall_concepts,
        hazard_concepts,
        empty_concepts,
        bit_identical: same_bits(&plain, &watched),
    })
}

/// [`evaluate`] across `seeds` in parallel, returned sorted ascending by `seed`.
pub fn evaluate_seeds(run: &Life, seeds: &[u64]) -> Result<Vec<SeedRow>, Error> {
    if seeds.is_empty() {
        return Ok(Vec::new());
    }
    let workers = thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = seeds.len().div_ceil(workers).max(1);
    let parts: Vec<Result<Vec<SeedRow>, Error>> = thread::scope(|scope| {
        let handles: Vec<_> = seeds
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(|&s| evaluate(run, s)).collect()))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Err(Error::Panicked)))
            .collect()
    });
    let mut out = Vec::with_capacity(seeds.len());
    for part in parts {
        out.extend(part?);
    }
    out.sort_by_key(|r| r.seed);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Settings = Settings {
        recruit: 0.5,
        cap: 3,
    };

    #[test]
    fn recruits_when_far_and_averages_when_near() {
        let mut c = Concepts::new(S);
        assert_eq!(c.nearest(&[0.0, 0.0]), None);
        assert_eq!(c.win(&[0.0, 0.0], 0), 0);
        assert_eq!(c.win(&[0.2, 0.0], 1), 0);
        assert_eq!(c.win(&[3.0, 0.0], 2), 1);
        let before = c.list().to_vec();
        assert_eq!(c.nearest(&[0.15, 0.0]), Some(0));
        assert_eq!(c.nearest(&[2.8, 0.0]), Some(1));
        assert_eq!(c.list(), before.as_slice());
        assert!((c.list()[0].centroid[0] - 0.1).abs() < 1e-12);
        assert_eq!(
            (c.list()[0].wins, c.list()[0].born, c.list()[0].last),
            (2, 0, 1)
        );
    }

    #[test]
    fn cap_stops_recruiting() {
        let mut c = Concepts::new(Settings {
            recruit: 0.0,
            cap: 2,
        });
        for (i, x) in [0.0, 5.0, 9.0, 1.0].iter().enumerate() {
            c.win(&[*x], i as u64);
        }
        assert_eq!(c.list().len(), 2);
        assert_eq!(c.win(&[8.0], 4), 1);
    }

    #[test]
    fn purity_and_stability_score_against_truth() {
        let mut l = Ledger::default();
        let mut food = [Cell::Empty; 9];
        food[4] = Cell::Food;
        let empty = [Cell::Empty; 9];
        assert_eq!(l.purity(Truth::Centre), None);
        for w in 1..=SETTLE {
            l.record(0, w, &food);
        }
        l.record(0, SETTLE + 1, &food);
        l.record(0, SETTLE + 2, &empty);
        let p = l.purity(Truth::Centre).expect("steps");
        assert!((p - 51.0 / 52.0).abs() < 1e-12);
        assert_eq!(l.stability(), Some(0.5));
    }

    #[test]
    fn world_split_and_view_stability_partition_post_settle_wins() {
        let mut l = Ledger::default();
        let mut food_view = [Cell::Empty; 9];
        food_view[4] = Cell::Food;
        let mut wall_edge = [Cell::Empty; 9];
        wall_edge[0] = Cell::Wall; // centre is Empty, dominant non-empty view is Wall
        for w in 1..=SETTLE {
            l.record_at(0, w, &food_view, true);
        }
        // World 1 post-settle: keeps both centre (Food) and view (Food)
        l.record_at(0, SETTLE + 1, &food_view, true);
        // World 2 post-settle: breaks both centre (Empty != Food) and view (Wall != Food)
        l.record_at(0, SETTLE + 2, &wall_edge, false);
        assert_eq!(l.stability_in(true), Some(1.0));
        assert_eq!(l.stability_in(false), Some(0.0));
        assert_eq!(l.stability(), Some(0.5));
        assert_eq!(l.stability_view_in(true), Some(1.0));
        assert_eq!(l.stability_view_in(false), Some(0.0));
        assert_eq!(l.stability_view(), Some(0.5));
    }

    #[test]
    fn watching_leaves_the_life_unchanged() {
        let plain = life(101, 120, 60, None).expect("life");
        let mut w = Watcher::new(
            Settings {
                recruit: 2.0,
                cap: 40,
            },
            25,
        );
        let watched = life(101, 120, 60, Some(&mut w)).expect("life");
        assert_eq!(plain, watched);
        assert_eq!(w.snapshots.len(), 7);
        assert!(w.snapshots.iter().all(|s| s.step % 25 == 0));
        assert!(!w.concepts().list().is_empty());
    }

    #[test]
    fn evaluate_matches_snapshot_and_verifies_bit_identity() {
        assert_eq!(
            Settings::PINNED,
            Settings {
                recruit: 2.0,
                cap: 80,
            }
        );
        let run = Life {
            settings: Settings::PINNED,
            first: 120,
            new: 60,
        };
        let row = evaluate(&run, 101).expect("evaluate");
        let mut w = Watcher::new(run.settings, 0).with_split(run.first as u64);
        life(101, run.first, run.new, Some(&mut w)).expect("life");
        let snap = w.snapshot((run.first + run.new) as u64);
        assert!(row.bit_identical);
        assert_eq!(row.concepts, snap.cards.len());
        assert_eq!(row.purity_view, snap.purity_view);
        assert_eq!(row.base_view, snap.base_view);
        assert_eq!(row.purity_centre, snap.purity);
        assert_eq!(row.stability, snap.stability);
        assert_eq!(
            row.food_concepts + row.wall_concepts + row.hazard_concepts + row.empty_concepts,
            row.concepts
        );
    }

    #[test]
    fn a_watched_life_is_repeatable() {
        let run = || {
            let mut w = Watcher::new(
                Settings {
                    recruit: 2.0,
                    cap: 40,
                },
                0,
            );
            life(7, 80, 40, Some(&mut w)).expect("life");
            w.concepts().clone()
        };
        assert_eq!(run(), run());
    }
}
