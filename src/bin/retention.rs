//! Does learning to walk erase turning? Runs `apprentice::retention` on
//! each seed and judges the marks in `docs/retention/README.md`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use apprentice::judge::{Interval, Verdict};
use apprentice::retention::{CloneKept, Kept, Retention, retain_clones_seeds, retain_seeds};
use apprentice::walls::Life;
use apprentice::walls::Walk;

const USAGE: &str = "\
usage: retention [--clones] [--from SEED] [--seeds N] [--out DIR]
       retention --clones --merge DIR [--expect FROM-TO]

Seeds FROM..FROM+N-1 (default 101..102, smoke only; judge on --from 1001
--seeds 200). Prints per-seed results, means, and the two pinned marks.
--clones runs the clone learner through turning, walking and walls
(docs/retention § Clones): smoke 101..102, preview --from 201 --seeds 10;
the judging block is reserved, not allocated (D122). --out DIR also
writes DIR/retention.csv (one row per seed, clones only); --merge DIR
reports from every retention.csv one level under DIR, and with --expect the
seeds must be exactly FROM..=TO (8 shards of 25 are judged as one run).";

const RUN: Retention = Retention {
    turning: 20_000,
    walking: 40_000,
    test: 2_000,
    rate: 0.05,
    stiffness: None,
};
/// Largest drop that still counts as held for the clone learner (M1–M3):
/// the stiffness arm's upper bound (D34, D120).
const CLONE_DROP: f64 = 0.021;
/// Largest drop that still counts as held (mark D).
const DROP: f64 = 0.05;
/// Smallest walking / control weight-distance ratio that counts as
/// touched (mark T).
const TOUCH: f64 = 2.0;

struct Args {
    seeds: Vec<u64>,
    out: Option<PathBuf>,
    merge: Option<PathBuf>,
    expect: Option<(u64, u64)>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let (mut from, mut n) = (101_u64, 2_u64);
    let (mut out, mut merge, mut expect) = (None, None, None);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        let bad = || format!("bad value for {flag}: {value}");
        match flag.as_str() {
            "--from" => from = value.parse().map_err(|_| bad())?,
            "--seeds" => n = value.parse().map_err(|_| bad())?,
            "--out" => out = Some(PathBuf::from(value)),
            "--merge" => merge = Some(PathBuf::from(value)),
            "--expect" => {
                let (lo, hi) = value.split_once('-').ok_or_else(bad)?;
                expect = Some((
                    lo.parse().map_err(|_| bad())?,
                    hi.parse().map_err(|_| bad())?,
                ));
            }
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    Ok(Args {
        seeds: (from..from + n).collect(),
        out,
        merge,
        expect,
    })
}

fn run(seeds: &[u64]) -> Result<Vec<Kept>, String> {
    retain_seeds(&RUN, seeds).map_err(|e| e.to_string())
}

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len().max(1) as f64
}

fn execute(seeds: &[u64]) -> Result<(), String> {
    println!("{RUN:?}, seeds {:?}..={:?}", seeds.first(), seeds.last());
    let kept = run(seeds)?;
    println!("seed   before  walked  turned  walk1   |A-0|   |B-A|   |C-A|");
    for (seed, k) in seeds.iter().zip(&kept) {
        println!(
            "{seed:<6} {:>6.3} {:>7.3} {:>7.3} {:>6.3} {:>7.3} {:>7.3} {:>7.3}",
            k.before,
            k.after_walking,
            k.after_turning,
            k.walking_one,
            k.moved_learning,
            k.moved_walking,
            k.moved_turning
        );
    }
    let col = |f: fn(&Kept) -> f64| kept.iter().map(f).collect::<Vec<f64>>();
    println!(
        "means  {:>6.3} {:>7.3} {:>7.3} {:>6.3} {:>7.3} {:>7.3} {:>7.3}",
        mean(&col(|k| k.before)),
        mean(&col(|k| k.after_walking)),
        mean(&col(|k| k.after_turning)),
        mean(&col(|k| k.walking_one)),
        mean(&col(|k| k.moved_learning)),
        mean(&col(|k| k.moved_walking)),
        mean(&col(|k| k.moved_turning)),
    );

    let err = |e: apprentice::judge::JudgeError| e.to_string();
    let drop = Interval::mean(&col(|k| k.before - k.after_walking)).map_err(err)?;
    let control = Interval::mean(&col(|k| k.before - k.after_turning)).map_err(err)?;
    let log_ratio = Interval::mean(&col(|k| {
        apprentice::math::ln(k.moved_walking / k.moved_turning)
    }))
    .map_err(err)?;
    let log_share = Interval::mean(&col(|k| {
        apprentice::math::ln(k.moved_walking / k.moved_learning)
    }))
    .map_err(err)?;
    let d = drop.at_most(DROP);
    let t = log_ratio.at_least(apprentice::math::ln(TOUCH));
    let show = |i: &Interval| format!("{:+.3} [{:+.3}, {:+.3}]", i.mid, i.lo, i.hi);
    let times = |i: &Interval| {
        format!(
            "x{:.2} [x{:.2}, x{:.2}]",
            apprentice::math::exp(i.mid),
            apprentice::math::exp(i.lo),
            apprentice::math::exp(i.hi)
        )
    };
    println!(
        "D  drop after walking      {}  held (<= {DROP}): {d}",
        show(&drop)
    );
    println!(
        "T  |B-A| / |C-A|          {}  touched (>= x{TOUCH}): {t}",
        times(&log_ratio)
    );
    println!("   control drop (reported) {}", show(&control));
    println!("   |B-A| / |A-0| (reported) {}", times(&log_share));
    println!(
        "   misses after walking guessing a view the centre never shows (reported) {:.2}",
        mean(&col(|k| k.misplaced))
    );
    let reading = match (d, t) {
        (Verdict::Met, Verdict::Met) => "turning held up: drop consolidation from #707",
        (Verdict::Missed, _) => "turning decayed: consolidation stays on #707",
        (Verdict::Met, _) => "no decay, but walking may not have moved it enough to tell",
        (Verdict::Unclear, _) => "unclear: no reading",
    };
    println!("reading: {reading}");
    Ok(())
}

/// One CSV row per seed: the seed, then every `CloneKept` number in field
/// order (`{:?}` floats round-trip exactly), views last.
fn row(seed: u64, k: &CloneKept) -> String {
    let floats: Vec<f64> = [k.turning.to_vec(), k.turning_k1.to_vec()]
        .into_iter()
        .chain([k.walking.iter().flat_map(|w| [w.kept, w.all]).collect()])
        .chain([
            vec![k.walking_k2.kept, k.walking_k2.all],
            k.walls_up.to_vec(),
        ])
        .chain([k.moved.concat(), k.added.concat(), k.held.to_vec()])
        .flatten()
        .collect();
    let mut cells = vec![seed.to_string()];
    cells.extend(floats.iter().map(|f| format!("{f:?}")));
    cells.extend(k.views.iter().map(|v| v.to_string()));
    cells.join(",")
}

fn unrow(line: &str) -> Result<(u64, CloneKept), String> {
    let bad = || format!("bad retention.csv row: {line}");
    let cells: Vec<&str> = line.split(',').collect();
    if cells.len() != 1 + 28 + 3 {
        return Err(bad());
    }
    let seed: u64 = cells[0].parse().map_err(|_| bad())?;
    let f: Vec<f64> = cells[1..29]
        .iter()
        .map(|c| c.parse().map_err(|_| bad()))
        .collect::<Result<_, _>>()?;
    let v: Vec<usize> = cells[29..]
        .iter()
        .map(|c| c.parse().map_err(|_| bad()))
        .collect::<Result<_, _>>()?;
    let pair = |i: usize| [f[i], f[i + 1]];
    let walk = |i: usize| Walk {
        kept: f[i],
        all: f[i + 1],
    };
    Ok((
        seed,
        CloneKept {
            turning: [f[0], f[1], f[2]],
            turning_k1: pair(3),
            walking: [walk(5), walk(7)],
            walking_k2: walk(9),
            walls_up: pair(11),
            moved: [pair(13), pair(15), pair(17)],
            added: [pair(19), pair(21), pair(23)],
            held: [f[25], f[26], f[27]],
            views: [v[0], v[1], v[2]],
        },
    ))
}

const CSV: &str = "retention.csv";

/// Every `retention.csv` one level under `dir`, sorted by seed; with
/// `expect`, the seeds must be exactly `lo..=hi`, each once.
fn merged(dir: &Path, expect: Option<(u64, u64)>) -> Result<Vec<(u64, CloneKept)>, String> {
    let mut rows = Vec::new();
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path().join(CSV);
        if !path.is_file() {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        for line in text.lines().filter(|l| !l.is_empty()) {
            rows.push(unrow(line)?);
        }
    }
    rows.sort_by_key(|(seed, _)| *seed);
    if let Some((lo, hi)) = expect {
        let seeds: Vec<u64> = rows.iter().map(|(s, _)| *s).collect();
        if seeds != (lo..=hi).collect::<Vec<u64>>() {
            return Err(format!(
                "seeds {:?}..={:?} ({} rows) are not exactly {lo}..={hi}",
                seeds.first(),
                seeds.last(),
                seeds.len()
            ));
        }
    }
    Ok(rows)
}

fn clones(seeds: &[u64], out: Option<&Path>) -> Result<(), String> {
    let life = Life::PINNED;
    println!(
        "clones {life:?}, seeds {:?}..={:?}",
        seeds.first(),
        seeds.last()
    );
    let kept = retain_clones_seeds(&life, seeds);
    if let Some(dir) = out {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let rows: Vec<String> = seeds.iter().zip(&kept).map(|(s, k)| row(*s, k)).collect();
        std::fs::write(dir.join(CSV), rows.join("\n") + "\n").map_err(|e| e.to_string())?;
    }
    report(seeds, &kept)
}

/// Prints the per-seed table, the three pinned marks and what is reported.
fn report(seeds: &[u64], kept: &[CloneKept]) -> Result<(), String> {
    println!(
        "seed   turnA  turnB  turnC  K1@B   K1@C  | walkB  walkC  K2    (all: B C K2)    | upB   upC   | views"
    );
    for (seed, k) in seeds.iter().zip(kept) {
        println!(
            "{seed:<6} {:.3}  {:.3}  {:.3}  {:.3}  {:.3} | {:.3}  {:.3}  {:.3} ({:.3} {:.3} {:.3}) | {:.3} {:.3} | {:?}",
            k.turning[0],
            k.turning[1],
            k.turning[2],
            k.turning_k1[0],
            k.turning_k1[1],
            k.walking[0].kept,
            k.walking[1].kept,
            k.walking_k2.kept,
            k.walking[0].all,
            k.walking[1].all,
            k.walking_k2.all,
            k.walls_up[0],
            k.walls_up[1],
            k.views,
        );
    }
    let col = |f: &dyn Fn(&CloneKept) -> f64| kept.iter().map(f).collect::<Vec<f64>>();
    let err = |e: apprentice::judge::JudgeError| e.to_string();
    let show = |i: &Interval| format!("{:+.3} [{:+.3}, {:+.3}]", i.mid, i.lo, i.hi);
    let drop =
        |name: &str, control: &dyn Fn(&CloneKept) -> f64, life: &dyn Fn(&CloneKept) -> f64| {
            let (c, l) = (col(control), col(life));
            let d: Vec<f64> = c.iter().zip(&l).map(|(c, l)| c - l).collect();
            let i = Interval::mean(&d).map_err(err)?;
            let v = i.at_most(CLONE_DROP);
            println!(
                "{name:<34} control {:.3} life {:.3}  drop {}  held (<= {CLONE_DROP}): {}",
                mean(&c),
                mean(&l),
                show(&i),
                held(v)
            );
            Ok::<Verdict, String>(v)
        };
    let touched = |name: &str, mark: usize| {
        let still = kept.iter().filter(|k| k.moved[mark][1] <= 0.0).count();
        let ratios =
            col(&|k: &CloneKept| apprentice::math::ln(k.moved[mark][0] / k.moved[mark][1]));
        let life = mean(&col(&|k: &CloneKept| k.moved[mark][0]));
        let control = mean(&col(&|k: &CloneKept| k.moved[mark][1]));
        if still > 0 {
            println!("{name:<34} {still} seed(s) whose control moved nothing: unclear");
            return Ok::<Verdict, String>(Verdict::Unclear);
        }
        let i = Interval::mean(&ratios).map_err(err)?;
        let v = i.at_least(apprentice::math::ln(TOUCH));
        println!(
            "{name:<34} life {life:.3} control {control:.3}  x{:.2} [x{:.2}, x{:.2}]  touched (>= x{TOUCH}): {v}",
            apprentice::math::exp(i.mid),
            apprentice::math::exp(i.lo),
            apprentice::math::exp(i.hi)
        );
        Ok(v)
    };
    let mass = |name: &str, mark: usize| {
        let share = |who: usize| col(&|k: &CloneKept| k.added[mark][who] / k.held[mark]);
        let (l, c) = (share(0), share(1));
        let (li, ci) = (
            Interval::mean(&l).map_err(err)?,
            Interval::mean(&c).map_err(err)?,
        );
        println!(
            "{name:<34} added life {:.0} control {:.0} (held {:.0}); as share of held: life {} control {}",
            mean(&col(&|k: &CloneKept| k.added[mark][0])),
            mean(&col(&|k: &CloneKept| k.added[mark][1])),
            mean(&col(&|k: &CloneKept| k.held[mark])),
            show(&li),
            show(&ci)
        );
        Ok::<(), String>(())
    };
    let m1 = drop("M1 turning after walking", &|k| k.turning_k1[0], &|k| {
        k.turning[1]
    })?;
    let t1 = touched("   touched (B vs K1@B, from A)", 0)?;
    let m2 = drop(
        "M2 walking after walls (kept)",
        &|k| k.walking_k2.kept,
        &|k| k.walking[1].kept,
    )?;
    let t2 = touched("   touched (C vs K2, from B)", 1)?;
    let m3 = drop("M3 turning after walls", &|k| k.turning_k1[1], &|k| {
        k.turning[2]
    })?;
    let t3 = touched("   touched (C vs K1@C, from A)", 2)?;
    println!("reported, not judged:");
    drop("   M2 all steps", &|k| k.walking_k2.all, &|k| {
        k.walking[1].all
    })?;
    drop("   turning A - B", &|k| k.turning[0], &|k| k.turning[1])?;
    drop("   turning A - C", &|k| k.turning[0], &|k| k.turning[2])?;
    drop("   turning A - K1@C (control)", &|k| k.turning[0], &|k| {
        k.turning_k1[1]
    })?;
    drop("   walking B - C (kept)", &|k| k.walking[0].kept, &|k| {
        k.walking[1].kept
    })?;
    drop(
        "   walking B - K2 (control)",
        &|k| k.walking[0].kept,
        &|k| k.walking_k2.kept,
    )?;
    drop("   walls-up walking B - C", &|k| k.walls_up[0], &|k| {
        k.walls_up[1]
    })?;
    println!("count mass added on the touched rows (reported after the preview, D124):");
    mass("   M1 (B vs K1@B, from A)", 0)?;
    mass("   M2 (C vs K2, from B)", 1)?;
    mass("   M3 (C vs K1@C, from A)", 2)?;
    for (name, d, t) in [("M1", m1, t1), ("M2", m2, t2), ("M3", m3, t3)] {
        println!("reading {name}: {}", clone_reading(d, t));
    }
    Ok(())
}

fn held(v: Verdict) -> &'static str {
    match v {
        Verdict::Met => "held",
        Verdict::Missed => "forgot",
        Verdict::Unclear => "unclear",
    }
}

/// docs/retention § Clones's reading of one mark.
fn clone_reading(drop: Verdict, touched: Verdict) -> &'static str {
    match (drop, touched) {
        (Verdict::Met, Verdict::Met) => "no forgetting",
        (Verdict::Missed, _) => "forgetting: build the stiffness arm (D123)",
        (Verdict::Met, _) => "no evidence: the later stage may barely have trained it",
        (Verdict::Unclear, _) => "unclear: no reading",
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let clone_run = args.iter().any(|a| a == "--clones");
    args.retain(|a| a != "--clones");
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let run = |a: Args| {
        if let Some(dir) = &a.merge {
            let rows = merged(dir, a.expect)?;
            println!(
                "retention merged: {} seeds from {}",
                rows.len(),
                dir.display()
            );
            let (seeds, kept): (Vec<u64>, Vec<CloneKept>) = rows.into_iter().unzip();
            return report(&seeds, &kept);
        }
        if clone_run {
            clones(&a.seeds, a.out.as_deref())
        } else {
            execute(&a.seeds)
        }
    };
    match parse(&args).and_then(run) {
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

    fn kept() -> CloneKept {
        let w = |x: f64| Walk {
            kept: x,
            all: x + 0.5,
        };
        CloneKept {
            turning: [1.0, 0.9, 0.8],
            turning_k1: [0.7, 0.6],
            walking: [w(0.1), w(0.2)],
            walking_k2: w(0.3),
            walls_up: [0.4, 0.123456789012345],
            moved: [[1.5, 2.5], [3.5, 4.5], [5.5, 6.5]],
            added: [[7.0, 8.0], [9.0, 10.0], [11.0, 12.0]],
            held: [13.0, 14.0, 15.0],
            views: [4, 13, 18],
        }
    }

    #[test]
    fn row_round_trips() {
        let (seed, k) = unrow(&row(3701, &kept())).unwrap();
        assert_eq!((seed, k), (3701, kept()));
    }

    #[test]
    fn short_row_is_refused() {
        assert!(unrow("1,0.5").is_err());
    }

    #[test]
    fn merge_checks_the_expected_seeds() {
        let dir = std::env::temp_dir().join(format!("retention-merge-{}", std::process::id()));
        for (shard, seeds) in [(0, [10_u64, 11]), (1, [12, 13])] {
            let d = dir.join(format!("shard-{shard}"));
            std::fs::create_dir_all(&d).unwrap();
            let rows: Vec<String> = seeds.iter().map(|s| row(*s, &kept())).collect();
            std::fs::write(d.join(CSV), rows.join("\n") + "\n").unwrap();
        }
        assert_eq!(merged(&dir, Some((10, 13))).unwrap().len(), 4);
        assert!(merged(&dir, Some((10, 14))).is_err());
        assert!(merged(&dir, Some((11, 13))).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
