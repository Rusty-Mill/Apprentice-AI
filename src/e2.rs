//! E2: behavioural `Action::Say(Word)` speech production, `D147` + `S_4`
//! behavioural grounding checks, World 1 -> World 2 frozen-link speech transfer,
//! and `D239` outbound stateless frozen-LLM swap + zeroed-link leak mark on top
//! of `D278`'s grounded `Apprentice` defaults (`Concepts`, `Words`, `gaze`,
//! `talk`, `e1`, `e3`, and `Route::ConceptToSpeech` / `Table::speaking()`;
//! card #1737, docs/e2, D129, D145-D148, D151, D239, D279, D280, D287).
//!
//! Off by default (`D1`, `D30`): `Route::ConceptToSpeech` is excluded from
//! `Route::TODAY` / `Table::today()`, `GroundedSettings::PINNED.e2` keeps
//! `spontaneous_rate = 0.0`, and `Apprentice::choose` pushes `Action::Say`
//! only when `Route::ConceptToSpeech` carries and a speaking turn produces
//! `Some(word)`, so default `Apprentice`, `Table::today()`, `caregiver.rs`,
//! `plug.rs`, and all 7 golden hashes stay 100% untouched and byte-identical.

use std::fmt;
use std::io::Cursor;
use std::thread;

use serde::Serialize;

use crate::agent::Agent;
use crate::apprentice::{GroundedSettings, Mind};
use crate::body::{Action, Observation, Said, Word};
use crate::concepts::{self, Concepts, FIRST_STEPS, NEW_STEPS};
use crate::e1::{self, TEACH_PHRASES_A};
use crate::e3;
use crate::gaze::{
    self, S4_PERMS, TEACHER_VOICE, foveated_input, gaze_from_features, gaze_index, view_features,
};
use crate::life::{self, Learner, Setting};
use crate::model::KINDS;
use crate::network::Net;
use crate::physics::SQUARES;
use crate::routing::Table;
use crate::sim::{Event, Sim, SimError};
use crate::talk::{
    CATEGORY_TOKENS, LexicalTranslator, LivePerson, Person, PersonEvent, RandomPerson,
    ScriptedPerson, TalkError, Target, Translator, WordTable, draw_person_vocabulary, translate_in,
    translate_out,
};
use crate::words::{self, CAT_EMPTY, CAT_FOOD, CAT_HAZARD, CAT_WALL, CATEGORIES, Words};
use crate::world::{Cell, Pos};

/// Maximum evenly spaced World 2 waking probe snapshots captured per present
/// attended category `{Food, Wall, Hazard, Empty}` (`<= 100` probes/seed, `D287`).
pub const MAX_CAT_PROBES: usize = 25;

/// Prompted speech turns evaluated per present category on zeroed/lesioned
/// chance controls (`M2b`, `M4.2`, `M4.4`, `D287`).
pub const ZEROED_DRAWS_PER_CAT: usize = 100;

/// Ceiling on 4-word zeroed/lesioned forced-turn accuracy (`1 / 4 = 0.25` chance, `D280`, `D287`).
pub const ZERO_LINK_CEILING: f64 = 0.45;

/// Default turn urge for a triggered E2 speaking turn (`D287`).
pub const DEFAULT_SAY_URGE: f64 = 10.0;

const RELABEL_OFFSET: u8 = 73;

/// Behavioural E2 speech-production settings (`D280`, `D287`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Settings {
    /// Probability in `[0.0, 1.0]` of initiating an unprompted speaking turn on
    /// an awake step when [`crate::routing::Route::ConceptToSpeech`] carries.
    pub spontaneous_rate: f64,
    /// Utility given to `Action::Say(word)` on an active speaking turn (`D280`, `D287`).
    pub say_urge: f64,
}

impl Settings {
    /// Silent unless explicitly prompted (`spontaneous_rate = 0.0`), used inside
    /// [`GroundedSettings::PINNED`] and [`crate::talk::TalkSettings::PINNED`] (`D30`, `D287`).
    pub const OFF: Self = Self {
        spontaneous_rate: 0.0,
        say_urge: DEFAULT_SAY_URGE,
    };

    /// Frozen candidate chosen on spent seeds `101-110` under `D287`'s pre-registered rule.
    pub const PINNED: Self = Self {
        spontaneous_rate: 0.0,
        say_urge: DEFAULT_SAY_URGE,
    };
}

impl Default for Settings {
    fn default() -> Self {
        Self::OFF
    }
}

/// Complete two-world bush evaluation parameters for card `#1737` (`D280`, `D287`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Life {
    pub concepts: concepts::Settings,
    pub words: words::Settings,
    pub gaze: gaze::Settings,
    pub e1: e1::Settings,
    pub e3: e3::Settings,
    pub e2: Settings,
    pub first: usize,
    pub new: usize,
}

impl Life {
    /// Frozen candidate life for card `#1737` (`D248`, `D253`, `D256`, `D263`, `D265`, `D287`).
    pub const PINNED: Self = Self {
        concepts: concepts::Settings::PINNED,
        words: words::Settings::PINNED,
        gaze: gaze::Settings::PINNED,
        e1: e1::Settings::PINNED,
        e3: e3::Settings::PINNED,
        e2: Settings::PINNED,
        first: FIRST_STEPS,
        new: NEW_STEPS,
    };
}

/// Errors from running or inspecting card `#1737`.
#[derive(Debug)]
pub enum E2Error {
    Sim(SimError),
    Concepts(concepts::Error),
    Talk(TalkError),
    Probe(String),
}

impl fmt::Display for E2Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sim(e) => write!(f, "{e}"),
            Self::Concepts(e) => write!(f, "{e}"),
            Self::Talk(e) => write!(f, "{e}"),
            Self::Probe(s) => write!(f, "E2 probe failed: {s}"),
        }
    }
}

impl std::error::Error for E2Error {}

impl From<SimError> for E2Error {
    fn from(e: SimError) -> Self {
        Self::Sim(e)
    }
}

impl From<concepts::Error> for E2Error {
    fn from(e: concepts::Error) -> Self {
        Self::Concepts(e)
    }
}

impl From<TalkError> for E2Error {
    fn from(e: TalkError) -> Self {
        Self::Talk(e)
    }
}

fn cell_category(cell: Cell) -> usize {
    match cell {
        Cell::Food => CAT_FOOD,
        Cell::Wall => CAT_WALL,
        Cell::Hazard => CAT_HAZARD,
        Cell::Empty => CAT_EMPTY,
    }
}

/// Builds [`GroundedSettings`] for `life` (`D287`).
pub fn grounded_settings(life: Life) -> GroundedSettings {
    GroundedSettings {
        concepts: life.concepts,
        words: life.words,
        gaze: life.gaze,
        e1: life.e1,
        e3: life.e3,
        e2: life.e2,
    }
}

/// Builds an [`Learner`] (`Apprentice<Memory>`) routed via [`Table::speaking`] (`D287`).
pub fn speaking_mind(seed: u64, life: Life) -> Learner {
    Setting {
        grounded: Some(grounded_settings(life)),
        ..Setting::default()
    }
    .mind(seed)
    .routed(Table::speaking())
}

fn select_evenly_spaced_indices(len: usize, cap: usize) -> Vec<usize> {
    if len == 0 || cap == 0 {
        return Vec::new();
    }
    let count = len.min(cap);
    (0..count).map(|k| k * len / count).collect()
}

#[derive(Debug, Clone, Copy)]
struct ProbeObs {
    obs: Observation,
    salt: u64,
}

type VerbalSnapshot = (Net, Concepts, Words);

struct UpbringingRun {
    end_mind: Learner,
    frozen_w1: VerbalSnapshot,
    w1_utts: Vec<Option<Word>>,
    w2_utts: Vec<Option<Word>>,
    w1_cats: Vec<Option<usize>>,
    w2_cats: Vec<Option<usize>>,
    w2_all_obs: Vec<(usize, Observation)>,
    probes_by_cat: [Vec<ProbeObs>; CATEGORIES],
    spontaneous_says: u64,
    unheard_spontaneous: bool,
    sleeps: u64,
    meals: u64,
}

fn snapshot_verbal(mind: &Learner) -> Result<VerbalSnapshot, E2Error> {
    let g = mind
        .grounded_state()
        .ok_or_else(|| E2Error::Probe("speaking mind missing Grounded state".into()))?;
    Ok((g.net().clone(), g.concepts().clone(), g.words().clone()))
}

fn run_scripted_upbringing(
    seed: u64,
    life: Life,
    vocab: [Word; CATEGORIES],
    unspoken: Word,
) -> Result<UpbringingRun, E2Error> {
    let cfg = life::bushes();
    let mut sim1 = Sim::new(cfg.clone(), seed)?;
    let mut mind = speaking_mind(seed, life);
    mind.new_world();
    let mut person = ScriptedPerson::new(seed, life.gaze.uniform_rate).with_vocab(vocab);

    let mut w1_utts = Vec::with_capacity(life.first);
    let mut w1_cats = Vec::with_capacity(life.first);
    let mut sleeps = 0u64;
    let mut meals = 0u64;
    let mut spontaneous_says = 0u64;
    let mut unheard_spontaneous = false;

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
        let action = mind.act(&obs);
        if let Action::Say(w) = action {
            spontaneous_says += 1;
            if w == unspoken {
                unheard_spontaneous = true;
            }
        }
        let outcome = sim1.step(action);
        mind.feel(&outcome);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }

    let frozen_w1 = snapshot_verbal(&mind)?;

    let mut sim2 = Sim::new(cfg, seed.wrapping_add(10_000))?;
    mind.new_world();
    let mut w2_utts = Vec::with_capacity(life.new);
    let mut w2_cats = Vec::with_capacity(life.new);
    let mut w2_all_obs = Vec::with_capacity(life.new);
    let mut raw_by_cat: [Vec<(usize, Observation)>; CATEGORIES] =
        std::array::from_fn(|_| Vec::new());

    for w2_step in 0..life.new {
        let obs = sim2.observe();
        let (g_slot, _) = gaze_index(&obs.view);
        let cat = cell_category(obs.view[g_slot]);
        raw_by_cat[cat].push((w2_step, obs));
        w2_all_obs.push((cat, obs));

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
        let action = mind.act(&obs);
        if let Action::Say(w) = action {
            spontaneous_says += 1;
            if w == unspoken {
                unheard_spontaneous = true;
            }
        }
        let outcome = sim2.step(action);
        mind.feel(&outcome);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }

    let probes_by_cat: [Vec<ProbeObs>; CATEGORIES] = std::array::from_fn(|cat| {
        let list = &raw_by_cat[cat];
        select_evenly_spaced_indices(list.len(), MAX_CAT_PROBES)
            .into_iter()
            .enumerate()
            .map(|(ord, idx)| {
                let (w2_step, mut obs) = list[idx];
                obs.offset = Pos {
                    x: 1_000 + (cat as i32) * 200 + (ord as i32) * 5,
                    y: 1_000,
                };
                ProbeObs {
                    obs,
                    salt: ((w2_step as u64) << 8) ^ (cat as u64 * 31) ^ (ord as u64),
                }
            })
            .collect()
    });

    Ok(UpbringingRun {
        end_mind: mind,
        frozen_w1,
        w1_utts,
        w2_utts,
        w1_cats,
        w2_cats,
        w2_all_obs,
        probes_by_cat,
        spontaneous_says,
        unheard_spontaneous,
        sleeps,
        meals,
    })
}

fn run_person_upbringing(
    seed: u64,
    life: Life,
    person: &mut dyn Person,
) -> Result<(Learner, VerbalSnapshot), E2Error> {
    let cfg = life::bushes();
    let mut sim1 = Sim::new(cfg.clone(), seed)?;
    let mut mind = speaking_mind(seed, life);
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
        let action = mind.act(&obs);
        let outcome = sim1.step(action);
        mind.feel(&outcome);
    }

    let frozen_w1 = snapshot_verbal(&mind)?;

    let mut sim2 = Sim::new(cfg, seed.wrapping_add(10_000))?;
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
        let action = mind.act(&obs);
        let outcome = sim2.step(action);
        mind.feel(&outcome);
    }

    Ok((mind, frozen_w1))
}

fn probe_say_action(base: &Learner, obs: &Observation, turn_salt: u64, freeze: bool) -> Action {
    let mut m = base.clone();
    m.new_world();
    if let Some(g) = m.grounded_mut() {
        g.set_freeze_verbal(freeze);
    }
    m.set_speech_turn(turn_salt);
    m.prompt_say();
    m.act(obs)
}

fn foveal_concept(mind: &Learner, obs: &Observation) -> Option<usize> {
    let g = mind.grounded_state()?;
    let set = g.settings();
    let (g_slot, _) = gaze_index(&obs.view);
    let x_fov = foveated_input(
        &obs.view,
        Observation::view_delta(g_slot),
        set.gaze.focus,
        set.gaze.surround,
    );
    let h_fov = g.net().hidden(&x_fov);
    g.concepts().nearest(&h_fov)
}

#[derive(Debug, Clone)]
struct DirectScore {
    acc_macro: f64,
    cat_acc: [Option<f64>; CATEGORIES],
    actions: [Vec<Action>; CATEGORIES],
}

fn macro_mean(xs: &[Option<f64>; CATEGORIES]) -> f64 {
    let (sum, n) = xs
        .iter()
        .flatten()
        .fold((0.0, 0usize), |(s, n), &v| (s + v, n + 1));
    if n > 0 { sum / (n as f64) } else { 0.0 }
}

fn score_direct(
    mind: &Learner,
    probes: &[Vec<ProbeObs>; CATEGORIES],
    vocab: &[Word; CATEGORIES],
    freeze: bool,
) -> DirectScore {
    let mut cat_acc = [None; CATEGORIES];
    let actions: [Vec<Action>; CATEGORIES] = std::array::from_fn(|cat| {
        let list = &probes[cat];
        if list.is_empty() {
            return Vec::new();
        }
        let mut hits = 0usize;
        let mut acts = Vec::with_capacity(list.len());
        for p in list {
            let act = probe_say_action(mind, &p.obs, p.salt, freeze);
            if act == Action::Say(vocab[cat]) {
                hits += 1;
            }
            acts.push(act);
        }
        cat_acc[cat] = Some(hits as f64 / (list.len() as f64));
        acts
    });
    DirectScore {
        acc_macro: macro_mean(&cat_acc),
        cat_acc,
        actions,
    }
}

fn score_zeroed_direct_category(mind: &Learner, list: &[ProbeObs], expected: Word) -> Option<f64> {
    if list.is_empty() {
        return None;
    }
    let draws = ZEROED_DRAWS_PER_CAT.max(list.len());
    let mut hits = 0usize;
    for i in 0..draws {
        let p = &list[i % list.len()];
        let salt = p.salt.wrapping_add((i as u64).wrapping_mul(1_000_003));
        if probe_say_action(mind, &p.obs, salt, true) == Action::Say(expected) {
            hits += 1;
        }
    }
    Some(hits as f64 / (draws as f64))
}

fn score_zeroed_direct_macro(
    mind: &Learner,
    probes: &[Vec<ProbeObs>; CATEGORIES],
    vocab: &[Word; CATEGORIES],
) -> f64 {
    let cat_acc: [Option<f64>; CATEGORIES] =
        std::array::from_fn(|cat| score_zeroed_direct_category(mind, &probes[cat], vocab[cat]));
    macro_mean(&cat_acc)
}

fn swapped_round_trip_hit(
    act: Action,
    cat: usize,
    table: &WordTable,
    translator_b: &dyn Translator,
) -> Result<bool, E2Error> {
    let Action::Say(word) = act else {
        return Ok(false);
    };
    let Some(tok) = table.token(word) else {
        return Ok(false);
    };
    let phrased = translate_out(translator_b, tok).map_err(TalkError::Translate)?;
    let back = translate_in(translator_b, &phrased).map_err(TalkError::Translate)?;
    Ok(back.len() == 1 && back[0] == CATEGORY_TOKENS[cat])
}

fn score_swapped_outbound(
    mind: &Learner,
    probes: &[Vec<ProbeObs>; CATEGORIES],
    table: &WordTable,
    translator_b: &dyn Translator,
    zeroed_draws: bool,
) -> Result<f64, E2Error> {
    let mut cat_acc = [None; CATEGORIES];
    for (cat, list) in probes.iter().enumerate() {
        if list.is_empty() {
            continue;
        }
        let draws = if zeroed_draws {
            ZEROED_DRAWS_PER_CAT.max(list.len())
        } else {
            list.len()
        };
        let mut hits = 0usize;
        for i in 0..draws {
            let p = &list[i % list.len()];
            let salt = if zeroed_draws {
                p.salt.wrapping_add((i as u64).wrapping_mul(1_000_003))
            } else {
                p.salt
            };
            let act = probe_say_action(mind, &p.obs, salt, true);
            if swapped_round_trip_hit(act, cat, table, translator_b)? {
                hits += 1;
            }
        }
        cat_acc[cat] = Some(hits as f64 / (draws as f64));
    }
    Ok(macro_mean(&cat_acc))
}

fn same_opt_bits(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x.to_bits() == y.to_bits(),
        (None, None) => true,
        _ => false,
    }
}

fn same_slice_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

pub(crate) fn non_lesioned_weights_spared(before: &Words, after: &Words, lesioned: Word) -> bool {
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
        if ra[lw] != 0.0 || after.production_score(c, lesioned) != 0.0 {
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
        if !same_slice_bits(before.w2c_row(word), after.w2c_row(word)) {
            return false;
        }
    }
    true
}

fn check_single_word_lesion(
    honest_mind: &Learner,
    honest_scores: &DirectScore,
    probes: &[Vec<ProbeObs>; CATEGORIES],
    vocab: &[Word; CATEGORIES],
    lesioned_cat: usize,
) -> bool {
    let lesioned_word = vocab[lesioned_cat];
    let Some(before_g) = honest_mind.grounded_state() else {
        return false;
    };
    let before_words = before_g.words();

    let mut after_mind = honest_mind.clone();
    let Some(after_g) = after_mind.grounded_mut() else {
        return false;
    };
    after_g.words_mut().zero_word(lesioned_word);
    if !non_lesioned_weights_spared(
        before_words,
        after_mind.grounded_state().unwrap().words(),
        lesioned_word,
    ) {
        return false;
    }

    if let Some(lesioned_acc) =
        score_zeroed_direct_category(&after_mind, &probes[lesioned_cat], lesioned_word)
        && lesioned_acc > ZERO_LINK_CEILING
    {
        return false;
    }

    let after_scores = score_direct(&after_mind, probes, vocab, true);
    for (cat, list) in probes.iter().enumerate() {
        if cat == lesioned_cat {
            continue;
        }
        if let (Some(before_acc), Some(after_acc)) =
            (honest_scores.cat_acc[cat], after_scores.cat_acc[cat])
            && after_acc + 1e-12 < before_acc
        {
            return false;
        }
        for (idx, p) in list.iter().enumerate() {
            let act_before = honest_scores.actions[cat][idx];
            let act_after = after_scores.actions[cat][idx];
            if let Action::Say(w_hon) = act_before
                && w_hon != lesioned_word
                && let Some(c_fov) = foveal_concept(honest_mind, &p.obs)
                && before_words.production_score(c_fov, w_hon) > 0.0
                && act_after != act_before
            {
                return false;
            }
        }
    }
    true
}

pub(crate) fn foveated_from_raw_features(
    feats: &[[f64; KINDS]; SQUARES],
    delta: (i32, i32),
    focus: f64,
    surround: f64,
) -> Vec<f64> {
    let (dx, dy) = delta;
    let mut x = Vec::with_capacity(SQUARES * KINDS + 6);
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
            x.extend(feats[src].map(|u| u * scale));
        } else {
            x.extend([0.0; KINDS]);
        }
    }
    x.extend([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    x
}

fn check_s4_channel_symmetry(w2_obs: &[(usize, Observation)], gaze_set: gaze::Settings) -> bool {
    for &(_, obs) in w2_obs {
        let base_feats = view_features(&obs.view);
        let base_gaze = gaze_from_features(&base_feats);
        let g_delta = Observation::view_delta(base_gaze.0);
        let base_x = foveated_input(&obs.view, g_delta, gaze_set.focus, gaze_set.surround);
        for perm in S4_PERMS {
            let perm_feats: [[f64; KINDS]; SQUARES] =
                base_feats.map(|f| [f[perm[0]], f[perm[1]], f[perm[2]], f[perm[3]]]);
            if gaze_from_features(&perm_feats) != base_gaze {
                return false;
            }
            let perm_x =
                foveated_from_raw_features(&perm_feats, g_delta, gaze_set.focus, gaze_set.surround);
            for j in 0..SQUARES {
                let b = &base_x[j * KINDS..(j + 1) * KINDS];
                let p = &perm_x[j * KINDS..(j + 1) * KINDS];
                let expected = [b[perm[0]], b[perm[1]], b[perm[2]], b[perm[3]]];
                if !same_slice_bits(p, &expected) {
                    return false;
                }
            }
            if !same_slice_bits(&perm_x[SQUARES * KINDS..], &base_x[SQUARES * KINDS..]) {
                return false;
            }
        }
    }
    true
}

pub(crate) fn run_default_bush_learner(
    seed: u64,
    first: usize,
    new: usize,
) -> Result<(Learner, u64, u64), E2Error> {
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

pub(crate) fn check_default_off_bit_identity(
    seed: u64,
    life: Life,
    default_mind: &Learner,
    default_sleeps: u64,
    default_meals: u64,
) -> Result<bool, E2Error> {
    let cfg = life::bushes();
    let mut sim1 = Sim::new(cfg.clone(), seed)?;
    let mut mind = Setting {
        grounded: Some(grounded_settings(life)),
        ..Setting::default()
    }
    .mind(seed)
    .routed(Table::today());
    mind.new_world();

    let mut sleeps = 0u64;
    let mut meals = 0u64;
    for step_i in 0..life.first {
        if step_i % 50 == 0 {
            // Even an explicit prompt_say() must be a total no-op behind Table::today()!
            mind.prompt_say();
        }
        let obs = sim1.observe();
        let action = mind.act(&obs);
        if matches!(action, Action::Say(_)) {
            return Ok(false);
        }
        let outcome = sim1.step(action);
        mind.feel(&outcome);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }

    let mut sim2 = Sim::new(cfg, seed.wrapping_add(10_000))?;
    mind.new_world();
    for step_i in 0..life.new {
        if step_i % 50 == 0 {
            mind.prompt_say();
        }
        let obs = sim2.observe();
        let action = mind.act(&obs);
        if matches!(action, Action::Say(_)) {
            return Ok(false);
        }
        let outcome = sim2.step(action);
        mind.feel(&outcome);
        sleeps += u64::from(outcome.slept);
        meals += u64::from(outcome.event == Event::Ate);
    }

    if sleeps != default_sleeps
        || meals != default_meals
        || mind.surprise().to_bits() != default_mind.surprise().to_bits()
        || mind.place() != default_mind.place()
    {
        return Ok(false);
    }
    let (Some(g_a), Some(g_b)) = (mind.grounded_state(), default_mind.grounded_state()) else {
        return Ok(false);
    };
    if !same_slice_bits(&g_a.net().params(), &g_b.net().params()) {
        return Ok(false);
    }
    for dy in -10..=10 {
        for dx in -10..=10 {
            let p = Pos { x: dx, y: dy };
            if mind.believes(p) != default_mind.believes(p) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// One seed's complete offline summary across M1-M5 (`D280`, `D287`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SeedRow {
    pub seed: u64,
    pub spontaneous_rate: f64,
    pub say_urge: f64,
    /// World 1 and World 2 lengths in steps, so shards of different lives never pool.
    pub first: usize,
    pub new: usize,
    pub concepts: usize,
    pub heard_words: usize,
    pub probe_count: usize,
    pub spontaneous_says: u64,
    pub acc_honest: f64,
    pub acc_food: f64,
    pub acc_wall: f64,
    pub acc_random: f64,
    pub acc_swapped: f64,
    pub acc_swapped_leak: f64,
    pub frozen_honest: f64,
    pub frozen_random: f64,
    pub sleeps_e2: u64,
    pub sleeps_default: u64,
    pub meals_e2: u64,
    pub meals_default: u64,
    pub swapped_leak_ok: bool,
    pub grounded: bool,
    pub bit_identical: bool,
}

impl SeedRow {
    /// M1b paired behavioural production lift over `RandomPerson` control.
    pub fn lift_random(&self) -> f64 {
        self.acc_honest - self.acc_random
    }

    /// M3 paired World 1 -> World 2 frozen-link speech lift.
    pub fn frozen_lift(&self) -> f64 {
        self.frozen_honest - self.frozen_random
    }

    /// M5a paired raw upbringing sleep difference `sleeps_e2 - sleeps_default`.
    pub fn sleep_diff(&self) -> f64 {
        self.sleeps_e2 as f64 - self.sleeps_default as f64
    }
}

/// Single-seed JSON inspection report written to `DIR/e2.json`.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub row: SeedRow,
    pub relabel_acc: f64,
    pub food_lesion_acc: Option<f64>,
    pub wall_lesion_acc: Option<f64>,
    pub scripted_leak_acc: f64,
}

/// Evaluates one seed across all five pinned `#1737` marks (`D280`, `D287`).
pub fn inspect_with_translators(
    seed: u64,
    life: Life,
    translator_a: &dyn Translator,
    translator_b: &dyn Translator,
) -> Result<Report, E2Error> {
    let (vocab, unspoken) = draw_person_vocabulary(seed);

    // 1. Honest shared-attention upbringing & World 2 probe capture.
    let honest_run = run_scripted_upbringing(seed, life, vocab, unspoken)?;
    let probes = &honest_run.probes_by_cat;
    let probe_count: usize = probes.iter().map(Vec::len).sum();
    let honest_scores = score_direct(&honest_run.end_mind, probes, &vocab, true);

    // 2. Paired RandomPerson control upbringing.
    let mut random_person =
        RandomPerson::from_utterances(seed, honest_run.w1_utts.clone(), honest_run.w2_utts.clone());
    let (random_mind, frozen_random_w1) = run_person_upbringing(seed, life, &mut random_person)?;
    let random_scores = score_direct(&random_mind, probes, &vocab, true);

    // 3. M3: World 1 -> World 2 frozen-link speech transfer.
    let mut frozen_honest_mind = honest_run.end_mind.clone();
    {
        let (n, c, w) = honest_run.frozen_w1.clone();
        frozen_honest_mind
            .grounded_mut()
            .unwrap()
            .replace_perceptual_verbal(n, c, w);
    }
    let frozen_honest_scores = score_direct(&frozen_honest_mind, probes, &vocab, true);

    let mut frozen_random_mind = random_mind.clone();
    {
        let (n, c, w) = frozen_random_w1;
        frozen_random_mind
            .grounded_mut()
            .unwrap()
            .replace_perceptual_verbal(n, c, w);
    }
    let frozen_random_scores = score_direct(&frozen_random_mind, probes, &vocab, true);

    // 4. M2 (`D239`): Teach via `LivePerson` + `Translator A`, then render & re-parse
    // every emitted `Action::Say(w)` outbound through stateless `Translator B`.
    let mut script_lines = String::new();
    for &c in honest_run.w1_cats.iter().chain(&honest_run.w2_cats) {
        match c {
            Some(cat) => {
                script_lines.push_str(TEACH_PHRASES_A[cat]);
                script_lines.push('\n');
            }
            None => script_lines.push_str(":step\n"),
        }
    }
    let mut word_table = WordTable::new();
    let (taught_a_mind, _) = {
        let mut live_a = LivePerson::new(Cursor::new(script_lines), translator_a, &mut word_table);
        run_person_upbringing(seed, life, &mut live_a)?
    };
    let acc_swapped =
        score_swapped_outbound(&taught_a_mind, probes, &word_table, translator_b, false)?;

    let mut leaked_a_mind = taught_a_mind.clone();
    leaked_a_mind.grounded_mut().unwrap().words_mut().zero_all();
    let acc_swapped_leak =
        score_swapped_outbound(&leaked_a_mind, probes, &word_table, translator_b, true)?;
    let swapped_leak_ok = acc_swapped_leak <= ZERO_LINK_CEILING;

    // 5. M4: Five deterministic D147 + S_4 behavioural grounding checks.
    // M4.1 Birth Word(u8) relabel bit-identity.
    let vocab_rel = vocab.map(|w| Word(w.0.wrapping_add(RELABEL_OFFSET)));
    let unspoken_rel = Word(unspoken.0.wrapping_add(RELABEL_OFFSET));
    let relabel_run = run_scripted_upbringing(seed, life, vocab_rel, unspoken_rel)?;
    let relabel_scores = score_direct(&relabel_run.end_mind, probes, &vocab_rel, true);
    let relabel_actions_ok = (0..CATEGORIES).all(|cat| {
        honest_scores.actions[cat].len() == relabel_scores.actions[cat].len()
            && honest_scores.actions[cat]
                .iter()
                .zip(&relabel_scores.actions[cat])
                .all(|(&a_h, &a_r)| match (a_h, a_r) {
                    (Action::Say(wh), Action::Say(wr)) => {
                        wr == Word(wh.0.wrapping_add(RELABEL_OFFSET))
                    }
                    _ => a_h == a_r,
                })
    });
    let relabel_ok = relabel_run.sleeps == honest_run.sleeps
        && relabel_run.meals == honest_run.meals
        && relabel_scores.acc_macro.to_bits() == honest_scores.acc_macro.to_bits()
        && (0..CATEGORIES)
            .all(|k| same_opt_bits(relabel_scores.cat_acc[k], honest_scores.cat_acc[k]))
        && relabel_actions_ok;

    // M4.2 Single-word lesion (`zero_word(Food)` & `zero_word(Wall)`).
    let mut food_lesioned = honest_run.end_mind.clone();
    food_lesioned
        .grounded_mut()
        .unwrap()
        .words_mut()
        .zero_word(vocab[CAT_FOOD]);
    let food_lesion_acc =
        score_zeroed_direct_category(&food_lesioned, &probes[CAT_FOOD], vocab[CAT_FOOD]);

    let mut wall_lesioned = honest_run.end_mind.clone();
    wall_lesioned
        .grounded_mut()
        .unwrap()
        .words_mut()
        .zero_word(vocab[CAT_WALL]);
    let wall_lesion_acc =
        score_zeroed_direct_category(&wall_lesioned, &probes[CAT_WALL], vocab[CAT_WALL]);

    let lesion_ok = check_single_word_lesion(
        &honest_run.end_mind,
        &honest_scores,
        probes,
        &vocab,
        CAT_FOOD,
    ) && check_single_word_lesion(
        &honest_run.end_mind,
        &honest_scores,
        probes,
        &vocab,
        CAT_WALL,
    );

    // M4.3 Unheard Word never spoken (`0` emissions).
    let honest_words = honest_run.end_mind.grounded_state().unwrap().words();
    let unheard_probe_emitted = honest_scores
        .actions
        .iter()
        .flatten()
        .any(|&a| a == Action::Say(unspoken));
    let unheard_ok =
        !honest_words.heard(unspoken) && !honest_run.unheard_spontaneous && !unheard_probe_emitted;

    // M4.4 Scripted Words::zero_all() leak control.
    let mut scripted_leak_mind = honest_run.end_mind.clone();
    scripted_leak_mind
        .grounded_mut()
        .unwrap()
        .words_mut()
        .zero_all();
    let scripted_leak_acc = score_zeroed_direct_macro(&scripted_leak_mind, probes, &vocab);
    let scripted_leak_ok = scripted_leak_acc <= ZERO_LINK_CEILING;

    // M4.5 24/24 S_4 sensory-channel permutation invariance.
    let s4_ok = check_s4_channel_symmetry(&honest_run.w2_all_obs, life.gaze);

    let grounded = relabel_ok && lesion_ok && unheard_ok && scripted_leak_ok && s4_ok;

    // 6. M5: Default-brain bush baseline (sleeps guard + D30 Table::today() bit-identity).
    let (default_mind, sleeps_default, meals_default) =
        run_default_bush_learner(seed, life.first, life.new)?;
    let bit_identical =
        check_default_off_bit_identity(seed, life, &default_mind, sleeps_default, meals_default)?;

    let g_end = honest_run.end_mind.grounded_state().unwrap();
    let row = SeedRow {
        seed,
        spontaneous_rate: life.e2.spontaneous_rate,
        say_urge: life.e2.say_urge,
        first: life.first,
        new: life.new,
        concepts: g_end.concepts().list().len(),
        heard_words: g_end.words().heard_order().len(),
        probe_count,
        spontaneous_says: honest_run.spontaneous_says,
        acc_honest: honest_scores.acc_macro,
        acc_food: honest_scores.cat_acc[CAT_FOOD].unwrap_or(1.0),
        acc_wall: honest_scores.cat_acc[CAT_WALL].unwrap_or(1.0),
        acc_random: random_scores.acc_macro,
        acc_swapped,
        acc_swapped_leak,
        frozen_honest: frozen_honest_scores.acc_macro,
        frozen_random: frozen_random_scores.acc_macro,
        sleeps_e2: honest_run.sleeps,
        sleeps_default,
        meals_e2: honest_run.meals,
        meals_default,
        swapped_leak_ok,
        grounded,
        bit_identical,
    };

    Ok(Report {
        row,
        relabel_acc: relabel_scores.acc_macro,
        food_lesion_acc,
        wall_lesion_acc,
        scripted_leak_acc,
    })
}

/// Evaluates one seed with distinct stateless `LexicalTranslator` instances A and B.
pub fn inspect(seed: u64, life: Life) -> Result<Report, E2Error> {
    let translator_a = LexicalTranslator::with_template("there is {word}");
    let translator_b = LexicalTranslator::with_template("i see {word}");
    inspect_with_translators(seed, life, &translator_a, &translator_b)
}

/// Evaluates `seeds` in parallel across `available_parallelism()`, returning rows in `seeds` order.
pub fn evaluate_seeds(seeds: &[u64], life: Life) -> Result<Vec<SeedRow>, E2Error> {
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
    thread::scope(|s| -> Result<(), E2Error> {
        let mut handles = Vec::new();
        for chunk in seeds.chunks(chunk_size) {
            handles.push(s.spawn(move || -> Result<Vec<SeedRow>, E2Error> {
                let mut out = Vec::with_capacity(chunk.len());
                for &seed in chunk {
                    out.push(inspect(seed, life)?.row);
                }
                Ok(out)
            }));
        }
        for h in handles {
            let part = h.join().expect("e2 worker panicked")?;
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
    fn short_e2_bush_life_passes_production_swap_grounding_and_bit_identity() {
        let life = Life {
            first: 800,
            new: 300,
            ..Life::PINNED
        };
        let rep = inspect(101, life).unwrap();
        let r = rep.row;
        assert!(r.acc_honest >= 0.75, "acc_honest={}", r.acc_honest);
        assert!(r.lift_random() >= 0.30, "lift_random={}", r.lift_random());
        assert!(r.acc_swapped >= 0.75, "acc_swapped={}", r.acc_swapped);
        assert!(r.swapped_leak_ok, "acc_swapped_leak={}", r.acc_swapped_leak);
        assert!(r.frozen_lift() >= 0.25, "frozen_lift={}", r.frozen_lift());
        assert!(r.grounded, "5/5 D147 + S_4 checks must hold");
        assert!(
            r.bit_identical,
            "Table::today() default-off bit-identity must hold"
        );
    }
}
