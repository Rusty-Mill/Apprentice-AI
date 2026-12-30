//! Walls: the stage after walking. Lives the clone learner through
//! turning, walking and walls in one life per seed and judges the marks
//! pinned in `docs/walls/README.md`.

use std::process::ExitCode;

use apprentice::clones::Trace;
use apprentice::judge::{Interval, JudgeError, Verdict};
use apprentice::walls::{Life, Marks, Walled, live_seeds};

const USAGE: &str = "\
usage: walls [--from SEED] [--seeds N] [--turning S] [--walking S] [--walls S]
             [--clones C] [--recruit R] [--persist P] [--jitter J] [--cap N]
             [--trace DECAY [--floor F]] [--out DIR]
       walls --merge DIR --from F --seeds 200

Seeds FROM..FROM+N-1 (default 101..102, smoke; tune on --from 201 --seeds 10).
Prints each seed, then the marks. A reading is printed only for the judging
blocks 3501..3700 (pinned life, spent), 5501..5700 (--cap 100, D217, spent),
and 5701..5900 (--cap 100 --trace 1.0 --floor 0.0001, D247/D250, allocated).";

const PASS_ONE: f64 = 0.95;
const PASS_TWO: f64 = 0.90;
const PASS_LONG: f64 = 0.90;
const PASS_SHARE: f64 = 0.95;
/// Marks 3 and 4: largest drop that counts as held.
const HELD_DROP: f64 = 0.05;
/// Judging blocks, each judged once, with the only life it runs: 3501-3700
/// the pinned life (D108, D159, spent); 5501-5700 the capped candidate (D217,
/// D225, spent); 5701-5900 the traced candidate (D247, D250, allocated).
const BLOCKS: [(std::ops::RangeInclusive<u64>, Life); 3] = [
    (3501..=3700, Life::PINNED),
    (5501..=5700, Life::CAPPED),
    (5701..=5900, Life::TRACED),
];

/// Index of the block `seeds` touch, if any.
fn block_of(seeds: &[u64]) -> Option<usize> {
    BLOCKS
        .iter()
        .position(|(r, _)| seeds.iter().any(|s| r.contains(s)))
}

/// Every judging block `seeds` touch must be run with its own life, so a range
/// that spans two blocks cannot spend one of them under the other's life.
fn check_blocks(seeds: &[u64], life: &Life) -> Result<(), String> {
    let wrong = BLOCKS
        .iter()
        .find(|(r, l)| seeds.iter().any(|s| r.contains(s)) && life != l);
    match wrong {
        Some((r, l)) => Err(format!(
            "judging block {r:?} runs only its pinned life {l:?} (D159, D217, D247, D250)"
        )),
        None => Ok(()),
    }
}

struct Args {
    seeds: Vec<u64>,
    life: Life,
    /// Write `walls.csv` here (one shard of a judging block).
    out: Option<String>,
    /// Read every `shard-*/walls.csv` here instead of living the seeds.
    merge: Option<String>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let (mut from, mut n) = (101_u64, 2_u64);
    let mut life = Life::PINNED;
    let (mut trace_decay, mut trace_floor): (Option<f64>, Option<f64>) = (None, None);
    let (mut out, mut merge) = (None, None);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        let bad = || format!("bad value for {flag}: {value}");
        match flag.as_str() {
            "--from" => from = value.parse().map_err(|_| bad())?,
            "--seeds" => n = value.parse().map_err(|_| bad())?,
            "--turning" => life.turning = value.parse().map_err(|_| bad())?,
            "--walking" => life.walking = value.parse().map_err(|_| bad())?,
            "--walls" => life.walls = value.parse().map_err(|_| bad())?,
            "--clones" => life.clones = value.parse().map_err(|_| bad())?,
            "--recruit" => life.recruit = value.parse().map_err(|_| bad())?,
            "--persist" => life.persist = value.parse().map_err(|_| bad())?,
            "--jitter" => life.jitter = value.parse().map_err(|_| bad())?,
            "--out" => out = Some(value.clone()),
            "--merge" => merge = Some(value.clone()),
            "--cap" => life.cap = Some(value.parse().map_err(|_| bad())?),
            "--trace" => trace_decay = Some(value.parse().map_err(|_| bad())?),
            "--floor" => trace_floor = Some(value.parse().map_err(|_| bad())?),
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    if trace_floor.is_some() && trace_decay.is_none() {
        return Err("--floor requires --trace".into());
    }
    if let Some(decay) = trace_decay {
        if !decay.is_finite() || !(0.0..=1.0).contains(&decay) {
            return Err("--trace decay must be finite and in 0.0..=1.0".into());
        }
        let floor = trace_floor.unwrap_or(0.0);
        if !floor.is_finite() || floor < 0.0 {
            return Err("--floor must be finite and >= 0.0".into());
        }
        life.trace = Some(Trace { decay, floor });
    }
    if life.clones == 0 || n == 0 {
        return Err("--clones and --seeds must be at least 1".into());
    }
    let seeds: Vec<u64> = (from..from + n).collect();
    check_blocks(&seeds, &life)?;
    Ok(Args {
        seeds,
        life,
        out,
        merge,
    })
}

fn at_least(x: Option<f64>, mark: f64) -> bool {
    x.is_some_and(|x| x >= mark)
}

/// Mark 1, per seed.
fn bump_passes(w: &Walled) -> bool {
    at_least(w.bump_one, PASS_ONE)
}

/// Mark 2, per seed.
fn world_passes(m: &Marks) -> bool {
    at_least(m.one, PASS_ONE) && at_least(m.two, PASS_TWO) && at_least(m.after_stare, PASS_LONG)
}

/// Marks 3 and 4: held if the top is at most the bar, decayed if the
/// bottom is above it.
fn drop_verdict(i: &Interval) -> &'static str {
    if i.hi <= HELD_DROP {
        "held"
    } else if i.lo > HELD_DROP {
        "decayed"
    } else {
        "unclear"
    }
}

fn opt(x: Option<f64>) -> String {
    x.map_or("  -  ".into(), |x| format!("{x:.3}"))
}

fn show(i: &Interval) -> String {
    format!("{:+.3} [{:+.3}, {:+.3}]", i.mid, i.lo, i.hi)
}

fn row(seed: u64, w: &Walled) {
    println!(
        "{seed:>5}  {}  {} {} {}  {} {} {}  {:.3} {:.3}  {:.3} {:.3}  {}  {:6.1}",
        opt(w.bump_one),
        opt(w.end_c.one),
        opt(w.end_c.two),
        opt(w.end_c.after_stare),
        opt(w.end_b.one),
        opt(w.end_b.two),
        opt(w.end_b.after_stare),
        w.turning[0],
        w.turning[1],
        w.walking[0],
        w.walking[1],
        opt(w.false_touch),
        w.bumps_per_1000,
    );
}

const HEADER: &str = " seed   bump1  C one   two  stare5  B one   two  stare5  turnB turnC  walkB walkC  false  bumps/1k";

fn judge(a: &Args, results: &[Walled]) -> Result<(), JudgeError> {
    let n = results.len();
    let bumps = results.iter().filter(|w| bump_passes(w)).count();
    let world = results.iter().filter(|w| world_passes(&w.end_c)).count();
    let m1 = Interval::share(bumps, n)?;
    let m2 = Interval::share(world, n)?;
    let turning: Vec<f64> = results
        .iter()
        .map(|w| w.turning[0] - w.turning[1])
        .collect();
    let walking: Vec<f64> = results
        .iter()
        .map(|w| w.walking[0] - w.walking[1])
        .collect();
    let m3 = Interval::mean(&turning)?;
    let m4 = Interval::mean(&walking)?;
    let (v1, v2) = (m1.at_least(PASS_SHARE), m2.at_least(PASS_SHARE));
    let (v3, v4) = (drop_verdict(&m3), drop_verdict(&m4));
    println!(
        "1 bump one-ahead:  {bumps}/{n} pass, share {}  (bottom >= {PASS_SHARE}): {v1}",
        show(&m1)
    );
    println!(
        "2 walls world:     {world}/{n} pass, share {}  (bottom >= {PASS_SHARE}): {v2}",
        show(&m2)
    );
    println!(
        "3 turning drop:    {}  (held if top <= {HELD_DROP}): {v3}",
        show(&m3)
    );
    println!(
        "4 walking drop:    {}  (held if top <= {HELD_DROP}): {v4}",
        show(&m4)
    );
    let judged = block_of(&a.seeds)
        .is_some_and(|i| a.seeds.len() == 200 && a.seeds.iter().all(|s| BLOCKS[i].0.contains(s)));
    if !judged {
        println!("reading: none (not a whole judging block)");
        return Ok(());
    }
    let reading = match (v1, v2, v3, v4) {
        (Verdict::Missed, ..) | (_, Verdict::Missed, ..) => "walls not learned",
        (_, _, "decayed", _) | (_, _, _, "decayed") => {
            "learned at the cost of earlier skills (feeds #1165)"
        }
        (Verdict::Met, Verdict::Met, "held", "held") => {
            "walls learned without losing walking or turning"
        }
        _ => "unclear: no reading",
    };
    println!("reading: {reading}");
    Ok(())
}

const COLS: usize = 13;

fn csv_row(seed: u64, w: &Walled) -> String {
    let f = |x: Option<f64>| x.map_or(String::new(), |x| format!("{x:?}"));
    let m = |m: &Marks| [f(m.one), f(m.two), f(m.after_stare)].join(",");
    format!(
        "{seed},{},{},{},{:?},{:?},{:?},{:?},{},{:?}",
        f(w.bump_one),
        m(&w.end_c),
        m(&w.end_b),
        w.turning[0],
        w.turning[1],
        w.walking[0],
        w.walking[1],
        f(w.false_touch),
        w.bumps_per_1000
    )
}

fn parse_row(line: &str) -> Result<(u64, Walled), String> {
    let c: Vec<&str> = line.split(',').collect();
    if c.len() != COLS + 1 {
        return Err(format!("bad row: {line}"));
    }
    let bad = |_| format!("bad number in row: {line}");
    let opt = |x: &str| -> Result<Option<f64>, String> {
        if x.is_empty() {
            Ok(None)
        } else {
            x.parse().map(Some).map_err(bad)
        }
    };
    let num = |x: &str| -> Result<f64, String> { x.parse().map_err(bad) };
    let marks = |i: usize| -> Result<Marks, String> {
        Ok(Marks {
            one: opt(c[i])?,
            two: opt(c[i + 1])?,
            after_stare: opt(c[i + 2])?,
        })
    };
    let seed = c[0]
        .parse()
        .map_err(|_| format!("bad seed in row: {line}"))?;
    Ok((
        seed,
        Walled {
            bump_one: opt(c[1])?,
            end_c: marks(2)?,
            end_b: marks(5)?,
            turning: [num(c[8])?, num(c[9])?],
            walking: [num(c[10])?, num(c[11])?],
            false_touch: opt(c[12])?,
            bumps_per_1000: num(c[13])?,
        },
    ))
}

/// Every seed of `a` exactly once across `dir/shard-*/walls.csv`.
fn read_shards(dir: &str, seeds: &[u64]) -> Result<Vec<Walled>, String> {
    let mut rows = std::collections::BTreeMap::new();
    let shards = std::fs::read_dir(dir).map_err(|e| format!("{dir}: {e}"))?;
    for shard in shards
        .flatten()
        .filter(|d| d.file_name().to_string_lossy().starts_with("shard-"))
    {
        let path = shard.path().join("walls.csv");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path:?}: {e}"))?;
        for line in text.lines().filter(|l| !l.is_empty()) {
            let (seed, w) = parse_row(line)?;
            if rows.insert(seed, w).is_some() {
                return Err(format!("seed {seed} appears twice"));
            }
        }
    }
    let got: Vec<u64> = rows.keys().copied().collect();
    if got != seeds {
        return Err(format!(
            "expected seeds {:?}..={:?}, found {} rows",
            seeds.first(),
            seeds.last(),
            got.len()
        ));
    }
    Ok(rows.into_values().collect())
}

fn execute(a: &Args) -> Result<(), String> {
    println!(
        "{:?}, seeds {:?}..={:?}",
        a.life,
        a.seeds.first(),
        a.seeds.last()
    );
    println!("{HEADER}");
    let results = match &a.merge {
        Some(dir) => read_shards(dir, &a.seeds)?,
        None => live_seeds(&a.life, &a.seeds),
    };
    for (seed, w) in a.seeds.iter().zip(&results) {
        row(*seed, w);
    }
    if let Some(dir) = &a.out {
        let text: Vec<String> = a
            .seeds
            .iter()
            .zip(&results)
            .map(|(s, w)| csv_row(*s, w))
            .collect();
        std::fs::write(format!("{dir}/walls.csv"), text.join("\n") + "\n")
            .map_err(|e| e.to_string())?;
    }
    judge(a, &results).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match parse(&args).and_then(|a| execute(&a)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_spanning_two_blocks_is_checked_against_both() {
        let span: Vec<u64> = (3501..5701).collect();
        assert!(check_blocks(&span, &Life::PINNED).is_err());
        assert!(check_blocks(&span, &Life::CAPPED).is_err());
        let span_traced: Vec<u64> = (5690..=5710).collect();
        assert!(check_blocks(&span_traced, &Life::CAPPED).is_err());
        assert!(check_blocks(&span_traced, &Life::TRACED).is_err());
        assert!(check_blocks(&[5501, 5502], &Life::CAPPED).is_ok());
        assert!(check_blocks(&[5701, 5702], &Life::TRACED).is_ok());
        assert!(check_blocks(&[101, 102], &Life::PINNED).is_ok());
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn judging_block_refuses_overrides() {
        let bad = parse(&args(&[
            "--from", "3501", "--seeds", "200", "--walls", "2000000",
        ]));
        assert!(bad.is_err());
        let edge = parse(&args(&["--from", "3700", "--seeds", "1", "--clones", "8"]));
        assert!(edge.is_err());
    }

    #[test]
    fn capped_block_runs_only_the_capped_life() {
        assert!(parse(&args(&["--from", "5501", "--seeds", "25"])).is_err());
        let ok = parse(&args(&["--from", "5501", "--seeds", "25", "--cap", "100"])).unwrap();
        assert_eq!(ok.life, Life::CAPPED);
        assert!(parse(&args(&["--from", "3501", "--seeds", "25", "--cap", "100"])).is_err());
        assert!(
            parse(&args(&[
                "--from", "5501", "--seeds", "25", "--cap", "100", "--trace", "1.0"
            ]))
            .is_err(),
            "spent 5501..=5700 block must refuse --trace overrides"
        );
        assert!(
            parse(&args(&[
                "--from", "3501", "--seeds", "25", "--trace", "1.0"
            ]))
            .is_err(),
            "spent 3501..=3700 block must refuse --trace overrides"
        );
        assert!(
            parse(&args(&["--from", "5701", "--seeds", "25"])).is_err(),
            "allocated 5701..=5900 block must refuse Life::PINNED"
        );
        assert!(
            parse(&args(&["--from", "5701", "--seeds", "25", "--cap", "100"])).is_err(),
            "allocated 5701..=5900 block must refuse Life::CAPPED"
        );
        assert!(
            parse(&args(&[
                "--from", "5701", "--seeds", "25", "--cap", "100", "--trace", "0.9", "--floor",
                "0.0001"
            ]))
            .is_err(),
            "allocated 5701..=5900 block must refuse non-pinned trace decay"
        );
        let traced_ok = parse(&args(&[
            "--from", "5701", "--seeds", "25", "--cap", "100", "--trace", "1.0", "--floor",
            "0.0001",
        ]))
        .unwrap();
        assert_eq!(traced_ok.life, Life::TRACED);
    }

    #[test]
    fn trace_and_floor_flags_validate_bounds_and_pairing() {
        assert!(parse(&args(&["--floor", "0.0001"])).is_err());
        assert!(parse(&args(&["--trace", "1.5"])).is_err());
        assert!(parse(&args(&["--trace", "-0.1"])).is_err());
        assert!(parse(&args(&["--trace", "1.0", "--floor", "-0.01"])).is_err());
        let ok = parse(&args(&[
            "--from", "201", "--seeds", "10", "--cap", "100", "--trace", "1.0", "--floor", "0.0001",
        ]))
        .unwrap();
        assert_eq!(ok.life, Life::TRACED);
    }

    #[test]
    fn csv_rows_round_trip() {
        let w = Walled {
            bump_one: Some(0.97),
            end_c: Marks {
                one: Some(0.95),
                two: None,
                after_stare: Some(0.9),
            },
            end_b: Marks {
                one: Some(1.0),
                two: Some(0.99),
                after_stare: Some(0.98),
            },
            turning: [1.0, 1.0],
            walking: [0.98, 0.95],
            false_touch: None,
            bumps_per_1000: 61.1,
        };
        assert_eq!(parse_row(&csv_row(5501, &w)).unwrap(), (5501, w));
        assert!(parse_row("1,2").is_err());
    }

    #[test]
    fn judging_block_and_spent_seeds_accept_their_runs() {
        let judged = parse(&args(&["--from", "3501", "--seeds", "200"])).unwrap();
        assert_eq!(judged.life, Life::PINNED);
        assert!(
            parse(&args(&[
                "--from", "201", "--seeds", "10", "--walls", "2000000"
            ]))
            .is_ok()
        );
    }
}
