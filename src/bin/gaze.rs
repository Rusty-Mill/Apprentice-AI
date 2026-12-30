//! Gaze: watch shared-attention bottom-up gaze selection and caregiver-voice
//! (`Voice(0)`) naming drive foveal `Concepts` and two-way `Words` over a
//! two-world life, and evaluate the D103 pinned marks across seed ranges or
//! shards (card #1193, docs/gaze, D240, D254, D256, D257). Read-only; off by default.

use std::collections::BTreeMap;
use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::process::ExitCode;

use apprentice::concepts::{FIRST_STEPS, NEW_STEPS, Settings as ConceptSettings};
use apprentice::gaze::{Life, SeedRow, Settings, evaluate_seeds, inspect};
use apprentice::judge::{Interval, JudgeError, Verdict};
use apprentice::words::Settings as WordSettings;

const USAGE: &str = "\
usage: gaze [--seed N] [--first N] [--new N] [--uniform U] [--focus F] [--surround S]
            [--rate R] [--decay D] [--contrast G] [--recruit R] [--cap C] [--out DIR]
       gaze --from SEED [--seeds N] [--first N] [--new N] [--uniform U] [--focus F]
            [--surround S] [--rate R] [--decay D] [--contrast G] [--recruit R]
            [--cap C] [--out DIR]
       gaze --merge DIR --from F --seeds N

Single-seed mode (default --seed 101, spent): lives FIRST steps (3000) in one
world and NEW (1000) in another while shared-attention gaze, foveal Concepts,
and Words watch, writes DIR/gaze.json (default runs/gaze), and prints per-word
learned links in caregiver Voice(0).

Multi-seed mode (--from / --seeds, default 101 and 2 smoke; tune on --from 101
--seeds 10): evaluates the D103 marks (D256) in parallel across seeds
FROM..FROM+N-1, optionally writing DIR/gaze.csv. Merge mode (--merge DIR) reads
DIR/shard-*/gaze.csv and fails closed on missing or duplicate seeds. A card
reading is printed only on an allocated 200-seed judging block
(6901-7100 allocated to Life::PINNED, unspent; D257).";

/// M1a: honest World 2 macro cardinal 2-choice spatial comprehension, 90% CI bottom >= 0.75 (D256).
const COMP_BAR: f64 = 0.75;
/// M1b: paired spatial comprehension lift over random-word control, bottom >= 0.15.
const COMP_RANDOM_LIFT_BAR: f64 = 0.15;
/// M1c: paired spatial comprehension lift over misaligned-gaze control, bottom >= 0.10.
const COMP_MISALIGNED_LIFT_BAR: f64 = 0.10;
/// M2a: honest World 2 macro foveated 4-way production, bottom >= 0.55.
const PROD_BAR: f64 = 0.55;
/// M2b: paired foveated production lift over random-word control, bottom >= 0.20.
const PROD_RANDOM_LIFT_BAR: f64 = 0.20;
/// M2c: paired foveated production lift over misaligned-gaze control, bottom >= 0.10.
const PROD_MISALIGNED_LIFT_BAR: f64 = 0.10;
/// M3: World 1 -> World 2 frozen spatial comprehension lift over random-word control, bottom >= 0.10.
const FROZEN_LIFT_BAR: f64 = 0.10;

/// Allocated 200-seed judging blocks, each locked to its candidate life (D256, D257).
/// 6901-7100 is allocated to `Life::PINNED` (unspent until its single judge run starts, D257).
const BLOCKS: &[(RangeInclusive<u64>, Life)] = &[(6901..=7100, Life::PINNED)];

const CSV_HEADER: &str = "\
seed,concepts,heard_words,spoken_share,comp_honest,comp_random,comp_misaligned,\
prod_honest,prod_random,prod_misaligned,frozen_honest,frozen_random,\
comp_preq,prod_preq,comp_food,comp_wall,prod_food,prod_wall,grounded,bit_identical";
const CSV_COLS: usize = 20;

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
            "judging block {r:?} runs only its pinned life {l:?} (D13, D225, D256)"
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
    let mut uniform_rate: Option<f64> = None;
    let mut focus: Option<f64> = None;
    let mut surround: Option<f64> = None;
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
            "--uniform" => uniform_rate = Some(value.parse().map_err(|_| bad())?),
            "--focus" => focus = Some(value.parse().map_err(|_| bad())?),
            "--surround" => surround = Some(value.parse().map_err(|_| bad())?),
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
            || uniform_rate.is_some()
            || focus.is_some()
            || surround.is_some()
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
        words: WordSettings {
            rate: rate.unwrap_or(WordSettings::PINNED.rate),
            decay: decay.unwrap_or(WordSettings::PINNED.decay),
            contrast: contrast.unwrap_or(WordSettings::PINNED.contrast),
        },
        gaze: Settings {
            uniform_rate: uniform_rate.unwrap_or(Settings::PINNED.uniform_rate),
            focus: focus.unwrap_or(Settings::PINNED.focus),
            surround: surround.unwrap_or(Settings::PINNED.surround),
        },
        first: first.unwrap_or(FIRST_STEPS),
        new: new_steps.unwrap_or(NEW_STEPS),
    };
    if !life.gaze.uniform_rate.is_finite() || !(0.0..=1.0).contains(&life.gaze.uniform_rate) {
        return Err("--uniform must be finite and in [0, 1]".into());
    }
    if !life.gaze.focus.is_finite() || life.gaze.focus <= 0.0 || life.gaze.focus > 10.0 {
        return Err("--focus must be finite and in (0, 10]".into());
    }
    if !life.gaze.surround.is_finite() || !(0.0..=1.0).contains(&life.gaze.surround) {
        return Err("--surround must be finite and in [0, 1]".into());
    }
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
        out: out.unwrap_or_else(|| PathBuf::from("runs/gaze")),
    })
}

fn run_single(seed: u64, run: &Life, out: &PathBuf) -> Result<(), String> {
    let report = inspect(run, seed).map_err(|e| e.to_string())?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    fs::write(out.join("gaze.json"), json).map_err(|e| e.to_string())?;
    println!(
        "seed {}  voice {}  concepts {}  said {}/{}  comp {:.3} (rnd {:.3}, mis {:.3})  prod {:.3} (rnd {:.3}, mis {:.3})  frozen {:.3} (rnd {:.3})  grounded {}  id {}",
        report.seed,
        report.voice,
        report.concepts,
        report.spoken_steps,
        report.total_steps,
        report.comp_honest,
        report.comp_random,
        report.comp_misaligned,
        report.prod_honest,
        report.prod_random,
        report.prod_misaligned,
        report.frozen_honest,
        report.frozen_random,
        report.grounded,
        report.bit_identical,
    );
    for c in &report.cards {
        println!(
            "  v{} w{:03} ({:<6}) said {:>4}  comp_w2 {:?}  prod_w2 {:?}  top_concepts {:?}",
            c.voice, c.word, c.category, c.utterances, c.comp_w2, c.prod_w2, c.top_concepts
        );
    }
    Ok(())
}

fn fmt_opt(x: Option<f64>) -> String {
    x.map_or(String::new(), |v| format!("{v:?}"))
}

fn csv_row(r: &SeedRow) -> String {
    format!(
        "{},{},{},{:?},{:?},{:?},{:?},{:?},{:?},{:?},{:?},{:?},{:?},{:?},{},{},{},{},{},{}",
        r.seed,
        r.concepts,
        r.heard_words,
        r.spoken_share,
        r.comp_honest,
        r.comp_random,
        r.comp_misaligned,
        r.prod_honest,
        r.prod_random,
        r.prod_misaligned,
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
        spoken_share: parse_unit(c[3], line)?,
        comp_honest: parse_unit(c[4], line)?,
        comp_random: parse_unit(c[5], line)?,
        comp_misaligned: parse_unit(c[6], line)?,
        prod_honest: parse_unit(c[7], line)?,
        prod_random: parse_unit(c[8], line)?,
        prod_misaligned: parse_unit(c[9], line)?,
        frozen_honest: parse_unit(c[10], line)?,
        frozen_random: parse_unit(c[11], line)?,
        comp_preq: parse_unit(c[12], line)?,
        prod_preq: parse_unit(c[13], line)?,
        comp_food: parse_unit_opt(c[14], line)?,
        comp_wall: parse_unit_opt(c[15], line)?,
        prod_food: parse_unit_opt(c[16], line)?,
        prod_wall: parse_unit_opt(c[17], line)?,
        grounded: parse_flag(c[18], "grounded", line)?,
        bit_identical: parse_flag(c[19], "bit_identical", line)?,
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
        let path = shard.join("gaze.csv");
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

fn combine_triple(a: Verdict, b: Verdict, c: Verdict) -> Verdict {
    if a == Verdict::Missed || b == Verdict::Missed || c == Verdict::Missed {
        Verdict::Missed
    } else if a == Verdict::Met && b == Verdict::Met && c == Verdict::Met {
        Verdict::Met
    } else {
        Verdict::Unclear
    }
}

/// Strict D103 mutually-exclusive & exhaustive reading across M1..M5 (D256).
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
            "regression: gaze watcher altered Net (D30 bug, stop)",
        );
    }
    if m4 == Verdict::Missed {
        return (
            Verdict::Missed,
            "missed: D147 grounding or S_4 channel-symmetry invariant failed (stop)",
        );
    }
    if m1 == Verdict::Missed || m2 == Verdict::Missed || m3 == Verdict::Missed {
        return (
            Verdict::Missed,
            "missed: shared-attention gaze missed pinned mark(s); fix the piece (D151), stays read-only and off by default",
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
        "met: shared-attention gaze passes spatial comprehension, foveated production, transfer, grounding/symmetry and bit-identity (#1193); stays off by default (D1, D254)",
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
    " seed  units  said%  compH  compR  compM  prodH  prodR  prodM  frozL  foodC  foodP  gnd  id";

fn print_row(r: &SeedRow) {
    println!(
        "{:>5}  {:>5}  {:>5.1}  {:.3}  {:.3}  {:.3}  {:.3}  {:.3}  {:.3}  {:+.3}  {}  {}  {:>3}  {:>2}",
        r.seed,
        r.concepts,
        100.0 * r.spoken_share,
        r.comp_honest,
        r.comp_random,
        r.comp_misaligned,
        r.prod_honest,
        r.prod_random,
        r.prod_misaligned,
        r.frozen_lift(),
        show_opt(r.comp_food),
        show_opt(r.prod_food),
        if r.grounded { "ok" } else { "NO" },
        if r.bit_identical { "ok" } else { "NO" },
    );
}

fn print_marks(seeds: &[u64], rows: &[SeedRow]) -> Result<(), JudgeError> {
    let n = rows.len();
    let comp_h: Vec<f64> = rows.iter().map(|r| r.comp_honest).collect();
    let comp_lr: Vec<f64> = rows.iter().map(SeedRow::comp_lift_random).collect();
    let comp_lm: Vec<f64> = rows.iter().map(SeedRow::comp_lift_misaligned).collect();
    let m1a_iv = Interval::mean(&comp_h)?;
    let m1b_iv = Interval::mean(&comp_lr)?;
    let m1c_iv = Interval::mean(&comp_lm)?;
    let v_m1a = m1a_iv.at_least(COMP_BAR);
    let v_m1b = m1b_iv.at_least(COMP_RANDOM_LIFT_BAR);
    let v_m1c = m1c_iv.at_least(COMP_MISALIGNED_LIFT_BAR);
    let v_m1 = combine_triple(v_m1a, v_m1b, v_m1c);

    let prod_h: Vec<f64> = rows.iter().map(|r| r.prod_honest).collect();
    let prod_lr: Vec<f64> = rows.iter().map(SeedRow::prod_lift_random).collect();
    let prod_lm: Vec<f64> = rows.iter().map(SeedRow::prod_lift_misaligned).collect();
    let m2a_iv = Interval::mean(&prod_h)?;
    let m2b_iv = Interval::mean(&prod_lr)?;
    let m2c_iv = Interval::mean(&prod_lm)?;
    let v_m2a = m2a_iv.at_least(PROD_BAR);
    let v_m2b = m2b_iv.at_least(PROD_RANDOM_LIFT_BAR);
    let v_m2c = m2c_iv.at_least(PROD_MISALIGNED_LIFT_BAR);
    let v_m2 = combine_triple(v_m2a, v_m2b, v_m2c);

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
        "  M1a spatial comp >= {COMP_BAR:.2}:              {} -> {v_m1a}",
        show_iv(&m1a_iv)
    );
    println!(
        "  M1b comp lift vs random >= {COMP_RANDOM_LIFT_BAR:.2}:       {} -> {v_m1b}",
        show_iv(&m1b_iv)
    );
    println!(
        "  M1c comp lift vs misaligned >= {COMP_MISALIGNED_LIFT_BAR:.2}:   {} -> {v_m1c}",
        show_iv(&m1c_iv)
    );
    println!("  M1  spatial comprehension (worst):     {v_m1}");
    println!(
        "  M2a foveated prod >= {PROD_BAR:.2}:             {} -> {v_m2a}",
        show_iv(&m2a_iv)
    );
    println!(
        "  M2b prod lift vs random >= {PROD_RANDOM_LIFT_BAR:.2}:       {} -> {v_m2b}",
        show_iv(&m2b_iv)
    );
    println!(
        "  M2c prod lift vs misaligned >= {PROD_MISALIGNED_LIFT_BAR:.2}:   {} -> {v_m2c}",
        show_iv(&m2c_iv)
    );
    println!("  M2  foveated production (worst):       {v_m2}");
    println!(
        "  M3  W1->W2 frozen comp lift >= {FROZEN_LIFT_BAR:.2}:   {} -> {v_m3}",
        show_iv(&m3_iv)
    );
    println!("  M4  D147 + S_4 symmetry checks (5/5):  {grounded_n}/{n} -> {v_m4}");
    println!("  M5  watched bit-identical (D30):       {identical_n}/{n} -> {v_m5}");

    let nf = n as f64;
    let mean_f = |f: fn(&SeedRow) -> f64| rows.iter().map(f).sum::<f64>() / nf;
    println!(
        "reported (not scored): E1 >=0.80 ref {}; spoken {:.1}%; comp rnd {:.3} mis {:.3}; prod rnd {:.3} mis {:.3}; frozen {:.3} vs rnd {:.3}; preq W2 comp {:.3} prod {:.3}",
        m1a_iv.at_least(0.80),
        100.0 * mean_f(|r| r.spoken_share),
        mean_f(|r| r.comp_random),
        mean_f(|r| r.comp_misaligned),
        mean_f(|r| r.prod_random),
        mean_f(|r| r.prod_misaligned),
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
    fs::write(out.join("gaze.csv"), text).map_err(|e| e.to_string())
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
            eprintln!("gaze: {e}\n\n{USAGE}");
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
                out: PathBuf::from("runs/gaze"),
            }
        );
        assert!(parse(&s(&["--seed", "101", "--from", "101"])).is_err());
        assert!(parse(&s(&["--from", "101", "--seeds", "0"])).is_err());
        assert!(parse(&s(&["--uniform", "-0.1"])).is_err());
        assert!(parse(&s(&["--uniform", "1.1"])).is_err());
        assert!(parse(&s(&["--focus", "0.0"])).is_err());
        assert!(parse(&s(&["--focus", "12.0"])).is_err());
        assert!(parse(&s(&["--surround", "-0.1"])).is_err());
        assert!(parse(&s(&["--surround", "1.2"])).is_err());
        assert!(
            parse(&s(&[
                "--uniform",
                "0.0",
                "--focus",
                "3.0",
                "--surround",
                "0.25"
            ]))
            .is_ok()
        );
        assert!(parse(&s(&["--from", "6901", "--seeds", "200"])).is_ok());
        assert!(parse(&s(&["--from", "6901", "--seeds", "2", "--uniform", "1.0"])).is_err());
        assert!(
            parse(&s(&[
                "--from",
                "6901",
                "--seeds",
                "2",
                "--surround",
                "0.25"
            ]))
            .is_err()
        );
        assert!(parse(&s(&["--merge", "runs", "--from", "101", "--seeds", "1"])).is_err());
        assert!(
            parse(&s(&[
                "--merge",
                "runs",
                "--from",
                "101",
                "--seeds",
                "2",
                "--uniform",
                "0.5"
            ]))
            .is_err()
        );
    }

    #[test]
    fn locked_judging_blocks_reject_overrides_and_mixed_spans() {
        let custom = Life {
            gaze: Settings {
                uniform_rate: 1.0,
                ..Settings::PINNED
            },
            ..Life::PINNED
        };
        let blocks = [(6901..=7100, Life::PINNED), (7101..=7300, custom)];
        let ok: Vec<u64> = (6901..=7100).collect();
        assert!(check_blocks_in(&blocks, &ok, &Life::PINNED).is_ok());
        assert!(is_judged_block(&blocks, &ok));
        assert!(!is_judged_block(&blocks, &ok[..25]));
        assert!(check_blocks_in(&blocks, &[6901, 6902], &custom).is_err());
        let mixed: Vec<u64> = (7090..=7110).collect();
        assert!(check_blocks_in(&blocks, &mixed, &Life::PINNED).is_err());
        assert!(check_blocks_in(&blocks, &mixed, &custom).is_err());
    }

    #[test]
    fn csv_rows_round_trip_and_shard_merge_fails_closed() {
        let r101 = SeedRow {
            seed: 101,
            concepts: 80,
            heard_words: 4,
            spoken_share: 0.72,
            comp_honest: 0.88,
            comp_random: 0.50,
            comp_misaligned: 0.44,
            prod_honest: 0.76,
            prod_random: 0.25,
            prod_misaligned: 0.22,
            frozen_honest: 0.84,
            frozen_random: 0.50,
            comp_preq: 0.85,
            prod_preq: 0.72,
            comp_food: Some(0.86),
            comp_wall: Some(0.94),
            prod_food: Some(0.71),
            prod_wall: Some(0.91),
            grounded: true,
            bit_identical: true,
        };
        let r102 = SeedRow { seed: 102, ..r101 };
        assert_eq!(parse_row(&csv_row(&r101)).unwrap(), r101);
        assert!(parse_row("101,80,4").is_err());
        assert!(
            parse_row("101,80,4,1.2,0.8,0.5,0.4,0.7,0.25,0.2,0.8,0.5,0.8,0.7,0.8,0.9,0.7,0.9,1,1")
                .is_err()
        );

        let base =
            std::env::temp_dir().join(format!("apprentice_gaze_shards_{}", std::process::id()));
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
