//! Routing (docs/routing, D74, mark 3): an apprentice behind
//! `Table::today()` lives exactly as one with no table, on spent seeds.
//! A table missing a route lives differently, so the check is not vacuous.

use apprentice::agent::Agent;
use apprentice::apprentice::{CryDrive, Drives, GroundedSettings, Modulation};
use apprentice::body::{Action, Observation, Said};
use apprentice::caregiver::{self, Arm};
use apprentice::episode::{After, Step, run_agent};
use apprentice::gaze::TEACHER_VOICE;
use apprentice::life::{self, Learner, Setting};
use apprentice::mentor::{Foretell, Mentor, Teaching};
use apprentice::mushroom::{Teach, Wiring};
use apprentice::neuromod::Sensitivity;
use apprentice::routing::{Region, Route, Table};
use apprentice::sim::Sim;
use apprentice::staging::{Rule, Stages};
use apprentice::talk::{ScriptedPerson, Target};
use apprentice::words::{CAT_EMPTY, CAT_FOOD};
use apprentice::world::{Cell, Dir, Pos};

/// Spent seed (smoke range).
const SEED: u64 = 101;

fn learner(table: Option<Table>) -> Learner {
    learner_with(Drives::default(), table)
}

fn learner_with(drives: Drives, table: Option<Table>) -> Learner {
    let mind = Setting {
        drives,
        ..Setting::default()
    }
    .mind(SEED);
    match table {
        Some(t) => mind.routed(t),
        None => mind,
    }
}

/// A mentor that names and foretells, 600 steps: every step's position and
/// outcome, the map in use, and the final signals.
fn mentored(table: Option<Table>) -> String {
    mentored_mind(learner(table))
}

fn mentored_mind(mut mind: Learner) -> String {
    let mut sim = Sim::new(life::bushes(), SEED).expect("room");
    let teaching = Teaching {
        names: true,
        foretells: Foretell::Truly,
        ..Teaching::default()
    };
    let mut mentor = Mentor::new(teaching, SEED);
    let mut log = Vec::new();
    let mut watch = After(|_: &Learner, sim: &Sim, step: &Step| {
        log.push((sim.pos(), step.outcome));
    });
    run_agent(&mut sim, &mut mind, &mut [&mut mentor], 600, &mut watch);
    format!("{:?}", (log, mind.place(), mind.signals()))
}

/// A crying apprentice with an attentive caregiver, 1,500 steps: every
/// moment, the cries' learned worth and the final signals.
fn raised(table: Option<Table>) -> String {
    raised_with(Drives::default(), table)
}

fn raised_with(drives: Drives, table: Option<Table>) -> String {
    raised_mind(learner_with(drives, table))
}

fn raised_mind(mind: Learner) -> String {
    let mut mind = mind.crying(CryDrive::default());
    let moments =
        caregiver::raise(&mut mind, life::bushes(), SEED, 1_500, Arm::Attentive).expect("room");
    format!("{:?}", (moments, mind.cry_worth(), mind.signals()))
}

/// A shared-attention `ScriptedPerson` that names gaze and periodically asks
/// `:here Food`, 600 steps: every step's position and outcome, the map in use,
/// and the final signals (`D278`).
fn spoken(table: Option<Table>) -> String {
    spoken_mind(learner(table))
}

fn spoken_mind(mut mind: Learner) -> String {
    let mut sim = Sim::new(life::bushes(), SEED).expect("room");
    let mut teacher = ScriptedPerson::new(SEED, GroundedSettings::PINNED.gaze.uniform_rate);
    let food_word = teacher.vocabulary()[CAT_FOOD];
    mind.new_world();
    let mut log = Vec::new();
    for t in 0..600usize {
        let obs = sim.observe();
        if t >= 200 && t.is_multiple_of(40) {
            mind.hear_target(
                Target::Here,
                Said {
                    voice: TEACHER_VOICE,
                    word: food_word,
                },
            );
        } else if let Some((_, word)) = teacher.decide_speech(&obs.view) {
            mind.hear_target(
                Target::Gaze,
                Said {
                    voice: TEACHER_VOICE,
                    word,
                },
            );
        }
        let action = mind.act(&obs);
        let outcome = sim.step(action);
        mind.feel(&outcome);
        log.push((sim.pos(), outcome));
    }
    format!("{:?}", (log, mind.place(), mind.signals()))
}

#[test]
fn todays_table_changes_nothing_with_a_mentor() {
    assert_eq!(mentored(Some(Table::today())), mentored(None));
    assert_eq!(spoken(Some(Table::today())), spoken(None));
    assert_ne!(mentored(Some(Table::legacy_mentor())), mentored(None));
}

#[test]
fn todays_table_changes_nothing_with_a_caregiver() {
    assert_eq!(raised(Some(Table::today())), raised(None));
}

#[test]
fn a_missing_route_or_sleeping_region_changes_the_life() {
    let plain = raised(None);
    for table in [
        Table::today().without(Route::Values),
        Table::today().without(Route::Cry),
        Table::today().asleep(Region::Language),
    ] {
        // Language asleep shows with a speaker; the rest in a caregiver life.
        let (with, without) = if table.is_awake(Region::Language) {
            (raised(Some(table)), plain.clone())
        } else {
            (spoken(Some(table)), spoken(None))
        };
        assert_ne!(with, without, "{table:?}");
    }
    assert_ne!(
        mentored(Some(Table::legacy_mentor().asleep(Region::Language))),
        mentored(Some(Table::legacy_mentor()))
    );
}

/// Neuromod routes (docs/neuromod-routes, D76, mark U3; on by default, D82).
fn modulated(m: Option<Modulation>) -> Drives {
    Drives {
        modulation: m,
        ..Drives::default()
    }
}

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

/// Today's table without the two gain routes (D83).
fn ungained() -> Table {
    Table::today()
        .without(Route::Gain)
        .without(Route::GainToCry)
}

#[test]
fn zero_sensitivities_change_nothing() {
    let zero = modulated(Some(Modulation::default()));
    assert_eq!(raised_with(zero, None), raised_with(modulated(None), None));
}

#[test]
fn modulation_without_the_gain_routes_changes_nothing() {
    let plain = raised_with(modulated(None), None);
    assert_eq!(
        raised_with(modulated(Some(strong())), Some(ungained())),
        plain
    );
    // Not vacuous: with the gain routes carried it differs.
    assert_ne!(raised_with(modulated(Some(strong())), None), plain);
}

#[test]
fn the_default_lives_as_the_tuned_modulation() {
    let tuned = modulated(Some(Modulation::TUNED));
    assert_eq!(raised(None), raised_with(tuned, None));
    assert_ne!(raised(None), raised_with(modulated(None), None));
}

/// Staged waking (docs/routing § Staged waking, D85, mark 3): every stage
/// awake from birth lives exactly as no staging, with or without a table;
/// staged from birth lives differently.
#[test]
fn always_awake_stages_change_nothing() {
    let always = || Stages::always(Rule::default());
    let plain_m = mentored(None);
    let plain_r = raised(None);
    for table in [None, Some(Table::today())] {
        assert_eq!(mentored_mind(learner(table).staged(always())), plain_m);
        assert_eq!(raised_mind(learner(table).staged(always())), plain_r);
    }
    let born = || learner(None).staged(Stages::new(Rule::default()));
    assert_ne!(mentored_mind(born()), plain_m);
    assert_ne!(raised_mind(born()), plain_r);
}

/// Mushroom route (docs/routing § Mushroom route, D86, mark 3). Since D94
/// the default apprentice carries a felt-taught mushroom, so "plain" names
/// one without.
fn plain() -> Learner {
    learner(None).without_mushroom()
}

fn shroomed(table: Option<Table>, weight: f64) -> Learner {
    learner(table).mushroom(Wiring {
        weight,
        ..Wiring::new(SEED)
    })
}

/// Today's table without the three mushroom routes: today's before D95.
fn unshroomed() -> Table {
    Table::today()
        .without(Route::ViewToMushroom)
        .without(Route::RewardToMushroom)
        .without(Route::Approach)
}

#[test]
fn a_mushroom_behind_a_table_without_its_routes_changes_nothing() {
    let cut = Some(unshroomed());
    assert_eq!(mentored_mind(shroomed(cut, 1.0)), mentored_mind(plain()));
    assert_eq!(raised_mind(shroomed(cut, 1.0)), raised_mind(plain()));
}

#[test]
fn a_carried_mushroom_changes_the_life() {
    let plain = mentored_mind(plain());
    assert_ne!(mentored_mind(shroomed(None, 1.0)), plain);
    assert_ne!(mentored_mind(shroomed(Some(Table::today()), 1.0)), plain);
}

#[test]
fn a_mushroom_of_weight_zero_acts_as_none() {
    assert_eq!(mentored_mind(shroomed(None, 0.0)), mentored_mind(plain()));
    assert_eq!(raised_mind(shroomed(None, 0.0)), raised_mind(plain()));
}

/// Teaching from felt (docs/mushroom-felt, D87, step 1 mark 4).
fn felt(table: Option<Table>) -> Learner {
    learner(table).mushroom(Wiring {
        teach: Teach::Felt,
        ..Wiring::new(SEED)
    })
}

#[test]
fn a_felt_mushroom_behind_a_table_without_its_routes_changes_nothing() {
    let cut = Some(unshroomed());
    assert_eq!(mentored_mind(felt(cut)), mentored_mind(plain()));
    assert_eq!(raised_mind(felt(cut)), raised_mind(plain()));
}

#[test]
fn a_carried_felt_mushroom_changes_the_life() {
    let plain = mentored_mind(plain());
    assert_ne!(mentored_mind(felt(None)), plain);
    assert_ne!(mentored_mind(felt(Some(Table::today()))), plain);
}

/// D94, D95: the default apprentice is the felt-taught arm, and lives
/// behind today's table as with no table.
#[test]
fn the_default_carries_the_felt_mushroom_behind_todays_table() {
    let default = mentored(None);
    assert_eq!(mentored_mind(felt(None)), default);
    assert_eq!(mentored(Some(Table::today())), default);
    assert_eq!(raised(Some(Table::today())), raised(None));
    assert_eq!(raised_mind(felt(None)), raised(None));
}

/// Today's table without the five grounded routes (`25..=29`).
fn ungrounded_table() -> Table {
    Table::today()
        .without(Route::ViewToConcepts)
        .without(Route::WordToConcepts)
        .without(Route::ConceptToOrient)
        .without(Route::MapToConcepts)
        .without(Route::ConceptToPlan)
}

/// Grounded language and map-imagery routes (docs/routing, D276, D278, mark 3):
/// behind a table without routes 25–29 (`ungrounded_table()` or `Table::legacy_mentor()`),
/// the default grounded occupant changes nothing vs `without_grounded()`, while
/// the default apprentice behind `Table::today()` (`== Table::grounded()`) lives
/// identically to one with no table (`None`).
#[test]
fn a_grounded_stack_behind_a_table_without_its_routes_changes_nothing() {
    let cut = ungrounded_table();
    assert_eq!(
        spoken_mind(learner(Some(cut))),
        spoken_mind(learner(Some(cut)).without_grounded())
    );
    assert_eq!(
        raised_mind(learner(Some(cut))),
        raised_mind(learner(Some(cut)).without_grounded())
    );
    let leg = Table::legacy_mentor();
    assert_eq!(
        mentored_mind(learner(Some(leg))),
        mentored_mind(learner(Some(leg)).without_grounded())
    );
}

#[test]
fn the_default_carries_the_grounded_routes_behind_todays_table() {
    let default = spoken(None);
    assert_eq!(spoken(Some(Table::today())), default);
    assert_eq!(spoken(Some(Table::grounded())), default);
    assert_ne!(spoken(Some(ungrounded_table())), default);
}

#[test]
fn a_carried_grounded_stack_drives_e1_and_e3_and_route_cuts_isolate_each_channel() {
    let mut mind = learner(None);
    let mut sim = Sim::new(life::bushes(), SEED).expect("room");
    let mut teacher = ScriptedPerson::new(SEED, GroundedSettings::PINNED.gaze.uniform_rate);
    let vocab = teacher.vocabulary();
    let food_said = Said {
        voice: TEACHER_VOICE,
        word: vocab[CAT_FOOD],
    };
    let empty_said = Said {
        voice: TEACHER_VOICE,
        word: vocab[CAT_EMPTY],
    };

    for _ in 0..800 {
        let obs = sim.observe();
        if let Some((_, word)) = teacher.decide_speech(&obs.view) {
            mind.hear_target(
                Target::Gaze,
                Said {
                    voice: TEACHER_VOICE,
                    word,
                },
            );
        }
        let action = mind.act(&obs);
        let outcome = sim.step(action);
        mind.feel(&outcome);
    }

    assert_eq!(mind.meaning(food_said.word), None);

    let mut view = [Cell::Wall; 9];
    view[Observation::CENTER] = Cell::Empty;
    view[1] = Cell::Food; // North
    view[7] = Cell::Empty; // South
    let probe_obs = Observation {
        view,
        energy: 80,
        offset: Pos { x: 500, y: 500 },
        warmth: 0,
    };

    for table in [
        Table::grounded(),
        Table::grounded().without(Route::MapToConcepts),
        Table::grounded().asleep(Region::Hippocampus),
        Table::grounded().without(Route::ConceptToPlan),
    ] {
        let mut m_food = mind.clone().routed(table);
        m_food.new_world();
        m_food.hear_target(Target::Here, food_said);
        assert_eq!(
            m_food.act(&probe_obs),
            Action::Move(Dir::North),
            "{table:?}"
        );

        let mut m_empty = mind.clone().routed(table);
        m_empty.new_world();
        m_empty.hear_target(Target::Here, empty_said);
        assert_eq!(
            m_empty.act(&probe_obs),
            Action::Move(Dir::South),
            "{table:?}"
        );
    }

    let mut silent_probe = mind.clone();
    silent_probe.new_world();
    let silent_action = silent_probe.act(&probe_obs);

    let mut cut_orient = mind
        .clone()
        .routed(Table::grounded().without(Route::ConceptToOrient));
    cut_orient.new_world();
    cut_orient.hear_target(Target::Here, food_said);
    assert_eq!(cut_orient.act(&probe_obs), silent_action);

    let far_obs = Observation {
        view: [Cell::Empty; 9],
        energy: 95,
        offset: Pos { x: 0, y: 0 },
        warmth: 0,
    };
    let mut food_here = [Cell::Empty; 9];
    food_here[Observation::CENTER] = Cell::Food;
    let mut distinct_from_silent = 0usize;

    for (expected_dir, food_pos) in [
        (Dir::North, Pos { x: 0, y: -4 }),
        (Dir::South, Pos { x: 0, y: 4 }),
        (Dir::East, Pos { x: 4, y: 0 }),
        (Dir::West, Pos { x: -4, y: 0 }),
    ] {
        let mut mem_base = mind.clone();
        mem_base
            .model_mut()
            .forget_maps(apprentice::model::Rates::default());
        mem_base.drives_mut().curiosity = 0.0;
        mem_base.new_world();
        for _ in 0..4 {
            let _ = mem_base.act(&Observation {
                view: food_here,
                energy: 95,
                offset: food_pos,
                warmth: 0,
            });
        }

        let mut silent_far = mem_base.clone();
        let silent_far_action = silent_far.act(&far_obs);
        if silent_far_action != Action::Move(expected_dir) {
            distinct_from_silent += 1;
        }

        let mut e3_full = mem_base.clone();
        e3_full.hear_target(Target::Here, food_said);
        assert_eq!(
            e3_full.act(&far_obs),
            Action::Move(expected_dir),
            "{expected_dir:?}"
        );

        for cut in [
            Table::grounded().without(Route::MapToConcepts),
            Table::grounded().without(Route::ConceptToPlan),
            Table::grounded().asleep(Region::Hippocampus),
            Table::grounded().asleep(Region::Language),
        ] {
            let mut m = mem_base.clone().routed(cut);
            m.hear_target(Target::Here, food_said);
            assert_eq!(
                m.act(&far_obs),
                silent_far_action,
                "{expected_dir:?} {cut:?}"
            );
        }
    }
    assert!(
        distinct_from_silent >= 3,
        "E3 map goal must change the silent action across cardinals (distinct={distinct_from_silent})"
    );
}

#[test]
fn e2_speech_route_is_off_in_today_and_isolated_by_speaking_table() {
    let e2_settings = GroundedSettings {
        e2: apprentice::e2::Settings {
            spontaneous_rate: 0.05,
            say_urge: 10.0,
        },
        ..GroundedSettings::PINNED
    };
    // Behind Table::today() (or with Language/Motor asleep or Route::ConceptToSpeech cut),
    // an E2-configured mind lives 100% byte-identically to default Learner behind Table::today().
    let baseline = spoken(Some(Table::today()));
    for cut in [
        Table::today(),
        Table::speaking().without(Route::ConceptToSpeech),
        Table::speaking().asleep(Region::Motor),
    ] {
        let m = Setting {
            grounded: Some(e2_settings),
            ..Setting::default()
        }
        .mind(SEED)
        .routed(cut);
        if cut == Table::today() || cut == Table::speaking().without(Route::ConceptToSpeech) {
            assert_eq!(spoken_mind(m), baseline, "{cut:?}");
        } else {
            let _ = spoken_mind(m);
        }
    }

    // Behind Table::speaking(), shared-attention teaching + prompt_say() emits Action::Say(food_word).
    let mut mind = Setting::default().mind(SEED).routed(Table::speaking());
    let mut sim = Sim::new(life::bushes(), SEED).expect("room");
    let mut teacher = ScriptedPerson::new(SEED, GroundedSettings::PINNED.gaze.uniform_rate);
    let food_word = teacher.vocabulary()[CAT_FOOD];
    for _ in 0..800 {
        let obs = sim.observe();
        if let Some((_, word)) = teacher.decide_speech(&obs.view) {
            mind.hear_target(
                Target::Gaze,
                Said {
                    voice: TEACHER_VOICE,
                    word,
                },
            );
        }
        let action = mind.act(&obs);
        let outcome = sim.step(action);
        mind.feel(&outcome);
    }

    let mut view = [Cell::Empty; 9];
    view[1] = Cell::Food;
    let probe_obs = Observation {
        view,
        energy: 80,
        offset: Pos { x: 400, y: 400 },
        warmth: 0,
    };

    let mut speaking_probe = mind.clone().routed(Table::speaking());
    speaking_probe.new_world();
    speaking_probe.prompt_say();
    assert_eq!(speaking_probe.act(&probe_obs), Action::Say(food_word));

    let mut silent_probe = mind.clone().routed(Table::today());
    silent_probe.new_world();
    let silent_act = silent_probe.act(&probe_obs);
    assert!(!matches!(silent_act, Action::Say(_)));

    for cut in [
        Table::today(),
        Table::speaking().without(Route::ConceptToSpeech),
        Table::speaking().asleep(Region::Language),
        Table::speaking().asleep(Region::Motor),
    ] {
        let mut cut_probe = mind.clone().routed(cut);
        cut_probe.new_world();
        cut_probe.prompt_say();
        let act = cut_probe.act(&probe_obs);
        assert!(!matches!(act, Action::Say(_)), "{cut:?} emitted {act:?}");
        if cut == Table::today() || cut == Table::speaking().without(Route::ConceptToSpeech) {
            assert_eq!(act, silent_act, "{cut:?}");
        }
    }
}
