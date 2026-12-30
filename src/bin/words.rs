//! Words: watch two-way `Word(u8) <-> Concept` slow associative links form over
//! a two-world life and evaluate the D103 pinned marks across seed ranges or
//! shards (card #1191, docs/words, D249, D252, D253, D255). Read-only; off by default.

use std::collections::BTreeMap;
use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::process::ExitCode;

use apprentice::concepts::{FIRST_STEPS, NEW_STEPS, Settings as ConceptSettings};
use apprentice::judge::{Interval, JudgeError, Verdict};
use apprentice::words::{Life, SeedRow, Settings, evaluate_seeds, inspect};

const USAGE: &str = "\
usage: words [--seed N] [--first N] [--new N] [--rate R] [--decay D] [--contrast G]
             [--recruit R] [--cap C] [--out DIR]
       words --from SEED [--seeds N] [--first N] [--new N] [--rate R] [--decay D]
             [--contrast G] [--recruit R] [--cap C] [--out DIR]
       words --merge DIR --from F --seeds N

Single-seed mode (default --seed 101, spent): lives FIRST steps (3000) in one
world and NEW (1000) in another while Concepts and Words watch, writes
DIR/words.json (default runs/words), and prints per-word learned links.

Multi-seed mode (--from / --seeds, default 101 and 2 smoke; tune on --from 101
--seeds 10): evaluates the D103 marks (D252) in parallel across seeds
FROM..FROM+N-1, optionally writing DIR/words.csv. Merge mode (--merge DIR)
reads DIR/shard-*/words.csv and fails closed on missing or duplicate seeds.
A card reading is printed only on an allocated 200-seed judging block
(6701-6900 allocated to Life::PINNED, unspent; D255).";

/// M1a: honest World 2 macro 2-choice comprehension accuracy, 90% CI bottom >= 0.75 (D252).
const COMP_BAR: f64 = 0.75;
/// M1b: paired comprehension lift over random-speaker control, bottom >= 0.15.
const COMP_LIFT_BAR: f64 = 0.15;
/// M2a: honest World 2 macro 4-way production accuracy, bottom >= 0.55.
const PROD_BAR: f64 = 0.55;
/// M2b: paired production lift over random-speaker control, bottom >= 0.20.
const PROD_LIFT_BAR: f64 = 0.20;
/// M3: World 1 -> World 2 frozen-link comprehension lift over random control, bottom >= 0.10.
const FROZEN_LIFT_BAR: f64 = 0.10;

/// Allocated 200-seed judging blocks, each locked to its candidate life (D252, D255).
/// 6701-6900 is allocated to `Life::PINNED` (unspent until its single judge run starts, D255).
const BLOCKS: &[(RangeInclusive<u64>, Life)] = &[(6701..=6900, Life::PINNED)];

const CSV_HEADER: &str = "\
seed,concepts,heard_words,comp_honest,comp_random,prod_honest,prod_random,\
frozen_honest,frozen_random,comp_preq,prod_preq,comp_food,comp_wall,\
prod_food,prod_wall,grounded,bit_identical";
const CSV_COLS: usize = 17;

#[derive(Debug, PartialEq)]
enum Mode {
    Single {
        seed: u64,
        life: Life,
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
            "judging block {r:?} runs only its pinned life {l:?} (D13, D225, D252)"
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
    let mut rate: Option<f64> = None;
    let mut decay: Option<f64> = None;
    let mut contrast: Option<f64> = None;
    let mut recruit: Option<f64> = None;
    let mut cap: Option<usize> = None;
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
            "--rate" => rate = Some(value.parse().map_err(|_| bad())?),
            "--decay" => decay = Some(value.parse().map_err(|_| bad())?),
            "--contrast" => contrast = Some(value.parse().map_err(|_| bad())?),
            "--recruit" => recruit = Some(value.parse().map_err(|_| bad())?),
            "--cap" => cap = Some(value.parse().map_err(|_| bad())?),
            "--out" => out = Some(PathBuf::from(value)),
            "--merge" => merge = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown flag: {flag}")),
        }
    }

    if let Some(dir) = merge {
        if seed.is_some()
            || first.is_some()
            || new_steps.is_some()
            || rate.is_some()
            || decay.is_some()
            || contrast.is_some()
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
        concepts: ConceptSettings {
            recruit: recruit.unwrap_or(ConceptSettings::PINNED.recruit),
            cap: cap.unwrap_or(ConceptSettings::PINNED.cap),
        },
        words: Settings {
            rate: rate.unwrap_or(Settings::PINNED.rate),
            decay: decay.unwrap_or(Settings::PINNED.decay),
            contrast: contrast.unwrap_or(Settings::PINNED.contrast),
        },
        first: first.unwrap_or(FIRST_STEPS),
        new: new_steps.unwrap_or(NEW_STEPS),
    };
    if !life.words.rate.is_finite()
        || !(0.0..=1.0).contains(&life.words.rate)
        || life.words.rate == 0.0
    {
        return Err("--rate must be finite and in (0, 1]".into());
    }
    if !life.words.decay.is_finite() || !(0.0..1.0).contains(&life.words.decay) {
        return Err("--decay must be finite and in [0, 1)".into());
    }
    if !life.words.contrast.is_finite() || !(0.0..=2.0).contains(&life.words.contrast) {
        return Err("--contrast must be finite and in [0, 2]".into());
    }
    if !life.concepts.recruit.is_finite() || life.concepts.recruit < 0.0 {
        return Err("--recruit must be finite and >= 0".into());
    }
    if life.concepts.cap == 0 {
        return Err("--cap must be at least 1".into());
    }
    if life.first + life.new == 0 {
        return Err("total steps (--first + --new) must be at least 1".into());
    }

    if from.is_some() || count.is_some() {
        if seed.is_some() {
            return Err("--seed cannot be combined with --from/--seeds".into());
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
        out: out.unwrap_or_else(|| PathBuf::from("runs/words")),
    })
}

fn run_single(seed: u64, run: &Life, out: &PathBuf) -> Result<(), String> {
    let report = inspect(run, seed).map_err(|e| e.to_string())?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    fs::write(out.join("words.json"), json).map_err(|e| e.to_string())?;
    println!(
        "seed {}  concepts {}  comp {:.3} (random {:.3})  prod {:.3} (random {:.3})  frozen {:.3} (random {:.3})  grounded {}  id {}",
        report.seed,
        report.concepts,
        report.comp_honest,
        report.comp_random,
        report.prod_honest,
        report.prod_random,
        report.frozen_honest,
        report.frozen_random,
        report.grounded,
        report.bit_identical,
    );
    for c in &report.cards {
        println!(
            "  w{:03} ({:<6}) said {:>4}  comp_w2 {:?}  prod_w2 {:?}  top_concepts {:?}",
            c.word, c.category, c.utterances, c.comp_w2, c.prod_w2, c.top_concepts
        );
    }
    Ok(())
}

fn fmt_opt(x: Option<f64>) -> String {
    x.map_or(String::new(), |v| format!("{v:?}"))
}

fn csv_row(r: &SeedRow) -> String {
    format!(
        "{},{},{},{:?},{:?},{:?},{:?},{:?},{:?},{:?},{:?},{},{},{},{},{},{}",
        r.seed,
        r.concepts,
        r.heard_words,
        r.comp_honest,
        r.comp_random,
        r.prod_honest,
        r.prod_random,
        r.frozen_honest,
        r.frozen_random,
        r.comp_preq,
        r.prod_preq,
        fmt_opt(r.comp_food),
        fmt_opt(r.comp_wall),
        fmt_opt(r.prod_food),
        fmt_opt(r.prod_wall),
        u8::from(r.grounded),
        u8::from(r.bit_identical),
    )
}

fn parse_unit(s: &str, line: &str) -> Result<f64, String> {
    let v: f64 = s
        .parse()
        .map_err(|_| format!("bad float `{s}` in row: {line}"))?;
    if !v.is_finite() || !(0.0..=1.0).contains(&v) {
        return Err(format!("out-of-range proportion `{s}` in row: {line}"));
    }
    Ok(v)
}

fn parse_unit_opt(s: &str, line: &str) -> Result<Option<f64>, String> {
    if s.is_empty() {
        Ok(None)
    } else {
        parse_unit(s, line).map(Some)
    }
}

fn parse_flag(s: &str, what: &str, line: &str) -> Result<bool, String> {
    match s {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err(format!("bad {what} in row: {line}")),
    }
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
    let heard_words: usize = c[2].parse().map_err(|_| bad("heard_words"))?;
    if heard_words > 256 {
        return Err(format!("heard_words > 256 in row: {line}"));
    }
    Ok(SeedRow {
        seed,
        concepts,
        heard_words,
        comp_honest: parse_unit(c[3], line)?,
        comp_random: parse_unit(c[4], line)?,
        prod_honest: parse_unit(c[5], line)?,
        prod_random: parse_unit(c[6], line)?,
        frozen_honest: parse_unit(c[7], line)?,
        frozen_random: parse_unit(c[8], line)?,
        comp_preq: parse_unit(c[9], line)?,
        prod_preq: parse_unit(c[10], line)?,
        comp_food: parse_unit_opt(c[11], line)?,
        comp_wall: parse_unit_opt(c[12], line)?,
        prod_food: parse_unit_opt(c[13], line)?,
        prod_wall: parse_unit_opt(c[14], line)?,
        grounded: parse_flag(c[15], "grounded", line)?,
        bit_identical: parse_flag(c[16], "bit_identical", line)?,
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
        let path = shard.join("words.csv");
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

fn combine_pair(a: Verdict, b: Verdict) -> Verdict {
    match (a, b) {
        (Verdict::Met, Verdict::Met) => Verdict::Met,
        (Verdict::Missed, _) | (_, Verdict::Missed) => Verdict::Missed,
        _ => Verdict::Unclear,
    }
}

/// Strict D103 mutually-exclusive & exhaustive reading across M1..M5 (D252).
fn overall_reading(
    m1: Verdict,
    m2: Verdict,
    m3: Verdict,
    m4: Verdict,
    m5: Verdict,
) -> (Verdict, &'static str) {
    if m5 == Verdict::Missed {
        return (
            Verdict::Missed,
            "regression: word watcher altered Net or Concepts (D30 bug, stop)",
        );
    }
    if m4 == Verdict::Missed {
        return (
            Verdict::Missed,
            "missed: D147 grounding invariant failed (relabel/lesion/unheard/leak bug, stop)",
        );
    }
    if m1 == Verdict::Missed || m2 == Verdict::Missed || m3 == Verdict::Missed {
        return (
            Verdict::Missed,
            "missed: word layer missed pinned mark(s); fix the piece (D151), stays read-only and off by default",
        );
    }
    if m1 == Verdict::Unclear || m2 == Verdict::Unclear || m3 == Verdict::Unclear {
        return (
            Verdict::Unclear,
            "unclear: no mark missed, at least one 90% interval straddles its bar; fix or re-judge on a new Nano-allocated block (D14, D151)",
        );
    }
    (
        Verdict::Met,
        "met: word layer passes comprehension, production, transfer, grounding and bit-identity (#1191); stays off by default (D1, D249)",
    )
}

fn show_opt(x: Option<f64>) -> String {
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
    " seed  units  compH  compR   liftC  prodH  prodR   liftP  frozH  frozR  foodC  foodP  gnd  id";

fn print_row(r: &SeedRow) {
    println!(
        "{:>5}  {:>5}  {:.3}  {:.3}  {:+.3}  {:.3}  {:.3}  {:+.3}  {:.3}  {:.3}  {}  {}  {:>3}  {:>2}",
        r.seed,
        r.concepts,
        r.comp_honest,
        r.comp_random,
        r.comp_lift(),
        r.prod_honest,
        r.prod_random,
        r.prod_lift(),
        r.frozen_honest,
        r.frozen_random,
        show_opt(r.comp_food),
        show_opt(r.prod_food),
        if r.grounded { "ok" } else { "NO" },
        if r.bit_identical { "ok" } else { "NO" },
    );
}

fn print_marks(seeds: &[u64], rows: &[SeedRow]) -> Result<(), JudgeError> {
    let n = rows.len();
    let comp_h: Vec<f64> = rows.iter().map(|r| r.comp_honest).collect();
    let comp_l: Vec<f64> = rows.iter().map(SeedRow::comp_lift).collect();
    let m1a_iv = Interval::mean(&comp_h)?;
    let m1b_iv = Interval::mean(&comp_l)?;
    let (v_m1a, v_m1b) = (m1a_iv.at_least(COMP_BAR), m1b_iv.at_least(COMP_LIFT_BAR));
    let v_m1 = combine_pair(v_m1a, v_m1b);

    let prod_h: Vec<f64> = rows.iter().map(|r| r.prod_honest).collect();
    let prod_l: Vec<f64> = rows.iter().map(SeedRow::prod_lift).collect();
    let m2a_iv = Interval::mean(&prod_h)?;
    let m2b_iv = Interval::mean(&prod_l)?;
    let (v_m2a, v_m2b) = (m2a_iv.at_least(PROD_BAR), m2b_iv.at_least(PROD_LIFT_BAR));
    let v_m2 = combine_pair(v_m2a, v_m2b);

    let froz_l: Vec<f64> = rows.iter().map(SeedRow::frozen_lift).collect();
    let m3_iv = Interval::mean(&froz_l)?;
    let v_m3 = m3_iv.at_least(FROZEN_LIFT_BAR);

    let grounded_n = rows.iter().filter(|r| r.grounded).count();
    let v_m4 = if grounded_n == n {
        Verdict::Met
    } else {
        Verdict::Missed
    };

    let identical_n = rows.iter().filter(|r| r.bit_identical).count();
    let v_m5 = if identical_n == n {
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
        "  M1a comprehension >= {COMP_BAR:.2}:             {} -> {v_m1a}",
        show_iv(&m1a_iv)
    );
    println!(
        "  M1b comp lift vs random >= {COMP_LIFT_BAR:.2}:       {} -> {v_m1b}",
        show_iv(&m1b_iv)
    );
    println!("  M1  comprehension combined (worst):    {v_m1}");
    println!(
        "  M2a production >= {PROD_BAR:.2}:                {} -> {v_m2a}",
        show_iv(&m2a_iv)
    );
    println!(
        "  M2b prod lift vs random >= {PROD_LIFT_BAR:.2}:       {} -> {v_m2b}",
        show_iv(&m2b_iv)
    );
    println!("  M2  production combined (worst):       {v_m2}");
    println!(
        "  M3  W1->W2 frozen comp lift >= {FROZEN_LIFT_BAR:.2}:   {} -> {v_m3}",
        show_iv(&m3_iv)
    );
    println!("  M4  D147 grounding checks (4/4):       {grounded_n}/{n} -> {v_m4}");
    println!("  M5  watched bit-identical (D30):       {identical_n}/{n} -> {v_m5}");

    let nf = n as f64;
    let mean_f = |f: fn(&SeedRow) -> f64| rows.iter().map(f).sum::<f64>() / nf;
    println!(
        "reported (not scored): random comp {:.3}, random prod {:.3}; frozen comp {:.3} vs random {:.3}; prequential W2 comp {:.3} prod {:.3}",
        mean_f(|r| r.comp_random),
        mean_f(|r| r.prod_random),
        mean_f(|r| r.frozen_honest),
        mean_f(|r| r.frozen_random),
        mean_f(|r| r.comp_preq),
        mean_f(|r| r.prod_preq),
    );
    println!(
        "reported by kind: Food comp {} prod {}; Wall comp {} prod {}",
        show_opt(mean_some(rows.iter().map(|r| r.comp_food))),
        show_opt(mean_some(rows.iter().map(|r| r.prod_food))),
        show_opt(mean_some(rows.iter().map(|r| r.comp_wall))),
        show_opt(mean_some(rows.iter().map(|r| r.prod_wall))),
    );

    if judged {
        let (_, text) = overall_reading(v_m1, v_m2, v_m3, v_m4, v_m5);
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
    fs::write(out.join("words.csv"), text).map_err(|e| e.to_string())
}

fn execute(mode: Mode) -> Result<(), String> {
    match mode {
        Mode::Single { seed, life, out } => run_single(seed, &life, &out),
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
            eprintln!("words: {e}\n\n{USAGE}");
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
    fn cli_parses_defaults_and_validates_bounds() {
        assert_eq!(
            parse(&[]).unwrap(),
            Mode::Single {
                seed: 101,
                life: Life::PINNED,
                out: PathBuf::from("runs/words"),
            }
        );
        assert!(parse(&s(&["--seed", "101", "--from", "101"])).is_err());
        assert!(parse(&s(&["--from", "101", "--seeds", "0"])).is_err());
        assert!(parse(&s(&["--rate", "0"])).is_err());
        assert!(parse(&s(&["--rate", "1.2"])).is_err());
        assert!(parse(&s(&["--decay", "-0.1"])).is_err());
        assert!(parse(&s(&["--decay", "1.0"])).is_err());
        assert!(parse(&s(&["--contrast", "-0.1"])).is_err());
        assert!(parse(&s(&["--contrast", "2.5"])).is_err());
        assert!(parse(&s(&["--contrast", "0.0"])).is_ok());
        assert!(parse(&s(&["--contrast", "1.0"])).is_ok());
        assert!(parse(&s(&["--from", "6701", "--seeds", "200"])).is_ok());
        assert!(parse(&s(&["--from", "6701", "--seeds", "2", "--rate", "0.2"])).is_err());
        assert!(parse(&s(&["--from", "6701", "--seeds", "2", "--contrast", "0.0"])).is_err());
        assert!(parse(&s(&["--cap", "0"])).is_err());
        assert!(parse(&s(&["--merge", "runs", "--from", "101", "--seeds", "1"])).is_err());
        assert!(
            parse(&s(&[
                "--merge", "runs", "--from", "101", "--seeds", "2", "--rate", "0.05"
            ]))
            .is_err()
        );
        assert!(
            parse(&s(&[
                "--merge",
                "runs",
                "--from",
                "101",
                "--seeds",
                "2",
                "--contrast",
                "1.0"
            ]))
            .is_err()
        );
    }

    #[test]
    fn locked_judging_blocks_reject_overrides_and_mixed_spans() {
        let custom = Life {
            words: Settings {
                rate: 0.2,
                ..Settings::PINNED
            },
            ..Life::PINNED
        };
        let blocks = [(6701..=6900, Life::PINNED), (6901..=7100, custom)];
        let ok: Vec<u64> = (6701..=6900).collect();
        assert!(check_blocks_in(&blocks, &ok, &Life::PINNED).is_ok());
        assert!(is_judged_block(&blocks, &ok));
        assert!(!is_judged_block(&blocks, &ok[..25]));
        assert!(check_blocks_in(&blocks, &[6701, 6702], &custom).is_err());
        let mixed: Vec<u64> = (6890..=6910).collect();
        assert!(check_blocks_in(&blocks, &mixed, &Life::PINNED).is_err());
        assert!(check_blocks_in(&blocks, &mixed, &custom).is_err());
    }

    #[test]
    fn csv_rows_round_trip_and_shard_merge_fails_closed() {
        let r101 = SeedRow {
            seed: 101,
            concepts: 80,
            heard_words: 4,
            comp_honest: 0.88,
            comp_random: 0.50,
            prod_honest: 0.76,
            prod_random: 0.25,
            frozen_honest: 0.84,
            frozen_random: 0.50,
            comp_preq: 0.85,
            prod_preq: 0.72,
            comp_food: Some(0.82),
            comp_wall: Some(0.94),
            prod_food: Some(0.68),
            prod_wall: Some(0.91),
            grounded: true,
            bit_identical: true,
        };
        let r102 = SeedRow { seed: 102, ..r101 };
        assert_eq!(parse_row(&csv_row(&r101)).unwrap(), r101);
        assert!(parse_row("101,80,4").is_err());
        assert!(
            parse_row("101,80,4,1.2,0.5,0.7,0.25,0.8,0.5,0.8,0.7,0.8,0.9,0.7,0.9,1,1").is_err()
        );

        let base =
            std::env::temp_dir().join(format!("apprentice_words_shards_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (s0, s1) = (base.join("shard-0"), base.join("shard-1"));
        write_csv(&s0, &[r101]).unwrap();
        write_csv(&s1, &[r102]).unwrap();
        assert_eq!(read_shards(&base, &[101, 102]).unwrap(), vec![r101, r102]);
        assert!(read_shards(&base, &[101, 102, 103]).is_err());
        write_csv(&s1, &[r101, r102]).unwrap();
        assert!(read_shards(&base, &[101, 102]).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn d103_verdict_precedence_is_mutually_exclusive_and_exhaustive() {
        assert_eq!(
            overall_reading(
                Verdict::Met,
                Verdict::Met,
                Verdict::Met,
                Verdict::Met,
                Verdict::Met
            )
            .0,
            Verdict::Met
        );
        assert_eq!(
            overall_reading(
                Verdict::Met,
                Verdict::Met,
                Verdict::Met,
                Verdict::Missed,
                Verdict::Met
            )
            .0,
            Verdict::Missed
        );
        assert_eq!(
            overall_reading(
                Verdict::Met,
                Verdict::Met,
                Verdict::Met,
                Verdict::Met,
                Verdict::Missed
            )
            .0,
            Verdict::Missed
        );
        assert_eq!(
            overall_reading(
                Verdict::Unclear,
                Verdict::Met,
                Verdict::Met,
                Verdict::Met,
                Verdict::Met
            )
            .0,
            Verdict::Unclear
        );
        assert_eq!(
            overall_reading(
                Verdict::Unclear,
                Verdict::Missed,
                Verdict::Met,
                Verdict::Met,
                Verdict::Met
            )
            .0,
            Verdict::Missed
        );
    }
}
