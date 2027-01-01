//! E1: behavioural directional comprehension, `D147` behavioural grounding
//! checks, World 1 -> World 2 frozen-link transfer, and `D239` stateless
//! frozen-LLM swap + leak mark on top of `Concepts`, `Words`, `gaze`, and `talk`
//! (card #1736, docs/e1, D145, D147, D151, D239, D240, D260, D261, D263, D271, D273).
//!
//! Off by default (`D1`, `D30`): `Apprentice` defaults, `Table::today()`,
//! `caregiver.rs`, `mentor.rs`, `plug.rs`, and every golden hash stay untouched
//! and byte-identical.

use std::fmt;
use std::io::Cursor;
use std::thread;

use serde::Serialize;

use crate::agent::Agent;
use crate::apprentice::Mind;
use crate::body::{Action, Needs, Observation, Said, Word};
use crate::concepts::{self, Concepts, FIRST_STEPS, NEW_STEPS};
use crate::gaze::{self, TEACHER_VOICE, foveated_input, gaze_index};
use crate::life::{Learner, Setting};
use crate::network::Net;
use crate::physics::{input, target};
use crate::rng::Rng;
use crate::routing::{Route, Table};
use crate::sim::{Config, Event, Outcome, Sim, SimError};
use crate::talk::{
    LexicalTranslator, LivePerson, Person, PersonEvent, RandomPerson, ScriptedPerson, TalkError,
    Target, Translator, WordTable, draw_person_vocabulary, translate_in,
};
use crate::words::{self, CAT_EMPTY, CAT_FOOD, CATEGORIES, Words};
use crate::world::{Cell, Dir, Pos};

/// Total symmetric 2-choice probes per seed (`20` Food-named + `20` Empty-named, `D260`, `D261`).
pub const PROBE_PAIRS: usize = 20;
pub const TOTAL_PROBES: usize = PROBE_PAIRS * 2;

const E1_PROBE_SALT: u64 = 0x6531_5f70_7262_3031;
const RELABEL_OFFSET: u8 = 73;

/// Teaching phrases for `Translator A` in `D239` swap runs (`D260`, `D261`).
pub const TEACH_PHRASES_A: [&str; CATEGORIES] = [
    "Look at the food!",
    "That is a wall.",
    "Watch out for the hazard!",
    "Here is empty.",
];

/// Probe query phrases for `Translator B` in `D239` swap runs (`D260`, `D261`).
pub const QUERY_FOOD_B: &str = "please go to the food";
pub const QUERY_EMPTY_B: &str = "now walk toward empty";

/// Behavioural directional word-orienting settings (`D260`, `D261`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Settings {
    /// Gain on 1-step contrastive word resonance `r_dir - mean_walkable_r` (`>= 0.0`).
    pub orient_gain: f64,
}

impl Settings {
    /// Candidate chosen on spent seeds `101-110` under `D261`/`D263`'s pre-registered rule.
    pub const PINNED: Self = Self { orient_gain: 1.0 };
}

/// Complete two-world evaluation parameters for card `#1736` (`D260`, `D261`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Life {
    pub concepts: concepts::Settings,
    pub words: words::Settings,
    pub gaze: gaze::Settings,
    pub e1: Settings,
    pub first: usize,
    pub new: usize,
}

impl Life {
    /// Frozen candidate life for card `#1736` (`D248`, `D253`, `D256`, `D261`).
    pub const PINNED: Self = Self {
        concepts: concepts::Settings::PINNED,
        words: words::Settings::PINNED,
        gaze: gaze::Settings::PINNED,
        e1: Settings::PINNED,
        first: FIRST_STEPS,
        new: NEW_STEPS,
    };
}

/// Errors from running or inspecting card `#1736`.
#[derive(Debug)]
pub enum E1Error {
    Sim(SimError),
    Concepts(concepts::Error),
    Talk(TalkError),
    ProbeToken(String),
}

impl fmt::Display for E1Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sim(e) => write!(f, "{e}"),
            Self::Concepts(e) => write!(f, "{e}"),
            Self::Talk(e) => write!(f, "{e}"),
            Self::ProbeToken(s) => write!(f, "probe translation failed: {s}"),
        }
    }
}

impl std::error::Error for E1Error {}

impl From<SimError> for E1Error {
    fn from(e: SimError) -> Self {
        Self::Sim(e)
    }
}

impl From<concepts::Error> for E1Error {
    fn from(e: concepts::Error) -> Self {
        Self::Concepts(e)
    }
}

impl From<TalkError> for E1Error {
    fn from(e: TalkError) -> Self {
        Self::Talk(e)
    }
}

/// Routing table for `CompanionMind`: keeps all 20 non-mentor default brain
/// routes active while cutting `Apprentice`'s legacy 4-`Cell`-kind `told`/`lexicon`
/// routes (`D147`, `D260`, `D261`).
pub fn companion_table() -> Table {
    Table::today()
        .without(Route::Word)
        .without(Route::WordToModel)
        .without(Route::ViewToWords)
        .without(Route::Meaning)
        .without(Route::ViewToConcepts)
        .without(Route::WordToConcepts)
        .without(Route::ConceptToOrient)
        .without(Route::MapToConcepts)
        .without(Route::ConceptToPlan)
        .without(Route::ConceptToSpeech)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QueuedSpeech {
    ByTarget { target: Target, word: Word },
    ByPos { at: Pos, word: Word },
}

/// Off-by-default concept-grounded companion mind (`D260`, `D261`).
///
/// Wraps `Learner` (routed via [`companion_table`] so `told`/`lexicon` stay empty)
/// alongside `#1193`/`#1735`'s `(Net, foveal Concepts, Words)` stack.
#[derive(Clone)]
pub struct CompanionMind {
    learner: Learner,
    net: Net,
    concepts: Concepts,
    words: Words,
    gaze: gaze::Settings,
    e1: Settings,
    step: u64,
    queued: Vec<QueuedSpeech>,
}

impl CompanionMind {
    pub fn new(seed: u64, life: Life) -> Result<Self, E1Error> {
        let learner = Setting {
            grounded: None,
            ..Setting::default()
        }
        .mind(seed)
        .routed(companion_table());
        let net = concepts::net(seed)?;
        let concepts = Concepts::new(life.concepts);
        let words = Words::new(life.words);
        Ok(Self {
            learner,
            net,
            concepts,
            words,
            gaze: life.gaze,
            e1: life.e1,
            step: 0,
            queued: Vec::new(),
        })
    }

    pub fn learner(&self) -> &Learner {
        &self.learner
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

    pub fn replace_perceptual_verbal(&mut self, net: Net, concepts: Concepts, words: Words) {
        self.net = net;
        self.concepts = concepts;
        self.words = words;
    }

    /// Delivers a [`Person`] utterance carrying an explicit [`Target`] (`D261`).
    ///
    /// `Target::Gaze` and `Target::Offset` teach `Words::step` (even on uniform
    /// `Empty` views where `gaze_index` returns `slot == 4`), whereas
    /// `Target::Here` is an unpointed comprehension query (zero `Words` mutation,
    /// 1-step contrastive directional pull).
    pub fn hear_target(&mut self, target: Target, said: Said) {
        self.queued.push(QueuedSpeech::ByTarget {
            target,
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
        if !outcome.slept {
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

    fn apply_orient_pull(&mut self, obs: &Observation, word: Word) {
        if self.e1.orient_gain <= 0.0 {
            return;
        }
        let mut r = [0.0; 4];
        let mut walkable = [false; 4];
        let mut count = 0usize;
        let mut sum = 0.0;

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
                r[i] = score;
                sum += score;
            }
        }
        if count == 0 {
            return;
        }
        let mean = sum / count as f64;
        let mut bonus = [0.0; 4];
        let mut non_zero = false;
        for ((slot, &is_walkable), &ri) in bonus.iter_mut().zip(&walkable).zip(&r) {
            if is_walkable {
                let b = self.e1.orient_gain * (ri - mean);
                *slot = b;
                if b != 0.0 {
                    non_zero = true;
                }
            }
        }
        if non_zero {
            self.learner.set_dir_bonus(bonus);
        }
    }
}

impl Agent for CompanionMind {
    fn act(&mut self, obs: &Observation) -> Action {
        let queued = std::mem::take(&mut self.queued);
        let mut teaching_words = Vec::new();
        let mut query_word = None;
        for item in queued {
            match item {
                QueuedSpeech::ByTarget {
                    target: Target::Here,
                    word,
                } => query_word = Some(word),
                QueuedSpeech::ByTarget {
                    target: Target::Gaze | Target::Offset { .. },
                    word,
                } => teaching_words.push(word),
                QueuedSpeech::ByPos { at, word } => {
                    if at == obs.offset {
                        query_word = Some(word);
                    } else {
                        teaching_words.push(word);
                    }
                }
            }
        }

        // Read directional comprehension BEFORE any concept/word update so
        // unpointed queries never self-teach onto pop-out gaze (`D260`, `D261`).
        if let Some(word) = query_word {
            self.apply_orient_pull(obs, word);
        }

        let (g_slot, _) = gaze_index(&obs.view);
        let g_delta = Observation::view_delta(g_slot);
        let x_fov = foveated_input(&obs.view, g_delta, self.gaze.focus, self.gaze.surround);
        let h_fov = self.net.hidden(&x_fov);
        let winner = self.concepts.win(&h_fov, self.step);
        let n_concepts = self.concepts.list().len();

        if teaching_words.is_empty() {
            self.words.step(winner, n_concepts, None);
        } else {
            for w in teaching_words {
                self.words.step(winner, n_concepts, Some(w));
            }
        }

        let action = self.learner.act(obs);
        self.step += 1;
        action
    }

    fn feel(&mut self, outcome: &Outcome) {
        self.learner.feel(outcome);
    }

    fn sense(&mut self, needs: Needs) {
        self.learner.sense(needs);
    }

    fn tended(&mut self) {
        self.learner.tended();
    }

    fn hear(&mut self, at: Pos, said: Said) {
        self.queued.push(QueuedSpeech::ByPos {
            at,
            word: said.word,
        });
    }

    fn place(&self) -> Option<usize> {
        self.learner.place()
    }

    fn new_world(&mut self) {
        self.learner.new_world();
    }
}

impl Mind for CompanionMind {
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

#[derive(Debug, Clone, Copy)]
struct ProbeGeom {
    view: [Cell; 9],
    d_food: Dir,
    d_empty: Dir,
    offset: Pos,
}

fn dir_slot(dir: Dir) -> usize {
    let (dx, dy) = dir.delta();
    ((dy + 1) * 3 + dx + 1) as usize
}

fn build_probe_geometries(seed: u64) -> Vec<ProbeGeom> {
    let mut pairs = Vec::with_capacity(12);
    for df in Dir::ALL {
        for de in Dir::ALL {
            if df != de {
                pairs.push((df, de));
            }
        }
    }
    let mut rng = Rng::new(seed ^ E1_PROBE_SALT);
    let mut chosen = Vec::with_capacity(PROBE_PAIRS);
    while chosen.len() < PROBE_PAIRS {
        let mut batch = pairs.clone();
        for i in (1..batch.len()).rev() {
            let j = rng.below(i + 1);
            batch.swap(i, j);
        }
        for p in batch {
            if chosen.len() < PROBE_PAIRS {
                chosen.push(p);
            }
        }
    }

    chosen
        .into_iter()
        .enumerate()
        .map(|(idx, (d_food, d_empty))| {
            let mut view = [Cell::Wall; 9];
            view[Observation::CENTER] = Cell::Empty;
            view[dir_slot(d_food)] = Cell::Food;
            view[dir_slot(d_empty)] = Cell::Empty;
            ProbeGeom {
                view,
                d_food,
                d_empty,
                offset: Pos {
                    x: 1_000 + (idx as i32) * 50,
                    y: 1_000,
                },
            }
        })
        .collect()
}

fn probe_action(base: &CompanionMind, geom: &ProbeGeom, word: Option<Word>) -> Action {
    let mut m = base.clone();
    m.new_world();
    if let Some(w) = word {
        m.hear_target(
            Target::Here,
            Said {
                voice: TEACHER_VOICE,
                word: w,
            },
        );
    }
    let obs = Observation {
        view: geom.view,
        energy: 80,
        offset: geom.offset,
        warmth: 0,
    };
    m.act(&obs)
}

#[derive(Debug, Clone)]
struct ProbeSummary {
    acc_total: f64,
    acc_food: f64,
    acc_empty: f64,
    food_actions: Vec<Action>,
    empty_actions: Vec<Action>,
}

fn score_probes(
    mind: &CompanionMind,
    geoms: &[ProbeGeom],
    w_food: Option<Word>,
    w_empty: Option<Word>,
) -> ProbeSummary {
    let mut food_hits = 0usize;
    let mut empty_hits = 0usize;
    let mut food_actions = Vec::with_capacity(geoms.len());
    let mut empty_actions = Vec::with_capacity(geoms.len());

    for g in geoms {
        let af = probe_action(mind, g, w_food);
        if af == Action::Move(g.d_food) {
            food_hits += 1;
        }
        food_actions.push(af);

        let ae = probe_action(mind, g, w_empty);
        if ae == Action::Move(g.d_empty) {
            empty_hits += 1;
        }
        empty_actions.push(ae);
    }

    let n = geoms.len().max(1) as f64;
    let acc_food = food_hits as f64 / n;
    let acc_empty = empty_hits as f64 / n;
    let acc_total = (food_hits + empty_hits) as f64 / (2.0 * n);
    ProbeSummary {
        acc_total,
        acc_food,
        acc_empty,
        food_actions,
        empty_actions,
    }
}

#[derive(Clone)]
struct UpbringingResult {
    mind: CompanionMind,
    frozen_w1: (Net, Concepts, Words),
    w1_utts: Vec<Option<Word>>,
    w2_utts: Vec<Option<Word>>,
    w1_cats: Vec<Option<usize>>,
    w2_cats: Vec<Option<usize>>,
    sleeps: u64,
    meals: u64,
}

fn run_scripted_upbringing(
    seed: u64,
    life: Life,
    vocab: [Word; CATEGORIES],
) -> Result<UpbringingResult, E1Error> {
    let mut sim1 = Sim::new(Config::default(), seed)?;
    let mut mind = CompanionMind::new(seed, life)?;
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

    let mut sim2 = Sim::new(Config::default(), seed.wrapping_add(10_000))?;
    mind.new_world();
    let mut w2_utts = Vec::with_capacity(life.new);
    let mut w2_cats = Vec::with_capacity(life.new);

    for _ in 0..life.new {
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

    Ok(UpbringingResult {
        mind,
        frozen_w1,
        w1_utts,
        w2_utts,
        w1_cats,
        w2_cats,
        sleeps,
        meals,
    })
}

fn run_person_upbringing(
    seed: u64,
    life: Life,
    person: &mut dyn Person,
) -> Result<(CompanionMind, (Net, Concepts, Words)), E1Error> {
    let mut sim1 = Sim::new(Config::default(), seed)?;
    let mut mind = CompanionMind::new(seed, life)?;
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

    let mut sim2 = Sim::new(Config::default(), seed.wrapping_add(10_000))?;
    mind.new_world();
    for s in 0..life.new {
        let obs = sim2.observe();
        for ev in person.before_step((life.first + s) as u64, &sim2, &obs)? {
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

    Ok((mind, frozen_w1))
}

fn run_plain_learner(seed: u64, first: usize, new: usize) -> Result<(Learner, u64, u64), E1Error> {
    let mut sim1 = Sim::new(Config::default(), seed)?;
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

    let mut sim2 = Sim::new(Config::default(), seed.wrapping_add(10_000))?;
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
) -> Result<bool, E1Error> {
    life.e1.orient_gain = 0.0;
    let mut sim1 = Sim::new(Config::default(), seed)?;
    let mut mind = CompanionMind::new(seed, life)?;
    mind.new_world();
    let mut sleeps = 0u64;
    let mut meals = 0u64;
    for _ in 0..life.first {
        let outcome = mind.step_sim(&mut sim1);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }
    let mut sim2 = Sim::new(Config::default(), seed.wrapping_add(10_000))?;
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
    for dy in -6..=6 {
        for dx in -6..=6 {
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
) -> Result<Word, E1Error> {
    let toks = translate_in(translator_b, prompt).map_err(TalkError::Translate)?;
    if toks.len() != 1 {
        return Err(E1Error::ProbeToken(format!(
            "expected 1 content token from {prompt:?}, got {toks:?}"
        )));
    }
    table
        .lookup(&toks[0])
        .ok_or_else(|| E1Error::ProbeToken(format!("token {:?} was never taught", toks[0])))
}

/// One seed's complete offline summary across M1-M5 (`D260`, `D261`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SeedRow {
    pub seed: u64,
    pub orient_gain: f64,
    pub concepts: usize,
    pub heard_words: usize,
    pub acc_honest: f64,
    pub acc_food: f64,
    pub acc_empty: f64,
    pub acc_random: f64,
    pub acc_swapped: f64,
    pub acc_swapped_leak: f64,
    pub frozen_honest: f64,
    pub frozen_random: f64,
    pub sleeps_e1: u64,
    pub sleeps_plain: u64,
    pub meals_e1: u64,
    pub meals_plain: u64,
    pub swapped_leak_ok: bool,
    pub grounded: bool,
    pub bit_identical: bool,
}

impl SeedRow {
    /// M1b paired behavioural step lift over `RandomPerson` control.
    pub fn lift_random(&self) -> f64 {
        self.acc_honest - self.acc_random
    }

    /// M3 paired World 1 -> World 2 frozen-link behavioural step lift.
    pub fn frozen_lift(&self) -> f64 {
        self.frozen_honest - self.frozen_random
    }

    /// M5a paired raw upbringing sleep difference `sleeps_e1 - sleeps_plain`.
    pub fn sleep_diff(&self) -> f64 {
        self.sleeps_e1 as f64 - self.sleeps_plain as f64
    }
}

/// Single-seed JSON inspection report written to `DIR/e1.json`.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub row: SeedRow,
    pub relabel_acc: f64,
    pub lesion_balanced_acc: f64,
    pub lesion_spared_food_acc: f64,
    pub lesion_spared_empty_acc: f64,
    pub unheard_acc: f64,
    pub scripted_leak_acc: f64,
}

const ZERO_LINK_CEILING: f64 = 0.65;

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

/// Evaluates one seed across M1-M5 using custom `translator_a` and `translator_b`
/// backends for the `D239` stateless swap mark (`D260`, `D261`).
pub fn inspect_with_translators(
    seed: u64,
    life: Life,
    translator_a: &dyn Translator,
    translator_b: &dyn Translator,
) -> Result<Report, E1Error> {
    let (vocab, unspoken) = draw_person_vocabulary(seed);
    let geoms = build_probe_geometries(seed);

    // 1. Honest ScriptedPerson upbringing (no LLM in loop, D145).
    let honest_run = run_scripted_upbringing(seed, life, vocab)?;
    let honest_scores = score_probes(
        &honest_run.mind,
        &geoms,
        Some(vocab[CAT_FOOD]),
        Some(vocab[CAT_EMPTY]),
    );

    // 2. Paired RandomPerson control on the exact same life (D145, D147).
    let mut random_person =
        RandomPerson::from_utterances(seed, honest_run.w1_utts.clone(), honest_run.w2_utts.clone());
    let (random_mind, random_frozen_w1) = run_person_upbringing(seed, life, &mut random_person)?;
    let random_scores = score_probes(
        &random_mind,
        &geoms,
        Some(vocab[CAT_FOOD]),
        Some(vocab[CAT_EMPTY]),
    );

    // 3. M3: World 1 -> World 2 frozen-link transfer (zero World 2 perceptual/word updates, D151).
    let mut frozen_honest_mind = honest_run.mind.clone();
    frozen_honest_mind.replace_perceptual_verbal(
        honest_run.frozen_w1.0.clone(),
        honest_run.frozen_w1.1.clone(),
        honest_run.frozen_w1.2.clone(),
    );
    let frozen_honest_scores = score_probes(
        &frozen_honest_mind,
        &geoms,
        Some(vocab[CAT_FOOD]),
        Some(vocab[CAT_EMPTY]),
    );

    let mut frozen_random_mind = random_mind.clone();
    frozen_random_mind.replace_perceptual_verbal(
        random_frozen_w1.0,
        random_frozen_w1.1,
        random_frozen_w1.2,
    );
    let frozen_random_scores = score_probes(
        &frozen_random_mind,
        &geoms,
        Some(vocab[CAT_FOOD]),
        Some(vocab[CAT_EMPTY]),
    );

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
    let swapped_mind = {
        let mut live_a =
            LivePerson::new(Cursor::new(script_a.into_bytes()), translator_a, &mut table);
        let (m, _) = run_person_upbringing(seed, life, &mut live_a)?;
        m
    };
    let swapped_food_w = resolve_swapped_word(translator_b, &table, QUERY_FOOD_B)?;
    let swapped_empty_w = resolve_swapped_word(translator_b, &table, QUERY_EMPTY_B)?;
    let swapped_scores = score_probes(
        &swapped_mind,
        &geoms,
        Some(swapped_food_w),
        Some(swapped_empty_w),
    );

    let swapped_silent_scores = score_probes(&swapped_mind, &geoms, None, None);
    let mut swapped_leak_mind = swapped_mind.clone();
    swapped_leak_mind.words_mut().zero_all();
    // Re-translate probe queries through Translator B with zeroed links still in place (`D239`, `D263`).
    let leak_food_w = resolve_swapped_word(translator_b, &table, QUERY_FOOD_B)?;
    let leak_empty_w = resolve_swapped_word(translator_b, &table, QUERY_EMPTY_B)?;
    let swapped_leak_scores = score_probes(
        &swapped_leak_mind,
        &geoms,
        Some(leak_food_w),
        Some(leak_empty_w),
    );
    let swapped_leak_ok = swapped_leak_scores.acc_total <= ZERO_LINK_CEILING
        && swapped_leak_scores.food_actions == swapped_silent_scores.food_actions
        && swapped_leak_scores.empty_actions == swapped_silent_scores.empty_actions;

    // 5. M4: Four D147 behavioural grounding checks (`D261`, `D263`).
    let silent_scores = score_probes(&honest_run.mind, &geoms, None, None);

    // M4.1 Relabel: bijective birth permutation of Word(u8).
    let relabeled_vocab = vocab.map(|w| Word(w.0.wrapping_add(RELABEL_OFFSET)));
    let relabel_run = run_scripted_upbringing(seed, life, relabeled_vocab)?;
    let relabel_scores = score_probes(
        &relabel_run.mind,
        &geoms,
        Some(relabeled_vocab[CAT_FOOD]),
        Some(relabeled_vocab[CAT_EMPTY]),
    );
    let relabel_ok = relabel_run.sleeps == honest_run.sleeps
        && relabel_run.meals == honest_run.meals
        && relabel_scores.acc_total.to_bits() == honest_scores.acc_total.to_bits()
        && relabel_scores.food_actions == honest_scores.food_actions
        && relabel_scores.empty_actions == honest_scores.empty_actions;

    // M4.2 Single-word lesion: direct weight + action bit-identity sparing (D147, D261, D263, D273).
    let mut food_lesioned = honest_run.mind.clone();
    food_lesioned.words_mut().zero_word(vocab[CAT_FOOD]);
    let food_weights_spared = non_lesioned_weights_spared(
        honest_run.mind.words(),
        food_lesioned.words(),
        vocab[CAT_FOOD],
    );
    let after_food_lesion = score_probes(
        &food_lesioned,
        &geoms,
        Some(vocab[CAT_FOOD]),
        Some(vocab[CAT_EMPTY]),
    );

    let mut empty_lesioned = honest_run.mind.clone();
    empty_lesioned.words_mut().zero_word(vocab[CAT_EMPTY]);
    let empty_weights_spared = non_lesioned_weights_spared(
        honest_run.mind.words(),
        empty_lesioned.words(),
        vocab[CAT_EMPTY],
    );
    let after_empty_lesion = score_probes(
        &empty_lesioned,
        &geoms,
        Some(vocab[CAT_FOOD]),
        Some(vocab[CAT_EMPTY]),
    );

    let lesion_balanced_acc = 0.5 * (after_food_lesion.acc_food + after_empty_lesion.acc_empty);
    let lesion_ok = food_weights_spared
        && empty_weights_spared
        && lesion_balanced_acc <= ZERO_LINK_CEILING
        && after_food_lesion.food_actions == silent_scores.food_actions
        && after_empty_lesion.empty_actions == silent_scores.empty_actions
        && after_food_lesion.empty_actions == honest_scores.empty_actions
        && after_empty_lesion.food_actions == honest_scores.food_actions
        && after_food_lesion.acc_empty.to_bits() == honest_scores.acc_empty.to_bits()
        && after_empty_lesion.acc_food.to_bits() == honest_scores.acc_food.to_bits();

    // M4.3 Unheard word: matches silent probe actions bit-for-bit & <= ZERO_LINK_CEILING.
    let unheard_scores = score_probes(&honest_run.mind, &geoms, Some(unspoken), Some(unspoken));
    let unheard_ok = !honest_run.mind.words().heard(unspoken)
        && unheard_scores.acc_total <= ZERO_LINK_CEILING
        && unheard_scores.food_actions == silent_scores.food_actions
        && unheard_scores.empty_actions == silent_scores.empty_actions;

    // M4.4 Scripted leak control: Words::zero_all() matches silent probe actions & <= ZERO_LINK_CEILING.
    let mut scripted_leak_mind = honest_run.mind.clone();
    scripted_leak_mind.words_mut().zero_all();
    let scripted_leak_scores = score_probes(
        &scripted_leak_mind,
        &geoms,
        Some(vocab[CAT_FOOD]),
        Some(vocab[CAT_EMPTY]),
    );
    let scripted_leak_ok = scripted_leak_scores.acc_total <= ZERO_LINK_CEILING
        && scripted_leak_scores.food_actions == silent_scores.food_actions
        && scripted_leak_scores.empty_actions == silent_scores.empty_actions;

    let grounded = relabel_ok && lesion_ok && unheard_ok && scripted_leak_ok;

    // 6. M5: Plain Learner baseline (sleeps guard + default-off bit-identity, D30).
    let (plain_learner, sleeps_plain, meals_plain) = run_plain_learner(seed, life.first, life.new)?;
    let bit_identical =
        check_default_off_bit_identity(seed, life, &plain_learner, sleeps_plain, meals_plain)?;

    let row = SeedRow {
        seed,
        orient_gain: life.e1.orient_gain,
        concepts: honest_run.mind.concepts().list().len(),
        heard_words: honest_run.mind.words().heard_order().len(),
        acc_honest: honest_scores.acc_total,
        acc_food: honest_scores.acc_food,
        acc_empty: honest_scores.acc_empty,
        acc_random: random_scores.acc_total,
        acc_swapped: swapped_scores.acc_total,
        acc_swapped_leak: swapped_leak_scores.acc_total,
        frozen_honest: frozen_honest_scores.acc_total,
        frozen_random: frozen_random_scores.acc_total,
        sleeps_e1: honest_run.sleeps,
        sleeps_plain,
        meals_e1: honest_run.meals,
        meals_plain,
        swapped_leak_ok,
        grounded,
        bit_identical,
    };

    Ok(Report {
        row,
        relabel_acc: relabel_scores.acc_total,
        lesion_balanced_acc,
        lesion_spared_food_acc: after_empty_lesion.acc_food,
        lesion_spared_empty_acc: after_food_lesion.acc_empty,
        unheard_acc: unheard_scores.acc_total,
        scripted_leak_acc: scripted_leak_scores.acc_total,
    })
}

/// Evaluates one seed with distinct stateless `LexicalTranslator` instances A and B.
pub fn inspect(seed: u64, life: Life) -> Result<Report, E1Error> {
    let translator_a = LexicalTranslator::with_template("there is {word}");
    let translator_b = LexicalTranslator::with_template("it is {word}");
    inspect_with_translators(seed, life, &translator_a, &translator_b)
}

/// Evaluates `seeds` in parallel across `available_parallelism()`, returning rows in `seeds` order.
pub fn evaluate_seeds(seeds: &[u64], life: Life) -> Result<Vec<SeedRow>, E1Error> {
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
    thread::scope(|s| -> Result<(), E1Error> {
        let mut handles = Vec::new();
        for chunk in seeds.chunks(chunk_size) {
            handles.push(s.spawn(move || -> Result<Vec<SeedRow>, E1Error> {
                let mut out = Vec::with_capacity(chunk.len());
                for &seed in chunk {
                    out.push(inspect(seed, life)?.row);
                }
                Ok(out)
            }));
        }
        for h in handles {
            let part = h.join().expect("e1 worker panicked")?;
            rows.extend(part);
        }
        Ok(())
    })?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn companion_table_carries_the_twenty_non_language_core_routes() {
        let t = companion_table();
        for r in Route::ALL {
            let is_language = matches!(
                r,
                Route::Word
                    | Route::WordToModel
                    | Route::ViewToWords
                    | Route::Meaning
                    | Route::ViewToConcepts
                    | Route::WordToConcepts
                    | Route::ConceptToOrient
                    | Route::MapToConcepts
                    | Route::ConceptToPlan
                    | Route::ConceptToSpeech
                    | Route::RewardToLanguage
            );
            assert_eq!(t.carries(r), !is_language, "{r:?}");
        }
    }

    #[test]
    fn short_e1_life_passes_comprehension_swap_grounding_and_bit_identity() {
        let life = Life {
            first: 800,
            new: 300,
            ..Life::PINNED
        };
        let report = inspect(101, life).expect("short e1 run");
        assert!(
            report.row.acc_honest >= 0.85,
            "expected honest E1 comprehension >= 0.85, got {}",
            report.row.acc_honest
        );
        assert!(
            report.row.acc_swapped >= 0.85,
            "expected D239 swapped E1 comprehension >= 0.85, got {}",
            report.row.acc_swapped
        );
        assert!(report.row.swapped_leak_ok, "swapped zero_all leak failed");
        assert!(report.row.grounded, "D147 behavioural grounding failed");
        assert!(
            report.row.bit_identical,
            "D30 default-off bit-identity failed"
        );
        assert_eq!(report.row.sleeps_e1, report.row.sleeps_plain);
    }

    #[test]
    fn m4_lesion_sparing_checks_direct_weight_bits_without_collateral_mutation() {
        let mut before = Words::new(words::Settings::PINNED);
        before.step(0, 3, Some(Word(10)));
        before.step(1, 3, Some(Word(20)));
        before.step(2, 3, Some(Word(30)));

        let mut after = before.clone();
        after.zero_word(Word(10));
        assert!(non_lesioned_weights_spared(&before, &after, Word(10)));
        assert!(!non_lesioned_weights_spared(&before, &before, Word(10)));

        let mut collateral = after.clone();
        collateral.zero_word(Word(20));
        assert!(!non_lesioned_weights_spared(&before, &collateral, Word(10)));
    }
}
