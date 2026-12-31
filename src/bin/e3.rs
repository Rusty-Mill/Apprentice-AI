//! E3: run and evaluate out-of-view remembered-food map navigation and the
//! `D239` stateless frozen-LLM swap mark across single seeds, seed ranges, or
//! judge shards (card #1738, docs/e3, D24, D145, D147, D151, D239, D240, D262,
//! D265, Q92). Off by default.

use std::collections::BTreeMap;
use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::process::ExitCode;

use apprentice::concepts::{FIRST_STEPS, NEW_STEPS, Settings as ConceptSettings};
use apprentice::e1::Settings as E1Settings;
use apprentice::e3::{
    Life, MAX_PROBE_STEPS, SeedRow, Settings, evaluate_seeds, inspect_with_translators,
};
use apprentice::gaze::Settings as GazeSettings;
use apprentice::judge::{Interval, JudgeError, Verdict};
use apprentice::talk::{DEADLINE, LexicalTranslator, LocalLlmTranslator, Translator};
use apprentice::words::Settings as WordSettings;

const USAGE: &str = "\
usage: e3 [--seed N] [--first N] [--new N] [--map-gain G] [--word-decay D] [--llm-a CMD] [--llm-b CMD] [--out DIR]
       e3 --from SEED [--seeds N] [--first N] [--new N] [--map-gain G] [--word-decay D] [--out DIR]
       e3 --merge DIR --from F --seeds N

Single-seed mode (default --seed 101, spent): raises E3Mind across FIRST (3000)
steps in World 1 and NEW (1000) steps in World 2 of life::bushes() under
shared-attention gaze naming, samples up to 12 evenly spaced World 2 snapshots
where food is out of view, on its map within walkable distance <= 20, and a
silent clone is not already heading toward believed food, evaluates 40-step
steps_to_food across honest, RandomPerson, silent, distractor, D239 swapped +
leak, World 1 frozen, and forget_maps arms plus M4/M5 guards, and writes
DIR/e3.json (default runs/e3).

Multi-seed mode (--from / --seeds, default 101 and 2 smoke; tune on --from 101
--seeds 10): evaluates the D103 marks (D265) in parallel across FROM..FROM+N-1,
optionally writing DIR/e3.csv. Merge mode (--merge DIR) reads DIR/shard-*/e3.csv
and fails closed on missing or duplicate seeds. A card reading is printed only
on an allocated 200-seed judging block
(7301-7500 allocated to Life::PINNED, unspent; D266).";

/// M1: canonical D12 paired geometric change `steps_random -> steps_honest`, upper 90% <= -0.30.
const STEP_CHANGE_BAR: f64 = -0.30;
/// M2a: D239 swapped `Translator A -> Translator B` geometric change vs RandomPerson, upper 90% <= -0.30.
const SWAPPED_CHANGE_BAR: f64 = -0.30;
/// M3: World 1 -> World 2 frozen-link geometric change vs frozen RandomPerson, upper 90% <= -0.15.
const FROZEN_CHANGE_BAR: f64 = -0.15;
/// M5a: paired raw upbringing sleep difference `sleeps_e3 - sleeps_plain`, upper 90% <= +0.50.
const SLEEP_DIFF_BAR: f64 = 0.50;

/// Allocated 200-seed judging blocks, each locked to its candidate life (`D265`, `D266`).
/// `7301-7500` is allocated to `Life::PINNED` (unspent until its single judge run starts, `D266`).
const BLOCKS: &[(RangeInclusive<u64>, Life)] = &[(7301..=7500, Life::PINNED)];

const CSV_HEADER: &str = "\
seed,map_gain,word_decay,concepts,heard_words,eligible_snapshots,probe_count,\
mean_hunger,steps_honest,steps_random,steps_silent,steps_distractor,steps_swapped,\
steps_swapped_leak,steps_frozen_honest,steps_frozen_random,steps_map_wiped,\
sleeps_e3,sleeps_plain,meals_e3,meals_plain,swapped_leak_ok,grounded,bit_identical";
const CSV_COLS: usize = 24;

#[derive(Debug, PartialEq)]
enum Mode {
    Single {
        seed: u64,
        life: Life,
        llm_a: Option<Vec<String>>,
        llm_b: Option<Vec<String>>,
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

fn split_cmd(s: &str, flag: &str) -> Result<Vec<String>, String> {
    let parts: Vec<String> = s.split_whitespace().map(str::to_string).collect();
    if parts.is_empty() {
        Err(format!("{flag} cannot be empty"))
    } else {
        Ok(parts)
    }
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
            "judging block {r:?} runs only its pinned life {l:?} (D13, D225, D265)"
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
    let mut map_gain: Option<f64> = None;
    let mut word_decay: Option<f64> = None;
    let mut llm_a: Option<Vec<String>> = None;
    let mut llm_b: Option<Vec<String>> = None;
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
            "--map-gain" => map_gain = Some(value.parse().map_err(|_| bad())?),
            "--word-decay" => word_decay = Some(value.parse().map_err(|_| bad())?),
            "--llm-a" => llm_a = Some(split_cmd(value, "--llm-a")?),
            "--llm-b" => llm_b = Some(split_cmd(value, "--llm-b")?),
            "--out" => out = Some(PathBuf::from(value)),
            "--merge" => merge = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown flag: {flag}")),
        }
    }

    if let Some(dir) = merge {
        if seed.is_some()
            || first.is_some()
            || new_steps.is_some()
            || map_gain.is_some()
            || word_decay.is_some()
            || llm_a.is_some()
            || llm_b.is_some()
            || out.is_some()
        {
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

    let gain = map_gain.unwrap_or(Settings::PINNED.map_gain);
    if !gain.is_finite() || gain < 0.0 {
        return Err("--map-gain must be finite and >= 0.0".into());
    }
    let decay = word_decay.unwrap_or(Settings::PINNED.word_decay);
    if !decay.is_finite() || !(0.0..1.0).contains(&decay) {
        return Err("--word-decay must be finite and in [0.0, 1.0)".into());
    }
    let first_n = first.unwrap_or(FIRST_STEPS);
    let new_n = new_steps.unwrap_or(NEW_STEPS);
    if first_n + new_n == 0 {
        return Err("--first + --new must be at least 1".into());
    }

    let life = Life {
        concepts: ConceptSettings::PINNED,
        words: WordSettings::PINNED,
        gaze: GazeSettings::PINNED,
        e1: E1Settings::PINNED,
        e3: Settings {
            map_gain: gain,
            word_decay: decay,
        },
        first: first_n,
        new: new_n,
    };

    if from.is_some() || count.is_some() {
        if seed.is_some() || llm_a.is_some() || llm_b.is_some() {
            return Err(
                "--from/--seeds cannot be combined with --seed, --llm-a, or --llm-b".into(),
            );
        }
        let f = from.unwrap_or(101);
        let n = count.unwrap_or(2);
        if n == 0 {
            return Err("--seeds must be at least 1".into());
        }
        let end = f
            .checked_add(n - 1)
            .ok_or("--from + --seeds overflows u64")?;
        let seeds: Vec<u64> = (f..=end).collect();
        check_blocks_in(BLOCKS, &seeds, &life)?;
        return Ok(Mode::Multi { seeds, life, out });
    }

    let s = seed.unwrap_or(101);
    check_blocks_in(BLOCKS, &[s], &life)?;
    Ok(Mode::Single {
        seed: s,
        life,
        llm_a,
        llm_b,
        out: out.unwrap_or_else(|| PathBuf::from("runs/e3")),
    })
}

fn format_row_csv(r: &SeedRow) -> String {
    format!(
        "{},{:.6},{:.6},{},{},{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{},{},{},{},{},{},{}",
        r.seed,
        r.map_gain,
        r.word_decay,
        r.concepts,
        r.heard_words,
        r.eligible_snapshots,
        r.probe_count,
        r.mean_hunger,
        r.steps_honest,
        r.steps_random,
        r.steps_silent,
        r.steps_distractor,
        r.steps_swapped,
        r.steps_swapped_leak,
        r.steps_frozen_honest,
        r.steps_frozen_random,
        r.steps_map_wiped,
        r.sleeps_e3,
        r.sleeps_plain,
        r.meals_e3,
        r.meals_plain,
        u8::from(r.swapped_leak_ok),
        u8::from(r.grounded),
        u8::from(r.bit_identical),
    )
}

fn parse_bool01(s: &str, line: &str) -> Result<bool, String> {
    match s {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err(format!("expected 0 or 1 flag in row: {line}")),
    }
}

fn parse_unit(s: &str, line: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("bad float in row: {line}"))?;
    if !v.is_finite() || !(0.0..=1.0).contains(&v) {
        return Err(format!("value {v} outside [0.0, 1.0] in row: {line}"));
    }
    Ok(v)
}

fn parse_steps(s: &str, line: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("bad steps in row: {line}"))?;
    let max = f64::from(MAX_PROBE_STEPS);
    if !v.is_finite() || !(1.0..=max).contains(&v) {
        return Err(format!("steps {v} outside [1.0, {max}] in row: {line}"));
    }
    Ok(v)
}

fn parse_non_neg(s: &str, line: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("bad float in row: {line}"))?;
    if !v.is_finite() || v < 0.0 {
        return Err(format!("expected finite >= 0.0 in row: {line}"));
    }
    Ok(v)
}

fn parse_decay(s: &str, line: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("bad float in row: {line}"))?;
    if !v.is_finite() || !(0.0..1.0).contains(&v) {
        return Err(format!("expected decay in [0.0, 1.0) in row: {line}"));
    }
    Ok(v)
}

fn write_csv(path: &PathBuf, rows: &[SeedRow]) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut out = String::from(CSV_HEADER);
    out.push('\n');
    for r in rows {
        out.push_str(&format_row_csv(r));
        out.push('\n');
    }
    fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

fn parse_csv(text: &str) -> Result<Vec<SeedRow>, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header = lines.next().ok_or("empty CSV")?;
    if header.trim() != CSV_HEADER {
        return Err(format!("unexpected CSV header: {header}"));
    }
    let mut rows = Vec::new();
    for line in lines {
        let cols: Vec<&str> = line.split(',').collect();
        if cols.len() != CSV_COLS {
            return Err(format!(
                "expected {CSV_COLS} columns, got {}: {line}",
                cols.len()
            ));
        }
        let bad = || format!("bad number in row: {line}");
        rows.push(SeedRow {
            seed: cols[0].parse().map_err(|_| bad())?,
            map_gain: parse_non_neg(cols[1], line)?,
            word_decay: parse_decay(cols[2], line)?,
            concepts: cols[3].parse().map_err(|_| bad())?,
            heard_words: cols[4].parse().map_err(|_| bad())?,
            eligible_snapshots: cols[5].parse().map_err(|_| bad())?,
            probe_count: cols[6].parse().map_err(|_| bad())?,
            mean_hunger: parse_unit(cols[7], line)?,
            steps_honest: parse_steps(cols[8], line)?,
            steps_random: parse_steps(cols[9], line)?,
            steps_silent: parse_steps(cols[10], line)?,
            steps_distractor: parse_steps(cols[11], line)?,
            steps_swapped: parse_steps(cols[12], line)?,
            steps_swapped_leak: parse_steps(cols[13], line)?,
            steps_frozen_honest: parse_steps(cols[14], line)?,
            steps_frozen_random: parse_steps(cols[15], line)?,
            steps_map_wiped: parse_steps(cols[16], line)?,
            sleeps_e3: cols[17].parse().map_err(|_| bad())?,
            sleeps_plain: cols[18].parse().map_err(|_| bad())?,
            meals_e3: cols[19].parse().map_err(|_| bad())?,
            meals_plain: cols[20].parse().map_err(|_| bad())?,
            swapped_leak_ok: parse_bool01(cols[21], line)?,
            grounded: parse_bool01(cols[22], line)?,
            bit_identical: parse_bool01(cols[23], line)?,
        });
    }
    Ok(rows)
}

fn merge_shards(dir: &PathBuf, expected: &[u64]) -> Result<Vec<SeedRow>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut shard_dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("shard-"))
        })
        .collect();
    shard_dirs.sort();
    if shard_dirs.is_empty() {
        return Err(format!("no shard-* directories in {}", dir.display()));
    }

    let mut by_seed: BTreeMap<u64, SeedRow> = BTreeMap::new();
    let mut ref_settings: Option<(u64, u64)> = None;
    for shard in shard_dirs {
        let csv = shard.join("e3.csv");
        let text = fs::read_to_string(&csv).map_err(|e| format!("{}: {e}", csv.display()))?;
        for row in parse_csv(&text)? {
            let sig = (row.map_gain.to_bits(), row.word_decay.to_bits());
            if let Some(prev) = ref_settings {
                if prev != sig {
                    return Err(format!(
                        "mismatched (map_gain, word_decay) across shards at seed {}",
                        row.seed
                    ));
                }
            } else {
                ref_settings = Some(sig);
            }
            if by_seed.insert(row.seed, row).is_some() {
                return Err(format!("duplicate seed {} across shards", row.seed));
            }
        }
    }

    let mut merged = Vec::with_capacity(expected.len());
    for &s in expected {
        let row = by_seed
            .remove(&s)
            .ok_or_else(|| format!("missing seed {s} in merged shards"))?;
        merged.push(row);
    }
    if let Some((extra, _)) = by_seed.into_iter().next() {
        return Err(format!("unexpected extra seed {extra} outside range"));
    }
    Ok(merged)
}

fn worst(a: Verdict, b: Verdict) -> Verdict {
    match (a, b) {
        (Verdict::Missed, _) | (_, Verdict::Missed) => Verdict::Missed,
        (Verdict::Unclear, _) | (_, Verdict::Unclear) => Verdict::Unclear,
        (Verdict::Met, Verdict::Met) => Verdict::Met,
    }
}

fn fmt_pct(iv: Interval) -> String {
    format!(
        "{:+.1}% [{:+.1}%, {:+.1}%]",
        iv.mid * 100.0,
        iv.lo * 100.0,
        iv.hi * 100.0
    )
}

fn fmt_signed(iv: Interval) -> String {
    format!("{:+.3} [{:+.3}, {:+.3}]", iv.mid, iv.lo, iv.hi)
}

fn mean_of(rows: &[SeedRow], f: impl Fn(&SeedRow) -> f64) -> f64 {
    if rows.is_empty() {
        0.0
    } else {
        rows.iter().map(f).sum::<f64>() / (rows.len() as f64)
    }
}

fn print_multi_summary(rows: &[SeedRow], seeds: &[u64]) -> Result<(), JudgeError> {
    let n = rows.len();
    let gain = rows
        .first()
        .map_or(Settings::PINNED.map_gain, |r| r.map_gain);
    let decay = rows
        .first()
        .map_or(Settings::PINNED.word_decay, |r| r.word_decay);

    let steps_honest: Vec<f64> = rows.iter().map(|r| r.steps_honest).collect();
    let steps_random: Vec<f64> = rows.iter().map(|r| r.steps_random).collect();
    let raw_diffs: Vec<f64> = rows.iter().map(SeedRow::raw_step_diff).collect();
    let steps_swapped: Vec<f64> = rows.iter().map(|r| r.steps_swapped).collect();
    let steps_frozen_honest: Vec<f64> = rows.iter().map(|r| r.steps_frozen_honest).collect();
    let steps_frozen_random: Vec<f64> = rows.iter().map(|r| r.steps_frozen_random).collect();
    let sleep_diffs: Vec<f64> = rows.iter().map(SeedRow::sleep_diff).collect();

    let m1_iv = Interval::change(&steps_random, &steps_honest)?;
    let raw_diff_iv = Interval::mean(&raw_diffs)?;
    let m2a_iv = Interval::change(&steps_random, &steps_swapped)?;
    let m3_iv = Interval::change(&steps_frozen_random, &steps_frozen_honest)?;
    let m5a_iv = Interval::mean(&sleep_diffs)?;

    let m2b_hits = rows.iter().filter(|r| r.swapped_leak_ok).count();
    let m4_hits = rows.iter().filter(|r| r.grounded).count();
    let m5b_hits = rows.iter().filter(|r| r.bit_identical).count();
    let eligible_seeds = rows.iter().filter(|r| r.probe_count > 0).count();

    let m1 = m1_iv.at_most(STEP_CHANGE_BAR);
    let m2a = m2a_iv.at_most(SWAPPED_CHANGE_BAR);
    let m2b = if m2b_hits == n {
        Verdict::Met
    } else {
        Verdict::Missed
    };
    let m2 = worst(m2a, m2b);
    let m3 = m3_iv.at_most(FROZEN_CHANGE_BAR);
    let m4 = if m4_hits == n {
        Verdict::Met
    } else {
        Verdict::Missed
    };
    let m5a = m5a_iv.at_most(SLEEP_DIFF_BAR);
    let m5b = if m5b_hits == n {
        Verdict::Met
    } else {
        Verdict::Missed
    };
    let m5 = worst(m5a, m5b);

    let judged = is_judged_block(BLOCKS, seeds);
    let first_s = seeds.first().copied().unwrap_or(0);
    let last_s = seeds.last().copied().unwrap_or(0);
    let tag = if judged {
        "allocated 200-seed judging block"
    } else {
        "spent/diagnostic seeds — preview, no card verdict"
    };

    println!(
        "e3: seeds {first_s}..={last_s} (n={n}, {tag}, map_gain={gain:.2}, word_decay={decay:.2})"
    );
    println!(
        "  probes: eligible_seeds={eligible_seeds}/{n}  mean_probes={:.1} (of {:.1} eligible)  mean_hunger={:.3}",
        mean_of(rows, |r| r.probe_count as f64),
        mean_of(rows, |r| r.eligible_snapshots as f64),
        mean_of(rows, |r| r.mean_hunger),
    );
    println!(
        "  steps (<= {MAX_PROBE_STEPS}): honest={:.2}  random={:.2}  silent={:.2}  distractor(Wall)={:.2}  swapped={:.2}  map_wiped={:.2}  frozen_honest={:.2}  frozen_random={:.2}",
        mean_of(rows, |r| r.steps_honest),
        mean_of(rows, |r| r.steps_random),
        mean_of(rows, |r| r.steps_silent),
        mean_of(rows, |r| r.steps_distractor),
        mean_of(rows, |r| r.steps_swapped),
        mean_of(rows, |r| r.steps_map_wiped),
        mean_of(rows, |r| r.steps_frozen_honest),
        mean_of(rows, |r| r.steps_frozen_random),
    );
    println!(
        "  M1  E3 steps change vs random (bar <= {:+.0}%): {} -> {m1}  (raw diff {} steps)",
        STEP_CHANGE_BAR * 100.0,
        fmt_pct(m1_iv),
        fmt_signed(raw_diff_iv),
    );
    println!(
        "  M2a D239 swapped (A->B) change (bar <= {:+.0}%): {} -> {m2a}",
        SWAPPED_CHANGE_BAR * 100.0,
        fmt_pct(m2a_iv),
    );
    println!(
        "  M2b D239 swapped zero_all leak == silent:   {m2b_hits}/{n} -> {m2b}  (M2 overall: {m2})"
    );
    println!(
        "  M3  W1->W2 frozen-link change  (bar <= {:+.0}%): {} -> {m3}",
        FROZEN_CHANGE_BAR * 100.0,
        fmt_pct(m3_iv),
    );
    println!("  M4  D147 + forget_maps grounding (5/5):     {m4_hits}/{n} -> {m4}");
    println!(
        "  M5a sleeps_e3 - sleeps_plain   (bar <= +{SLEEP_DIFF_BAR:.2}): {} -> {m5a}",
        fmt_signed(m5a_iv),
    );
    println!(
        "  M5b D30 default-off bit-identity:           {m5b_hits}/{n} -> {m5b}  (M5 overall: {m5})"
    );

    if judged {
        let (reading, note) = if m4 == Verdict::Missed || m5b == Verdict::Missed {
            (
                Verdict::Missed,
                "regression: grounding or D30 bit-identity failed (stop)",
            )
        } else if [m1, m2, m3, m5a].contains(&Verdict::Missed) {
            (
                Verdict::Missed,
                "missed: E3 out-of-view map navigation missed pinned mark(s); fix the piece (D151), stays off by default",
            )
        } else if [m1, m2, m3, m5a].contains(&Verdict::Unclear) {
            (
                Verdict::Unclear,
                "unclear: no mark missed, at least one 90% interval straddles its bar (D14, D151)",
            )
        } else {
            (
                Verdict::Met,
                "met: E3 out-of-view map navigation and D239 stateless LLM swap pass (#1738); stays off by default (D1)",
            )
        };
        println!("  card #1738 reading: {reading} — {note}");
    }

    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return Ok(());
    }

    match parse(&args)? {
        Mode::Single {
            seed,
            life,
            llm_a,
            llm_b,
            out,
        } => {
            let lex_a = LexicalTranslator::with_template("there is {word}");
            let lex_b = LexicalTranslator::with_template("it is {word}");
            let proc_a = match &llm_a {
                Some(cmd) => Some(
                    LocalLlmTranslator::launch(cmd, DEADLINE)
                        .map_err(|e| format!("--llm-a launch failed: {e}"))?,
                ),
                None => None,
            };
            let proc_b = match &llm_b {
                Some(cmd) => Some(
                    LocalLlmTranslator::launch(cmd, DEADLINE)
                        .map_err(|e| format!("--llm-b launch failed: {e}"))?,
                ),
                None => None,
            };
            let tr_a: &dyn Translator = match &proc_a {
                Some(p) => p,
                None => &lex_a,
            };
            let tr_b: &dyn Translator = match &proc_b {
                Some(p) => p,
                None => &lex_b,
            };

            let report = inspect_with_translators(seed, life, tr_a, tr_b)
                .map_err(|e| format!("e3 failed: {e}"))?;
            fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let json_path = out.join("e3.json");
            let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
            fs::write(&json_path, json).map_err(|e| format!("{}: {e}", json_path.display()))?;

            let r = &report.row;
            println!(
                "e3: seed={} (map_gain={:.2}, word_decay={:.2}, concepts={}, heard_words={}, probes={}/{} eligible, hunger={:.3})",
                r.seed,
                r.map_gain,
                r.word_decay,
                r.concepts,
                r.heard_words,
                r.probe_count,
                r.eligible_snapshots,
                r.mean_hunger,
            );
            println!(
                "  steps: honest={:.2}  random={:.2}  silent={:.2}  distractor={:.2}  swapped={:.2} (leak={:.2}, ok={})",
                r.steps_honest,
                r.steps_random,
                r.steps_silent,
                r.steps_distractor,
                r.steps_swapped,
                r.steps_swapped_leak,
                r.swapped_leak_ok,
            );
            println!(
                "  transfer & map wipe: frozen_honest={:.2}  frozen_random={:.2}  map_wiped={:.2}",
                r.steps_frozen_honest, r.steps_frozen_random, r.steps_map_wiped,
            );
            println!(
                "  guards: grounded={}  bit_identical={}  sleeps={}/{}  meals={}/{}",
                r.grounded, r.bit_identical, r.sleeps_e3, r.sleeps_plain, r.meals_e3, r.meals_plain,
            );
            println!("  wrote {}", json_path.display());
        }
        Mode::Multi { seeds, life, out } => {
            let rows = evaluate_seeds(&seeds, life).map_err(|e| format!("e3 failed: {e}"))?;
            if let Some(dir) = out {
                let csv = dir.join("e3.csv");
                write_csv(&csv, &rows)?;
            }
            if rows.len() >= 2 {
                print_multi_summary(&rows, &seeds).map_err(|e| e.to_string())?;
            } else if let Some(r) = rows.first() {
                println!(
                    "e3: seed={} steps_honest={:.2} steps_random={:.2} steps_swapped={:.2} grounded={} bit_identical={}",
                    r.seed,
                    r.steps_honest,
                    r.steps_random,
                    r.steps_swapped,
                    r.grounded,
                    r.bit_identical,
                );
            }
        }
        Mode::Merge { dir, seeds } => {
            let rows = merge_shards(&dir, &seeds)?;
            print_multi_summary(&rows, &seeds).map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("e3: {msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn parse_defaults_and_rejects_bad_flags() {
        let m = parse(&[]).expect("default single");
        assert_eq!(
            m,
            Mode::Single {
                seed: 101,
                life: Life::PINNED,
                llm_a: None,
                llm_b: None,
                out: PathBuf::from("runs/e3"),
            }
        );

        assert!(parse(&s(&["--map-gain", "-0.5"])).is_err());
        assert!(parse(&s(&["--word-decay", "1.0"])).is_err());
        assert!(parse(&s(&["--word-decay", "-0.1"])).is_err());
        assert!(parse(&s(&["--merge", "runs", "--from", "101"])).is_err());
        assert!(
            parse(&s(&[
                "--merge",
                "runs",
                "--from",
                "101",
                "--seeds",
                "200",
                "--map-gain",
                "2.0",
            ]))
            .is_err()
        );
    }

    #[test]
    fn block_lock_rejects_wrong_life_or_mixed_range() {
        let mut altered = Life::PINNED;
        altered.e3.map_gain = 4.0;
        assert!(check_blocks_in(BLOCKS, &[7301], &Life::PINNED).is_ok());
        assert!(check_blocks_in(BLOCKS, &[7301], &altered).is_err());
        let mixed: Vec<u64> = (7290..=7310).collect();
        assert!(check_blocks_in(BLOCKS, &mixed, &altered).is_err());
        let full: Vec<u64> = (7301..=7500).collect();
        assert!(is_judged_block(BLOCKS, &full));
        assert!(!is_judged_block(BLOCKS, &mixed));

        assert!(parse(&s(&["--seed", "7301"])).is_ok());
        assert!(parse(&s(&["--seed", "7301", "--map-gain", "4.0"])).is_err());
        assert!(
            parse(&s(&[
                "--from",
                "7295",
                "--seeds",
                "10",
                "--word-decay",
                "0.95"
            ]))
            .is_err()
        );
        assert!(parse(&s(&["--from", "7301", "--seeds", "200"])).is_ok());
    }

    #[test]
    fn csv_roundtrip_and_merge_fail_closed_on_missing_or_duplicate_seeds() {
        let row1 = SeedRow {
            seed: 101,
            map_gain: 2.0,
            word_decay: 0.90,
            concepts: 30,
            heard_words: 4,
            eligible_snapshots: 48,
            probe_count: 12,
            mean_hunger: 0.25,
            steps_honest: 10.5,
            steps_random: 26.0,
            steps_silent: 27.5,
            steps_distractor: 28.0,
            steps_swapped: 10.5,
            steps_swapped_leak: 27.5,
            steps_frozen_honest: 13.0,
            steps_frozen_random: 26.5,
            steps_map_wiped: 27.0,
            sleeps_e3: 0,
            sleeps_plain: 0,
            meals_e3: 45,
            meals_plain: 45,
            swapped_leak_ok: true,
            grounded: true,
            bit_identical: true,
        };
        let mut row2 = row1;
        row2.seed = 102;

        let tmp = std::env::temp_dir().join(format!("e3_merge_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        write_csv(&tmp.join("shard-0/e3.csv"), &[row1]).expect("write s0");
        write_csv(&tmp.join("shard-1/e3.csv"), &[row2]).expect("write s1");

        let merged = merge_shards(&tmp, &[101, 102]).expect("valid merge");
        assert_eq!(merged, vec![row1, row2]);
        assert!(merge_shards(&tmp, &[101, 102, 103]).is_err());

        write_csv(&tmp.join("shard-2/e3.csv"), &[row2]).expect("dup");
        assert!(merge_shards(&tmp, &[101, 102]).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
