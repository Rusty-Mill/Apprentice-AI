//! The noise fixture of docs/curiosity (card #444): counts where a mind
//! spends its steps by block of its own frame and, optionally, replaces every
//! sensing inside one block with a random one. Used by bins `curiosity` and
//! `curiosity_judge`; the fixture is never part of `sim::Config`.

use std::collections::HashMap;

use crate::agent::Agent;
use crate::body::{Action, Observation};
use crate::life::Learner;
use crate::rng::Rng;
use crate::sim::Outcome;
use crate::world::{Cell, Pos};

/// Wraps a mind, counts where it spends its steps by block of its own
/// frame, and (the noise fixture) replaces every sensing inside `noise`
/// with a fresh random one.
pub struct Fixture {
    pub mind: Learner,
    rng: Rng,
    noise: Option<Block>,
    pub visits: HashMap<Block, u32>,
}

pub type Block = (i32, i32);

pub const SIDE: i32 = 4;

pub fn block(p: Pos) -> Block {
    (p.x.div_euclid(SIDE), p.y.div_euclid(SIDE))
}

impl Fixture {
    pub fn new(mind: Learner, seed: u64, noise: Option<Block>) -> Self {
        Self {
            mind,
            rng: Rng::new(seed ^ 0x5eed),
            noise,
            visits: HashMap::new(),
        }
    }
}

impl Agent for Fixture {
    fn act(&mut self, obs: &Observation) -> Action {
        let mut seen = *obs;
        for (i, cell) in seen.view.iter_mut().enumerate() {
            let (dx, dy) = Observation::view_delta(i);
            if Some(block(obs.offset.shift(dx, dy))) == self.noise {
                *cell = [Cell::Empty, Cell::Food][self.rng.below(2)];
            }
        }
        *self.visits.entry(block(obs.offset)).or_default() += 1;
        Agent::act(&mut self.mind, &seen)
    }

    fn feel(&mut self, outcome: &Outcome) {
        Agent::feel(&mut self.mind, outcome);
    }
}

/// The two blocks (not the start's) the reference visits most: the first
/// becomes the noise block, the second its mirror.
pub fn busiest(visits: &HashMap<Block, u32>) -> Option<(Block, Block)> {
    let mut v: Vec<_> = visits.iter().filter(|(b, _)| **b != (0, 0)).collect();
    v.sort_by_key(|(b, n)| (std::cmp::Reverse(**n), **b));
    Some((*v.first()?.0, *v.get(1)?.0))
}
