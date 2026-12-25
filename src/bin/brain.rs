//! 3D brain: which apprentice modules are awake, on a human brain.
//!
//! Reads the three CSVs that `staging --out DIR` writes and
//! embeds them with the region meshes (`brain.json`, made by
//! `tools/brain_mesh.py` from the Allen Human Reference Atlas 3D, CC BY 4.0)
//! into one self-contained page.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
usage: brain [--dir DIR] [--out FILE] [--growth FILE]

Reads DIR/wakes.csv, readings.csv and flats.csv (default runs/staging) and
writes a self-contained page to FILE (default runs/brain.html). The page
lists each brain piece with its default. With --growth FILE (a growth.json),
it also marks the pieces the first run had on at birth (a separate source
from the staging lives); without, it shows the defaults only.";

const TEMPLATE: &str = include_str!("brain.html");
const MESH: &str = include_str!("brain.json");

type Error = Box<dyn std::error::Error>;

/// A JSON string literal; `<` is escaped so no text can close the script tag.
fn literal(text: &str) -> Result<String, Error> {
    Ok(serde_json::to_string(text)?.replace('<', "\\u003c"))
}

/// One piece as the page reads it: today's default, and whether the growth
/// run had it on at birth (`None`: no evidence).
#[derive(serde::Serialize)]
struct Piece {
    name: &'static str,
    module: &'static str,
    default_on: bool,
    active: Option<bool>,
}

/// Today's pieces (the default side is always recomputed here, never read
/// from a log) with the growth log's first run's initial activity joined by
/// piece name. A piece the log lacks, or gives no boolean for, stays unknown.
fn join(log: Option<&serde_json::Value>) -> Vec<Piece> {
    let (setting, dials) = apprentice::pieces::defaults();
    let recorded = |name: &str| {
        log?.pointer("/runs/0/pieces")?
            .as_array()?
            .iter()
            .find(|r| r["name"] == name)?["active"]
            .as_bool()
    };
    apprentice::pieces::rows(&setting, &dials)
        .into_iter()
        .map(|r| Piece {
            name: r.name,
            module: r.module,
            default_on: r.default_on,
            active: recorded(r.name),
        })
        .collect()
}

/// The pieces as JSON, with where the activity comes from: the growth run's
/// name and seed, a separate source from the staging lives (their CSVs carry
/// no setting), or none.
fn pieces(growth: Option<&Path>) -> Result<String, Error> {
    let log = match growth {
        Some(path) => Some(
            serde_json::from_str::<serde_json::Value>(&fs::read_to_string(path)?)
                .map_err(|e| format!("{}: {e}", path.display()))?,
        ),
        None => None,
    };
    let source = log.as_ref().map(|l| {
        format!(
            "growth run \"{}\", seed {}",
            l.pointer("/runs/0/name")
                .and_then(|n| n.as_str())
                .unwrap_or("?"),
            l.pointer("/runs/0/growth/seed")
                .map_or("?".into(), |n| n.to_string()),
        )
    });
    Ok(serde_json::to_string(&serde_json::json!({
        "source": source,
        "rows": join(log.as_ref()),
    }))?)
}

fn page(dir: &Path, growth: Option<&Path>) -> Result<String, Error> {
    let read = |name: &str| {
        fs::read_to_string(dir.join(name)).map_err(|e| format!("{}: {e}", dir.join(name).display()))
    };
    let csv = format!(
        "{{wakes:{},readings:{},flats:{},pieces:{}}}",
        literal(&read("wakes.csv")?)?,
        literal(&read("readings.csv")?)?,
        literal(&read("flats.csv")?)?,
        pieces(growth)?.replace('<', "\\u003c"),
    );
    Ok(TEMPLATE
        .replacen("/*MESH*/null", MESH, 1)
        .replacen("/*CSV*/null", &csv, 1))
}

fn run() -> Result<(), Error> {
    let mut dir = PathBuf::from("runs/staging");
    let mut out = PathBuf::from("runs/brain.html");
    let mut growth = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--dir" => dir = PathBuf::from(value()?),
            "--out" => out = PathBuf::from(value()?),
            "--growth" => growth = Some(PathBuf::from(value()?)),
            _ => return Err(format!("unknown flag {flag}\n{USAGE}").into()),
        }
    }
    let html = page(&dir, growth.as_deref())?;
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&out, html)?;
    println!("wrote {}", out.display());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn without_a_log_activity_is_unknown() {
        assert!(join(None).iter().all(|p| p.active.is_none()));
    }

    #[test]
    fn rows_join_by_name_and_old_defaults_are_ignored() {
        // Reordered, one missing, one without a boolean, one stale default.
        let log = json!({"runs": [{"pieces": [
            {"name": "Mushroom", "active": false, "default_on": false},
            {"name": "Dreaming", "active": "yes"},
        ]}]});
        let rows = join(Some(&log));
        let get = |n: &str| rows.iter().find(|p| p.name == n).unwrap();
        assert_eq!(get("Mushroom").active, Some(false));
        assert!(get("Mushroom").default_on);
        assert_eq!(get("Dreaming").active, None);
        assert_eq!(get("Fair mix").active, None);
    }
}
