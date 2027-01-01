//! The apprentice chooses its own actions (phase 2 onward).
//!
//! Everything it acts on is learned from its own experience:
//! - **where things are**: the phase 1 predictive-coding world model;
//! - **what things are worth** (valence): the energy change it felt after
//!   entering or eating each kind of square, by a delta rule;
//! - **how fast its world changes** (volatility): the error it finds on
//!   revisiting a square, per step it was away, by a delta rule.
//!
//! Each step it scores every action by its homeostatic drive (hunger weighs
//! food) plus a curiosity bonus (squares it is unsure of, or has not looked at
//! for a while, in a world it has learned is volatile), planned over the
//! believed map. No gradients, no ML library: delta rules and a shortest-path
//! search.
//!
//! A mentor may say a word about a square ([`Apprentice::hear`]). Words start
//! with no meaning. When a square it was told about comes into view, the
//! apprentice moves that word's meaning (a belief over kinds of square)
//! toward what it sees, by a delta rule. Told words never enter the world
//! model: while planning, a told square only gains the food its word means.
//! So a mentor that names what the apprentice is looking at teaches it words,
//! and a mentor whose words keep proving wrong is ignored.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::agent::Agent;
use crate::body::{Action, Needs, Observation, Said, Word};
use crate::caregiver::CRIES;
use crate::concepts::{self, Concepts};
use crate::curiosity::{Curiosity, Progression};
use crate::e1;
use crate::e2;
use crate::e3::{self, foveated_belief_input};
use crate::gaze::{self, foveated_input, gaze_index};
use crate::heat::{Heat, Warmth};
use crate::hippo::Hippo;
use crate::model::{Belief, KINDS, PredictiveCoding, Rates, WorldModel, error, kind, one_hot};
use crate::mushroom::{Graft, Teach, Wired, Wiring};
use crate::network::Net;
use crate::neuromod::{Neuromod, Sensitivity, Signals, learn};
use crate::physics::{SQUARES, input as physics_input, target as physics_target};
use crate::rng::Rng;
use crate::routing::{Region, Route, Table};
use crate::sim::{Event, Outcome};
use crate::staging::Stages;
use crate::talk::Target;
use crate::words::{self, Words};
use crate::world::{Cell, Dir, Pos};

/// An agent that also learns a world model, and lets experiments look at
/// it. Control goes through [`Agent`]; this is only the window inside.
pub trait Mind: Agent {
    /// Surprise at the last observation.
    fn surprise(&self) -> f64;
    /// Most likely kind at `at` (relative to the wake square); `None` if unseen.
    fn believes(&self, at: Pos) -> Option<Cell>;
    /// Which of its own maps it is using; `None` if it keeps only one.
    fn map_in_use(&self) -> Option<usize> {
        None
    }
}

/// A fixed policy with a world model watching: the comparison for phase 2.
pub struct Watched<A> {
    agent: A,
    model: PredictiveCoding,
    surprise: f64,
}

impl<A: Agent> Watched<A> {
    pub fn new(agent: A, rates: Rates) -> Self {
        Self {
            agent,
            model: PredictiveCoding::new(rates),
            surprise: 0.0,
        }
    }
}

impl<A: Agent> Agent for Watched<A> {
    fn act(&mut self, obs: &Observation) -> Action {
        self.surprise = self.model.observe(obs);
        self.agent.act(obs)
    }

    fn feel(&mut self, outcome: &Outcome) {
        self.agent.feel(outcome);
    }

    fn hear(&mut self, at: Pos, said: Said) {
        self.agent.hear(at, said);
    }

    fn place(&self) -> Option<usize> {
        self.agent.place()
    }

    fn new_world(&mut self) {
        self.agent.new_world();
    }
}

impl<A: Agent> Mind for Watched<A> {
    fn surprise(&self) -> f64 {
        self.surprise
    }

    fn believes(&self, at: Pos) -> Option<Cell> {
        self.model.believes(at)
    }
}

/// How the apprentice weighs what it wants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drives {
    /// Energy it tries to stay at; hunger grows below it.
    pub setpoint: f64,
    /// Weight of curiosity against food. Zero gives a drive-only apprentice.
    pub curiosity: f64,
    /// Value kept per step of distance to a goal.
    pub discount: f64,
    /// Furthest a plan reaches, in steps.
    pub horizon: u32,
    /// Delta-rule rate for valence.
    pub learning: f64,
    /// Delta-rule rate for volatility: slow, since changes are rare.
    pub vigilance: f64,
    /// Energy units per unit of utility.
    pub scale: f64,
    /// Energy it expects from eating a kind of square it has never tried.
    pub optimism: f64,
    /// Least rate at which a square's staleness grows per step unseen,
    /// whatever volatility it has learned: a square unseen for 1/revisit
    /// steps pulls like one never seen. Zero leaves it to volatility. The
    /// default, 1/128, was judged in docs/revisit.
    pub revisit: f64,
    /// How the broadcast signals gate its learning (docs/neuromod-routes);
    /// `None` learns at the plain rate. Default [`Modulation::TUNED`] (D82).
    pub modulation: Option<Modulation>,
}

/// How strongly each learner's rate follows the broadcast signals
/// (docs/neuromod-routes, D76). Reward's sensitivity should stay 0: it is
/// already each learner's learning signal.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Modulation {
    /// Valence: alarm and stress.
    pub valence: Sensitivity,
    /// Cry worth: bonding and stress.
    pub cry: Sensitivity,
}

impl Modulation {
    /// The judged setting (D81, on by default per D82): valence hears
    /// alarm 1.0 and stress 0.25; cry worth is unmodulated.
    pub const TUNED: Modulation = Modulation {
        valence: Sensitivity {
            reward: 0.0,
            alarm: 1.0,
            bonding: 0.0,
            stress: 0.25,
        },
        cry: Sensitivity {
            reward: 0.0,
            alarm: 0.0,
            bonding: 0.0,
            stress: 0.0,
        },
    };
}

impl Default for Drives {
    fn default() -> Self {
        Self {
            setpoint: 80.0,
            curiosity: 0.5,
            discount: 0.97,
            horizon: 20,
            learning: 0.2,
            vigilance: 0.01,
            scale: 25.0,
            optimism: 25.0,
            revisit: 1.0 / 128.0,
            modulation: Some(Modulation::TUNED),
        }
    }
}

/// Learned energy change per kind of square.
#[derive(Debug, Clone, PartialEq)]
struct Valence {
    enter: Belief,
    eat: Belief,
    rest: f64,
}

impl Valence {
    /// Neutral about moving and resting; optimistic about eating, so it
    /// tries to eat each kind of square until it learns which ones feed it.
    fn new(optimism: f64) -> Self {
        Self {
            enter: [0.0; KINDS],
            eat: [optimism; KINDS],
            rest: 0.0,
        }
    }
}

/// What it tried last, to credit the energy change it then feels.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Tried {
    Enter(usize),
    Eat(usize),
    Rest,
    Cry(u8),
    Say(Word),
}

/// The innate cry and what it learns of it (docs/caregiver, D52).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CryDrive {
    /// Innate pull to cry, per unit of loudness, in utility units. The
    /// same whether or not anyone answers.
    pub urge: f64,
    /// Share of a cry's eligibility trace left after each step.
    pub keep: f64,
    /// Energy-equivalent worth of each unit of discomfort relieved.
    pub comfort: f64,
}

impl Default for CryDrive {
    fn default() -> Self {
        Self {
            urge: 0.5,
            keep: 0.9,
            comfort: 10.0,
        }
    }
}

/// An apprentice that can cry: its body's needs and the learned worth of
/// each cry variant.
#[derive(Debug, Clone, PartialEq)]
struct Crier {
    drive: CryDrive,
    /// Needs when it last acted, and now.
    before: Needs,
    now: Needs,
    /// Learned worth of each variant, in energy units; 0 at birth.
    worth: [f64; CRIES as usize],
    /// Eligibility trace of each variant.
    traces: [f64; CRIES as usize],
}

impl Crier {
    fn new(drive: CryDrive) -> Self {
        Self {
            drive,
            before: Needs::default(),
            now: Needs::default(),
            worth: [0.0; CRIES as usize],
            traces: [0.0; CRIES as usize],
        }
    }

    /// Discomfort relieved since it acted, in energy units.
    fn relief(&self) -> f64 {
        self.drive.comfort * (self.before.discomfort - self.now.discomfort)
    }

    /// Credits `reward` to each variant along its trace, after `tried`, at
    /// `rate × gain`.
    fn learn(&mut self, tried: Tried, reward: f64, rate: f64, gain: f64) {
        for (v, (worth, trace)) in self.worth.iter_mut().zip(&mut self.traces).enumerate() {
            *trace *= self.drive.keep;
            if tried == Tried::Cry(v as u8) {
                *trace = 1.0;
            }
            learn(worth, rate, gain, -reward, *trace);
        }
    }
}

/// Salted RNG seed offset for [`Grounded`]'s physics [`Net`] so enabling
/// grounded language never consumes [`Apprentice`]'s tie-break RNG (`D51`, `D276`).
pub const GROUNDED_NET_SALT: u64 = 0x6772_6e64_5f6e_6574;

/// Salted RNG seed offset for E2 tie-breaking over `heard_order` (`D280`, `D287`).
pub const GROUNDED_SPEECH_SALT: u64 = 0x6772_6e64_5f73_6179;

/// Salted RNG seed offset for optional spontaneous E2 speaking turns (`D280`, `D287`).
pub const GROUNDED_SPONTANEOUS_SALT: u64 = 0x6772_6e64_5f73_706e;

const GROUNDED_GOAL_FLOOR: f64 = 0.05;

/// Grounded language, map-imagery, and E2 speech-production settings (`docs/routing`, `D276`, `D287`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundedSettings {
    pub concepts: concepts::Settings,
    pub words: words::Settings,
    pub gaze: gaze::Settings,
    pub e1: e1::Settings,
    pub e3: e3::Settings,
    pub e2: e2::Settings,
}

impl GroundedSettings {
    /// Pinned Milestone `MC` default settings (`D248`, `D253`, `D256`, `D263`, `D265`, `D276`, `D278`,
    /// with E2 `spontaneous_rate = 0.0` off by default per `D280`, `D287`).
    pub const PINNED: Self = Self {
        concepts: concepts::Settings::PINNED,
        words: words::Settings::PINNED,
        gaze: gaze::Settings::PINNED,
        e1: e1::Settings::PINNED,
        e3: e3::Settings::PINNED,
        e2: e2::Settings::OFF,
    };
}

impl Default for GroundedSettings {
    fn default() -> Self {
        Self::PINNED
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroundedSpeech {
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

/// Off-by-default grounded `(Net, foveal Concepts, Words)` occupant inside
/// [`Apprentice`], communicating only through routes 25–29 (`D276`).
#[derive(Debug, Clone, PartialEq)]
pub struct Grounded {
    seed: u64,
    settings: GroundedSettings,
    net: Net,
    concepts: Concepts,
    words: Words,
    step: u64,
    queued: Vec<GroundedSpeech>,
    active_goal: Option<(Word, f64)>,
    last_gaze_concept: Option<(usize, usize)>,
    pending_obs: Option<(Observation, Action)>,
    ready_transition: Option<(Observation, Action, f64)>,
    prompted_say: bool,
    speech_turns: u64,
    spontaneous_rng: Rng,
    freeze_verbal: bool,
}

impl Grounded {
    pub fn new(seed: u64, settings: GroundedSettings) -> Self {
        let net = concepts::net(seed ^ GROUNDED_NET_SALT)
            .expect("grounded 42-32-37 physics net dimensions are valid");
        Self {
            seed,
            settings,
            net,
            concepts: Concepts::new(settings.concepts),
            words: Words::new(settings.words),
            step: 0,
            queued: Vec::new(),
            active_goal: None,
            last_gaze_concept: None,
            pending_obs: None,
            ready_transition: None,
            prompted_say: false,
            speech_turns: 0,
            spontaneous_rng: Rng::new(seed ^ GROUNDED_SPONTANEOUS_SALT),
            freeze_verbal: false,
        }
    }

    pub fn settings(&self) -> GroundedSettings {
        self.settings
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

    pub fn last_gaze_concept(&self) -> Option<(usize, usize)> {
        self.last_gaze_concept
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
}

/// The learner: acts on its own learned model, valence and volatility.
/// Phase 2 and 3 use [`PredictiveCoding`]; phase 4 a [`crate::memory::Memory`].
#[derive(Clone)]
pub struct Apprentice<M = PredictiveCoding> {
    model: M,
    drives: Drives,
    rng: Rng,
    valence: Valence,
    volatility: f64,
    last_seen: HashMap<Pos, u64>,
    t: u64,
    /// What it tried last, its energy before, and where it stood.
    pending: Option<(Tried, f64, Pos)>,
    surprise: f64,
    /// Squares a mentor said something about, not yet checked.
    told: HashMap<Pos, Word>,
    /// What each word has turned out to mean.
    lexicon: HashMap<Word, Belief>,
    /// The square whose value made its last move the best one.
    goal: Option<Pos>,
    /// Broadcast signals, computed every step; no learner reads them yet
    /// (docs/neuromod).
    neuromod: Neuromod,
    /// Its cry, if it can cry; `None` everywhere but the caregiver harness.
    crier: Option<Crier>,
    /// Which routes between regions carry (docs/routing); `None`, the
    /// default, carries every route.
    table: Option<Table>,
    /// Staged waking (docs/staging, D85): which regions are awake yet;
    /// `None`, the default, has every region awake.
    stages: Option<Stages>,
    /// The mushroom region (docs/routing § Mushroom route, D86);
    /// [`Graft::FELT`] by default (D94), `None` without one.
    mushroom: Option<Wired>,
    /// Curiosity as learning progress (docs/curiosity, D165); `None`, the
    /// default, keeps the entropy-plus-staleness novelty.
    curious: Option<Progression>,
    /// The clone learner watching the view (docs/hippo, D176); `None`, the
    /// default, adds nothing.
    hippo: Option<Hippo>,
    /// The warmth learner (docs/fire, Q44); `None`, the default, ignores
    /// the warmth sense. Not on a route yet.
    heat: Option<Heat>,
    /// Transient 1-step directional word pull (docs/e1, D260, D261); `None`
    /// by default, consumed on the next `choose` with zero arithmetic when `None`.
    pub(crate) tasks: crate::e4::State,
    dir_bonus: Option<[f64; 4]>,
    /// Transient 1-step per-square map utility bonus (docs/e3, D262, D265); `None`
    /// by default, consumed after `plan` in `choose` with zero arithmetic when `None`.
    map_bonus: Option<HashMap<Pos, f64>>,
    /// Transient 1-step speech production option `(word, say_urge)` (docs/e2, D280, D287);
    /// `None` by default, pushed onto `options` in `choose` only when `Some`.
    say_option: Option<(Word, f64)>,
    /// Grounded language and map-imagery stack (docs/routing, D276, on by
    /// default per D278); `None` without one ([`Self::without_grounded`]).
    grounded: Option<Grounded>,
}

/// Meaning of a word on its first check, before what was seen is learned.
const UNIFORM: Belief = [1.0 / KINDS as f64; KINDS];

impl Apprentice {
    /// An apprentice with the phase 1 world model and no memory.
    pub fn new(drives: Drives, rates: Rates, seed: u64) -> Self {
        Self::with_model(drives, PredictiveCoding::new(rates), seed)
    }
}

impl<M: WorldModel> Apprentice<M> {
    /// An apprentice that learns its world with `model`.
    pub fn with_model(drives: Drives, model: M, seed: u64) -> Self {
        Self {
            model,
            drives,
            rng: Rng::new(seed),
            valence: Valence::new(drives.optimism),
            volatility: 0.0,
            last_seen: HashMap::new(),
            t: 0,
            pending: None,
            surprise: 0.0,
            told: HashMap::new(),
            lexicon: HashMap::new(),
            goal: None,
            neuromod: Neuromod::new(),
            crier: None,
            table: None,
            stages: None,
            mushroom: Some(Wired::new(Graft::FELT.wiring(seed))),
            curious: None,
            hippo: None,
            heat: None,
            tasks: Default::default(),
            dir_bonus: None,
            map_bonus: None,
            say_option: None,
            grounded: Some(Grounded::new(seed, GroundedSettings::PINNED)),
        }
    }

    /// Wipes its own learned values, as at birth: valence, volatility,
    /// when it last saw each square, words heard and their meanings, and the
    /// mushroom region. Which stages are awake is development, not a value:
    /// it stays. The same as [`Self::forget_own_values`] then
    /// [`Self::forget_mushroom`].
    pub fn forget_values(&mut self) {
        self.forget_own_values();
        self.forget_mushroom();
    }

    /// Wipes its own learned values except the mushroom, as at birth:
    /// valence, volatility, when it last saw each square, surprise, words
    /// heard and their meanings, neuromod levels, curiosity, the crier and
    /// warmth (docs/transfer, arm V).
    pub fn forget_own_values(&mut self) {
        self.tasks.clear();
        self.valence = Valence::new(self.drives.optimism);
        self.volatility = 0.0;
        self.last_seen.clear();
        self.pending = None;
        self.goal = None;
        self.dir_bonus = None;
        self.map_bonus = None;
        self.say_option = None;
        self.surprise = 0.0;
        self.told.clear();
        self.lexicon.clear();
        self.neuromod = Neuromod::new();
        if let Some(c) = &mut self.curious {
            c.clear();
        }
        if let Some(c) = &mut self.crier {
            *c = Crier::new(c.drive);
        }
        if let Some(h) = &mut self.heat {
            h.clear();
        }
    }

    /// Wipes what the mushroom region learned, rewired as at birth; nothing
    /// if it has none (docs/transfer, arm U).
    pub fn forget_mushroom(&mut self) {
        if let Some(m) = &mut self.mushroom {
            *m = Wired::new(m.wiring);
        }
    }

    /// Wipes what the clone learner in the hippocampus learned, as at birth;
    /// nothing if it has none.
    pub fn forget_hippo(&mut self) {
        if let Some(h) = &mut self.hippo {
            h.clear();
        }
    }

    /// Wipes what the grounded `(Net, Concepts, Words)` occupant learned,
    /// re-initialised as at birth; nothing if it has none (`D245`, `D276`).
    pub fn forget_grounded(&mut self) {
        self.tasks.clear();
        if let Some(g) = &mut self.grounded {
            *g = Grounded::new(g.seed, g.settings);
        }
    }

    /// The same apprentice with the grounded `(Net, Concepts, Words)` stack
    /// configured to `settings` (docs/routing, D276, on by default at
    /// [`GroundedSettings::PINNED`] per D278). Uses `seed ^ GROUNDED_NET_SALT`
    /// so `Apprentice`'s RNG stream is untouched (`D51`).
    pub fn grounded(mut self, seed: u64, settings: GroundedSettings) -> Self {
        if self
            .grounded
            .as_ref()
            .is_none_or(|g| g.seed != seed || g.settings != settings)
        {
            self.grounded = Some(Grounded::new(seed, settings));
        }
        self
    }

    /// The same apprentice with no grounded language/map-imagery occupant:
    /// plain / legacy baselines name it explicitly (`D278`).
    pub fn without_grounded(mut self) -> Self {
        self.grounded = None;
        self
    }

    /// Its grounded language and map-imagery occupant; `None` by default.
    pub fn grounded_state(&self) -> Option<&Grounded> {
        self.grounded.as_ref()
    }

    /// Mutable access to its grounded occupant (for `D147` lesion checks).
    pub fn grounded_mut(&mut self) -> Option<&mut Grounded> {
        self.grounded.as_mut()
    }

    /// Delivers a speaker utterance with an explicit [`Target`] along
    /// [`Route::WordToConcepts`] (`D261`, `D276`); ignored when `grounded` is
    /// `None` or [`Route::WordToConcepts`] does not carry.
    pub fn hear_target(&mut self, target: Target, said: Said) {
        if !self.carries(Route::WordToConcepts) {
            return;
        }
        if let Some(g) = &mut self.grounded {
            g.queued.push(GroundedSpeech::ByTarget {
                target,
                voice: said.voice.0,
                word: said.word,
            });
        }
    }

    /// The same apprentice, able to cry (docs/caregiver).
    pub fn crying(mut self, drive: CryDrive) -> Self {
        self.crier = Some(Crier::new(drive));
        self
    }

    /// The same apprentice, its regions talking only through `table`
    /// (docs/routing).
    pub fn routed(mut self, table: Table) -> Self {
        self.table = Some(table);
        self
    }

    /// Sets a transient 1-step directional bonus over [`Dir::ALL`] for the
    /// next action choice only (docs/e1, D260, D261); cleared when `choose` runs.
    pub fn set_dir_bonus(&mut self, bonus: [f64; 4]) {
        self.dir_bonus = Some(bonus);
    }

    /// Sets a transient 1-step map-square utility bonus for the next `plan`
    /// call only (docs/e3, D262, D265); cleared immediately after `plan` runs.
    pub fn set_map_bonus(&mut self, bonuses: HashMap<Pos, f64>) {
        self.map_bonus = Some(bonuses);
    }

    /// Arms a 1-step E2 speaking turn along [`Route::ConceptToSpeech`] (`D280`, `D287`);
    /// ignored when `grounded` is `None` or [`Route::ConceptToSpeech`] does not carry.
    pub fn prompt_say(&mut self) {
        if !self.carries(Route::ConceptToSpeech) {
            return;
        }
        if let Some(g) = &mut self.grounded {
            g.prompted_say = true;
        }
    }

    /// Sets [`Grounded`]'s speaking-turn salt counter (used by offline cloned probes, `D287`).
    pub fn set_speech_turn(&mut self, turns: u64) {
        if let Some(g) = &mut self.grounded {
            g.speech_turns = turns;
        }
    }

    /// Sets a transient 1-step speech option `(word, urge)` for the next `choose`
    /// call only (used by companion `E3Mind::prompt_say`, `D287`).
    pub fn set_say_option(&mut self, word: Word, urge: f64) {
        self.say_option = Some((word, urge));
    }

    /// The same apprentice, its regions waking by `stages` (docs/staging,
    /// D85): a sleeping stage's routes carry nothing. Without a table it is
    /// gated from [`Table::today`].
    pub fn staged(mut self, stages: Stages) -> Self {
        self.stages = Some(stages);
        self
    }

    /// The same apprentice whose curiosity is learning progress (docs/
    /// curiosity, D165): its novelty is progress in the target's block,
    /// scaled by `1 - hunger`, plus staleness. Fails on a bad setting.
    pub fn curious(mut self, set: Curiosity) -> Result<Self, String> {
        self.curious = Some(Progression::new(set)?);
        Ok(self)
    }

    /// The same apprentice with the clone learner in its hippocampus,
    /// watching (docs/hippo, D176): it scores its next-view forecast beside
    /// the map's and changes no behaviour.
    pub fn hippocampus(mut self, hippo: Hippo) -> Self {
        self.hippo = Some(hippo);
        self
    }

    /// The same apprentice learning what warmth is worth (docs/fire, Q44):
    /// entering and resting valued by the warmth last felt there. Off by
    /// default. Without fire warmth is always 0, but it still learns at
    /// level 0, so a warm apprentice is not a plain one there.
    pub fn warm(mut self, set: Warmth) -> Self {
        self.heat = Some(Heat::new(set));
        self
    }

    /// Its warmth learner; `None` if it has none.
    pub fn heat(&self) -> Option<&Heat> {
        self.heat.as_ref()
    }

    /// Its hippocampus occupant; `None` if it has none.
    pub fn hippo(&self) -> Option<&Hippo> {
        self.hippo.as_ref()
    }

    /// Its learning progress so far; `None` if not curious.
    pub fn progression(&self) -> Option<&Progression> {
        self.curious.as_ref()
    }

    /// The same apprentice with a mushroom region wired by `wiring`
    /// (docs/routing § Mushroom route, D86). Without a table its routes
    /// carry; [`Table::today`] does not list them.
    pub fn mushroom(mut self, wiring: Wiring) -> Self {
        self.mushroom = Some(Wired::new(wiring));
        self
    }

    /// The same apprentice with no mushroom region: today's path before
    /// D94, which plain baselines name explicitly.
    pub fn without_mushroom(mut self) -> Self {
        self.mushroom = None;
        self
    }

    /// Its mushroom region; `None` if it has none.
    pub fn wired(&self) -> Option<&Wired> {
        self.mushroom.as_ref()
    }

    /// Its staged waking so far; `None` if not staged.
    pub fn stages(&self) -> Option<&Stages> {
        self.stages.as_ref()
    }

    /// Learning-rate gain from the signals now, along `route` with
    /// `pick`'s sensitivity; exactly 1.0 without modulation or if the
    /// route does not carry. Never below 0 (D76).
    fn gain(&self, route: Route, pick: fn(&Modulation) -> Sensitivity) -> f64 {
        match self.drives.modulation {
            Some(m) if self.carries(route) => self.neuromod.signals().gain(&pick(&m)).max(0.0),
            _ => 1.0,
        }
    }

    /// The table its regions talk through now: `table` (or, if staged,
    /// [`Table::today`]) with every sleeping stage asleep; `None` carries
    /// every route.
    fn table(&self) -> Option<Table> {
        match &self.stages {
            None => self.table,
            Some(s) => Some(s.gate(self.table.unwrap_or_else(Table::today))),
        }
    }

    /// Whether `route` carries; without an explicit table, [`Table::today`]
    /// governs so unrouted `Apprentice` matches `Table::today()` (`D76`, `D278`).
    pub(crate) fn carries(&self, route: Route) -> bool {
        self.table().unwrap_or_else(Table::today).carries(route)
    }

    /// Whether `region` is awake; every region is without a table or stages.
    fn is_awake(&self, region: Region) -> bool {
        self.table().is_none_or(|t| t.is_awake(region))
    }

    /// The model's forecast at `at` sent along `route`, or no knowledge
    /// (uniform) if the route does not carry.
    fn forecast(&self, route: Route, at: Pos) -> Belief {
        if self.carries(route) {
            self.model.predict(at)
        } else {
            UNIFORM
        }
    }

    /// Learned worth of each cry variant; empty if it cannot cry.
    pub fn cry_worth(&self) -> Vec<f64> {
        self.crier.as_ref().map_or(vec![], |c| c.worth.to_vec())
    }

    /// The four broadcast signals now (docs/neuromod).
    pub fn signals(&self) -> Signals {
        self.neuromod.signals()
    }

    /// The square its last move headed for: the planner's best square
    /// through that first step. `None` after eating or resting, or a move
    /// with no plan.
    pub fn goal(&self) -> Option<Pos> {
        self.goal
    }

    /// Its model, to change from outside (for experiments that wipe it).
    pub fn model_mut(&mut self) -> &mut M {
        &mut self.model
    }

    /// What `word` has turned out to mean; `None` if never checked.
    pub fn meaning(&self, word: Word) -> Option<Belief> {
        self.lexicon.get(&word).copied()
    }

    /// Checks told squares now in view, learning what their words mean.
    fn check_told(&mut self, obs: &Observation) {
        let rate = self.drives.learning;
        for (i, &sensed) in obs.view.iter().enumerate() {
            let (dx, dy) = Observation::view_delta(i);
            let Some(word) = self.told.remove(&obs.offset.shift(dx, dy)) else {
                continue;
            };
            let meaning = self.lexicon.entry(word).or_insert(UNIFORM);
            let target = one_hot(sensed);
            for k in 0..KINDS {
                meaning[k] += rate * (target[k] - meaning[k]);
            }
        }
    }

    /// Its world model.
    pub fn model(&self) -> &M {
        &self.model
    }

    /// Its drives, to turn a dial mid-life (docs/dials).
    pub fn drives_mut(&mut self) -> &mut Drives {
        &mut self.drives
    }

    /// Learned error per step away from a square.
    pub fn volatility(&self) -> f64 {
        self.volatility
    }

    /// Learns how stale beliefs go wrong, from the squares now in view.
    fn learn_volatility(&mut self, obs: &Observation) {
        for (i, &sensed) in obs.view.iter().enumerate() {
            let (dx, dy) = Observation::view_delta(i);
            let at = obs.offset.shift(dx, dy);
            // Only squares coming back into view: one that never left it
            // says nothing about how fast an unwatched world changes.
            let away = self.last_seen.get(&at).map_or(0, |&last| self.t - last);
            // A sleeping prefrontal learns nothing (D85); a cut route 2
            // alone still teaches it, from a uniform forecast.
            if away > 1 && self.is_awake(Region::Prefrontal) {
                let forecast = self.forecast(Route::ForecastToVolatility, at);
                let rate = error(&forecast, sensed) / away as f64;
                self.volatility += self.drives.vigilance * (rate - self.volatility);
            }
            self.last_seen.insert(at, self.t);
        }
    }

    fn hunger(&self, energy: u32) -> f64 {
        if !self.carries(Route::Hunger) {
            return 0.0;
        }
        ((self.drives.setpoint - f64::from(energy)) / self.drives.setpoint).clamp(0.0, 1.0)
    }

    /// How much there is to learn by looking at `at`. With learning
    /// progress on, the entropy term gives way to progress in `at`'s block,
    /// which hunger switches off (D165); staleness stays.
    fn novelty(&self, at: Pos, hunger: f64) -> f64 {
        let unsure = match &self.curious {
            Some(c) => c.gated_bonus(at, hunger),
            None => {
                let b = self.forecast(Route::ForecastToPlan, at);
                1.0 - b.iter().map(|p| p * p).sum::<f64>()
            }
        };
        let stale = match self.last_seen.get(&at) {
            Some(&last) => {
                let rate = self.volatility.max(self.drives.revisit);
                (rate * (self.t - last) as f64).min(1.0)
            }
            None => 1.0,
        };
        unsure + stale
    }

    /// Expected energy gained by eating at a square believed to be `b`.
    fn food(&self, b: &Belief) -> f64 {
        (0..KINDS)
            .map(|k| b[k] * self.valence.eat[k].max(0.0))
            .sum()
    }

    /// Expected energy lost by stepping onto a square believed to be `b`,
    /// beyond what resting would have cost anyway.
    fn toll(&self, b: &Belief) -> f64 {
        let rest = self.valence.rest;
        (0..KINDS)
            .map(|k| b[k] * (rest - self.valence.enter[k]).max(0.0))
            .sum()
    }

    fn utility(&self, at: Pos, hunger: f64) -> f64 {
        let b = self.forecast(Route::ForecastToPlan, at);
        let mut food = self.food(&b);
        let told = self.told.get(&at).and_then(|&w| self.meaning(w));
        if let Some(meaning) = told.filter(|_| self.carries(Route::Meaning)) {
            food += self.food(&meaning);
        }
        let base =
            hunger * food / self.drives.scale + self.drives.curiosity * self.novelty(at, hunger);
        match &self.map_bonus {
            Some(bonuses) => match bonuses.get(&at) {
                Some(&u) => base + u,
                None => base,
            },
            None => base,
        }
    }

    /// Best discounted utility reachable through each first step, and the
    /// square it is reached at.
    fn plan(&self, obs: &Observation, hunger: f64) -> [Option<(f64, Pos)>; 4] {
        let d = &self.drives;
        let mut best = [None; 4];
        let mut done: HashSet<Pos> = HashSet::new();
        let mut heap = BinaryHeap::new();
        for (i, dir) in Dir::ALL.into_iter().enumerate() {
            if obs.toward(dir) == Cell::Wall {
                continue;
            }
            let at = obs.offset.step(dir);
            let cost = self.toll(&self.forecast(Route::ForecastToPlan, at)) / d.scale;
            heap.push(Node {
                cost,
                steps: 1,
                at,
                first: i,
            });
        }
        while let Some(n) = heap.pop() {
            if !done.insert(n.at) {
                continue;
            }
            let value =
                crate::math::powi(d.discount, n.steps as i32) * self.utility(n.at, hunger) - n.cost;
            let slot = &mut best[n.first];
            if slot.is_none_or(|(v, _)| value > v) {
                *slot = Some((value, n.at));
            }
            if n.steps >= d.horizon {
                continue;
            }
            for dir in Dir::ALL {
                let at = n.at.step(dir);
                let b = self.forecast(Route::ForecastToPlan, at);
                if done.contains(&at) || b[kind(Cell::Wall)] > 0.5 {
                    continue;
                }
                let cost = n.cost + self.toll(&b) / d.scale;
                heap.push(Node {
                    cost,
                    steps: n.steps + 1,
                    at,
                    first: n.first,
                });
            }
        }
        best
    }

    /// Sends the reward for `tried` to the broadcast signals and to the cry.
    fn broadcast(&mut self, tried: Tried, reward: f64, rate: f64) {
        if self.carries(Route::Reward) {
            self.neuromod.outcome(reward);
        }
        if !self.carries(Route::RewardToCry) {
            return;
        }
        let gain = self.gain(Route::GainToCry, |m| m.cry);
        if let Some(c) = &mut self.crier {
            c.learn(tried, reward, rate, gain);
        }
    }

    /// The mushroom codes this view for eating here, if the view reaches
    /// it; its weighted approach drive, if that reaches the planner.
    /// `None` without a mushroom, so today's path adds nothing.
    fn approach(&mut self, obs: &Observation) -> Option<f64> {
        let (sees, drives) = (
            self.carries(Route::ViewToMushroom),
            self.carries(Route::Approach),
        );
        let m = self.mushroom.as_mut()?;
        m.see(sees.then_some(obs));
        Some(if drives { m.approach() } else { 0.0 })
    }

    fn choose(&mut self, obs: &Observation) -> (Action, Tried) {
        let approach = self.approach(obs);
        let d = self.drives;
        let hunger = self.hunger(obs.energy);
        let here = kind(obs.here());
        let eat = self.valence.eat[here];
        let eat_value = if eat > 0.0 { hunger * eat } else { eat } / d.scale;
        // Without learned values the planner has nothing to weigh: every
        // option but a cry is worth 0 (docs/routing).
        let valued = self.carries(Route::Values);
        let plans = if valued {
            self.plan(obs, hunger)
        } else {
            [None; 4]
        };
        let bonuses = self.map_bonus.take();
        let worth = |v: f64| if valued { v } else { 0.0 };
        let warm = |f: fn(&Heat, Pos) -> f64, at: Pos| {
            self.heat
                .as_ref()
                .map_or(0.0, |h| worth(f(h, at) / d.scale))
        };
        let dir_bonus = self.dir_bonus.take();
        let mut options = vec![
            (
                Action::Rest,
                Tried::Rest,
                worth(self.valence.rest / d.scale) + warm(Heat::resting, obs.offset),
                None,
            ),
            (
                Action::Eat,
                Tried::Eat(here),
                approach.map_or(worth(eat_value), |a| worth(eat_value) + a),
                None,
            ),
        ];
        for (i, dir) in Dir::ALL.into_iter().enumerate() {
            let target = kind(obs.toward(dir));
            let (value, goal) = match plans[i] {
                Some((v, at)) => (v, Some(at)),
                None => (worth(self.valence.enter[target] / d.scale), None),
            };
            let value = value + warm(Heat::entering, obs.offset.step(dir));
            let value = match dir_bonus {
                Some(b) => value + b[i],
                None => value,
            };
            options.push((Action::Move(dir), Tried::Enter(target), value, goal));
        }
        if let Some(c) = self.crier.as_ref().filter(|_| self.carries(Route::Cry)) {
            let pull = c.drive.urge * c.now.loudness();
            for v in 0..CRIES {
                let value = pull + c.worth[usize::from(v)] / d.scale;
                options.push((Action::Cry(v), Tried::Cry(v), value, None));
            }
        }
        if let Some((word, urge)) = self.say_option.take() {
            options.push((Action::Say(word), Tried::Say(word), urge, None));
        }
        let mut task_credit = None;
        if self.carries(Route::RewardToLanguage) {
            self.tasks.before = self.tasks.now;
            self.tasks.decay();
            if let Some(b) = bonuses {
                let bonus =
                    |goal: Option<Pos>| goal.and_then(|p| b.get(&p)).copied().unwrap_or_default();
                let mean = options.iter().map(|o| bonus(o.3)).sum::<f64>() / options.len() as f64;
                task_credit = Some((b, mean));
            }
        }
        let mut best = (Action::Rest, Tried::Rest, f64::NEG_INFINITY, None);
        for (action, tried, value, goal) in options {
            let jittered = value + 1e-9 * self.rng.unit();
            if jittered > best.2 {
                best = (action, tried, jittered, goal);
            }
        }
        self.goal = best.3;
        if let Some((b, mean)) = task_credit
            && let Some(v) = best.3.and_then(|p| b.get(&p))
            && *v > mean
        {
            self.tasks.credit(*v - mean);
        }
        (best.0, best.1)
    }

    fn grounded_before_act(&mut self, obs: &Observation) {
        if self.grounded.is_none() {
            return;
        }
        let carries_view = self.carries(Route::ViewToConcepts);
        let carries_words = self.carries(Route::WordToConcepts);
        let carries_orient = self.carries(Route::ConceptToOrient);
        let carries_map = self.carries(Route::MapToConcepts);
        let carries_plan = self.carries(Route::ConceptToPlan);
        let tasks = self.carries(Route::RewardToLanguage);
        let forecast = self.carries(Route::ForecastToPlan);
        let carries_speech = self.carries(Route::ConceptToSpeech);
        let known = if carries_map
            && self.grounded.as_ref().is_some_and(|g| {
                g.active_goal.is_some()
                    || g.queued.iter().any(|q| match q {
                        GroundedSpeech::ByTarget { target, .. } => *target == Target::Here,
                        GroundedSpeech::ByPos { at, .. } => *at == obs.offset,
                    })
            }) {
            self.model.known_beliefs()
        } else {
            Vec::new()
        };

        let mut new_map_bonus: Option<HashMap<Pos, f64>> = None;
        let mut new_dir_bonus: Option<[f64; 4]> = None;
        let mut new_say_option: Option<(Word, f64)> = None;

        if let Some(g) = &mut self.grounded {
            if let Some((prev_obs, prev_action, change)) = g.ready_transition.take()
                && carries_view
                && !g.freeze_verbal
                && (obs.offset.x - prev_obs.offset.x).abs()
                    + (obs.offset.y - prev_obs.offset.y).abs()
                    <= 1
            {
                let x_phys = physics_input(&prev_obs, prev_action);
                g.net.learn(&x_phys, &physics_target(obs, change));
            }

            let queued = std::mem::take(&mut g.queued);
            let mut teaching_words = Vec::new();
            let mut query_word = None;
            if carries_words {
                for item in queued {
                    match item {
                        GroundedSpeech::ByTarget {
                            target: Target::Here,
                            word,
                            voice,
                        } => query_word = Some((word, voice)),
                        GroundedSpeech::ByTarget {
                            target: Target::Gaze | Target::Offset { .. },
                            word,
                            ..
                        } => teaching_words.push(word),
                        GroundedSpeech::ByPos { at, word, voice } => {
                            if at == obs.offset {
                                query_word = Some((word, voice));
                            } else {
                                teaching_words.push(word);
                            }
                        }
                    }
                }
                if let Some((word, voice)) = query_word {
                    if tasks {
                        self.tasks.voice = voice;
                    }
                    g.active_goal = Some((word, 1.0));
                }
            }

            if let Some((word, trace)) = g.active_goal
                && trace > 0.0
            {
                if tasks {
                    if carries_plan {
                        new_map_bonus = crate::e4::Projection {
                            net: &g.net,
                            concepts: &g.concepts,
                            words: &g.words,
                            model: &self.model,
                            view: carries_view,
                            forecast,
                        }
                        .bonuses(
                            obs,
                            &known,
                            word,
                            self.tasks.gain() * trace,
                        );
                    }
                } else {
                    let (mean_known_r, has_known) = if carries_map && !known.is_empty() {
                        let mut scores = Vec::with_capacity(known.len());
                        let mut sum = 0.0;
                        for &(pos, belief) in &known {
                            let neighbours = if g.settings.gaze.surround > 0.0 {
                                std::array::from_fn(|slot| {
                                    if slot == Observation::CENTER {
                                        Some(belief)
                                    } else {
                                        let (ox, oy) = Observation::view_delta(slot);
                                        let np = pos.shift(ox, oy);
                                        known
                                            .binary_search_by_key(&(np.y, np.x), |(p, _)| {
                                                (p.y, p.x)
                                            })
                                            .ok()
                                            .map(|idx| known[idx].1)
                                    }
                                })
                            } else {
                                [None; SQUARES]
                            };
                            let x_mem = foveated_belief_input(
                                &belief,
                                &neighbours,
                                g.settings.gaze.focus,
                                g.settings.gaze.surround,
                            );
                            let h_mem = g.net.hidden(&x_mem);
                            let r = g
                                .concepts
                                .nearest(&h_mem)
                                .map_or(0.0, |c| g.words.match_concept(word, c));
                            scores.push((pos, r));
                            sum += r;
                        }
                        let mean = sum / (scores.len() as f64);
                        if carries_plan && g.settings.e3.map_gain > 0.0 {
                            let scale = g.settings.e3.map_gain * trace;
                            let mut bonuses = HashMap::new();
                            for (pos, r) in scores {
                                if r > mean {
                                    let b = scale * (r - mean);
                                    if b > 0.0 {
                                        bonuses.insert(pos, b);
                                    }
                                }
                            }
                            if !bonuses.is_empty() {
                                new_map_bonus = Some(bonuses);
                            }
                        }
                        (mean, true)
                    } else {
                        (0.0, false)
                    };

                    if carries_orient && carries_view && g.settings.e1.orient_gain > 0.0 {
                        let baseline = if has_known { mean_known_r } else { 0.0 };
                        let mut r = [0.0; 4];
                        let mut walkable = [false; 4];
                        let mut count = 0usize;
                        let mut sum = 0.0;
                        let mut any_above = false;
                        for (i, dir) in Dir::ALL.into_iter().enumerate() {
                            if obs.toward(dir) != Cell::Wall {
                                walkable[i] = true;
                                count += 1;
                                let x_dir = foveated_input(
                                    &obs.view,
                                    dir.delta(),
                                    g.settings.gaze.focus,
                                    g.settings.gaze.surround,
                                );
                                let h_dir = g.net.hidden(&x_dir);
                                let score = g
                                    .concepts
                                    .nearest(&h_dir)
                                    .map_or(0.0, |c| g.words.match_concept(word, c));
                                if score > baseline {
                                    any_above = true;
                                }
                                r[i] = score;
                                sum += score;
                            }
                        }
                        if count > 0 && any_above {
                            let mean = sum / (count as f64);
                            let scale = g.settings.e1.orient_gain * trace;
                            let mut dir_bonus = [0.0; 4];
                            let mut non_zero = false;
                            for ((slot, &is_walkable), &ri) in
                                dir_bonus.iter_mut().zip(&walkable).zip(&r)
                            {
                                if is_walkable {
                                    let b = scale * (ri - mean);
                                    *slot = b;
                                    if b != 0.0 {
                                        non_zero = true;
                                    }
                                }
                            }
                            if non_zero {
                                new_dir_bonus = Some(dir_bonus);
                            }
                        }
                    }
                }
            }
            let prompted = std::mem::replace(&mut g.prompted_say, false);
            let speak_turn = carries_speech
                && carries_view
                && (prompted
                    || (g.settings.e2.spontaneous_rate > 0.0
                        && g.spontaneous_rng.unit() < g.settings.e2.spontaneous_rate));
            if speak_turn {
                g.speech_turns = g.speech_turns.wrapping_add(1);
                let (g_slot, _) = gaze_index(&obs.view);
                let g_delta = Observation::view_delta(g_slot);
                let x_fov = foveated_input(
                    &obs.view,
                    g_delta,
                    g.settings.gaze.focus,
                    g.settings.gaze.surround,
                );
                let h_fov = g.net.hidden(&x_fov);
                let c_fov = g.concepts.nearest(&h_fov);
                let mut turn_rng = Rng::new(
                    g.seed
                        ^ GROUNDED_SPEECH_SALT
                        ^ g.step.wrapping_mul(0x9e37_79b9_7f4a_7c15)
                        ^ g.speech_turns.wrapping_mul(0xbf58_476d_1ce4_e5b9),
                );
                if let Some(word) = g.words.produce_concept_turn(c_fov, &mut turn_rng) {
                    new_say_option = Some((word, g.settings.e2.say_urge));
                }
            }

            if carries_view && !g.freeze_verbal {
                let (g_slot, _) = gaze_index(&obs.view);
                let g_delta = Observation::view_delta(g_slot);
                let x_fov = foveated_input(
                    &obs.view,
                    g_delta,
                    g.settings.gaze.focus,
                    g.settings.gaze.surround,
                );
                let h_fov = g.net.hidden(&x_fov);
                let winner = g.concepts.win(&h_fov, g.step);
                g.last_gaze_concept = Some((g_slot, winner));
                let n_concepts = g.concepts.list().len();
                if carries_words {
                    if teaching_words.is_empty() {
                        g.words.step(winner, n_concepts, None);
                    } else {
                        for w in teaching_words {
                            g.words.step(winner, n_concepts, Some(w));
                        }
                    }
                }
                g.step += 1;
            } else if carries_view {
                let (g_slot, _) = gaze_index(&obs.view);
                g.last_gaze_concept = Some((g_slot, 0));
                g.step += 1;
            } else {
                g.last_gaze_concept = None;
            }
        }

        if let Some(bonuses) = new_map_bonus {
            self.map_bonus = Some(bonuses);
        }
        if let Some(bonus) = new_dir_bonus {
            self.dir_bonus = Some(bonus);
        }
        if let Some(say_opt) = new_say_option {
            self.say_option = Some(say_opt);
        }
    }

    fn grounded_after_choose(&mut self, obs: &Observation, action: Action) {
        if self.grounded.is_none() {
            return;
        }
        let carries_view = self.carries(Route::ViewToConcepts);
        let language_awake = self.is_awake(Region::Language);
        if let Some(g) = &mut self.grounded {
            g.pending_obs = carries_view.then_some((*obs, action));
            if language_awake && let Some((word, trace)) = g.active_goal {
                let next_trace = trace * g.settings.e3.word_decay;
                if next_trace < GROUNDED_GOAL_FLOOR {
                    g.active_goal = None;
                } else {
                    g.active_goal = Some((word, next_trace));
                }
            }
        }
    }
}

impl<M: WorldModel> Agent for Apprentice<M> {
    fn act(&mut self, obs: &Observation) -> Action {
        self.t += 1;
        if let Some(s) = &mut self.stages {
            s.advance();
        }
        self.grounded_before_act(obs);
        self.learn_volatility(obs);
        if let Some(h) = &mut self.heat {
            h.see(obs);
        }
        if self.is_awake(Region::Hippocampus)
            && let Some(h) = &mut self.hippo
        {
            let model = &self.model;
            if let Some((view, confidence)) = h.see(obs, |at| model.believes(at)) {
                self.model.hint(obs.offset, &view, confidence);
            }
        }
        self.surprise = if !self.carries(Route::View) {
            0.0
        } else if let Some(c) = &mut self.curious {
            self.model
                .observe_with(obs, |at, sensed, err| c.saw(at, err, sensed))
        } else {
            self.model.observe(obs)
        };
        let surprise = if self.carries(Route::Surprise) {
            self.surprise
        } else {
            0.0
        };
        let need = if self.carries(Route::Need) {
            self.hunger(obs.energy)
        } else {
            0.0
        };
        self.neuromod.sense(surprise, need);
        if self.carries(Route::ViewToWords) {
            self.check_told(obs);
        }
        if let Some(c) = &mut self.crier {
            c.before = c.now;
        }
        let (action, tried) = self.choose(obs);
        self.grounded_after_choose(obs, action);
        if let Some(h) = &mut self.heat {
            h.plan(action, obs);
        }
        if self.is_awake(Region::Hippocampus)
            && let Some(h) = &mut self.hippo
        {
            h.plan(action);
        }
        self.pending = Some((tried, f64::from(obs.energy), obs.offset));
        // A stage woken here (or in `feel`) waits for the next `act`.
        if let Some(s) = &mut self.stages {
            s.saw(self.t, self.surprise, &obs.view);
        }
        action
    }

    fn feel(&mut self, outcome: &Outcome) {
        if outcome.slept {
            self.tasks.reset_episode();
        }
        let carries_grounded_view = self.carries(Route::ViewToConcepts);
        let language_awake = self.is_awake(Region::Language);
        if let Some(g) = &mut self.grounded {
            let prev = g.pending_obs.take();
            if outcome.slept {
                g.ready_transition = None;
                if language_awake {
                    g.active_goal = None;
                }
            } else {
                if language_awake && outcome.event == Event::Ate {
                    g.active_goal = None;
                }
                if carries_grounded_view && let Some((prev_obs, prev_action)) = prev {
                    let change = f64::from(outcome.energy) - f64::from(prev_obs.energy);
                    g.ready_transition = Some((prev_obs, prev_action, change));
                } else {
                    g.ready_transition = None;
                }
            }
        }
        if let (true, Some(h)) = (outcome.slept, &mut self.hippo) {
            h.jump();
        }
        if outcome.slept && self.carries(Route::Slept) {
            self.model.sleep();
        }
        let Some((tried, before, at)) = self.pending.take() else {
            return;
        };
        if outcome.slept {
            return; // the energy reset says nothing about the action
        }
        let mut felt = f64::from(outcome.energy) - before;
        if matches!(tried, Tried::Eat(_)) && felt > 0.0 && self.carries(Route::Fed) {
            self.model.fed(at);
        }
        if !self.carries(Route::Felt) {
            return; // nothing felt, nothing learned
        }
        if let Some(c) = &self.crier {
            felt += c.relief();
        } else if self.carries(Route::RewardToLanguage) && self.carries(Route::Needs) {
            felt += CryDrive::default().comfort * (self.tasks.before - self.tasks.now);
        }
        if let Some(h) = &mut self.heat {
            let enter = match tried {
                Tried::Enter(k) => self.valence.enter[k],
                _ => 0.0,
            };
            h.learn(felt, enter, self.valence.rest);
        }
        let rate = self.drives.learning;
        // Read before the slot is borrowed: the signals as they stand now,
        // before this outcome's reward is sent (D76).
        let gain = self.gain(Route::Gain, |m| m.valence);
        let update = |slot: &mut f64| {
            let reward = felt - *slot;
            // `rate * 1.0` is `rate` exactly, so the plain path is unchanged.
            *slot += rate * gain * reward;
            reward
        };
        let reward = match tried {
            Tried::Enter(k) => update(&mut self.valence.enter[k]),
            Tried::Eat(k) => update(&mut self.valence.eat[k]),
            Tried::Rest => update(&mut self.valence.rest),
            // A cry or spoken word is forecast like a rest, without mutating rest valence (D57, D280).
            Tried::Cry(_) | Tried::Say(_) => felt - self.valence.rest,
        };
        if self.carries(Route::RewardToLanguage) && self.carries(Route::Reward) {
            let task_gain = self.gain(Route::Gain, |_| Sensitivity {
                reward: 0.,
                alarm: 0.,
                stress: 0.,
                bonding: 0.5,
            });
            self.tasks.learn(reward, task_gain);
        }
        self.broadcast(tried, reward, rate);
        if matches!(tried, Tried::Eat(_)) && self.carries(Route::RewardToMushroom) {
            let forecast = self.neuromod.signals().reward;
            if let Some(m) = &mut self.mushroom {
                let signal = match m.wiring.teach {
                    Teach::Forecast => forecast,
                    Teach::Felt => felt,
                };
                m.learn(signal / self.drives.scale, rate);
            }
        }
        if let Some(s) = &mut self.stages {
            s.felt(self.t, reward, felt);
        }
    }

    fn sense(&mut self, needs: Needs) {
        if !self.carries(Route::Needs) {
            return;
        }
        if self.carries(Route::RewardToLanguage) {
            self.tasks.now = needs.discomfort;
        }
        if let Some(c) = &mut self.crier {
            c.now = needs;
        }
    }

    fn tended(&mut self) {
        if self.carries(Route::Tended) {
            self.neuromod.bond();
            if self.carries(Route::RewardToLanguage)
                && let Some(g) = &mut self.grounded
            {
                g.active_goal = None;
            }
        }
    }

    /// A mentor says `said` about the square at `at` (relative to the wake
    /// square).
    fn hear(&mut self, at: Pos, said: Said) {
        if self.carries(Route::Word) {
            self.told.insert(at, said.word);
        }
        if self.carries(Route::WordToModel) {
            self.model.hear(at, said);
        }
        if self.carries(Route::WordToConcepts)
            && let Some(g) = &mut self.grounded
        {
            g.queued.push(GroundedSpeech::ByPos {
                at,
                voice: said.voice.0,
                word: said.word,
            });
        }
    }

    /// The map it is using names the world it thinks it is in.
    fn place(&self) -> Option<usize> {
        self.model.map_in_use()
    }

    fn new_world(&mut self) {
        self.tasks.reset_episode();
        if let Some(h) = &mut self.hippo {
            h.jump();
        }
        self.say_option = None;
        if let Some(g) = &mut self.grounded {
            g.active_goal = None;
            g.queued.clear();
            g.pending_obs = None;
            g.ready_transition = None;
            g.prompted_say = false;
        }
    }
}

impl<M: WorldModel> Mind for Apprentice<M> {
    fn surprise(&self) -> f64 {
        self.surprise
    }

    fn believes(&self, at: Pos) -> Option<Cell> {
        self.model.believes(at)
    }

    fn map_in_use(&self) -> Option<usize> {
        self.model.map_in_use()
    }
}

/// A frontier entry in the planner's cheapest-first search.
#[derive(Debug, Clone, Copy)]
struct Node {
    cost: f64,
    steps: u32,
    at: Pos,
    first: usize,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Node {}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Node {
    /// Reversed, so `BinaryHeap` pops the cheapest (then fewest steps) first.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then(other.steps.cmp(&self.steps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::ReflexAgent;
    use crate::body::VIEW;

    const ORIGIN: Pos = Pos { x: 0, y: 0 };

    /// Keeps what it hears and names place 7.
    #[derive(Default)]
    struct Sentinel {
        heard: Vec<(Pos, Said)>,
    }

    impl Agent for Sentinel {
        fn act(&mut self, _obs: &Observation) -> Action {
            Action::Rest
        }
        fn hear(&mut self, at: Pos, said: Said) {
            self.heard.push((at, said));
        }
        fn place(&self) -> Option<usize> {
            Some(7)
        }
    }

    #[test]
    fn watching_keeps_the_agents_ears_and_place() {
        use crate::body::Voice;
        let mut watched = Watched::new(Sentinel::default(), Rates::default());
        let said = Said {
            voice: Voice(2),
            word: Word(5),
        };
        watched.hear(Pos { x: 3, y: -1 }, said);
        assert_eq!(watched.agent.heard, [(Pos { x: 3, y: -1 }, said)]);
        assert_eq!(watched.place(), Some(7));
        let reflex = Watched::new(ReflexAgent::new(0), Rates::default());
        assert_eq!(reflex.place(), None);
    }

    fn obs(view: [Cell; VIEW * VIEW], energy: u32) -> Observation {
        Observation {
            warmth: 0,
            view,
            energy,
            offset: ORIGIN,
        }
    }

    fn open(energy: u32) -> Observation {
        obs([Cell::Empty; VIEW * VIEW], energy)
    }

    /// A plain apprentice: these tests pin learning at the plain rate.
    fn apprentice(curiosity: f64) -> Apprentice {
        let drives = Drives {
            curiosity,
            modulation: None,
            ..Drives::default()
        };
        Apprentice::new(drives, Rates::default(), 0)
    }

    fn felt(energy: u32) -> Outcome {
        Outcome {
            event: Event::Moved,
            energy,
            slept: false,
        }
    }

    /// Teaches food = +24 and the usual -2 for a step.
    fn taught(curiosity: f64) -> Apprentice {
        let mut a = apprentice(curiosity);
        a.valence.eat = [-1.0, -1.0, 24.0, -1.0];
        a.valence.enter = [-2.0, -2.0, -2.0, -12.0];
        a.valence.rest = -1.0;
        a
    }

    #[test]
    fn valence_is_learned_from_felt_energy() {
        let mut a = apprentice(0.0);
        a.pending = Some((Tried::Eat(kind(Cell::Food)), 40.0, ORIGIN));
        a.feel(&felt(64));
        let expected = 25.0 + 0.2 * (24.0 - 25.0);
        assert!((a.valence.eat[kind(Cell::Food)] - expected).abs() < 1e-12);
    }

    #[test]
    fn reward_is_the_valence_forecast_error() {
        let mut a = apprentice(0.0);
        a.pending = Some((Tried::Eat(kind(Cell::Food)), 40.0, ORIGIN));
        a.feel(&felt(64));
        // Forecast 25 (optimism), felt +24.
        assert_eq!(a.signals().reward, -1.0);
        a.act(&open(64));
        assert_eq!(a.signals().reward, 0.0);
    }

    #[test]
    fn hunger_builds_stress_and_surprise_alarm() {
        let mut a = apprentice(0.0);
        a.act(&open(20));
        let s = a.signals();
        assert!(s.stress > 0.0 && s.stress < 0.05, "{s:?}");
        assert!(s.alarm > 0.0, "a first view surprises: {s:?}");
        assert_eq!(s.bonding, 0.0);
    }

    #[test]
    fn signals_change_no_choice_and_no_learning() {
        // Two apprentices; before every step one has loud signals set that
        // survive `sense` (stress and bonding persist; alarm and reward do
        // not). They must choose alike and learn alike: nothing reads them.
        let loud = Signals {
            reward: -50.0,
            alarm: 5.0,
            bonding: 1.0,
            stress: 1.0,
        };
        let mut plain = taught(0.5);
        let mut noisy = taught(0.5);
        let mut energy = 60;
        for _ in 0..200u32 {
            noisy.neuromod.set(loud);
            let o = open(energy);
            assert_eq!(plain.act(&o), noisy.act(&o));
            assert!(
                noisy.signals().bonding > plain.signals().bonding + 0.5
                    && noisy.signals().stress >= plain.signals().stress,
                "the noise must survive to the decision"
            );
            energy = energy.saturating_sub(1).max(1);
            noisy.neuromod.set(loud);
            plain.feel(&felt(energy));
            noisy.feel(&felt(energy));
        }
        assert_eq!(plain.valence, noisy.valence);
        assert_eq!(plain.volatility, noisy.volatility);
    }

    #[test]
    fn a_fresh_crier_values_crying_at_nothing_but_its_urge() {
        let a = apprentice(0.0).crying(CryDrive::default());
        assert_eq!(a.cry_worth(), vec![0.0; CRIES as usize]);
        assert!(apprentice(0.0).cry_worth().is_empty());
    }

    #[test]
    fn late_help_is_credited_to_the_cry_that_called_it() {
        let mut a = apprentice(0.0).crying(CryDrive::default());
        a.pending = Some((Tried::Cry(1), 40.0, ORIGIN));
        a.feel(&felt(38));
        let after_cry = a.cry_worth();
        assert!(after_cry[1] < 0.0, "crying costs: {after_cry:?}");
        // Three steps later a feed arrives during a rest.
        for _ in 0..3 {
            a.pending = Some((Tried::Rest, 38.0, ORIGIN));
            a.feel(&felt(37));
        }
        a.pending = Some((Tried::Rest, 37.0, ORIGIN));
        a.feel(&felt(66));
        let w = a.cry_worth();
        assert!(w[1] > 1.0, "{w:?}");
        assert_eq!(w[0], 0.0);
    }

    #[test]
    fn forgetting_values_returns_them_to_birth() {
        let mut a = taught(0.0).warm(Warmth::TUNED).hippocampus(Hippo::new(7));
        a.volatility = 0.3;
        let mut warm_obs = open(10);
        warm_obs.warmth = 3;
        a.act(&warm_obs);
        a.feel(&Outcome {
            event: Event::Hurt,
            energy: 20,
            slept: false,
        });
        a.act(&open(20));
        assert_ne!(a.heat(), Some(&Heat::new(Warmth::TUNED)));
        assert!(a.hippo().is_some_and(|h| h.size() > 0));
        a.last_seen.insert(ORIGIN, 4);
        a.forget_values();
        let born = apprentice(0.0);
        assert_eq!(a.valence, born.valence);
        assert_eq!(a.volatility, 0.0);
        assert!(a.last_seen.is_empty() && a.lexicon.is_empty());
        assert_eq!(a.signals(), Signals::default());
        assert_eq!(a.heat(), Some(&Heat::new(Warmth::TUNED)));
        a.forget_hippo();
        assert_eq!(a.hippo(), Some(&Hippo::new(7)));
    }

    #[test]
    fn grounded_routes_isolate_each_channel_and_forget_grounded_resets_to_birth() {
        let birth = Grounded::new(7, GroundedSettings::PINNED);
        let mut view = [Cell::Wall; VIEW * VIEW];
        view[Observation::CENTER] = Cell::Empty;
        view[1] = Cell::Food; // North
        view[7] = Cell::Empty; // South
        let o1 = Observation {
            warmth: 0,
            view,
            energy: 60,
            offset: ORIGIN,
        };
        let o2 = Observation {
            offset: Pos { x: 0, y: 1 },
            energy: 58,
            ..o1
        };

        // 1. Grounded is on by default (D278), removed by without_grounded(), and
        //    behind Table::legacy_mentor() none of routes 25..=29 carry so Grounded stays at birth.
        assert!(taught(0.0).grounded_state().is_some());
        assert!(taught(0.0).without_grounded().grounded_state().is_none());
        let mut behind_legacy = taught(0.0)
            .grounded(7, GroundedSettings::PINNED)
            .routed(Table::legacy_mentor());
        behind_legacy.hear_target(Target::Gaze, FOOD_WORD);
        behind_legacy.act(&o1);
        behind_legacy.feel(&felt(58));
        behind_legacy.act(&o2);
        assert_eq!(behind_legacy.grounded_state(), Some(&birth));

        // 2. Language asleep freezes Net, Concepts, Words, and goal trace bit-for-bit.
        let mut asleep = taught(0.0)
            .grounded(7, GroundedSettings::PINNED)
            .routed(Table::grounded().asleep(Region::Language));
        asleep.hear_target(Target::Gaze, FOOD_WORD);
        asleep.act(&o1);
        asleep.feel(&felt(58));
        asleep.hear_target(Target::Here, FOOD_WORD);
        asleep.act(&o2);
        assert_eq!(asleep.grounded_state(), Some(&birth));

        // 3. ViewToConcepts cut freezes Net and Concepts; WordToConcepts cut freezes Words.
        let mut no_view = taught(0.0)
            .grounded(7, GroundedSettings::PINNED)
            .routed(Table::grounded().without(Route::ViewToConcepts));
        no_view.hear_target(Target::Gaze, FOOD_WORD);
        no_view.act(&o1);
        assert!(
            no_view
                .grounded_state()
                .unwrap()
                .concepts()
                .list()
                .is_empty()
        );
        assert!(
            !no_view
                .grounded_state()
                .unwrap()
                .words()
                .heard(FOOD_WORD.word)
        );

        let mut no_words = taught(0.0)
            .grounded(7, GroundedSettings::PINNED)
            .routed(Table::grounded().without(Route::WordToConcepts));
        no_words.hear_target(Target::Gaze, FOOD_WORD);
        no_words.act(&o1);
        assert_eq!(
            no_words.grounded_state().unwrap().concepts().list().len(),
            1
        );
        assert!(
            !no_words
                .grounded_state()
                .unwrap()
                .words()
                .heard(FOOD_WORD.word)
        );

        // 4. Full Table::grounded() learns Net, Concepts, Words, drives E1 orienting,
        //    stops orienting when ConceptToOrient is cut, and resets cleanly on forget_grounded.
        let fast_settings = GroundedSettings {
            concepts: concepts::Settings {
                recruit: 0.2,
                cap: 80,
            },
            ..GroundedSettings::PINNED
        };
        let fast_birth = Grounded::new(7, fast_settings);
        let empty_word = Said {
            voice: crate::body::Voice(0),
            word: Word(8),
        };
        let mut g = taught(0.0)
            .grounded(7, fast_settings)
            .routed(Table::grounded());
        for step in 0..12 {
            let is_food = step % 2 == 0;
            g.hear_target(Target::Gaze, if is_food { FOOD_WORD } else { empty_word });
            let base = if is_food { o1 } else { open(60) };
            let cur = Observation {
                offset: Pos { x: 0, y: step % 2 },
                ..base
            };
            g.act(&cur);
            g.feel(&felt(58));
        }
        assert!(g.grounded_state().unwrap().concepts().list().len() >= 2);
        assert!(g.grounded_state().unwrap().words().heard(FOOD_WORD.word));
        assert_ne!(g.grounded_state().unwrap().net(), fast_birth.net());

        let probe = Observation {
            energy: 95,
            offset: Pos { x: 20, y: 20 },
            ..o1
        };
        let mut oriented = g.clone();
        oriented.new_world();
        oriented.hear_target(Target::Here, FOOD_WORD);
        assert_eq!(oriented.act(&probe), Action::Move(Dir::North));

        let mut silent = g.clone();
        silent.new_world();
        let silent_action = silent.act(&probe);
        assert_ne!(silent_action, Action::Move(Dir::North));

        let mut orient_cut = g
            .clone()
            .routed(Table::grounded().without(Route::ConceptToOrient));
        orient_cut.new_world();
        orient_cut.hear_target(Target::Here, FOOD_WORD);
        assert_eq!(orient_cut.act(&probe), silent_action);

        g.forget_grounded();
        assert_eq!(g.grounded_state(), Some(&fast_birth));
    }

    #[test]
    fn sleep_teaches_nothing() {
        let mut a = apprentice(0.0);
        a.pending = Some((Tried::Rest, 1.0, ORIGIN));
        a.feel(&Outcome {
            event: Event::Rested,
            energy: 50,
            slept: true,
        });
        assert_eq!(a.valence, Valence::new(Drives::default().optimism));
    }

    #[test]
    fn hungry_apprentice_eats_food_underfoot() {
        let mut a = taught(0.0);
        let mut view = [Cell::Empty; VIEW * VIEW];
        view[Observation::CENTER] = Cell::Food;
        assert_eq!(a.act(&obs(view, 20)), Action::Eat);
    }

    #[test]
    fn hungry_apprentice_walks_to_food_it_sees() {
        let mut a = taught(0.0);
        let mut view = [Cell::Empty; VIEW * VIEW];
        view[5] = Cell::Food; // east
        assert_eq!(a.act(&obs(view, 20)), Action::Move(Dir::East));
    }

    #[test]
    fn sated_incurious_apprentice_rests() {
        let mut a = taught(0.0);
        assert_eq!(a.act(&open(95)), Action::Rest);
    }

    #[test]
    fn it_steps_around_a_hazard_it_has_learned_hurts() {
        let mut a = taught(0.0);
        // Food two squares east, a hazard between; the way round is open.
        let mut view = [Cell::Empty; VIEW * VIEW];
        view[5] = Cell::Hazard;
        for _ in 0..5 {
            a.model.observe(&obs(view, 20));
        }
        let food = Pos { x: 2, y: 0 };
        for _ in 0..5 {
            let mut v = [Cell::Empty; VIEW * VIEW];
            v[Observation::CENTER] = Cell::Food;
            a.model.observe(&Observation {
                warmth: 0,
                view: v,
                energy: 20,
                offset: food,
            });
        }
        let action = a.act(&obs(view, 20));
        assert!(
            matches!(action, Action::Move(Dir::North | Dir::South)),
            "{action:?}"
        );
    }

    #[test]
    fn curious_apprentice_heads_for_the_unknown() {
        let mut a = taught(1.0);
        // Everything up to one square east has been seen as open; beyond
        // that lies the unknown.
        for y in -10..=10 {
            for x in -10..=0 {
                let o = Observation {
                    offset: Pos { x, y },
                    ..open(95)
                };
                a.model.observe(&o);
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        a.last_seen.insert(
                            Pos {
                                x: x + dx,
                                y: y + dy,
                            },
                            0,
                        );
                    }
                }
            }
        }
        assert_eq!(a.act(&open(95)), Action::Move(Dir::East));
    }

    #[test]
    fn a_changed_square_raises_volatility() {
        let mut a = apprentice(0.0);
        let away = Observation {
            offset: Pos { x: 5, y: 0 },
            ..open(95)
        };
        a.act(&open(95));
        for _ in 0..3 {
            a.act(&away);
        }
        a.act(&open(95)); // back, nothing changed
        let calm = a.volatility();
        for _ in 0..3 {
            a.act(&away);
        }
        let mut view = [Cell::Empty; VIEW * VIEW];
        view[0] = Cell::Wall; // back, and a wall has appeared
        a.act(&obs(view, 95));
        assert!(a.volatility() > calm, "{} vs {calm}", a.volatility());
    }

    #[test]
    fn walls_are_never_walked_into_once_learned() {
        let mut a = taught(1.0);
        let mut view = [Cell::Wall; VIEW * VIEW];
        view[Observation::CENTER] = Cell::Empty;
        view[3] = Cell::Empty; // only west is open
        let action = a.act(&obs(view, 50));
        assert!(
            matches!(action, Action::Move(Dir::West) | Action::Rest),
            "{action:?}"
        );
    }

    const FOOD_WORD: Said = Said {
        voice: crate::body::Voice(0),
        word: Word(7),
    };

    #[test]
    fn a_word_means_what_was_seen_where_it_was_said() {
        let mut a = taught(0.0).routed(Table::legacy_mentor());
        assert_eq!(a.meaning(FOOD_WORD.word), None);
        let mut view = [Cell::Empty; VIEW * VIEW];
        view[5] = Cell::Food; // east
        for _ in 0..10 {
            a.hear(Pos { x: 1, y: 0 }, FOOD_WORD);
            a.act(&obs(view, 95));
        }
        let m = a.meaning(FOOD_WORD.word).expect("checked");
        assert!(m[kind(Cell::Food)] > 0.85, "{m:?}");
        assert!(a.told.is_empty());
    }

    #[test]
    fn a_word_said_out_of_view_waits_to_be_checked() {
        let mut a = taught(0.0).routed(Table::legacy_mentor());
        a.hear(Pos { x: 5, y: 0 }, FOOD_WORD);
        a.act(&open(20));
        assert_eq!(a.meaning(FOOD_WORD.word), None);
        assert_eq!(a.told.get(&Pos { x: 5, y: 0 }), Some(&FOOD_WORD.word));
    }

    #[test]
    fn a_hungry_apprentice_follows_a_word_it_knows() {
        let mut a = taught(0.0).routed(Table::legacy_mentor());
        a.lexicon.insert(FOOD_WORD.word, one_hot(Cell::Food));
        a.hear(Pos { x: 0, y: -4 }, FOOD_WORD);
        assert_eq!(a.act(&open(20)), Action::Move(Dir::North));
    }

    #[test]
    fn its_goal_is_the_square_it_heads_for_and_none_after_resting() {
        let mut a = taught(0.0).routed(Table::legacy_mentor());
        a.lexicon.insert(FOOD_WORD.word, one_hot(Cell::Food));
        let food = Pos { x: 0, y: -4 };
        a.hear(food, FOOD_WORD);
        assert_eq!(a.act(&open(20)), Action::Move(Dir::North));
        assert_eq!(a.goal(), Some(food));
        let mut full = taught(0.0);
        full.valence.rest = 50.0;
        assert_eq!(full.act(&open(100)), Action::Rest);
        assert_eq!(full.goal(), None);
    }

    #[test]
    fn revisit_makes_a_long_unseen_square_as_stale_as_a_new_one() {
        let mut a = apprentice(0.5);
        a.drives.revisit = 0.0;
        a.last_seen.insert(ORIGIN, 0);
        a.t = 8;
        let before = a.novelty(ORIGIN, 0.0);
        a.drives.revisit = 1.0 / 8.0;
        let after = a.novelty(ORIGIN, 0.0);
        assert!((after - before - 1.0).abs() < 1e-12, "{before} -> {after}");
    }

    const LEARNING: Pos = Pos { x: 1, y: 1 };
    const NOISY: Pos = Pos { x: 9, y: 9 };
    const FOOD_AT: Pos = Pos { x: -9, y: 9 };

    /// Curious, food known at `FOOD_AT`; `LEARNING`'s block has been
    /// learning, `NOISY`'s block is as bad as the control.
    fn curious(mastered: bool) -> Apprentice {
        let mut a = taught(0.5).curious(Curiosity::default()).unwrap();
        for _ in 0..8 {
            a.model.learn(FOOD_AT, Cell::Food);
        }
        let c = a.curious.as_mut().unwrap();
        let alt = |i: usize| {
            if i.is_multiple_of(2) {
                Cell::Food
            } else {
                Cell::Empty
            }
        };
        for i in 0..100 {
            c.saw(LEARNING, 0.5 * (1.0 - i as f64 / 100.0), alt(i));
        }
        for i in 0..100 * usize::from(mastered) {
            c.saw(LEARNING, 0.0, alt(i));
        }
        for i in 0..100usize {
            let sensed = if i.is_multiple_of(2) {
                Cell::Food
            } else {
                Cell::Empty
            };
            let control = error(&[0.5, 0.0, 0.5, 0.0], sensed);
            c.saw(NOISY, control, sensed);
        }
        a
    }

    #[test]
    fn progress_curiosity_prefers_learnable_to_noise() {
        let a = curious(false);
        assert!(a.utility(LEARNING, 0.0) > a.utility(NOISY, 0.0) + 0.1);
    }

    #[test]
    fn progress_curiosity_leaves_a_mastered_region() {
        let (learning, mastered) = (curious(false), curious(true));
        let unseen = mastered.utility(Pos { x: 40, y: 40 }, 0.0);
        assert!(learning.utility(LEARNING, 0.0) > unseen + 0.1);
        assert!((mastered.utility(LEARNING, 0.0) - unseen).abs() < 1e-9);
    }

    #[test]
    fn hunger_switches_progress_curiosity_to_food() {
        let a = curious(false);
        assert!(a.utility(LEARNING, 0.0) > a.utility(FOOD_AT, 0.0));
        assert!(a.utility(FOOD_AT, 1.0) > a.utility(LEARNING, 1.0));
    }

    #[test]
    fn curiosity_off_by_default() {
        assert!(apprentice(0.5).progression().is_none());
    }

    #[test]
    fn an_unknown_word_draws_nothing() {
        let mut told = taught(0.0).routed(Table::legacy_mentor());
        told.hear(Pos { x: 0, y: -4 }, FOOD_WORD);
        let plans = told.plan(&open(20), 1.0);
        assert_eq!(
            plans,
            taught(0.0)
                .routed(Table::legacy_mentor())
                .plan(&open(20), 1.0)
        );
    }

    #[test]
    fn watched_reflex_learns_while_reflex_drives() {
        let mut w = Watched::new(ReflexAgent::new(0), Rates::default());
        let mut view = [Cell::Empty; VIEW * VIEW];
        view[Observation::CENTER] = Cell::Food;
        assert_eq!(w.act(&obs(view, 50)), Action::Eat);
        assert!(w.surprise() > 0.0);
        assert_eq!(w.believes(ORIGIN), Some(Cell::Food));
    }

    // Routing (docs/routing, D74, mark 1): a route that does not carry
    // delivers nothing; a sleeping region neither sends nor receives.

    use crate::routing::Region;

    fn routed(table: Table) -> Apprentice {
        taught(0.0).routed(table)
    }

    /// Staged from birth (D85): only senses and actions are awake, so the
    /// sleeping stages learn nothing and are not consulted.
    #[test]
    fn sleeping_stages_learn_nothing() {
        use crate::staging::{Rule, Stages};
        let mut a = taught(0.0).staged(Stages::new(Rule::default()));
        let valence = a.valence.clone();
        eat_food(&mut a);
        assert_eq!(a.valence, valence, "prefrontal learned asleep");
        a.hear(ORIGIN, FOOD_WORD);
        assert!(a.told.is_empty(), "language heard asleep");
        let food = obs([Cell::Food; VIEW * VIEW], 50);
        a.last_seen.insert(ORIGIN, 0);
        a.t = 5;
        a.act(&food);
        assert_eq!(a.volatility, 0.0, "volatility learned asleep");
        assert!(a.lexicon.is_empty());
        for r in [
            Route::Values,
            Route::Hunger,
            Route::Felt,
            Route::Slept,
            Route::Word,
        ] {
            assert!(!a.carries(r), "{r:?}");
        }
        assert!(a.carries(Route::View) && a.carries(Route::Surprise));
        assert_ne!(a.surprise, 0.0, "senses should be awake");
    }

    fn eat_food(a: &mut Apprentice) {
        a.pending = Some((Tried::Eat(kind(Cell::Food)), 40.0, ORIGIN));
        a.feel(&felt(70));
    }

    #[test]
    fn uncarried_reads_are_neutral() {
        let a = routed(Table::today().without(Route::Hunger));
        assert_eq!(a.hunger(0), 0.0);
        let mut a = routed(Table::today().without(Route::View));
        a.act(&obs([Cell::Food; VIEW * VIEW], 50));
        assert_eq!(a.surprise, 0.0);
        let mut a = routed(Table::today().without(Route::Surprise));
        a.act(&obs([Cell::Food; VIEW * VIEW], 50));
        assert!(a.surprise > 0.0);
        assert_eq!(a.signals().alarm, 0.0);
        let mut a = routed(Table::today().without(Route::Need));
        a.act(&open(5));
        assert_eq!(a.signals().stress, 0.0);
        let a = routed(Table::today().without(Route::ForecastToPlan));
        assert_eq!(a.forecast(Route::ForecastToPlan, ORIGIN), UNIFORM);
    }

    /// Route 2 cut: a square coming back into view still teaches
    /// volatility, from the uniform forecast's error, not the model's.
    #[test]
    fn route_two_cut_learns_volatility_from_a_uniform_forecast() {
        let food = obs([Cell::Food; VIEW * VIEW], 50);
        let back_after = |table: Table| {
            let mut a = routed(table);
            for _ in 0..20 {
                a.act(&food);
            }
            assert_ne!(a.model.predict(ORIGIN), UNIFORM, "model learned nothing");
            let model_error = error(&a.model.predict(ORIGIN), Cell::Food);
            a.last_seen.clear();
            a.last_seen.insert(ORIGIN, a.t - 5);
            let before = a.volatility;
            a.learn_volatility(&food);
            (before, a.volatility, model_error, a.drives.vigilance)
        };
        let (before, after, _, vigilance) =
            back_after(Table::today().without(Route::ForecastToVolatility));
        let uniform_rate = error(&UNIFORM, Cell::Food) / 5.0;
        assert_eq!(after, before + vigilance * (uniform_rate - before));
        let (before, after, model_error, vigilance) = back_after(Table::today());
        assert_eq!(after, before + vigilance * (model_error / 5.0 - before));
        assert_ne!(model_error, error(&UNIFORM, Cell::Food));
    }

    #[test]
    fn uncarried_updates_change_nothing() {
        let mut a = routed(Table::today().without(Route::Felt));
        let before = a.valence.eat;
        eat_food(&mut a);
        assert_eq!(a.valence.eat, before);
        assert_eq!(a.signals().reward, 0.0);

        let mut a = routed(Table::today().without(Route::Reward));
        eat_food(&mut a);
        assert_ne!(a.valence.eat, taught(0.0).valence.eat);
        assert_eq!(a.signals().reward, 0.0);

        let mut a = routed(Table::today().without(Route::Tended));
        a.tended();
        assert_eq!(a.signals().bonding, 0.0);

        let mut a = routed(Table::legacy_mentor().without(Route::Word));
        let said = Said {
            voice: crate::body::Voice(0),
            word: Word(1),
        };
        a.hear(ORIGIN, said);
        assert!(a.told.is_empty());

        let mut a = routed(Table::today().without(Route::WordToConcepts));
        a.hear_target(Target::Here, said);
        a.act(&open(50));
        assert_eq!(a.grounded_state().and_then(|g| g.active_goal()), None);

        let mut a = routed(Table::today().without(Route::Needs)).crying(CryDrive::default());
        let needs = Needs {
            hunger: 1.0,
            discomfort: 1.0,
            distress: 1.0,
        };
        a.sense(needs);
        assert_eq!(a.crier.as_ref().map(|c| c.now), Some(Needs::default()));
    }

    #[test]
    fn a_sleeping_region_hears_nothing() {
        let mut a = routed(Table::today().asleep(Region::Neuromod));
        for energy in [5, 4, 3] {
            a.act(&obs([Cell::Food; VIEW * VIEW], energy));
            eat_food(&mut a);
            a.tended();
        }
        assert_eq!(a.signals(), Signals::default());
    }

    #[test]
    fn without_values_the_planner_has_no_goal() {
        let starving_on_food = obs([Cell::Food; VIEW * VIEW], 5);
        let mut cut = routed(Table::today().without(Route::Values));
        cut.choose(&starving_on_food);
        assert_eq!(cut.goal, None);
        let mut plain = taught(0.0);
        let (_, tried) = plain.choose(&starving_on_food);
        assert_eq!(tried, Tried::Eat(kind(Cell::Food)));
    }

    // Neuromod routes (docs/neuromod-routes, D76, mark U1).

    fn modulated(m: Modulation) -> Apprentice {
        let drives = Drives {
            modulation: Some(m),
            ..Drives::default()
        };
        Apprentice::new(drives, Rates::default(), 0)
    }

    /// Valence hears alarm and stress, cry worth bonding and stress (D76).
    fn strong() -> Modulation {
        Modulation {
            valence: Sensitivity {
                alarm: 4.0,
                stress: 4.0,
                ..Sensitivity::default()
            },
            cry: Sensitivity {
                bonding: 4.0,
                stress: 4.0,
                ..Sensitivity::default()
            },
        }
    }

    fn loud() -> Signals {
        Signals {
            reward: 0.0,
            alarm: 0.5,
            bonding: 1.0,
            stress: 0.5,
        }
    }

    #[test]
    fn gain_is_one_unless_modulated_and_carried() {
        let pick = |m: &Modulation| m.valence;
        let mut plain = apprentice(0.0);
        plain.neuromod.set(loud());
        assert_eq!(plain.gain(Route::Gain, pick), 1.0);
        let mut m = modulated(strong());
        m.neuromod.set(loud());
        assert_eq!(m.gain(Route::Gain, pick), 1.0 + 4.0 * 0.5 + 4.0 * 0.5);
        for table in [
            Table::today()
                .without(Route::Gain)
                .without(Route::GainToCry),
            Table::today().asleep(crate::routing::Region::Neuromod),
        ] {
            let mut cut = modulated(strong()).routed(table);
            cut.neuromod.set(loud());
            assert_eq!(cut.gain(Route::Gain, pick), 1.0, "{table:?}");
            assert_eq!(cut.gain(Route::GainToCry, |m| m.cry), 1.0, "{table:?}");
        }
    }

    #[test]
    fn the_default_is_the_tuned_modulation() {
        assert_eq!(Drives::default().modulation, Some(Modulation::TUNED));
        let mut a = Apprentice::new(Drives::default(), Rates::default(), 0);
        a.neuromod.set(loud());
        // 1 + 1·0.5 (alarm) + 0.25·0.5 (stress); cry worth unmodulated.
        assert_eq!(a.gain(Route::Gain, |m| m.valence), 1.625);
        assert_eq!(a.gain(Route::GainToCry, |m| m.cry), 1.0);
    }

    #[test]
    fn silent_signals_learn_at_the_plain_rate() {
        let mut plain = apprentice(0.0);
        let mut m = modulated(strong());
        for a in [&mut plain, &mut m] {
            a.pending = Some((Tried::Eat(kind(Cell::Food)), 40.0, ORIGIN));
            a.feel(&felt(64));
        }
        assert_eq!(m.valence, plain.valence);
    }

    #[test]
    fn gain_scales_valence_learning_and_never_goes_below_zero() {
        let mut m = modulated(strong());
        m.neuromod.set(loud());
        m.pending = Some((Tried::Eat(kind(Cell::Food)), 40.0, ORIGIN));
        m.feel(&felt(64));
        // Forecast 25, felt 24, rate 0.2, gain 5.
        assert_eq!(m.valence.eat[kind(Cell::Food)], 25.0 - 0.2 * 5.0);

        let negative = Sensitivity {
            alarm: -10.0,
            ..Sensitivity::default()
        };
        let mut m = modulated(Modulation {
            valence: negative,
            cry: negative,
        });
        m.neuromod.set(loud());
        assert_eq!(m.gain(Route::Gain, |m| m.valence), 0.0);
        m.pending = Some((Tried::Eat(kind(Cell::Food)), 40.0, ORIGIN));
        m.feel(&felt(64));
        assert_eq!(m.valence.eat[kind(Cell::Food)], 25.0);
    }

    #[test]
    fn bonding_scales_cry_learning() {
        let cry_once = |m: Modulation| {
            let mut a = modulated(m).crying(CryDrive::default());
            a.neuromod.set(loud());
            a.pending = Some((Tried::Cry(0), 40.0, ORIGIN));
            a.feel(&felt(45));
            a.cry_worth()[0]
        };
        let plain = cry_once(Modulation::default());
        let gained = cry_once(strong());
        // Gain 1 + 4·1 (bonding) + 4·0.5 (stress) = 7.
        assert!((gained / plain - 7.0).abs() < 1e-12, "{gained} vs {plain}");
        assert_ne!(plain, 0.0);
    }

    // Mushroom route (docs/routing § Mushroom route, D86, mark 1).

    use crate::mushroom::{Mushroom, Wiring};

    fn small() -> Wiring {
        Wiring {
            shape: crate::mushroom::Shape {
                units: 400,
                active: 20,
                fan_in: 3,
            },
            ..Wiring::new(101)
        }
    }

    /// Every route, the mushroom's included.
    fn all_routes() -> Table {
        Table::today()
            .with(Route::ViewToMushroom)
            .with(Route::RewardToMushroom)
            .with(Route::Approach)
    }

    fn shroomed(table: Option<Table>) -> Apprentice {
        let a = taught(0.0).mushroom(small());
        match table {
            Some(t) => a.routed(t),
            None => a,
        }
    }

    fn learner(a: &Apprentice) -> &Mushroom {
        &a.wired().expect("wired").learner
    }

    fn food_view() -> Observation {
        let mut view = [Cell::Empty; VIEW * VIEW];
        view[Observation::CENTER] = Cell::Food;
        view[1] = Cell::Wall;
        obs(view, 40)
    }

    /// Sees food underfoot, then is told it ate there and felt +30 (the
    /// kind slot forecast +24, so the reward is +6).
    fn ate(a: &mut Apprentice) {
        a.act(&food_view());
        eat_food(a);
    }

    #[test]
    fn the_mushroom_learns_only_after_eating() {
        let mut a = shroomed(None);
        let fresh = learner(&a).clone();
        a.act(&food_view());
        a.pending = Some((Tried::Rest, 40.0, ORIGIN));
        a.feel(&felt(70));
        assert_eq!(*learner(&a), fresh, "learned from a rest");
        ate(&mut a);
        assert_ne!(*learner(&a), fresh, "learned nothing from a meal");
        let (approach, avoid) = a.wired().expect("wired").weights();
        assert!(approach.iter().all(|&w| w == 1.0));
        assert!(avoid.iter().all(|w| (0.0..=1.0).contains(w)));
        a.act(&food_view());
        assert!(a.approach(&food_view()).expect("wired") > 0.0);
    }

    #[test]
    fn a_forecast_meal_teaches_the_mushroom_nothing() {
        let mut a = shroomed(None);
        a.valence.eat[kind(Cell::Food)] = 30.0;
        let fresh = learner(&a).clone();
        ate(&mut a);
        assert_eq!(*learner(&a), fresh);
    }

    #[test]
    fn each_mushroom_route_cut_stops_only_its_row() {
        // 22 cut: no code, no learning, no drive.
        let mut a = shroomed(Some(all_routes().without(Route::ViewToMushroom)));
        let fresh = learner(&a).clone();
        ate(&mut a);
        assert_eq!(*learner(&a), fresh);
        assert_eq!(a.approach(&food_view()), Some(0.0));
        // 23 cut: weights unchanged, but the view is still coded.
        let mut a = shroomed(Some(all_routes().without(Route::RewardToMushroom)));
        ate(&mut a);
        assert_eq!(*learner(&a), fresh);
        // 24 cut: it still learns, and its drive is not added.
        let mut a = shroomed(Some(all_routes().without(Route::Approach)));
        ate(&mut a);
        assert_ne!(*learner(&a), fresh);
        assert_eq!(a.approach(&food_view()), Some(0.0));
        // Behind today's table all three carry, as with every route (D95).
        let mut today = shroomed(Some(Table::today()));
        let mut every = shroomed(Some(all_routes()));
        ate(&mut today);
        ate(&mut every);
        assert_eq!(learner(&today), learner(&every));
        assert_ne!(*learner(&today), fresh);
    }

    #[test]
    fn a_sleeping_mushroom_carries_nothing_and_learns_nothing() {
        use crate::staging::{Rule, Stages};
        let by_hand = shroomed(Some(all_routes().asleep(Region::Mushroom)));
        let staged = shroomed(None).staged(Stages::new(Rule::default()));
        for mut a in [by_hand, staged] {
            let fresh = learner(&a).clone();
            ate(&mut a);
            for r in [
                Route::ViewToMushroom,
                Route::RewardToMushroom,
                Route::Approach,
            ] {
                assert!(!a.carries(r), "{r:?}");
            }
            assert_eq!(*learner(&a), fresh);
        }
    }

    #[test]
    fn forgetting_values_restores_a_fresh_mushroom() {
        let mut a = shroomed(None);
        let fresh = learner(&a).clone();
        ate(&mut a);
        assert_ne!(*learner(&a), fresh);
        a.forget_values();
        assert_eq!(*learner(&a), fresh);
        assert_eq!(a.approach(&food_view()), Some(0.0));
    }

    // Teaching from felt (docs/mushroom-felt, D87, step 1 mark 1).

    fn taught_by(teach: crate::mushroom::Teach, table: Option<Table>) -> Apprentice {
        let a = taught(0.0).mushroom(Wiring { teach, ..small() });
        match table {
            Some(t) => a.routed(t),
            None => a,
        }
    }

    /// A fresh learner taught `reward` once at the food view, by hand.
    fn by_hand(reward: f64) -> Mushroom {
        let mut m = Mushroom::over(small().shape, crate::mushroom::VIEW_FEATURES, small().seed);
        m.learn(&crate::mushroom::percept(&food_view()), reward, 0.2, 1.0);
        m
    }

    #[test]
    fn felt_teaching_sends_felt_over_scale_after_eating() {
        use crate::mushroom::Teach;
        let mut a = taught_by(Teach::Felt, None);
        ate(&mut a); // felt +30
        assert_eq!(*learner(&a), by_hand(30.0 / a.drives.scale));
        let mut a = taught_by(Teach::Forecast, None);
        ate(&mut a); // forecast +24, so +6
        assert_eq!(*learner(&a), by_hand(6.0 / a.drives.scale));
    }

    #[test]
    fn felt_teaching_learns_only_after_eating() {
        let mut a = taught_by(crate::mushroom::Teach::Felt, None);
        let fresh = learner(&a).clone();
        a.act(&food_view());
        a.pending = Some((Tried::Rest, 40.0, ORIGIN));
        a.feel(&felt(70));
        assert_eq!(*learner(&a), fresh);
    }

    #[test]
    fn felt_teaching_learns_from_a_forecast_meal() {
        let mut a = taught_by(crate::mushroom::Teach::Felt, None);
        a.valence.eat[kind(Cell::Food)] = 30.0;
        let fresh = learner(&a).clone();
        ate(&mut a);
        assert_ne!(*learner(&a), fresh);
        let (approach, avoid) = a.wired().expect("wired").weights();
        assert!(avoid.iter().any(|&w| w < 1.0));
        assert!(approach.iter().all(|&w| w == 1.0));
    }

    #[test]
    fn felt_zero_teaches_nothing() {
        let mut a = taught_by(crate::mushroom::Teach::Felt, None);
        let fresh = learner(&a).clone();
        a.act(&food_view());
        a.pending = Some((Tried::Eat(kind(Cell::Food)), 40.0, ORIGIN));
        a.feel(&felt(40));
        assert_eq!(*learner(&a), fresh);
    }

    #[test]
    fn a_cut_reward_route_teaches_nothing_either_way() {
        use crate::mushroom::Teach;
        for teach in [Teach::Forecast, Teach::Felt] {
            let mut a = taught_by(teach, Some(all_routes().without(Route::RewardToMushroom)));
            let fresh = learner(&a).clone();
            ate(&mut a);
            assert_eq!(*learner(&a), fresh, "{teach:?}");
        }
    }
}
