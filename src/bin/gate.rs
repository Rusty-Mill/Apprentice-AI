//! Gate experiment: does active memory's gate keep the diary small without
//! losing anything that matters?
//!
//! Each seed is lived twice, gate off and gate on: the language test's life
//! with no mentor (four upbringing worlds, then a new bush world and, from a
//! second upbringing, a new barren world), and the home test (home, then
//! home as left, home with a wall moved, three strangers). Rules are in
//! docs/gate/README.md.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use apprentice::judge::{Interval, Verdict, seed_list};
use apprentice::life::{Life, Measure, RAISED, Stay, lives};
use apprentice::memory::{Gate, Recall, Traffic};

const USAGE: &str = "\
usage: gate [--seeds N] [--from SEED] [--judge [--range LIST]] [--threshold X] [--span K] [--nap-every STEPS] [--sync-confirmed] [--out DIR]
       gate --merge DIR [--expect FROM-TO]

Seeds FROM..FROM+N-1 (default 101..110, the tuning seeds), or with --judge
the historical PR #19 seeds 1-100 and 111-210. --judge --range LIST prints
the D71 marks on spent/allocated ranges; historical block 2301-2500 is SPENT
(D71, D73) and locked fail-closed against live reruns (D14, D284), while fresh
block 7701-7900 is allocated to card #1902 (`Gate::TUNED`, D285). --merge reads
every DIR/*/gate.csv and prints a reading only on an active allocated block.";

/// Historical judging blocks already SPENT once: live simulation touching any
/// seed in these ranges fails closed (D13, D14, D71, D73, D225, D284, D285).
const SPENT_BLOCKS: &[(std::ops::RangeInclusive<u64>, &str)] =
    &[(2301..=2500, "D71, PR #63, run 46959387249")];

/// Active allocated 200-seed judging blocks, each locked to its candidate settings (D285).
const BLOCKS: &[(std::ops::RangeInclusive<u64>, Gate)] = &[(7701..=7900, Gate::TUNED)];

const CSV_HEADER: &str = "seed,gate,raised_sightings,raised_written,raised_naps,raised_sleeps,bush_sightings,bush_written,bush_naps,bush_unexpected,bush_unexpected_written,bush_sleeps,barren_written,barren_sleeps,barren_hopes,barren_meals,barren_futile,bush_meals,home_wrong_100,home_wrong_300";

type Error = Box<dyn std::error::Error>;

/// Share of unexpected sightings written; 1 when there were none.
fn let_through(t: &Traffic) -> f64 {
    if t.unexpected == 0 {
        return 1.0;
    }
    t.unexpected_written as f64 / t.unexpected as f64
}

/// Raw paired difference in home-test wrong answers the upper 90% bound
/// may reach (D15).
const HOME_LIMIT: f64 = 0.25;

/// Which marks to print: PR #19's rules, or the 2026-12 re-judging (D71).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marks {
    Original,
    Rejudge,
}

/// Parsed live simulation flags.
#[derive(Debug, PartialEq)]
struct Args {
    seeds: Vec<u64>,
    marks: Marks,
    gate: Gate,
    /// Diary capacity with the gate on, in steps; `None` keeps the default.
    capacity: Option<usize>,
    out: PathBuf,
}

#[derive(Debug, PartialEq)]
enum Mode {
    Live(Args),
    Merge {
        dir: PathBuf,
        expect: Option<(u64, u64)>,
    },
}

fn parse(args: &[String]) -> Result<Mode, String> {
    let (mut count, mut from, mut judge) = (10, 101, false);
    let mut gate = Gate::default();
    let mut capacity = None;
    let mut range = None;
    let mut out = PathBuf::from("runs/gate");
    let mut merge = None;
    let mut expect = None;
    let (mut saw_sim_flag, mut saw_override, mut saw_out) = (false, false, false);

    let mut it = args.iter();
    while let Some(flag) = it.next() {
        if flag == "--judge" {
            judge = true;
            saw_sim_flag = true;
            continue;
        }
        if flag == "--sync-confirmed" {
            gate.sync_confirmed = true;
            saw_override = true;
            continue;
        }
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        let bad = || format!("bad {flag}: {value}");
        match flag.as_str() {
            "--seeds" => {
                count = value.parse().map_err(|_| bad())?;
                saw_sim_flag = true;
            }
            "--from" => {
                from = value.parse().map_err(|_| bad())?;
                saw_sim_flag = true;
            }
            "--threshold" => {
                gate.threshold = value.parse().map_err(|_| bad())?;
                saw_override = true;
            }
            "--capacity" => {
                capacity = Some(value.parse().map_err(|_| bad())?);
                saw_override = true;
            }
            "--range" => {
                range = Some(seed_list(value)?);
                saw_sim_flag = true;
            }
            "--span" => {
                gate.span = value.parse().map_err(|_| bad())?;
                saw_override = true;
            }
            "--nap-every" => {
                let every: u64 = value.parse().map_err(|_| bad())?;
                if every == 0 {
                    return Err("--nap-every must be positive".into());
                }
                gate.nap_every = Some(every);
                saw_override = true;
            }
            "--out" => {
                out = PathBuf::from(value);
                saw_out = true;
            }
            "--merge" => merge = Some(PathBuf::from(value)),
            "--expect" => {
                let (a, b) = value
                    .split_once('-')
                    .ok_or_else(|| "--expect wants FROM-TO".to_string())?;
                let lo: u64 = a.parse().map_err(|_| bad())?;
                let hi: u64 = b.parse().map_err(|_| bad())?;
                if lo > hi {
                    return Err("--expect range is empty".into());
                }
                expect = Some((lo, hi));
            }
            _ => return Err(format!("unknown flag: {flag}")),
        }
    }

    if let Some(dir) = merge {
        if saw_sim_flag || saw_override || saw_out {
            return Err("--merge accepts only --expect FROM-TO".into());
        }
        return Ok(Mode::Merge { dir, expect });
    }
    if expect.is_some() {
        return Err("--expect requires --merge".into());
    }

    if count == 0 || gate.span == 0 {
        return Err("--seeds and --span must be positive".into());
    }
    let (seeds, mut marks) = match (judge, range) {
        (true, Some(r)) => (r, Marks::Rejudge),
        (true, None) => ((1..=100).chain(111..=210).collect(), Marks::Original),
        (false, None) => ((from..from + count).collect(), Marks::Original),
        (false, Some(_)) => return Err("--range needs --judge".into()),
    };
    if let Some((r, why)) = SPENT_BLOCKS
        .iter()
        .find(|(r, _)| seeds.iter().any(|s| r.contains(s)))
    {
        return Err(format!(
            "judging block {r:?} is already spent ({why}); follow-up runs require a newly allocated fresh block (D13, D14, D284)"
        ));
    }
    if let Some((r, pinned)) = BLOCKS
        .iter()
        .find(|(r, _)| seeds.iter().any(|s| r.contains(s)))
    {
        if !seeds.iter().all(|s| r.contains(s)) {
            return Err(format!(
                "seed range straddles allocated judging block {r:?} (D225, D285)"
            ));
        }
        if !judge {
            return Err(format!(
                "judging block {r:?} requires --judge --range (D285)"
            ));
        }
        if saw_override {
            return Err(format!(
                "judging block {r:?} runs only its pinned Gate::TUNED {pinned:?} with no overrides (D13, D225, D285)"
            ));
        }
        gate = *pinned;
        marks = Marks::Rejudge;
    }
    Ok(Mode::Live(Args {
        seeds,
        marks,
        gate,
        capacity,
        out,
    }))
}

fn csv(rows: &[(u64, Life, Life)]) -> String {
    let mut out = format!("{CSV_HEADER}\n");
    for (seed, off, on) in rows {
        for (name, l) in [("off", off), ("on", on)] {
            let (r, b) = (l.raised.traffic, l.bush.traffic);
            out.push_str(&format!(
                "{seed},{name},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                r.sightings,
                r.written,
                r.naps,
                l.raised.sleeps,
                b.sightings,
                b.written,
                b.naps,
                b.unexpected,
                b.unexpected_written,
                l.bush.sleeps,
                l.barren.traffic.written,
                l.barren.sleeps,
                l.barren.hopes,
                l.barren.meals,
                l.barren.futile,
                l.bush.meals,
                l.home.0,
                l.home.1,
            ));
        }
    }
    out
}

fn parse_csv_rows(
    text: &str,
    by_seed: &mut BTreeMap<u64, [Option<Life>; 2]>,
) -> Result<(), String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    if lines.next().map(str::trim) != Some(CSV_HEADER) {
        return Err("shard header is not the expected gate.csv header".into());
    }
    for line in lines {
        let f: Vec<&str> = line.trim().split(',').collect();
        if f.len() != 20 {
            return Err(format!("bad gate.csv row (expected 20 columns): {line}"));
        }
        let u64_at = |i: usize| -> Result<u64, String> {
            f[i].parse().map_err(|_| format!("bad u64 in row: {line}"))
        };
        let u32_at = |i: usize| -> Result<u32, String> {
            f[i].parse().map_err(|_| format!("bad u32 in row: {line}"))
        };
        let seed = u64_at(0)?;
        let arm = match f[1] {
            "off" => 0,
            "on" => 1,
            _ => return Err(format!("unknown gate arm in row: {line}")),
        };
        let life = Life {
            raised: Stay {
                sleeps: u32_at(5)?,
                traffic: Traffic {
                    sightings: u64_at(2)?,
                    written: u64_at(3)?,
                    naps: u64_at(4)?,
                    ..Traffic::default()
                },
                ..Stay::default()
            },
            bush: Stay {
                sleeps: u32_at(11)?,
                meals: u32_at(17)?,
                traffic: Traffic {
                    sightings: u64_at(6)?,
                    written: u64_at(7)?,
                    naps: u64_at(8)?,
                    unexpected: u64_at(9)?,
                    unexpected_written: u64_at(10)?,
                    ..Traffic::default()
                },
                ..Stay::default()
            },
            barren: Stay {
                sleeps: u32_at(13)?,
                hopes: u32_at(14)?,
                meals: u32_at(15)?,
                futile: u32_at(16)?,
                traffic: Traffic {
                    written: u64_at(12)?,
                    ..Traffic::default()
                },
            },
            home: (u32_at(18)?, u32_at(19)?),
            strangers_home: 0,
            bush_raised: [Stay::default(); RAISED],
            barren_raised: [Stay::default(); RAISED],
        };
        let slot = &mut by_seed.entry(seed).or_insert([None, None])[arm];
        if slot.replace(life).is_some() {
            return Err(format!("seed {seed} gate {} appears twice", f[1]));
        }
    }
    Ok(())
}

fn merged_gate(dir: &Path, expect: Option<(u64, u64)>) -> Result<Vec<(u64, Life, Life)>, Error> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let file = entry?.path().join("gate.csv");
        if file.is_file() {
            files.push(file);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!("no shard gate.csv files found under {dir:?}").into());
    }
    let mut by_seed: BTreeMap<u64, [Option<Life>; 2]> = BTreeMap::new();
    for f in &files {
        parse_csv_rows(&fs::read_to_string(f)?, &mut by_seed)?;
    }
    if let Some((lo, hi)) = expect {
        let seeds: Vec<u64> = by_seed.keys().copied().collect();
        if seeds != (lo..=hi).collect::<Vec<_>>() {
            return Err(format!("seeds are not exactly {lo}-{hi} ({} found)", seeds.len()).into());
        }
    }
    let mut rows = Vec::with_capacity(by_seed.len());
    for (seed, [off, on]) in by_seed {
        let (Some(off), Some(on)) = (off, on) else {
            return Err(format!("seed {seed} lacks an arm").into());
        };
        rows.push((seed, off, on));
    }
    if rows.len() < 2 {
        return Err("need at least 2 seeds to judge".into());
    }
    Ok(rows)
}

fn worst(a: Verdict, b: Verdict) -> Verdict {
    match (a, b) {
        (Verdict::Missed, _) | (_, Verdict::Missed) => Verdict::Missed,
        (Verdict::Unclear, _) | (_, Verdict::Unclear) => Verdict::Unclear,
        (Verdict::Met, Verdict::Met) => Verdict::Met,
    }
}

fn reading(v_m1: Verdict, v_m2: Verdict, v_m3: Verdict, v_m4: Verdict) -> &'static str {
    if v_m4 == Verdict::Missed {
        "Reading: missed — Mark 4 missed: the gate is dropping unexpected sightings (bug; stop, D71)"
    } else if [v_m1, v_m2, v_m3].contains(&Verdict::Missed) {
        "Reading: missed — pinned D71 mark(s) missed; gate stays off by default, fix forward (D71, D73, D151)"
    } else if [v_m1, v_m2, v_m3, v_m4].contains(&Verdict::Unclear) {
        "Reading: unclear — no mark missed, at least one 90% interval straddles its bar; gate stays off (D71, D151)"
    } else {
        "Reading: met — all four D71 marks met (#1902); a default flip may be offered in its own PR with Nano's OK (D1)"
    }
}

fn is_judged_block(rows: &[(u64, Life, Life)]) -> bool {
    BLOCKS
        .iter()
        .any(|(r, _)| rows.len() == 200 && rows.iter().map(|row| row.0).eq(r.clone()))
}

/// Paired typical change ON vs OFF of `f`, and its raw mean difference.
fn paired(rows: &[(u64, Life, Life)], f: fn(&Life) -> f64) -> Result<(Interval, Interval), Error> {
    let base: Vec<f64> = rows.iter().map(|r| f(&r.1)).collect();
    let test: Vec<f64> = rows.iter().map(|r| f(&r.2)).collect();
    let diffs: Vec<f64> = test.iter().zip(&base).map(|(t, b)| t - b).collect();
    Ok((Interval::change(&base, &test)?, Interval::mean(&diffs)?))
}

fn shown(i: &Interval, raw: &Interval) -> String {
    format!(
        "{:+.0}% [{:+.0}%, {:+.0}%], raw {:+.2} [{:+.2}, {:+.2}]",
        100.0 * i.mid,
        100.0 * i.lo,
        100.0 * i.hi,
        raw.mid,
        raw.lo,
        raw.hi
    )
}

/// The 2026-12 re-judging marks (docs/gate/README.md, D71, D285).
fn rejudge(rows: &[(u64, Life, Life)]) -> Result<(), Error> {
    let bush: Measure = ("bush sleeps", |l| f64::from(l.bush.sleeps));
    let barren: Measure = ("barren sleeps", |l| f64::from(l.barren.sleeps));
    let home: Measure = ("home-test wrong answers (100 steps)", |l| {
        f64::from(l.home.0)
    });
    let (c_bush, raw_bush) = paired(rows, bush.1)?;
    let v_m1 = c_bush.at_most(0.10);
    println!(
        "1. {} at most +10% {}: {}",
        bush.0,
        shown(&c_bush, &raw_bush),
        v_m1
    );
    println!("2. no other regressions (each at most +10%):");
    let (c_barren, raw_barren) = paired(rows, barren.1)?;
    let v_m2a = c_barren.at_most(0.10);
    println!(
        "   {} {}: {}",
        barren.0,
        shown(&c_barren, &raw_barren),
        v_m2a
    );
    let (c_home, raw_home) = paired(rows, home.1)?;
    let v_m2b = c_home.at_most(0.10);
    println!("   {} {}: {}", home.0, shown(&c_home, &raw_home), v_m2b);
    let v_m2 = worst(v_m2a, v_m2b);
    let v_m3 = raw_home.at_most(HOME_LIMIT);
    println!(
        "3. home-test limit, raw wrong ON - OFF upper 90% {:+.2} (at most {HOME_LIMIT:+.2}): {v_m3}",
        raw_home.hi
    );
    let through: Vec<f64> = rows
        .iter()
        .map(|r| let_through(&r.2.bush.traffic))
        .collect();
    let share = Interval::median(&through)?;
    let v_m4 = share.at_least(0.95);
    println!(
        "4. unexpected sightings written, median share {:.3} [{:.3}, {:.3}]: {v_m4}",
        share.mid, share.lo, share.hi,
    );
    println!("Reported only, ON vs OFF:");
    let reported: [Measure; 10] = [
        ("bush diary writes", |l| l.bush.traffic.written as f64),
        ("bush naps", |l| l.bush.traffic.naps as f64),
        ("barren false hopes", |l| f64::from(l.barren.hopes)),
        ("bush meals", |l| f64::from(l.bush.meals)),
        ("barren meals", |l| f64::from(l.barren.meals)),
        ("barren futile returns", |l| f64::from(l.barren.futile)),
        ("upbringing diary writes", |l| {
            l.raised.traffic.written as f64
        }),
        ("upbringing naps", |l| l.raised.traffic.naps as f64),
        ("upbringing sleeps", |l| f64::from(l.raised.sleeps)),
        ("home-test wrong answers (300 steps)", |l| {
            f64::from(l.home.1)
        }),
    ];
    for (name, f) in reported {
        let (c, raw) = paired(rows, f)?;
        println!("   {name} {}", shown(&c, &raw));
    }
    if is_judged_block(rows) {
        println!("{}", reading(v_m1, v_m2, v_m3, v_m4));
    } else {
        println!(
            "Not an active allocated judging block (2301..=2500 is spent under D71): no reading"
        );
    }
    Ok(())
}

fn report(rows: &[(u64, Life, Life)]) -> Result<(), Error> {
    let pair = |f: fn(&Life) -> f64| -> Result<Interval, Error> {
        let base: Vec<f64> = rows.iter().map(|r| f(&r.1)).collect();
        let test: Vec<f64> = rows.iter().map(|r| f(&r.2)).collect();
        Ok(Interval::change(&base, &test)?)
    };
    let pct = |i: &Interval| {
        format!(
            "{:+.0}% [{:+.0}%, {:+.0}%]",
            100.0 * i.mid,
            100.0 * i.lo,
            100.0 * i.hi
        )
    };
    let written = pair(|l| l.bush.traffic.written as f64)?;
    println!(
        "1. bush-world diary writes {}: {}",
        pct(&written),
        written.at_most(-0.5)
    );
    let naps = pair(|l| l.bush.traffic.naps as f64)?;
    println!("2. bush-world naps {}: {}", pct(&naps), naps.at_most(-0.3));
    let through: Vec<f64> = rows
        .iter()
        .map(|r| let_through(&r.2.bush.traffic))
        .collect();
    let share = Interval::median(&through)?;
    println!(
        "3. unexpected sightings written, median share {:.3} [{:.3}, {:.3}]: {}",
        share.mid,
        share.lo,
        share.hi,
        share.at_least(0.95)
    );
    println!("4. no regressions (each at most +10%):");
    let checks: [Measure; 4] = [
        ("bush sleeps", |l| f64::from(l.bush.sleeps)),
        ("barren sleeps", |l| f64::from(l.barren.sleeps)),
        ("barren false hopes", |l| f64::from(l.barren.hopes)),
        ("home-test wrong answers (100 steps)", |l| {
            f64::from(l.home.0)
        }),
    ];
    for (name, f) in checks {
        let i = pair(f)?;
        println!("   {name} {}: {}", pct(&i), i.at_most(0.1));
    }
    println!("Reported only:");
    let reported: [Measure; 4] = [
        ("upbringing diary writes", |l| {
            l.raised.traffic.written as f64
        }),
        ("upbringing naps", |l| l.raised.traffic.naps as f64),
        ("upbringing sleeps", |l| f64::from(l.raised.sleeps)),
        ("home-test wrong answers (300 steps)", |l| {
            f64::from(l.home.1)
        }),
    ];
    for (name, f) in reported {
        println!("   {name} {}", pct(&pair(f)?));
    }
    let sum = |f: fn(&Life) -> f64, on: bool| -> f64 {
        rows.iter()
            .map(|r| f(if on { &r.2 } else { &r.1 }))
            .sum::<f64>()
            / rows.len() as f64
    };
    let means: [Measure; 8] = [
        ("barren meals", |l| f64::from(l.barren.meals)),
        ("barren futile returns", |l| f64::from(l.barren.futile)),
        ("bush meals", |l| f64::from(l.bush.meals)),
        ("bush writes", |l| l.bush.traffic.written as f64),
        ("bush naps", |l| l.bush.traffic.naps as f64),
        ("bush sleeps", |l| f64::from(l.bush.sleeps)),
        ("barren false hopes", |l| f64::from(l.barren.hopes)),
        ("home wrong (100)", |l| f64::from(l.home.0)),
    ];
    for (name, f) in means {
        println!(
            "   mean {name}: off {:.1}, on {:.1}",
            sum(f, false),
            sum(f, true)
        );
    }
    Ok(())
}

fn execute(mode: &Mode) -> Result<(), Error> {
    match mode {
        Mode::Merge { dir, expect } => {
            let rows = merged_gate(dir, *expect)?;
            rejudge(&rows)
        }
        Mode::Live(args) => {
            let off = Recall::default();
            let on = Recall {
                gate: Some(args.gate),
                capacity: args.capacity.unwrap_or(off.capacity),
                ..off
            };
            let rows = lives(&args.seeds, off, on)?;
            if rows.len() >= 2 {
                match args.marks {
                    Marks::Original => report(&rows)?,
                    Marks::Rejudge => rejudge(&rows)?,
                }
            }
            fs::create_dir_all(&args.out)?;
            fs::write(args.out.join("gate.csv"), csv(&rows))?;
            Ok(())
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
    if let Err(e) = execute(&mode) {
        eprintln!("gate: {e}");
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

    fn sample_rows(seeds: std::ops::RangeInclusive<u64>) -> Vec<(u64, Life, Life)> {
        seeds
            .map(|s| {
                let mk = |offset: u32| Life {
                    raised: Stay {
                        sleeps: 10 + offset,
                        traffic: Traffic {
                            sightings: 36_000,
                            written: 4_000 + u64::from(offset),
                            naps: 20,
                            ..Traffic::default()
                        },
                        ..Stay::default()
                    },
                    bush: Stay {
                        sleeps: 8 + offset,
                        meals: 280,
                        traffic: Traffic {
                            sightings: 36_000,
                            written: 4_200,
                            naps: 30,
                            unexpected: 100,
                            unexpected_written: 100,
                            ..Traffic::default()
                        },
                        ..Stay::default()
                    },
                    barren: Stay {
                        sleeps: 7 + offset,
                        hopes: 3,
                        meals: 140,
                        futile: 5,
                        traffic: Traffic {
                            written: 2_000,
                            ..Traffic::default()
                        },
                    },
                    home: (offset, offset),
                    strangers_home: 0,
                    bush_raised: [Stay::default(); RAISED],
                    barren_raised: [Stay::default(); RAISED],
                };
                (s, mk(1), mk(0))
            })
            .collect()
    }

    #[test]
    fn parses_gate_tuned_locks_spent_2301_2500_and_locks_7701_7900() {
        let Mode::Live(ok) = parse(&args(&[
            "--judge",
            "--range",
            "101-110",
            "--nap-every",
            "96",
            "--sync-confirmed",
        ]))
        .unwrap() else {
            panic!("expected live mode");
        };
        assert_eq!(ok.gate, Gate::TUNED);
        assert_eq!(ok.marks, Marks::Rejudge);

        // Historical --judge with no --range still targets 1..=100,111..=210 on Gate::default().
        let Mode::Live(hist) = parse(&args(&["--judge"])).unwrap() else {
            panic!("expected live mode");
        };
        assert_eq!(hist.seeds.len(), 200);
        assert_eq!(hist.gate, Gate::default());
        assert_eq!(hist.marks, Marks::Original);

        // Spent 2301..=2500 fails closed against live reruns.
        assert!(parse(&args(&["--judge", "--range", "2301-2500"])).is_err());
        assert!(parse(&args(&["--nap-every", "0"])).is_err());

        // Allocated 7701..=7900 defaults to Gate::TUNED and refuses overrides, mixed spans, or missing --judge.
        let Mode::Live(alloc) = parse(&args(&["--judge", "--range", "7701-7725"])).unwrap() else {
            panic!("expected live mode");
        };
        assert_eq!(alloc.gate, Gate::TUNED);
        assert_eq!(alloc.marks, Marks::Rejudge);
        assert!(parse(&args(&["--from", "7701", "--seeds", "25"])).is_err());
        assert!(parse(&args(&["--judge", "--range", "7700-7724"])).is_err());
        assert!(
            parse(&args(&[
                "--judge",
                "--range",
                "7701-7725",
                "--threshold",
                "0.1"
            ]))
            .is_err()
        );
        assert!(
            parse(&args(&[
                "--judge",
                "--range",
                "7701-7725",
                "--nap-every",
                "64"
            ]))
            .is_err()
        );
    }

    #[test]
    fn gate_csv_round_trips_and_fails_closed_on_duplicates_or_bad_rows() {
        let rows = sample_rows(7701..=7703);
        let text = csv(&rows);
        let mut by_seed = BTreeMap::new();
        parse_csv_rows(&text, &mut by_seed).unwrap();
        let rebuilt: Vec<_> = by_seed
            .into_iter()
            .map(|(s, [off, on])| (s, off.unwrap(), on.unwrap()))
            .collect();
        assert_eq!(csv(&rebuilt), text);

        // Duplicate row fails closed.
        let mut dup = BTreeMap::new();
        parse_csv_rows(&text, &mut dup).unwrap();
        assert!(parse_csv_rows(&text, &mut dup).is_err());

        // Bad header or non-integer fails closed.
        let mut bad = BTreeMap::new();
        assert!(parse_csv_rows(&text.replacen("seed,gate", "seed,arm", 1), &mut bad).is_err());
        assert!(parse_csv_rows(&text.replacen(",36000,", ",NaN,", 1), &mut bad).is_err());

        // Strict reading precedence (D71, D103, D285).
        assert!(
            reading(Verdict::Met, Verdict::Met, Verdict::Met, Verdict::Missed)
                .contains("Mark 4 missed")
        );
        assert!(
            reading(Verdict::Missed, Verdict::Met, Verdict::Met, Verdict::Met)
                .contains("fix forward")
        );
        assert!(
            reading(Verdict::Unclear, Verdict::Met, Verdict::Met, Verdict::Met).contains("unclear")
        );
        assert!(
            reading(Verdict::Met, Verdict::Met, Verdict::Met, Verdict::Met)
                .contains("all four D71 marks met")
        );
        assert!(is_judged_block(&sample_rows(7701..=7900)));
        assert!(!is_judged_block(&sample_rows(7701..=7725)));
    }
}
