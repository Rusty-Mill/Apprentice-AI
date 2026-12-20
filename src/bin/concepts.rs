//! Concepts: watch categories form over the physics network's hidden
//! activity (card #1187, docs/concepts). Read-only; no verdicts.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use apprentice::concepts::{Settings, Watcher, life};

const USAGE: &str = "\
usage: concepts [--seed N] [--first N] [--new N] [--recruit R] [--cap C]
                [--every N] [--out DIR]

Lives a random body FIRST steps (default 3000) in one world and NEW (1000)
in another on seed N (default 101, a spent seed) while the physics network
learns, and watches concepts form over its hidden activity. Writes
DIR/concepts.json (default runs/concepts), a snapshot every N steps
(default 25), and prints the offline purity and stability.";

type Error = Box<dyn std::error::Error>;

fn flag<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, Error> {
    match args.iter().position(|a| a == name) {
        None => Ok(default),
        Some(i) => args
            .get(i + 1)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("bad value for {name}").into()),
    }
}

fn run(args: &[String]) -> Result<(), Error> {
    let seed = flag(args, "--seed", 101u64)?;
    let (first, new) = (
        flag(args, "--first", 3000usize)?,
        flag(args, "--new", 1000usize)?,
    );
    let s = Settings {
        recruit: flag(args, "--recruit", 2.0)?,
        cap: flag(args, "--cap", 40)?,
    };
    let out: PathBuf = flag(args, "--out", PathBuf::from("runs/concepts"))?;
    let mut w = Watcher::new(s, flag(args, "--every", 25u64)?);
    life(seed, first, new, Some(&mut w))?;
    fs::create_dir_all(&out)?;
    fs::write(
        out.join("concepts.json"),
        serde_json::to_string(&w.snapshots)?,
    )?;
    let end = w.snapshot((first + new) as u64);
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

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("concepts: {e}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
