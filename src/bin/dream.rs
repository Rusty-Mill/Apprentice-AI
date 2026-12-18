//! Dreaming (docs/dream, D209-D216): each seed is lived under three arms,
//! N the runtime default without dreams, R dreams without splices and D
//! dreams with splices (the default since D216), paired seed by seed. Marks are pinned in docs/dream § How to judge it
//! (D13); a miss means fix the piece, not drop it (D151).

use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use apprentice::judge::Interval;
use apprentice::life::{self, BUSH_STEPS, Life, Setting, Stay, WORLD_STEPS, bushes, upbringing};
use apprentice::memory::{Dream, Dreams, Recall};

const USAGE: &str = "\
usage: dream [--seeds N] [--from SEED | --list A,B-C] [--out DIR] | --merge DIR [--expect FROM-TO]

Lives each seed three times (N no dreams, R dreams without splices, D dreams
with splices) and prints each mark's paired change with its 90% interval.
Defaults: seeds 101..110 (spent tuning seeds). Writes DIR/dream.csv (default
runs/dream). Living refuses any seed outside the spent tuning block
101-110, before any work; a fresh block needs Nano's OK (D14, D212).
--merge DIR reports from the shard files under DIR, strictly; --expect
requires exactly the seeds FROM..=TO.";

/// The spent tuning seeds this bin may live (docs/dream), as in `bin fire`.
const SPENT: RangeInclusive<u64> = 101..=110;

type Error = Box<dyn std::error::Error + Send + Sync>;

struct Args {
    seeds: Vec<u64>,
    out: PathBuf,
    merge: Option<PathBuf>,
    expect: Option<(u64, u64)>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let (mut count, mut from, mut list): (u64, u64, _) = (10, 101, None);
    let mut out = PathBuf::from("runs/dream");
    let (mut merge, mut expect) = (None, None);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        let bad = || format!("bad {flag}: {value}");
        match flag.as_str() {
            "--seeds" => count = value.parse().map_err(|_| bad())?,
            "--from" => from = value.parse().map_err(|_| bad())?,
            "--list" => list = Some(apprentice::judge::seed_list(value)?),
            "--expect" => {
                let range = value.split_once('-');
                let pair = range.and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
                expect = Some(pair.ok_or_else(bad)?);
            }
            "--merge" => merge = Some(PathBuf::from(value)),
            "--out" => out = PathBuf::from(value),
            _ => return Err(format!("unknown flag: {flag}")),
        }
    }
    if count == 0 {
        return Err("--seeds must be positive".into());
    }
    let seeds = match list {
        Some(list) => list,
        None => {
            let end = from.checked_add(count).ok_or_else(|| outside(from))?;
            (from..end).collect()
        }
    };
    if merge.is_none() {
        tuning_only(&seeds)?;
    }
    Ok(Args {
        seeds,
        out,
        merge,
        expect,
    })
}

/// Refuses a run that would live any seed outside the spent tuning block,
/// so no fresh seed is spent by a flag (D14). Merging is not living.
fn tuning_only(seeds: &[u64]) -> Result<(), String> {
    match seeds.iter().find(|s| !SPENT.contains(s)) {
        Some(&seed) => Err(outside(seed)),
        None => Ok(()),
    }
}

fn outside(seed: u64) -> String {
    format!(
        "seed {seed} is outside the spent tuning block {}-{}; a fresh block needs Nano's OK (D14)",
        SPENT.start(),
        SPENT.end()
    )
}

/// The three arms: the runtime default without dreams (N), with dreams but
/// no splices (R), and with dreams as designed (D). Nothing else differs.
fn arms() -> [Recall; 3] {
    let n = Recall {
        dream: None,
        ..Recall::default()
    };
    let d = Recall {
        dream: Some(Dream::default()),
        ..n
    };
    let r = Recall {
        dream: Some(Dream {
            splice: 0.0,
            ..Dream::default()
        }),
        ..n
    };
    [n, r, d]
}

const NAMES: [&str; 3] = ["N", "R", "D"];

/// What one seed showed under one arm.
struct Measured {
    life: Life,
    /// The stay back in world A after A then B.
    back: Stay,
    /// What dreaming did over A, B and back to A.
    dreams: Dreams,
}

/// World A, then world B, then A again (the first two upbringing worlds
/// before a bush test): the stay back in A, and what dreaming did.
fn back_to_a(setting: Setting, seed: u64) -> Result<(Stay, Dreams), Error> {
    let [a, b, ..] = upbringing(seed, &bushes());
    let mut mind = setting.mind(seed);
    life::live(&mut mind, a.0.clone(), a.1, WORLD_STEPS)?;
    life::live(&mut mind, b.0, b.1, WORLD_STEPS)?;
    let back = life::live(&mut mind, a.0, a.1, WORLD_STEPS)?;
    Ok((back, mind.model().dreams()))
}

fn measure(recall: Recall, seed: u64) -> Result<Measured, Error> {
    let setting = Setting::from(recall);
    let (back, dreams) = back_to_a(setting, seed)?;
    Ok(Measured {
        life: life::life(setting, seed)?,
        back,
        dreams,
    })
}

/// Log-loss per first sighting in a stay, in nats.
fn first_loss(s: &Stay) -> f64 {
    s.traffic.first_loss_milli as f64 / 1000.0 / s.traffic.firsts.max(1) as f64
}

/// A count over the bush test world per 1,000 steps.
fn per_1k(count: u32) -> f64 {
    f64::from(count) * 1000.0 / BUSH_STEPS as f64
}

fn ratio(a: u64, b: u64) -> f64 {
    a as f64 / b.max(1) as f64
}

type Measure = (&'static str, fn(&Measured) -> f64);

/// Per-seed measures, in CSV column order: the five judged (marks 1-3),
/// then the reported lines.
const MEASURES: [Measure; 8] = [
    ("back_a_loss", |m| first_loss(&m.back)),
    ("new_world_loss", |m| first_loss(&m.life.bush)),
    ("home_wrong_100", |m| f64::from(m.life.home.0)),
    ("bush_sleeps_1k", |m| per_1k(m.life.bush.sleeps)),
    ("barren_sleeps", |m| f64::from(m.life.barren.sleeps)),
    ("walks_per_sleep", |m| {
        ratio(m.dreams.walks, m.dreams.sleeps)
    }),
    ("splices_per_walk", |m| {
        ratio(m.dreams.splices, m.dreams.walks)
    }),
    ("filtered_share", |m| {
        ratio(m.dreams.squares - m.dreams.kept, m.dreams.squares)
    }),
];

type Row = (u64, [Vec<f64>; 3]);

fn row(seed: u64) -> Result<Row, Error> {
    let mut lives = arms().map(|recall| measure(recall, seed).map(|m| values(&m)));
    let mut take = |i: usize| std::mem::replace(&mut lives[i], Ok(Vec::new()));
    Ok((seed, [take(0)?, take(1)?, take(2)?]))
}

fn values(m: &Measured) -> Vec<f64> {
    MEASURES.iter().map(|f| f.1(m)).collect()
}

/// Every seed's row, spread over the machine's cores, in seed order.
fn rows(seeds: &[u64]) -> Result<Vec<Row>, Error> {
    let workers = thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = seeds.len().div_ceil(workers).max(1);
    let parts: Vec<Result<Vec<Row>, Error>> = thread::scope(|scope| {
        let handles: Vec<_> = seeds
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(|&s| row(s)).collect()))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err("a worker panicked".into())))
            .collect()
    });
    let mut all = Vec::new();
    for part in parts {
        all.extend(part?);
    }
    Ok(all)
}

fn csv(rows: &[Row]) -> String {
    let names: Vec<&str> = MEASURES.iter().map(|m| m.0).collect();
    let mut out = format!("seed,setting,{}\n", names.join(","));
    for (seed, arms) in rows {
        for (name, vals) in NAMES.iter().zip(arms) {
            let vals: Vec<String> = vals.iter().map(f64::to_string).collect();
            out.push_str(&format!("{seed},{name},{}\n", vals.join(",")));
        }
    }
    out
}

/// Reads every shard `dream.csv` one level under `dir` back into rows,
/// strictly (`judge::parse_shards`).
fn merge(dir: &Path, expect: Option<(u64, u64)>) -> Result<Vec<Row>, Error> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let file = entry?.path().join("dream.csv");
        if file.is_file() {
            files.push(file);
        }
    }
    files.sort();
    let texts = files
        .iter()
        .map(fs::read_to_string)
        .collect::<Result<Vec<_>, _>>()?;
    let header = csv(&[]);
    let rows =
        apprentice::judge::parse_shards(&texts, header.trim_end(), &NAMES, MEASURES.len(), expect)?;
    rows.into_iter()
        .map(|(seed, arms)| {
            let arms: [Vec<f64>; 3] = arms
                .try_into()
                .map_err(|_| format!("seed {seed}: expected three arms"))?;
            Ok((seed, arms))
        })
        .collect()
}

fn column(rows: &[Row], arm: usize, m: usize) -> Vec<f64> {
    rows.iter().map(|r| r.1[arm][m]).collect()
}

fn pct(i: &Interval) -> String {
    format!(
        "{:+.1}% [{:+.1}%, {:+.1}%]",
        100.0 * i.mid,
        100.0 * i.lo,
        100.0 * i.hi
    )
}

const N: usize = 0;
const R: usize = 1;
const D: usize = 2;

/// The marks as pinned in docs/dream (D13), each with its verdict.
fn report(rows: &[Row]) -> Result<(), Error> {
    let change =
        |base: usize, m: usize| Interval::change(&column(rows, base, m), &column(rows, D, m));
    let i = change(N, 0)?;
    println!(
        "(1) loss back in world A, D vs N {}: {}",
        pct(&i),
        i.at_most(-0.03)
    );
    let i = change(R, 1)?;
    println!(
        "(2) loss in a never-seen world, D vs R {}: {}",
        pct(&i),
        i.at_most(-0.02)
    );
    let diff: Vec<f64> = column(rows, D, 2)
        .iter()
        .zip(column(rows, N, 2))
        .map(|(d, n)| d - n)
        .collect();
    let i = Interval::mean(&diff)?;
    println!(
        "(3) home wrong@100, raw D-N {:+.3} [{:+.3}, {:+.3}]: {}",
        i.mid,
        i.lo,
        i.hi,
        i.at_most(0.25)
    );
    let i = change(N, 3)?;
    println!("(3) bush sleeps, D vs N {}: {}", pct(&i), i.at_most(0.10));
    let i = change(N, 4)?;
    println!("(3) barren sleeps, D vs N {}: {}", pct(&i), i.at_most(0.10));
    println!("Means ({}), reported lines included:", NAMES.join(", "));
    for (m, (name, _)) in MEASURES.iter().enumerate() {
        let means: Vec<String> = (0..NAMES.len())
            .map(|a| {
                let xs = column(rows, a, m);
                format!("{:.3}", xs.iter().sum::<f64>() / xs.len() as f64)
            })
            .collect();
        println!("   {name}: {}", means.join(", "));
    }
    Ok(())
}

fn execute(args: &Args) -> Result<(), Error> {
    if let Some(dir) = &args.merge {
        let rows = merge(dir, args.expect)?;
        println!("dream merged: {} seeds from {}", rows.len(), dir.display());
        return report(&rows);
    }
    for (name, recall) in NAMES.iter().zip(arms()) {
        println!("{name} recall: {recall:?}");
    }
    let rows = rows(&args.seeds)?;
    // Written before the report, so a one-seed shard keeps its rows.
    fs::create_dir_all(&args.out)?;
    fs::write(args.out.join("dream.csv"), csv(&rows))?;
    report(&rows)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let args = match parse(&args) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Err(e) = execute(&args) {
        eprintln!("dream: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arms_differ_only_in_dreams_and_splices() {
        let [n, r, d] = arms();
        assert_eq!(d, Recall::default());
        assert_eq!(n.dream, None);
        assert_eq!(d.dream, Some(Dream::default()));
        assert_eq!(Recall { dream: None, ..r }, n);
        assert_eq!(Recall { dream: None, ..d }, n);
        let (rd, dd) = (r.dream.unwrap_or_default(), d.dream.unwrap_or_default());
        assert_eq!(rd.splice, 0.0);
        assert_eq!(Dream { splice: 0.0, ..dd }, rd);
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    fn seeds(list: &[&str]) -> Result<Vec<u64>, String> {
        parse(&args(list)).map(|a| a.seeds)
    }

    #[test]
    fn living_accepts_the_spent_tuning_block_and_its_subsets() {
        let all: Vec<u64> = (101..=110).collect();
        assert_eq!(seeds(&[]), Ok(all.clone()));
        assert_eq!(seeds(&["--seeds", "10"]), Ok(all));
        assert_eq!(seeds(&["--seeds", "2"]), Ok(vec![101, 102]));
        assert_eq!(
            seeds(&["--from", "108", "--seeds", "3"]),
            Ok(vec![108, 109, 110])
        );
        assert_eq!(
            seeds(&["--list", "101,105-106,110"]),
            Ok(vec![101, 105, 106, 110])
        );
    }

    #[test]
    fn living_refuses_any_seed_outside_the_block() {
        for bad in [
            &["--seeds", "11"][..],
            &["--from", "100", "--seeds", "2"],
            &["--from", "110", "--seeds", "2"],
            &["--from", "5501"],
            &["--from", "18446744073709551615", "--seeds", "2"],
            &["--list", "101,111"],
            &["--list", "4701-4710"],
        ] {
            let err = seeds(bad).expect_err("outside the block");
            assert!(
                err.contains("outside the spent tuning block 101-110"),
                "{bad:?}: {err}"
            );
        }
    }

    #[test]
    fn merging_keeps_its_own_seed_check() {
        let merged = parse(&args(&["--merge", "runs/x", "--expect", "5501-5700"]));
        assert_eq!(merged.map(|a| a.expect), Ok(Some((5501, 5700))));
    }

    #[test]
    fn rows_round_trip_through_a_shard() {
        let rows = vec![(7, [vec![1.0; 8], vec![2.0; 8], vec![3.5; 8]])];
        let dir = std::env::temp_dir().join(format!("dream-shard-{}", std::process::id()));
        let shard = dir.join("0");
        fs::create_dir_all(&shard).ok();
        fs::write(shard.join("dream.csv"), csv(&rows)).ok();
        let back = merge(&dir, Some((7, 7))).map_err(|e| e.to_string());
        fs::remove_dir_all(&dir).ok();
        assert_eq!(back, Ok(rows));
    }
}
