//! Words: two-way slow associative links between discrete [`Word`] symbols and
//! [`Concepts`] categories (card #1191, docs/words, D249, D252, D253).
//!
//! Read-only and off by default (`D1`, `D30`): `Apprentice` holds none, so
//! every existing life and golden hash stays bit-for-bit identical. No string,
//! LLM embedding, `Cell` kind, or world id ever enters [`Words`] (`D16`, `D18`,
//! `D129`, `D147`).

use std::thread;

use serde::Serialize;

use crate::agent::{Agent, RandomAgent};
use crate::body::{Action, Word};
use crate::concepts::{
    self, Concept, Concepts, Error, FIRST_STEPS, NEW_STEPS, Watcher, life as concepts_life,
};
use crate::model::{KINDS, kind};
use crate::physics::{input, target};
use crate::rng::Rng;
use crate::sim::{Config, Sim};
use crate::world::Cell;

/// Maximum distinct `Word(u8)` slots in one life (`D146`).
pub const WORDS: usize = 256;

/// Offline view-truth category count (`Food`, `Wall`, `Hazard`, `Empty`/all-empty).
pub const CATEGORIES: usize = 4;
pub const CAT_FOOD: usize = 0;
pub const CAT_WALL: usize = 1;
pub const CAT_HAZARD: usize = 2;
pub const CAT_EMPTY: usize = 3;
pub const CATEGORY_NAMES: [&str; CATEGORIES] = ["Food", "Wall", "Hazard", "Empty"];

const TRACE_FLOOR: f64 = 0.05;
const VOCAB_SALT: u64 = 0x776f_7264_5f76_6f63;
const RANDOM_SPEAKER_SALT: u64 = 0x776f_7264_5f72_6e64;
const PROBE_SALT: u64 = 0x776f_7264_5f70_7262;
const LEAK_SALT: u64 = 0x776f_7264_5f6c_6561;
const RELABEL_OFFSET: u8 = 73;

/// Slow associative link settings (`D249`, `D252`, `D253`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Settings {
    /// Pre-gated delta-rule step size in `(0.0, 1.0]`.
    pub rate: f64,
    /// Optional per-concept eligibility-trace decay in `[0.0, 1.0)`; `0.0` is WTA.
    pub decay: f64,
    /// Per-word incoming dendritic column-sum contrast exponent in `[0.0, 2.0]`;
    /// `0.0` is unnormalized (`D253`).
    pub contrast: f64,
}

impl Settings {
    /// Frozen candidate chosen on spent seeds 101-110 (`D252`, `D253`).
    pub const PINNED: Self = Self {
        rate: 0.05,
        decay: 0.0,
        contrast: 1.0,
    };
}

/// Shared two-world evaluation parameters for card #1191 (`D249`, `D252`, `D253`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Life {
    pub concepts: concepts::Settings,
    pub words: Settings,
    pub first: usize,
    pub new: usize,
}

impl Life {
    /// Frozen candidate for card #1191 (`D248`, `D249`, `D252`, `D253`).
    pub const PINNED: Self = Self {
        concepts: concepts::Settings::PINNED,
        words: Settings::PINNED,
        first: FIRST_STEPS,
        new: NEW_STEPS,
    };
}

/// Pure two-way `Word(u8) <-> Concept` slow associative learner (`D249`).
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    s: Settings,
    concepts: usize,
    heard: [bool; WORDS],
    heard_order: Vec<Word>,
    /// `Word -> Concept` comprehension rows: `w2c[word][concept]`.
    w2c: Vec<Vec<f64>>,
    /// `Concept -> Word` production rows: `c2w[concept][word]`.
    c2w: Vec<[f64; WORDS]>,
    /// Optional per-concept eligibility trace when `s.decay > 0.0`.
    trace: Vec<f64>,
}

impl Words {
    pub fn new(s: Settings) -> Self {
        Self {
            s,
            concepts: 0,
            heard: [false; WORDS],
            heard_order: Vec::new(),
            w2c: vec![Vec::new(); WORDS],
            c2w: Vec::new(),
            trace: Vec::new(),
        }
    }

    pub fn settings(&self) -> Settings {
        self.s
    }

    pub fn concepts_len(&self) -> usize {
        self.concepts
    }

    pub fn heard(&self, word: Word) -> bool {
        self.heard[usize::from(word.0)]
    }

    /// Distinct heard words in first-heard order (`D147` relabel invariance).
    pub fn heard_order(&self) -> &[Word] {
        &self.heard_order
    }

    /// Read-only `Word -> Concept` comprehension row for `word` (`D259`).
    pub fn w2c_row(&self, word: Word) -> &[f64] {
        &self.w2c[usize::from(word.0)]
    }

    /// Read-only `Concept -> Word` production row for `concept_id` (`D259`).
    pub fn c2w_row(&self, concept_id: usize) -> Option<&[f64; WORDS]> {
        self.c2w.get(concept_id)
    }

    fn grow_to(&mut self, n_concepts: usize) {
        if n_concepts > self.concepts {
            for row in &mut self.w2c {
                row.resize(n_concepts, 0.0);
            }
            self.c2w.resize(n_concepts, [0.0; WORDS]);
            self.trace.resize(n_concepts, 0.0);
            self.concepts = n_concepts;
        }
    }

    /// Advances one step with winning concept `winner` (out of `n_concepts`)
    /// and optional spoken `heard`. Silent steps (`None`) move no weights (`D249`).
    pub fn step(&mut self, winner: usize, n_concepts: usize, heard: Option<Word>) {
        let total = n_concepts.max(winner + 1);
        self.grow_to(total);

        if self.s.decay > 0.0 {
            for t in &mut self.trace {
                *t *= self.s.decay;
                if *t < TRACE_FLOOR {
                    *t = 0.0;
                }
            }
            self.trace[winner] = 1.0;
        }

        let Some(word) = heard else {
            return;
        };
        let w = usize::from(word.0);
        if !self.heard[w] {
            self.heard[w] = true;
            self.heard_order.push(word);
        }

        let rate = self.s.rate;
        if self.s.decay > 0.0 {
            let sum: f64 = self.trace.iter().sum();
            let inv = if sum > 0.0 { 1.0 / sum } else { 0.0 };
            for c in 0..self.concepts {
                let a = self.trace[c] * inv;
                self.w2c[w][c] += rate * (a - self.w2c[w][c]);
                if a > 0.0 {
                    let eff = rate * a;
                    let row = &mut self.c2w[c];
                    for (wp, weight) in row.iter_mut().enumerate() {
                        let tgt = if wp == w { 1.0 } else { 0.0 };
                        *weight += eff * (tgt - *weight);
                    }
                }
            }
        } else {
            for c in 0..self.concepts {
                let a = if c == winner { 1.0 } else { 0.0 };
                self.w2c[w][c] += rate * (a - self.w2c[w][c]);
            }
            let row = &mut self.c2w[winner];
            for (wp, weight) in row.iter_mut().enumerate() {
                let tgt = if wp == w { 1.0 } else { 0.0 };
                *weight += rate * (tgt - *weight);
            }
        }
    }

    /// Learned `Word -> Concept` weights for `word`, or `None` if never heard (`D147`).
    pub fn comprehend(&self, word: Word) -> Option<&[f64]> {
        self.heard(word)
            .then(|| self.w2c[usize::from(word.0)].as_slice())
    }

    /// Learned association from `word` to `concept_id` (`0.0` if unheard or out of range).
    pub fn match_concept(&self, word: Word, concept_id: usize) -> f64 {
        self.comprehend(word)
            .and_then(|row| row.get(concept_id).copied())
            .unwrap_or(0.0)
    }

    /// Dot product of `word`'s concept distribution with `activity` (`0.0` if unheard).
    pub fn match_activity(&self, word: Word, activity: &[f64]) -> f64 {
        self.comprehend(word).map_or(0.0, |row| {
            row.iter().zip(activity).map(|(w, a)| w * a).sum()
        })
    }

    fn col_sum(&self, w: usize) -> f64 {
        self.c2w.iter().map(|row| row[w]).sum()
    }

    fn scale_production(&self, w: usize, raw: f64) -> f64 {
        if self.s.contrast == 0.0 {
            return raw;
        }
        if raw <= 0.0 {
            return 0.0;
        }
        let cs = self.col_sum(w);
        if cs <= 0.0 {
            0.0
        } else if self.s.contrast == 1.0 {
            raw / cs
        } else {
            raw / crate::math::powf(cs, self.s.contrast)
        }
    }

    /// Candidate heard words and their `Concept -> Word` scores in `heard_order` (`D253`).
    pub fn word_scores(&self, activity: &[f64]) -> Vec<(Word, f64)> {
        self.heard_order
            .iter()
            .map(|&word| {
                let w = usize::from(word.0);
                let raw: f64 = self
                    .c2w
                    .iter()
                    .zip(activity)
                    .map(|(row, &a)| a * row[w])
                    .sum();
                (word, self.scale_production(w, raw))
            })
            .collect()
    }

    /// Highest-scoring heard word for `activity` (`None` if no heard word scores `> 0.0`).
    pub fn produce(&self, activity: &[f64]) -> Option<Word> {
        let mut best: Option<(Word, f64)> = None;
        for (word, score) in self.word_scores(activity) {
            if score > 0.0 && best.is_none_or(|(_, b)| score > b) {
                best = Some((word, score));
            }
        }
        best.map(|(w, _)| w)
    }

    /// Highest-scoring heard word for a single winning `concept_id` (`D253`).
    pub fn produce_concept(&self, concept_id: usize) -> Option<Word> {
        let row = self.c2w.get(concept_id)?;
        let mut best: Option<(Word, f64)> = None;
        for &word in &self.heard_order {
            let w = usize::from(word.0);
            let score = self.scale_production(w, row[w]);
            if score > 0.0 && best.is_none_or(|(_, b)| score > b) {
                best = Some((word, score));
            }
        }
        best.map(|(w, _)| w)
    }

    /// Forced choice over `heard_order`, breaking exact ties (`<= 1e-12`) uniformly
    /// via `rng` so `zero_all` hits `1 / heard_count` chance (`D249`, `D252`).
    pub fn produce_forced(&self, activity: &[f64], rng: &mut Rng) -> Option<Word> {
        let scores = self.word_scores(activity);
        let max = scores
            .iter()
            .map(|&(_, s)| s)
            .fold(f64::NEG_INFINITY, f64::max);
        if !max.is_finite() {
            return None;
        }
        let tied: Vec<Word> = scores
            .into_iter()
            .filter(|&(_, s)| (max - s).abs() <= 1e-12)
            .map(|(w, _)| w)
            .collect();
        if tied.is_empty() {
            None
        } else {
            Some(tied[rng.below(tied.len())])
        }
    }

    /// Contrast-scaled `Concept -> Word` production score for `(concept_id, word)`
    /// (`0.0` if unheard or out of range, `D253`, `D287`).
    pub fn production_score(&self, concept_id: usize, word: Word) -> f64 {
        if !self.heard(word) {
            return 0.0;
        }
        let w = usize::from(word.0);
        self.c2w
            .get(concept_id)
            .map_or(0.0, |row| self.scale_production(w, row[w]))
    }

    /// Forced speaking-turn production over [`Self::heard_order`] for optional
    /// foveal `concept_id` (`D253`, `D280`, `D287`): returns `None` when
    /// `heard_order` is empty (`0` unheard emissions) and draws from `rng` only
    /// when `tied.len() > 1` (`|max - score| <= 1e-12`).
    pub fn produce_concept_turn(&self, concept_id: Option<usize>, rng: &mut Rng) -> Option<Word> {
        if self.heard_order.is_empty() {
            return None;
        }
        let row = concept_id.and_then(|c| self.c2w.get(c));
        let mut max = f64::NEG_INFINITY;
        let mut scores = Vec::with_capacity(self.heard_order.len());
        for &word in &self.heard_order {
            let w = usize::from(word.0);
            let score = row.map_or(0.0, |r| self.scale_production(w, r[w]));
            if score > max {
                max = score;
            }
            scores.push((word, score));
        }
        if !max.is_finite() {
            return None;
        }
        let tied: Vec<Word> = scores
            .into_iter()
            .filter(|&(_, s)| (max - s).abs() <= 1e-12)
            .map(|(w, _)| w)
            .collect();
        match tied.len() {
            0 => None,
            1 => Some(tied[0]),
            n => Some(tied[rng.below(n)]),
        }
    }

    /// Lesions `word`'s incoming and outgoing links (`D147` check 2), leaving
    /// shared concepts and every other word's weights untouched.
    pub fn zero_word(&mut self, word: Word) {
        let w = usize::from(word.0);
        self.w2c[w].fill(0.0);
        for row in &mut self.c2w {
            row[w] = 0.0;
        }
    }

    /// Zeroes every `Word <-> Concept` weight (`D147` check 4 leak control),
    /// keeping `heard_order` so forced-choice chance is well-defined.
    pub fn zero_all(&mut self) {
        for row in &mut self.w2c {
            row.fill(0.0);
        }
        for row in &mut self.c2w {
            row.fill(0.0);
        }
    }

    /// Full wipe to birth state (`D115` future `W` transfer arm).
    pub fn clear(&mut self) {
        self.concepts = 0;
        self.heard = [false; WORDS];
        self.heard_order.clear();
        for row in &mut self.w2c {
            row.clear();
        }
        self.c2w.clear();
        self.trace.clear();
    }
}

/// Offline view-truth category (`0 = Food`, `1 = Wall`, `2 = Hazard`, `3 = Empty`).
/// Never passed into [`Concepts`] or [`Words`] (`D16`).
fn view_category(view: &[Cell]) -> usize {
    let mut t = [0u64; KINDS];
    view.iter()
        .filter(|&&c| c != Cell::Empty)
        .for_each(|&c| t[kind(c)] += 1);
    let dom = (0..KINDS).filter(|&k| t[k] > 0).max_by_key(|&k| t[k]);
    match dom {
        Some(k) if k == kind(Cell::Food) => CAT_FOOD,
        Some(k) if k == kind(Cell::Wall) => CAT_WALL,
        Some(k) if k == kind(Cell::Hazard) => CAT_HAZARD,
        _ => CAT_EMPTY,
    }
}

/// Draws 4 distinct speaker words plus 1 guaranteed-unspoken word for `seed`.
fn draw_vocabulary(seed: u64) -> ([Word; CATEGORIES], Word) {
    let mut rng = Rng::new(seed ^ VOCAB_SALT);
    let mut pool: Vec<u8> = (0..=255).collect();
    for i in 0..5 {
        let j = i + rng.below(pool.len() - i);
        pool.swap(i, j);
    }
    (
        [Word(pool[0]), Word(pool[1]), Word(pool[2]), Word(pool[3])],
        Word(pool[4]),
    )
}

fn shuffle_words(xs: &mut [Word], rng: &mut Rng) {
    for i in (1..xs.len()).rev() {
        let j = rng.below(i + 1);
        xs.swap(i, j);
    }
}

#[derive(Clone)]
struct Probes {
    /// Per category `k`, `(target_w2_idx, distractor_w2_idx)` pairs in World 2.
    pairs: [Vec<(usize, usize)>; CATEGORIES],
    /// Per category `k`, indices in World 2 where `cat == k`.
    steps: [Vec<usize>; CATEGORIES],
}

impl Probes {
    fn build(seed: u64, w2_cats: &[usize]) -> Self {
        let mut rng = Rng::new(seed ^ PROBE_SALT);
        let steps: [Vec<usize>; CATEGORIES] = std::array::from_fn(|k| {
            w2_cats
                .iter()
                .enumerate()
                .filter_map(|(i, &c)| (c == k).then_some(i))
                .collect()
        });
        let pairs: [Vec<(usize, usize)>; CATEGORIES] = std::array::from_fn(|k| {
            let distractors: Vec<usize> = w2_cats
                .iter()
                .enumerate()
                .filter_map(|(i, &c)| (c != k).then_some(i))
                .collect();
            if steps[k].is_empty() || distractors.is_empty() {
                return Vec::new();
            }
            steps[k]
                .iter()
                .map(|&tgt| (tgt, distractors[rng.below(distractors.len())]))
                .collect()
        });
        Self { pairs, steps }
    }
}

#[derive(Clone, Copy)]
struct Scores {
    comp_macro: f64,
    prod_macro: f64,
    comp_cat: [Option<f64>; CATEGORIES],
    prod_cat: [Option<f64>; CATEGORIES],
}

fn macro_mean(xs: &[Option<f64>; CATEGORIES]) -> f64 {
    let (sum, n) = xs
        .iter()
        .flatten()
        .fold((0.0, 0usize), |(s, n), &v| (s + v, n + 1));
    if n > 0 { sum / n as f64 } else { 0.0 }
}

fn score_words(
    words: &Words,
    vocab: &[Word; CATEGORIES],
    w2_concepts: &[usize],
    probes: &Probes,
) -> Scores {
    let comp_cat: [Option<f64>; CATEGORIES] = std::array::from_fn(|k| {
        let pairs = &probes.pairs[k];
        if pairs.is_empty() {
            return None;
        }
        let sum: f64 = pairs
            .iter()
            .map(|&(t, d)| {
                let a = words.match_concept(vocab[k], w2_concepts[t]);
                let b = words.match_concept(vocab[k], w2_concepts[d]);
                if (a - b).abs() <= 1e-12 {
                    0.5
                } else if a > b {
                    1.0
                } else {
                    0.0
                }
            })
            .sum();
        Some(sum / pairs.len() as f64)
    });
    let prod_cat: [Option<f64>; CATEGORIES] = std::array::from_fn(|k| {
        let steps = &probes.steps[k];
        if steps.is_empty() {
            return None;
        }
        let hits = steps
            .iter()
            .filter(|&&i| words.produce_concept(w2_concepts[i]) == Some(vocab[k]))
            .count();
        Some(hits as f64 / steps.len() as f64)
    });
    Scores {
        comp_macro: macro_mean(&comp_cat),
        prod_macro: macro_mean(&prod_cat),
        comp_cat,
        prod_cat,
    }
}

fn same_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

fn same_concepts_bits(a: &[Concept], b: &[Concept]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.wins == y.wins
                && x.born == y.born
                && x.last == y.last
                && same_bits(&x.centroid, &y.centroid)
        })
}

fn same_opt_bits(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x.to_bits() == y.to_bits(),
        (None, None) => true,
        _ => false,
    }
}

/// Per-word offline summary for single-seed JSON inspection (`bin words --seed N`).
#[derive(Debug, Clone, Serialize)]
pub struct WordCard {
    pub word: u8,
    pub category: String,
    pub utterances: usize,
    pub top_concepts: Vec<(usize, f64)>,
    pub comp_w2: Option<f64>,
    pub prod_w2: Option<f64>,
}

/// Single-seed JSON report written to `DIR/words.json`.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub seed: u64,
    pub settings: Settings,
    pub concepts: usize,
    pub comp_honest: f64,
    pub comp_random: f64,
    pub prod_honest: f64,
    pub prod_random: f64,
    pub frozen_honest: f64,
    pub frozen_random: f64,
    pub grounded: bool,
    pub bit_identical: bool,
    pub cards: Vec<WordCard>,
}

/// One seed's offline summary across M1-M5 (`D252`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeedRow {
    pub seed: u64,
    pub concepts: usize,
    pub heard_words: usize,
    pub comp_honest: f64,
    pub comp_random: f64,
    pub prod_honest: f64,
    pub prod_random: f64,
    pub frozen_honest: f64,
    pub frozen_random: f64,
    pub comp_preq: f64,
    pub prod_preq: f64,
    pub comp_food: Option<f64>,
    pub comp_wall: Option<f64>,
    pub prod_food: Option<f64>,
    pub prod_wall: Option<f64>,
    pub grounded: bool,
    pub bit_identical: bool,
}

impl SeedRow {
    /// M1b per-seed paired comprehension lift over random-speaker control.
    pub fn comp_lift(&self) -> f64 {
        self.comp_honest - self.comp_random
    }

    /// M2b per-seed paired production lift over random-speaker control.
    pub fn prod_lift(&self) -> f64 {
        self.prod_honest - self.prod_random
    }

    /// M3 per-seed World 1 -> World 2 frozen-link comprehension lift.
    pub fn frozen_lift(&self) -> f64 {
        self.frozen_honest - self.frozen_random
    }
}

struct FullEval {
    row: SeedRow,
    cards: Vec<WordCard>,
}

fn run_seed(run: &Life, seed: u64, build_cards: bool) -> Result<FullEval, Error> {
    let mut net = concepts::net(seed)?;
    let mut body = RandomAgent::new(seed);
    let mut concepts = Concepts::new(run.concepts);

    let (vocab, unheard) = draw_vocabulary(seed);
    let total_steps = run.first + run.new;
    let mut step_trace: Vec<(usize, usize, usize)> = Vec::with_capacity(total_steps);
    let mut w2_hiddens: Vec<Vec<f64>> = Vec::with_capacity(run.new);
    let mut w2_cats: Vec<usize> = Vec::with_capacity(run.new);
    let mut w2_preq_c: Vec<Option<usize>> = Vec::with_capacity(run.new);
    let mut concepts_w1: Option<Concepts> = None;

    let mut t = 0u64;
    for (world, steps) in [(seed, run.first), (seed + 10_000, run.new)] {
        if world != seed && concepts_w1.is_none() {
            concepts_w1 = Some(concepts.clone());
        }
        let mut sim = Sim::new(Config::default(), world).map_err(Error::Sim)?;
        for _ in 0..steps {
            let obs = sim.observe();
            let action: Action = body.act(&obs);
            let x = input(&obs, action);
            let hidden = net.hidden(&x);
            let cat = view_category(&obs.view);
            if t >= run.first as u64 {
                w2_preq_c.push(concepts.nearest(&hidden));
                w2_hiddens.push(hidden.clone());
                w2_cats.push(cat);
            }
            let id = concepts.win(&hidden, t);
            let n_c = concepts.list().len();
            step_trace.push((id, n_c, cat));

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
    let concepts_w1 = concepts_w1.unwrap_or_else(|| concepts.clone());
    let watched_params = net.params();

    // M5 watched/off bit-identity against both unwatched `concepts::life` and `Concepts`-only watcher.
    let plain_params = concepts_life(seed, run.first, run.new, None)?;
    let mut concept_watcher = Watcher::new(run.concepts, 0).with_split(run.first as u64);
    let concept_watched_params =
        concepts_life(seed, run.first, run.new, Some(&mut concept_watcher))?;
    let bit_identical = same_bits(&watched_params, &plain_params)
        && same_bits(&watched_params, &concept_watched_params)
        && same_concepts_bits(concepts.list(), concept_watcher.concepts().list());

    // Build honest utterance vector and paired Fisher-Yates shuffled random-speaker vector.
    let honest_utts: Vec<Word> = step_trace.iter().map(|&(_, _, cat)| vocab[cat]).collect();
    let mut random_utts = honest_utts.clone();
    let mut rnd_speaker = Rng::new(seed ^ RANDOM_SPEAKER_SALT);
    let split = run.first.min(random_utts.len());
    shuffle_words(&mut random_utts[..split], &mut rnd_speaker);
    shuffle_words(&mut random_utts[split..], &mut rnd_speaker);

    // Train honest Words (capturing prequential World 2 predictions and frozen World 1 snapshot).
    let mut honest = Words::new(run.words);
    let mut honest_frozen_w1: Option<Words> = None;
    let mut preq_words_snapshots: Vec<Words> = Vec::with_capacity(run.new);
    for (idx, &(winner, n_c, _)) in step_trace.iter().enumerate() {
        if idx == run.first {
            honest_frozen_w1 = Some(honest.clone());
        }
        if idx >= run.first {
            preq_words_snapshots.push(honest.clone());
        }
        honest.step(winner, n_c, Some(honest_utts[idx]));
    }
    let honest_frozen_w1 = honest_frozen_w1.unwrap_or_else(|| honest.clone());

    // Train paired random-speaker control Words.
    let mut random = Words::new(run.words);
    let mut random_frozen_w1: Option<Words> = None;
    for (idx, &(winner, n_c, _)) in step_trace.iter().enumerate() {
        if idx == run.first {
            random_frozen_w1 = Some(random.clone());
        }
        random.step(winner, n_c, Some(random_utts[idx]));
    }
    let random_frozen_w1 = random_frozen_w1.unwrap_or_else(|| random.clone());

    // Map World 2 hidden states onto settled end-of-life concepts and frozen end-of-W1 concepts.
    let w2_settled_c: Vec<usize> = w2_hiddens
        .iter()
        .map(|h| concepts.nearest(h).unwrap_or(0))
        .collect();
    let w2_frozen_c: Vec<usize> = w2_hiddens
        .iter()
        .map(|h| concepts_w1.nearest(h).unwrap_or(0))
        .collect();
    let probes = Probes::build(seed, &w2_cats);

    let honest_scores = score_words(&honest, &vocab, &w2_settled_c, &probes);
    let random_scores = score_words(&random, &vocab, &w2_settled_c, &probes);
    let frozen_h_scores = score_words(&honest_frozen_w1, &vocab, &w2_frozen_c, &probes);
    let frozen_r_scores = score_words(&random_frozen_w1, &vocab, &w2_frozen_c, &probes);

    // Prequential World 2 comprehension & production (before each World 2 step updates Concepts/Words).
    let preq_comp_cat: [Option<f64>; CATEGORIES] = std::array::from_fn(|k| {
        let pairs = &probes.pairs[k];
        if pairs.is_empty() {
            return None;
        }
        let sum: f64 = pairs
            .iter()
            .map(|&(t_idx, d_idx)| {
                let w_snap = &preq_words_snapshots[t_idx];
                let a = w2_preq_c[t_idx].map_or(0.0, |c| w_snap.match_concept(vocab[k], c));
                let b = w2_preq_c[d_idx].map_or(0.0, |c| w_snap.match_concept(vocab[k], c));
                if (a - b).abs() <= 1e-12 {
                    0.5
                } else if a > b {
                    1.0
                } else {
                    0.0
                }
            })
            .sum();
        Some(sum / pairs.len() as f64)
    });
    let preq_prod_cat: [Option<f64>; CATEGORIES] = std::array::from_fn(|k| {
        let steps = &probes.steps[k];
        if steps.is_empty() {
            return None;
        }
        let hits = steps
            .iter()
            .filter(|&&i| {
                w2_preq_c[i].and_then(|c| preq_words_snapshots[i].produce_concept(c))
                    == Some(vocab[k])
            })
            .count();
        Some(hits as f64 / steps.len() as f64)
    });

    // M4.1: Birth Word(u8) relabel bit-identity.
    let vocab_rel = vocab.map(|w| Word(w.0.wrapping_add(RELABEL_OFFSET)));
    let mut relabelled = Words::new(run.words);
    for &(winner, n_c, cat) in &step_trace {
        relabelled.step(winner, n_c, Some(vocab_rel[cat]));
    }
    let rel_scores = score_words(&relabelled, &vocab_rel, &w2_settled_c, &probes);
    let relabel_ok = rel_scores.comp_macro.to_bits() == honest_scores.comp_macro.to_bits()
        && rel_scores.prod_macro.to_bits() == honest_scores.prod_macro.to_bits()
        && (0..CATEGORIES).all(|k| {
            same_opt_bits(rel_scores.comp_cat[k], honest_scores.comp_cat[k])
                && same_opt_bits(rel_scores.prod_cat[k], honest_scores.prod_cat[k])
        });

    // M4.2: Single-word lesion `zero_word(vocab[CAT_FOOD])`.
    let mut lesioned = honest.clone();
    let food_w = vocab[CAT_FOOD];
    let food_idx = usize::from(food_w.0);
    lesioned.zero_word(food_w);
    let n_concepts = honest.concepts_len();
    let lesion_scores = score_words(&lesioned, &vocab, &w2_settled_c, &probes);
    let food_zeroed_ok = (0..n_concepts).all(|c| {
        lesioned.match_concept(food_w, c) == 0.0 && lesioned.produce_concept(c) != Some(food_w)
    }) && lesion_scores.comp_cat[CAT_FOOD]
        .is_none_or(|v| (v - 0.5).abs() <= 1e-12)
        && lesion_scores.prod_cat[CAT_FOOD].is_none_or(|v| v == 0.0);
    let others_spared_ok = (0..WORDS).filter(|&wi| wi != food_idx).all(|wi| {
        same_bits(&lesioned.w2c[wi], &honest.w2c[wi])
            && (0..n_concepts).all(|c| lesioned.c2w[c][wi].to_bits() == honest.c2w[c][wi].to_bits())
    }) && [CAT_WALL, CAT_HAZARD, CAT_EMPTY].into_iter().all(|k| {
        same_opt_bits(lesion_scores.comp_cat[k], honest_scores.comp_cat[k])
            && match (lesion_scores.prod_cat[k], honest_scores.prod_cat[k]) {
                (Some(after), Some(before)) => after + 1e-12 >= before,
                (None, None) => true,
                _ => false,
            }
    });
    let lesion_ok = food_zeroed_ok && others_spared_ok;

    // M4.3: Unheard word returns None and 0 emissions.
    let unheard_ok = !honest.heard(unheard)
        && honest.comprehend(unheard).is_none()
        && (0..n_concepts).all(|c| {
            honest.match_concept(unheard, c) == 0.0 && honest.produce_concept(c) != Some(unheard)
        });

    // M4.4: Leak control `zero_all()`.
    let mut leaked = honest.clone();
    leaked.zero_all();
    let leak_scores = score_words(&leaked, &vocab, &w2_settled_c, &probes);
    let any_comp_probes = probes.pairs.iter().any(|p| !p.is_empty());
    let leak_comp_ok = !any_comp_probes || (leak_scores.comp_macro - 0.5).abs() <= 1e-12;
    let leak_prod_none_ok = (0..n_concepts).all(|c| leaked.produce_concept(c).is_none());
    let heard_list = leaked.heard_order().to_vec();
    let leak_forced_ok = if heard_list.is_empty() || n_concepts == 0 {
        true
    } else {
        let mut leak_rng = Rng::new(seed ^ LEAK_SALT);
        let mut hits = 0usize;
        let mut act = vec![0.0; n_concepts];
        for i in 0..400 {
            let c = i % n_concepts;
            act[c] = 1.0;
            let expected = heard_list[i % heard_list.len()];
            if leaked.produce_forced(&act, &mut leak_rng) == Some(expected) {
                hits += 1;
            }
            act[c] = 0.0;
        }
        let acc = hits as f64 / 400.0;
        let chance = 1.0 / (heard_list.len() as f64);
        (acc - chance).abs() <= 0.10
    };
    let leak_ok = leak_comp_ok && leak_prod_none_ok && leak_forced_ok;

    let grounded = relabel_ok && lesion_ok && unheard_ok && leak_ok;

    let cards = if build_cards {
        (0..CATEGORIES)
            .map(|k| {
                let word = vocab[k];
                let utterances = step_trace.iter().filter(|&&(_, _, c)| c == k).count();
                let mut top_concepts: Vec<(usize, f64)> = honest
                    .comprehend(word)
                    .map(|row| {
                        row.iter()
                            .copied()
                            .enumerate()
                            .filter(|&(_, w)| w > 0.0)
                            .collect()
                    })
                    .unwrap_or_default();
                top_concepts.sort_by(|a, b| b.1.total_cmp(&a.1));
                top_concepts.truncate(5);
                WordCard {
                    word: word.0,
                    category: CATEGORY_NAMES[k].to_string(),
                    utterances,
                    top_concepts,
                    comp_w2: honest_scores.comp_cat[k],
                    prod_w2: honest_scores.prod_cat[k],
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    Ok(FullEval {
        row: SeedRow {
            seed,
            concepts: n_concepts,
            heard_words: honest.heard_order().len(),
            comp_honest: honest_scores.comp_macro,
            comp_random: random_scores.comp_macro,
            prod_honest: honest_scores.prod_macro,
            prod_random: random_scores.prod_macro,
            frozen_honest: frozen_h_scores.comp_macro,
            frozen_random: frozen_r_scores.comp_macro,
            comp_preq: macro_mean(&preq_comp_cat),
            prod_preq: macro_mean(&preq_prod_cat),
            comp_food: honest_scores.comp_cat[CAT_FOOD],
            comp_wall: honest_scores.comp_cat[CAT_WALL],
            prod_food: honest_scores.prod_cat[CAT_FOOD],
            prod_wall: honest_scores.prod_cat[CAT_WALL],
            grounded,
            bit_identical,
        },
        cards,
    })
}

/// Evaluates `seed` under `run` and returns its [`SeedRow`] (`D252`).
pub fn evaluate(run: &Life, seed: u64) -> Result<SeedRow, Error> {
    Ok(run_seed(run, seed, false)?.row)
}

/// Single-seed JSON inspection report (`bin words --seed N`).
pub fn inspect(run: &Life, seed: u64) -> Result<Report, Error> {
    let full = run_seed(run, seed, true)?;
    let r = full.row;
    Ok(Report {
        seed,
        settings: run.words,
        concepts: r.concepts,
        comp_honest: r.comp_honest,
        comp_random: r.comp_random,
        prod_honest: r.prod_honest,
        prod_random: r.prod_random,
        frozen_honest: r.frozen_honest,
        frozen_random: r.frozen_random,
        grounded: r.grounded,
        bit_identical: r.bit_identical,
        cards: full.cards,
    })
}

/// [`evaluate`] across `seeds` in parallel, sorted ascending by `seed`.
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

    #[test]
    fn silent_steps_move_no_weights_and_pre_gated_c2w_spares_inactive_concepts() {
        let mut w = Words::new(Settings {
            rate: 0.25,
            decay: 0.0,
            contrast: 0.0,
        });
        let food = Word(10);
        let wall = Word(20);
        let unheard = Word(99);

        // Silent step grows concepts without hearing or moving weights.
        w.step(0, 3, None);
        assert_eq!(w.concepts_len(), 3);
        assert!(w.heard_order().is_empty());
        assert_eq!(w.comprehend(food), None);

        // Teach concept 0 <-> food.
        for _ in 0..8 {
            w.step(0, 3, Some(food));
        }
        let c0_food_before = w.c2w[0][usize::from(food.0)];
        assert!(c0_food_before > 0.85);

        // 200 silent steps and 200 wall steps on concept 1 must NOT change concept 0's c2w row!
        for _ in 0..200 {
            w.step(1, 3, None);
            w.step(1, 3, Some(wall));
        }
        assert_eq!(
            w.c2w[0][usize::from(food.0)].to_bits(),
            c0_food_before.to_bits(),
            "inactive concept 0 c2w row must stay bit-identical during concept 1 wall steps"
        );
        assert_eq!(w.produce_concept(0), Some(food));
        assert_eq!(w.produce_concept(1), Some(wall));
        assert_eq!(w.produce(&[1.0, 0.0, 0.0]), Some(food));
        assert_eq!(w.produce(&[0.0, 1.0, 0.0]), Some(wall));
        assert_eq!(w.produce(&[0.0, 0.0, 1.0]), None);
        assert_eq!(w.comprehend(unheard), None);
        assert_eq!(w.match_concept(unheard, 0), 0.0);
    }

    #[test]
    fn relabel_invariance_lesion_leak_and_clear_hold_on_unit_fixture() {
        let s = Settings {
            rate: 0.2,
            decay: 0.5,
            contrast: 1.0,
        };
        let mut a = Words::new(s);
        let mut b = Words::new(s);
        let perm = |x: u8| Word(x.wrapping_add(137));

        let script = [
            (0usize, Some(3u8)),
            (0, None),
            (1, Some(9)),
            (2, Some(250)),
            (0, Some(3)),
            (1, Some(9)),
        ];
        for (c, spoken) in script {
            a.step(c, 3, spoken.map(Word));
            b.step(c, 3, spoken.map(perm));
        }
        assert_eq!(a.heard_order().len(), 3);
        for (wa, wb) in a.heard_order().iter().zip(b.heard_order()) {
            assert_eq!(perm(wa.0), *wb);
            assert!(same_bits(
                a.comprehend(*wa).unwrap(),
                b.comprehend(*wb).unwrap()
            ));
        }
        let mut rng_a = Rng::new(42);
        let mut rng_b = Rng::new(42);
        a.zero_all();
        b.zero_all();
        for _ in 0..30 {
            let pa = a.produce_forced(&[1.0, 0.0, 0.0], &mut rng_a).unwrap();
            let pb = b.produce_forced(&[1.0, 0.0, 0.0], &mut rng_b).unwrap();
            assert_eq!(
                perm(pa.0),
                pb,
                "heard_order tie-break must be relabel-invariant"
            );
        }

        a.clear();
        assert_eq!(a.concepts_len(), 0);
        assert!(a.heard_order().is_empty());
    }

    #[test]
    fn column_sum_contrast_rescues_rare_word_against_frequent_word_and_keeps_zero_raw() {
        let food = Word(7);
        let wall = Word(42);

        let train = |contrast: f64| {
            let mut w = Words::new(Settings {
                rate: 0.05,
                decay: 0.0,
                contrast,
            });
            // Concept 0 is a slightly mixed Food concept (2 Food, 3 Wall), while
            // concepts 1..10 are pure Wall concepts (180 Wall utterances: >30x base rate).
            for _ in 0..2 {
                w.step(0, 10, Some(food));
            }
            for _ in 0..3 {
                w.step(0, 10, Some(wall));
            }
            for c in 1..10 {
                for _ in 0..20 {
                    w.step(c, 10, Some(wall));
                }
            }
            w
        };

        let plain = train(0.0);
        let mut act0 = [0.0; 10];
        act0[0] = 1.0;
        let plain_scores = plain.word_scores(&act0);
        assert_eq!(
            plain_scores[0].1.to_bits(),
            plain.c2w[0][usize::from(food.0)].to_bits()
        );
        assert_eq!(
            plain_scores[1].1.to_bits(),
            plain.c2w[0][usize::from(wall.0)].to_bits()
        );
        assert_eq!(
            plain.produce_concept(0),
            Some(wall),
            "unnormalized c2w drowns rare food word under 30x wall base rate"
        );

        for contrast in [1.0, 0.85] {
            let normed = train(contrast);
            assert_eq!(normed.produce_concept(0), Some(food));
            assert_eq!(normed.produce(&act0), Some(food));
            for c in 1..10 {
                assert_eq!(normed.produce_concept(c), Some(wall));
            }
        }
    }

    #[test]
    fn short_watched_life_passes_grounding_and_bit_identity() {
        let run = Life {
            concepts: concepts::Settings::PINNED,
            words: Settings::PINNED,
            first: 180,
            new: 80,
        };
        let row = evaluate(&run, 101).expect("evaluate");
        assert!(row.grounded, "all 4 D147 grounding invariants must hold");
        assert!(row.bit_identical, "D30 watched/off bit-identity must hold");
    }

    #[test]
    fn produce_concept_turn_returns_none_when_empty_spares_rng_on_winner_and_ties_uniformly() {
        let mut w = Words::new(Settings::PINNED);
        let mut rng = Rng::new(42);
        let rng_before = rng.clone();
        assert_eq!(w.produce_concept_turn(Some(0), &mut rng), None);
        assert_eq!(rng, rng_before, "empty heard_order must draw 0 RNG values");

        w.step(0, 2, Some(Word(10)));
        w.step(1, 2, Some(Word(20)));
        let rng_before = rng.clone();
        assert_eq!(w.produce_concept_turn(Some(0), &mut rng), Some(Word(10)));
        assert_eq!(rng, rng_before, "unique winner must draw 0 RNG values");

        w.zero_all();
        let mut saw_10 = false;
        let mut saw_20 = false;
        for _ in 0..32 {
            match w.produce_concept_turn(Some(0), &mut rng) {
                Some(Word(10)) => saw_10 = true,
                Some(Word(20)) => saw_20 = true,
                other => panic!("unexpected emission: {other:?}"),
            }
        }
        assert!(saw_10 && saw_20);
    }
}
