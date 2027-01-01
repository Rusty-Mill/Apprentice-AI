//! Phase 4: an episodic diary, replay in sleep, consolidation and decay.
//!
//! Two stores, as in the design sketch:
//! - **Diary (fast, hippocampus-like).** Every square sensed today, in order,
//!   plus a fast belief per square that tracks the latest sighting. It answers
//!   predictions first.
//! - **Maps (slow, cortex-like).** One predictive-coding map per context
//!   (per world it has lived in). They change only in sleep, when the diary is
//!   replayed into the active map at a low rate. So a map holds how a square
//!   usually is, not how it was last seen: a bush it keeps eating from stays
//!   food in the map even though it was last seen empty.
//!
//! Meals are replayed more than other moments (`meal_replays` extra times
//! each), as rewarding moments are in animal sleep. Without that, a bush is
//! remembered as mostly empty, because it is mostly seen just after a meal.
//!
//! In sleep, squares the diary rehearsed and found as expected grow
//! **stiffer**; squares it did not rehearse **decay** toward the prior, slower
//! the stiffer they are. Decayed squares grow uncertain again, which is what
//! sends a curious apprentice back to look at them.
//!
//! **Contexts.** Each map's fit is a running mean of its prediction error on
//! what is sensed now. When the active map stops fitting and another one fits
//! clearly better (by `Recall::margin`),
//! it recalls that one; when none has fitted for a while, it starts a new map
//! from the active map's prior (general expectations, no particular squares). Before any
//! switch the diary is consolidated into the map it was written in.
//!
//! **Doubt.** Misfit builds doubt and fit drains it, so a few steps that
//! happen to look familiar do not wipe out the evidence of being elsewhere.
//! While in doubt, what it senses is held in the diary rather than written
//! into the map in use, so a strange place cannot be learned into home's map
//! while it is still deciding. Every square is judged by the map, a bush it
//! ate from too: excusing an empty eaten square as "not grown back yet" let
//! strangers pass for home (docs/excuse).
//!
//! A full diary forces a nap: the same consolidation, without world time.
//! Every update is a local delta rule; nothing is trained end to end.
//!
//! **Patterns** (the slowest store, [`crate::patterns`]) learn in sleep from
//! every world how squares change: what a square becomes, given how it last
//! changed and how long ago. They refine the diary's beliefs about squares
//! seen today: a bush eaten an hour ago is expected to have grown back, in a
//! world where the apprentice has never seen that bush grow. A word a mentor
//! says about a square joins its state, with the voice that said it, so
//! patterns can learn what the word
//! foretells ([`WorldModel::hear`]).
//!
//! **Active memory and the gate** (off unless [`Recall::gate`] is set).
//! Every sighting goes first into active memory: the few squares seen most
//! recently, which answer predictions before the diary. Only sightings that
//! long-term memory (patterns, else the map in use) did not see coming are
//! written into the diary: squares it does not know, squares whose error
//! against long-term's guess is above the gate's threshold, and squares it
//! ate from that are waiting to grow back. The rest leave a confirmation:
//! in sleep a confirmed square is rehearsed (it does not fade, and grows
//! stiffer) without being replayed.

use std::collections::{HashMap, HashSet};

use crate::body::{Observation, Said, VIEW, Voice};
use crate::completion::{Completer, CompletionNet};
use crate::model::{
    Belief, PredictiveCoding, Rates, WorldModel, error, kind, most_likely, one_hot,
};
use crate::patterns::{Last, PatternNet, Patterns, group_start};
use crate::rng::Rng;
use crate::world::{Cell, Pos};

/// How the memory consolidates, forgets and recognises contexts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Recall {
    /// Rate at which a replayed sighting moves the map's belief.
    pub consolidation: f64,
    /// Share of the way to the prior an unrehearsed, never-confirmed square
    /// fades per step of absence.
    pub decay: f64,
    /// Steps the diary holds before it forces a nap.
    pub capacity: usize,
    /// Extra replays of each meal in sleep: rewarding moments are rehearsed
    /// more, so a place that fed it is remembered as food.
    pub meal_replays: usize,
    /// Rate of each map's running prediction error.
    pub fit_rate: f64,
    /// A map whose running error is above this does not fit.
    pub misfit: f64,
    /// Sightings a map needs since the last switch before its fit counts, and
    /// sightings without any fitting map before it starts a new one.
    pub settle: usize,
    /// How much lower an old map's running error must be than the active
    /// map's before it is recalled: one dip in a stretch that suits any map
    /// is not enough to go back.
    pub margin: f64,
    /// Whether it learns and uses patterns.
    pub patterns: bool,
    /// Rate at which a replayed sighting moves a pattern.
    pub pattern_rate: f64,
    /// Samples a pattern needs before it predicts.
    pub pattern_min: u32,
    /// Active memory's gate to the diary; `None` writes every sighting.
    pub gate: Option<Gate>,
    /// A network to hold the general patterns (the default since PR #22);
    /// `None` keeps the table.
    pub pattern_net: Option<PatternNet>,
    /// Most diary entries, besides meals, one sleep replays into the map:
    /// the most "surprising". `None` replays them all. The runtime default
    /// is [`Recall::REPLAY_BUDGET`] (D157, D189).
    pub replay_budget: Option<usize>,
    /// How sleep teaches the patterns' network; `None` teaches it every
    /// diary entry.
    pub net_replay: Option<NetReplay>,
    /// Keeps what sleep teaches the patterns fair: samples spread evenly
    /// through the sleep, confirmations taught at their own age, and a
    /// network budget split between changes and non-changes in the day's
    /// proportions.
    pub fair_mix: bool,
    /// With a network budget, each of today's samples taught stands for the
    /// ones left out of its group and learns that many times harder, up to
    /// this cap; `None` teaches them at the plain rate.
    pub net_boost: Option<f64>,
    /// Weights squares that never change more when judging a map's fit
    /// (card #511, D166); `None` weighs every square alike.
    pub landmarks: Option<Landmarks>,
    /// A network that guesses a square the map has never seen from its
    /// neighbours, in place of the one global prior (card #1189, D161);
    /// `None` keeps the global prior.
    pub completion: Option<CompletionNet>,
    /// The hippocampus's forecast as a soft prior for squares the map has
    /// never seen (card #1185 step 2, D181); `None` keeps today's belief.
    pub clone_prior: Option<ClonePrior>,
    /// Dreams in full sleeps that teach the completion net (docs/dream,
    /// D209-D216); on by default (D216), `None` dreams nothing.
    pub dream: Option<Dream>,
}

/// Dreaming (docs/dream): short walks through believed maps, made only of
/// squares some map really saw, that teach the completion net at a share
/// of its waking rate. No other store learns from them (D211).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dream {
    /// Dreams per full sleep.
    pub per_sleep: usize,
    /// Squares visited per dream.
    pub length: usize,
    /// Share of dreams from a map other than the one lived in today.
    pub elsewhere: f64,
    /// Chance per step of jumping to a matching place in another map.
    pub splice: f64,
    /// Least confidence in a dreamed square's most likely kind for it to
    /// teach.
    pub sure: f64,
    /// Dream rate as a share of the waking rate.
    pub weight: f64,
    /// Seed of the dream's own random stream; [`crate::life::Setting`]
    /// sets it per life, so arms pair seed by seed (D214).
    pub seed: u64,
}

impl Default for Dream {
    /// The start values in docs/dream (D210).
    fn default() -> Self {
        Self {
            per_sleep: 8,
            length: 8,
            elsewhere: 0.75,
            splice: 0.25,
            sure: 0.8,
            weight: 0.5,
            seed: 0,
        }
    }
}

/// What dreaming did, kept apart from [`Traffic`] so its `Debug`, and the
/// goldens built on it, stay as they are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dreams {
    /// Full sleeps that dreamed.
    pub sleeps: u64,
    /// Walks made.
    pub walks: u64,
    /// Squares visited.
    pub squares: u64,
    /// Visited squares that passed the filter.
    pub kept: u64,
    /// Kept squares the net learned from; the rest were over the cap.
    pub taught: u64,
    /// Jumps to a matching place in another map.
    pub splices: u64,
}

/// Salt for the dream's stream, so it never repeats another of the seed's.
const DREAM_SALT: u64 = 0xD2EA_4D2E_A45E_ED01;

/// A dreamed teaching sample: the eight neighbours' beliefs, and the
/// square's belief as a soft target.
type Dreamed = ([Option<Belief>; 8], Belief);

/// How far the hippocampus's forecast moves the belief at unseen squares.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClonePrior {
    /// Share of the belief the forecast takes, from 0 to 1.
    pub weight: f64,
    /// The forecast counts only if its maker's top view holds at least this
    /// share of its belief.
    pub floor: f64,
}

/// Self-learned landmarks: a square's stability is read from the
/// apprentice's own sightings of it, never from what it is (D166).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Landmarks {
    /// Extra weight a fully stable, well-seen square gets.
    pub gain: f64,
    /// Sightings at which a square's stability counts in full.
    pub cap: u32,
}

/// What one map has seen of a square: the last cell, sightings, changes.
#[derive(Debug, Clone, Copy)]
struct Stability {
    last: Cell,
    n: u32,
    changes: u32,
}

impl Landmarks {
    /// The weight of a square seen so far as `st` says.
    fn weight(self, st: Option<&Stability>) -> f64 {
        let Some(st) = st else { return 1.0 };
        let stable = 1.0 - f64::from(st.changes) / f64::from(st.n);
        1.0 + self.gain * stable * f64::from(st.n.min(self.cap)) / f64::from(self.cap)
    }
}

/// Selective sleep for the patterns: today's most "surprising" entries,
/// after a rehearsal of samples kept from earlier sleeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetReplay {
    /// Most of today's entries taught.
    pub budget: usize,
    /// Older samples replayed first, spread over the kept store.
    pub rehearsal: usize,
}

/// Samples kept for rehearsal, and how often one of a day's is kept.
const KEPT: usize = 512;
const KEEP_EVERY: usize = 8;

/// What active memory lets through to the diary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gate {
    /// A sighting whose error against long-term's guess is above this is
    /// "surprising", and written.
    pub threshold: f64,
    /// Squares active memory holds; the oldest drops out.
    pub span: usize,
    /// Optional periodic consolidation clock in awake steps (`None` = nap only
    /// when `diary` reaches capacity, preserving PR #19 / `D71` bit-for-bit, `D284`).
    pub nap_every: Option<u64>,
    /// Clears stale `fast` entries when a sighting confirms `long_term` and
    /// rehearses confirmed `(Pos, Cell)` sightings into `ctx.map` on sleep (`#1902`, `D284`).
    pub sync_confirmed: bool,
}

impl Gate {
    /// Store-consistent periodic-nap candidate tuned on spent seeds 101-110
    /// (card #1902, D284).
    pub const TUNED: Self = Self {
        threshold: 0.05,
        span: 2 * VIEW * VIEW,
        nap_every: Some(96),
        sync_confirmed: true,
    };
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            threshold: 0.05,
            span: 2 * VIEW * VIEW,
            nap_every: None,
            sync_confirmed: false,
        }
    }
}

/// Counts of what memory did with its sightings.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Traffic {
    pub sightings: u64,
    /// Sightings written into the diary.
    pub written: u64,
    /// Naps forced by a full diary.
    pub naps: u64,
    /// Sightings of a square long-term memory knew, where its most likely
    /// kind was not what was seen.
    pub unexpected: u64,
    /// Those written into the diary.
    pub unexpected_written: u64,
    /// Diary entries replayed into a map in sleep.
    pub replayed: u64,
    /// Samples the patterns learned from in sleep.
    pub taught: u64,
    /// Squares sensed for the first time in the map in use, and what the
    /// belief held beforehand cost: the log-loss of the sensed kind, in
    /// thousandths of a nat, summed (card #1189, D162).
    pub firsts: u64,
    pub first_loss_milli: u64,
}

/// Debug shows the original counters only, so the whole-life golden hash of
/// a default life stays a check of default preservation (D30, card #1189);
/// the first-sighting counters are read through their fields.
impl std::fmt::Debug for Traffic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Traffic")
            .field("sightings", &self.sightings)
            .field("written", &self.written)
            .field("naps", &self.naps)
            .field("unexpected", &self.unexpected)
            .field("unexpected_written", &self.unexpected_written)
            .field("replayed", &self.replayed)
            .field("taught", &self.taught)
            .finish()
    }
}

impl Recall {
    /// Every other setting as today, with the network learning every diary
    /// entry (as before the fix, docs/net-fix): the reference arm.
    #[must_use]
    pub fn all_entries() -> Self {
        Self {
            consolidation: 0.2,
            decay: 2e-4,
            capacity: 64,
            meal_replays: 5,
            fit_rate: 0.02,
            misfit: 0.3,
            settle: 300,
            margin: 0.15,
            patterns: true,
            pattern_rate: 0.05,
            pattern_min: 20,
            gate: None,
            pattern_net: Some(PatternNet::default()),
            replay_budget: None,
            net_replay: None,
            fair_mix: false,
            net_boost: None,
            landmarks: None,
            completion: None,
            clone_prior: Some(ClonePrior {
                weight: 0.5,
                floor: 0.0,
            }),
            dream: None,
        }
    }

    /// The network-replay fix (docs/net-fix), tuned on seeds 101-110: a fair
    /// budget of 200 entries after 64 rehearsed, each taught sample
    /// learning at most 1.25 times as hard for the ones left out. The one
    /// canonical treatment; `Recall::default()` is this configuration.
    #[must_use]
    pub fn fixed_net() -> Self {
        Self {
            net_replay: Some(NetReplay {
                budget: 200,
                rehearsal: 64,
            }),
            fair_mix: true,
            net_boost: Some(1.25),
            ..Self::all_entries()
        }
    }
}

impl Recall {
    /// Most diary entries one sleep replays into the map by default (D157,
    /// D189): PR #23 cut replays by 73% with nothing lost.
    pub const REPLAY_BUDGET: usize = 144;
}

impl Default for Recall {
    /// The runtime default: the network-replay fix, the map replay budget,
    /// the completion net as the map's prior (D206) and dreaming (D216).
    /// Without the completion net dreaming does nothing. `all_entries` and
    /// `fixed_net` stay the named historical reference and treatment: whole
    /// diary into the map, global prior.
    fn default() -> Self {
        Self {
            replay_budget: Some(Self::REPLAY_BUDGET),
            completion: Some(CompletionNet::default()),
            dream: Some(Dream::default()),
            ..Self::fixed_net()
        }
    }
}

/// A square's state for patterns: how it last changed, since when, when it
/// was last sensed, and any word said about it since.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    last: Last,
    since: u64,
    sensed: u64,
    said: Option<Said>,
}

impl Seen {
    fn new(last: Last, t: u64) -> Self {
        Self {
            last,
            since: t,
            sensed: t,
            said: None,
        }
    }
}

/// Where a belief about a square comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A pattern: how squares like it change (a bush grows back).
    Pattern,
    /// Active memory: seen a moment ago (with the gate on).
    Active,
    /// The diary: seen since it last slept.
    Diary,
    /// The map in use: consolidated in sleep.
    Map,
    /// Never seen: the map's general expectation.
    Unknown,
}

/// A sighting in the diary, with the square's state, that state's age and
/// its word just before it, and its "surprise".
type Sighting = (Pos, Cell, Option<(Last, u64, Option<Said>)>, f64);

/// A sighting that confirmed a pattern: the square's state, the start of
/// its age group (with fair mix, its age), any word said, and what was seen.
type Confirmation = (Last, u64, Option<Said>, Cell);

/// What a pattern learns from: a square's state, its age, any word said,
/// and what was seen.
type Sample = (Last, u64, Option<Said>, Cell);

/// What a diary entry teaches the patterns; `None` for a square never seen.
fn sample(e: &Sighting) -> Option<Sample> {
    e.2.map(|(last, age, said)| (last, age, said, e.1))
}

/// Whether an entry saw its square change from how it last looked.
fn changed(e: &Sighting) -> bool {
    e.2.is_some_and(|(last, _, _)| last.looks() != e.1)
}

/// Like [`chosen`], with the budget split between changes and non-changes
/// in `diary`'s own proportions (rounded), each taking its most
/// "surprising".
fn chosen_fairly(diary: &[Sighting], budget: Option<usize>) -> Vec<bool> {
    let Some(budget) = budget.filter(|&b| b < diary.len()) else {
        return vec![true; diary.len()];
    };
    let (moved, still): (Vec<usize>, Vec<usize>) =
        (0..diary.len()).partition(|&i| changed(&diary[i]));
    let share = (budget * moved.len() + diary.len() / 2) / diary.len();
    let mut pick = vec![false; diary.len()];
    for (idx, b) in [(moved, share), (still, budget - share)] {
        let part: Vec<Sighting> = idx.iter().map(|&i| diary[i]).collect();
        for (&i, &c) in idx.iter().zip(&chosen(&part, Some(b))) {
            pick[i] = c;
        }
    }
    pick
}

/// How hard each of `diary`'s entries taught, if picked, should learn: the
/// number of entries it stands for (its group's size over the group's
/// picks), at most `cap`. Groups are changes and non-changes when `fair`,
/// else the whole diary.
fn boosts(diary: &[Sighting], pick: &[bool], fair: bool, cap: f64) -> Vec<f64> {
    let group = |e: &Sighting| fair && changed(e);
    let count = |g: bool, only_picked: bool| {
        (0..diary.len())
            .filter(|&i| group(&diary[i]) == g && (pick[i] || !only_picked))
            .count() as f64
    };
    let weight = |g: bool| (count(g, false) / count(g, true).max(1.0)).clamp(1.0, cap.max(1.0));
    let (moved, still) = (weight(true), weight(false));
    diary
        .iter()
        .map(|e| if group(e) { moved } else { still })
        .collect()
}

/// Interleaves `groups` evenly through one sequence: item `j` of a group of
/// `n` sits at `(j + 0.5) / n`, ties in group order. Each group keeps its
/// own order.
fn spread<T>(groups: Vec<Vec<T>>) -> Vec<T> {
    let mut placed: Vec<(f64, usize, T)> = groups
        .into_iter()
        .enumerate()
        .flat_map(|(g, items)| {
            let n = items.len() as f64;
            items
                .into_iter()
                .enumerate()
                .map(move |(j, s)| ((j as f64 + 0.5) / n, g, s))
        })
        .collect();
    placed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    placed.into_iter().map(|p| p.2).collect()
}

/// Which of `diary` sleep replays: all without a budget, else the `budget`
/// most "surprising", ties going to the most recent.
fn chosen(diary: &[Sighting], budget: Option<usize>) -> Vec<bool> {
    let Some(budget) = budget.filter(|&b| b < diary.len()) else {
        return vec![true; diary.len()];
    };
    let mut order: Vec<usize> = (0..diary.len()).collect();
    order.sort_by(|&i, &j| diary[j].3.total_cmp(&diary[i].3).then(j.cmp(&i)));
    let mut replay = vec![false; diary.len()];
    for &i in &order[..budget] {
        replay[i] = true;
    }
    replay
}

/// One slow map and what memory keeps about it.
#[derive(Debug, Clone)]
struct Context {
    map: PredictiveCoding,
    /// Replays that confirmed each square.
    stiffness: HashMap<Pos, u32>,
    /// Running prediction error on what is sensed now, and how many sightings
    /// it rests on.
    fit: f64,
    samples: usize,
    /// Weighted error and weight behind `fit`, kept only with landmarks on.
    weighted: (f64, f64),
    /// How steady each square has been while this map was active.
    stability: HashMap<Pos, Stability>,
    /// How each square last changed, when, and when it was last sensed.
    seen: HashMap<Pos, Seen>,
}

impl Context {
    fn new(map: PredictiveCoding) -> Self {
        Self {
            map,
            stiffness: HashMap::new(),
            fit: 0.0,
            samples: 0,
            weighted: (0.0, 0.0),
            stability: HashMap::new(),
            seen: HashMap::new(),
        }
    }

    /// Scores the map on one sighting.
    fn judge(&mut self, at: Pos, sensed: Cell, rate: f64, landmarks: Option<Landmarks>) {
        if !self.map.knows(at) {
            return;
        }
        let e = error(&self.map.predict(at), sensed);
        self.fit = match landmarks {
            None if self.samples == 0 => e,
            None => self.fit + rate * (e - self.fit),
            Some(l) => {
                let w = l.weight(self.stability.get(&at));
                let (num, den) = self.weighted;
                let keep = if self.samples == 0 { 0.0 } else { 1.0 - rate };
                let r = if self.samples == 0 { 1.0 } else { rate };
                self.weighted = (keep * num + r * w * e, keep * den + r * w);
                self.weighted.0 / self.weighted.1
            }
        };
        self.samples += 1;
    }

    /// Notes a sighting of a square for its stability.
    fn note(&mut self, at: Pos, sensed: Cell) {
        let st = self.stability.entry(at).or_insert(Stability {
            last: sensed,
            n: 0,
            changes: 0,
        });
        st.changes += u32::from(st.n > 0 && st.last != sensed);
        st.n += 1;
        st.last = sensed;
    }
}

/// The phase 4 world model: diary over context maps.
#[derive(Debug, Clone)]
pub struct Memory {
    recall: Recall,
    sensory: f64,
    fast: HashMap<Pos, Belief>,
    diary: Vec<Sighting>,
    /// Where it ate today.
    meals: Vec<Pos>,
    contexts: Vec<Context>,
    active: usize,
    t: u64,
    /// Decay owed since the last sleep under earlier rates, and the step
    /// the current rate took over: the last sleep, or a later dial turn.
    owed: (f64, u64),
    /// Step of the most recent consolidation (immune to `set_decay` dial turns, `D284`).
    last_consolidated: u64,
    /// Compact tally of confirmed `(Pos, Cell, count <= 8)` sightings for `sync_confirmed` (`D284`).
    confirmed_cells: Vec<(Pos, Cell, u32)>,
    /// Doubt: sightings of misfit, less sightings of fit since, and the step
    /// it began.
    lost: usize,
    lost_since: u64,
    /// Diary and meal entries made before the doubt began.
    doubt: (usize, usize),
    patterns: Patterns,
    /// Guesses unseen squares from their neighbours, with completion on.
    completer: Option<Completer>,
    /// Active memory, with the gate on: the squares seen most recently,
    /// oldest first.
    working: Vec<(Pos, Belief)>,
    /// Known squares seen as expected since the last sleep, not written.
    confirmed: HashSet<Pos>,
    /// Those sightings counted by the pattern they confirm: state, age group
    /// (with fair mix, age), word, and what was seen, in the order first
    /// seen. Also split by time unseen (grouped the same way): the split
    /// sets the order confirmations are taught in, which the gate's results
    /// depend on (docs/revisit, "Removed").
    tally: Vec<((Confirmation, u64), u32)>,
    /// Pattern samples kept from earlier sleeps for rehearsal, and how many
    /// have been offered.
    kept: Vec<Sample>,
    offered: usize,
    traffic: Traffic,
    /// The forecast of the view being sensed, for this step only (step 2).
    hint: Option<(Pos, [Belief; 9], f64)>,
    /// The dream's own random stream, with dreaming on.
    dreamer: Option<Rng>,
    /// First sightings the completion net learned from since the last full
    /// sleep: the most dreamed samples the next one teaches (D210).
    awake: u64,
    dreams: Dreams,
}

/// Patterns as at birth.
fn fresh_patterns(recall: Recall) -> Patterns {
    match recall.pattern_net {
        Some(net) => Patterns::with_net(recall.pattern_rate, recall.pattern_min, net),
        None => Patterns::new(recall.pattern_rate, recall.pattern_min),
    }
}

impl Memory {
    /// Fast beliefs learn at `rates.sensory`; the first map's prior at
    /// `rates.prior`.
    pub fn new(rates: Rates, recall: Recall) -> Self {
        let slow = Rates {
            sensory: recall.consolidation,
            ..rates
        };
        Self {
            recall,
            sensory: rates.sensory,
            fast: HashMap::new(),
            diary: Vec::new(),
            meals: Vec::new(),
            contexts: vec![Context::new(PredictiveCoding::new(slow))],
            active: 0,
            t: 0,
            owed: (0.0, 0),
            last_consolidated: 0,
            confirmed_cells: Vec::new(),
            lost: 0,
            lost_since: 0,
            doubt: (0, 0),
            patterns: fresh_patterns(recall),
            completer: recall.completion.map(Completer::new),
            working: Vec::new(),
            confirmed: HashSet::new(),
            tally: Vec::new(),
            kept: Vec::new(),
            offered: 0,
            traffic: Traffic::default(),
            hint: None,
            dreamer: recall.dream.map(|d| Rng::new(d.seed ^ DREAM_SALT)),
            awake: 0,
            dreams: Dreams::default(),
        }
    }

    /// Wipes the patterns, their rehearsal samples and any unconsolidated
    /// pattern transitions or confirmations, as at birth.
    pub fn forget_patterns(&mut self) {
        self.patterns = fresh_patterns(self.recall);
        self.kept.clear();
        self.offered = 0;
        for entry in &mut self.diary {
            entry.2 = None;
        }
        self.tally.clear();
    }

    /// Wipes the catalog of maps and everything gathered since the last
    /// sleep, as at birth; keeps the patterns, their rehearsal samples, the
    /// completion net and the clock.
    pub fn forget_maps(&mut self, rates: Rates) {
        let old = std::mem::replace(self, Self::new(rates, self.recall));
        self.patterns = old.patterns;
        self.kept = old.kept;
        self.offered = old.offered;
        self.completer = old.completer;
        self.t = old.t;
        self.owed = (0.0, old.t);
        self.last_consolidated = old.t;
        self.traffic = old.traffic;
        self.dreamer = old.dreamer;
        self.awake = old.awake;
        self.dreams = old.dreams;
    }

    /// Wipes what the completion net learned, as at birth.
    pub fn forget_completion(&mut self) {
        self.completer = self.recall.completion.map(Completer::new);
        self.awake = 0;
    }

    /// What it did with its sightings so far.
    pub fn traffic(&self) -> Traffic {
        self.traffic
    }

    /// What dreaming did so far.
    pub fn dreams(&self) -> Dreams {
        self.dreams
    }

    /// What the map and diary believe about a neighbour; `None` if unseen.
    fn neighbour(&self, at: Pos) -> Option<Belief> {
        let map = &self.contexts[self.active].map;
        self.fast
            .get(&at)
            .copied()
            .or_else(|| map.knows(at).then(|| map.predict(at)))
    }

    /// What `at`'s eight neighbours are believed to be.
    fn surroundings(&self, at: Pos) -> [Option<Belief>; 8] {
        Completer::neighbours(at).map(|p| self.neighbour(p))
    }

    /// Active memory's belief about `at`, if it holds the square.
    fn in_mind(&self, at: Pos) -> Option<Belief> {
        self.working
            .iter()
            .rev()
            .find(|(p, _)| *p == at)
            .map(|(_, b)| *b)
    }

    /// Puts `at` in active memory as the most recent square.
    fn hold(&mut self, at: Pos, belief: Belief, span: usize) {
        self.working.retain(|(p, _)| *p != at);
        self.working.push((at, belief));
        if self.working.len() > span {
            self.working.remove(0);
        }
    }

    /// Long-term memory's guess about a square in state `before`: patterns,
    /// else the map in use; `None` if it knows neither.
    fn long_term(&self, at: Pos, before: Option<Seen>) -> Option<Belief> {
        let pattern = before
            .filter(|_| self.recall.patterns)
            .and_then(|s| self.patterns.predict(s.last, self.t - s.since, s.said));
        let map = &self.contexts[self.active].map;
        pattern.or_else(|| map.knows(at).then(|| map.predict(at)))
    }

    /// Whether the gate writes a sighting into the diary.
    fn admits(&self, guess: Option<Belief>, before: Option<Seen>, sensed: Cell) -> bool {
        let Some(gate) = self.recall.gate else {
            return true;
        };
        let Some(guess) = guess else {
            return true;
        };
        let at_stake = before.is_some_and(|s| s.last == Last::Ate);
        at_stake || error(&guess, sensed) > gate.threshold
    }

    fn count(&mut self, guess: Option<Belief>, sensed: Cell, written: bool) {
        let t = &mut self.traffic;
        t.sightings += 1;
        t.written += u64::from(written);
        if guess.is_some_and(|g| most_likely(&g) != Some(sensed)) {
            t.unexpected += 1;
            t.unexpected_written += u64::from(written);
        }
    }

    /// What patterns say about a square seen in this world; `None` if they
    /// are off, the square is unseen, or the pattern is not yet learned.
    fn anticipate(&self, at: Pos) -> Option<Belief> {
        if !self.recall.patterns {
            return None;
        }
        let seen = self.contexts[self.active].seen.get(&at)?;
        self.patterns
            .predict(seen.last, self.t - seen.since, seen.said)
    }

    /// Index of the map in use.
    pub fn active(&self) -> usize {
        self.active
    }

    /// How many maps it has made.
    pub fn contexts(&self) -> usize {
        self.contexts.len()
    }

    /// What it believes at `at`, and where that belief comes from.
    pub fn explain(&self, at: Pos) -> (Belief, Source) {
        if let Some(b) = self.anticipate(at) {
            return (b, Source::Pattern);
        }
        if let Some(b) = self.in_mind(at) {
            return (b, Source::Active);
        }
        if let Some(b) = self.fast.get(&at) {
            return (*b, Source::Diary);
        }
        let map = &self.contexts[self.active].map;
        let source = if map.knows(at) {
            Source::Map
        } else {
            Source::Unknown
        };
        let base = match (&self.completer, source) {
            (Some(c), Source::Unknown) => c.predict(&self.surroundings(at)),
            _ => map.predict(at),
        };
        match (source, self.forecast_at(at)) {
            (Source::Unknown, Some((w, f))) => (
                std::array::from_fn(|k| (1.0 - w) * base[k] + w * f[k]),
                source,
            ),
            _ => (base, source),
        }
    }

    /// The hippocampus's forecast at `at` and its weight, if one is set for
    /// this step, `at` is in its view and it is sure enough (step 2).
    fn forecast_at(&self, at: Pos) -> Option<(f64, Belief)> {
        let prior = self.recall.clone_prior?;
        let (offset, view, confidence) = self.hint.as_ref()?;
        let (dx, dy) = (at.x - offset.x, at.y - offset.y);
        if confidence < &prior.floor || dx.abs() > 1 || dy.abs() > 1 {
            return None;
        }
        Some((prior.weight, view[((dy + 1) * 3 + dx + 1) as usize]))
    }

    /// What map `i` alone holds about `at`; `None` if it never learned it.
    pub fn recalls(&self, i: usize, at: Pos) -> Option<Belief> {
        let map = &self.contexts.get(i)?.map;
        map.knows(at).then(|| map.predict(at))
    }

    /// Active known wake-relative squares (`explain(pos)` has `source != Source::Unknown`),
    /// sorted deterministically by `(pos.y, pos.x)` and deduplicated so floating-point
    /// reductions never depend on `HashMap` `RandomState` (D30, D262, D265).
    pub fn known_beliefs(&self) -> Vec<(Pos, Belief)> {
        let ctx = &self.contexts[self.active];
        let mut positions: Vec<Pos> = ctx
            .map
            .known()
            .chain(self.fast.keys().copied())
            .chain(self.working.iter().map(|(p, _)| *p))
            .chain(ctx.seen.keys().copied())
            .collect();
        positions.sort_by_key(|p| (p.y, p.x));
        positions.dedup();
        positions
            .into_iter()
            .filter_map(|p| {
                let (b, src) = self.explain(p);
                (src != Source::Unknown).then_some((p, b))
            })
            .collect()
    }

    /// Each map's running error on what is sensed now; `None` while it rests
    /// on too few sightings to count.
    pub fn fits(&self) -> Vec<Option<f64>> {
        let settle = self.recall.settle;
        self.contexts
            .iter()
            .map(|c| (c.samples >= settle).then_some(c.fit))
            .collect()
    }

    /// Doubt held now, and the doubt at which it starts a new map.
    pub fn doubt(&self) -> (usize, usize) {
        (self.lost, self.recall.settle)
    }

    /// Sightings held in the diary, not yet written into any map, because
    /// they were made in doubt.
    pub fn held(&self) -> usize {
        self.diary.len() - self.settled().0
    }

    /// Changes how fast unused map beliefs decay, from now on (docs/dials):
    /// the time since the last sleep keeps the rate it was spent under.
    pub fn set_decay(&mut self, decay: f64) {
        self.owed = (self.decayed(), self.t);
        self.recall.decay = decay;
    }

    /// Decay owed to unrehearsed beliefs since the last sleep: rate times
    /// steps, summed over each rate in force.
    fn decayed(&self) -> f64 {
        let (owed, since) = self.owed;
        owed + self.recall.decay * (self.t - since) as f64
    }

    /// Sightings in the diary, waiting for the next sleep.
    pub fn diary_len(&self) -> usize {
        self.diary.len()
    }

    /// What its patterns say a square in state `last`, `age` steps old, is
    /// now; `None` until that pattern is learned.
    pub fn expects(&self, last: Last, age: u64) -> Option<Belief> {
        self.patterns.predict(last, age, None)
    }

    /// What its patterns say a square in state `last`, `age` steps old, that
    /// it was told `said` about, is now, by that word's pattern alone; `None`
    /// until it is learned.
    pub fn foretold(&self, last: Last, age: u64, said: Said) -> Option<Belief> {
        self.patterns.foretold(last, age, said)
    }

    /// How far it believes words in `voice`, from 0 to 1.
    pub fn trust(&self, voice: Voice) -> f64 {
        self.patterns.trust(voice)
    }

    /// How it consolidates, forgets and recognises contexts.
    pub fn recall(&self) -> Recall {
        self.recall
    }

    /// Replays the diary into the active map, stiffens what it confirmed,
    /// lets the rest decay, then empties the diary.
    fn consolidate(&mut self) {
        let decayed = self.decayed();
        let (d, m) = self.settled();
        if self.recall.patterns {
            self.teach_patterns(d);
        }
        let ctx = &mut self.contexts[self.active];
        let mut rehearsed = HashSet::new();
        let replay = chosen(&self.diary[..d], self.recall.replay_budget);
        for (i, &(at, sensed, _, _)) in self.diary[..d].iter().enumerate() {
            if !replay[i] {
                continue;
            }
            if ctx.map.believes(at) == Some(sensed) {
                *ctx.stiffness.entry(at).or_insert(0) += 1;
            }
            ctx.map.learn(at, sensed);
            rehearsed.insert(at);
            self.traffic.replayed += 1;
        }
        for &at in &self.meals[..m] {
            for _ in 0..self.recall.meal_replays {
                ctx.map.learn(at, Cell::Food);
            }
        }
        let sync_confirmed = self.recall.gate.is_some_and(|g| g.sync_confirmed);
        if sync_confirmed {
            for &(at, cell, count) in &self.confirmed_cells {
                for _ in 0..count {
                    ctx.map.learn(at, cell);
                }
                rehearsed.insert(at);
            }
        }
        for &at in &self.confirmed {
            if rehearsed.insert(at) || sync_confirmed {
                *ctx.stiffness.entry(at).or_insert(0) += 1;
            }
        }
        let faded: Vec<Pos> = ctx.map.known().filter(|p| !rehearsed.contains(p)).collect();
        for at in faded {
            let stiff = f64::from(ctx.stiffness.get(&at).copied().unwrap_or(0));
            let amount = (decayed / (1.0 + stiff)).min(1.0);
            ctx.map.fade(at, amount);
        }
        self.diary.drain(..d);
        self.meals.drain(..m);
        self.doubt = (0, 0);
        self.fast.clear();
        self.working.clear();
        self.confirmed.clear();
        self.confirmed_cells.clear();
        self.tally.clear();
        self.owed = (0.0, self.t);
        self.last_consolidated = self.t;
    }

    fn teach(&mut self, (last, age, said, sensed): Sample, weight: f64) {
        self.patterns
            .learn_weighted(last, age, said, sensed, weight);
        self.traffic.taught += 1;
    }

    /// Teaches the patterns the day's confirmations and the first `d` diary
    /// entries: all of them, or with `net_replay` a rehearsal of kept
    /// samples and a budget of today's. Without `fair_mix`, confirmations
    /// come first and today's entries last; with it, all are spread evenly.
    /// Keeps some of today's for later.
    fn teach_patterns(&mut self, d: usize) {
        let today: Vec<Sighting> = self.diary[..d]
            .iter()
            .filter(|e| e.2.is_some())
            .copied()
            .collect();
        let replay = self.recall.net_replay;
        let rehearsed: Vec<Sample> = replay.map_or_else(Vec::new, |r| self.rehearsal(r.rehearsal));
        let budget = replay.map(|r| r.budget);
        let pick = if self.recall.fair_mix {
            chosen_fairly(&today, budget)
        } else {
            chosen(&today, budget)
        };
        let boost = match (replay, self.recall.net_boost) {
            (Some(_), Some(cap)) => boosts(&today, &pick, self.recall.fair_mix, cap),
            _ => vec![1.0; today.len()],
        };
        let taught: Vec<(Sample, f64)> = today
            .iter()
            .zip(pick.iter().zip(&boost))
            .filter(|(_, (c, _))| **c)
            .filter_map(|(e, (_, &w))| sample(e).map(|s| (s, w)))
            .collect();
        let mut groups: Vec<Vec<(Sample, f64)>> = self
            .tally
            .iter()
            .map(|&((c, _), n)| vec![(c, 1.0); n as usize])
            .collect();
        groups.push(rehearsed.into_iter().map(|s| (s, 1.0)).collect());
        groups.push(taught);
        let order = if self.recall.fair_mix {
            spread(groups)
        } else {
            groups.concat()
        };
        for (s, w) in order {
            self.teach(s, w);
        }
        self.patterns.end_sleep();
        if replay.is_some() {
            for s in today.iter().step_by(KEEP_EVERY).filter_map(sample) {
                self.keep(s);
            }
        }
    }

    /// `count` kept samples, spread evenly over the store.
    fn rehearsal(&self, count: usize) -> Vec<Sample> {
        let n = self.kept.len();
        let count = count.min(n);
        (0..count).map(|k| self.kept[k * n / count]).collect()
    }

    /// Keeps `sample` for rehearsal, in place of the oldest once full.
    fn keep(&mut self, sample: Sample) {
        if self.kept.len() < KEPT {
            self.kept.push(sample);
        } else {
            self.kept[self.offered % KEPT] = sample;
        }
        self.offered += 1;
    }

    /// Diary and meal entries it is sure belong to the active map: while in
    /// doubt, only those from before the doubt began, unless the doubt alone
    /// has filled the diary.
    fn settled(&self) -> (usize, usize) {
        let all = (self.diary.len(), self.meals.len());
        let held = self.diary.len() - self.doubt.0;
        if self.lost == 0 || held >= self.recall.capacity * VIEW * VIEW {
            return all;
        }
        self.doubt
    }

    /// Consolidates, then makes `to` the active map. What was sensed since the
    /// old map stopped fitting belongs to the new one's world, so its square
    /// states move across.
    fn switch(&mut self, to: usize) {
        self.consolidate();
        let since = self.lost_since;
        let seen = &mut self.contexts[self.active].seen;
        let recent: Vec<(Pos, Seen)> = seen
            .iter()
            .filter(|(_, s)| s.sensed >= since)
            .map(|(&at, &s)| (at, s))
            .collect();
        for (at, _) in &recent {
            seen.remove(at);
        }
        self.contexts[to].seen.extend(recent);
        self.active = to;
        for ctx in &mut self.contexts {
            ctx.samples = 0;
        }
        self.lost = 0;
    }

    /// Whether old map `i` fits what is sensed now, and clearly better than
    /// the active map.
    fn recognises(&self, i: usize) -> bool {
        let r = self.recall;
        let fit = self.contexts[i].fit;
        fit <= r.misfit && fit + r.margin <= self.contexts[self.active].fit
    }

    /// Recalls a map that fits clearly better, or starts a new one if none has fitted
    /// for `settle` sightings.
    fn reconsider(&mut self, sightings: usize) {
        let r = self.recall;
        let counted = |c: &Context| c.samples >= r.settle;
        let current = &self.contexts[self.active];
        if !counted(current) || current.fit <= r.misfit {
            // Doubt drains as the map fits again; it does not vanish.
            self.lost = self.lost.saturating_sub(sightings);
            return;
        }
        if self.lost == 0 {
            self.lost_since = self.t;
            self.doubt = (self.diary.len().saturating_sub(sightings), self.meals.len());
        }
        self.lost += sightings;
        let best = (0..self.contexts.len())
            .filter(|&i| i != self.active && counted(&self.contexts[i]))
            .min_by(|&i, &j| self.contexts[i].fit.total_cmp(&self.contexts[j].fit));
        match best {
            Some(i) if self.recognises(i) => self.switch(i),
            _ if self.lost < r.settle => {}
            _ => {
                let schema = self.contexts[self.active].map.schema();
                self.contexts.push(Context::new(schema));
                self.switch(self.contexts.len() - 1);
            }
        }
    }
}

impl Memory {
    /// Dreams after a full sleep's consolidation: walks the maps, then
    /// teaches the completion net what passed the filter, at most as many
    /// samples as it learned from first sightings since the last full sleep.
    fn dream(&mut self, cfg: Dream, lived: usize, today: &HashSet<Pos>) {
        let cap = std::mem::take(&mut self.awake);
        let (Some(rng), Some(net)) = (&mut self.dreamer, &mut self.completer) else {
            return;
        };
        let mut night = Night {
            maps: &self.contexts,
            cfg,
            lived,
            today,
            places: None,
        };
        let mut samples = Vec::new();
        for _ in 0..cfg.per_sleep {
            night.walk(rng, &mut samples, &mut self.dreams);
        }
        self.dreams.sleeps += 1;
        let room = usize::try_from(cap).unwrap_or(usize::MAX);
        for (around, target) in samples.iter().take(room) {
            net.learn_weighted(around, target, cfg.weight);
            self.dreams.taught += 1;
        }
    }
}

/// Known squares of `map`, in a fixed order (its store is a hash map).
fn sorted(map: &PredictiveCoding) -> Vec<Pos> {
    let mut known: Vec<Pos> = map.known().collect();
    known.sort_by_key(|p| (p.y, p.x));
    known
}

/// The most likely kind of each square of the 3x3 around `at`, row by row;
/// `None` unless `map` knows all nine.
fn signature(map: &PredictiveCoding, at: Pos) -> Option<[usize; 9]> {
    let mut sig = [0; 9];
    for (i, s) in (0i32..).zip(sig.iter_mut()) {
        let p = at.shift(i % 3 - 1, i / 3 - 1);
        if !map.knows(p) {
            return None;
        }
        *s = kind(most_likely(&map.predict(p))?);
    }
    Some(sig)
}

/// Places (map, square) by the signature of their 3x3.
type Places = HashMap<[usize; 9], Vec<(usize, Pos)>>;

/// Every place of every map with a full 3x3, by its signature.
fn index(maps: &[Context]) -> Places {
    let mut places = Places::new();
    for (i, ctx) in maps.iter().enumerate() {
        for at in sorted(&ctx.map) {
            if let Some(sig) = signature(&ctx.map, at) {
                places.entry(sig).or_default().push((i, at));
            }
        }
    }
    places
}

/// One night's dreams over the maps, which it only reads.
struct Night<'a> {
    maps: &'a [Context],
    cfg: Dream,
    /// The map lived in today.
    lived: usize,
    /// Squares this sleep consolidated into `lived`.
    today: &'a HashSet<Pos>,
    /// Places by signature, built at the first splice.
    places: Option<Places>,
}

impl Night<'_> {
    /// One walk; its kept samples go to `out`.
    fn walk(&mut self, rng: &mut Rng, out: &mut Vec<Dreamed>, counts: &mut Dreams) {
        let m = self.pick_map(rng);
        let Some(start) = self.start(rng, m) else {
            return;
        };
        let (mut m, mut at) = (m, start);
        counts.walks += 1;
        for step in 0..self.cfg.length {
            if step > 0 {
                if self.cfg.splice > 0.0
                    && rng.chance(self.cfg.splice)
                    && let Some(there) = self.splice(rng, m, at)
                {
                    (m, at) = there;
                    counts.splices += 1;
                }
                let map = &self.maps[m].map;
                let next: Vec<Pos> = Completer::neighbours(at)
                    .into_iter()
                    .filter(|&p| map.knows(p))
                    .collect();
                let Some(p) = rng.pick(&next) else { break };
                at = p;
            }
            counts.squares += 1;
            if let Some(s) = self.sample(m, at) {
                counts.kept += 1;
                out.push(s);
            }
        }
    }

    /// The map a dream is set in: with chance `elsewhere` one not lived in
    /// today that knows a square, if there is one; else today's.
    fn pick_map(&self, rng: &mut Rng) -> usize {
        let others: Vec<usize> = (0..self.maps.len())
            .filter(|&i| i != self.lived && self.maps[i].map.known().next().is_some())
            .collect();
        if others.is_empty() || !rng.chance(self.cfg.elsewhere) {
            return self.lived;
        }
        rng.pick(&others).unwrap_or(self.lived)
    }

    /// A known square of map `m`, the stiffer the likelier; `None` if it
    /// knows none.
    fn start(&self, rng: &mut Rng, m: usize) -> Option<Pos> {
        let ctx = &self.maps[m];
        let weight = |p: &Pos| 1 + u64::from(ctx.stiffness.get(p).copied().unwrap_or(0));
        let known = sorted(&ctx.map);
        let total: u64 = known.iter().map(weight).sum();
        if total == 0 {
            return None;
        }
        let mut r = rng.next_u64() % total;
        for p in known {
            let w = weight(&p);
            if r < w {
                return Some(p);
            }
            r -= w;
        }
        None
    }

    /// A place in another map whose 3x3 matches `at`'s in map `m` exactly.
    fn splice(&mut self, rng: &mut Rng, m: usize, at: Pos) -> Option<(usize, Pos)> {
        let sig = signature(&self.maps[m].map, at)?;
        let maps = self.maps;
        let places = self.places.get_or_insert_with(|| index(maps));
        let there: Vec<(usize, Pos)> = places
            .get(&sig)?
            .iter()
            .copied()
            .filter(|&(i, _)| i != m)
            .collect();
        rng.pick(&there)
    }

    /// `at` in map `m` as a teaching sample, if it passes the filter (D211):
    /// all eight neighbours known, its most likely kind at least `sure`, and
    /// not in today's diary when `m` is today's map.
    fn sample(&self, m: usize, at: Pos) -> Option<Dreamed> {
        if m == self.lived && self.today.contains(&at) {
            return None;
        }
        let map = &self.maps[m].map;
        let target = map.predict(at);
        if target.iter().copied().fold(0.0, f64::max) < self.cfg.sure {
            return None;
        }
        let mut around = [None; 8];
        for (slot, p) in around.iter_mut().zip(Completer::neighbours(at)) {
            if !map.knows(p) {
                return None;
            }
            *slot = Some(map.predict(p));
        }
        Some((around, target))
    }
}

impl WorldModel for Memory {
    fn observe_with(&mut self, obs: &Observation, mut each: impl FnMut(Pos, Cell, f64)) -> f64 {
        let squares = obs.view.len() as f64;
        let mut surprise = 0.0;
        for (i, &sensed) in obs.view.iter().enumerate() {
            let (dx, dy) = Observation::view_delta(i);
            let at = obs.offset.shift(dx, dy);
            let err = self.learn(at, sensed);
            each(at, sensed, err);
            surprise += err;
        }
        self.t += 1;
        self.reconsider(obs.view.len());
        let due_by_clock = self.lost == 0
            && self
                .recall
                .gate
                .and_then(|g| g.nap_every)
                .is_some_and(|every| {
                    self.t.saturating_sub(self.last_consolidated) >= every
                        && (!self.diary.is_empty()
                            || !self.meals.is_empty()
                            || !self.tally.is_empty()
                            || !self.confirmed.is_empty())
                });
        if self.diary.len() >= self.recall.capacity * obs.view.len() || due_by_clock {
            self.traffic.naps += 1;
            self.consolidate();
        }
        self.hint = None;
        surprise / squares
    }

    fn hint(&mut self, offset: Pos, view: &[Belief; 9], confidence: f64) {
        if self.recall.clone_prior.is_some() {
            self.hint = Some((offset, *view, confidence));
        }
    }

    fn learn(&mut self, at: Pos, sensed: Cell) -> f64 {
        let predicted = self.predict(at);
        let surprise = error(&predicted, sensed);
        let target = one_hot(sensed);
        if self.neighbour(at).is_none() {
            let cost = -crate::math::ln(predicted[kind(sensed)].max(1e-6));
            self.traffic.firsts += 1;
            self.traffic.first_loss_milli += (1000.0 * cost).round() as u64;
            let around = self.surroundings(at);
            if let Some(c) = &mut self.completer {
                c.learn(&around, &target);
                self.awake += 1;
            }
        }
        let fast =
            std::array::from_fn(|k| predicted[k] + self.sensory * (target[k] - predicted[k]));
        let t = self.t;
        let before = self.contexts[self.active].seen.get(&at).copied();
        let guess = self.long_term(at, before);
        let written = self.admits(guess, before, sensed);
        self.count(guess, sensed, written);
        if let Some(gate) = self.recall.gate {
            self.hold(at, fast, gate.span);
        }
        if written {
            self.fast.insert(at, fast);
            let state = before.map(|s| (s.last, t - s.since, s.said));
            self.diary.push((at, sensed, state, surprise));
        } else {
            if self.recall.gate.is_some_and(|g| g.sync_confirmed) {
                self.fast.remove(&at);
                match self
                    .confirmed_cells
                    .iter_mut()
                    .find(|(p, c, _)| *p == at && *c == sensed)
                {
                    Some((_, _, n)) => *n = (*n + 1).min(8),
                    None => self.confirmed_cells.push((at, sensed, 1)),
                }
            }
            self.confirmed.insert(at);
            if let Some(s) = before {
                // Fair mix teaches a confirmation at its own age, not its
                // age group's start, as the diary's entries are taught.
                let at = |steps: u64| {
                    if self.recall.fair_mix {
                        steps
                    } else {
                        group_start(steps)
                    }
                };
                let key = ((s.last, at(t - s.since), s.said, sensed), at(t - s.sensed));
                match self.tally.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, n)) => *n += 1,
                    None => self.tally.push((key, 1)),
                }
            }
        }
        let next = match before {
            Some(s) if s.last.looks() == sensed => Seen { sensed: t, ..s },
            _ => Seen::new(Last::Saw(sensed), t),
        };
        self.contexts[self.active].seen.insert(at, next);
        let rate = self.recall.fit_rate;
        let landmarks = self.recall.landmarks;
        for ctx in &mut self.contexts {
            ctx.judge(at, sensed, rate, landmarks);
        }
        if landmarks.is_some() {
            self.contexts[self.active].note(at, sensed);
        }
        surprise
    }

    fn predict(&self, at: Pos) -> Belief {
        self.explain(at).0
    }

    fn believes(&self, at: Pos) -> Option<Cell> {
        if let Some(b) = self.anticipate(at).or_else(|| self.in_mind(at)) {
            return most_likely(&b);
        }
        match self.fast.get(&at) {
            Some(b) => most_likely(b),
            None => self.contexts[self.active].map.believes(at),
        }
    }

    fn sleep(&mut self) {
        let Some(cfg) = self.recall.dream.filter(|_| self.completer.is_some()) else {
            return self.consolidate();
        };
        let lived = self.active;
        let today: HashSet<Pos> = self.diary[..self.settled().0].iter().map(|e| e.0).collect();
        self.consolidate();
        self.dream(cfg, lived, &today);
    }

    fn fed(&mut self, at: Pos) {
        self.meals.push(at);
        let ate = Seen::new(Last::Ate, self.t);
        self.contexts[self.active].seen.insert(at, ate);
    }

    fn hear(&mut self, at: Pos, said: Said) {
        if let Some(seen) = self.contexts[self.active].seen.get_mut(&at) {
            seen.said = Some(said);
        }
    }

    fn map_in_use(&self) -> Option<usize> {
        Some(self.active)
    }

    fn known_beliefs(&self) -> Vec<(Pos, Belief)> {
        Memory::known_beliefs(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::VIEW;
    use crate::model::kind;

    const ORIGIN: Pos = Pos { x: 0, y: 0 };

    fn said(word: u8) -> Said {
        Said {
            voice: Voice(0),
            word: crate::body::Word(word),
        }
    }

    fn memory() -> Memory {
        // Tests here read what a sleep replays, so they replay everything.
        Memory::new(
            Rates::default(),
            Recall {
                replay_budget: None,
                ..Recall::default()
            },
        )
    }

    fn at(offset: Pos, view: [Cell; VIEW * VIEW]) -> Observation {
        Observation {
            warmth: 0,
            view,
            energy: 50,
            offset,
        }
    }

    /// A view with a wall to the north-west, else open.
    fn corner() -> [Cell; VIEW * VIEW] {
        let mut v = [Cell::Empty; VIEW * VIEW];
        v[0] = Cell::Wall;
        v
    }

    fn with_prior(weight: f64, floor: f64) -> Memory {
        let recall = Recall {
            clone_prior: Some(ClonePrior { weight, floor }),
            ..Recall::default()
        };
        Memory::new(Rates::default(), recall)
    }

    const WALLS: [Belief; 9] = [[0.0, 1.0, 0.0, 0.0]; 9];

    #[test]
    fn a_forecast_moves_only_unseen_squares_and_only_for_one_step() {
        let mut m = with_prior(1.0, 0.0);
        m.hint(ORIGIN, &WALLS, 1.0);
        assert_eq!(m.predict(ORIGIN), WALLS[0], "unseen: the forecast");
        m.observe(&at(ORIGIN, [Cell::Empty; VIEW * VIEW]));
        assert_ne!(
            m.predict(ORIGIN),
            WALLS[0],
            "seen now, and the hint is gone"
        );
        m.hint(ORIGIN, &WALLS, 1.0);
        assert_ne!(
            m.predict(ORIGIN),
            WALLS[0],
            "a seen square keeps its own belief"
        );
    }

    #[test]
    fn a_forecast_blends_by_weight_and_needs_its_floor() {
        let base = memory().predict(ORIGIN);
        let mut half = with_prior(0.5, 0.0);
        half.hint(ORIGIN, &WALLS, 1.0);
        let b = half.predict(ORIGIN);
        assert!((b[1] - (0.5 * base[1] + 0.5)).abs() < 1e-12);
        let mut unsure = with_prior(0.5, 0.5);
        unsure.hint(ORIGIN, &WALLS, 0.2);
        assert_eq!(unsure.predict(ORIGIN), base);
        let mut off = Memory::new(
            Rates::default(),
            Recall {
                clone_prior: None,
                ..Recall::default()
            },
        );
        off.hint(ORIGIN, &WALLS, 1.0);
        assert_eq!(
            off.predict(ORIGIN),
            base,
            "no prior set: the hint is ignored"
        );
    }

    #[test]
    fn the_diary_answers_first_and_the_map_keeps_it_after_sleep() {
        let mut m = memory();
        for _ in 0..10 {
            m.observe(&at(ORIGIN, corner()));
        }
        let nw = Pos { x: -1, y: -1 };
        assert_eq!(m.believes(nw), Some(Cell::Wall));
        assert!(!m.contexts[0].map.knows(nw), "map changed while awake");
        m.sleep();
        assert!(m.fast.is_empty() && m.diary.is_empty());
        assert_eq!(m.believes(nw), Some(Cell::Wall));
    }

    #[test]
    fn a_word_holds_until_the_square_changes_and_teaches_its_pattern() {
        let word = said(9);
        let mut m = Memory::new(
            Rates::default(),
            Recall {
                pattern_min: 1,
                ..Recall::default()
            },
        );
        let mut food = [Cell::Empty; VIEW * VIEW];
        food[Observation::CENTER] = Cell::Food;
        m.observe(&at(ORIGIN, food));
        m.fed(ORIGIN);
        m.hear(ORIGIN, word);
        m.observe(&at(ORIGIN, [Cell::Empty; VIEW * VIEW]));
        assert_eq!(m.contexts[0].seen[&ORIGIN].said, Some(word));
        m.observe(&at(ORIGIN, food)); // grown back: a new state, no word
        assert_eq!(m.contexts[0].seen[&ORIGIN].said, None);
        m.sleep();
        let told = m.foretold(Last::Ate, 1, word).expect("learned");
        assert!(told[kind(Cell::Food)] > told[kind(Cell::Wall)]);
        assert_eq!(m.foretold(Last::Ate, 1, said(8)), None);
    }

    #[test]
    fn forgetting_maps_keeps_patterns_and_forgetting_patterns_keeps_maps() {
        let recall = Recall {
            pattern_min: 1,
            ..Recall::default()
        };
        let mut m = Memory::new(Rates::default(), recall);
        let mut v = [Cell::Empty; VIEW * VIEW];
        v[Observation::CENTER] = Cell::Food;
        m.observe(&at(ORIGIN, v));
        v[Observation::CENTER] = Cell::Empty;
        for _ in 0..5 {
            m.observe(&at(ORIGIN, v));
        }
        m.sleep();
        let taught = m.expects(Last::Saw(Cell::Empty), 3);
        assert!(taught.is_some() && m.believes(ORIGIN).is_some());
        let t = m.t;
        m.forget_maps(Rates::default());
        assert_eq!(m.believes(ORIGIN), None);
        assert_eq!((m.contexts(), m.t), (1, t));
        assert_eq!(m.expects(Last::Saw(Cell::Empty), 3), taught);
        m.forget_patterns();
        assert_eq!(
            m.expects(Last::Saw(Cell::Empty), 3),
            Memory::new(Rates::default(), recall).expects(Last::Saw(Cell::Empty), 3)
        );
    }

    #[test]
    fn forgetting_maps_keeps_rehearsal_while_forgetting_patterns_and_completion_reset_theirs() {
        let recall = Recall {
            pattern_min: 1,
            ..Recall::default()
        };
        let fresh = Memory::new(Rates::default(), recall);
        let mut m = Memory::new(Rates::default(), recall);
        for x in 0..12 {
            let p = Pos { x, y: 0 };
            let mut v = [Cell::Empty; VIEW * VIEW];
            v[Observation::CENTER] = Cell::Food;
            m.observe(&at(p, v));
            v[Observation::CENTER] = Cell::Empty;
            m.observe(&at(p, v));
        }
        assert!(m.awake > 0 && m.completer != fresh.completer);
        m.forget_completion();
        assert_eq!((m.awake, &m.completer), (0, &fresh.completer));

        m.sleep();
        assert!(!m.kept.is_empty() && m.offered > 0);
        let (kept, offered) = (m.kept.clone(), m.offered);
        m.forget_maps(Rates::default());
        assert_eq!((&m.kept, m.offered), (&kept, offered));

        m.forget_patterns();
        assert!(m.kept.is_empty() && m.offered == 0);
        m.sleep();
        assert_eq!(
            m.expects(Last::Saw(Cell::Food), 1),
            fresh.expects(Last::Saw(Cell::Food), 1)
        );
    }

    #[test]
    fn forgetting_patterns_mid_day_drops_unconsolidated_samples_but_keeps_diary_for_map() {
        let recall = Recall {
            pattern_min: 1,
            gate: Some(Gate {
                threshold: 0.5,
                ..Gate::default()
            }),
            ..Recall::default()
        };
        let fresh = Memory::new(Rates::default(), recall);
        let mut m = Memory::new(Rates::default(), recall);
        let mut v = [Cell::Empty; VIEW * VIEW];
        v[Observation::CENTER] = Cell::Food;
        for _ in 0..8 {
            m.observe(&at(ORIGIN, v));
        }
        m.sleep();
        // ORIGIN and its neighbours are now well known in the map; seeing
        // them unchanged skips the diary (filling `tally`), flipping
        // ORIGIN to Empty enters `diary` with `e.2.is_some()`, and a newly
        // sighted square enters `diary` to consolidate into the map.
        m.observe(&at(ORIGIN, v));
        v[Observation::CENTER] = Cell::Empty;
        for _ in 0..4 {
            m.observe(&at(ORIGIN, v));
        }
        let other = Pos { x: 5, y: 0 };
        v[Observation::CENTER] = Cell::Wall;
        for _ in 0..3 {
            m.observe(&at(other, v));
        }
        assert!(!m.tally.is_empty());
        assert!(m.diary.iter().any(|e| e.2.is_some()));

        m.forget_patterns();
        assert!(m.tally.is_empty() && m.kept.is_empty());
        assert!(m.diary.iter().all(|e| e.2.is_none()));

        m.sleep();
        assert!(m.kept.is_empty(), "pre-wipe diary must not re-enter kept");
        assert_eq!(
            m.expects(Last::Saw(Cell::Food), 1),
            fresh.expects(Last::Saw(Cell::Food), 1)
        );
        assert_eq!(m.believes(other), Some(Cell::Wall));
    }

    #[test]
    fn a_word_about_an_unseen_square_is_dropped() {
        let mut m = memory();
        m.hear(Pos { x: 9, y: 9 }, said(9));
        assert!(!m.contexts[0].seen.contains_key(&Pos { x: 9, y: 9 }));
    }

    #[test]
    fn a_bush_stays_food_in_the_map_though_last_seen_eaten() {
        let mut m = memory();
        let mut v = [Cell::Empty; VIEW * VIEW];
        v[Observation::CENTER] = Cell::Food;
        for _ in 0..20 {
            m.observe(&at(ORIGIN, v));
        }
        v[Observation::CENTER] = Cell::Empty; // eaten
        for _ in 0..2 {
            m.observe(&at(ORIGIN, v));
        }
        assert_eq!(m.believes(ORIGIN), Some(Cell::Empty));
        m.sleep();
        assert_eq!(m.believes(ORIGIN), Some(Cell::Food));
    }

    #[test]
    fn a_meal_is_rehearsed_until_the_place_means_food() {
        let mut plain = Memory::new(
            Rates::default(),
            Recall {
                meal_replays: 0,
                ..Recall::default()
            },
        );
        let mut rewarded = memory();
        for m in [&mut plain, &mut rewarded] {
            let mut v = [Cell::Empty; VIEW * VIEW];
            v[Observation::CENTER] = Cell::Food;
            m.observe(&at(ORIGIN, v));
            m.fed(ORIGIN);
            v[Observation::CENTER] = Cell::Empty; // eaten, then seen empty
            for _ in 0..10 {
                m.observe(&at(ORIGIN, v));
            }
            m.sleep();
        }
        assert_eq!(plain.believes(ORIGIN), Some(Cell::Empty));
        assert_eq!(rewarded.believes(ORIGIN), Some(Cell::Food));
    }

    #[test]
    fn unrehearsed_squares_decay_and_stiff_ones_decay_less() {
        let mut m = memory();
        let east = Pos { x: 5, y: 0 };
        for _ in 0..30 {
            m.observe(&at(ORIGIN, corner())); // rehearsed often: stiff
        }
        m.observe(&at(east, corner())); // seen once
        m.sleep();
        let sure = |m: &Memory, p: Pos| m.predict(p)[kind(Cell::Wall)];
        let (stiff, loose) = (Pos { x: -1, y: -1 }, Pos { x: 4, y: -1 });
        let (before_stiff, before_loose) = (sure(&m, stiff), sure(&m, loose));
        let far = Pos { x: 50, y: 50 };
        for _ in 0..2_000 {
            m.observe(&at(far, [Cell::Empty; VIEW * VIEW]));
        }
        m.sleep();
        let lost_stiff = before_stiff - sure(&m, stiff);
        let lost_loose = before_loose - sure(&m, loose);
        assert!(lost_loose > 0.05, "loose square barely faded: {lost_loose}");
        assert!(
            lost_stiff < lost_loose / 5.0,
            "{lost_stiff} vs {lost_loose}"
        );
    }

    #[test]
    fn a_decay_turn_keeps_the_rate_each_stretch_was_spent_under() {
        let day = |turn: Option<f64>| {
            let mut m = memory();
            m.observe(&at(Pos { x: 5, y: 0 }, corner()));
            m.sleep();
            let far = Pos { x: 50, y: 50 };
            for i in 0..40 {
                if let (20, Some(rate)) = (i, turn) {
                    m.set_decay(rate);
                }
                m.observe(&at(far, [Cell::Empty; VIEW * VIEW]));
            }
            m.decayed()
        };
        let whole = day(None);
        assert!(
            (day(Some(0.0)) - whole / 2.0).abs() < 1e-12,
            "off at half-day keeps the first half"
        );
        assert!(
            (day(Some(4e-4)) - whole * 1.5).abs() < 1e-12,
            "doubling applies to the second half only"
        );
    }

    #[test]
    fn a_full_diary_forces_a_nap() {
        let mut m = Memory::new(
            Rates::default(),
            Recall {
                capacity: 5,
                ..Recall::default()
            },
        );
        for _ in 0..5 {
            m.observe(&at(ORIGIN, corner()));
        }
        assert!(m.diary.is_empty());
        assert!(m.contexts[0].map.knows(ORIGIN));
    }

    /// Lives in a striped world: walls on every `period`-th column.
    fn live(m: &mut Memory, period: i32, steps: i32) {
        for s in 0..steps {
            let offset = Pos {
                x: s % 20,
                y: (s / 20) % 20,
            };
            let view = std::array::from_fn(|i| {
                let (dx, _) = Observation::view_delta(i);
                if (offset.x + dx).rem_euclid(period) == 0 {
                    Cell::Wall
                } else {
                    Cell::Empty
                }
            });
            m.observe(&at(offset, view));
        }
    }

    /// Sees food at `bush`, eats it, then watches it from beside: empty for
    /// 32 steps, then food again.
    fn eat_and_watch(m: &mut Memory, bush: Pos) {
        let beside = bush.shift(1, 0);
        let mut v = [Cell::Empty; VIEW * VIEW];
        v[3] = Cell::Food; // west
        m.observe(&at(beside, v));
        m.fed(bush);
        v[3] = Cell::Empty;
        for _ in 0..32 {
            m.observe(&at(beside, v));
        }
        v[3] = Cell::Food;
        m.observe(&at(beside, v));
    }

    /// Meals that teach the patterns in the tests below: enough for the
    /// network, which shares what it learns across ages, to settle.
    const MEALS: i32 = 300;

    /// A memory that never naps on its own.
    fn no_naps(patterns: bool) -> Memory {
        Memory::new(
            Rates::default(),
            Recall {
                capacity: 1_000,
                patterns,
                ..Recall::all_entries()
            },
        )
    }

    #[test]
    fn patterns_anticipate_regrowth_at_a_bush_never_seen_grow() {
        let food = |m: &Memory, p: Pos| m.predict(p)[kind(Cell::Food)];
        let mut results = Vec::new();
        for patterns in [false, true] {
            let mut m = no_naps(patterns);
            for i in 0..MEALS {
                eat_and_watch(&mut m, Pos { x: 10 * i, y: 0 });
                m.sleep();
            }
            // A new bush: eaten, then out of view for 40 steps.
            let bush = Pos { x: 0, y: 20 };
            let mut v = [Cell::Empty; VIEW * VIEW];
            v[Observation::CENTER] = Cell::Food;
            m.observe(&at(bush, v));
            m.fed(bush);
            v[Observation::CENTER] = Cell::Empty;
            m.observe(&at(bush, v));
            let away = Pos { x: 0, y: 30 };
            for _ in 0..40 {
                m.observe(&at(away, [Cell::Empty; VIEW * VIEW]));
            }
            results.push(food(&m, bush));
        }
        assert!(results[0] < 0.3, "without patterns: {}", results[0]);
        assert!(results[1] > 0.8, "with patterns: {}", results[1]);
    }

    #[test]
    fn patterns_learn_only_in_sleep() {
        let mut m = no_naps(true);
        m.recall.capacity = 100_000;
        for i in 0..MEALS {
            eat_and_watch(&mut m, Pos { x: 10 * i, y: 0 });
        }
        assert_eq!(m.patterns.predict(Last::Ate, 40, None), None);
        m.sleep();
        assert!(m.patterns.predict(Last::Ate, 40, None).is_some());
    }

    #[test]
    fn a_switch_moves_what_was_seen_since_the_old_map_stopped_fitting() {
        let mut m = memory();
        live(&mut m, 3, 2_000);
        let before = m.contexts[0].seen.len();
        live(&mut m, 4, 2_000);
        let since = m.lost_since;
        let stale = |c: &Context| c.seen.values().filter(|s| s.sensed >= since).count();
        assert_eq!(m.active(), 1);
        assert_eq!(stale(&m.contexts[0]), 0, "world B's squares left in A");
        assert!(!m.contexts[1].seen.is_empty() && before > 0);
    }

    #[test]
    fn a_new_world_gets_a_new_map_and_the_old_one_is_recalled() {
        let mut m = memory();
        live(&mut m, 3, 2_000);
        assert_eq!((m.contexts(), m.active()), (1, 0));
        live(&mut m, 4, 2_000);
        assert_eq!((m.contexts(), m.active()), (2, 1), "no new map for B");
        live(&mut m, 3, 1_000);
        assert_eq!(m.active(), 0, "world A not recalled");
        assert_eq!(m.contexts(), 2);
        assert_eq!(m.believes(Pos { x: 3, y: 5 }), Some(Cell::Wall));
    }

    #[test]
    fn an_old_map_is_recalled_only_when_it_fits_clearly_better() {
        let mut m = memory();
        let schema = m.contexts[0].map.schema();
        m.contexts.push(Context::new(schema));
        let mut fits = |active: f64, old: f64| {
            m.contexts[0].fit = active;
            m.contexts[1].fit = old;
            m.recognises(1)
        };
        assert!(!fits(0.35, 0.28), "a near tie is not evidence");
        assert!(fits(0.35, 0.15));
        assert!(!fits(0.9, 0.35), "the old map must fit too");
    }

    #[test]
    fn doubt_drains_rather_than_vanishing() {
        let mut m = memory();
        m.contexts[0].samples = m.recall.settle;
        m.contexts[0].fit = 0.9;
        m.reconsider(9);
        m.reconsider(9);
        m.contexts[0].fit = 0.1;
        m.reconsider(9);
        assert_eq!(m.lost, 9, "one good step does not erase two bad ones");
    }

    #[test]
    fn what_is_sensed_in_doubt_stays_out_of_the_map() {
        let mut m = no_naps(false);
        m.lost = 100; // in doubt from before anything below was sensed
        let far = Pos { x: 50, y: 50 };
        m.observe(&at(far, corner()));
        m.sleep();
        assert!(
            !m.contexts[0].map.knows(far),
            "doubtful sighting written in"
        );
        m.lost = 0;
        m.sleep();
        assert!(m.contexts[0].map.knows(far));
    }

    #[test]
    fn a_regrowth_counts_against_the_map_even_with_patterns() {
        let mut m = no_naps(true);
        for i in 0..MEALS {
            eat_and_watch(&mut m, Pos { x: 10 * i, y: 0 });
            m.sleep();
        }
        // A square the map knows as empty, eaten from 40 steps ago.
        let bush = Pos { x: 0, y: 20 };
        for _ in 0..20 {
            m.observe(&at(bush, [Cell::Empty; VIEW * VIEW]));
        }
        m.sleep();
        let ate = Seen::new(Last::Ate, m.t - 40);
        m.contexts[0].seen.insert(bush, ate);
        let before = m.contexts[0].fit;
        let mut v = [Cell::Empty; VIEW * VIEW];
        v[Observation::CENTER] = Cell::Food;
        m.observe(&at(bush, v));
        let rise = m.contexts[0].fit - before;
        assert!(rise > 0.02, "regrowth excused: {rise}");
    }

    fn gated(span: usize) -> Memory {
        Memory::new(
            Rates::default(),
            Recall {
                capacity: 1_000,
                patterns: false,
                gate: Some(Gate {
                    threshold: 0.1,
                    span,
                    ..Gate::default()
                }),
                ..Recall::default()
            },
        )
    }

    /// Learns the corner well enough that the map is sure of it.
    fn knows_the_corner(m: &mut Memory) {
        for _ in 0..5 {
            for _ in 0..10 {
                m.observe(&at(ORIGIN, corner()));
            }
            m.sleep();
        }
    }

    #[test]
    fn the_gate_writes_what_long_term_memory_did_not_know() {
        let mut m = gated(18);
        m.observe(&at(ORIGIN, corner()));
        assert_eq!(m.traffic().written, 9, "unknown squares all pass");
    }

    #[test]
    fn what_was_expected_leaves_only_a_confirmation() {
        let mut m = gated(18);
        knows_the_corner(&mut m);
        let nw = Pos { x: -1, y: -1 };
        let stiff = m.contexts[0].stiffness[&nw];
        m.observe(&at(ORIGIN, corner()));
        assert!(m.diary.is_empty(), "expected sightings written");
        assert_eq!(
            m.explain(nw),
            (m.in_mind(nw).expect("held"), Source::Active)
        );
        m.sleep();
        assert_eq!(m.contexts[0].stiffness[&nw], stiff + 1);
        assert_eq!(m.believes(nw), Some(Cell::Wall));
    }

    #[test]
    fn a_change_is_written_and_counted() {
        let mut m = gated(18);
        knows_the_corner(&mut m);
        let before = m.traffic();
        m.observe(&at(ORIGIN, [Cell::Empty; VIEW * VIEW])); // the wall is gone
        let t = m.traffic();
        assert_eq!(t.written - before.written, 1);
        assert_eq!(t.unexpected - before.unexpected, 1);
        assert_eq!(t.unexpected_written - before.unexpected_written, 1);
        assert_eq!(m.diary.len(), 1);
    }

    #[test]
    fn a_square_it_ate_from_is_always_written() {
        let mut m = gated(18);
        knows_the_corner(&mut m);
        m.fed(ORIGIN);
        m.observe(&at(ORIGIN, corner()));
        assert_eq!(m.diary.len(), 1, "only the eaten square");
        assert_eq!(m.diary[0].0, ORIGIN);
    }

    #[test]
    fn active_memory_holds_only_its_span() {
        let mut m = gated(4);
        m.observe(&at(ORIGIN, corner()));
        assert_eq!(m.working.len(), 4);
        let last = Pos { x: 1, y: 1 };
        assert!(m.in_mind(last).is_some(), "the most recent square dropped");
        assert!(m.in_mind(Pos { x: -1, y: -1 }).is_none());
    }

    #[test]
    fn confirmations_still_teach_the_patterns_they_confirm() {
        let mut m = gated(18);
        m.recall.patterns = true;
        knows_the_corner(&mut m);
        let before = m.patterns.clone();
        m.observe(&at(ORIGIN, corner()));
        assert!(m.diary.is_empty() && !m.tally.is_empty());
        m.sleep();
        assert_ne!(m.patterns, before, "confirmations taught nothing");
        assert!(m.tally.is_empty());
    }

    #[test]
    fn without_a_gate_every_sighting_is_written() {
        let mut m = no_naps(false);
        knows_the_corner(&mut m);
        m.observe(&at(ORIGIN, corner()));
        assert_eq!(m.diary.len(), 9);
        assert!(m.working.is_empty() && m.confirmed.is_empty());
    }

    #[test]
    fn a_budget_replays_the_most_surprising_ties_going_to_the_latest() {
        let entry = |x: i32, e: f64| (Pos { x, y: 0 }, Cell::Empty, None, e);
        let diary = [entry(0, 0.5), entry(1, 0.1), entry(2, 0.5), entry(3, 0.9)];
        assert_eq!(chosen(&diary, Some(2)), [false, false, true, true]);
        assert_eq!(chosen(&diary, None), [true; 4]);
        assert_eq!(chosen(&diary, Some(9)), [true; 4]);
    }

    #[test]
    fn spread_interleaves_groups_evenly_keeping_their_order() {
        let s = |n: u64| (Last::Ate, n, None::<Said>, Cell::Empty);
        let order = spread(vec![vec![s(1), s(2)], vec![], vec![s(3), s(4), s(5), s(6)]]);
        let ages: Vec<u64> = order.iter().map(|x| x.1).collect();
        assert_eq!(ages, [3, 1, 4, 5, 2, 6]);
    }

    #[test]
    fn a_fair_budget_keeps_the_days_share_of_changes() {
        let entry = |x: i32, seen: Cell, e: f64| {
            let at = Pos { x, y: 0 };
            (at, seen, Some((Last::Ate, 40, None)), e)
        };
        // One change in four; the three non-changes are the most surprising.
        let diary = [
            entry(0, Cell::Food, 0.1),
            entry(1, Cell::Empty, 0.9),
            entry(2, Cell::Empty, 0.8),
            entry(3, Cell::Empty, 0.7),
        ];
        assert_eq!(chosen(&diary, Some(2)), [false, true, true, false]);
        assert_eq!(chosen_fairly(&diary, Some(2)), [true, true, false, false]);
        assert_eq!(chosen_fairly(&diary, Some(3)), [true, true, true, false]);
        assert_eq!(chosen_fairly(&diary, None), [true; 4]);
    }

    #[test]
    fn the_runtime_default_is_the_fixed_treatment_plus_the_map_budget_completion_and_dreams() {
        let default = Recall::default();
        assert_eq!(default.replay_budget, Some(144));
        assert_eq!(default.completion, Some(CompletionNet::default()));
        assert_eq!(default.dream, Some(Dream::default()));
        assert_eq!(Recall::fixed_net().completion, None);
        assert_eq!(Recall::all_entries().completion, None);
        assert_eq!(Recall::fixed_net().dream, None);
        assert_eq!(
            Recall {
                replay_budget: None,
                completion: None,
                dream: None,
                ..default
            },
            Recall::fixed_net()
        );
    }

    #[test]
    fn the_default_is_the_fixed_treatment_and_the_reference_changes_only_replay() {
        let (reference, fixed) = (Recall::all_entries(), Recall::fixed_net());
        assert_eq!(reference.replay_budget, None);
        assert_eq!(fixed.replay_budget, None);
        assert_eq!(reference.net_replay, None);
        assert!(!reference.fair_mix);
        assert_eq!(reference.net_boost, None);
        assert_eq!(
            fixed.net_replay,
            Some(NetReplay {
                budget: 200,
                rehearsal: 64
            })
        );
        assert!(fixed.fair_mix);
        assert_eq!(fixed.net_boost, Some(1.25));
        // Nothing else differs between the two.
        let same = Recall {
            net_replay: None,
            fair_mix: false,
            net_boost: None,
            ..fixed
        };
        assert_eq!(same, reference);
    }

    #[test]
    fn a_boost_stands_in_for_the_entries_left_out_up_to_its_cap() {
        let entry = |x: i32, seen: Cell| {
            let at = Pos { x, y: 0 };
            (at, seen, Some((Last::Ate, 40, None)), 0.5)
        };
        // Two changes (food seen after eaten) and four non-changes; of four
        // taught, one change stands for two and three non-changes for four.
        let mut diary = vec![entry(0, Cell::Food), entry(1, Cell::Food)];
        diary.extend((2..6).map(|x| entry(x, Cell::Empty)));
        let pick = chosen_fairly(&diary, Some(4));
        let third = 4.0 / 3.0;
        let fair = boosts(&diary, &pick, true, 8.0);
        assert_eq!(fair, [2.0, 2.0, third, third, third, third]);
        assert_eq!(boosts(&diary, &pick, true, 1.5)[0], 1.5);
        assert_eq!(boosts(&diary, &pick, false, 8.0), [1.5; 6]);
        assert_eq!(boosts(&diary, &pick, true, 0.5)[0], 1.0, "never below 1");
    }

    #[test]
    fn with_a_budget_sleep_learns_only_what_surprised_it() {
        let mut m = Memory::new(
            Rates::default(),
            Recall {
                replay_budget: Some(1),
                ..Recall::default()
            },
        );
        let (wall, open) = (Pos { x: -1, y: -1 }, Pos { x: 1, y: 1 });
        m.diary = vec![
            (wall, Cell::Wall, None, 0.9),
            (open, Cell::Empty, None, 0.2),
        ];
        m.sleep();
        assert_eq!(m.traffic().replayed, 1);
        let map = &m.contexts[0].map;
        assert!(map.knows(wall), "the surprise was not replayed");
        assert!(!map.knows(open), "more than the budget was replayed");
    }

    #[test]
    fn a_network_budget_teaches_rehearsal_then_todays_surprises() {
        let mut m = Memory::new(
            Rates::default(),
            Recall {
                net_replay: Some(NetReplay {
                    budget: 2,
                    rehearsal: 3,
                }),
                ..Recall::default()
            },
        );
        let entry = |x: i32, e: f64| (Pos { x, y: 0 }, Cell::Empty, Some((Last::Ate, 5, None)), e);
        m.diary = (0..16).map(|x| entry(x, f64::from(x))).collect();
        m.sleep();
        assert_eq!(m.traffic().taught, 2, "nothing kept to rehearse yet");
        assert_eq!(m.kept.len(), 2, "every 8th of the day is kept");
        m.diary = (0..16).map(|x| entry(x, f64::from(x))).collect();
        m.sleep();
        assert_eq!(m.traffic().taught, 2 + 2 + 2, "both kept, then the budget");
    }

    #[test]
    fn landmarks_weigh_steady_squares_and_off_changes_nothing() {
        let l = Landmarks { gain: 2.0, cap: 4 };
        assert_eq!(l.weight(None), 1.0);
        let st = |n, changes| Stability {
            last: Cell::Empty,
            n,
            changes,
        };
        assert_eq!(l.weight(Some(&st(4, 0))), 3.0);
        assert_eq!(l.weight(Some(&st(8, 0))), 3.0, "capped");
        assert_eq!(l.weight(Some(&st(2, 0))), 2.0);
        assert!(l.weight(Some(&st(4, 2))) < l.weight(Some(&st(4, 0))));
        assert_eq!(l.weight(Some(&st(4, 4))), 1.0, "always changing");
    }

    #[test]
    fn a_changing_square_counts_changes() {
        let mut c = Context::new(PredictiveCoding::new(Rates::default()));
        for cell in [Cell::Empty, Cell::Empty, Cell::Wall, Cell::Wall] {
            c.note(ORIGIN, cell);
        }
        let st = c.stability[&ORIGIN];
        assert_eq!((st.n, st.changes), (4, 1));
    }

    #[test]
    fn it_can_say_where_a_belief_comes_from() {
        let mut m = no_naps(false);
        let nw = Pos { x: -1, y: -1 };
        assert_eq!(m.explain(nw).1, Source::Unknown);
        m.observe(&at(ORIGIN, corner()));
        assert_eq!(m.explain(nw).1, Source::Diary);
        m.sleep();
        let (belief, source) = m.explain(nw);
        assert_eq!(source, Source::Map);
        assert_eq!(most_likely(&belief), Some(Cell::Wall));
        assert_eq!(
            m.recalls(0, nw).map(|b| most_likely(&b)),
            Some(Some(Cell::Wall))
        );
        assert_eq!(m.recalls(1, nw), None);
    }

    fn dreamer(dream: Option<Dream>, completion: bool) -> Memory {
        let recall = Recall {
            replay_budget: None,
            dream,
            completion: completion.then(CompletionNet::default),
            ..Recall::default()
        };
        Memory::new(Rates::default(), recall)
    }

    /// Views over the 5x5 around `centre`, `passes` times: its inner 3x3
    /// has all eight neighbours seen.
    fn patch(m: &mut Memory, centre: Pos, passes: usize) {
        for _ in 0..passes {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    m.observe(&at(centre.shift(dx, dy), corner()));
                }
            }
        }
    }

    const FAR: Pos = Pos { x: 40, y: 40 };

    /// A day at home, a sleep, a glimpse far off, a sleep: the second
    /// sleep dreams of home, which it did not see today.
    fn two_days(m: &mut Memory) {
        patch(m, ORIGIN, 4);
        m.sleep();
        m.observe(&at(FAR, corner()));
        m.sleep();
    }

    /// A map that has learned `cells`, `times` replays each.
    fn painted(cells: &[(Pos, Cell)], times: usize) -> Context {
        let rates = Rates {
            sensory: 0.2,
            ..Rates::default()
        };
        let mut ctx = Context::new(PredictiveCoding::new(rates));
        for &(p, c) in cells {
            for _ in 0..times {
                ctx.map.learn(p, c);
            }
        }
        ctx
    }

    /// The 3x3 around `centre`: walls, with `middle` in the middle.
    fn ring(centre: Pos, middle: Cell) -> Vec<(Pos, Cell)> {
        (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| {
                let kind = if (dx, dy) == (0, 0) {
                    middle
                } else {
                    Cell::Wall
                };
                (centre.shift(dx, dy), kind)
            })
            .collect()
    }

    #[test]
    fn dreaming_is_on_by_default_and_starts_at_the_design_values() {
        assert_eq!(Recall::default().dream, Some(Dream::default()));
        assert_eq!(Recall::all_entries().dream, None);
        let d = Dream::default();
        assert_eq!((d.per_sleep, d.length), (8, 8));
        assert_eq!(
            (d.elsewhere, d.splice, d.sure, d.weight),
            (0.75, 0.25, 0.8, 0.5)
        );
    }

    #[test]
    fn dreams_teach_the_completion_net_and_nothing_else() {
        let mut on = dreamer(Some(Dream::default()), true);
        let mut off = dreamer(None, true);
        two_days(&mut on);
        two_days(&mut off);
        assert!(on.dreams().taught > 0, "{:?}", on.dreams());
        assert_ne!(on.completer, off.completer, "the net learned");
        assert_eq!(on.contexts.len(), off.contexts.len());
        for (a, b) in on.contexts.iter().zip(&off.contexts) {
            assert_eq!(a.map, b.map, "maps untouched");
            assert_eq!(a.stiffness, b.stiffness, "stiffness untouched");
            assert_eq!(a.seen, b.seen);
        }
        assert_eq!(on.patterns, off.patterns, "patterns untouched");
        assert_eq!(on.kept, off.kept);
        assert_eq!(on.traffic, off.traffic);
        assert_eq!(on.diary.len(), off.diary.len());
    }

    #[test]
    fn dreams_never_outweigh_the_first_sightings_since_the_last_full_sleep() {
        let mut m = dreamer(Some(Dream::default()), true);
        patch(&mut m, ORIGIN, 4);
        m.sleep();
        let first = m.dreams();
        m.observe(&at(FAR, corner()));
        m.sleep();
        let second = m.dreams().taught - first.taught;
        assert!(second > 0);
        assert!(
            second <= 9,
            "one far view: nine first sightings, {second} taught"
        );
        m.sleep();
        assert_eq!(
            m.dreams().taught - first.taught,
            second,
            "nothing seen since"
        );
        assert_eq!(m.dreams().sleeps, 3);
    }

    #[test]
    fn without_the_completion_net_it_dreams_nothing_and_draws_nothing() {
        let mut m = dreamer(Some(Dream::default()), false);
        two_days(&mut m);
        assert_eq!(m.dreams(), Dreams::default());
        assert_eq!(m.dreamer, Some(Rng::new(DREAM_SALT)));
    }

    #[test]
    fn a_dreamed_square_teaches_only_if_sure_fully_seen_and_not_from_today() {
        let mut cells = ring(ORIGIN, Cell::Empty);
        cells.push((Pos { x: 9, y: 9 }, Cell::Wall));
        let sure = painted(&cells, 20);
        let unsure = painted(&ring(ORIGIN, Cell::Empty), 1);
        let maps = [sure, unsure];
        let today = HashSet::from([ORIGIN]);
        let none = HashSet::new();
        let night = |lived, today| Night {
            maps: &maps,
            cfg: Dream::default(),
            lived,
            today,
            places: None,
        };
        let (around, target) = night(0, &none).sample(0, ORIGIN).expect("passes");
        assert_eq!(most_likely(&target), Some(Cell::Empty), "a soft target");
        assert!(target[kind(Cell::Empty)] < 1.0);
        assert!(
            around
                .iter()
                .all(|b| b.is_some_and(|b| most_likely(&b) == Some(Cell::Wall)))
        );
        assert!(night(0, &today).sample(0, ORIGIN).is_none(), "seen today");
        assert!(
            night(1, &today).sample(0, ORIGIN).is_some(),
            "today is another map's"
        );
        assert!(
            night(0, &none).sample(0, Pos { x: 9, y: 9 }).is_none(),
            "neighbours unseen"
        );
        assert!(night(0, &none).sample(1, ORIGIN).is_none(), "not sure");
    }

    #[test]
    fn a_splice_jumps_only_to_an_exact_match_in_another_map() {
        let (here, twin, odd) = (
            Pos { x: 30, y: 30 },
            Pos { x: 10, y: 10 },
            Pos { x: 20, y: 20 },
        );
        let mut home = ring(ORIGIN, Cell::Empty);
        home.extend(ring(here, Cell::Empty));
        let mut other = ring(twin, Cell::Empty);
        other.extend(ring(odd, Cell::Food));
        let maps = [painted(&home, 20), painted(&other, 20)];
        let today = HashSet::new();
        let mut night = Night {
            maps: &maps,
            cfg: Dream::default(),
            lived: 0,
            today: &today,
            places: None,
        };
        let mut rng = Rng::new(1);
        for _ in 0..20 {
            assert_eq!(night.splice(&mut rng, 0, ORIGIN), Some((1, twin)));
        }
        assert_eq!(
            night.splice(&mut rng, 1, odd),
            None,
            "no match anywhere else"
        );
        assert_eq!(
            night.splice(&mut rng, 0, Pos { x: 9, y: 9 }),
            None,
            "not fully seen"
        );
    }

    #[test]
    fn dreams_walk_and_splice_between_maps() {
        let mut home = ring(ORIGIN, Cell::Empty);
        home.extend(ring(Pos { x: 2, y: 0 }, Cell::Empty));
        let other = ring(Pos { x: 10, y: 10 }, Cell::Empty);
        let maps = [painted(&home, 20), painted(&other, 20)];
        let today = HashSet::new();
        let mut night = Night {
            maps: &maps,
            cfg: Dream {
                splice: 1.0,
                ..Dream::default()
            },
            lived: 1,
            today: &today,
            places: None,
        };
        let (mut rng, mut out, mut counts) = (Rng::new(3), Vec::new(), Dreams::default());
        for _ in 0..40 {
            night.walk(&mut rng, &mut out, &mut counts);
        }
        assert_eq!(counts.walks, 40);
        assert!(counts.splices > 0, "{counts:?}");
        assert!(counts.kept > 0 && counts.kept <= counts.squares);
        assert_eq!(out.len() as u64, counts.kept);
    }

    #[test]
    fn sync_confirmed_clears_stale_fast_shadow_and_periodic_nap_respects_doubt_and_decay_turn() {
        let mut m = Memory::new(
            Rates::default(),
            Recall {
                capacity: 1_000,
                patterns: false,
                gate: Some(Gate {
                    threshold: 0.1,
                    span: 9,
                    nap_every: Some(4),
                    sync_confirmed: true,
                }),
                ..Recall::default()
            },
        );
        // Consolidate Food at ORIGIN into ctx.map.
        let mut v_food = [Cell::Empty; VIEW * VIEW];
        v_food[Observation::CENTER] = Cell::Food;
        for _ in 0..5 {
            for _ in 0..10 {
                m.observe(&at(ORIGIN, v_food));
            }
            m.sleep();
        }
        assert_eq!(m.believes(ORIGIN), Some(Cell::Food));

        // 1) Surprising Empty sighting writes `fast[ORIGIN] = Empty`.
        m.observe(&at(ORIGIN, [Cell::Empty; VIEW * VIEW]));
        assert!(m.fast.contains_key(&ORIGIN));

        // 2) Confirming Food sighting (`!written`) removes stale `fast[ORIGIN]` so
        // scrolling ORIGIN out of `working` (`span = 9`) exposes `ctx.map`'s Food!
        m.observe(&at(ORIGIN, v_food));
        assert!(
            !m.fast.contains_key(&ORIGIN),
            "stale fast entry must be cleared on confirmation"
        );
        m.observe(&at(FAR, [Cell::Empty; VIEW * VIEW]));
        assert!(
            m.in_mind(ORIGIN).is_none(),
            "scrolled out of working span=9"
        );
        assert_eq!(
            m.believes(ORIGIN),
            Some(Cell::Food),
            "stale fast Empty must not shadow confirmed Food in ctx.map"
        );

        // 3) Turning decay dial mid-day must not reset `last_consolidated`, and
        // periodic naps must wait while `lost > 0` (in doubt) until doubt drains to 0.
        m.set_decay(1e-4);
        m.lost = 18;
        let naps_before = m.traffic().naps;
        m.observe(&at(FAR, [Cell::Empty; VIEW * VIEW]));
        assert_eq!(
            m.lost, 9,
            "one fitting 9-square step drains doubt from 18 to 9"
        );
        assert_eq!(
            m.traffic().naps,
            naps_before,
            "must not periodic-nap while still in doubt"
        );
        m.observe(&at(FAR, [Cell::Empty; VIEW * VIEW]));
        assert_eq!(m.lost, 0, "second fitting 9-square step drains doubt to 0");
        assert_eq!(
            m.traffic().naps,
            naps_before + 1,
            "periodic nap fires once doubt clears"
        );
    }
}
