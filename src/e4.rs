//! Grounded requests and local caregiver credit (D289, D290).
use crate::{
    body::{Observation, Word},
    concepts::Concepts,
    e3::foveated_belief_input,
    gaze::foveated_input,
    model::{Belief, WorldModel, kind},
    network::Net,
    words::Words,
    world::{Cell, Dir, Pos},
};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct State {
    pub base: Option<f64>,
    pub voice: u8,
    pub before: f64,
    pub now: f64,
    // (learned worth, eligibility) in deterministic speaker order.
    speakers: BTreeMap<u8, (f64, f64)>,
}
impl State {
    pub fn gain(&self) -> f64 {
        (self.base.unwrap_or(0.5) + self.speakers.get(&self.voice).map_or(0., |x| x.0)).max(0.)
    }
    pub fn clear(&mut self) {
        self.speakers.clear();
        self.reset_episode();
    }
    pub fn reset_episode(&mut self) {
        self.before = 0.;
        self.now = 0.;
        for (_, t) in self.speakers.values_mut() {
            *t = 0.;
        }
    }
    pub fn decay(&mut self) {
        for (_, t) in self.speakers.values_mut() {
            *t *= 0.9;
        }
    }
    pub fn credit(&mut self, credit: f64) {
        let (_, t) = self.speakers.entry(self.voice).or_default();
        *t = (*t + credit).min(1.);
    }
    pub fn learn(&mut self, reward: f64, gain: f64) {
        for (worth, t) in self.speakers.values_mut() {
            crate::neuromod::learn(worth, 0.05, gain, -reward, *t);
        }
    }
    pub fn same_bits(&self, other: &Self) -> bool {
        let bits = |(&v, &(w, t)): (&u8, &(f64, f64))| (v, w.to_bits(), t.to_bits());
        self.voice == other.voice
            && self.base.map(f64::to_bits) == other.base.map(f64::to_bits)
            && self.before.to_bits() == other.before.to_bits()
            && self.now.to_bits() == other.now.to_bits()
            && self
                .speakers
                .iter()
                .map(bits)
                .eq(other.speakers.iter().map(bits))
    }
}
pub(crate) struct Projection<'a, M> {
    pub net: &'a Net,
    pub concepts: &'a Concepts,
    pub words: &'a Words,
    pub model: &'a M,
    pub view: bool,
    pub forecast: bool,
}
impl<M: WorldModel> Projection<'_, M> {
    pub fn bonuses(
        &self,
        obs: &Observation,
        known: &[(Pos, Belief)],
        word: Word,
        gain: f64,
    ) -> Option<HashMap<Pos, f64>> {
        if gain <= 0. || !self.words.heard(word) {
            return None;
        }
        let visible = |p: Pos| {
            let (x, y) = (p.x - obs.offset.x, p.y - obs.offset.y);
            (self.view && x.abs() <= 1 && y.abs() <= 1)
                .then(|| obs.view[((y + 1) * 3 + x + 1) as usize])
        };
        let blocked = |p| {
            visible(p).map_or_else(
                || self.forecast && self.model.predict(p)[kind(Cell::Wall)] > 0.5,
                |c| c == Cell::Wall,
            )
        };
        let score = |x: &[f64]| {
            self.concepts
                .nearest(&self.net.hidden(x))
                .map_or(0., |c| self.words.match_concept(word, c))
        };
        // Equal belief vectors share a foveal input with zero surround.
        let mut cache = HashMap::new();
        let mut scores = Vec::new();
        for &(p, b) in known {
            if visible(p).is_none() {
                let r = *cache
                    .entry(b.map(f64::to_bits))
                    .or_insert_with(|| score(&foveated_belief_input(&b, &[None; 9], 3., 0.)));
                scores.push((p, r));
            }
        }
        if self.view {
            for i in 0..9 {
                let d = Observation::view_delta(i);
                scores.push((
                    obs.offset.shift(d.0, d.1),
                    score(&foveated_input(&obs.view, d, 3., 0.)),
                ));
            }
        }
        if scores.is_empty() {
            return None;
        }
        scores.sort_by_key(|(p, _)| (p.y, p.x));
        let mean = scores.iter().map(|x| x.1).sum::<f64>() / scores.len() as f64;
        let mut b = HashMap::<Pos, f64>::new();
        for (p, r) in scores {
            if r <= mean {
                continue;
            }
            let mut project = |q| {
                let v = b.entry(q).or_default();
                *v = v.max(gain * (r - mean));
            };
            if blocked(p) {
                for d in Dir::ALL {
                    let q = p.step(d);
                    if !blocked(q) {
                        project(q);
                    }
                }
            } else {
                project(p);
            }
        }
        (!b.is_empty()).then_some(b)
    }
}

// Spent-seed tuning only. A fresh judge needs an explicit allocation.
use crate::{
    agent::Agent,
    body::Said,
    caregiver::{self, Remedy},
    e2,
    gaze::{self, TEACHER_VOICE},
    life::{self, Learner, Setting},
    routing::Table,
    sim::{Event, Sim},
    talk::{
        self, CATEGORY_TOKENS, CareBody, LivePerson, Person, PersonEvent, ScriptedPerson, Target,
        Translator, WordTable,
    },
    words::{CAT_EMPTY, CAT_FOOD, CAT_WALL},
};
const KINDS: [Cell; 3] = [Cell::Food, Cell::Wall, Cell::Empty];
const CATS: [usize; 3] = [CAT_FOOD, CAT_WALL, CAT_EMPTY];
pub const GRID: [f64; 3] = [0.1, 0.5, 1.0];

fn reached(obs: &Observation, kind: Cell) -> bool {
    if kind == Cell::Wall {
        Dir::ALL.iter().any(|&d| obs.toward(d) == Cell::Wall)
    } else {
        obs.here() == kind
    }
}
fn eligible(m: &Learner, obs: &Observation, k: Cell) -> bool {
    !reached(obs, k)
        && (obs.view.contains(&k)
            || m.model().known_beliefs().iter().any(|(p, b)| {
                ((p.x - obs.offset.x).abs() > 1 || (p.y - obs.offset.y).abs() > 1)
                    && b[kind(k)] > 0.5
            }))
}

#[derive(Clone)]
struct Scene {
    sim: Sim,
    m: Learner,
    body: CareBody,
}
impl Scene {
    fn tell(&mut self, target: Target, word: Word) {
        self.m.hear_target(
            target,
            Said {
                voice: TEACHER_VOICE,
                word,
            },
        );
    }
    fn tick(&mut self, goal: Option<Cell>, reward: bool) -> (bool, bool) {
        self.m.sense(self.body.needs(self.sim.energy()));
        let action = self.m.act(&self.sim.observe());
        let mut out = self.sim.step(action);
        self.body.feel(out.event, false);
        let hit = !out.slept
            && out.event != Event::Bumped
            && goal.is_some_and(|k| reached(&self.sim.observe(), k));
        let mut tended = false;
        if reward && hit {
            let needs = self.body.needs(self.sim.energy());
            let remedy = if needs.hunger > 0. {
                Some(Remedy::Feed)
            } else if needs.discomfort > 0. {
                Some(Remedy::Soothe)
            } else {
                None
            };
            if let Some(r) = remedy {
                match r {
                    Remedy::Feed => {
                        self.sim.feed(caregiver::FEED);
                        out.energy = self.sim.energy();
                    }
                    Remedy::Soothe => self.body.discomfort = 0.,
                }
                tended = true;
            }
        }
        self.m.sense(self.body.needs(self.sim.energy()));
        self.m.feel(&out);
        if tended {
            self.m.tended();
        }
        (hit, out.slept)
    }
    fn probe(&self, k: Cell, w: Option<Word>) -> usize {
        let mut s = self.clone();
        s.m.grounded_mut().unwrap().set_freeze_verbal(true);
        if let Some(w) = w {
            s.tell(Target::Here, w);
        }
        for i in 1..=20 {
            let (hit, slept) = s.tick(Some(k), false);
            if hit {
                return i;
            }
            if slept {
                break;
            }
        }
        0
    }
}

struct Teacher<'a> {
    vocab: [Word; 4],
    table: WordTable,
    swap: Option<(&'a dyn Translator, &'a dyn Translator)>,
}
impl<'a> Teacher<'a> {
    fn word(
        &mut self,
        s: &Scene,
        cat: usize,
        task: bool,
        second: bool,
    ) -> Result<Word, talk::TalkError> {
        let Some((a, b)) = self.swap else {
            return Ok(self.vocab[cat]);
        };
        let prefix = if task { ":here " } else { "" };
        let line = format!("{prefix}{}\n", CATEGORY_TOKENS[cat]);
        let mut p = LivePerson::new(line.as_bytes(), if second { b } else { a }, &mut self.table);
        let events = p.before_step(s.sim.t(), &s.sim, &s.sim.observe())?;
        match events.as_slice() {
            [PersonEvent::Utterance { word, .. }] => Ok(*word),
            _ => Err(talk::TalkError::Transcript(
                "expected one grounded utterance".into(),
            )),
        }
    }
}

#[derive(Default, Debug)]
struct Scores {
    hits: [usize; 3],
    steps: [usize; 3],
    counts: [usize; 3],
    random: [usize; 3],
    zero_lift: [f64; 3],
    clean: bool,
}
impl Scores {
    fn rates(&self) -> [f64; 3] {
        std::array::from_fn(|i| self.hits[i] as f64 / self.counts[i] as f64)
    }
    fn mean(&self) -> f64 {
        self.rates().iter().sum::<f64>() / 3.
    }
    fn lift(&self) -> f64 {
        self.mean()
            - (0..3)
                .map(|i| self.random[i] as f64 / (3 * self.counts[i]) as f64)
                .sum::<f64>()
                / 3.
    }
    fn nonfood(&self) -> f64 {
        let [_, w, e] = self.rates();
        (w + e) / 2.
    }
    fn measure(
        &mut self,
        s: &Scene,
        ws: [Word; 3],
        unheard: Word,
        checks: bool,
        only: Option<usize>,
    ) {
        for (i, k) in KINDS.into_iter().enumerate() {
            if only.is_some_and(|j| j != i)
                || self.counts[i] >= 6
                || !eligible(&s.m, &s.sim.observe(), k)
            {
                continue;
            }
            self.counts[i] += 1;
            // Integrate over the three balanced word permutations exactly.
            let times = ws.map(|w| s.probe(k, Some(w)));
            self.random[i] += times.iter().filter(|&&t| t > 0).count();
            self.hits[i] += usize::from(times[i] > 0);
            self.steps[i] += times[i];
            if !checks {
                continue;
            }
            let silent = s.probe(k, None);
            let mut zero = s.clone();
            zero.m.grounded_mut().unwrap().words_mut().zero_all();
            let z = ws.map(|w| zero.probe(k, Some(w)));
            self.zero_lift[i] +=
                f64::from(z[i] > 0) - z.iter().filter(|&&v| v > 0).count() as f64 / 3.;
            self.clean &= z[i] == silent && s.probe(k, Some(unheard)) == silent;
            let mut quiet = s.m.clone();
            let mut unknown = s.m.clone();
            unknown.hear_target(
                Target::Here,
                Said {
                    word: unheard,
                    voice: TEACHER_VOICE,
                },
            );
            let obs = s.sim.observe();
            self.clean &= quiet.act(&obs) == unknown.act(&obs);
            for (j, &word) in ws[..2].iter().enumerate() {
                let mut cut = s.clone();
                let words = cut.m.grounded_mut().unwrap().words_mut();
                words.zero_word(word);
                self.clean &= e2::non_lesioned_weights_spared(
                    s.m.grounded_state().unwrap().words(),
                    words,
                    word,
                ) && cut.probe(k, Some(ws[i]))
                    == if i == j { silent } else { times[i] };
            }
            self.clean &= symmetry(s, ws[i]);
        }
    }
}

// Rename sensory channels and their corresponding input coordinates together.
fn symmetry(s: &Scene, w: Word) -> bool {
    let g = s.m.grounded_state().unwrap();
    let obs = s.sim.observe();
    let features = gaze::view_features(&obs.view);
    let resonance = |x: &[f64]| {
        g.concepts()
            .nearest(&g.net().hidden(x))
            .map_or(0., |c| g.words().match_concept(w, c))
            .to_bits()
    };
    for slot in 0..9 {
        let d = Observation::view_delta(slot);
        let r = resonance(&foveated_input(&obs.view, d, 3., 0.));
        for p in gaze::S4_PERMS {
            let perm = features.map(|f| p.map(|i| f[i]));
            let mut x = e2::foveated_from_raw_features(&perm, d, 3., 0.);
            for row in x[..36].as_chunks_mut::<4>().0 {
                let old = *row;
                for j in 0..4 {
                    row[p[j]] = old[j];
                }
            }
            if resonance(&x) != r {
                return false;
            }
        }
    }
    true
}

#[derive(Clone, Copy, PartialEq)]
enum Arm {
    Honest,
    Ignoring,
    Relabel,
    Frozen,
    Swap,
    Silent,
}
fn run(
    seed: u64,
    base: f64,
    arm: Arm,
    swap: Option<(&dyn Translator, &dyn Translator)>,
) -> Result<(Scores, i64), e2::E2Error> {
    let (mut vocab, mut unheard) = talk::draw_person_vocabulary(seed);
    if arm == Arm::Relabel {
        vocab = vocab.map(|w| Word(!w.0));
        unheard = Word(!unheard.0);
    }
    let mut perm = std::array::from_fn(|i| i as u8);
    for (i, w) in vocab.iter().enumerate() {
        let j = perm.iter().position(|x| *x == w.0).unwrap();
        perm.swap(i, j);
    }
    let mut teacher = Teacher {
        vocab,
        table: WordTable::with_permutation(perm),
        swap,
    };
    for tok in CATEGORY_TOKENS {
        teacher.table.intern(tok)?;
    }
    let mut person =
        ScriptedPerson::new(seed, gaze::Settings::PINNED.uniform_rate).with_vocab(vocab);
    let mut m = Setting::default().mind(seed).routed(Table::tasks());
    m.tasks.base = Some(base);
    let mut s = Scene {
        m,
        sim: Sim::new(life::bushes(), seed)?,
        body: CareBody::default(),
    };
    let mut scores = Scores {
        clean: true,
        ..Default::default()
    };
    // Preserve the first eligible start for rare kinds missed by the 20-step cadence.
    let mut reserve: [Option<Scene>; 3] = Default::default();
    let mut sleeps = 0;
    for (second, n) in [(false, 3000), (true, 1000)] {
        if second {
            s.sim = Sim::new(life::bushes(), seed + 10000)?;
            s.body = CareBody::default();
            if arm == Arm::Frozen {
                s.m.grounded_mut().unwrap().set_freeze_verbal(true);
            }
        }
        s.m.new_world();
        let mut goal = None;
        for step in 0..n {
            let obs = s.sim.observe();
            if arm != Arm::Silent {
                if second && step % 20 != 0 {
                    for (i, k) in KINDS.into_iter().enumerate() {
                        if scores.counts[i] == 0 && reserve[i].is_none() && eligible(&s.m, &obs, k)
                        {
                            reserve[i] = Some(s.clone());
                        }
                    }
                }
                if second && step % 20 == 0 && scores.counts.iter().any(|&c| c < 6) {
                    let mut ws = [Word(0); 3];
                    for i in 0..3 {
                        ws[i] = teacher.word(&s, CATS[i], true, true)?;
                    }
                    scores.measure(
                        &s,
                        ws,
                        unheard,
                        matches!(arm, Arm::Honest | Arm::Swap),
                        None,
                    );
                }
                if let Some((cat, _)) = person.decide_speech(&obs.view) {
                    let w = teacher.word(&s, cat, false, second)?;
                    s.tell(Target::Gaze, w);
                }
                if !second && step >= 500 && step % 50 == 0 {
                    let i = (step / 50) % 3;
                    if eligible(&s.m, &obs, KINDS[i]) {
                        goal = Some(KINDS[i]);
                        let w = teacher.word(&s, CATS[i], true, false)?;
                        s.tell(Target::Here, w);
                    }
                }
            }
            let (hit, slept) = s.tick(goal, arm != Arm::Ignoring);
            if hit || slept || step % 50 == 19 {
                goal = None;
            }
            sleeps += i64::from(slept);
        }
    }
    for (i, snapshot) in reserve.into_iter().enumerate() {
        if scores.counts[i] == 0
            && let Some(scene) = snapshot
        {
            let mut ws = [Word(0); 3];
            for j in 0..3 {
                ws[j] = teacher.word(&scene, CATS[j], true, true)?;
            }
            scores.measure(
                &scene,
                ws,
                unheard,
                matches!(arm, Arm::Honest | Arm::Swap),
                Some(i),
            );
        }
    }
    if arm != Arm::Silent && scores.counts.contains(&0) {
        return Err(talk::TalkError::Transcript(format!("missing task kind on {seed}")).into());
    }
    Ok((scores, sleeps))
}

#[derive(Debug)]
pub struct Row {
    pub rates: [f64; 3],
    pub steps: [usize; 3],
    pub hits: [usize; 3],
    pub m1a: f64,
    pub m1b: f64,
    pub m1c: f64,
    pub swap: f64,
    pub leak: f64,
    pub frozen: f64,
    pub checks: bool,
    pub sleeps: i64,
    pub silent_delta: i64,
    pub default_identity: bool,
}
/// Silent and default arms never receive a request, so base gain has no effect.
pub fn guards(seed: u64) -> Result<(i64, i64, bool), e2::E2Error> {
    let (_, silent) = run(seed, GRID[0], Arm::Silent, None)?;
    let (default, off, meals) = e2::run_default_bush_learner(seed, 3000, 1000)?;
    let identity =
        e2::check_default_off_bit_identity(seed, e2::Life::PINNED, &default, off, meals)?;
    Ok((off as i64, silent - off as i64, identity))
}

/// Paired D290 tuning arms for a single spent seed.
pub fn inspect(
    seed: u64,
    base: f64,
    a: &dyn Translator,
    b: &dyn Translator,
) -> Result<Row, e2::E2Error> {
    let (honest, sleeps) = run(seed, base, Arm::Honest, None)?;
    let (ignoring, _) = run(seed, base, Arm::Ignoring, None)?;
    let (relabeled, _) = run(seed, base, Arm::Relabel, None)?;
    let (swapped, _) = run(seed, base, Arm::Swap, Some((a, b)))?;
    let (frozen, _) = run(seed, base, Arm::Frozen, None)?;
    let (off, silent_delta, default_identity) = guards(seed)?;
    Ok(Row {
        rates: honest.rates(),
        steps: honest.steps,
        hits: honest.hits,
        m1a: honest.mean(),
        m1b: honest.lift(),
        m1c: honest.nonfood() - ignoring.nonfood(),
        swap: swapped.mean(),
        leak: (0..3)
            .map(|i| swapped.zero_lift[i] / swapped.counts[i] as f64)
            .sum::<f64>()
            / 3.,
        frozen: frozen.lift(),
        checks: honest.clean
            && swapped.clean
            && honest.hits == relabeled.hits
            && honest.counts == relabeled.counts
            && honest.steps == relabeled.steps,
        sleeps: sleeps - off,
        silent_delta,
        default_identity,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        body::Needs,
        routing::{Region, Route},
        sim::Outcome,
    };

    #[test]
    fn reward_is_local_to_eligible_speakers_and_resets() {
        let mut state = State {
            voice: 5,
            ..Default::default()
        };
        let base = state.gain();
        state.credit(1.);
        state.decay();
        state.learn(10., 1.);
        assert_eq!(state.gain(), base + 0.45);
        state.voice = 2;
        assert_eq!(state.gain(), base);
        state.voice = 5;
        state.reset_episode();
        state.learn(-10., 1.);
        assert_eq!(state.gain(), base + 0.45);
        state.clear();
        assert_eq!(state.gain(), base);
    }

    #[test]
    fn tasks_are_opt_in_and_respect_region_cuts() {
        assert_eq!(
            Table::tasks().without(Route::RewardToLanguage),
            Table::today()
        );
        assert_eq!(
            Table::conversing().without(Route::RewardToLanguage),
            Table::speaking()
        );
        for region in [Region::Prefrontal, Region::Language] {
            assert!(
                !Table::tasks()
                    .asleep(region)
                    .carries(Route::RewardToLanguage)
            );
        }
    }

    #[test]
    fn feed_and_soothe_credit_a_followed_goal_only_through_reward() {
        let sim = Sim::new(life::bushes(), 101).unwrap();
        let obs = sim.observe();
        let trial = |table: Table, feed: u32, soothe: bool| {
            let mut m = Setting::default().mind(101).routed(table);
            let needs = Needs {
                discomfort: 0.5,
                ..Default::default()
            };
            m.sense(needs);
            m.tasks.credit(1.);
            m.act(&obs);
            m.sense(if soothe { Needs::default() } else { needs });
            m.feel(&Outcome {
                event: Event::Moved,
                energy: obs.energy + feed,
                slept: false,
            });
            let gain = m.tasks.gain();
            m.forget_own_values();
            assert!(m.tasks.speakers.is_empty());
            gain
        };
        let table = Table::tasks();
        let baseline = trial(table, 0, false);
        assert!(trial(table, 30, false) > baseline);
        assert!(trial(table, 0, true) > baseline);
        assert_eq!(trial(table.without(Route::Needs), 0, true), baseline);
        for cut in [Route::Reward, Route::RewardToLanguage, Route::Felt] {
            assert_eq!(trial(table.without(cut), 30, true), State::default().gain());
        }
    }

    #[test]
    fn a_learned_wall_word_projects_to_walkable_cardinal_neighbors() {
        let mut m = Setting::default().mind(101).routed(Table::tasks());
        let mut sim = Sim::new(life::bushes(), 101).unwrap();
        let mut teacher = ScriptedPerson::new(101, gaze::Settings::PINNED.uniform_rate);
        let wall = teacher.vocabulary()[CAT_WALL];
        for _ in 0..800 {
            let obs = sim.observe();
            if let Some((_, word)) = teacher.decide_speech(&obs.view) {
                m.hear_target(
                    Target::Gaze,
                    Said {
                        voice: TEACHER_VOICE,
                        word,
                    },
                );
            }
            let action = m.act(&obs);
            m.feel(&sim.step(action));
        }
        let mut obs = sim.observe();
        obs.view = [Cell::Empty; 9];
        obs.view[0] = Cell::Wall;
        let g = m.grounded_state().unwrap();
        let p = Projection {
            net: g.net(),
            concepts: g.concepts(),
            words: g.words(),
            model: m.model(),
            view: true,
            forecast: false,
        };
        let b = p.bonuses(&obs, &[], wall, 1.).unwrap();
        assert!(!b.contains_key(&obs.offset.shift(-1, -1)));
        assert!(!b.contains_key(&obs.offset));
        assert!(b[&obs.offset.shift(-1, 0)] > 0.);
        assert!(b[&obs.offset.shift(0, -1)] > 0.);
        assert!(
            p.bonuses(&obs, &[], talk::draw_person_vocabulary(101).1, 1.)
                .is_none()
        );
        m.hear_target(
            Target::Here,
            Said {
                voice: TEACHER_VOICE,
                word: wall,
            },
        );
        m.act(&obs);
        assert!(m.grounded_state().unwrap().active_goal().is_some());
        m.tended();
        assert!(m.grounded_state().unwrap().active_goal().is_none());
    }

    #[test]
    fn diagonal_wall_is_not_arrival() {
        let mut obs = Sim::new(life::bushes(), 101).unwrap().observe();
        obs.view = [Cell::Empty; 9];
        obs.view[0] = Cell::Wall;
        assert!(!reached(&obs, Cell::Wall));
        obs.view[1] = Cell::Wall;
        assert!(reached(&obs, Cell::Wall));
        assert!(!KINDS.contains(&Cell::Hazard));
    }
}
