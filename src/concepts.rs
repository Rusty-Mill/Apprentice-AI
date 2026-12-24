//! Concepts: inspectable categories over the physics network's hidden
//! activity (card #1187, D217-D219). Read-only: a concept layer *watches* a
//! life; nothing it learns reaches behaviour.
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

use serde::Serialize;

use crate::agent::{Agent, RandomAgent};
use crate::body::Action;
use crate::model::{BY_KIND, KINDS, kind};
use crate::network::{Learning, Net, NetError};
use crate::physics::{INPUTS, OUTPUTS, input, target};
use crate::sim::{Config, Sim, SimError};
use crate::world::Cell;

/// Fixed settings, disclosed in docs/concepts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Squared distance beyond which a step recruits a new concept.
    pub recruit: f64,
    /// Most concepts; past it the nearest always wins.
    pub cap: usize,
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

impl Ledger {
    /// Notes that concept `id` won on a step whose view was `view`.
    pub fn record(&mut self, id: usize, wins: u64, view: &[Cell]) {
        if self.rows.len() <= id {
            self.rows.resize(id + 1, Row::default());
        }
        let r = &mut self.rows[id];
        let centre = kind(view[view.len() / 2]);
        if let Some(a) = r.anchor {
            r.later += 1;
            r.kept += u64::from(a == centre);
        }
        r.centre[centre] += 1;
        r.dominant[dominant(view).unwrap_or(KINDS)] += 1;
        if r.anchor.is_none() && wins >= SETTLE {
            r.anchor = majority(&r.centre);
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

    /// Of later wins of settled concepts, the share that kept the anchor.
    pub fn stability(&self) -> Option<f64> {
        let (kept, later) = self
            .rows
            .iter()
            .fold((0, 0), |(k, l), r| (k + r.kept, l + r.later));
        (later > 0).then_some(kept as f64 / later as f64)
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
    pub snapshots: Vec<Snapshot>,
}

impl Watcher {
    pub fn new(s: Settings, every: u64) -> Self {
        Self {
            concepts: Concepts::new(s),
            ledger: Ledger::default(),
            every,
            snapshots: Vec::new(),
        }
    }

    /// One step: `hidden` goes to the learner, `view` only to the ledger.
    pub fn step(&mut self, step: u64, hidden: &[f64], view: &[Cell]) {
        let id = self.concepts.win(hidden, step);
        self.ledger.record(id, self.concepts.list[id].wins, view);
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

/// Everything a life can go wrong with.
#[derive(Debug)]
pub enum Error {
    Net(NetError),
    Sim(SimError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Net(e) => write!(f, "{e:?}"),
            Self::Sim(e) => write!(f, "{e:?}"),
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
        assert_eq!(c.win(&[0.0, 0.0], 0), 0);
        assert_eq!(c.win(&[0.2, 0.0], 1), 0);
        assert_eq!(c.win(&[3.0, 0.0], 2), 1);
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
