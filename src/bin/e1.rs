//! E1: run and evaluate behavioural directional comprehension and the `D239`
//! stateless frozen-LLM swap mark across single seeds, seed ranges, or judge
//! shards (card #1736, docs/e1, D145, D147, D151, D239, D240, D260, D261).
//! Off by default.

use std::collections::BTreeMap;
use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::process::ExitCode;

use apprentice::concepts::{FIRST_STEPS, NEW_STEPS, Settings as ConceptSettings};
use apprentice::e1::{Life, SeedRow, Settings, evaluate_seeds, inspect, inspect_with_translators};
use apprentice::gaze::Settings as GazeSettings;
use apprentice::judge::{Interval, JudgeError, Verdict};
use apprentice::talk::{DEADLINE, LexicalTranslator, LocalLlmTranslator, Translator};
use apprentice::words::Settings as WordSettings;

const USAGE: &str = "\
usage: e1 [--seed N] [--first N] [--new N] [--gain G] [--llm-a CMD] [--llm-b CMD] [--out DIR]
       e1 --from SEED [--seeds N] [--first N] [--new N] [--gain G] [--out DIR]
       e1 --merge DIR --from F --seeds N

Single-seed mode (default --seed 101, spent): raises CompanionMind across FIRST
(3000) steps in World 1 and NEW (1000) steps in World 2 under shared-attention
gaze naming, evaluates the 40 balanced {Food, Empty} 2-choice behavioural E1
probes, the D239 stateless Translator A -> Translator B swap + leak gate, the
four D147 grounding invariants, and M5 non-language sleeps/bit-identity guards,
and writes DIR/e1.json (default runs/e1).

Multi-seed mode (--from / --seeds, default 101 and 2 smoke; tune on --from 101
--seeds 10): evaluates the D103 marks (D261, D263, D273) in parallel across
FROM..FROM+N-1, optionally writing DIR/e1.csv. Merge mode (--merge DIR) reads
DIR/shard-*/e1.csv and fails closed on missing or duplicate seeds. A card
reading is printed only on an active allocated 200-seed judging block
(7101-7300 is SPENT under D271 and 7501-7700 is SPENT under D277; both are
locked fail-closed against live reruns while BLOCKS is empty).";

/// M1a: honest E1 balanced 2-choice step accuracy, 90% CI bottom >= 0.80 (D145, D261).
const ACC_BAR: f64 = 0.80;
/// M1b: paired step lift over RandomPerson control, 90% CI bottom >= +0.20 (D261).
const RANDOM_LIFT_BAR: f64 = 0.20;
/// M2a: D239 stateless swapped Translator A -> Translator B step accuracy, bottom >= 0.80.
const SWAPPED_BAR: f64 = 0.80;
/// M3: World 1 -> World 2 frozen-link behavioural step lift over RandomPerson, bottom >= +0.15.
const FROZEN_LIFT_BAR: f64 = 0.15;
/// M5a: paired raw upbringing sleep difference `sleeps_e1 - sleeps_plain`, upper 90% <= +0.50.
const SLEEP_DIFF_BAR: f64 = 0.50;

/// Historical judging blocks already SPENT once: live simulation touching any
/// seed in these ranges fails closed so a post-verdict fix-forward cannot
/// re-simulate a spent block (D13, D14, D225, D271, D273).
const SPENT_BLOCKS: &[(RangeInclusive<u64>, &str)] = &[
    (7101..=7300, "D264, D271, run 52914962302"),
    (7501..=7700, "D274, D277, run 53033039100"),
];

/// Active allocated 200-seed judging blocks, each locked to its candidate life (D261, D273, D277).
/// Empty now that 7501-7700 is spent (`D277`, `met`).
const BLOCKS: &[(RangeInclusive<u64>, Life)] = &[];

const CSV_HEADER: &str = "\
seed,orient_gain,concepts,heard_words,acc_honest,acc_food,acc_empty,acc_random,\
acc_swapped,acc_swapped_leak,frozen_honest,frozen_random,sleeps_e1,sleeps_plain,\
meals_e1,meals_plain,swapped_leak_ok,grounded,bit_identical";
const CSV_COLS: usize = 19;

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

fn check_spent_blocks_in(
    spent_blocks: &[(RangeInclusive<u64>, &str)],
    seeds: &[u64],
) -> Result<(), String> {
    if let Some((r, why)) = spent_blocks
        .iter()
        .find(|(r, _)| seeds.iter().any(|s| r.contains(s)))
    {
        return Err(format!(
            "judging block {r:?} is already spent ({why}); fix-forward runs require a newly allocated fresh block (D13, D14, D273)"
        ));
    }
    Ok(())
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
            "judging block {r:?} runs only its pinned life {l:?} (D13, D225, D261)"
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
    let mut gain: Option<f64> = None;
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
            "--gain" => gain = Some(value.parse().map_err(|_| bad())?),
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
            || gain.is_some()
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

    let orient_gain = gain.unwrap_or(Settings::PINNED.orient_gain);
    if !orient_gain.is_finite() || orient_gain < 0.0 {
        return Err("--gain must be finite and >= 0.0".into());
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
        e1: Settings { orient_gain },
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
        check_spent_blocks_in(SPENT_BLOCKS, &seeds)?;
        check_blocks_in(BLOCKS, &seeds, &life)?;
        return Ok(Mode::Multi { seeds, life, out });
    }

    let s = seed.unwrap_or(101);
    check_spent_blocks_in(SPENT_BLOCKS, &[s])?;
    check_blocks_in(BLOCKS, &[s], &life)?;
    Ok(Mode::Single {
        seed: s,
        life,
        llm_a,
        llm_b,
        out: out.unwrap_or_else(|| PathBuf::from("runs/e1")),
    })
}

fn format_row_csv(r: &SeedRow) -> String {
    format!(
        "{},{:.6},{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{},{},{},{},{},{},{}",
        r.seed,
        r.orient_gain,
        r.concepts,
        r.heard_words,
        r.acc_honest,
        r.acc_food,
        r.acc_empty,
        r.acc_random,
        r.acc_swapped,
        r.acc_swapped_leak,
        r.frozen_honest,
        r.frozen_random,
        r.sleeps_e1,
        r.sleeps_plain,
        r.meals_e1,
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
        return Err(format!("proportion out of [0, 1] in row: {line}"));
    }
    Ok(v)
}

fn parse_csv_text(text: &str) -> Result<Vec<SeedRow>, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else {
        return Err("empty e1.csv".into());
    };
    if header.trim() != CSV_HEADER {
        return Err(format!("unexpected CSV header: {header}"));
    }
    let mut out = Vec::new();
    for line in lines {
        let cols: Vec<&str> = line.trim().split(',').collect();
        if cols.len() != CSV_COLS {
            return Err(format!(
                "expected {CSV_COLS} columns, found {}: {line}",
                cols.len()
            ));
        }
        let seed: u64 = cols[0].parse().map_err(|_| format!("bad seed: {line}"))?;
        let orient_gain: f64 = cols[1]
            .parse()
            .map_err(|_| format!("bad orient_gain: {line}"))?;
        if !orient_gain.is_finite() || orient_gain < 0.0 {
            return Err(format!("invalid orient_gain: {line}"));
        }
        let concepts: usize = cols[2]
            .parse()
            .map_err(|_| format!("bad concepts: {line}"))?;
        let heard_words: usize = cols[3]
            .parse()
            .map_err(|_| format!("bad heard_words: {line}"))?;
        let acc_honest = parse_unit(cols[4], line)?;
        let acc_food = parse_unit(cols[5], line)?;
        let acc_empty = parse_unit(cols[6], line)?;
        let acc_random = parse_unit(cols[7], line)?;
        let acc_swapped = parse_unit(cols[8], line)?;
        let acc_swapped_leak = parse_unit(cols[9], line)?;
        let frozen_honest = parse_unit(cols[10], line)?;
        let frozen_random = parse_unit(cols[11], line)?;
        let sleeps_e1: u64 = cols[12]
            .parse()
            .map_err(|_| format!("bad sleeps_e1: {line}"))?;
        let sleeps_plain: u64 = cols[13]
            .parse()
            .map_err(|_| format!("bad sleeps_plain: {line}"))?;
        let meals_e1: u64 = cols[14]
            .parse()
            .map_err(|_| format!("bad meals_e1: {line}"))?;
        let meals_plain: u64 = cols[15]
            .parse()
            .map_err(|_| format!("bad meals_plain: {line}"))?;
        let swapped_leak_ok = parse_bool01(cols[16], line)?;
        let grounded = parse_bool01(cols[17], line)?;
        let bit_identical = parse_bool01(cols[18], line)?;

        out.push(SeedRow {
            seed,
            orient_gain,
            concepts,
            heard_words,
            acc_honest,
            acc_food,
            acc_empty,
            acc_random,
            acc_swapped,
            acc_swapped_leak,
            frozen_honest,
            frozen_random,
            sleeps_e1,
            sleeps_plain,
            meals_e1,
            meals_plain,
            swapped_leak_ok,
            grounded,
            bit_identical,
        });
    }
    Ok(out)
}

fn load_merged_shards(dir: &PathBuf, expected_seeds: &[u64]) -> Result<Vec<SeedRow>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{dir:?}: {e}"))?;
    let mut shard_dirs = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("shard-") && entry.path().is_dir() {
            shard_dirs.push(entry.path());
        }
    }
    shard_dirs.sort();
    if shard_dirs.is_empty() {
        return Err(format!("no shard-* directories found in {dir:?}"));
    }

    let mut by_seed: BTreeMap<u64, SeedRow> = BTreeMap::new();
    for shard in shard_dirs {
        let csv_path = shard.join("e1.csv");
        let text = fs::read_to_string(&csv_path)
            .map_err(|e| format!("missing or unreadable {csv_path:?}: {e}"))?;
        for row in parse_csv_text(&text)? {
            if by_seed.insert(row.seed, row).is_some() {
                return Err(format!("duplicate seed {} across shards", row.seed));
            }
        }
    }

    let found: Vec<u64> = by_seed.keys().copied().collect();
    if found != expected_seeds {
        return Err(format!(
            "merged seeds do not match expected {}..={} (found {} seeds)",
            expected_seeds.first().copied().unwrap_or(0),
            expected_seeds.last().copied().unwrap_or(0),
            found.len()
        ));
    }
    Ok(by_seed.into_values().collect())
}

fn worst(a: Verdict, b: Verdict) -> Verdict {
    use Verdict::*;
    match (a, b) {
        (Missed, _) | (_, Missed) => Missed,
        (Unclear, _) | (_, Unclear) => Unclear,
        (Met, Met) => Met,
    }
}

fn fmt_iv(iv: Interval) -> String {
    format!("{:+.3} [{:+.3}, {:+.3}]", iv.mid, iv.lo, iv.hi)
}

fn print_summary(rows: &[SeedRow], judged: bool) -> Result<(), JudgeError> {
    println!(
        "{:>5} {:>5} {:>3} {:>5} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>5} {:>3} {:>3} {:>3}",
        "seed",
        "gain",
        "cap",
        "words",
        "hon",
        "food",
        "empty",
        "rand",
        "swap",
        "sleak",
        "frz_h",
        "frz_r",
        "dslp",
        "m2b",
        "m4",
        "m5b"
    );
    for r in rows {
        println!(
            "{:>5} {:>5.2} {:>3} {:>5} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>+5.1} {:>3} {:>3} {:>3}",
            r.seed,
            r.orient_gain,
            r.concepts,
            r.heard_words,
            r.acc_honest,
            r.acc_food,
            r.acc_empty,
            r.acc_random,
            r.acc_swapped,
            r.acc_swapped_leak,
            r.frozen_honest,
            r.frozen_random,
            r.sleep_diff(),
            if r.swapped_leak_ok { "ok" } else { "NO" },
            if r.grounded { "ok" } else { "NO" },
            if r.bit_identical { "ok" } else { "NO" },
        );
    }

    if rows.len() < 2 {
        return Ok(());
    }

    let n = rows.len();
    let acc_honest: Vec<f64> = rows.iter().map(|r| r.acc_honest).collect();
    let lift_random: Vec<f64> = rows.iter().map(SeedRow::lift_random).collect();
    let acc_swapped: Vec<f64> = rows.iter().map(|r| r.acc_swapped).collect();
    let frozen_lift: Vec<f64> = rows.iter().map(SeedRow::frozen_lift).collect();
    let sleep_diffs: Vec<f64> = rows.iter().map(SeedRow::sleep_diff).collect();

    let iv_m1a = Interval::mean(&acc_honest)?;
    let iv_m1b = Interval::mean(&lift_random)?;
    let iv_m2a = Interval::mean(&acc_swapped)?;
    let iv_m3 = Interval::mean(&frozen_lift)?;
    let iv_m5a = Interval::mean(&sleep_diffs)?;

    let v_m1a = iv_m1a.at_least(ACC_BAR);
    let v_m1b = iv_m1b.at_least(RANDOM_LIFT_BAR);
    let v_m1 = worst(v_m1a, v_m1b);

    let m2b_hits = rows.iter().filter(|r| r.swapped_leak_ok).count();
    let v_m2a = iv_m2a.at_least(SWAPPED_BAR);
    let v_m2b = if m2b_hits == n {
        Verdict::Met
    } else {
        Verdict::Missed
    };
    let v_m2 = worst(v_m2a, v_m2b);

    let v_m3 = iv_m3.at_least(FROZEN_LIFT_BAR);

    let m4_hits = rows.iter().filter(|r| r.grounded).count();
    let v_m4 = if m4_hits == n {
        Verdict::Met
    } else {
        Verdict::Missed
    };

    let m5b_hits = rows.iter().filter(|r| r.bit_identical).count();
    let v_m5a = iv_m5a.at_most(SLEEP_DIFF_BAR);
    let v_m5b = if m5b_hits == n {
        Verdict::Met
    } else {
        Verdict::Missed
    };
    let v_m5 = worst(v_m5a, v_m5b);

    let mean_food = rows.iter().map(|r| r.acc_food).sum::<f64>() / n as f64;
    let mean_empty = rows.iter().map(|r| r.acc_empty).sum::<f64>() / n as f64;
    let mean_sleak = rows.iter().map(|r| r.acc_swapped_leak).sum::<f64>() / n as f64;

    println!("\nmarks ({n} seeds):");
    println!(
        "  M1a honest 2-choice step accuracy (>= {ACC_BAR:.2}): {} -> {v_m1a}  (food {mean_food:.3}, empty {mean_empty:.3})",
        fmt_iv(iv_m1a)
    );
    println!(
        "  M1b lift vs RandomPerson (>= +{RANDOM_LIFT_BAR:.2}):          {} -> {v_m1b}",
        fmt_iv(iv_m1b)
    );
    println!("  M1  combined behavioural comprehension:       {v_m1}");
    println!(
        "  M2a D239 swapped Translator A->B (>= {SWAPPED_BAR:.2}):   {} -> {v_m2a}",
        fmt_iv(iv_m2a)
    );
    println!(
        "  M2b D239 swapped zero_all (<=0.65 & ==silent): {m2b_hits}/{n} (mean {mean_sleak:.3}) -> {v_m2b}"
    );
    println!("  M2  combined D239 swap & leak gate:           {v_m2}");
    println!(
        "  M3  W1->W2 frozen-link step lift (>= +{FROZEN_LIFT_BAR:.2}):  {} -> {v_m3}",
        fmt_iv(iv_m3)
    );
    println!("  M4  D147 4/4 behavioural grounding checks:    {m4_hits}/{n} -> {v_m4}");
    println!(
        "  M5a sleeps_e1 - sleeps_plain (<= +{SLEEP_DIFF_BAR:.2}):      {} -> {v_m5a}",
        fmt_iv(iv_m5a)
    );
    println!("  M5b D30 default-off bit-identity:             {m5b_hits}/{n} -> {v_m5b}");
    println!("  M5  combined non-language & D30 guard:        {v_m5}");

    if !judged {
        println!("\nreading: none (not an allocated 200-seed judging block)");
    } else if v_m4 == Verdict::Missed || v_m5b == Verdict::Missed {
        println!("\nreading: missed — regression: grounding or D30 bit-identity failed (stop)");
    } else if [v_m1, v_m2, v_m3, v_m5a].contains(&Verdict::Missed) {
        println!(
            "\nreading: missed — E1 behavioural comprehension missed pinned mark(s); fix the piece (D151), stays off by default"
        );
    } else if [v_m1, v_m2, v_m3, v_m5a].contains(&Verdict::Unclear) {
        println!(
            "\nreading: unclear — no mark missed, at least one 90% interval straddles its bar (D14, D151)"
        );
    } else {
        println!(
            "\nreading: met — E1 behavioural comprehension and D239 stateless LLM swap pass (#1736); stays off by default (D1)"
        );
    }
    Ok(())
}

fn execute(mode: Mode) -> Result<(), String> {
    match mode {
        Mode::Single {
            seed,
            life,
            llm_a,
            llm_b,
            out,
        } => {
            let report = if llm_a.is_none() && llm_b.is_none() {
                inspect(seed, life).map_err(|e| e.to_string())?
            } else {
                let box_a: Box<dyn Translator> = match llm_a {
                    Some(cmd) => Box::new(
                        LocalLlmTranslator::launch(&cmd, DEADLINE).map_err(|e| e.to_string())?,
                    ),
                    None => Box::new(LexicalTranslator::with_template("there is {word}")),
                };
                let box_b: Box<dyn Translator> = match llm_b {
                    Some(cmd) => Box::new(
                        LocalLlmTranslator::launch(&cmd, DEADLINE).map_err(|e| e.to_string())?,
                    ),
                    None => Box::new(LexicalTranslator::with_template("it is {word}")),
                };
                inspect_with_translators(seed, life, box_a.as_ref(), box_b.as_ref())
                    .map_err(|e| e.to_string())?
            };
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let json_path = out.join("e1.json");
            let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
            fs::write(&json_path, json).map_err(|e| e.to_string())?;
            let r = &report.row;
            println!(
                "seed {}  gain {:.2}  concepts {}  words {}  honest {:.3} (food {:.3}, empty {:.3})  random {:.3}  swapped {:.3} (leak {:.3})  frozen {:.3}/{:.3}  sleeps {}/{}  grounded {}  bit_identical {}  wrote {:?}",
                r.seed,
                r.orient_gain,
                r.concepts,
                r.heard_words,
                r.acc_honest,
                r.acc_food,
                r.acc_empty,
                r.acc_random,
                r.acc_swapped,
                r.acc_swapped_leak,
                r.frozen_honest,
                r.frozen_random,
                r.sleeps_e1,
                r.sleeps_plain,
                r.grounded,
                r.bit_identical,
                json_path,
            );
            Ok(())
        }
        Mode::Multi { seeds, life, out } => {
            let rows = evaluate_seeds(&seeds, life).map_err(|e| e.to_string())?;
            if let Some(dir) = out {
                fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let mut csv = String::from(CSV_HEADER);
                csv.push('\n');
                for r in &rows {
                    csv.push_str(&format_row_csv(r));
                    csv.push('\n');
                }
                fs::write(dir.join("e1.csv"), csv).map_err(|e| e.to_string())?;
            }
            print_summary(&rows, is_judged_block(BLOCKS, &seeds)).map_err(|e| e.to_string())
        }
        Mode::Merge { dir, seeds } => {
            let rows = load_merged_shards(&dir, &seeds)?;
            print_summary(&rows, is_judged_block(BLOCKS, &seeds)).map_err(|e| e.to_string())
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
            eprintln!("e1: {e}\n\n{USAGE}");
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
    fn cli_parses_single_multi_merge_and_rejects_bad_flags() {
        assert_eq!(
            parse(&[]).unwrap(),
            Mode::Single {
                seed: 101,
                life: Life::PINNED,
                llm_a: None,
                llm_b: None,
                out: PathBuf::from("runs/e1"),
            }
        );
        assert_eq!(
            parse(&s(&["--from", "101", "--seeds", "10", "--gain", "4.0"])).unwrap(),
            Mode::Multi {
                seeds: (101..=110).collect(),
                life: Life {
                    e1: Settings { orient_gain: 4.0 },
                    ..Life::PINNED
                },
                out: None,
            }
        );
        assert!(parse(&s(&["--gain", "-0.1"])).is_err());
        assert!(parse(&s(&["--merge", "runs", "--from", "101", "--seeds", "1"])).is_err());
        assert!(
            parse(&s(&[
                "--merge", "runs", "--from", "101", "--seeds", "10", "--gain", "2.0"
            ]))
            .is_err()
        );
    }

    #[test]
    fn spent_blocks_refuse_live_reruns_and_blocks_guard_locks_active_ranges() {
        // 7101-7300 is SPENT once under D271 and must refuse any live simulation (D14, D273).
        assert!(check_spent_blocks_in(SPENT_BLOCKS, &[7101]).is_err());
        assert!(check_spent_blocks_in(SPENT_BLOCKS, &[7100, 7101]).is_err());
        assert!(check_spent_blocks_in(SPENT_BLOCKS, &[101, 110]).is_ok());
        assert!(parse(&s(&["--seed", "7101"])).is_err());
        assert!(parse(&s(&["--from", "7101", "--seeds", "200"])).is_err());
        assert!(parse(&s(&["--from", "7100", "--seeds", "2"])).is_err());
        // Offline --merge remains usable to inspect historical shard CSVs, with reading: none while BLOCKS is empty.
        assert!(parse(&s(&["--merge", "runs", "--from", "7101", "--seeds", "200"])).is_ok());
        assert!(!is_judged_block(BLOCKS, &(7101..=7300).collect::<Vec<_>>()));

        // 7501-7700 is also SPENT once under D277 and must refuse live simulation while allowing --merge.
        assert!(check_spent_blocks_in(SPENT_BLOCKS, &[7501]).is_err());
        assert!(check_spent_blocks_in(SPENT_BLOCKS, &[7500, 7501]).is_err());
        assert!(parse(&s(&["--seed", "7501"])).is_err());
        assert!(parse(&s(&["--from", "7501", "--seeds", "200"])).is_err());
        assert!(parse(&s(&["--merge", "runs", "--from", "7501", "--seeds", "200"])).is_ok());
        assert!(!is_judged_block(BLOCKS, &(7501..=7700).collect::<Vec<_>>()));

        // Active-block guard helper continues to lock any allocated range against overrides and mixed spans.
        let sample_blocks = &[(9001..=9200, Life::PINNED)];
        let custom = Life {
            e1: Settings { orient_gain: 9.0 },
            ..Life::PINNED
        };
        assert!(check_blocks_in(sample_blocks, &[9001], &custom).is_err());
        assert!(check_blocks_in(sample_blocks, &[9000, 9001], &custom).is_err());
        assert!(check_blocks_in(sample_blocks, &[9001], &Life::PINNED).is_ok());
        assert!(is_judged_block(
            sample_blocks,
            &(9001..=9200).collect::<Vec<_>>()
        ));
    }
}
