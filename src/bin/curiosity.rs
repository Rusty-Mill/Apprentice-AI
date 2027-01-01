//! Curiosity as learning progress (docs/curiosity, card #444): lives bush
//! lives with the default drive (the revisit reference) and with progress
//! curiosity, and reports sleeps and meals; then lives them again with a
//! noise block as a fixture (every sensing there replaced by a random one,
//! the block the reference visits most) and reports steps spent in the noise
//! block and in its twin (the reference's second most visited). Reported, not judged: spent seeds only (D165).

use std::process::ExitCode;

use apprentice::curiosity::Curiosity;
use apprentice::life::{self, Learner, Setting};
use apprentice::noise::{Fixture, busiest};

const USAGE: &str = "\
usage: curiosity [--from SEED] [--seeds N] [--steps S] [--weight W] [--block B] [--window N] [--check N] [--hunger-power P]

Spent seeds FROM..FROM+N-1 (default 101..110). Lives S bush steps (default
5,000). W is the progress weight (default 5), B the block side (4), N the
window and check lengths in observations (40, 10), P the (1 - hunger)^P exponent (1).";

struct Args {
    from: u64,
    seeds: u64,
    steps: usize,
    weight: f64,
    block: i32,
    window: usize,
    check: usize,
    hunger_power: i32,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        from: 101,
        seeds: 10,
        steps: 5_000,
        weight: Curiosity::default().weight,
        block: Curiosity::default().block,
        window: Curiosity::default().rule.window,
        check: Curiosity::default().rule.check,
        hunger_power: Curiosity::default().hunger_power,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let v = it.next().ok_or(format!("{flag} needs a value"))?;
        let bad = |e: String| format!("{flag}: {e}");
        match flag.as_str() {
            "--from" => {
                a.from = v
                    .parse()
                    .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?
            }
            "--seeds" => {
                a.seeds = v
                    .parse()
                    .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?
            }
            "--steps" => {
                a.steps = v
                    .parse()
                    .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?
            }
            "--weight" => {
                a.weight = v
                    .parse()
                    .map_err(|e: std::num::ParseFloatError| bad(e.to_string()))?
            }
            "--block" => {
                a.block = v
                    .parse()
                    .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?
            }
            "--window" => {
                a.window = v
                    .parse()
                    .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?
            }
            "--check" => {
                a.check = v
                    .parse()
                    .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?
            }
            "--hunger-power" => {
                a.hunger_power = v
                    .parse()
                    .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?
            }
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    Ok(a)
}

fn mind(seed: u64, curiosity: Option<Curiosity>) -> Result<Learner, String> {
    let a = Setting::default().mind(seed);
    match curiosity {
        Some(c) => a.curious(c),
        None => Ok(a),
    }
}

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len().max(1) as f64
}

fn run(a: &Args) -> Result<(), String> {
    let on = Curiosity {
        weight: a.weight,
        block: a.block,
        rule: apprentice::staging::Rule {
            window: a.window,
            check: a.check,
            ..Curiosity::default().rule
        },
        hunger_power: a.hunger_power,
    };
    let cfg = life::bushes;
    let fail = |e: String| e;
    println!(
        "seed  sleeps ref/prog  meals ref/prog  steps in noise block ref/prog  in its twin ref/prog"
    );
    let mut rows: Vec<[f64; 8]> = Vec::new();
    for seed in a.from..a.from + a.seeds {
        let mut row = [0.0; 8];
        let mut blocks = None;
        for (i, arm) in [None, Some(on)].into_iter().enumerate() {
            let mut f = Fixture::new(mind(seed, arm)?, seed, None);
            let seen =
                life::behave(&mut f, cfg(), seed, a.steps).map_err(|e| fail(e.to_string()))?;
            row[i] = f64::from(seen.sleeps);
            row[2 + i] = f64::from(seen.meals);
            if i == 0 {
                blocks = busiest(&f.visits);
            }
        }
        let Some((noise, twin)) = blocks else {
            return Err(format!("seed {seed}: the reference visited too few blocks"));
        };
        for (i, arm) in [None, Some(on)].into_iter().enumerate() {
            let mut f = Fixture::new(mind(seed, arm)?, seed, Some(noise));
            life::behave(&mut f, cfg(), seed, a.steps).map_err(|e| fail(e.to_string()))?;
            row[4 + i] = f64::from(f.visits.get(&noise).copied().unwrap_or(0));
            row[6 + i] = f64::from(f.visits.get(&twin).copied().unwrap_or(0));
        }
        println!(
            "{seed:>4}  {:>5.0}/{:<5.0}  {:>5.0}/{:<5.0}  {:>8.0}/{:<8.0}  {:>8.0}/{:<8.0}",
            row[0], row[1], row[2], row[3], row[4], row[5], row[6], row[7]
        );
        rows.push(row);
    }
    let col = |i: usize| mean(&rows.iter().map(|r| r[i]).collect::<Vec<_>>());
    println!(
        "mean  {:>5.1}/{:<5.1}  {:>5.1}/{:<5.1}  {:>8.1}/{:<8.1}  {:>8.1}/{:<8.1}",
        col(0),
        col(1),
        col(2),
        col(3),
        col(4),
        col(5),
        col(6),
        col(7)
    );
    Ok(())
}

fn main() -> ExitCode {
    match parse().and_then(|a| run(&a)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
