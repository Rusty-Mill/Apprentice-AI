//! Brain pieces: which are on by default and which a run has on (card #1988).
//!
//! Only the *instrumented subset*: pieces a [`Setting`] or [`Dials`] can
//! switch. Pieces built outside them (curiosity, `Apprentice::curious`; staging;
//! caregiver and the rest of docs/brain/defaults.md) are not listed, since a
//! run's activity for them cannot be read from its setting; the written audit
//! covers them.
//!
//! Read-only. Each piece is a question asked of a [`Setting`] (and the
//! [`Dials`] a life is born with); the defaults are the same questions asked
//! of `Setting::from(Recall::default())`, so nothing here is typed by hand
//! and a flipped default shows up the next time the view is built
//! (docs/brain/defaults.md is the written audit). Nothing here changes a
//! learner.

use serde::Serialize;

use crate::dials::Dials;
use crate::life::Setting;
use crate::memory::Recall;

/// One brain piece and how a setting reads it.
struct Piece {
    name: &'static str,
    /// The brain module it belongs to (docs/brain § Term to module).
    module: &'static str,
    on: fn(&Setting, &Dials) -> bool,
}

const PIECES: [Piece; 14] = [
    Piece {
        name: "Patterns",
        module: "memory",
        on: |s, _| s.recall.patterns,
    },
    Piece {
        name: "Patterns network",
        module: "memory",
        on: |s, _| s.recall.pattern_net.is_some(),
    },
    Piece {
        name: "Map replay budget",
        module: "memory",
        on: |s, _| s.recall.replay_budget.is_some(),
    },
    Piece {
        name: "Network replay",
        module: "memory",
        on: |s, _| s.recall.net_replay.is_some(),
    },
    Piece {
        name: "Network replay boost",
        module: "memory",
        on: |s, _| s.recall.net_boost.is_some(),
    },
    Piece {
        name: "Fair mix",
        module: "memory",
        on: |s, _| s.recall.fair_mix,
    },
    Piece {
        name: "Active-memory gate",
        module: "memory",
        on: |s, _| s.recall.gate.is_some(),
    },
    Piece {
        name: "Landmarks",
        module: "memory",
        on: |s, _| s.recall.landmarks.is_some(),
    },
    Piece {
        name: "Completion net prior",
        module: "memory",
        on: |s, _| s.recall.completion.is_some(),
    },
    Piece {
        name: "Dreaming",
        module: "memory",
        on: |s, _| s.recall.dream.is_some(),
    },
    Piece {
        name: "Clone learner prior",
        module: "memory",
        on: |s, _| s.recall.clone_prior.is_some(),
    },
    Piece {
        name: "Revisit",
        module: "drives",
        on: |_, d| d.revisit > 0.0,
    },
    Piece {
        name: "Neuromodulator gain",
        module: "drives",
        on: |s, _| s.drives.modulation.is_some(),
    },
    Piece {
        name: "Mushroom",
        module: "mushroom",
        on: |s, _| s.mushroom.is_some(),
    },
];

/// One piece for the pages: its default, and whether this run has it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub name: &'static str,
    pub module: &'static str,
    pub default_on: bool,
    pub active: bool,
}

/// Today's defaults: the setting and dials a plain life starts with.
pub fn defaults() -> (Setting, Dials) {
    (Setting::from(Recall::default()), Dials::default())
}

/// Every piece, its default, and whether `setting` with `dials` has it on.
pub fn rows(setting: &Setting, dials: &Dials) -> Vec<Row> {
    let (base, base_dials) = defaults();
    PIECES
        .iter()
        .map(|p| Row {
            name: p.name,
            module: p.module,
            default_on: (p.on)(&base, &base_dials),
            active: (p.on)(setting, dials),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row<'a>(rows: &'a [Row], name: &str) -> &'a Row {
        rows.iter().find(|r| r.name == name).expect("piece listed")
    }

    #[test]
    fn a_plain_life_has_every_default() {
        let (s, d) = defaults();
        assert!(rows(&s, &d).iter().all(|r| r.default_on == r.active));
    }

    #[test]
    fn defaults_follow_the_code() {
        let (s, d) = defaults();
        let r = rows(&s, &d);
        assert!(row(&r, "Dreaming").default_on);
        assert!(row(&r, "Mushroom").default_on);
        assert!(!row(&r, "Active-memory gate").default_on);
    }

    #[test]
    fn a_switched_piece_shows_as_off_against_its_default() {
        let (s, d) = defaults();
        let s = Setting {
            mushroom: None,
            ..s
        };
        let r = rows(&s, &d);
        assert!(row(&r, "Mushroom").default_on);
        assert!(!row(&r, "Mushroom").active);
    }

    #[test]
    fn revisit_reads_the_dial() {
        let (s, d) = defaults();
        let r = rows(&s, &Dials { revisit: 0.0, ..d });
        assert!(!row(&r, "Revisit").active);
    }
}
