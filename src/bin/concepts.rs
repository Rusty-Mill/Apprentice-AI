//! Concepts: watch categories form over the physics network's hidden
//! activity and evaluate the D103 pinned marks across seed ranges or shards
//! (card #1187, docs/concepts, D217-D220, D246, D248, D251). Read-only; off by default.

use std::collections::BTreeMap;
use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::process::ExitCode;

use apprentice::concepts::{
    FIRST_STEPS, Life, NEW_STEPS, SeedRow, Settings, Watcher, evaluate_seeds, life,
};
use apprentice::judge::{Interval, JudgeError, Verdict};

const USAGE: &str = "\
usage: concepts [--seed N] [--first N] [--new N] [--recruit R] [--cap C]
                [--every N] [--out DIR]
       concepts --from SEED [--seeds N] [--first N] [--new N]
                [--recruit R] [--cap C] [--out DIR]
       concepts --merge DIR --from F --seeds N

Single-seed mode (default --seed 101, spent): lives FIRST steps (3000) in one
world and NEW (1000) in another while the physics network learns, writes
DIR/concepts.json (default runs/concepts, snapshot every 25 steps), and prints
offline purity, stability, and concepts with share >= 0.02.

Multi-seed mode (--from / --seeds, default 101 and 2 smoke; tune on --from 101
--seeds 10): evaluates the D103 marks (D246) in parallel across seeds
FROM..FROM+N-1, optionally writing DIR/concepts.csv. Merge mode (--merge DIR)
reads DIR/shard-*/concepts.csv and fails closed on missing or duplicate seeds.
A card reading is printed only on an allocated 200-seed judging block
(6501..6700, Life::PINNED, D251, allocated, unspent).";

/// M1a: raw view-purity lift over the one-concept base rate, 90% CI bottom >= 0.05 (D246).
const LIFT_BAR: f64 = 0.05;
/// M1b: share of seeds with >= 1 Food-majority and >= 1 Wall-majority concept, bottom >= 0.80.
const KIND_SHARE_BAR: f64 = 0.80;
/// M2: post-SETTLE centre-anchor stability, 90% CI bottom >= 0.90.
const STABILITY_BAR: f64 = 0.90;

/// Allocated 200-seed judging blocks, each locked to its candidate life (D246, D248, D251).
/// 6501..=6700 is allocated to `Life::PINNED` (`recruit: 2.0, cap: 80`, unspent until
/// its single judge run starts, D251).
const BLOCKS: &[(RangeInclusive<u64>, Life)] = &[(6501..=6700, Life::PINNED)];

const CSV_HEADER: &str = "\
seed,concepts,purity_view,base_view,purity_centre,base_centre,\
stability,stability_w1,stability_w2,stability_view,stability_view_w1,stability_view_w2,\
food_concepts,wall_concepts,hazard_concepts,empty_concepts,bit_identical";
const CSV_COLS: usize = 17;

#[derive(Debug, PartialEq)]
enum Mode {
    Single {
        seed: u64,
        life: Life,
        every: u64,
        out: PathBuf,
    },
    Multi {
        seeds: Vec<u64>,
        life: Life,
        out: Option<PathBuf>,
    },
    Merge {
        dir: PathBuf,
        seeds: Vec<u64>,
    },
}

/// Every judging block touched by `seeds` must run only its locked `Life` (D225, D246).
fn check_blocks_in(
    blocks: &[(RangeInclusive<u64>, Life)],
    seeds: &[u64],
    life: &Life,
) -> Result<(), String> {
    let wrong = blocks
        .iter()
        .find(|(r, l)| seeds.iter().any(|s| r.contains(s)) && life != l);
    match wrong {
        Some((r, l)) => Err(format!(
            "judging block {r:?} runs only its pinned life {l:?} (D13, D225, D246)"
        )),
        None => Ok(()),
    }
}

fn is_judged_block(blocks: &[(RangeInclusive<u64>, Life)], seeds: &[u64]) -> bool {
    blocks
        .iter()
        .any(|(r, _)| seeds.len() == 200 && seeds.iter().copied().eq(r.clone()))
}

fn parse(args: &[String]) -> Result<Mode, String> {
    let mut seed: Option<u64> = None;
    let mut from: Option<u64> = None;
    let mut count: Option<u64> = None;
    let mut first: Option<usize> = None;
    let mut new_steps: Option<usize> = None;
    let mut recruit: Option<f64> = None;
    let mut cap: Option<usize> = None;
    let mut every: Option<u64> = None;
    let mut out: Option<PathBuf> = None;
    let mut merge: Option<PathBuf> = None;

    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let bad = || format!("bad value for {flag}: {value}");
        match flag.as_str() {
            "--seed" => seed = Some(value.parse().map_err(|_| bad())?),
            "--from" => from = Some(value.parse().map_err(|_| bad())?),
            "--seeds" => count = Some(value.parse().map_err(|_| bad())?),
            "--first" => first = Some(value.parse().map_err(|_| bad())?),
            "--new" => new_steps = Some(value.parse().map_err(|_| bad())?),
            "--recruit" => recruit = Some(value.parse().map_err(|_| bad())?),
            "--cap" => cap = Some(value.parse().map_err(|_| bad())?),
            "--every" => every = Some(value.parse().map_err(|_| bad())?),
            "--out" => out = Some(PathBuf::from(value)),
            "--merge" => merge = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown flag: {flag}")),
        }
    }

    if let Some(dir) = merge {
        if seed.is_some()
            || every.is_some()
            || first.is_some()
            || new_steps.is_some()
            || recruit.is_some()
            || cap.is_some()
            || out.is_some()
        {
            return Err("--merge accepts only --from and --seeds".into());
        }
        let f = from.ok_or("--merge requires --from")?;
        let n = count.ok_or("--merge requires --seeds")?;
        if n < 2 {
            return Err("--merge requires --seeds >= 2".into());
        }
        let end = f.checked_add(n).ok_or("seed range overflow")?;
        return Ok(Mode::Merge {
            dir,
            seeds: (f..end).collect(),
        });
    }

    let life = Life {
        settings: Settings {
            recruit: recruit.unwrap_or(Settings::PINNED.recruit),
            cap: cap.unwrap_or(Settings::PINNED.cap),
        },
        first: first.unwrap_or(FIRST_STEPS),
        new: new_steps.unwrap_or(NEW_STEPS),
    };
    if !life.settings.recruit.is_finite() || life.settings.recruit < 0.0 {
        return Err("--recruit must be finite and >= 0".into());
    }
    if life.settings.cap == 0 {
        return Err("--cap must be at least 1".into());
    }
    if life.first + life.new == 0 {
        return Err("total steps (--first + --new) must be at least 1".into());
    }

    if from.is_some() || count.is_some() {
        if seed.is_some() || every.is_some() {
            return Err("--seed and --every cannot be combined with --from/--seeds".into());
        }
        let f = from.unwrap_or(101);
        let n = count.unwrap_or(2);
        if n == 0 {
            return Err("--seeds must be at least 1".into());
        }
        let end = f.checked_add(n).ok_or("seed range overflow")?;
        let seeds: Vec<u64> = (f..end).collect();
        check_blocks_in(BLOCKS, &seeds, &life)?;
        return Ok(Mode::Multi { seeds, life, out });
    }

    let single_seed = seed.unwrap_or(101);
    check_blocks_in(BLOCKS, &[single_seed], &life)?;
    Ok(Mode::Single {
        seed: single_seed,
        life,
        every: every.unwrap_or(25),
        out: out.unwrap_or_else(|| PathBuf::from("runs/concepts")),
    })
}

fn run_single(seed: u64, run: &Life, every: u64, out: &PathBuf) -> Result<(), String> {
    let mut w = Watcher::new(run.settings, every).with_split(run.first as u64);
    life(seed, run.first, run.new, Some(&mut w)).map_err(|e| e.to_string())?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let json = serde_json::to_string(&w.snapshots).map_err(|e| e.to_string())?;
    fs::write(out.join("concepts.json"), json).map_err(|e| e.to_string())?;
    let end = w.snapshot((run.first + run.new) as u64);
    println!(
        "concepts {}  purity centre {:?} view {:?} (one-concept base {:?})  stability {:?}",
        end.cards.len(),
        end.purity,
        end.purity_view,
        end.base_view,
        end.stability
    );
    for c in end.cards.iter().filter(|c| c.share >= 0.02) {
        println!(
            "{} share {:.2} majority {:?} purity {:.2} drivers {:?}",
            c.name, c.share, c.majority, c.purity, c.drivers
        );
    }
    Ok(())
}

fn fmt_opt(x: Option<f64>) -> String {
    x.map_or(String::new(), |v| format!("{v:?}"))
}

fn csv_row(r: &SeedRow) -> String {
    format!(
        "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        r.seed,
        r.concepts,
        fmt_opt(r.purity_view),
        fmt_opt(r.base_view),
        fmt_opt(r.purity_centre),
        fmt_opt(r.base_centre),
        fmt_opt(r.stability),
        fmt_opt(r.stability_w1),
        fmt_opt(r.stability_w2),
        fmt_opt(r.stability_view),
        fmt_opt(r.stability_view_w1),
        fmt_opt(r.stability_view_w2),
        r.food_concepts,
        r.wall_concepts,
        r.hazard_concepts,
        r.empty_concepts,
        u8::from(r.bit_identical),
    )
}

fn parse_unit_opt(s: &str, line: &str) -> Result<Option<f64>, String> {
    if s.is_empty() {
        return Ok(None);
    }
    let v: f64 = s
        .parse()
        .map_err(|_| format!("bad float `{s}` in row: {line}"))?;
    if !v.is_finite() || !(0.0..=1.0).contains(&v) {
        return Err(format!("out-of-range proportion `{s}` in row: {line}"));
    }
    Ok(Some(v))
}

fn parse_row(line: &str) -> Result<SeedRow, String> {
    let c: Vec<&str> = line.split(',').collect();
    if c.len() != CSV_COLS {
        return Err(format!(
            "expected {CSV_COLS} columns, got {}: {line}",
            c.len()
        ));
    }
    let bad = |what| format!("bad {what} in row: {line}");
    let seed: u64 = c[0].parse().map_err(|_| bad("seed"))?;
    let concepts: usize = c[1].parse().map_err(|_| bad("concepts"))?;
    let food_concepts: usize = c[12].parse().map_err(|_| bad("food_concepts"))?;
    let wall_concepts: usize = c[13].parse().map_err(|_| bad("wall_concepts"))?;
    let hazard_concepts: usize = c[14].parse().map_err(|_| bad("hazard_concepts"))?;
    let empty_concepts: usize = c[15].parse().map_err(|_| bad("empty_concepts"))?;
    if food_concepts + wall_concepts + hazard_concepts + empty_concepts != concepts {
        return Err(format!(
            "majority kind counts do not sum to concepts ({concepts}): {line}"
        ));
    }
    let bit_identical = match c[16] {
        "1" => true,
        "0" => false,
        _ => return Err(bad("bit_identical")),
    };
    Ok(SeedRow {
        seed,
        concepts,
        purity_view: parse_unit_opt(c[2], line)?,
        base_view: parse_unit_opt(c[3], line)?,
        purity_centre: parse_unit_opt(c[4], line)?,
        base_centre: parse_unit_opt(c[5], line)?,
        stability: parse_unit_opt(c[6], line)?,
        stability_w1: parse_unit_opt(c[7], line)?,
        stability_w2: parse_unit_opt(c[8], line)?,
        stability_view: parse_unit_opt(c[9], line)?,
        stability_view_w1: parse_unit_opt(c[10], line)?,
        stability_view_w2: parse_unit_opt(c[11], line)?,
        food_concepts,
        wall_concepts,
        hazard_concepts,
        empty_concepts,
        bit_identical,
    })
}

fn read_shards(dir: &PathBuf, expected: &[u64]) -> Result<Vec<SeedRow>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{dir:?}: {e}"))?;
    let mut shard_dirs: Vec<PathBuf> = entries
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("{dir:?}: {e}"))?
        .into_iter()
        .filter(|d| d.file_name().to_string_lossy().starts_with("shard-"))
        .map(|d| d.path())
        .collect();
    shard_dirs.sort();
    if shard_dirs.is_empty() {
        return Err(format!("no shard-* directories found in {dir:?}"));
    }
    let mut rows = BTreeMap::new();
    for shard in shard_dirs {
        let path = shard.join("concepts.csv");
        let text = fs::read_to_string(&path).map_err(|e| format!("{path:?}: {e}"))?;
        let mut lines = text.lines().filter(|l| !l.is_empty());
        let header = lines
            .next()
            .ok_or_else(|| format!("{path:?}: empty CSV file"))?;
        if header != CSV_HEADER {
            return Err(format!("{path:?}: unexpected CSV header `{header}`"));
        }
        for line in lines {
            let row = parse_row(line)?;
            if rows.insert(row.seed, row).is_some() {
                return Err(format!("seed {} appears more than once", row.seed));
            }
        }
    }
    let got: Vec<u64> = rows.keys().copied().collect();
    if got != expected {
        return Err(format!(
            "expected seeds {:?}..={:?} ({}), found {} rows",
            expected.first(),
            expected.last(),
            expected.len(),
            got.len()
        ));
    }
    Ok(rows.into_values().collect())
}

/// D103 mutually-exclusive combination of M1a and M1b into M1 (D246).
fn combine_m1(m1a: Verdict, m1b: Verdict) -> Verdict {
    match (m1a, m1b) {
        (Verdict::Met, Verdict::Met) => Verdict::Met,
        (Verdict::Missed, _) | (_, Verdict::Missed) => Verdict::Missed,
        _ => Verdict::Unclear,
    }
}

/// D103 mutually-exclusive & exhaustive card reading across M1, M2, M3 (D246).
fn overall_reading(m1: Verdict, m2: Verdict, m3: Verdict) -> (Verdict, &'static str) {
    if m3 == Verdict::Missed {
        return (
            Verdict::Missed,
            "regression: watcher altered the life (D30 bug, stop)",
        );
    }
    if m1 == Verdict::Missed || m2 == Verdict::Missed {
        return (
            Verdict::Missed,
            "missed: concept layer missed pinned mark(s); fix the piece (D151), stays read-only and off by default",
        );
    }
    if m1 == Verdict::Unclear || m2 == Verdict::Unclear {
        return (
            Verdict::Unclear,
            "unclear: no mark missed, at least one 90% interval straddles its bar; fix or re-judge on a new Nano-allocated block (D14, D151)",
        );
    }
    (
        Verdict::Met,
        "met: concept layer passes purity, stability and bit-identity (#1187); stays read-only and off by default (any dashboard or behaviour wiring is its own card/PR, D1, D218)",
    )
}

fn show_cell(x: Option<f64>) -> String {
    x.map_or("  -  ".into(), |v| format!("{v:.3}"))
}

fn show_iv(i: &Interval) -> String {
    format!("{:+.3} [{:+.3}, {:+.3}]", i.mid, i.lo, i.hi)
}

fn mean_some(xs: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let (sum, n) = xs.flatten().fold((0.0, 0usize), |(s, n), x| (s + x, n + 1));
    (n > 0).then_some(sum / n as f64)
}

const TABLE_HEADER: &str =
    " seed  units  viewP  baseV   lift  centP  baseC  stabC  stab1  stab2  food wall  haz none  id";

fn print_row(r: &SeedRow) {
    println!(
        "{:>5}  {:>5}  {}  {}  {:+.3}  {}  {}  {}  {}  {}  {:>4} {:>4} {:>4} {:>4}  {:>2}",
        r.seed,
        r.concepts,
        show_cell(r.purity_view),
        show_cell(r.base_view),
        r.view_lift(),
        show_cell(r.purity_centre),
        show_cell(r.base_centre),
        show_cell(r.stability),
        show_cell(r.stability_w1),
        show_cell(r.stability_w2),
        r.food_concepts,
        r.wall_concepts,
        r.hazard_concepts,
        r.empty_concepts,
        if r.bit_identical { "ok" } else { "NO" },
    );
}

fn print_marks(seeds: &[u64], rows: &[SeedRow]) -> Result<(), JudgeError> {
    let n = rows.len();
    let lifts: Vec<f64> = rows.iter().map(SeedRow::view_lift).collect();
    let m1a_iv = Interval::mean(&lifts)?;
    let v_m1a = m1a_iv.at_least(LIFT_BAR);

    let fw_hits = rows.iter().filter(|r| r.has_food_and_wall()).count();
    let m1b_iv = Interval::share(fw_hits, n)?;
    let v_m1b = m1b_iv.at_least(KIND_SHARE_BAR);
    let v_m1 = combine_m1(v_m1a, v_m1b);

    let stabs: Vec<f64> = rows.iter().map(|r| r.stability.unwrap_or(0.0)).collect();
    let m2_iv = Interval::mean(&stabs)?;
    let v_m2 = m2_iv.at_least(STABILITY_BAR);

    let identical = rows.iter().filter(|r| r.bit_identical).count();
    let v_m3 = if identical == n {
        Verdict::Met
    } else {
        Verdict::Missed
    };

    let judged = is_judged_block(BLOCKS, seeds);
    let label = if judged {
        "verdict"
    } else {
        "preview, not a verdict"
    };
    println!("marks ({label}):");
    println!(
        "  M1a view-purity lift >= {LIFT_BAR:.2}:      {} -> {v_m1a}",
        show_iv(&m1a_iv)
    );
    println!(
        "  M1b food & wall concepts >= {KIND_SHARE_BAR:.2}:  {fw_hits}/{n} pass, share {} -> {v_m1b}",
        show_iv(&m1b_iv)
    );
    println!("  M1  purity combined (worst):       {v_m1}");
    println!(
        "  M2  centre stability >= {STABILITY_BAR:.2}:      {} -> {v_m2}",
        show_iv(&m2_iv)
    );
    println!("  M3  watched bit-identical (D30):   {identical}/{n} -> {v_m3}");

    let nf = n as f64;
    let food_seeds = rows.iter().filter(|r| r.food_concepts >= 1).count();
    let wall_seeds = rows.iter().filter(|r| r.wall_concepts >= 1).count();
    let haz_seeds = rows.iter().filter(|r| r.hazard_concepts >= 1).count();
    let emp_seeds = rows.iter().filter(|r| r.empty_concepts >= 1).count();
    println!(
        "reported (not scored): view purity {} vs base {}; centre purity {} vs base {}",
        show_cell(mean_some(rows.iter().map(|r| r.purity_view))),
        show_cell(mean_some(rows.iter().map(|r| r.base_view))),
        show_cell(mean_some(rows.iter().map(|r| r.purity_centre))),
        show_cell(mean_some(rows.iter().map(|r| r.base_centre))),
    );
    println!(
        "reported stability: centre w1 {} w2 {}; view-anchor overall {} (w1 {} w2 {})",
        show_cell(mean_some(rows.iter().map(|r| r.stability_w1))),
        show_cell(mean_some(rows.iter().map(|r| r.stability_w2))),
        show_cell(mean_some(rows.iter().map(|r| r.stability_view))),
        show_cell(mean_some(rows.iter().map(|r| r.stability_view_w1))),
        show_cell(mean_some(rows.iter().map(|r| r.stability_view_w2))),
    );
    println!(
        "reported view-majority concepts (mean units / seeds>=1): Food {:.1} ({food_seeds}/{n}), Wall {:.1} ({wall_seeds}/{n}), Hazard {:.1} ({haz_seeds}/{n}), Empty {:.1} ({emp_seeds}/{n})",
        rows.iter().map(|r| r.food_concepts as f64).sum::<f64>() / nf,
        rows.iter().map(|r| r.wall_concepts as f64).sum::<f64>() / nf,
        rows.iter().map(|r| r.hazard_concepts as f64).sum::<f64>() / nf,
        rows.iter().map(|r| r.empty_concepts as f64).sum::<f64>() / nf,
    );

    if judged {
        let (_, text) = overall_reading(v_m1, v_m2, v_m3);
        println!("reading: {text}");
    } else {
        println!("reading: none (not a whole judging block)");
    }
    Ok(())
}

fn write_csv(out: &PathBuf, rows: &[SeedRow]) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut text = String::from(CSV_HEADER);
    text.push('\n');
    for r in rows {
        text.push_str(&csv_row(r));
        text.push('\n');
    }
    fs::write(out.join("concepts.csv"), text).map_err(|e| e.to_string())
}

fn execute(mode: Mode) -> Result<(), String> {
    match mode {
        Mode::Single {
            seed,
            life,
            every,
            out,
        } => run_single(seed, &life, every, &out),
        Mode::Multi { seeds, life, out } => {
            println!("{life:?}, seeds {:?}..={:?}", seeds.first(), seeds.last());
            println!("{TABLE_HEADER}");
            let rows = evaluate_seeds(&life, &seeds).map_err(|e| e.to_string())?;
            for r in &rows {
                print_row(r);
            }
            if let Some(dir) = &out {
                write_csv(dir, &rows)?;
            }
            if rows.len() >= 2 {
                print_marks(&seeds, &rows).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        Mode::Merge { dir, seeds } => {
            println!(
                "merged from {dir:?}, seeds {:?}..={:?}",
                seeds.first(),
                seeds.last()
            );
            println!("{TABLE_HEADER}");
            let rows = read_shards(&dir, &seeds)?;
            for r in &rows {
                print_row(r);
            }
            print_marks(&seeds, &rows).map_err(|e| e.to_string())
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match parse(&args).and_then(execute) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("concepts: {e}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(list: &[&str]) -> Vec<String> {
        list.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn single_seed_cli_parses_defaults_and_rejects_mixed_flags() {
        assert_eq!(
            parse(&[]).unwrap(),
            Mode::Single {
                seed: 101,
                life: Life::PINNED,
                every: 25,
                out: PathBuf::from("runs/concepts"),
            }
        );
        assert!(parse(&s(&["--seed", "101", "--from", "101"])).is_err());
        assert!(parse(&s(&["--from", "101", "--every", "10"])).is_err());
        assert!(parse(&s(&["--from", "101", "--seeds", "0"])).is_err());
        assert!(parse(&s(&["--cap", "0"])).is_err());
        assert!(parse(&s(&["--recruit", "-1"])).is_err());
        assert!(parse(&s(&["--first", "0", "--new", "0"])).is_err());
        assert!(parse(&s(&["--merge", "runs", "--from", "101", "--seeds", "1"])).is_err());
        assert!(
            parse(&s(&[
                "--merge", "runs", "--from", "101", "--seeds", "2", "--cap", "10"
            ]))
            .is_err()
        );
    }

    #[test]
    fn locked_judging_blocks_reject_overrides_and_mixed_spans() {
        let custom = Life {
            settings: Settings {
                recruit: 2.0,
                cap: 40,
            },
            ..Life::PINNED
        };
        let blocks = [(6501..=6700, Life::PINNED), (6701..=6900, custom)];
        let ok: Vec<u64> = (6501..=6700).collect();
        assert!(check_blocks_in(&blocks, &ok, &Life::PINNED).is_ok());
        assert!(is_judged_block(&blocks, &ok));
        assert!(!is_judged_block(&blocks, &ok[..25]));
        assert!(check_blocks_in(&blocks, &[6501, 6502], &custom).is_err());
        let mixed: Vec<u64> = (6690..=6710).collect();
        assert!(check_blocks_in(&blocks, &mixed, &Life::PINNED).is_err());
        assert!(check_blocks_in(&blocks, &mixed, &custom).is_err());

        // Live `BLOCKS` locks 6501..=6700 to `Life::PINNED` (cap = 80, D251).
        assert!(parse(&s(&["--from", "6501", "--seeds", "200"])).is_ok());
        assert!(parse(&s(&["--from", "6501", "--seeds", "25"])).is_ok());
        assert!(parse(&s(&["--from", "6501", "--seeds", "25", "--cap", "40"])).is_err());
        assert!(parse(&s(&["--from", "6700", "--seeds", "2", "--recruit", "8"])).is_err());
        assert!(parse(&s(&["--seed", "6501", "--cap", "40"])).is_err());
    }

    #[test]
    fn csv_rows_round_trip_and_reject_corrupt_values() {
        let row = SeedRow {
            seed: 101,
            concepts: 12,
            purity_view: Some(0.777),
            base_view: Some(0.647),
            purity_centre: Some(0.955),
            base_centre: Some(0.95),
            stability: Some(0.98),
            stability_w1: Some(0.99),
            stability_w2: None,
            stability_view: Some(0.84),
            stability_view_w1: Some(0.86),
            stability_view_w2: Some(0.79),
            food_concepts: 2,
            wall_concepts: 5,
            hazard_concepts: 1,
            empty_concepts: 4,
            bit_identical: true,
        };
        assert_eq!(parse_row(&csv_row(&row)).unwrap(), row);
        assert!(parse_row("101,1,0.5").is_err());
        assert!(
            parse_row("101,2,1.2,0.5,0.9,0.9,0.9,0.9,,0.8,0.8,0.8,1,1,0,0,1").is_err(),
            "out-of-range proportion must fail"
        );
        assert!(
            parse_row("101,5,0.7,0.5,0.9,0.9,0.9,0.9,,0.8,0.8,0.8,1,1,0,0,1").is_err(),
            "bad concept sum must fail"
        );
        assert!(
            parse_row("101,2,0.7,0.5,0.9,0.9,0.9,0.9,,0.8,0.8,0.8,1,1,0,0,2").is_err(),
            "bad bit_identical flag must fail"
        );
    }

    #[test]
    fn shard_merge_matches_direct_and_fails_closed_on_duplicate_or_missing() {
        let base =
            std::env::temp_dir().join(format!("apprentice_concepts_shards_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let s0 = base.join("shard-0");
        let s1 = base.join("shard-1");

        let r101 = SeedRow {
            seed: 101,
            concepts: 4,
            purity_view: Some(0.8),
            base_view: Some(0.6),
            purity_centre: Some(0.95),
            base_centre: Some(0.94),
            stability: Some(0.96),
            stability_w1: Some(0.97),
            stability_w2: Some(0.94),
            stability_view: Some(0.85),
            stability_view_w1: Some(0.86),
            stability_view_w2: Some(0.82),
            food_concepts: 1,
            wall_concepts: 2,
            hazard_concepts: 0,
            empty_concepts: 1,
            bit_identical: true,
        };
        let r102 = SeedRow { seed: 102, ..r101 };
        write_csv(&s0, &[r101]).unwrap();
        write_csv(&s1, &[r102]).unwrap();
        assert_eq!(read_shards(&base, &[101, 102]).unwrap(), vec![r101, r102]);
        assert!(
            read_shards(&base, &[101, 102, 103]).is_err(),
            "missing seed must fail closed"
        );

        // Duplicate seed across shards fails closed (D230).
        write_csv(&s1, &[r101, r102]).unwrap();
        assert!(read_shards(&base, &[101, 102]).is_err());

        // Missing concepts.csv inside a shard-* directory fails closed.
        write_csv(&s1, &[r102]).unwrap();
        fs::create_dir_all(base.join("shard-2")).unwrap();
        assert!(read_shards(&base, &[101, 102]).is_err());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn d103_verdict_combinations_are_mutually_exclusive_and_exhaustive() {
        let all = [Verdict::Met, Verdict::Unclear, Verdict::Missed];
        let mut m1_met = 0;
        let mut m1_missed = 0;
        let mut m1_unclear = 0;
        for &a in &all {
            for &b in &all {
                match combine_m1(a, b) {
                    Verdict::Met => m1_met += 1,
                    Verdict::Missed => m1_missed += 1,
                    Verdict::Unclear => m1_unclear += 1,
                }
            }
        }
        assert_eq!((m1_met, m1_unclear, m1_missed), (1, 3, 5));

        assert_eq!(
            overall_reading(Verdict::Met, Verdict::Met, Verdict::Met).0,
            Verdict::Met
        );
        assert_eq!(
            overall_reading(Verdict::Met, Verdict::Met, Verdict::Missed).0,
            Verdict::Missed
        );
        assert_eq!(
            overall_reading(Verdict::Unclear, Verdict::Missed, Verdict::Met).0,
            Verdict::Missed
        );
        assert_eq!(
            overall_reading(Verdict::Unclear, Verdict::Met, Verdict::Met).0,
            Verdict::Unclear
        );
    }
}
