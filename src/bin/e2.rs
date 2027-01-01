//! E2: run and evaluate behavioural `Action::Say(Word)` speech production and
//! the `D239` outbound stateless frozen-LLM swap mark across single seeds, seed
//! ranges, or judge shards (card #1737, docs/e2, D129, D145-D148, D151, D239,
//! D279, D280, D287, D288). Off by default.

use std::collections::BTreeMap;
use std::fs;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::process::ExitCode;

use apprentice::concepts::{FIRST_STEPS, NEW_STEPS, Settings as ConceptSettings};
use apprentice::e1::Settings as E1Settings;
use apprentice::e2::{Life, SeedRow, Settings, evaluate_seeds, inspect, inspect_with_translators};
use apprentice::e3::Settings as E3Settings;
use apprentice::gaze::Settings as GazeSettings;
use apprentice::judge::{Interval, JudgeError, Verdict};
use apprentice::talk::{DEADLINE, LexicalTranslator, LocalLlmTranslator, Translator};
use apprentice::words::Settings as WordSettings;

const USAGE: &str = "\
usage: e2 [--seed N] [--first N] [--new N] [--spontaneous R] [--urge U] [--llm-a CMD] [--llm-b CMD] [--out DIR]
       e2 --from SEED [--seeds N] [--first N] [--new N] [--spontaneous R] [--urge U] [--out DIR]
       e2 --merge DIR --from F --seeds N

Single-seed mode (default --seed 101, spent): raises Apprentice behind
Table::speaking() across FIRST (3000) bush steps in World 1 and NEW (1000) bush
steps in World 2 under shared-attention gaze naming, evaluates behavioural
Action::Say(Word) probes across present categories {Food, Wall, Hazard, Empty},
the D239 outbound stateless Translator A -> Translator B swap + leak gate, the
five D147 + S_4 grounding invariants, and M5 non-language sleeps/bit-identity
guards, writing DIR/e2.json (default runs/e2).

Multi-seed mode (--from / --seeds, default 101 and 2 smoke; tune on --from 101
--seeds 10): evaluates the pinned D103 marks (D280, D287) in parallel across
FROM..FROM+N-1, optionally writing DIR/e2.csv. Merge mode (--merge DIR) reads
DIR/shard-*/e2.csv and fails closed on missing or duplicate seeds or mixed
settings. Only tuning seeds 101..=110 and allocated blocks run. A card reading
is printed only on an active allocated 200-seed judging block (8101..=8300
locked to Life::PINNED, D14, D287, D288).";

/// M1a: honest E2 macro Action::Say(Word) accuracy, 90% CI bottom >= 0.70 (D145, D287).
const ACC_BAR: f64 = 0.70;
/// M1b: paired production lift over RandomPerson control, 90% CI bottom >= +0.20 (D287).
const RANDOM_LIFT_BAR: f64 = 0.20;
/// M2a: D239 outbound swapped Translator A -> Translator B round-trip accuracy, bottom >= 0.70.
const SWAPPED_BAR: f64 = 0.70;
/// M3: World 1 -> World 2 frozen-link Action::Say lift over RandomPerson, bottom >= +0.15.
const FROZEN_LIFT_BAR: f64 = 0.15;
/// M5a: paired raw upbringing sleep difference `sleeps_e2 - sleeps_default`, upper 90% <= +0.50.
const SLEEP_DIFF_BAR: f64 = 0.50;

/// Historical judging blocks already SPENT once: live simulation touching any
/// seed in these ranges fails closed (D13, D14, D225).
const SPENT_BLOCKS: &[(RangeInclusive<u64>, &str)] = &[];

/// Active allocated 200-seed judging blocks, each locked to its candidate life (D287, D288).
/// Block 8101..=8300 is allocated to #1737 (`Life::PINNED`) and NOT yet spent until
/// the `judge` label starts its single GitHub Actions run (D14, D288).
const BLOCKS: &[(RangeInclusive<u64>, Life)] = &[(8101..=8300, Life::PINNED)];

/// Spent tuning seeds: with the active `BLOCKS`, the only seeds that may be simulated (D14, D287).
/// World 2 runs on `seed + 10_000`, so these also use `10101..=10110`.
const TUNING: RangeInclusive<u64> = 101..=110;

const CSV_HEADER: &str = "\
seed,spontaneous_rate,say_urge,concepts,heard_words,probe_count,spontaneous_says,\
acc_honest,acc_food,acc_wall,acc_random,acc_swapped,acc_swapped_leak,\
frozen_honest,frozen_random,sleeps_e2,sleeps_default,meals_e2,meals_default,\
swapped_leak_ok,grounded,bit_identical,first,new";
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

fn check_spent_blocks_in(
    spent_blocks: &[(RangeInclusive<u64>, &str)],
    seeds: &[u64],
) -> Result<(), String> {
    if let Some((r, why)) = spent_blocks
        .iter()
        .find(|(r, _)| seeds.iter().any(|s| r.contains(s)))
    {
        return Err(format!(
            "judging block {r:?} is already spent ({why}); fix-forward runs require a newly allocated fresh block (D13, D14)"
        ));
    }
    Ok(())
}

fn check_blocks_in(
    blocks: &[(RangeInclusive<u64>, Life)],
    seeds: &[u64],
    life: &Life,
) -> Result<(), String> {
    for (r, l) in blocks {
        if seeds.iter().any(|s| r.contains(s)) {
            if !seeds.iter().all(|s| r.contains(s)) {
                return Err(format!(
                    "seed range straddles allocated judging block {r:?} (D225)"
                ));
            }
            if life != l {
                return Err(format!(
                    "judging block {r:?} runs only its pinned life {l:?} (D13, D225, D287)"
                ));
            }
        }
    }
    Ok(())
}

/// Fails closed on any seed that is neither a tuning seed nor in an allocated block (D14).
fn check_authorized(blocks: &[(RangeInclusive<u64>, Life)], seeds: &[u64]) -> Result<(), String> {
    match seeds
        .iter()
        .find(|s| !TUNING.contains(s) && !blocks.iter().any(|(r, _)| r.contains(s)))
    {
        Some(s) => Err(format!(
            "seed {s} is not allocated: only tuning seeds {TUNING:?} and allocated blocks run (D14)"
        )),
        None => Ok(()),
    }
}

fn is_judged_block(blocks: &[(RangeInclusive<u64>, Life)], seeds: &[u64]) -> bool {
    blocks
        .iter()
        .any(|(r, _)| seeds.len() == 200 && seeds.iter().copied().eq(r.clone()))
}

fn is_judged_merge(
    blocks: &[(RangeInclusive<u64>, Life)],
    seeds: &[u64],
    rows: &[SeedRow],
) -> bool {
    blocks.iter().any(|(r, l)| {
        seeds.len() == 200
            && seeds.iter().copied().eq(r.clone())
            && rows.iter().all(|row| {
                row.spontaneous_rate == l.e2.spontaneous_rate
                    && row.say_urge == l.e2.say_urge
                    && row.first == l.first
                    && row.new == l.new
            })
    })
}

fn parse(args: &[String]) -> Result<Mode, String> {
    let mut seed: Option<u64> = None;
    let mut from: Option<u64> = None;
    let mut count: Option<u64> = None;
    let mut first: Option<usize> = None;
    let mut new_steps: Option<usize> = None;
    let mut spontaneous: Option<f64> = None;
    let mut urge: Option<f64> = None;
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
            "--spontaneous" => spontaneous = Some(value.parse().map_err(|_| bad())?),
            "--urge" => urge = Some(value.parse().map_err(|_| bad())?),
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
            || spontaneous.is_some()
            || urge.is_some()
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

    let spontaneous_rate = spontaneous.unwrap_or(Settings::PINNED.spontaneous_rate);
    if !spontaneous_rate.is_finite() || !(0.0..=1.0).contains(&spontaneous_rate) {
        return Err("--spontaneous must be finite and in [0.0, 1.0]".into());
    }
    let say_urge = urge.unwrap_or(Settings::PINNED.say_urge);
    if !say_urge.is_finite() || say_urge < 0.0 {
        return Err("--urge must be finite and >= 0.0".into());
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
        e3: E3Settings::PINNED,
        e2: Settings {
            spontaneous_rate,
            say_urge,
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
        check_spent_blocks_in(SPENT_BLOCKS, &seeds)?;
        check_blocks_in(BLOCKS, &seeds, &life)?;
        check_authorized(BLOCKS, &seeds)?;
        return Ok(Mode::Multi { seeds, life, out });
    }

    let s = seed.unwrap_or(101);
    check_spent_blocks_in(SPENT_BLOCKS, &[s])?;
    check_blocks_in(BLOCKS, &[s], &life)?;
    check_authorized(BLOCKS, &[s])?;
    Ok(Mode::Single {
        seed: s,
        life,
        llm_a,
        llm_b,
        out: out.unwrap_or_else(|| PathBuf::from("runs/e2")),
    })
}

fn format_row_csv(r: &SeedRow) -> String {
    format!(
        "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        r.seed,
        r.spontaneous_rate,
        r.say_urge,
        r.concepts,
        r.heard_words,
        r.probe_count,
        r.spontaneous_says,
        r.acc_honest,
        r.acc_food,
        r.acc_wall,
        r.acc_random,
        r.acc_swapped,
        r.acc_swapped_leak,
        r.frozen_honest,
        r.frozen_random,
        r.sleeps_e2,
        r.sleeps_default,
        r.meals_e2,
        r.meals_default,
        u8::from(r.swapped_leak_ok),
        u8::from(r.grounded),
        u8::from(r.bit_identical),
        r.first,
        r.new,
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
        return Err("empty e2.csv".into());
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
        let spontaneous_rate = parse_unit(cols[1], line)?;
        let say_urge: f64 = cols[2]
            .parse()
            .map_err(|_| format!("bad say_urge: {line}"))?;
        if !say_urge.is_finite() || say_urge < 0.0 {
            return Err(format!("invalid say_urge: {line}"));
        }
        let concepts: usize = cols[3]
            .parse()
            .map_err(|_| format!("bad concepts: {line}"))?;
        let heard_words: usize = cols[4]
            .parse()
            .map_err(|_| format!("bad heard_words: {line}"))?;
        let probe_count: usize = cols[5]
            .parse()
            .map_err(|_| format!("bad probe_count: {line}"))?;
        let spontaneous_says: u64 = cols[6]
            .parse()
            .map_err(|_| format!("bad spontaneous_says: {line}"))?;
        let acc_honest = parse_unit(cols[7], line)?;
        let acc_food = parse_unit(cols[8], line)?;
        let acc_wall = parse_unit(cols[9], line)?;
        let acc_random = parse_unit(cols[10], line)?;
        let acc_swapped = parse_unit(cols[11], line)?;
        let acc_swapped_leak = parse_unit(cols[12], line)?;
        let frozen_honest = parse_unit(cols[13], line)?;
        let frozen_random = parse_unit(cols[14], line)?;
        let sleeps_e2: u64 = cols[15]
            .parse()
            .map_err(|_| format!("bad sleeps_e2: {line}"))?;
        let sleeps_default: u64 = cols[16]
            .parse()
            .map_err(|_| format!("bad sleeps_default: {line}"))?;
        let meals_e2: u64 = cols[17]
            .parse()
            .map_err(|_| format!("bad meals_e2: {line}"))?;
        let meals_default: u64 = cols[18]
            .parse()
            .map_err(|_| format!("bad meals_default: {line}"))?;
        let swapped_leak_ok = parse_bool01(cols[19], line)?;
        let grounded = parse_bool01(cols[20], line)?;
        let bit_identical = parse_bool01(cols[21], line)?;

        let first: usize = cols[22].parse().map_err(|_| format!("bad first: {line}"))?;
        let new: usize = cols[23].parse().map_err(|_| format!("bad new: {line}"))?;
        out.push(SeedRow {
            seed,
            first,
            new,
            spontaneous_rate,
            say_urge,
            concepts,
            heard_words,
            probe_count,
            spontaneous_says,
            acc_honest,
            acc_food,
            acc_wall,
            acc_random,
            acc_swapped,
            acc_swapped_leak,
            frozen_honest,
            frozen_random,
            sleeps_e2,
            sleeps_default,
            meals_e2,
            meals_default,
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
    let mut settings = None;
    for shard in shard_dirs {
        let csv_path = shard.join("e2.csv");
        let text = fs::read_to_string(&csv_path)
            .map_err(|e| format!("missing or unreadable {csv_path:?}: {e}"))?;
        for row in parse_csv_text(&text)? {
            let own = (row.spontaneous_rate, row.say_urge, row.first, row.new);
            let first = *settings.get_or_insert(own);
            if own != first {
                return Err(format!(
                    "{csv_path:?}: settings {own:?} differ from {first:?}; shards must share one candidate"
                ));
            }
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
        "{:>5} {:>5} {:>3} {:>5} {:>4} {:>4} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>5} {:>3} {:>3} {:>3}",
        "seed",
        "spont",
        "cap",
        "words",
        "prbs",
        "says",
        "hon",
        "food",
        "wall",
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
            "{:>5} {:>5.2} {:>3} {:>5} {:>4} {:>4} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>+5.1} {:>3} {:>3} {:>3}",
            r.seed,
            r.spontaneous_rate,
            r.concepts,
            r.heard_words,
            r.probe_count,
            r.spontaneous_says,
            r.acc_honest,
            r.acc_food,
            r.acc_wall,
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

    let mean_food = rows.iter().map(|r| r.acc_food).sum::<f64>() / (n as f64);
    let mean_wall = rows.iter().map(|r| r.acc_wall).sum::<f64>() / (n as f64);
    let mean_sleak = rows.iter().map(|r| r.acc_swapped_leak).sum::<f64>() / (n as f64);
    let mean_says = rows.iter().map(|r| r.spontaneous_says as f64).sum::<f64>() / (n as f64);

    println!("\nmarks ({n} seeds, mean spontaneous_says {mean_says:.1}):");
    println!(
        "  M1a honest macro Action::Say accuracy (>= {ACC_BAR:.2}): {} -> {v_m1a}  (food {mean_food:.3}, wall {mean_wall:.3})",
        fmt_iv(iv_m1a)
    );
    println!(
        "  M1b lift vs RandomPerson (>= +{RANDOM_LIFT_BAR:.2}):            {} -> {v_m1b}",
        fmt_iv(iv_m1b)
    );
    println!("  M1  combined behavioural production:            {v_m1}");
    println!(
        "  M2a D239 outbound swap A->B (>= {SWAPPED_BAR:.2}):          {} -> {v_m2a}",
        fmt_iv(iv_m2a)
    );
    println!(
        "  M2b D239 outbound zero_all (<= 0.45):           {m2b_hits}/{n} (mean {mean_sleak:.3}) -> {v_m2b}"
    );
    println!("  M2  combined D239 outbound swap & leak gate:    {v_m2}");
    println!(
        "  M3  W1->W2 frozen-link Action::Say lift (>= +{FROZEN_LIFT_BAR:.2}): {} -> {v_m3}",
        fmt_iv(iv_m3)
    );
    println!("  M4  D147 + S_4 5/5 behavioural grounding:       {m4_hits}/{n} -> {v_m4}");
    println!(
        "  M5a sleeps_e2 - sleeps_default (<= +{SLEEP_DIFF_BAR:.2}):      {} -> {v_m5a}",
        fmt_iv(iv_m5a)
    );
    println!("  M5b D30 Table::today() default-off bit-identity: {m5b_hits}/{n} -> {v_m5b}");
    println!("  M5  combined non-language & D30 guard:          {v_m5}");

    if !judged {
        println!("\nreading: none (not an allocated 200-seed judging block)");
    } else if v_m4 == Verdict::Missed || v_m5b == Verdict::Missed {
        println!("\nreading: missed — regression: grounding or D30 bit-identity failed (stop)");
    } else if [v_m1, v_m2, v_m3, v_m5a].contains(&Verdict::Missed) {
        println!(
            "\nreading: missed — E2 speech production missed pinned mark(s); fix the piece (D151), stays off by default"
        );
    } else if [v_m1, v_m2, v_m3, v_m5a].contains(&Verdict::Unclear) {
        println!(
            "\nreading: unclear — no mark missed, at least one 90% interval straddles its bar (D14, D151)"
        );
    } else {
        println!(
            "\nreading: met — E2 speech production and D239 outbound stateless LLM swap pass (#1737); stays off by default (D1)"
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
                    None => Box::new(LexicalTranslator::with_template("i see {word}")),
                };
                inspect_with_translators(seed, life, box_a.as_ref(), box_b.as_ref())
                    .map_err(|e| e.to_string())?
            };
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let json_path = out.join("e2.json");
            let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
            fs::write(&json_path, json).map_err(|e| e.to_string())?;
            let r = &report.row;
            println!(
                "seed {}  spont {:.2}  concepts {}  words {}  probes {}  honest {:.3} (food {:.3}, wall {:.3})  random {:.3}  swapped {:.3} (leak {:.3})  frozen {:.3}/{:.3}  sleeps {}/{}  grounded {}  bit_identical {}  wrote {:?}",
                r.seed,
                r.spontaneous_rate,
                r.concepts,
                r.heard_words,
                r.probe_count,
                r.acc_honest,
                r.acc_food,
                r.acc_wall,
                r.acc_random,
                r.acc_swapped,
                r.acc_swapped_leak,
                r.frozen_honest,
                r.frozen_random,
                r.sleeps_e2,
                r.sleeps_default,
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
                fs::write(dir.join("e2.csv"), csv).map_err(|e| e.to_string())?;
            }
            print_summary(&rows, is_judged_block(BLOCKS, &seeds)).map_err(|e| e.to_string())
        }
        Mode::Merge { dir, seeds } => {
            let rows = load_merged_shards(&dir, &seeds)?;
            let judged = is_judged_merge(BLOCKS, &seeds, &rows);
            print_summary(&rows, judged).map_err(|e| e.to_string())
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
            eprintln!("e2: {e}\n\n{USAGE}");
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
    fn cli_parses_single_multi_merge_and_csv_round_trips() {
        assert_eq!(
            parse(&[]).unwrap(),
            Mode::Single {
                seed: 101,
                life: Life::PINNED,
                llm_a: None,
                llm_b: None,
                out: PathBuf::from("runs/e2"),
            }
        );
        assert_eq!(
            parse(&s(&[
                "--from",
                "101",
                "--seeds",
                "10",
                "--spontaneous",
                "0.02"
            ]))
            .unwrap(),
            Mode::Multi {
                seeds: (101..=110).collect(),
                life: Life {
                    e2: Settings {
                        spontaneous_rate: 0.02,
                        say_urge: Settings::PINNED.say_urge,
                    },
                    ..Life::PINNED
                },
                out: None,
            }
        );
        assert!(parse(&s(&["--spontaneous", "1.5"])).is_err());
        assert!(parse(&s(&["--urge", "-0.1"])).is_err());
        assert!(parse(&s(&["--merge", "runs", "--from", "101", "--seeds", "1"])).is_err());
        assert!(
            parse(&s(&[
                "--merge",
                "runs",
                "--from",
                "101",
                "--seeds",
                "10",
                "--spontaneous",
                "0.02"
            ]))
            .is_err()
        );

        let sample = SeedRow {
            seed: 101,
            spontaneous_rate: 0.0,
            say_urge: 10.0,
            first: 3_000,
            new: 1_000,
            concepts: 12,
            heard_words: 4,
            probe_count: 80,
            spontaneous_says: 0,
            acc_honest: 0.95,
            acc_food: 1.0,
            acc_wall: 0.96,
            acc_random: 0.25,
            acc_swapped: 0.95,
            acc_swapped_leak: 0.24,
            frozen_honest: 0.92,
            frozen_random: 0.25,
            sleeps_e2: 6,
            sleeps_default: 6,
            meals_e2: 95,
            meals_default: 95,
            swapped_leak_ok: true,
            grounded: true,
            bit_identical: true,
        };
        let csv_text = format!("{CSV_HEADER}\n{}\n", format_row_csv(&sample));
        assert_eq!(parse_csv_text(&csv_text).unwrap(), vec![sample]);
        assert!(parse_csv_text(&csv_text.replace(",0.95,", ",NaN,")).is_err());

        let sample_blocks = &[(8101..=8300, Life::PINNED)];
        let custom = Life {
            e2: Settings {
                spontaneous_rate: 0.5,
                say_urge: 10.0,
            },
            ..Life::PINNED
        };
        assert!(check_blocks_in(sample_blocks, &[8101], &custom).is_err());
        assert!(check_blocks_in(sample_blocks, &[8100, 8101], &Life::PINNED).is_err());
        assert!(check_blocks_in(sample_blocks, &[8101], &Life::PINNED).is_ok());
    }

    #[test]
    fn only_tuning_and_allocated_seeds_may_run() {
        for args in [
            &["--seed", "100"][..],
            &["--seed", "10101"],
            &["--from", "110", "--seeds", "2"],
            &["--from", "8095", "--seeds", "10"],
            &["--from", "8301", "--seeds", "200"],
            &["--seed", "8101", "--spontaneous", "0.02"],
            &["--from", "8101", "--seeds", "200", "--spontaneous", "0.02"],
            &["--from", "8101", "--seeds", "200", "--urge", "5.0"],
            &["--from", "8101", "--seeds", "200", "--first", "1000"],
            &["--from", "8101", "--seeds", "200", "--new", "500"],
        ] {
            assert!(parse(&s(args)).is_err(), "{args:?}");
        }
        assert!(parse(&s(&["--from", "101", "--seeds", "10"])).is_ok());
        assert!(parse(&s(&["--seed", "8101"])).is_ok());
        assert!(parse(&s(&["--from", "8101", "--seeds", "200"])).is_ok());
        assert!(check_authorized(BLOCKS, &[8101, 8300]).is_ok());
        assert!(check_authorized(BLOCKS, &[8301]).is_err());

        let full_seeds: Vec<u64> = (8101..=8300).collect();
        let pinned_rows: Vec<SeedRow> = full_seeds
            .iter()
            .map(|&seed| SeedRow {
                seed,
                spontaneous_rate: Life::PINNED.e2.spontaneous_rate,
                say_urge: Life::PINNED.e2.say_urge,
                first: Life::PINNED.first,
                new: Life::PINNED.new,
                concepts: 5,
                heard_words: 4,
                probe_count: 100,
                spontaneous_says: 0,
                acc_honest: 1.0,
                acc_food: 1.0,
                acc_wall: 1.0,
                acc_random: 0.25,
                acc_swapped: 1.0,
                acc_swapped_leak: 0.25,
                frozen_honest: 1.0,
                frozen_random: 0.25,
                sleeps_e2: 6,
                sleeps_default: 6,
                meals_e2: 95,
                meals_default: 95,
                swapped_leak_ok: true,
                grounded: true,
                bit_identical: true,
            })
            .collect();
        assert!(is_judged_merge(BLOCKS, &full_seeds, &pinned_rows));
        assert!(!is_judged_merge(
            BLOCKS,
            &(101..=110).collect::<Vec<_>>(),
            &pinned_rows[..10]
        ));
        let mut altered_rows = pinned_rows;
        altered_rows[0].spontaneous_rate = 0.02;
        assert!(!is_judged_merge(BLOCKS, &full_seeds, &altered_rows));
    }

    #[test]
    fn merge_refuses_shards_with_different_settings() {
        let dir = std::env::temp_dir().join(format!("e2-merge-{}", std::process::id()));
        let row = |seed: u64, rate: &str, first: usize| {
            format!(
                "{CSV_HEADER}\n{seed},{rate},10,12,4,80,0,1,1,1,0,1,0,1,0,6,6,95,95,1,1,1,{first},1000\n"
            )
        };
        let write = |n: u32, text: String| {
            let shard = dir.join(format!("shard-{n}"));
            fs::create_dir_all(&shard).unwrap();
            fs::write(shard.join("e2.csv"), text).unwrap();
        };
        write(0, row(101, "0", 3000));
        write(1, row(102, "0", 3000));
        let same = load_merged_shards(&dir, &[101, 102]);
        write(1, row(102, "0.5", 3000));
        let mixed = load_merged_shards(&dir, &[101, 102]);
        write(1, row(102, "0", 500));
        let phases = load_merged_shards(&dir, &[101, 102]);
        fs::remove_dir_all(&dir).unwrap();
        assert!(phases.unwrap_err().contains("differ"));
        assert_eq!(same.unwrap().len(), 2);
        assert!(mixed.unwrap_err().contains("differ"));
    }
}
