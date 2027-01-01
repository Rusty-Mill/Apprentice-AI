//! E3: out-of-view remembered-food map navigation, `D147` + `forget_maps`
//! grounding checks, World 1 -> World 2 frozen-link transfer, and `D239`
//! stateless frozen-LLM swap + leak mark on top of `Memory`, `Concepts`,
//! `Words`, `gaze`, `talk`, and `e1` (card #1738, docs/e3, D24, D145, D147,
//! D151, D239, D240, D262, D265, Q92).
//!
//! Off by default (`D1`, `D30`): `Apprentice` defaults, `Table::today()`,
//! `caregiver.rs`, `mentor.rs`, `plug.rs`, and every golden hash stay untouched
//! and byte-identical.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io::Cursor;
use std::thread;

use serde::Serialize;

use crate::agent::Agent;
use crate::apprentice::{Drives, GROUNDED_SPEECH_SALT, GROUNDED_SPONTANEOUS_SALT, Mind};
use crate::body::{Action, Needs, Observation, Said, Word};
use crate::concepts::{self, Concepts, FIRST_STEPS, NEW_STEPS};
use crate::e1::{self, QUERY_FOOD_B, TEACH_PHRASES_A, companion_table};
use crate::e2;
use crate::gaze::{self, TEACHER_VOICE, foveated_input, gaze_index};
use crate::life::{self, Learner, Setting};
use crate::model::{Belief, KINDS, Rates};
use crate::network::Net;
use crate::physics::{INPUTS, SQUARES, input, target};
use crate::rng::Rng;
use crate::sim::{Event, Outcome, Sim, SimError};
use crate::talk::{
    LexicalTranslator, LivePerson, Person, PersonEvent, RandomPerson, ScriptedPerson, TalkError,
    Target, Translator, WordTable, draw_person_vocabulary, translate_in,
};
use crate::words::{self, CAT_FOOD, CAT_WALL, CATEGORIES, Words};
use crate::world::{Cell, Dir, Grid, Pos};

/// Maximum evenly spaced World 2 E3 probe snapshots evaluated per seed (`D265`).
pub const MAX_PROBES_PER_SEED: usize = 12;
/// Maximum steps per cloned E3 probe episode (`1..=40`, `D265`).
pub const MAX_PROBE_STEPS: u32 = 40;

const GOAL_TRACE_FLOOR: f64 = 0.05;
const RELABEL_OFFSET: u8 = 73;

/// Out-of-view map-imagery word goal settings (`D262`, `D265`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Settings {
    /// Gain on contrastive map-square word resonance `r_pos - mean_known_r` (`>= 0.0`).
    pub map_gain: f64,
    /// Working-memory decay factor per step for `active_goal` in `[0.0, 1.0)`.
    pub word_decay: f64,
}

impl Settings {
    /// Candidate chosen on spent seeds `101-110` under `D265`'s pre-registered rule.
    pub const PINNED: Self = Self {
        map_gain: 2.0,
        word_decay: 0.90,
    };
}

/// Complete two-world bush evaluation parameters for card `#1738` (`D262`, `D265`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Life {
    pub concepts: concepts::Settings,
    pub words: words::Settings,
    pub gaze: gaze::Settings,
    pub e1: e1::Settings,
    pub e3: Settings,
    pub first: usize,
    pub new: usize,
}

impl Life {
    /// Frozen candidate life for card `#1738` (`D248`, `D253`, `D256`, `D263`, `D265`).
    pub const PINNED: Self = Self {
        concepts: concepts::Settings::PINNED,
        words: words::Settings::PINNED,
        gaze: gaze::Settings::PINNED,
        e1: e1::Settings::PINNED,
        e3: Settings::PINNED,
        first: FIRST_STEPS,
        new: NEW_STEPS,
    };
}

/// Errors from running or inspecting card `#1738`.
#[derive(Debug)]
pub enum E3Error {
    Sim(SimError),
    Concepts(concepts::Error),
    Talk(TalkError),
    ProbeToken(String),
}

impl fmt::Display for E3Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sim(e) => write!(f, "{e}"),
            Self::Concepts(e) => write!(f, "{e}"),
            Self::Talk(e) => write!(f, "{e}"),
            Self::ProbeToken(s) => write!(f, "probe translation failed: {s}"),
        }
    }
}

impl std::error::Error for E3Error {}

impl From<SimError> for E3Error {
    fn from(e: SimError) -> Self {
        Self::Sim(e)
    }
}

impl From<concepts::Error> for E3Error {
    fn from(e: concepts::Error) -> Self {
        Self::Concepts(e)
    }
}

impl From<TalkError> for E3Error {
    fn from(e: TalkError) -> Self {
        Self::Talk(e)
    }
}

/// Projects a remembered map `Belief` (`[f64; 4]` over the 4 raw sensory channels)
/// into the 42-input foveated perceptual space (`D256`, `D262`, `D265`, `Q92(b)`).
///
/// Places `focus * center` at `Observation::CENTER = 4` (`16..20`), scales any
/// provided peripheral `neighbours` (`slot != 4`) by `surround` when `surround > 0.0`,
/// and places neutral `Action::Rest` (`[0, 0, 0, 0, 0, 1]`) at `36..42`.
/// `100%` invariant under all `4! = 24` `S_4` sensory-channel permutations and
/// bit-identical to `gaze::foveated_input` on one-hot beliefs.
pub fn foveated_belief_input(
    center: &Belief,
    neighbours: &[Option<Belief>; SQUARES],
    focus: f64,
    surround: f64,
) -> [f64; INPUTS] {
    let mut x = [0.0; INPUTS];
    for (slot, nb) in neighbours.iter().enumerate() {
        let base = slot * KINDS;
        if slot == Observation::CENTER {
            for (dst, &b) in x[base..base + KINDS].iter_mut().zip(center) {
                *dst = focus * b;
            }
        } else if surround > 0.0
            && let Some(nb_b) = nb
        {
            for (dst, &b) in x[base..base + KINDS].iter_mut().zip(nb_b) {
                *dst = surround * b;
            }
        }
    }
    x[INPUTS - 1] = 1.0;
    x
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QueuedSpeech {
    ByTarget {
        target: Target,
        word: Word,
        voice: u8,
    },
    ByPos {
        at: Pos,
        word: Word,
        voice: u8,
    },
}

/// Off-by-default concept- and map-grounded companion mind (`D262`, `D265`).
///
/// Wraps `Learner` (routed via [`companion_table`] so `Apprentice.told`/`lexicon`
/// and `Memory::hear` stay empty) alongside `#1193`/`#1735`/`#1736`'s
/// `(Net, foveal Concepts, Words)` stack and a local working-memory word goal trace.
#[derive(Clone)]
pub struct E3Mind {
    seed: u64,
    learner: Learner,
    net: Net,
    concepts: Concepts,
    words: Words,
    gaze: gaze::Settings,
    e1: e1::Settings,
    e3: Settings,
    e2: e2::Settings,
    step: u64,
    queued: Vec<QueuedSpeech>,
    active_goal: Option<(Word, f64)>,
    freeze_verbal: bool,
    last_gaze_concept: (usize, usize),
    prompted_say: bool,
    speech_turns: u64,
    /// Drawn only when `e2.spontaneous_rate > 0` (D280, D287).
    spontaneous_rng: Rng,
}

impl E3Mind {
    pub fn new(seed: u64, life: Life) -> Result<Self, E3Error> {
        let learner = Setting::default().mind(seed).routed(companion_table());
        Self::with_learner(learner, seed, life)
    }

    /// Wraps an already-configured [`Learner`] (such as one built from custom
    /// [`crate::dials::Dials`] and routed via [`companion_table`], `D275`).
    pub fn with_learner(learner: Learner, seed: u64, life: Life) -> Result<Self, E3Error> {
        let learner = learner.without_grounded();
        let net = concepts::net(seed)?;
        let concepts = Concepts::new(life.concepts);
        let words = Words::new(life.words);
        Ok(Self {
            seed,
            learner,
            net,
            concepts,
            words,
            gaze: life.gaze,
            e1: life.e1,
            e3: life.e3,
            e2: e2::Settings::OFF,
            step: 0,
            queued: Vec::new(),
            active_goal: None,
            freeze_verbal: false,
            last_gaze_concept: (0, 0),
            prompted_say: false,
            speech_turns: 0,
            spontaneous_rng: Rng::new(seed ^ GROUNDED_SPONTANEOUS_SALT),
        })
    }

    pub fn learner(&self) -> &Learner {
        &self.learner
    }

    pub fn learner_mut(&mut self) -> &mut Learner {
        &mut self.learner
    }

    pub fn last_gaze_concept(&self) -> (usize, usize) {
        self.last_gaze_concept
    }

    pub fn net(&self) -> &Net {
        &self.net
    }

    pub fn concepts(&self) -> &Concepts {
        &self.concepts
    }

    pub fn words(&self) -> &Words {
        &self.words
    }

    pub fn words_mut(&mut self) -> &mut Words {
        &mut self.words
    }

    pub fn active_goal(&self) -> Option<(Word, f64)> {
        self.active_goal
    }

    pub fn with_e2(mut self, e2: e2::Settings) -> Self {
        self.e2 = e2;
        self
    }

    /// Arms a 1-step E2 speaking turn so the next [`Self::act`] emits
    /// `Action::Say(Word)` when `Words` has heard at least one word (`D287`).
    pub fn prompt_say(&mut self) {
        self.prompted_say = true;
    }

    pub fn speech_turns(&self) -> u64 {
        self.speech_turns
    }

    pub fn set_freeze_verbal(&mut self, freeze: bool) {
        self.freeze_verbal = freeze;
    }

    pub fn replace_perceptual_verbal(&mut self, net: Net, concepts: Concepts, words: Words) {
        self.net = net;
        self.concepts = concepts;
        self.words = words;
    }

    /// Wipes `Memory`'s maps and short-term sightings (`Memory::forget_maps`, `D245`, `D265`).
    pub fn forget_maps(&mut self) {
        self.learner.model_mut().forget_maps(Rates::default());
    }

    /// Delivers a [`Person`] utterance carrying an explicit [`Target`] (`D261`, `D265`).
    ///
    /// `Target::Gaze` and `Target::Offset` teach `Words::step` with zero goal trigger,
    /// whereas `Target::Here` is an unpointed comprehension query (zero `Words`
    /// mutation, setting `active_goal = Some((word, 1.0))`).
    pub fn hear_target(&mut self, target: Target, said: Said) {
        self.queued.push(QueuedSpeech::ByTarget {
            target,
            voice: said.voice.0,
            word: said.word,
        });
    }

    /// Updates the physics network from a waking transition (`!outcome.slept`).
    pub fn learn_physics(
        &mut self,
        obs: &Observation,
        action: Action,
        outcome: &Outcome,
        next_obs: &Observation,
    ) {
        if !outcome.slept && !self.freeze_verbal {
            let x_phys = input(obs, action);
            let change = f64::from(outcome.energy) - f64::from(obs.energy);
            self.net.learn(&x_phys, &target(next_obs, change));
        }
    }

    /// Advances one full `Sim` step (act -> step -> feel -> physics learn).
    pub fn step_sim(&mut self, sim: &mut Sim) -> Outcome {
        let obs = sim.observe();
        let action = self.act(&obs);
        let outcome = sim.step(action);
        self.feel(&outcome);
        if !outcome.slept {
            let next_obs = sim.observe();
            self.learn_physics(&obs, action, &outcome, &next_obs);
        }
        outcome
    }

    /// Computes contrastive map utility bonuses `(Pos, f64)` over `Memory::known_beliefs()`
    /// (`D262`, `D265`), returning `(bonuses, mean_known_r, has_known_squares)`.
    fn compute_map_resonance(&self, word: Word, trace: f64) -> (HashMap<Pos, f64>, f64, bool) {
        let known = self.learner.model().known_beliefs();
        if known.is_empty() || trace <= 0.0 {
            return (HashMap::new(), 0.0, !known.is_empty());
        }
        let mut scores = Vec::with_capacity(known.len());
        let mut sum = 0.0;
        for &(pos, belief) in &known {
            let neighbours = if self.gaze.surround > 0.0 {
                std::array::from_fn(|slot| {
                    if slot == Observation::CENTER {
                        Some(belief)
                    } else {
                        let (ox, oy) = Observation::view_delta(slot);
                        let np = pos.shift(ox, oy);
                        known
                            .binary_search_by_key(&(np.y, np.x), |(p, _)| (p.y, p.x))
                            .ok()
                            .map(|idx| known[idx].1)
                    }
                })
            } else {
                [None; SQUARES]
            };
            let x_mem =
                foveated_belief_input(&belief, &neighbours, self.gaze.focus, self.gaze.surround);
            let h_mem = self.net.hidden(&x_mem);
            let r = self
                .concepts
                .nearest(&h_mem)
                .map_or(0.0, |c| self.words.match_concept(word, c));
            scores.push((pos, r));
            sum += r;
        }
        let mean = sum / (scores.len() as f64);
        let mut bonuses = HashMap::new();
        if self.e3.map_gain > 0.0 {
            let scale = self.e3.map_gain * trace;
            for (pos, r) in scores {
                if r > mean {
                    let b = scale * (r - mean);
                    if b > 0.0 {
                        bonuses.insert(pos, b);
                    }
                }
            }
        }
        (bonuses, mean, true)
    }

    /// Pure inspection of per-square map utility bonuses for `(word, trace)` (`M4.5`).
    pub fn map_bonuses_for(&self, word: Word, trace: f64) -> HashMap<Pos, f64> {
        self.compute_map_resonance(word, trace).0
    }

    fn apply_goal_pull(&mut self, obs: &Observation, word: Word, trace: f64) {
        if trace <= 0.0 {
            return;
        }
        let (bonuses, mean_known_r, has_known) = self.compute_map_resonance(word, trace);
        if !bonuses.is_empty() {
            self.learner.set_map_bonus(bonuses);
        }

        if !has_known || self.e1.orient_gain <= 0.0 {
            return;
        }
        let mut r = [0.0; 4];
        let mut walkable = [false; 4];
        let mut count = 0usize;
        let mut sum = 0.0;
        let mut any_above_known = false;

        for (i, dir) in Dir::ALL.into_iter().enumerate() {
            if obs.toward(dir) != Cell::Wall {
                walkable[i] = true;
                count += 1;
                let x_dir =
                    foveated_input(&obs.view, dir.delta(), self.gaze.focus, self.gaze.surround);
                let h_dir = self.net.hidden(&x_dir);
                let score = self
                    .concepts
                    .nearest(&h_dir)
                    .map_or(0.0, |c| self.words.match_concept(word, c));
                if score > mean_known_r {
                    any_above_known = true;
                }
                r[i] = score;
                sum += score;
            }
        }
        if count == 0 || !any_above_known {
            return;
        }
        let mean = sum / (count as f64);
        let scale = self.e1.orient_gain * trace;
        let mut dir_bonus = [0.0; 4];
        let mut non_zero = false;
        for ((slot, &is_walkable), &ri) in dir_bonus.iter_mut().zip(&walkable).zip(&r) {
            if is_walkable {
                let b = scale * (ri - mean);
                *slot = b;
                if b != 0.0 {
                    non_zero = true;
                }
            }
        }
        if non_zero {
            self.learner.set_dir_bonus(dir_bonus);
        }
    }
}

impl Agent for E3Mind {
    fn act(&mut self, obs: &Observation) -> Action {
        let queued = std::mem::take(&mut self.queued);
        let mut teaching_words = Vec::new();
        let mut query_word = None;
        for item in queued {
            match item {
                QueuedSpeech::ByTarget {
                    target: Target::Here,
                    word,
                    voice,
                } => query_word = Some((word, voice)),
                QueuedSpeech::ByTarget {
                    target: Target::Gaze | Target::Offset { .. },
                    word,
                    ..
                } => teaching_words.push(word),
                QueuedSpeech::ByPos { at, word, voice } => {
                    if at == obs.offset {
                        query_word = Some((word, voice));
                    } else {
                        teaching_words.push(word);
                    }
                }
            }
        }

        if let Some((word, voice)) = query_word {
            if self
                .learner
                .carries(crate::routing::Route::RewardToLanguage)
            {
                self.learner.tasks.voice = voice;
            }
            self.active_goal = Some((word, 1.0));
        }

        // Read map + sight comprehension and any prompted E2 speaking turn BEFORE
        // any concept/word update so prompts/queries never self-teach (`D261`, `D265`, `D287`).
        if let Some((word, trace)) = self.active_goal {
            if self
                .learner
                .carries(crate::routing::Route::RewardToLanguage)
            {
                let model = self.learner.model();
                let b = crate::e4::Projection {
                    net: &self.net,
                    concepts: &self.concepts,
                    words: &self.words,
                    model,
                    view: true,
                    forecast: true,
                }
                .bonuses(
                    obs,
                    &model.known_beliefs(),
                    word,
                    self.learner.tasks.gain() * trace,
                );
                if let Some(b) = b {
                    self.learner.set_map_bonus(b);
                }
            } else {
                self.apply_goal_pull(obs, word, trace);
            }
        }
        let prompted = std::mem::replace(&mut self.prompted_say, false);
        let speak = prompted
            || (self.e2.spontaneous_rate > 0.0
                && self.spontaneous_rng.unit() < self.e2.spontaneous_rate);
        if speak {
            self.speech_turns = self.speech_turns.wrapping_add(1);
            let (g_slot, _) = gaze_index(&obs.view);
            let g_delta = Observation::view_delta(g_slot);
            let x_fov = foveated_input(&obs.view, g_delta, self.gaze.focus, self.gaze.surround);
            let h_fov = self.net.hidden(&x_fov);
            let c_fov = self.concepts.nearest(&h_fov);
            let mut turn_rng = Rng::new(
                self.seed
                    ^ GROUNDED_SPEECH_SALT
                    ^ self.step.wrapping_mul(0x9e37_79b9_7f4a_7c15)
                    ^ self.speech_turns.wrapping_mul(0xbf58_476d_1ce4_e5b9),
            );
            if let Some(word) = self.words.produce_concept_turn(c_fov, &mut turn_rng) {
                self.learner.set_say_option(word, self.e2.say_urge);
            }
        }

        if !self.freeze_verbal {
            let (g_slot, _) = gaze_index(&obs.view);
            let g_delta = Observation::view_delta(g_slot);
            let x_fov = foveated_input(&obs.view, g_delta, self.gaze.focus, self.gaze.surround);
            let h_fov = self.net.hidden(&x_fov);
            let winner = self.concepts.win(&h_fov, self.step);
            self.last_gaze_concept = (g_slot, winner);
            let n_concepts = self.concepts.list().len();

            if teaching_words.is_empty() {
                self.words.step(winner, n_concepts, None);
            } else {
                for w in teaching_words {
                    self.words.step(winner, n_concepts, Some(w));
                }
            }
        } else {
            let (g_slot, _) = gaze_index(&obs.view);
            self.last_gaze_concept = (g_slot, 0);
        }

        let action = self.learner.act(obs);

        if let Some((word, trace)) = self.active_goal {
            let next_trace = trace * self.e3.word_decay;
            if next_trace < GOAL_TRACE_FLOOR {
                self.active_goal = None;
            } else {
                self.active_goal = Some((word, next_trace));
            }
        }

        self.step += 1;
        action
    }

    fn feel(&mut self, outcome: &Outcome) {
        if outcome.slept || outcome.event == Event::Ate {
            self.active_goal = None;
        }
        self.learner.feel(outcome);
    }

    fn sense(&mut self, needs: Needs) {
        self.learner.sense(needs);
    }

    fn tended(&mut self) {
        self.learner.tended();
        if self.learner.carries(crate::routing::Route::Tended)
            && self
                .learner
                .carries(crate::routing::Route::RewardToLanguage)
        {
            self.active_goal = None;
        }
    }

    fn hear(&mut self, at: Pos, said: Said) {
        self.queued.push(QueuedSpeech::ByPos {
            at,
            voice: said.voice.0,
            word: said.word,
        });
    }

    fn place(&self) -> Option<usize> {
        self.learner.place()
    }

    fn new_world(&mut self) {
        self.active_goal = None;
        self.prompted_say = false;
        self.queued.clear();
        self.learner.new_world();
    }
}

impl Mind for E3Mind {
    fn surprise(&self) -> f64 {
        self.learner.surprise()
    }

    fn believes(&self, at: Pos) -> Option<Cell> {
        self.learner.believes(at)
    }

    fn map_in_use(&self) -> Option<usize> {
        self.learner.map_in_use()
    }
}

fn walkable_distances(grid: &Grid, sources: &[Pos]) -> HashMap<Pos, u32> {
    let mut dist = HashMap::new();
    let mut q = VecDeque::new();
    for &src in sources {
        if grid.get(src) != Cell::Wall && !dist.contains_key(&src) {
            dist.insert(src, 0);
            q.push_back(src);
        }
    }
    while let Some(cur) = q.pop_front() {
        let next_d = dist[&cur] + 1;
        for dir in Dir::ALL {
            let nb = cur.step(dir);
            if grid.get(nb) != Cell::Wall && !dist.contains_key(&nb) {
                dist.insert(nb, next_d);
                q.push_back(nb);
            }
        }
    }
    dist
}

/// Tests the strict 3-part `docs/conversation § Marks` E3 probe eligibility filter
/// (`D262`, `D265`), returning `Some(hunger)` if `(sim, mind)` qualifies:
/// 1. `!obs.view.contains(&Cell::Food)` (out of view, Chebyshev distance `>= 2`).
/// 2. At least one grid square `p` outside the 3x3 view holds `Cell::Food` in
///    `sim.grid()` AND `mind.believes(wake_rel(p)) == Some(Cell::Food)` within
///    walkable shortest-path distance `<= 20` (`Drives::default().horizon`).
/// 3. A silent action on a clone is not `Action::Move(dir)` decreasing walkable
///    shortest-path distance toward any square `q != sim.pos()` where
///    `mind.believes(wake_rel(q)) == Some(Cell::Food)`.
fn eligible_snapshot_hunger(sim: &Sim, mind: &E3Mind) -> Option<f64> {
    let obs = sim.observe();
    if obs.view.contains(&Cell::Food) {
        return None;
    }
    let agent_pos = sim.pos();
    let start = sim.start();
    let grid = sim.grid();
    let horizon = Drives::default().horizon;
    let from_agent = walkable_distances(grid, &[agent_pos]);

    let mut has_reachable_mapped_food = false;
    let mut believed_food_squares = Vec::new();

    for p in grid.positions() {
        if p == agent_pos || grid.get(p) == Cell::Wall {
            continue;
        }
        let wake_rel = p.shift(-start.x, -start.y);
        if mind.believes(wake_rel) == Some(Cell::Food) {
            believed_food_squares.push(p);
            let cheb = (p.x - agent_pos.x).abs().max((p.y - agent_pos.y).abs());
            if cheb >= 2
                && grid.get(p) == Cell::Food
                && from_agent.get(&p).is_some_and(|&d| d <= horizon)
            {
                has_reachable_mapped_food = true;
            }
        }
    }

    if !has_reachable_mapped_food {
        return None;
    }

    let to_believed = walkable_distances(grid, &believed_food_squares);
    let mut silent_clone = mind.clone();
    let silent_action = silent_clone.act(&obs);
    if let Action::Move(dir) = silent_action {
        let next_p = agent_pos.step(dir);
        if let (Some(&d_here), Some(&d_next)) =
            (to_believed.get(&agent_pos), to_believed.get(&next_p))
            && d_next < d_here
        {
            return None;
        }
    }

    let setpoint = Drives::default().setpoint;
    let hunger = ((setpoint - f64::from(obs.energy)) / setpoint).clamp(0.0, 1.0);
    Some(hunger)
}

fn select_evenly_spaced_indices(len: usize, cap: usize) -> Vec<usize> {
    if len == 0 || cap == 0 {
        return Vec::new();
    }
    let count = len.min(cap);
    (0..count).map(|k| k * len / count).collect()
}

#[derive(Clone)]
struct ProbeSnapshot {
    w2_step: usize,
    hunger: f64,
    sim: Sim,
    mind: E3Mind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EpisodeOutcome {
    steps_to_food: u32,
    actions: Vec<Action>,
}

#[derive(Debug, Clone)]
struct ArmScore {
    mean_steps: f64,
    episodes: Vec<EpisodeOutcome>,
}

fn run_probe_episode(
    base_sim: &Sim,
    base_mind: &E3Mind,
    query_word: Option<Word>,
    freeze_verbal: bool,
) -> EpisodeOutcome {
    let mut sim = base_sim.clone();
    let mut mind = base_mind.clone();
    mind.set_freeze_verbal(freeze_verbal);
    if let Some(w) = query_word {
        mind.hear_target(
            Target::Here,
            Said {
                voice: TEACHER_VOICE,
                word: w,
            },
        );
    }

    let mut actions = Vec::with_capacity(MAX_PROBE_STEPS as usize);
    let mut steps_to_food = MAX_PROBE_STEPS;

    for step_idx in 1..=MAX_PROBE_STEPS {
        let obs = sim.observe();
        let action = mind.act(&obs);
        actions.push(action);
        let outcome = sim.step(action);
        mind.feel(&outcome);
        if !outcome.slept {
            let next_obs = sim.observe();
            mind.learn_physics(&obs, action, &outcome, &next_obs);
            if outcome.event == Event::Ate || next_obs.here() == Cell::Food {
                steps_to_food = step_idx;
                break;
            }
        }
    }

    EpisodeOutcome {
        steps_to_food,
        actions,
    }
}

fn score_snapshots(
    snapshots: &[ProbeSnapshot],
    query_word: Option<Word>,
    freeze_verbal: bool,
) -> ArmScore {
    if snapshots.is_empty() {
        return ArmScore {
            mean_steps: f64::from(MAX_PROBE_STEPS),
            episodes: Vec::new(),
        };
    }
    let mut total = 0u64;
    let mut episodes = Vec::with_capacity(snapshots.len());
    for snap in snapshots {
        let ep = run_probe_episode(&snap.sim, &snap.mind, query_word, freeze_verbal);
        total += u64::from(ep.steps_to_food);
        episodes.push(ep);
    }
    ArmScore {
        mean_steps: (total as f64) / (snapshots.len() as f64),
        episodes,
    }
}

type VerbalSnapshot = (Net, Concepts, Words);

struct ScriptedBushRun {
    end_mind: E3Mind,
    frozen_w1: VerbalSnapshot,
    eligible_count: usize,
    selected: Vec<ProbeSnapshot>,
    w1_utts: Vec<Option<Word>>,
    w2_utts: Vec<Option<Word>>,
    w1_cats: Vec<Option<usize>>,
    w2_cats: Vec<Option<usize>>,
    sleeps: u64,
    meals: u64,
}

fn run_scripted_bush_upbringing(
    seed: u64,
    life: Life,
    vocab: [Word; CATEGORIES],
    capture_steps: Option<&[usize]>,
) -> Result<ScriptedBushRun, E3Error> {
    let cfg = life::bushes();
    let mut sim1 = Sim::new(cfg.clone(), seed)?;
    let mut mind = E3Mind::new(seed, life)?;
    mind.new_world();
    let mut person = ScriptedPerson::new(seed, life.gaze.uniform_rate).with_vocab(vocab);

    let mut w1_utts = Vec::with_capacity(life.first);
    let mut w1_cats = Vec::with_capacity(life.first);
    let mut sleeps = 0u64;
    let mut meals = 0u64;

    for _ in 0..life.first {
        let obs = sim1.observe();
        let decided = person.decide_speech(&obs.view);
        w1_cats.push(decided.map(|(c, _)| c));
        w1_utts.push(decided.map(|(_, w)| w));
        if let Some((_, word)) = decided {
            mind.hear_target(
                Target::Gaze,
                Said {
                    voice: TEACHER_VOICE,
                    word,
                },
            );
        }
        let outcome = mind.step_sim(&mut sim1);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }

    let frozen_w1 = (mind.net.clone(), mind.concepts.clone(), mind.words.clone());

    let mut sim2 = Sim::new(cfg, seed.wrapping_add(10_000))?;
    mind.new_world();
    let mut w2_utts = Vec::with_capacity(life.new);
    let mut w2_cats = Vec::with_capacity(life.new);

    let mut eligible = Vec::new();
    let mut captured = Vec::new();
    let mut next_cap_idx = 0usize;

    for w2_step in 0..life.new {
        if let Some(steps) = capture_steps {
            if steps.get(next_cap_idx) == Some(&w2_step) {
                let setpoint = Drives::default().setpoint;
                let e = sim2.observe().energy;
                let hunger = ((setpoint - f64::from(e)) / setpoint).clamp(0.0, 1.0);
                captured.push(ProbeSnapshot {
                    w2_step,
                    hunger,
                    sim: sim2.clone(),
                    mind: mind.clone(),
                });
                next_cap_idx += 1;
            }
        } else if let Some(hunger) = eligible_snapshot_hunger(&sim2, &mind) {
            eligible.push(ProbeSnapshot {
                w2_step,
                hunger,
                sim: sim2.clone(),
                mind: mind.clone(),
            });
        }

        let obs = sim2.observe();
        let decided = person.decide_speech(&obs.view);
        w2_cats.push(decided.map(|(c, _)| c));
        w2_utts.push(decided.map(|(_, w)| w));
        if let Some((_, word)) = decided {
            mind.hear_target(
                Target::Gaze,
                Said {
                    voice: TEACHER_VOICE,
                    word,
                },
            );
        }
        let outcome = mind.step_sim(&mut sim2);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }

    let (eligible_count, selected) = if capture_steps.is_some() {
        (captured.len(), captured)
    } else {
        let count = eligible.len();
        let idxs = select_evenly_spaced_indices(count, MAX_PROBES_PER_SEED);
        let picks = idxs.into_iter().map(|i| eligible[i].clone()).collect();
        (count, picks)
    };

    Ok(ScriptedBushRun {
        end_mind: mind,
        frozen_w1,
        eligible_count,
        selected,
        w1_utts,
        w2_utts,
        w1_cats,
        w2_cats,
        sleeps,
        meals,
    })
}

fn run_person_bush_snapshots(
    seed: u64,
    life: Life,
    person: &mut dyn Person,
    capture_steps: &[usize],
) -> Result<(Vec<ProbeSnapshot>, VerbalSnapshot), E3Error> {
    let cfg = life::bushes();
    let mut sim1 = Sim::new(cfg.clone(), seed)?;
    let mut mind = E3Mind::new(seed, life)?;
    mind.new_world();

    for s in 0..life.first {
        let obs = sim1.observe();
        for ev in person.before_step(s as u64, &sim1, &obs)? {
            if let PersonEvent::Utterance { target, word, .. } = ev {
                mind.hear_target(
                    target,
                    Said {
                        voice: TEACHER_VOICE,
                        word,
                    },
                );
            }
        }
        let _ = mind.step_sim(&mut sim1);
    }

    let frozen_w1 = (mind.net.clone(), mind.concepts.clone(), mind.words.clone());

    let mut sim2 = Sim::new(cfg, seed.wrapping_add(10_000))?;
    mind.new_world();
    let mut captured = Vec::with_capacity(capture_steps.len());
    let mut next_cap_idx = 0usize;

    for w2_step in 0..life.new {
        if capture_steps.get(next_cap_idx) == Some(&w2_step) {
            let setpoint = Drives::default().setpoint;
            let e = sim2.observe().energy;
            let hunger = ((setpoint - f64::from(e)) / setpoint).clamp(0.0, 1.0);
            captured.push(ProbeSnapshot {
                w2_step,
                hunger,
                sim: sim2.clone(),
                mind: mind.clone(),
            });
            next_cap_idx += 1;
        }

        let obs = sim2.observe();
        for ev in person.before_step((life.first + w2_step) as u64, &sim2, &obs)? {
            if let PersonEvent::Utterance { target, word, .. } = ev {
                mind.hear_target(
                    target,
                    Said {
                        voice: TEACHER_VOICE,
                        word,
                    },
                );
            }
        }
        let _ = mind.step_sim(&mut sim2);
    }

    Ok((captured, frozen_w1))
}

fn run_plain_bush_learner(
    seed: u64,
    first: usize,
    new: usize,
) -> Result<(Learner, u64, u64), E3Error> {
    let cfg = life::bushes();
    let mut sim1 = Sim::new(cfg.clone(), seed)?;
    let mut learner = Setting::default().mind(seed);
    learner.new_world();
    let mut sleeps = 0u64;
    let mut meals = 0u64;
    for _ in 0..first {
        let obs = sim1.observe();
        let action = learner.act(&obs);
        let outcome = sim1.step(action);
        learner.feel(&outcome);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }

    let mut sim2 = Sim::new(cfg, seed.wrapping_add(10_000))?;
    learner.new_world();
    for _ in 0..new {
        let obs = sim2.observe();
        let action = learner.act(&obs);
        let outcome = sim2.step(action);
        learner.feel(&outcome);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }
    Ok((learner, sleeps, meals))
}

fn check_default_off_bit_identity(
    seed: u64,
    mut life: Life,
    plain: &Learner,
    plain_sleeps: u64,
    plain_meals: u64,
) -> Result<bool, E3Error> {
    life.e3.map_gain = 0.0;
    life.e1.orient_gain = 0.0;
    let cfg = life::bushes();
    let mut sim1 = Sim::new(cfg.clone(), seed)?;
    let mut mind = E3Mind::new(seed, life)?;
    mind.new_world();
    let mut sleeps = 0u64;
    let mut meals = 0u64;
    for _ in 0..life.first {
        let outcome = mind.step_sim(&mut sim1);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }
    let mut sim2 = Sim::new(cfg, seed.wrapping_add(10_000))?;
    mind.new_world();
    for _ in 0..life.new {
        let outcome = mind.step_sim(&mut sim2);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }

    if sleeps != plain_sleeps
        || meals != plain_meals
        || mind.surprise().to_bits() != plain.surprise().to_bits()
        || mind.place() != plain.place()
    {
        return Ok(false);
    }
    for dy in -12..=12 {
        for dx in -12..=12 {
            let p = Pos { x: dx, y: dy };
            if mind.believes(p) != plain.believes(p) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn resolve_swapped_word(
    translator_b: &dyn Translator,
    table: &WordTable,
    prompt: &str,
) -> Result<Word, E3Error> {
    let toks = translate_in(translator_b, prompt).map_err(TalkError::Translate)?;
    if toks.len() != 1 {
        return Err(E3Error::ProbeToken(format!(
            "expected 1 content token from {prompt:?}, got {toks:?}"
        )));
    }
    table
        .lookup(&toks[0])
        .ok_or_else(|| E3Error::ProbeToken(format!("token {:?} was never taught", toks[0])))
}

fn non_lesioned_weights_spared(before: &Words, after: &Words, lesioned: Word) -> bool {
    let n_c = before.concepts_len();
    if after.concepts_len() != n_c {
        return false;
    }
    let lw = usize::from(lesioned.0);
    if after.w2c_row(lesioned).iter().any(|&v| v != 0.0) {
        return false;
    }
    for c in 0..n_c {
        let (Some(rb), Some(ra)) = (before.c2w_row(c), after.c2w_row(c)) else {
            return false;
        };
        if ra[lw] != 0.0 {
            return false;
        }
        for (idx, (&vb, &va)) in rb.iter().zip(ra.iter()).enumerate() {
            if idx != lw && vb.to_bits() != va.to_bits() {
                return false;
            }
        }
    }
    for w in 0..=255u8 {
        let word = Word(w);
        if word == lesioned {
            continue;
        }
        let rb = before.w2c_row(word);
        let ra = after.w2c_row(word);
        if rb.len() != ra.len()
            || rb
                .iter()
                .zip(ra.iter())
                .any(|(&vb, &va)| vb.to_bits() != va.to_bits())
        {
            return false;
        }
    }
    true
}

/// One seed's complete offline summary across M1-M5 (`D262`, `D265`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SeedRow {
    pub seed: u64,
    pub map_gain: f64,
    pub word_decay: f64,
    pub concepts: usize,
    pub heard_words: usize,
    pub eligible_snapshots: usize,
    pub probe_count: usize,
    pub mean_hunger: f64,
    pub steps_honest: f64,
    pub steps_random: f64,
    pub steps_silent: f64,
    pub steps_distractor: f64,
    pub steps_swapped: f64,
    pub steps_swapped_leak: f64,
    pub steps_frozen_honest: f64,
    pub steps_frozen_random: f64,
    pub steps_map_wiped: f64,
    pub sleeps_e3: u64,
    pub sleeps_plain: u64,
    pub meals_e3: u64,
    pub meals_plain: u64,
    pub swapped_leak_ok: bool,
    pub grounded: bool,
    pub bit_identical: bool,
}

impl SeedRow {
    /// Raw paired step difference `steps_honest - steps_random` (`< 0` = fewer steps).
    pub fn raw_step_diff(&self) -> f64 {
        self.steps_honest - self.steps_random
    }

    /// M5a paired raw upbringing sleep difference `sleeps_e3 - sleeps_plain`.
    pub fn sleep_diff(&self) -> f64 {
        self.sleeps_e3 as f64 - self.sleeps_plain as f64
    }
}

/// Per-probe snapshot trace included in single-seed `DIR/e3.json`.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ProbeTrace {
    pub w2_step: usize,
    pub hunger: f64,
    pub steps_honest: u32,
    pub steps_random: u32,
    pub steps_silent: u32,
    pub steps_distractor: u32,
    pub steps_swapped: u32,
    pub steps_frozen_honest: u32,
    pub steps_frozen_random: u32,
    pub steps_map_wiped: u32,
}

/// Single-seed JSON inspection report written to `DIR/e3.json`.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub row: SeedRow,
    pub relabel_steps: f64,
    pub lesion_steps: f64,
    pub unheard_steps: f64,
    pub scripted_leak_steps: f64,
    pub probes: Vec<ProbeTrace>,
}

/// Evaluates one seed across M1-M5 using custom `translator_a` and `translator_b`
/// backends for the `D239` stateless swap mark (`D262`, `D265`).
pub fn inspect_with_translators(
    seed: u64,
    life: Life,
    translator_a: &dyn Translator,
    translator_b: &dyn Translator,
) -> Result<Report, E3Error> {
    let (vocab, unspoken) = draw_person_vocabulary(seed);

    // 1. Honest ScriptedPerson bush upbringing (no LLM in judged loop, D145).
    let honest_run = run_scripted_bush_upbringing(seed, life, vocab, None)?;
    let selected_steps: Vec<usize> = honest_run.selected.iter().map(|s| s.w2_step).collect();
    let mean_hunger = if honest_run.selected.is_empty() {
        0.0
    } else {
        honest_run.selected.iter().map(|s| s.hunger).sum::<f64>()
            / (honest_run.selected.len() as f64)
    };

    let honest_scores = score_snapshots(&honest_run.selected, Some(vocab[CAT_FOOD]), false);
    let silent_scores = score_snapshots(&honest_run.selected, None, false);
    let distractor_scores = score_snapshots(&honest_run.selected, Some(vocab[CAT_WALL]), false);

    // 2. Paired RandomPerson control on the exact same bush life and snapshots (D145, D147).
    let mut random_person =
        RandomPerson::from_utterances(seed, honest_run.w1_utts.clone(), honest_run.w2_utts.clone());
    let (random_snaps, random_frozen_w1) =
        run_person_bush_snapshots(seed, life, &mut random_person, &selected_steps)?;
    let random_scores = score_snapshots(&random_snaps, Some(vocab[CAT_FOOD]), false);

    // 3. M3: World 1 -> World 2 frozen-link transfer (zero World 2 perceptual/concept/word updates, D151).
    let frozen_honest_snaps: Vec<ProbeSnapshot> = honest_run
        .selected
        .iter()
        .map(|s| {
            let mut sc = s.clone();
            sc.mind.replace_perceptual_verbal(
                honest_run.frozen_w1.0.clone(),
                honest_run.frozen_w1.1.clone(),
                honest_run.frozen_w1.2.clone(),
            );
            sc
        })
        .collect();
    let frozen_honest_scores = score_snapshots(&frozen_honest_snaps, Some(vocab[CAT_FOOD]), true);

    let frozen_random_snaps: Vec<ProbeSnapshot> = random_snaps
        .iter()
        .map(|s| {
            let mut sc = s.clone();
            sc.mind.replace_perceptual_verbal(
                random_frozen_w1.0.clone(),
                random_frozen_w1.1.clone(),
                random_frozen_w1.2.clone(),
            );
            sc
        })
        .collect();
    let frozen_random_scores = score_snapshots(&frozen_random_snaps, Some(vocab[CAT_FOOD]), true);

    // 4. M2: D239 Stateless Translator A -> Translator B swap & swapped leak gate.
    let mut script_a = String::new();
    for c in honest_run.w1_cats.iter().chain(honest_run.w2_cats.iter()) {
        match c {
            Some(cat) => {
                script_a.push_str(TEACH_PHRASES_A[*cat]);
                script_a.push('\n');
            }
            None => script_a.push_str(":step\n"),
        }
    }
    let mut table = WordTable::new();
    let swapped_snaps = {
        let mut live_a =
            LivePerson::new(Cursor::new(script_a.into_bytes()), translator_a, &mut table);
        let (snaps, _) = run_person_bush_snapshots(seed, life, &mut live_a, &selected_steps)?;
        snaps
    };
    let swapped_food_w = resolve_swapped_word(translator_b, &table, QUERY_FOOD_B)?;
    let swapped_scores = score_snapshots(&swapped_snaps, Some(swapped_food_w), false);

    let swapped_silent_scores = score_snapshots(&swapped_snaps, None, false);
    let swapped_leak_snaps: Vec<ProbeSnapshot> = swapped_snaps
        .iter()
        .map(|s| {
            let mut sc = s.clone();
            sc.mind.words_mut().zero_all();
            sc
        })
        .collect();
    // Re-translate QUERY_FOOD_B through Translator B with zeroed links still in place (`D239`, `D265`).
    let leak_food_w = resolve_swapped_word(translator_b, &table, QUERY_FOOD_B)?;
    let swapped_leak_scores = score_snapshots(&swapped_leak_snaps, Some(leak_food_w), false);
    let swapped_leak_ok = swapped_leak_scores.mean_steps.to_bits()
        == silent_scores.mean_steps.to_bits()
        && swapped_leak_scores.mean_steps.to_bits() == swapped_silent_scores.mean_steps.to_bits()
        && swapped_leak_scores.episodes == swapped_silent_scores.episodes;

    // 5. M4: Five deterministic D147 + forget_maps grounding invariants (`D265`).
    // M4.1 Relabel: bijective birth permutation of Word(u8).
    let relabeled_vocab = vocab.map(|w| Word(w.0.wrapping_add(RELABEL_OFFSET)));
    let relabel_run =
        run_scripted_bush_upbringing(seed, life, relabeled_vocab, Some(&selected_steps))?;
    let relabel_scores = score_snapshots(
        &relabel_run.selected,
        Some(relabeled_vocab[CAT_FOOD]),
        false,
    );
    let relabel_ok = relabel_run.sleeps == honest_run.sleeps
        && relabel_run.meals == honest_run.meals
        && relabel_scores.mean_steps.to_bits() == honest_scores.mean_steps.to_bits()
        && relabel_scores.episodes == honest_scores.episodes;

    // M4.2 Single-word lesion: zero_word(vocab[Food]) matches silent bit-for-bit & spares non-Food weights.
    let mut end_lesioned = honest_run.end_mind.clone();
    end_lesioned.words_mut().zero_word(vocab[CAT_FOOD]);
    let weights_spared = non_lesioned_weights_spared(
        honest_run.end_mind.words(),
        end_lesioned.words(),
        vocab[CAT_FOOD],
    );
    let lesion_snaps: Vec<ProbeSnapshot> = honest_run
        .selected
        .iter()
        .map(|s| {
            let mut sc = s.clone();
            sc.mind.words_mut().zero_word(vocab[CAT_FOOD]);
            sc
        })
        .collect();
    let lesion_scores = score_snapshots(&lesion_snaps, Some(vocab[CAT_FOOD]), false);
    let lesion_ok = weights_spared
        && lesion_scores.mean_steps.to_bits() == silent_scores.mean_steps.to_bits()
        && lesion_scores.episodes == silent_scores.episodes;

    // M4.3 Unheard word: unspoken Word matches silent bit-for-bit.
    let unheard_scores = score_snapshots(&honest_run.selected, Some(unspoken), false);
    let unheard_ok = !honest_run.end_mind.words().heard(unspoken)
        && unheard_scores.mean_steps.to_bits() == silent_scores.mean_steps.to_bits()
        && unheard_scores.episodes == silent_scores.episodes;

    // M4.4 Scripted leak control: Words::zero_all() matches silent bit-for-bit.
    let scripted_leak_snaps: Vec<ProbeSnapshot> = honest_run
        .selected
        .iter()
        .map(|s| {
            let mut sc = s.clone();
            sc.mind.words_mut().zero_all();
            sc
        })
        .collect();
    let scripted_leak_scores = score_snapshots(&scripted_leak_snaps, Some(vocab[CAT_FOOD]), false);
    let scripted_leak_ok = scripted_leak_scores.mean_steps.to_bits()
        == silent_scores.mean_steps.to_bits()
        && scripted_leak_scores.episodes == silent_scores.episodes;

    // M4.5 Map-wipe dependence (`Memory::forget_maps`, `D245`, `D265`):
    // Empties `known_beliefs()`, emits 0 map bonuses at step 0, and matches map-wiped silent step-0 action.
    let mut end_wiped = honest_run.end_mind.clone();
    end_wiped.forget_maps();
    let mut map_wipe_ok = end_wiped.learner().model().known_beliefs().is_empty()
        && end_wiped.map_bonuses_for(vocab[CAT_FOOD], 1.0).is_empty();

    let map_wiped_snaps: Vec<ProbeSnapshot> = honest_run
        .selected
        .iter()
        .map(|s| {
            let mut sc = s.clone();
            sc.mind.forget_maps();
            sc
        })
        .collect();
    for ws in &map_wiped_snaps {
        if !ws.mind.learner().model().known_beliefs().is_empty()
            || !ws.mind.map_bonuses_for(vocab[CAT_FOOD], 1.0).is_empty()
        {
            map_wipe_ok = false;
        }
    }
    let map_wiped_scores = score_snapshots(&map_wiped_snaps, Some(vocab[CAT_FOOD]), false);
    for (ws, ep) in map_wiped_snaps.iter().zip(&map_wiped_scores.episodes) {
        let mut silent_wiped = ws.mind.clone();
        let silent_step0 = silent_wiped.act(&ws.sim.observe());
        if ep.actions.first().copied() != Some(silent_step0) {
            map_wipe_ok = false;
        }
    }

    let grounded = relabel_ok && lesion_ok && unheard_ok && scripted_leak_ok && map_wipe_ok;

    // 6. M5: Plain Learner bush baseline (sleeps guard + default-off bit-identity, D30).
    let (plain_learner, sleeps_plain, meals_plain) =
        run_plain_bush_learner(seed, life.first, life.new)?;
    let bit_identical =
        check_default_off_bit_identity(seed, life, &plain_learner, sleeps_plain, meals_plain)?;

    let mut probes = Vec::with_capacity(honest_run.selected.len());
    for (idx, snap) in honest_run.selected.iter().enumerate() {
        probes.push(ProbeTrace {
            w2_step: snap.w2_step,
            hunger: snap.hunger,
            steps_honest: honest_scores.episodes[idx].steps_to_food,
            steps_random: random_scores.episodes[idx].steps_to_food,
            steps_silent: silent_scores.episodes[idx].steps_to_food,
            steps_distractor: distractor_scores.episodes[idx].steps_to_food,
            steps_swapped: swapped_scores.episodes[idx].steps_to_food,
            steps_frozen_honest: frozen_honest_scores.episodes[idx].steps_to_food,
            steps_frozen_random: frozen_random_scores.episodes[idx].steps_to_food,
            steps_map_wiped: map_wiped_scores.episodes[idx].steps_to_food,
        });
    }

    let row = SeedRow {
        seed,
        map_gain: life.e3.map_gain,
        word_decay: life.e3.word_decay,
        concepts: honest_run.end_mind.concepts().list().len(),
        heard_words: honest_run.end_mind.words().heard_order().len(),
        eligible_snapshots: honest_run.eligible_count,
        probe_count: honest_run.selected.len(),
        mean_hunger,
        steps_honest: honest_scores.mean_steps,
        steps_random: random_scores.mean_steps,
        steps_silent: silent_scores.mean_steps,
        steps_distractor: distractor_scores.mean_steps,
        steps_swapped: swapped_scores.mean_steps,
        steps_swapped_leak: swapped_leak_scores.mean_steps,
        steps_frozen_honest: frozen_honest_scores.mean_steps,
        steps_frozen_random: frozen_random_scores.mean_steps,
        steps_map_wiped: map_wiped_scores.mean_steps,
        sleeps_e3: honest_run.sleeps,
        sleeps_plain,
        meals_e3: honest_run.meals,
        meals_plain,
        swapped_leak_ok,
        grounded,
        bit_identical,
    };

    Ok(Report {
        row,
        relabel_steps: relabel_scores.mean_steps,
        lesion_steps: lesion_scores.mean_steps,
        unheard_steps: unheard_scores.mean_steps,
        scripted_leak_steps: scripted_leak_scores.mean_steps,
        probes,
    })
}

/// Evaluates one seed with distinct stateless `LexicalTranslator` instances A and B.
pub fn inspect(seed: u64, life: Life) -> Result<Report, E3Error> {
    let translator_a = LexicalTranslator::with_template("there is {word}");
    let translator_b = LexicalTranslator::with_template("it is {word}");
    inspect_with_translators(seed, life, &translator_a, &translator_b)
}

/// Evaluates `seeds` in parallel across `available_parallelism()`, returning rows in `seeds` order.
pub fn evaluate_seeds(seeds: &[u64], life: Life) -> Result<Vec<SeedRow>, E3Error> {
    if seeds.is_empty() {
        return Ok(Vec::new());
    }
    let workers = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(seeds.len())
        .max(1);
    let chunk_size = seeds.len().div_ceil(workers);
    let mut rows = Vec::with_capacity(seeds.len());
    thread::scope(|s| -> Result<(), E3Error> {
        let mut handles = Vec::new();
        for chunk in seeds.chunks(chunk_size) {
            handles.push(s.spawn(move || -> Result<Vec<SeedRow>, E3Error> {
                let mut out = Vec::with_capacity(chunk.len());
                for &seed in chunk {
                    out.push(inspect(seed, life)?.row);
                }
                Ok(out)
            }));
        }
        for h in handles {
            let part = h.join().expect("e3 worker panicked")?;
            rows.extend(part);
        }
        Ok(())
    })?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gaze::S4_PERMS;
    use crate::model::one_hot;

    #[test]
    fn foveated_belief_input_matches_gaze_on_one_hot_and_is_s4_invariant() {
        let view = [
            Cell::Wall,
            Cell::Empty,
            Cell::Hazard,
            Cell::Food,
            Cell::Food,
            Cell::Empty,
            Cell::Wall,
            Cell::Empty,
            Cell::Empty,
        ];
        let center = one_hot(view[Observation::CENTER]);
        let neighbours: [Option<Belief>; SQUARES] = std::array::from_fn(|i| Some(one_hot(view[i])));
        for (focus, surround) in [(3.0, 0.0), (2.5, 0.5), (1.0, 1.0)] {
            let from_belief = foveated_belief_input(&center, &neighbours, focus, surround);
            let from_gaze = foveated_input(&view, (0, 0), focus, surround);
            assert_eq!(from_belief.len(), from_gaze.len());
            for (&a, &b) in from_belief.iter().zip(from_gaze.iter()) {
                assert_eq!(a.to_bits(), b.to_bits());
            }
        }

        // Verify 24/24 S_4 channel-permutation equivariance on arbitrary soft beliefs.
        let soft_center: Belief = [0.65, 0.05, 0.20, 0.10];
        let mut soft_nb: [Option<Belief>; SQUARES] = [None; SQUARES];
        soft_nb[1] = Some([0.10, 0.70, 0.15, 0.05]);
        soft_nb[4] = Some(soft_center);
        let base = foveated_belief_input(&soft_center, &soft_nb, 3.0, 0.25);
        for perm in S4_PERMS {
            let perm_b = |b: Belief| -> Belief { std::array::from_fn(|k| b[perm[k]]) };
            let pc = perm_b(soft_center);
            let pnb: [Option<Belief>; SQUARES] = std::array::from_fn(|i| soft_nb[i].map(perm_b));
            let out = foveated_belief_input(&pc, &pnb, 3.0, 0.25);
            for slot in 0..SQUARES {
                let off = slot * KINDS;
                for (k, &pk) in perm.iter().enumerate() {
                    assert_eq!(out[off + k].to_bits(), base[off + pk].to_bits());
                }
            }
            assert_eq!(&out[SQUARES * KINDS..], &[0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        }
    }

    #[test]
    fn known_beliefs_is_sorted_deduplicated_and_emptied_by_forget_maps() {
        let cfg = life::bushes();
        let mut sim = Sim::new(cfg, 101).expect("sim");
        let mut mind = E3Mind::new(101, Life::PINNED).expect("mind");
        mind.new_world();
        for _ in 0..150 {
            let _ = mind.step_sim(&mut sim);
        }
        let known = mind.learner().model().known_beliefs();
        assert!(
            !known.is_empty(),
            "expected known map squares after 150 steps"
        );
        for pair in known.windows(2) {
            let a = (pair[0].0.y, pair[0].0.x);
            let b = (pair[1].0.y, pair[1].0.x);
            assert!(a < b, "known_beliefs must be strictly sorted by (y, x)");
        }
        mind.forget_maps();
        assert!(mind.learner().model().known_beliefs().is_empty());
    }

    #[test]
    fn short_e3_bush_life_passes_navigation_swap_grounding_and_bit_identity() {
        let life = Life {
            first: 1_000,
            new: 500,
            ..Life::PINNED
        };
        let report = inspect(101, life).expect("short e3 run");
        assert!(
            report.row.probe_count > 0,
            "expected eligible out-of-view remembered-food snapshots on seed 101"
        );
        assert!(
            report.row.steps_honest < report.row.steps_random,
            "expected honest E3 steps ({}) < random steps ({})",
            report.row.steps_honest,
            report.row.steps_random
        );
        assert!(
            report.row.steps_swapped < report.row.steps_random,
            "expected D239 swapped E3 steps ({}) < random steps ({})",
            report.row.steps_swapped,
            report.row.steps_random
        );
        assert!(report.row.swapped_leak_ok, "swapped zero_all leak failed");
        assert!(report.row.grounded, "D147 + forget_maps grounding failed");
        assert!(
            report.row.bit_identical,
            "D30 default-off bit-identity failed"
        );
        assert_eq!(report.row.sleeps_e3, report.row.sleeps_plain);
    }
}
