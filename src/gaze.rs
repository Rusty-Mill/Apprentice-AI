//! Gaze: shared-attention bottom-up gaze selection, cortical-magnification
//! foveated 3x3 percept projection, and caregiver-voice (`Voice(0)`) naming on
//! top of [`Concepts`] and [`Words`] (card #1193, docs/gaze, D240, D254, D256).
//!
//! Read-only and off by default (`D1`, `D30`): `Apprentice`, `caregiver.rs`
//! (`D44`), `mentor.rs`, `Table::today()`, and every golden hash stay untouched
//! and byte-identical. Gaze pop-out and foveation are 100% invariant under all
//! `4! = 24` permutations of the 4 cell kinds (`D7`, `D8`, `D18`), and no
//! `Cell` label, world position, or world id ever enters [`Concepts`] or
//! [`Words`] (`D16`, `D147`).

use std::collections::HashSet;
use std::thread;

use serde::Serialize;

use crate::agent::{Agent, RandomAgent};
use crate::body::{Action, Observation, Said, Voice, Word};
use crate::concepts::{
    self, Concept, Concepts, Error, FIRST_STEPS, NEW_STEPS, life as concepts_life,
};
use crate::model::{KINDS, kind, one_hot};
use crate::physics::{INPUTS, SQUARES, input, target};
use crate::rng::Rng;
use crate::sim::{Config, Sim};
use crate::words::{
    self, CAT_EMPTY, CAT_FOOD, CAT_HAZARD, CAT_WALL, CATEGORIES, CATEGORY_NAMES, Words,
};
use crate::world::{Cell, Dir};

/// Body-centric tie-break order for gaze pop-out: `Observation::CENTER = 4`
/// first, then cardinals `[1, 3, 5, 7]`, then corners `[0, 2, 6, 8]` (`D254`).
pub const GAZE_PRIORITY: [usize; SQUARES] = [4, 1, 3, 5, 7, 0, 2, 6, 8];

/// Caregiver growing into teacher speaks in `Voice(0)` (`D146`, `D254`).
pub const TEACHER_VOICE: Voice = Voice(0);

const GAZE_VOCAB_SALT: u64 = 0x6761_7a65_5f76_6f63;
const GAZE_SALT: u64 = 0x6761_7a65_5f73_706b;
const RANDOM_SPEAKER_SALT: u64 = 0x6761_7a65_5f72_6e64;
const MISALIGNED_GAZE_SALT: u64 = 0x6761_7a65_5f6d_6973;
const GAZE_PROBE_SALT: u64 = 0x6761_7a65_5f70_7262;
const LEAK_SALT: u64 = 0x6761_7a65_5f6c_6561;
const RELABEL_OFFSET: u8 = 73;

/// All `4! = 24` permutations of the 4 one-hot sensory channels (`M4.5`, `D256`).
pub const S4_PERMS: [[usize; KINDS]; 24] = [
    [0, 1, 2, 3],
    [0, 1, 3, 2],
    [0, 2, 1, 3],
    [0, 2, 3, 1],
    [0, 3, 1, 2],
    [0, 3, 2, 1],
    [1, 0, 2, 3],
    [1, 0, 3, 2],
    [1, 2, 0, 3],
    [1, 2, 3, 0],
    [1, 3, 0, 2],
    [1, 3, 2, 0],
    [2, 0, 1, 3],
    [2, 0, 3, 1],
    [2, 1, 0, 3],
    [2, 1, 3, 0],
    [2, 3, 0, 1],
    [2, 3, 1, 0],
    [3, 0, 1, 2],
    [3, 0, 2, 1],
    [3, 1, 0, 2],
    [3, 1, 2, 0],
    [3, 2, 0, 1],
    [3, 2, 1, 0],
];

/// Shared-attention gaze and retinal-eccentricity settings (`D254`, `D256`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Settings {
    /// Speech probability on uniform 3x3 views (`max_rarity == 0`) in `[0.0, 1.0]`.
    pub uniform_rate: f64,
    /// Foveal centre (`Observation::CENTER = 4`) cortical magnification `> 0.0`.
    pub focus: f64,
    /// In-horizon peripheral (`j != 4`) retinal scale in `[0.0, 1.0]`.
    pub surround: f64,
}

impl Settings {
    /// Frozen candidate chosen on spent seeds 101-110 (`D256`).
    pub const PINNED: Self = Self {
        uniform_rate: 0.25,
        focus: 3.0,
        surround: 0.0,
    };
}

/// Shared two-world evaluation parameters for card #1193 (`D254`, `D256`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Life {
    pub concepts: concepts::Settings,
    pub words: words::Settings,
    pub gaze: Settings,
    pub first: usize,
    pub new: usize,
}

impl Life {
    /// Frozen candidate for card #1193 (`D248`, `D253`, `D254`, `D256`).
    pub const PINNED: Self = Self {
        concepts: concepts::Settings::PINNED,
        words: words::Settings::PINNED,
        gaze: Settings::PINNED,
        first: FIRST_STEPS,
        new: NEW_STEPS,
    };
}

/// Per-slot 4-channel one-hot feature slices of a 3x3 egocentric view.
pub fn view_features(view: &[Cell; SQUARES]) -> [[f64; KINDS]; SQUARES] {
    std::array::from_fn(|i| one_hot(view[i]))
}

/// Local centre-surround feature pop-out rarity `9 - count(f_j == f_slot)` in `0..=8`.
/// Depends solely on feature-slice equality (`100%` `S_4`-channel-invariant, `D7`, `D18`).
pub fn slot_rarity(features: &[[f64; KINDS]; SQUARES], slot: usize) -> usize {
    let same = features.iter().filter(|&&f| f == features[slot]).count();
    SQUARES - same
}

/// Selects `(attended_slot, max_rarity)` from raw 4-channel feature slices (`D254`).
pub fn gaze_from_features(features: &[[f64; KINDS]; SQUARES]) -> (usize, usize) {
    let mut best = (Observation::CENTER, 0usize);
    let mut first = true;
    for &idx in &GAZE_PRIORITY {
        let r = slot_rarity(features, idx);
        if first || r > best.1 {
            best = (idx, r);
            first = false;
        }
    }
    best
}

/// Selects `(attended_slot, max_rarity)` on a 3x3 view (`D254`).
pub fn gaze_index(view: &[Cell; SQUARES]) -> (usize, usize) {
    gaze_from_features(&view_features(view))
}

/// Shifts `view` so `delta = (dx, dy)` lands at foveal `Observation::CENTER = 4`,
/// scaling all 4 channels at `CENTER` by `focus`, in-horizon peripheral slots
/// (`|dx + ox| <= 1 && |dy + oy| <= 1`) by `surround`, masking outside-horizon
/// slots to `[0.0; 4]` (never reading `Sim::grid()`, `D16`), and appending neutral
/// `Action::Rest` (`[0, 0, 0, 0, 0, 1]`, `physics::INPUTS = 42`, `D254`, `D256`).
pub fn foveated_input(
    view: &[Cell; SQUARES],
    delta: (i32, i32),
    focus: f64,
    surround: f64,
) -> Vec<f64> {
    let (dx, dy) = delta;
    let mut x = Vec::with_capacity(INPUTS);
    for j in 0..SQUARES {
        let (ox, oy) = Observation::view_delta(j);
        let (sx, sy) = (dx + ox, dy + oy);
        if sx.abs() <= 1 && sy.abs() <= 1 {
            let src = ((sy + 1) * 3 + (sx + 1)) as usize;
            let scale = if j == Observation::CENTER {
                focus
            } else {
                surround
            };
            x.extend(one_hot(view[src]).map(|u| u * scale));
        } else {
            x.extend([0.0; KINDS]);
        }
    }
    x.extend([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    x
}

/// Offline single-cell truth category (`0 = Food`, `1 = Wall`, `2 = Hazard`, `3 = Empty`).
/// Never passed into [`Concepts`] or [`Words`] (`D16`).
fn cell_category(cell: Cell) -> usize {
    match cell {
        Cell::Food => CAT_FOOD,
        Cell::Wall => CAT_WALL,
        Cell::Hazard => CAT_HAZARD,
        Cell::Empty => CAT_EMPTY,
    }
}

fn draw_vocabulary(seed: u64) -> ([Word; CATEGORIES], Word) {
    let mut rng = Rng::new(seed ^ GAZE_VOCAB_SALT);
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

fn shuffle_spoken_slice(utts: &mut [Option<Word>], rng: &mut Rng) {
    let mut spoken: Vec<Word> = utts.iter().filter_map(|&u| u).collect();
    shuffle_words(&mut spoken, rng);
    let mut it = spoken.into_iter();
    for slot in utts.iter_mut() {
        if slot.is_some() {
            *slot = it.next();
        }
    }
}

fn view_passes_s4_symmetry(view: &[Cell; SQUARES]) -> bool {
    let base_feats = view_features(view);
    let base_gaze = gaze_from_features(&base_feats);
    for perm in S4_PERMS {
        let perm_feats: [[f64; KINDS]; SQUARES] =
            base_feats.map(|f| [f[perm[0]], f[perm[1]], f[perm[2]], f[perm[3]]]);
        if gaze_from_features(&perm_feats) != base_gaze {
            return false;
        }
    }
    true
}

#[derive(Clone)]
struct Probes {
    /// Per category `k`, `(w2_step_idx, target_dir_idx, distract_dir_idx)` in World 2.
    spatial_pairs: [Vec<(usize, usize, usize)>; CATEGORIES],
    /// Per category `k`, World 2 step indices where the attended square has category `k`.
    att_steps: [Vec<usize>; CATEGORIES],
}

impl Probes {
    fn build(seed: u64, w2_card_cats: &[[usize; 4]], w2_att_cats: &[usize]) -> Self {
        let mut rng = Rng::new(seed ^ GAZE_PROBE_SALT);
        let spatial_pairs: [Vec<(usize, usize, usize)>; CATEGORIES] = std::array::from_fn(|k| {
            let mut pairs = Vec::new();
            for (step_i, cats) in w2_card_cats.iter().enumerate() {
                let targets: Vec<usize> = (0..4).filter(|&d| cats[d] == k).collect();
                let distracts: Vec<usize> = (0..4).filter(|&d| cats[d] != k).collect();
                if !targets.is_empty() && !distracts.is_empty() {
                    let dt = targets[rng.below(targets.len())];
                    let dd = distracts[rng.below(distracts.len())];
                    pairs.push((step_i, dt, dd));
                }
            }
            pairs
        });
        let att_steps: [Vec<usize>; CATEGORIES] = std::array::from_fn(|k| {
            w2_att_cats
                .iter()
                .enumerate()
                .filter_map(|(i, &c)| (c == k).then_some(i))
                .collect()
        });
        Self {
            spatial_pairs,
            att_steps,
        }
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

fn score_gaze(
    words: &Words,
    vocab: &[Word; CATEGORIES],
    w2_card_concepts: &[[usize; 4]],
    w2_fov_concepts: &[usize],
    probes: &Probes,
) -> Scores {
    let comp_cat: [Option<f64>; CATEGORIES] = std::array::from_fn(|k| {
        let pairs = &probes.spatial_pairs[k];
        if pairs.is_empty() {
            return None;
        }
        let sum: f64 = pairs
            .iter()
            .map(|&(step_i, dt, dd)| {
                let a = words.match_concept(vocab[k], w2_card_concepts[step_i][dt]);
                let b = words.match_concept(vocab[k], w2_card_concepts[step_i][dd]);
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
        let steps = &probes.att_steps[k];
        if steps.is_empty() {
            return None;
        }
        let hits = steps
            .iter()
            .filter(|&&i| words.produce_concept(w2_fov_concepts[i]) == Some(vocab[k]))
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

fn same_opt_bits(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x.to_bits() == y.to_bits(),
        (None, None) => true,
        _ => false,
    }
}

/// Per-word offline summary for single-seed JSON inspection (`bin gaze --seed N`).
#[derive(Debug, Clone, Serialize)]
pub struct GazeWordCard {
    pub word: u8,
    pub voice: u8,
    pub category: String,
    pub utterances: usize,
    pub top_concepts: Vec<(usize, f64)>,
    pub comp_w2: Option<f64>,
    pub prod_w2: Option<f64>,
}

/// Single-seed JSON report written to `DIR/gaze.json`.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub seed: u64,
    pub gaze: Settings,
    pub words: words::Settings,
    pub voice: u8,
    pub concepts: usize,
    pub spoken_steps: usize,
    pub total_steps: usize,
    pub comp_honest: f64,
    pub comp_random: f64,
    pub comp_misaligned: f64,
    pub prod_honest: f64,
    pub prod_random: f64,
    pub prod_misaligned: f64,
    pub frozen_honest: f64,
    pub frozen_random: f64,
    pub grounded: bool,
    pub bit_identical: bool,
    pub cards: Vec<GazeWordCard>,
}

/// One seed's offline summary across M1-M5 (`D256`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeedRow {
    pub seed: u64,
    pub concepts: usize,
    pub heard_words: usize,
    pub spoken_share: f64,
    pub comp_honest: f64,
    pub comp_random: f64,
    pub comp_misaligned: f64,
    pub prod_honest: f64,
    pub prod_random: f64,
    pub prod_misaligned: f64,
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
    /// M1b paired spatial comprehension lift over random-word control.
    pub fn comp_lift_random(&self) -> f64 {
        self.comp_honest - self.comp_random
    }

    /// M1c paired spatial comprehension lift over misaligned-gaze control.
    pub fn comp_lift_misaligned(&self) -> f64 {
        self.comp_honest - self.comp_misaligned
    }

    /// M2b paired foveated production lift over random-word control.
    pub fn prod_lift_random(&self) -> f64 {
        self.prod_honest - self.prod_random
    }

    /// M2c paired foveated production lift over misaligned-gaze control.
    pub fn prod_lift_misaligned(&self) -> f64 {
        self.prod_honest - self.prod_misaligned
    }

    /// M3 World 1 -> World 2 frozen spatial comprehension lift over random-word control.
    pub fn frozen_lift(&self) -> f64 {
        self.frozen_honest - self.frozen_random
    }
}

struct StepTrace {
    winner: usize,
    n_concepts: usize,
    gaze_slot: usize,
    att_cat: usize,
    spoke: bool,
    view: [Cell; SQUARES],
}

struct FullEval {
    row: SeedRow,
    cards: Vec<GazeWordCard>,
}

fn run_seed(run: &Life, seed: u64, build_cards: bool) -> Result<FullEval, Error> {
    let mut net = concepts::net(seed)?;
    let mut body = RandomAgent::new(seed);
    let mut concepts = Concepts::new(run.concepts);

    let (vocab, unheard) = draw_vocabulary(seed);
    let mut teacher_rng = Rng::new(seed ^ GAZE_SALT);

    let total_steps = run.first + run.new;
    let mut trace: Vec<StepTrace> = Vec::with_capacity(total_steps);
    let mut distinct_views: HashSet<[Cell; SQUARES]> = HashSet::new();

    let mut w2_fov_h: Vec<Vec<f64>> = Vec::with_capacity(run.new);
    let mut w2_att_cats: Vec<usize> = Vec::with_capacity(run.new);
    let mut w2_card_h: Vec<[Vec<f64>; 4]> = Vec::with_capacity(run.new);
    let mut w2_card_cats: Vec<[usize; 4]> = Vec::with_capacity(run.new);
    let mut w2_preq_fov_c: Vec<Option<usize>> = Vec::with_capacity(run.new);
    let mut w2_preq_card_c: Vec<[Option<usize>; 4]> = Vec::with_capacity(run.new);
    let mut concepts_w1: Option<Concepts> = None;

    let mut t = 0u64;
    let mut spoken_events = 0usize;
    for (world, steps) in [(seed, run.first), (seed + 10_000, run.new)] {
        if world != seed && concepts_w1.is_none() {
            concepts_w1 = Some(concepts.clone());
        }
        let mut sim = Sim::new(Config::default(), world).map_err(Error::Sim)?;
        let mut wake_origin = sim.pos();
        for _ in 0..steps {
            let obs = sim.observe();
            let action: Action = body.act(&obs);
            let x = input(&obs, action);

            distinct_views.insert(obs.view);
            let (g_slot, max_rarity) = gaze_index(&obs.view);
            let g_delta = Observation::view_delta(g_slot);
            let x_fov = foveated_input(&obs.view, g_delta, run.gaze.focus, run.gaze.surround);
            let h_fov = net.hidden(&x_fov);
            let att_cat = cell_category(obs.view[g_slot]);

            let spoke = if max_rarity > 0 {
                true
            } else if run.gaze.uniform_rate <= 0.0 {
                false
            } else if run.gaze.uniform_rate >= 1.0 {
                true
            } else {
                teacher_rng.unit() < run.gaze.uniform_rate
            };

            if spoke {
                // Caregiver growing into teacher (`Voice(0)`, `Said`, wake-relative `Pos`, D146).
                let at = sim.pos().shift(g_delta.0, g_delta.1);
                let _said = (
                    at.shift(-wake_origin.x, -wake_origin.y),
                    Said {
                        voice: TEACHER_VOICE,
                        word: vocab[att_cat],
                    },
                );
                debug_assert_eq!(cell_category(sim.grid().get(at)), att_cat);
                spoken_events += 1;
            }

            if t >= run.first as u64 {
                let card_h: [Vec<f64>; 4] = Dir::ALL.map(|d| {
                    net.hidden(&foveated_input(
                        &obs.view,
                        d.delta(),
                        run.gaze.focus,
                        run.gaze.surround,
                    ))
                });
                let card_cats: [usize; 4] = Dir::ALL.map(|d| cell_category(obs.toward(d)));
                let preq_card: [Option<usize>; 4] =
                    std::array::from_fn(|di| concepts.nearest(&card_h[di]));
                w2_preq_fov_c.push(concepts.nearest(&h_fov));
                w2_preq_card_c.push(preq_card);
                w2_fov_h.push(h_fov.clone());
                w2_att_cats.push(att_cat);
                w2_card_h.push(card_h);
                w2_card_cats.push(card_cats);
            }

            let id = concepts.win(&h_fov, t);
            let n_c = concepts.list().len();
            trace.push(StepTrace {
                winner: id,
                n_concepts: n_c,
                gaze_slot: g_slot,
                att_cat,
                spoke,
                view: obs.view,
            });

            let outcome = sim.step(action);
            t += 1;
            if outcome.slept {
                wake_origin = sim.pos();
                continue;
            }
            let next = sim.observe();
            let change = f64::from(outcome.energy) - f64::from(obs.energy);
            net.learn(&x, &target(&next, change));
        }
    }
    let concepts_w1 = concepts_w1.unwrap_or_else(|| concepts.clone());
    let watched_params = net.params();

    // M5 watched/off bit-identity against unwatched `concepts::life` (D30).
    let plain_params = concepts_life(seed, run.first, run.new, None)?;
    let bit_identical = same_bits(&watched_params, &plain_params);

    // Build honest utterance stream, paired random-word stream (D147), and paired misaligned-gaze stream (D254).
    let honest_utts: Vec<Option<Word>> = trace
        .iter()
        .map(|st| st.spoke.then_some(vocab[st.att_cat]))
        .collect();

    let mut random_utts = honest_utts.clone();
    let mut rnd_speaker = Rng::new(seed ^ RANDOM_SPEAKER_SALT);
    let split = run.first.min(random_utts.len());
    shuffle_spoken_slice(&mut random_utts[..split], &mut rnd_speaker);
    shuffle_spoken_slice(&mut random_utts[split..], &mut rnd_speaker);

    let mut mis_rng = Rng::new(seed ^ MISALIGNED_GAZE_SALT);
    let misaligned_utts: Vec<Option<Word>> = trace
        .iter()
        .map(|st| {
            if !st.spoke {
                return None;
            }
            let mut others = [0usize; SQUARES - 1];
            let mut k = 0;
            for j in 0..SQUARES {
                if j != st.gaze_slot {
                    others[k] = j;
                    k += 1;
                }
            }
            let g_other = others[mis_rng.below(SQUARES - 1)];
            Some(vocab[cell_category(st.view[g_other])])
        })
        .collect();

    // Train honest Words (capturing prequential World 2 snapshots and frozen World 1 snapshot).
    let mut honest = Words::new(run.words);
    let mut honest_frozen_w1: Option<Words> = None;
    let mut preq_words_snapshots: Vec<Words> = Vec::with_capacity(run.new);
    for (idx, st) in trace.iter().enumerate() {
        if idx == run.first {
            honest_frozen_w1 = Some(honest.clone());
        }
        if idx >= run.first {
            preq_words_snapshots.push(honest.clone());
        }
        honest.step(st.winner, st.n_concepts, honest_utts[idx]);
    }
    let honest_frozen_w1 = honest_frozen_w1.unwrap_or_else(|| honest.clone());

    // Train paired random-word control Words.
    let mut random = Words::new(run.words);
    let mut random_frozen_w1: Option<Words> = None;
    for (idx, st) in trace.iter().enumerate() {
        if idx == run.first {
            random_frozen_w1 = Some(random.clone());
        }
        random.step(st.winner, st.n_concepts, random_utts[idx]);
    }
    let random_frozen_w1 = random_frozen_w1.unwrap_or_else(|| random.clone());

    // Train paired misaligned-gaze control Words.
    let mut misaligned = Words::new(run.words);
    for (idx, st) in trace.iter().enumerate() {
        misaligned.step(st.winner, st.n_concepts, misaligned_utts[idx]);
    }

    // Map World 2 foveated and cardinal hidden states onto settled and frozen end-of-W1 concepts.
    let w2_settled_fov_c: Vec<usize> = w2_fov_h
        .iter()
        .map(|h| concepts.nearest(h).unwrap_or(0))
        .collect();
    let w2_settled_card_c: Vec<[usize; 4]> = w2_card_h
        .iter()
        .map(|hs| std::array::from_fn(|di| concepts.nearest(&hs[di]).unwrap_or(0)))
        .collect();
    let w2_frozen_fov_c: Vec<usize> = w2_fov_h
        .iter()
        .map(|h| concepts_w1.nearest(h).unwrap_or(0))
        .collect();
    let w2_frozen_card_c: Vec<[usize; 4]> = w2_card_h
        .iter()
        .map(|hs| std::array::from_fn(|di| concepts_w1.nearest(&hs[di]).unwrap_or(0)))
        .collect();

    let probes = Probes::build(seed, &w2_card_cats, &w2_att_cats);

    let honest_scores = score_gaze(
        &honest,
        &vocab,
        &w2_settled_card_c,
        &w2_settled_fov_c,
        &probes,
    );
    let random_scores = score_gaze(
        &random,
        &vocab,
        &w2_settled_card_c,
        &w2_settled_fov_c,
        &probes,
    );
    let misaligned_scores = score_gaze(
        &misaligned,
        &vocab,
        &w2_settled_card_c,
        &w2_settled_fov_c,
        &probes,
    );
    let frozen_h_scores = score_gaze(
        &honest_frozen_w1,
        &vocab,
        &w2_frozen_card_c,
        &w2_frozen_fov_c,
        &probes,
    );
    let frozen_r_scores = score_gaze(
        &random_frozen_w1,
        &vocab,
        &w2_frozen_card_c,
        &w2_frozen_fov_c,
        &probes,
    );

    // Prequential World 2 spatial comprehension & foveated production.
    let preq_comp_cat: [Option<f64>; CATEGORIES] = std::array::from_fn(|k| {
        let pairs = &probes.spatial_pairs[k];
        if pairs.is_empty() {
            return None;
        }
        let sum: f64 = pairs
            .iter()
            .map(|&(step_i, dt, dd)| {
                let w_snap = &preq_words_snapshots[step_i];
                let a =
                    w2_preq_card_c[step_i][dt].map_or(0.0, |c| w_snap.match_concept(vocab[k], c));
                let b =
                    w2_preq_card_c[step_i][dd].map_or(0.0, |c| w_snap.match_concept(vocab[k], c));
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
        let steps = &probes.att_steps[k];
        if steps.is_empty() {
            return None;
        }
        let hits = steps
            .iter()
            .filter(|&&i| {
                w2_preq_fov_c[i].and_then(|c| preq_words_snapshots[i].produce_concept(c))
                    == Some(vocab[k])
            })
            .count();
        Some(hits as f64 / steps.len() as f64)
    });

    // M4.1: Birth Word(u8) relabel bit-identity.
    let vocab_rel = vocab.map(|w| Word(w.0.wrapping_add(RELABEL_OFFSET)));
    let mut relabelled = Words::new(run.words);
    for st in &trace {
        let heard = st.spoke.then_some(vocab_rel[st.att_cat]);
        relabelled.step(st.winner, st.n_concepts, heard);
    }
    let rel_scores = score_gaze(
        &relabelled,
        &vocab_rel,
        &w2_settled_card_c,
        &w2_settled_fov_c,
        &probes,
    );
    let relabel_ok = rel_scores.comp_macro.to_bits() == honest_scores.comp_macro.to_bits()
        && rel_scores.prod_macro.to_bits() == honest_scores.prod_macro.to_bits()
        && (0..CATEGORIES).all(|k| {
            same_opt_bits(rel_scores.comp_cat[k], honest_scores.comp_cat[k])
                && same_opt_bits(rel_scores.prod_cat[k], honest_scores.prod_cat[k])
        });

    // M4.2: Single-word lesion `zero_word(vocab[CAT_FOOD])`.
    let mut lesioned = honest.clone();
    let food_w = vocab[CAT_FOOD];
    lesioned.zero_word(food_w);
    let n_concepts = honest.concepts_len();
    let lesion_scores = score_gaze(
        &lesioned,
        &vocab,
        &w2_settled_card_c,
        &w2_settled_fov_c,
        &probes,
    );
    let food_zeroed_ok = (0..n_concepts).all(|c| {
        lesioned.match_concept(food_w, c) == 0.0 && lesioned.produce_concept(c) != Some(food_w)
    }) && lesion_scores.comp_cat[CAT_FOOD]
        .is_none_or(|v| (v - 0.5).abs() <= 1e-12)
        && lesion_scores.prod_cat[CAT_FOOD].is_none_or(|v| v == 0.0);
    let others_spared_ok = [CAT_WALL, CAT_HAZARD, CAT_EMPTY].into_iter().all(|k| {
        let w = vocab[k];
        let comp_rows_same = match (lesioned.comprehend(w), honest.comprehend(w)) {
            (Some(a), Some(b)) => same_bits(a, b),
            (None, None) => true,
            _ => false,
        };
        comp_rows_same
            && same_opt_bits(lesion_scores.comp_cat[k], honest_scores.comp_cat[k])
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
    let leak_scores = score_gaze(
        &leaked,
        &vocab,
        &w2_settled_card_c,
        &w2_settled_fov_c,
        &probes,
    );
    let any_comp_probes = probes.spatial_pairs.iter().any(|p| !p.is_empty());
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

    // M4.5: Exact 24/24 S_4 channel-permutation invariance of gaze pop-out across all distinct views.
    let s4_ok = distinct_views.iter().all(view_passes_s4_symmetry);

    let grounded = relabel_ok && lesion_ok && unheard_ok && leak_ok && s4_ok;

    let cards = if build_cards {
        (0..CATEGORIES)
            .map(|k| {
                let word = vocab[k];
                let utterances = trace
                    .iter()
                    .filter(|st| st.spoke && st.att_cat == k)
                    .count();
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
                GazeWordCard {
                    word: word.0,
                    voice: TEACHER_VOICE.0,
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

    let _ = (kind(Cell::Empty), std::mem::size_of::<Concept>());

    let spoken_share = if total_steps > 0 {
        spoken_events as f64 / total_steps as f64
    } else {
        0.0
    };

    Ok(FullEval {
        row: SeedRow {
            seed,
            concepts: n_concepts,
            heard_words: honest.heard_order().len(),
            spoken_share,
            comp_honest: honest_scores.comp_macro,
            comp_random: random_scores.comp_macro,
            comp_misaligned: misaligned_scores.comp_macro,
            prod_honest: honest_scores.prod_macro,
            prod_random: random_scores.prod_macro,
            prod_misaligned: misaligned_scores.prod_macro,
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

/// Evaluates `seed` under `run` and returns its [`SeedRow`] (`D256`).
pub fn evaluate(run: &Life, seed: u64) -> Result<SeedRow, Error> {
    Ok(run_seed(run, seed, false)?.row)
}

/// Single-seed JSON inspection report (`bin gaze --seed N`).
pub fn inspect(run: &Life, seed: u64) -> Result<Report, Error> {
    let full = run_seed(run, seed, true)?;
    let r = full.row;
    let total_steps = run.first + run.new;
    let spoken_steps = full.cards.iter().map(|c| c.utterances).sum();
    Ok(Report {
        seed,
        gaze: run.gaze,
        words: run.words,
        voice: TEACHER_VOICE.0,
        concepts: r.concepts,
        spoken_steps,
        total_steps,
        comp_honest: r.comp_honest,
        comp_random: r.comp_random,
        comp_misaligned: r.comp_misaligned,
        prod_honest: r.prod_honest,
        prod_random: r.prod_random,
        prod_misaligned: r.prod_misaligned,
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
    use crate::world::Pos;

    #[test]
    fn s4_permutations_are_all_24_distinct_bijections_and_gaze_is_channel_invariant() {
        let unique: HashSet<[usize; KINDS]> = S4_PERMS.into_iter().collect();
        assert_eq!(unique.len(), 24);

        let view = [
            Cell::Wall,
            Cell::Wall,
            Cell::Wall,
            Cell::Empty,
            Cell::Empty,
            Cell::Food,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
        ];
        assert_eq!(gaze_index(&view), (5, 8));
        assert!(view_passes_s4_symmetry(&view));

        let uniform = [Cell::Empty; SQUARES];
        assert_eq!(gaze_index(&uniform), (Observation::CENTER, 0));

        let cardinal_vs_corner = [
            Cell::Hazard,
            Cell::Empty,
            Cell::Empty,
            Cell::Food,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
        ];
        assert_eq!(gaze_index(&cardinal_vs_corner), (3, 8));
        assert!(view_passes_s4_symmetry(&cardinal_vs_corner));
    }

    #[test]
    fn foveated_input_matches_rest_at_center_and_masks_outside_horizon() {
        let obs = Observation {
            view: [
                Cell::Wall,
                Cell::Food,
                Cell::Wall,
                Cell::Empty,
                Cell::Empty,
                Cell::Hazard,
                Cell::Empty,
                Cell::Empty,
                Cell::Empty,
            ],
            energy: 80,
            offset: Pos { x: 0, y: 0 },
            warmth: 0,
        };
        let rest_in = input(&obs, Action::Rest);
        let center_fov = foveated_input(&obs.view, (0, 0), 1.0, 1.0);
        assert!(same_bits(&rest_in, &center_fov));

        let north_fov = foveated_input(&obs.view, (0, -1), 3.0, 0.25);
        assert_eq!(north_fov.len(), INPUTS);
        for slot in [0usize, 1, 2] {
            assert_eq!(&north_fov[slot * KINDS..(slot + 1) * KINDS], &[0.0; KINDS]);
        }
        let expected_center = one_hot(Cell::Food).map(|u| u * 3.0);
        assert_eq!(
            &north_fov[Observation::CENTER * KINDS..(Observation::CENTER + 1) * KINDS],
            &expected_center
        );
        let expected_south = one_hot(Cell::Empty).map(|u| u * 0.25);
        assert_eq!(&north_fov[7 * KINDS..8 * KINDS], &expected_south);
    }

    #[test]
    fn short_watched_gaze_life_passes_grounding_symmetry_and_bit_identity() {
        let run = Life {
            first: 180,
            new: 80,
            ..Life::PINNED
        };
        let row = evaluate(&run, 101).expect("evaluate");
        assert!(
            row.grounded,
            "all 5 M4 grounding & S_4 symmetry invariants must hold"
        );
        assert!(row.bit_identical, "D30 watched/off bit-identity must hold");
    }
}
