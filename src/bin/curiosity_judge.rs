//! Card #444 judging (docs/curiosity § Judging): progress curiosity C
//! against the same mind without it R, paired per seed, on a fresh block.
//!
//! Per seed: (1) the changing-world lives of docs/changing-world (20,000 bush
//! steps, then all the food moves (F) or half the walls move (W), then
//! 10,000 steps) and (2) the noise fixture of bin `curiosity` (3,000 bush
//! steps). Shards write `curiosity.csv`; `--merge` reads them all and gives
//! the reading, only for exactly the judged block.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use apprentice::adaptation::{self, Change, Setup};
use apprentice::curiosity::Curiosity;
use apprentice::judge::{Interval, Verdict, seed_list};
use apprentice::life::{self, Learner, Setting};
use apprentice::memory::Recall;
use apprentice::noise::{Fixture, busiest};
use apprentice::sim::Event;

const USAGE: &str = "\
usage: curiosity_judge --range LIST [--out DIR]
       curiosity_judge --merge DIR [--expect FROM-TO]

Lives each seed with R (no curiosity) and C (progress curiosity, default
settings) and writes DIR/curiosity.csv (default DIR: runs/curiosity). --merge
reads every DIR/*/curiosity.csv and prints each mark's interval; the pinned
reading only when the seeds are exactly 5901-6100, else no reading.";

type Error = Box<dyn std::error::Error>;

/// The block allocated to this judgment (D-row in docs/curiosity).
const JUDGED: std::ops::RangeInclusive<u64> = 5901..=6100;
const WARMUP: usize = 20_000;
const AFTER: usize = 10_000;
const WINDOW: usize = 2_000;
const NEVER: usize = AFTER + 1;
/// Steps of the noise fixture lives.
const BUSH_STEPS: usize = 3_000;

/// Measures per arm, in CSV order.
const MEASURES: [&str; 10] = [
    "f_steps",
    "f_sleeps1",
    "f_meals1",
    "f_sleeps5",
    "w_steps",
    "w_sleeps1",
    "bush_sleeps",
    "bush_meals",
    "noise_steps",
    "twin_steps",
];
const ARMS: [&str; 2] = ["R", "C"];

type Values = [f64; MEASURES.len()];

fn mind(seed: u64, curious: bool) -> Result<Learner, String> {
    let mind = Setting::from(Recall::default()).mind(seed);
    if curious {
        mind.curious(Curiosity::default())
    } else {
        Ok(mind)
    }
}

/// Steps to adapt, sleeps and meals in steps 1-2,000, sleeps in the last
/// 2,000, after `change`.
fn changed(seed: u64, curious: bool, change: Change) -> Result<[f64; 4], Error> {
    let setup = Setup {
        config: life::bushes(),
        seed,
        warmup: WARMUP,
        after: AFTER,
        ..Setup::for_change(change)
    };
    let mut mind = mind(seed, curious)?;
    let (mut s1, mut m1, mut s5) = (0.0, 0.0, 0.0);
    let trace = adaptation::run_watched(&setup, &mut mind, |_, _, step, t| {
        let Some(k) = t.checked_sub(WARMUP) else {
            return;
        };
        let slept = f64::from(u8::from(step.outcome.slept));
        let ate = f64::from(u8::from(step.outcome.event == Event::Ate));
        if k < WINDOW {
            s1 += slept;
            m1 += ate;
        }
        if k >= AFTER - WINDOW {
            s5 += slept;
        }
    })?;
    let rec = adaptation::recovery(&trace, setup.floor_window, setup.trail);
    Ok([rec.both.unwrap_or(NEVER) as f64, s1, m1, s5])
}

/// One life of the noise fixture: (sleeps, meals, visits per block).
fn fixture(
    seed: u64,
    curious: bool,
    noise: Option<apprentice::noise::Block>,
) -> Result<Fixture, Error> {
    let mut f = Fixture::new(mind(seed, curious)?, seed, noise);
    life::behave(&mut f, life::bushes(), seed, BUSH_STEPS)?;
    Ok(f)
}

fn bush(seed: u64, curious: bool) -> Result<(Fixture, [f64; 2]), Error> {
    let mut f = Fixture::new(mind(seed, curious)?, seed, None);
    let seen = life::behave(&mut f, life::bushes(), seed, BUSH_STEPS)?;
    Ok((f, [f64::from(seen.sleeps), f64::from(seen.meals)]))
}

/// Both arms' values for one seed.
fn one(seed: u64) -> Result<[Values; 2], Error> {
    let (r_free, r_bush) = bush(seed, false)?;
    let (_, c_bush) = bush(seed, true)?;
    let (noise, twin) = busiest(&r_free.visits).ok_or(format!("seed {seed}: too few blocks"))?;
    let mut out = [[0.0; MEASURES.len()]; 2];
    for (i, curious) in [false, true].into_iter().enumerate() {
        let f = changed(seed, curious, Change::Food)?;
        let w = changed(seed, curious, Change::Walls)?;
        let [sleeps, meals] = if curious { c_bush } else { r_bush };
        let n = fixture(seed, curious, Some(noise))?;
        let visits = |b| f64::from(n.visits.get(&b).copied().unwrap_or(0));
        out[i] = [
            f[0],
            f[1],
            f[2],
            f[3],
            w[0],
            w[1],
            sleeps,
            meals,
            visits(noise),
            visits(twin),
        ];
    }
    Ok(out)
}

fn lives(seeds: &[u64]) -> Result<Vec<(u64, [Values; 2])>, Error> {
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = seeds.len().div_ceil(workers).max(1);
    let parts: Vec<Result<Vec<_>, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = seeds
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|&s| one(s).map(|v| (s, v)).map_err(|e| e.to_string()))
                        .collect()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Err("a worker thread panicked".into())))
            .collect()
    });
    let mut all = Vec::with_capacity(seeds.len());
    for part in parts {
        all.extend(part?);
    }
    all.sort_by_key(|(s, _)| *s);
    Ok(all)
}

/// The exact first line of a shard.
fn header() -> String {
    format!("seed,arm,{}", MEASURES.join(","))
}

fn csv(all: &[(u64, [Values; 2])]) -> String {
    let mut out = header();
    out.push('\n');
    for (seed, arms) in all {
        for (name, v) in ARMS.iter().zip(arms) {
            out.push_str(&format!("{seed},{name}"));
            for x in v {
                out.push_str(&format!(",{x}"));
            }
            out.push('\n');
        }
    }
    out
}

fn parse(text: &str) -> Result<Vec<(u64, [Values; 2])>, Error> {
    let mut rows: Vec<(u64, [Values; 2])> = vec![];
    let mut lines = text.lines();
    if lines.next() != Some(header().as_str()) {
        return Err("shard header is not the expected one".into());
    }
    for line in lines {
        let f: Vec<&str> = line.split(',').collect();
        if f.len() != 2 + MEASURES.len() {
            return Err(format!("bad row: {line}").into());
        }
        let seed: u64 = f[0].parse()?;
        let arm = ARMS.iter().position(|a| *a == f[1]).ok_or("bad arm")?;
        let mut v: Values = [0.0; MEASURES.len()];
        for (x, s) in v.iter_mut().zip(&f[2..]) {
            *x = s.parse()?;
        }
        if v.iter().any(|x| !x.is_finite()) {
            return Err(format!("seed {seed} arm {} has a nonfinite value", f[1]).into());
        }
        match rows.iter_mut().find(|r| r.0 == seed) {
            Some(r) if r.1[arm][0].is_nan() => r.1[arm] = v,
            Some(_) => return Err(format!("seed {seed} arm {} appears twice", f[1]).into()),
            None => {
                let mut arms = [[f64::NAN; MEASURES.len()]; 2];
                arms[arm] = v;
                rows.push((seed, arms));
            }
        }
    }
    Ok(rows)
}

/// Every `curiosity.csv` one level under `dir`; with `expect`, the seeds
/// must be exactly that inclusive range.
fn merged(dir: &Path, expect: Option<(u64, u64)>) -> Result<Vec<(u64, [Values; 2])>, Error> {
    let mut files = vec![];
    for entry in fs::read_dir(dir)? {
        let file = entry?.path().join("curiosity.csv");
        if file.is_file() {
            files.push(file);
        }
    }
    files.sort();
    let mut rows = vec![];
    for f in &files {
        rows.extend(parse(&fs::read_to_string(f)?)?);
    }
    rows.sort_by_key(|r| r.0);
    if rows
        .iter()
        .any(|r| r.1.iter().flatten().any(|x| x.is_nan()))
    {
        return Err("a seed lacks an arm".into());
    }
    if let Some((lo, hi)) = expect {
        let seeds: Vec<u64> = rows.iter().map(|r| r.0).collect();
        if seeds != (lo..=hi).collect::<Vec<_>>() {
            return Err(format!("seeds are not exactly {lo}-{hi} ({} found)", seeds.len()).into());
        }
    }
    Ok(rows)
}

fn worst(a: Verdict, b: Verdict) -> Verdict {
    match (a, b) {
        (Verdict::Missed, _) | (_, Verdict::Missed) => Verdict::Missed,
        (Verdict::Unclear, _) | (_, Verdict::Unclear) => Verdict::Unclear,
        _ => Verdict::Met,
    }
}

fn shown(i: &Interval, raw: &Interval) -> String {
    format!(
        "{:+.1}% [{:+.1}%, {:+.1}%], raw {:+.2} [{:+.2}, {:+.2}]",
        100.0 * i.mid,
        100.0 * i.lo,
        100.0 * i.hi,
        raw.mid,
        raw.lo,
        raw.hi
    )
}

/// C against R for measure `m`: typical change and raw mean difference.
fn paired(rows: &[(u64, [Values; 2])], m: usize) -> Result<(Interval, Interval), Error> {
    let col = |a: usize| rows.iter().map(|r| r.1[a][m]).collect::<Vec<_>>();
    let (r, c) = (col(0), col(1));
    let diffs: Vec<f64> = c.iter().zip(&r).map(|(c, r)| c - r).collect();
    Ok((Interval::change(&r, &c)?, Interval::mean(&diffs)?))
}

fn at(name: &str) -> usize {
    MEASURES.iter().position(|m| *m == name).unwrap_or(0)
}

/// A pinned mark: label, measure, verdict rule.
type Mark = (&'static str, &'static str, fn(&Interval) -> Verdict);

/// The pinned marks (docs/curiosity § Judging), none a headline.
const MARKS: [Mark; 8] = [
    ("1. F steps to adapt <= +10%", "f_steps", |i| {
        i.at_most(0.10)
    }),
    ("2. F sleeps 1-2,000 <= +10%", "f_sleeps1", |i| {
        i.at_most(0.10)
    }),
    ("3. F meals 1-2,000 >= -10%", "f_meals1", |i| {
        i.at_least(-0.10)
    }),
    ("4. F sleeps 8,001-10,000 <= +10%", "f_sleeps5", |i| {
        i.at_most(0.10)
    }),
    ("5. W steps to adapt <= +10%", "w_steps", |i| {
        i.at_most(0.10)
    }),
    ("6. W sleeps 1-2,000 <= +10%", "w_sleeps1", |i| {
        i.at_most(0.10)
    }),
    ("7. steps in the noise block <= -10%", "noise_steps", |i| {
        i.at_most(-0.10)
    }),
    ("8. steps in its twin block <= +10%", "twin_steps", |i| {
        i.at_most(0.10)
    }),
];

fn reading(all: Verdict) -> &'static str {
    match all {
        Verdict::Met => {
            "Reading: all eight marks met -> a default flip may be offered (own PR, Nano's OK, D15 home test as a hard limit)"
        }
        Verdict::Missed => {
            "Reading: a mark missed -> stays off; fix the named piece (D151), do not drop it"
        }
        Verdict::Unclear => {
            "Reading: a mark unclear, none missed -> stays off; fix or re-judge on a new block (D151)"
        }
    }
}

fn report(rows: &[(u64, [Values; 2])]) -> Result<(), Error> {
    let judged = rows.iter().map(|r| r.0).eq(JUDGED);
    println!(
        "curiosity: C vs R, paired, seeds {}..{} ({})",
        rows[0].0,
        rows[rows.len() - 1].0,
        rows.len()
    );
    let mut all = Verdict::Met;
    for (name, m, rule) in MARKS {
        let (i, raw) = paired(rows, at(m))?;
        let got = rule(&i);
        all = worst(all, got);
        println!("{name}: {} -> {got}", shown(&i, &raw));
    }
    println!("Reported only (reference, never a gate, D151):");
    for m in ["bush_sleeps", "bush_meals"] {
        let (i, raw) = paired(rows, at(m))?;
        println!("  {m} (3,000 steps): {}", shown(&i, &raw));
    }
    if judged {
        println!("{}", reading(all));
    } else {
        println!("Not the judged block {JUDGED:?}: no reading");
    }
    Ok(())
}

fn execute(args: &[String]) -> Result<(), Error> {
    let (mut range, mut merge, mut expect) = (None, None, None);
    let mut out = PathBuf::from("runs/curiosity");
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--range" => range = Some(seed_list(value)?),
            "--out" => out = PathBuf::from(value),
            "--merge" => merge = Some(PathBuf::from(value)),
            "--expect" => {
                let (a, b) = value.split_once('-').ok_or("--expect wants FROM-TO")?;
                expect = Some((a.parse()?, b.parse()?));
            }
            _ => return Err(format!("unknown flag: {flag}").into()),
        }
    }
    if let Some(dir) = merge {
        return report(&merged(&dir, expect)?);
    }
    let seeds = range.ok_or("--range or --merge is required")?;
    if seeds.is_empty() {
        return Err("--range is empty".into());
    }
    let all = lives(&seeds)?;
    fs::create_dir_all(&out)?;
    fs::write(out.join("curiosity.csv"), csv(&all))?;
    if all.len() >= 2 {
        report(&all)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if let Err(e) = execute(&args) {
        eprintln!("curiosity_judge: {e}\n\n{USAGE}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: u64) -> Vec<(u64, [Values; 2])> {
        (0..n)
            .map(|i| {
                (
                    5901 + i,
                    [
                        [1.0 + i as f64; MEASURES.len()],
                        [2.0 + i as f64; MEASURES.len()],
                    ],
                )
            })
            .collect()
    }

    #[test]
    fn csv_round_trips() {
        let r = rows(3);
        assert_eq!(parse(&csv(&r)).unwrap(), r);
    }

    #[test]
    fn a_duplicated_seed_arm_row_fails_closed() {
        let mut text = csv(&rows(2));
        let dup = text.lines().nth(1).unwrap().to_string();
        text.push_str(&dup);
        text.push('\n');
        assert!(parse(&text).is_err());
    }

    #[test]
    fn a_nonfinite_value_or_a_wrong_header_fails_closed() {
        let good = csv(&rows(1));
        assert!(parse(&good).is_ok());
        let nan = good.replacen(",1,1,1,", ",NaN,1,1,", 1);
        assert_ne!(nan, good);
        assert!(parse(&nan).is_err());
        let headerless: String = good.lines().skip(1).collect::<Vec<_>>().join("\n");
        assert!(parse(&headerless).is_err());
        assert!(parse(&good.replacen("f_steps", "w_steps", 1)).is_err());
    }

    #[test]
    fn a_noise_mark_needs_the_whole_interval_below_minus_ten_percent() {
        let i = |lo, hi| Interval {
            lo,
            mid: (lo + hi) / 2.0,
            hi,
        };
        assert_eq!(MARKS[6].2(&i(-0.3, -0.15)), Verdict::Met);
        assert_eq!(MARKS[6].2(&i(-0.3, 0.0)), Verdict::Unclear);
        assert_eq!(MARKS[6].2(&i(0.0, 0.1)), Verdict::Missed);
    }

    #[test]
    fn only_the_exact_block_gets_a_reading() {
        assert!(reading(Verdict::Met).contains("flip may be offered"));
        assert!(reading(Verdict::Missed).contains("fix"));
        assert_eq!(worst(Verdict::Met, Verdict::Unclear), Verdict::Unclear);
    }
}
