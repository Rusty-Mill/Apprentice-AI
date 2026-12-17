//! Baseline reading in the fire world (card #443, docs/fire): today's
//! apprentice, which does not read warmth yet, lives each seed in the fire
//! world. Prints burns per 1,000 steps (first and last 1,000), the mean
//! distance kept from the nearest fire, and mean energy by night and day.
//! Spent seeds only (default 101..110); nothing here is a verdict.

use std::process::ExitCode;

use apprentice::life::{self, Setting};
use apprentice::memory::Recall;

const USAGE: &str =
    "usage: fire [--world contained|spreading] [--steps N] [--seeds N] [--from SEED]

Spent seeds only: the whole range must lie in 101..=110 (the tuning block).
Anything else, and zero seeds or steps, is refused before any life is lived.";

/// The spent tuning seeds this reading may use (D204, docs/fire).
const SPENT: std::ops::RangeInclusive<u64> = 101..=110;

/// Refuses a request outside the spent block, or empty, before any run.
fn check(from: u64, count: u64, steps: usize) -> Result<(), String> {
    if count == 0 || steps == 0 {
        return Err("seeds and steps must be at least 1".into());
    }
    let last = from.checked_add(count - 1).ok_or("seed range overflows")?;
    if !SPENT.contains(&from) || !SPENT.contains(&last) {
        return Err(format!(
            "seeds {from}..={last} are not all spent ({}..={})",
            SPENT.start(),
            SPENT.end()
        ));
    }
    Ok(())
}

#[derive(Default, Clone, Copy)]
struct Row {
    early_burns: f64,
    late_burns: f64,
    distance: f64,
    night: f64,
    day: f64,
}

fn live(config: apprentice::sim::Config, seed: u64, steps: usize) -> Result<Row, String> {
    let mut mind = Setting::from(Recall::default()).mind(seed);
    let (mut last, mut early, mut late) = (0, 0, 0);
    let (mut dist, mut n) = (0.0_f64, 0.0_f64);
    let (mut night, mut nights, mut day, mut days) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let window = 1_000.min(steps) as u64;
    life::live_watched(&mut mind, config, seed, steps, |_, sim, out, _| {
        let burned = sim.burns() - last;
        last = sim.burns();
        let t = sim.t();
        if t <= window {
            early += burned;
        }
        if t + window > steps as u64 {
            late += burned;
        }
        if let Some(d) = sim
            .fires()
            .iter()
            .map(|&(f, _)| (f.x - sim.pos().x).abs().max((f.y - sim.pos().y).abs()))
            .min()
        {
            dist += f64::from(d);
            n += 1.0;
        }
        // The step just taken was at t - 1.
        let was_night = sim.config().fire.is_some_and(|f| f.is_night(t - 1));
        let e = f64::from(out.energy);
        if was_night {
            night += e;
            nights += 1.0;
        } else {
            day += e;
            days += 1.0;
        }
    })
    .map_err(|e| e.to_string())?;
    let per_k = 1_000.0 / window as f64;
    Ok(Row {
        early_burns: early as f64 * per_k,
        late_burns: late as f64 * per_k,
        distance: dist / n.max(1.0),
        night: night / nights.max(1.0),
        day: day / days.max(1.0),
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut world, mut steps, mut count, mut from) =
        ("contained".to_string(), 4_000_usize, 10_u64, 101_u64);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let Some(value) = it.next() else {
            eprintln!("{flag} needs a value\n{USAGE}");
            return ExitCode::from(2);
        };
        let ok = match flag.as_str() {
            "--world" => {
                world = value.clone();
                true
            }
            "--steps" => value.parse().map(|v| steps = v).is_ok(),
            "--seeds" => value.parse().map(|v| count = v).is_ok(),
            "--from" => value.parse().map(|v| from = v).is_ok(),
            _ => false,
        };
        if !ok {
            eprintln!("bad {flag}: {value}\n{USAGE}");
            return ExitCode::from(2);
        }
    }
    if let Err(e) = check(from, count, steps) {
        eprintln!("fire: {e}\n{USAGE}");
        return ExitCode::from(2);
    }
    let config = match world.as_str() {
        "contained" => life::fire(),
        "spreading" => life::fire_spreading(),
        other => {
            eprintln!("unknown world {other}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    println!("seed,burns_first_1k,burns_last_1k,mean_distance,energy_night,energy_day");
    let mut rows = Vec::new();
    for seed in from..from + count {
        match live(config.clone(), seed, steps) {
            Ok(r) => {
                println!(
                    "{seed},{:.1},{:.1},{:.2},{:.1},{:.1}",
                    r.early_burns, r.late_burns, r.distance, r.night, r.day
                );
                rows.push(r);
            }
            Err(e) => {
                eprintln!("fire: seed {seed}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    let mean = |f: fn(&Row) -> f64| rows.iter().map(f).sum::<f64>() / rows.len().max(1) as f64;
    println!(
        "mean,{:.1},{:.1},{:.2},{:.1},{:.1}",
        mean(|r| r.early_burns),
        mean(|r| r.late_burns),
        mean(|r| r.distance),
        mean(|r| r.night),
        mean(|r| r.day)
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn only_the_spent_block_and_nonempty_runs_pass() {
        assert!(check(101, 10, 4_000).is_ok());
        assert!(check(105, 1, 1).is_ok());
        assert!(check(101, 11, 4_000).is_err(), "runs past 110");
        assert!(check(100, 2, 4_000).is_err(), "starts before 101");
        assert!(check(4_701, 1, 4_000).is_err(), "a fresh seed");
        assert!(check(101, 0, 4_000).is_err(), "no seeds");
        assert!(check(101, 1, 0).is_err(), "no steps");
        assert!(check(u64::MAX, 2, 1).is_err(), "overflow");
    }
}
