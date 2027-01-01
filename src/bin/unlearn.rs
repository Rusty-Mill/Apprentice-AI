//! Unlearning experiment: does the apprentice let go of a pattern once the
//! world stops following it, and does a longer-held belief take longer?
//!
//! Each apprentice grows up in the bush world (an eaten bush grows back in
//! place) for 1,000, 3,000 or 9,000 steps, then lives 4,000 steps in a new
//! world where eaten bushes never grow back and new food springs up anywhere.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use apprentice::adaptation::{Change, Setup};
use apprentice::agent::Agent;
use apprentice::judge::{Interval, Verdict};
use apprentice::life::{self, Learner, Setting};
use apprentice::memory::Recall;
use apprentice::model::kind;
use apprentice::patterns::{Last, PatternNet, Surprise};
use apprentice::sim::{Config, Event, Regrowth, Sim, SimError};
use apprentice::world::{Cell, Pos};

const USAGE: &str = "\
usage: unlearn [--seeds N] [--from SEED] [--out DIR] [--lo RATE --tau N [--ease K] [--slow-tau S] [--power P]] [--burst STEPS]
       unlearn --judge [--from SEED] [--seeds N] [--out DIR]
       unlearn --merge DIR --from SEED --seeds N

Exploratory mode: seeds FROM..FROM+N-1 (default 1..10). For upbringings of
1,000, 3,000 and 9,000 steps in the bush world, prints how many seeds believed
eaten bushes grow back, how long that belief took to fall below 0.5 in a world
where they never do, and futile returns early and late; writes DIR/unlearn.csv
(default DIR: runs/unlearn).

Judging mode (--judge, D286): evaluates paired OFF (no surprise rule) vs ON
(`Surprise::DUAL`, D282) in parallel across FROM..FROM+N-1 (default 101..110
spent tuning seeds; reserved block 4901-5100 locked to `Surprise::DUAL` per
D200, D286), writing DIR/unlearn_judge.csv. Merge mode (--merge DIR --from F
--seeds N) merges shard CSVs fail-closed and prints a D103 reading only on
4901-5100.";

type Error = Box<dyn std::error::Error>;

const UPBRINGINGS: [usize; 3] = [1_000, 3_000, 9_000];
const AFTER: usize = 4_000;
const NEVER: usize = AFTER + 1;
/// Exploratory default noise-burst length and steps back home before the last reading.
const BURST: usize = 200;
/// Pinned D207 / D286 Mark 2 noise-burst length in barren steps.
const BURST_JUDGE: usize = 60;
const RECOVER: usize = 500;
const WINDOW: usize = 1_000;
/// Age of the belief read: a square eaten from 64–127 steps ago.
const AGE: u64 = 64;
const BELIEVES: f64 = 0.5;
/// Steps after a meal in which a bush would have grown back in the bush
/// world, and up to which the belief is read.
const REGROWN: usize = 31;
const REGROWN_UNTIL: usize = 128;

/// Active allocated 200-seed judging blocks, each locked to its candidate setting (D200, D286).
const BLOCKS: &[(RangeInclusive<u64>, Surprise)] = &[(4901..=5100, Surprise::DUAL)];

const JUDGE_CSV_HEADER: &str = "seed,arm,b1k_before,u1k,b3k_before,u3k,b9k_before,u9k,burst_before,burst_end,burst_recovered,bush_sleeps,bush_meals,barren_sleeps,home_wrong_100,home_wrong_300";
const JUDGE_CSV_COLS: usize = 16;

/// Chance of food it gives a square it ate from `AGE` steps ago; 0 until it
/// has learned that pattern.
fn belief(mind: &Learner) -> f64 {
    mind.model()
        .expects(Last::Ate, AGE)
        .map_or(0.0, |b| b[kind(Cell::Food)])
}

/// One life: what it believed when it moved, when that fell below
/// `BELIEVES`, and futile returns in the first and last `WINDOW` steps.
struct Life {
    before: f64,
    unlearned: Option<usize>,
    early: u32,
    late: u32,
    /// Futile returns to a square eaten `REGROWN`–`REGROWN_UNTIL` steps
    /// before, when a bush would have grown back: first and last window.
    expected: (u32, u32),
}

fn barren(bushes: &Config) -> Config {
    Config {
        regrowth: Regrowth::Anywhere,
        ..bushes.clone()
    }
}

/// Recall with the surprise rule `rule`, or today's fixed rate.
fn recall(rule: Option<Surprise>) -> Recall {
    Recall {
        pattern_net: Some(PatternNet {
            surprise: rule,
            ..PatternNet::default()
        }),
        ..Recall::default()
    }
}

/// Noise burst: after `UPBRINGINGS[1]` steps in the bush world, `len`
/// steps in the barren world, then back. Belief before, at the burst's end,
/// and `RECOVER` steps after it.
fn burst(seed: u64, rule: Option<Surprise>, len: usize) -> Result<(f64, f64, f64), SimError> {
    let bushes = Setup::for_change(Change::Food).config;
    let mut mind = Setting::from(recall(rule)).mind(seed);
    let stay = |sim: &mut Sim, mind: &mut Learner, steps: usize| {
        mind.new_world();
        for _ in 0..steps {
            let outcome = sim.step(mind.act(&sim.observe()));
            mind.feel(&outcome);
        }
    };
    let mut home = Sim::new(bushes.clone(), seed)?;
    stay(&mut home, &mut mind, UPBRINGINGS[1]);
    let before = belief(&mind);
    let mut odd = Sim::new(barren(&bushes), seed + 5_000)?;
    stay(&mut odd, &mut mind, len);
    let ended = belief(&mind);
    stay(&mut home, &mut mind, RECOVER);
    Ok((before, ended, belief(&mind)))
}

fn live(upbringing: usize, seed: u64, rule: Option<Surprise>) -> Result<Life, SimError> {
    let bushes = Setup::for_change(Change::Food).config;
    let mut mind = Setting::from(recall(rule)).mind(seed);
    let mut home = Sim::new(bushes.clone(), seed)?;
    mind.new_world();
    for _ in 0..upbringing {
        let outcome = home.step(mind.act(&home.observe()));
        mind.feel(&outcome);
    }
    let before = belief(&mind);
    let mut sim = Sim::new(barren(&bushes), seed + 5_000)?;
    mind.new_world();
    let mut eaten: HashMap<Pos, usize> = HashMap::new();
    let mut expected = (0, 0);
    let (mut unlearned, mut early, mut late) = (None, 0, 0);
    for t in 0..AFTER {
        let here = sim.pos();
        let outcome = sim.step(mind.act(&sim.observe()));
        mind.feel(&outcome);
        match outcome.event {
            Event::Ate => {
                eaten.insert(here, t);
            }
            Event::AteNothing if eaten.contains_key(&here) => {
                let since = t - eaten[&here];
                if (REGROWN..REGROWN_UNTIL).contains(&since) {
                    expected.0 += u32::from(t < WINDOW);
                    expected.1 += u32::from(t >= AFTER - WINDOW);
                }
                if t < WINDOW {
                    early += 1;
                }
                if t >= AFTER - WINDOW {
                    late += 1;
                }
            }
            _ => {}
        }
        if unlearned.is_none() && belief(&mind) < BELIEVES {
            unlearned = Some(t + 1);
        }
    }
    Ok(Life {
        before,
        unlearned,
        early,
        late,
        expected,
    })
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    let n = xs.len();
    match n {
        0 => f64::NAN,
        _ if n % 2 == 1 => xs[n / 2],
        _ => (xs[n / 2 - 1] + xs[n / 2]) / 2.0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ArmMetrics {
    b1k_before: f64,
    u1k: Option<usize>,
    b3k_before: f64,
    u3k: Option<usize>,
    b9k_before: f64,
    u9k: Option<usize>,
    burst_before: f64,
    burst_end: f64,
    burst_recovered: f64,
    bush_sleeps: u32,
    bush_meals: u32,
    barren_sleeps: u32,
    home_wrong_100: u32,
    home_wrong_300: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SeedPair {
    seed: u64,
    off: ArmMetrics,
    on: ArmMetrics,
}

#[derive(Debug, PartialEq)]
enum Mode {
    Explore {
        seeds: u64,
        from: u64,
        out: PathBuf,
        rule: Option<Surprise>,
        only: Option<usize>,
    },
    Judge {
        seeds: Vec<u64>,
        rule: Surprise,
        out: PathBuf,
    },
    Merge {
        dir: PathBuf,
        seeds: Vec<u64>,
    },
}

fn parse(args: &[String]) -> Result<Mode, String> {
    let mut count: Option<u64> = None;
    let mut from: Option<u64> = None;
    let mut out: Option<PathBuf> = None;
    let mut merge: Option<PathBuf> = None;
    let mut judge = false;
    let (mut lo, mut tau): (Option<f64>, Option<f64>) = (None, None);
    let mut only = None;
    let mut ease: f64 = 1.0;
    let mut slow_tau: f64 = 0.0;
    let mut power: i32 = 1;
    let (mut saw_ease, mut saw_slow, mut saw_power) = (false, false, false);

    let mut it = args.iter();
    while let Some(flag) = it.next() {
        if flag == "--judge" {
            judge = true;
            continue;
        }
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        let number = || value.parse().map_err(|_| format!("bad {flag}: {value}"));
        match flag.as_str() {
            "--seeds" => count = Some(number()?),
            "--from" => from = Some(number()?),
            "--out" => out = Some(PathBuf::from(value)),
            "--merge" => merge = Some(PathBuf::from(value)),
            "--burst" => only = Some(value.parse().map_err(|_| format!("bad {flag}: {value}"))?),
            "--ease" => {
                ease = value.parse().map_err(|_| format!("bad {flag}: {value}"))?;
                saw_ease = true;
            }
            "--slow-tau" => {
                slow_tau = value.parse().map_err(|_| format!("bad {flag}: {value}"))?;
                saw_slow = true;
            }
            "--power" => {
                power = value.parse().map_err(|_| format!("bad {flag}: {value}"))?;
                saw_power = true;
            }
            "--lo" => lo = Some(value.parse().map_err(|_| format!("bad {flag}: {value}"))?),
            "--tau" => tau = Some(value.parse().map_err(|_| format!("bad {flag}: {value}"))?),
            _ => return Err(format!("unknown flag: {flag}")),
        }
    }

    let saw_rule_flag =
        lo.is_some() || tau.is_some() || only.is_some() || saw_ease || saw_slow || saw_power;

    if let Some(dir) = merge {
        if judge || saw_rule_flag || out.is_some() {
            return Err("--merge accepts only --from and --seeds".into());
        }
        let f = from.ok_or("--merge requires --from")?;
        let n = count.ok_or("--merge requires --seeds")?;
        if n < 2 {
            return Err("--merge requires --seeds >= 2".into());
        }
        let end = f
            .checked_add(n - 1)
            .ok_or("--from + --seeds overflows u64")?;
        return Ok(Mode::Merge {
            dir,
            seeds: (f..=end).collect(),
        });
    }

    if judge {
        if saw_rule_flag {
            return Err(
                "--judge runs pinned Surprise::DUAL vs OFF and accepts no rule/burst overrides"
                    .into(),
            );
        }
        let f = from.unwrap_or(101);
        let n = count.unwrap_or(10);
        if n == 0 {
            return Err("--seeds must be positive".into());
        }
        let end = f
            .checked_add(n - 1)
            .ok_or("--from + --seeds overflows u64")?;
        let seeds: Vec<u64> = (f..=end).collect();
        let mut rule = Surprise::DUAL;
        if let Some((r, pinned)) = BLOCKS
            .iter()
            .find(|(r, _)| seeds.iter().any(|s| r.contains(s)))
        {
            if !seeds.iter().all(|s| r.contains(s)) {
                return Err(format!(
                    "seed range straddles reserved judging block {r:?} (D225, D286)"
                ));
            }
            rule = *pinned;
        }
        return Ok(Mode::Judge {
            seeds,
            rule,
            out: out.unwrap_or_else(|| PathBuf::from("runs/unlearn")),
        });
    }

    let seeds_n = count.unwrap_or(10);
    let from_n = from.unwrap_or(1);
    if seeds_n == 0 {
        return Err("--seeds must be positive".into());
    }
    let end = from_n
        .checked_add(seeds_n - 1)
        .ok_or("--from + --seeds overflows u64")?;
    if let Some((r, _)) = BLOCKS
        .iter()
        .find(|(r, _)| (from_n..=end).any(|s| r.contains(&s)))
    {
        return Err(format!(
            "judging block {r:?} requires --judge with no setting overrides (D200, D225, D286)"
        ));
    }

    if !slow_tau.is_finite() || slow_tau < 0.0 {
        return Err("--slow-tau must be finite and >= 0".into());
    }
    if power < 1 {
        return Err("--power must be >= 1".into());
    }
    if (saw_slow || saw_power) && (lo.is_none() || tau.is_none()) {
        return Err("--slow-tau and --power require --lo and --tau".into());
    }
    let rule = match (lo, tau) {
        (None, None) => None,
        (Some(lo), Some(tau)) if lo > 0.0 && lo <= 0.2 && tau >= 1.0 => Some(Surprise {
            lo,
            tau,
            ease,
            slow_tau,
            power,
        }),
        _ => return Err("--lo (0, 0.2] and --tau >= 1 go together".into()),
    };
    Ok(Mode::Explore {
        seeds: seeds_n,
        from: from_n,
        out: out.unwrap_or_else(|| PathBuf::from("runs/unlearn")),
        rule,
        only,
    })
}

fn eval_arm(seed: u64, rule: Option<Surprise>) -> Result<ArmMetrics, SimError> {
    let l1 = live(UPBRINGINGS[0], seed, rule)?;
    let l3 = live(UPBRINGINGS[1], seed, rule)?;
    let l9 = live(UPBRINGINGS[2], seed, rule)?;
    let (burst_before, burst_end, burst_recovered) = burst(seed, rule, BURST_JUDGE)?;
    let full = life::life(recall(rule), seed)?;
    Ok(ArmMetrics {
        b1k_before: l1.before,
        u1k: l1.unlearned,
        b3k_before: l3.before,
        u3k: l3.unlearned,
        b9k_before: l9.before,
        u9k: l9.unlearned,
        burst_before,
        burst_end,
        burst_recovered,
        bush_sleeps: full.bush.sleeps,
        bush_meals: full.bush.meals,
        barren_sleeps: full.barren.sleeps,
        home_wrong_100: full.home.0,
        home_wrong_300: full.home.1,
    })
}

fn eval_judge_seeds(seeds: &[u64], rule: Surprise) -> Result<Vec<SeedPair>, Error> {
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = seeds.len().div_ceil(workers).max(1);
    let parts: Vec<Result<Vec<SeedPair>, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = seeds
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    let mut out = Vec::with_capacity(part.len());
                    for &seed in part {
                        let off = eval_arm(seed, None).map_err(|e| format!("seed {seed}: {e}"))?;
                        let on =
                            eval_arm(seed, Some(rule)).map_err(|e| format!("seed {seed}: {e}"))?;
                        out.push(SeedPair { seed, off, on });
                    }
                    Ok(out)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Err("a worker thread panicked".into())))
            .collect()
    });
    let mut all = Vec::with_capacity(seeds.len());
    for p in parts {
        all.extend(p?);
    }
    all.sort_by_key(|p| p.seed);
    Ok(all)
}

fn judge_csv(pairs: &[SeedPair]) -> String {
    let mut out = format!("{JUDGE_CSV_HEADER}\n");
    for p in pairs {
        for (name, a) in [("off", &p.off), ("on", &p.on)] {
            out.push_str(&format!(
                "{},{name},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                p.seed,
                a.b1k_before,
                a.u1k.unwrap_or(NEVER),
                a.b3k_before,
                a.u3k.unwrap_or(NEVER),
                a.b9k_before,
                a.u9k.unwrap_or(NEVER),
                a.burst_before,
                a.burst_end,
                a.burst_recovered,
                a.bush_sleeps,
                a.bush_meals,
                a.barren_sleeps,
                a.home_wrong_100,
                a.home_wrong_300,
            ));
        }
    }
    out
}

fn parse_unlearned_code(s: &str, line: &str) -> Result<Option<usize>, String> {
    let v: usize = s
        .parse()
        .map_err(|_| format!("bad unlearned step count in row: {line}"))?;
    if v == 0 || v > NEVER {
        return Err(format!(
            "unlearned step count {v} out of 1..={NEVER} in row: {line}"
        ));
    }
    Ok((v < NEVER).then_some(v))
}

fn parse_prob(s: &str, line: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("bad float in row: {line}"))?;
    if !v.is_finite() || !(0.0..=1.0).contains(&v) {
        return Err(format!("belief out of [0, 1] in row: {line}"));
    }
    Ok(v)
}

fn parse_judge_csv_rows(
    text: &str,
    by_seed: &mut BTreeMap<u64, [Option<ArmMetrics>; 2]>,
) -> Result<(), String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    if lines.next().map(str::trim) != Some(JUDGE_CSV_HEADER) {
        return Err("shard header is not the expected unlearn_judge.csv header".into());
    }
    for line in lines {
        let f: Vec<&str> = line.trim().split(',').collect();
        if f.len() != JUDGE_CSV_COLS {
            return Err(format!(
                "expected {JUDGE_CSV_COLS} columns, found {}: {line}",
                f.len()
            ));
        }
        let seed: u64 = f[0].parse().map_err(|_| format!("bad seed: {line}"))?;
        let arm = match f[1] {
            "off" => 0,
            "on" => 1,
            _ => return Err(format!("unknown arm in row: {line}")),
        };
        let u32_at = |i: usize| -> Result<u32, String> {
            f[i].parse().map_err(|_| format!("bad u32 in row: {line}"))
        };
        let m = ArmMetrics {
            b1k_before: parse_prob(f[2], line)?,
            u1k: parse_unlearned_code(f[3], line)?,
            b3k_before: parse_prob(f[4], line)?,
            u3k: parse_unlearned_code(f[5], line)?,
            b9k_before: parse_prob(f[6], line)?,
            u9k: parse_unlearned_code(f[7], line)?,
            burst_before: parse_prob(f[8], line)?,
            burst_end: parse_prob(f[9], line)?,
            burst_recovered: parse_prob(f[10], line)?,
            bush_sleeps: u32_at(11)?,
            bush_meals: u32_at(12)?,
            barren_sleeps: u32_at(13)?,
            home_wrong_100: u32_at(14)?,
            home_wrong_300: u32_at(15)?,
        };
        let slot = &mut by_seed.entry(seed).or_insert([None, None])[arm];
        if slot.replace(m).is_some() {
            return Err(format!("seed {seed} arm {} appears twice", f[1]));
        }
    }
    Ok(())
}

fn load_merged_judge(dir: &Path, expected_seeds: &[u64]) -> Result<Vec<SeedPair>, Error> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let p = entry?.path();
        if p.is_dir() {
            let f = p.join("unlearn_judge.csv");
            if f.is_file() {
                files.push(f);
            }
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!("no shard unlearn_judge.csv files found under {dir:?}").into());
    }
    let mut by_seed: BTreeMap<u64, [Option<ArmMetrics>; 2]> = BTreeMap::new();
    for f in &files {
        parse_judge_csv_rows(&fs::read_to_string(f)?, &mut by_seed)?;
    }
    let found: Vec<u64> = by_seed.keys().copied().collect();
    if found != expected_seeds {
        return Err(format!(
            "merged seeds do not match expected {}..={} ({} found)",
            expected_seeds.first().copied().unwrap_or(0),
            expected_seeds.last().copied().unwrap_or(0),
            found.len()
        )
        .into());
    }
    let mut out = Vec::with_capacity(by_seed.len());
    for (seed, [off, on]) in by_seed {
        let (Some(off), Some(on)) = (off, on) else {
            return Err(format!("seed {seed} lacks an arm").into());
        };
        out.push(SeedPair { seed, off, on });
    }
    Ok(out)
}

fn worst(a: Verdict, b: Verdict) -> Verdict {
    match (a, b) {
        (Verdict::Missed, _) | (_, Verdict::Missed) => Verdict::Missed,
        (Verdict::Unclear, _) | (_, Verdict::Unclear) => Verdict::Unclear,
        (Verdict::Met, Verdict::Met) => Verdict::Met,
    }
}

fn shown_pct_raw(pct: &Interval, raw: &Interval) -> String {
    format!(
        "{:+.1}% [{:+.1}%, {:+.1}%], raw {:+.2} [{:+.2}, {:+.2}]",
        100.0 * pct.mid,
        100.0 * pct.lo,
        100.0 * pct.hi,
        raw.mid,
        raw.lo,
        raw.hi
    )
}

fn is_judged_block(seeds: &[u64]) -> bool {
    BLOCKS
        .iter()
        .any(|(r, _)| seeds.len() == 200 && seeds.iter().copied().eq(r.clone()))
}

fn reading(v_m1: Verdict, v_m2: Verdict, v_m3: Verdict, v_m4: Verdict) -> &'static str {
    if v_m4 == Verdict::Missed {
        "Reading: missed — Mark 4 (D15 home-test hard limit) missed; Surprise::DUAL stays off by default"
    } else if [v_m1, v_m2, v_m3].contains(&Verdict::Missed) {
        "Reading: missed — pinned #513 mark(s) missed; Surprise::DUAL stays off by default, fix forward (D151)"
    } else if [v_m1, v_m2, v_m3, v_m4].contains(&Verdict::Unclear) {
        "Reading: unclear — no mark missed, at least one 90% interval straddles its bar; stays off by default (D14, D151)"
    } else {
        "Reading: met — all four #513 marks met (D286); stays off by default until its own D1 flip PR with Nano's OK"
    }
}

fn eval_m1_upbringing(
    label: &str,
    pairs: &[SeedPair],
    pick: fn(&ArmMetrics) -> (f64, Option<usize>),
) -> Result<Verdict, Error> {
    let n = pairs.len();
    let believed_off = pairs.iter().filter(|p| pick(&p.off).0 > BELIEVES).count();
    let believed_on = pairs.iter().filter(|p| pick(&p.on).0 > BELIEVES).count();
    let paired: Vec<&SeedPair> = pairs
        .iter()
        .filter(|p| pick(&p.off).0 > BELIEVES && pick(&p.on).0 > BELIEVES)
        .collect();
    let guard_ok = paired.len() >= 2 && believed_on * 10 >= believed_off * 9;

    let off_all: Vec<f64> = pairs
        .iter()
        .map(|p| pick(&p.off).1.unwrap_or(NEVER) as f64)
        .collect();
    let on_post_all: Vec<f64> = pairs
        .iter()
        .map(|p| pick(&p.on).1.unwrap_or(NEVER).saturating_sub(BURST_JUDGE) as f64)
        .collect();
    let all_iv = Interval::change(&off_all, &on_post_all)?;

    if !guard_ok {
        println!(
            "  {label}: belief-formation guard failed (believed off {believed_off}/{n}, on {believed_on}/{n}, paired {}/{n}; all-seed {:+.1}%) -> missed",
            paired.len(),
            100.0 * all_iv.mid,
        );
        return Ok(Verdict::Missed);
    }

    let off_steps: Vec<f64> = paired
        .iter()
        .map(|p| pick(&p.off).1.unwrap_or(NEVER) as f64)
        .collect();
    let on_post: Vec<f64> = paired
        .iter()
        .map(|p| pick(&p.on).1.unwrap_or(NEVER).saturating_sub(BURST_JUDGE) as f64)
        .collect();
    let on_total: Vec<f64> = paired
        .iter()
        .map(|p| pick(&p.on).1.unwrap_or(NEVER) as f64)
        .collect();
    let diffs: Vec<f64> = on_post.iter().zip(&off_steps).map(|(t, b)| t - b).collect();
    let iv = Interval::change(&off_steps, &on_post)?;
    let raw = Interval::mean(&diffs)?;
    let v = iv.at_most(0.25);

    let mean = |xs: &[f64]| xs.iter().sum::<f64>() / (xs.len() as f64);
    println!(
        "  {label} post-burst steps <= +25%: {} -> {v}  (believed off {believed_off}/{n}, on {believed_on}/{n}, paired {}/{n}; means off {:.1}s, on post-burst {:.1}s [total {:.1}s]; all-seed {:+.1}%)",
        shown_pct_raw(&iv, &raw),
        paired.len(),
        mean(&off_steps),
        mean(&on_post),
        mean(&on_total),
        100.0 * all_iv.mid,
    );
    Ok(v)
}

fn burst_verdict(iv: &Interval) -> Verdict {
    if iv.hi < 0.0 {
        Verdict::Met
    } else if iv.lo >= 0.0 {
        Verdict::Missed
    } else {
        Verdict::Unclear
    }
}

fn report_judge(pairs: &[SeedPair]) -> Result<(), Error> {
    if pairs.len() < 2 {
        return Ok(());
    }
    let seeds: Vec<u64> = pairs.iter().map(|p| p.seed).collect();
    let n = pairs.len();
    println!(
        "unlearn judge (D286): Surprise::DUAL vs OFF, paired, seeds {}..{} ({n})",
        seeds[0],
        seeds[n - 1]
    );

    println!("1. M1 post-burst unlearn steps (t_on.saturating_sub(60) vs t_off, <= +25%, D286):");
    let v_3k = eval_m1_upbringing("M1_3k (3,000 raised)", pairs, |a| (a.b3k_before, a.u3k))?;
    let v_9k = eval_m1_upbringing("M1_9k (9,000 raised)", pairs, |a| (a.b9k_before, a.u9k))?;
    let v_m1 = worst(v_3k, v_9k);
    println!("  M1 combined (worst of 3k, 9k): {v_m1}");

    let dmg_off: Vec<f64> = pairs
        .iter()
        .map(|p| (p.off.burst_before - p.off.burst_end).max(0.0))
        .collect();
    let dmg_on: Vec<f64> = pairs
        .iter()
        .map(|p| (p.on.burst_before - p.on.burst_end).max(0.0))
        .collect();
    let dmg_diff: Vec<f64> = dmg_on.iter().zip(&dmg_off).map(|(t, b)| t - b).collect();
    let iv_m2 = Interval::change(&dmg_off, &dmg_on)?;
    let raw_m2 = Interval::mean(&dmg_diff)?;
    let v_m2 = burst_verdict(&iv_m2);
    let mean = |xs: &[f64]| xs.iter().sum::<f64>() / (xs.len() as f64);
    println!(
        "2. M2 60-step noise-burst belief damage (< 0%, D207): {} -> {v_m2}  (mean damage off {:.3} -> on {:.3})",
        shown_pct_raw(&iv_m2, &raw_m2),
        mean(&dmg_off),
        mean(&dmg_on),
    );

    let slp_off: Vec<f64> = pairs.iter().map(|p| f64::from(p.off.bush_sleeps)).collect();
    let slp_on: Vec<f64> = pairs.iter().map(|p| f64::from(p.on.bush_sleeps)).collect();
    let slp_diff: Vec<f64> = slp_on.iter().zip(&slp_off).map(|(t, b)| t - b).collect();
    let iv_m3 = Interval::change(&slp_off, &slp_on)?;
    let raw_m3 = Interval::mean(&slp_diff)?;
    let v_m3 = iv_m3.at_most(0.10);
    println!(
        "3. M3 new-bush-world sleeps (<= +10%, D24): {} -> {v_m3}  (mean off {:.2} -> on {:.2})",
        shown_pct_raw(&iv_m3, &raw_m3),
        mean(&slp_off),
        mean(&slp_on),
    );

    let home_diff: Vec<f64> = pairs
        .iter()
        .map(|p| f64::from(p.on.home_wrong_100) - f64::from(p.off.home_wrong_100))
        .collect();
    let raw_m4 = Interval::mean(&home_diff)?;
    let v_m4 = raw_m4.at_most(0.25);
    let h_off = pairs
        .iter()
        .map(|p| f64::from(p.off.home_wrong_100))
        .sum::<f64>()
        / (n as f64);
    let h_on = pairs
        .iter()
        .map(|p| f64::from(p.on.home_wrong_100))
        .sum::<f64>()
        / (n as f64);
    println!(
        "4. M4 home-test wrong@100 raw ON - OFF (upper 90% <= +0.25, D15): {:+.3} [{:+.3}, {:+.3}] -> {v_m4}  (mean off {:.3} -> on {:.3})",
        raw_m4.mid, raw_m4.lo, raw_m4.hi, h_off, h_on,
    );

    let b1_off = pairs.iter().filter(|p| p.off.b1k_before > BELIEVES).count();
    let b1_on = pairs.iter().filter(|p| p.on.b1k_before > BELIEVES).count();
    let meals_off: Vec<f64> = pairs.iter().map(|p| f64::from(p.off.bush_meals)).collect();
    let meals_on: Vec<f64> = pairs.iter().map(|p| f64::from(p.on.bush_meals)).collect();
    let meals_diff: Vec<f64> = meals_on
        .iter()
        .zip(&meals_off)
        .map(|(t, b)| t - b)
        .collect();
    let bar_off: Vec<f64> = pairs
        .iter()
        .map(|p| f64::from(p.off.barren_sleeps))
        .collect();
    let bar_on: Vec<f64> = pairs
        .iter()
        .map(|p| f64::from(p.on.barren_sleeps))
        .collect();
    let bar_diff: Vec<f64> = bar_on.iter().zip(&bar_off).map(|(t, b)| t - b).collect();
    let h300_diff: Vec<f64> = pairs
        .iter()
        .map(|p| f64::from(p.on.home_wrong_300) - f64::from(p.off.home_wrong_300))
        .collect();
    let raw_h300 = Interval::mean(&h300_diff)?;
    println!("Reported only (reference, never a gate):");
    println!("  1,000 raised believed: off {b1_off}/{n}, on {b1_on}/{n}");
    println!(
        "  new-bush-world meals:  {}",
        shown_pct_raw(
            &Interval::change(&meals_off, &meals_on)?,
            &Interval::mean(&meals_diff)?
        )
    );
    println!(
        "  new-barren sleeps:     {}",
        shown_pct_raw(
            &Interval::change(&bar_off, &bar_on)?,
            &Interval::mean(&bar_diff)?
        )
    );
    println!(
        "  home-test wrong@300:   raw {:+.3} [{:+.3}, {:+.3}]",
        raw_h300.mid, raw_h300.lo, raw_h300.hi
    );

    if is_judged_block(&seeds) {
        println!("{}", reading(v_m1, v_m2, v_m3, v_m4));
    } else {
        println!(
            "Not an active allocated 200-seed judging block (reserved: 4901..=5100): no reading"
        );
    }
    Ok(())
}

fn execute_explore(
    seeds: u64,
    from: u64,
    out: &PathBuf,
    rule: Option<Surprise>,
    only: Option<usize>,
) -> Result<(), Error> {
    let len = only.unwrap_or(BURST);
    let mut csv = String::from(
        "upbringing,seed,belief_before,unlearned,early_futile,late_futile,early_expected,late_expected\n",
    );
    for upbringing in UPBRINGINGS.into_iter().filter(|_| only.is_none()) {
        let mut lives = Vec::new();
        for seed in from..from + seeds {
            let l = live(upbringing, seed, rule)?;
            csv.push_str(&format!(
                "{upbringing},{seed},{:.3},{},{},{},{},{}\n",
                l.before,
                l.unlearned.map_or(String::new(), |s| s.to_string()),
                l.early,
                l.late,
                l.expected.0,
                l.expected.1
            ));
            lives.push(l);
        }
        let counted: Vec<&Life> = lives.iter().filter(|l| l.before > BELIEVES).collect();
        let done = counted.iter().filter(|l| l.unlearned.is_some()).count();
        let steps = median(
            counted
                .iter()
                .map(|l| l.unlearned.unwrap_or(AFTER + 1) as f64)
                .collect(),
        );
        let med = |f: fn(&Life) -> u32| median(lives.iter().map(|l| f64::from(f(l))).collect());
        println!(
            "{upbringing:>5} steps raised: believed {}/{}, belief {:.2}; unlearned {done}/{} in median {steps:.0} steps; futile returns first 1,000 {:.1}, last 1,000 {:.1}; when it would have regrown {:.1} / {:.1}",
            counted.len(),
            lives.len(),
            median(lives.iter().map(|l| l.before).collect()),
            counted.len(),
            med(|l| l.early),
            med(|l| l.late),
            med(|l| l.expected.0),
            med(|l| l.expected.1),
        );
    }
    let mut noise = String::from("seed,before,burst_end,recovered\n");
    let mut drops = Vec::new();
    for seed in from..from + seeds {
        let (before, ended, back) = burst(seed, rule, len)?;
        noise.push_str(&format!("{seed},{before:.3},{ended:.3},{back:.3}\n"));
        drops.push(before - ended);
    }
    println!(
        "noise burst ({len} barren steps after {} raised): belief drop median {:.3}",
        UPBRINGINGS[1],
        median(drops)
    );
    fs::create_dir_all(out)?;
    if only.is_none() {
        fs::write(out.join("unlearn.csv"), csv)?;
    }
    fs::write(out.join("burst.csv"), noise)?;
    Ok(())
}

fn execute(mode: Mode) -> Result<(), Error> {
    match mode {
        Mode::Explore {
            seeds,
            from,
            out,
            rule,
            only,
        } => execute_explore(seeds, from, &out, rule, only),
        Mode::Judge { seeds, rule, out } => {
            let pairs = eval_judge_seeds(&seeds, rule)?;
            fs::create_dir_all(&out)?;
            fs::write(out.join("unlearn_judge.csv"), judge_csv(&pairs))?;
            report_judge(&pairs)
        }
        Mode::Merge { dir, seeds } => {
            let pairs = load_merged_judge(&dir, &seeds)?;
            report_judge(&pairs)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let mode = match parse(&args) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Err(e) = execute(mode) {
        eprintln!("unlearn: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    fn sample_pair(
        seed: u64,
        b_off: f64,
        b_on: f64,
        u_off: Option<usize>,
        u_on: Option<usize>,
    ) -> SeedPair {
        let mk = |before: f64, u: Option<usize>, ended: f64| ArmMetrics {
            b1k_before: 0.2,
            u1k: Some(1),
            b3k_before: before,
            u3k: u,
            b9k_before: before,
            u9k: u,
            burst_before: before,
            burst_end: ended,
            burst_recovered: before,
            bush_sleeps: 8,
            bush_meals: 280,
            barren_sleeps: 7,
            home_wrong_100: 0,
            home_wrong_300: 0,
        };
        // Note: ended > before on `on` tests the `(before - ended).max(0.0)` non-negative clamp!
        SeedPair {
            seed,
            off: mk(b_off, u_off, (b_off - 0.4).max(0.0)),
            on: mk(b_on, u_on, (b_on + 0.05).min(1.0)),
        }
    }

    #[test]
    fn parses_dual_timescale_surprise_and_locks_4901_5100() {
        let Mode::Explore { rule, .. } = parse(&args(&[
            "--from",
            "101",
            "--seeds",
            "10",
            "--lo",
            "0.002",
            "--tau",
            "3.0",
            "--ease",
            "2.4",
            "--slow-tau",
            "20.0",
            "--power",
            "4",
        ]))
        .unwrap() else {
            panic!("expected explore mode");
        };
        assert_eq!(rule, Some(Surprise::DUAL));
        assert!(parse(&args(&["--slow-tau", "20"])).is_err());
        assert!(parse(&args(&["--lo", "0.01", "--tau", "3", "--power", "0"])).is_err());

        // 4901..=5100 requires --judge with no overrides and refuses straddling spans (D225, D286).
        assert!(parse(&args(&["--from", "4901", "--seeds", "25"])).is_err());
        assert!(parse(&args(&["--judge", "--from", "4900", "--seeds", "25"])).is_err());
        assert!(
            parse(&args(&[
                "--judge", "--from", "4901", "--seeds", "25", "--lo", "0.01", "--tau", "3"
            ]))
            .is_err()
        );
        let Mode::Judge {
            seeds,
            rule: j_rule,
            ..
        } = parse(&args(&["--judge", "--from", "4901", "--seeds", "25"])).unwrap()
        else {
            panic!("expected judge mode");
        };
        assert_eq!(seeds.len(), 25);
        assert_eq!(j_rule, Surprise::DUAL);
    }

    #[test]
    fn judge_csv_round_trips_clamps_negative_burst_damage_and_guards_belief() {
        let pairs = vec![
            sample_pair(4901, 0.85, 0.88, Some(40), Some(80)),
            sample_pair(4902, 0.90, 0.91, Some(50), Some(95)),
            sample_pair(4903, 0.20, 0.85, Some(1), None),
        ];
        let text = judge_csv(&pairs);
        let mut by_seed = BTreeMap::new();
        parse_judge_csv_rows(&text, &mut by_seed).unwrap();
        let rebuilt: Vec<SeedPair> = by_seed
            .into_iter()
            .map(|(seed, [off, on])| SeedPair {
                seed,
                off: off.unwrap(),
                on: on.unwrap(),
            })
            .collect();
        assert_eq!(rebuilt, pairs);

        // Duplicate row and non-finite float fail closed.
        let mut dup = BTreeMap::new();
        parse_judge_csv_rows(&text, &mut dup).unwrap();
        assert!(parse_judge_csv_rows(&text, &mut dup).is_err());
        let mut bad = BTreeMap::new();
        assert!(parse_judge_csv_rows(&text.replacen(",0.85,", ",NaN,", 1), &mut bad).is_err());

        // `ended > before` clamps to 0.0 damage so Interval::change succeeds without NotACount.
        let dmg_off: Vec<f64> = pairs
            .iter()
            .map(|p| (p.off.burst_before - p.off.burst_end).max(0.0))
            .collect();
        let dmg_on: Vec<f64> = pairs
            .iter()
            .map(|p| (p.on.burst_before - p.on.burst_end).max(0.0))
            .collect();
        assert_eq!(dmg_on, vec![0.0, 0.0, 0.0]);
        let iv_m2 = Interval::change(&dmg_off, &dmg_on).unwrap();
        assert_eq!(burst_verdict(&iv_m2), Verdict::Met);

        // M1 post-burst steps: 80 - 60 = 20 vs 40, and 95 - 60 = 35 vs 50 (seed 4903 excluded because off.before <= 0.5).
        assert_eq!(
            eval_m1_upbringing("test_3k", &pairs, |a| (a.b3k_before, a.u3k)).unwrap(),
            Verdict::Met
        );

        // Belief-formation guard fails closed if ON drops >10% of OFF's believing seeds.
        let collapsed = vec![
            sample_pair(4901, 0.85, 0.20, Some(40), Some(1)),
            sample_pair(4902, 0.90, 0.91, Some(50), Some(70)),
            sample_pair(4903, 0.88, 0.89, Some(45), Some(68)),
        ];
        assert_eq!(
            eval_m1_upbringing("collapsed", &collapsed, |a| (a.b3k_before, a.u3k)).unwrap(),
            Verdict::Missed
        );
    }
}
