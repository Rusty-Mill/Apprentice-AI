//! Routing: one explicit table of who may send what to whom (docs/routing,
//! docs/brain § 2, D74).
//!
//! Each [`Route`] is one channel the apprentice already uses, named by its
//! sending and receiving [`Region`]. A [`Table`] says which routes carry and
//! which regions are awake; a route carries only when it is listed and both
//! its ends are awake. A route that does not carry delivers nothing: no
//! update downstream, or a neutral value for a read.
//!
//! [`Table::today`] lists every route the apprentice has, all awake, so an
//! apprentice behind it behaves exactly as one without it. Off by default:
//! `Apprentice` carries every route unless given a table.

/// Brain regions, by the names of docs/brain § Term to module. `Body` and
/// `Mentor` are outside the brain: the world's side of the agent port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    Body,
    Mentor,
    Sensory,
    Hippocampus,
    Prefrontal,
    Language,
    Motor,
    Neuromod,
    Caregiver,
    /// The reward-gated fast learner (docs/mushroom, D86).
    Mushroom,
}

/// Every channel between regions in `src/apprentice.rs`, numbered as in
/// docs/routing § Today's routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Route {
    /// 1. The view, into the world model.
    View,
    /// 2. A square's forecast, to learn how fast the world changes.
    ForecastToVolatility,
    /// 3. Energy, read as hunger.
    Hunger,
    /// 4. Surprise, to the broadcast signals.
    Surprise,
    /// 5. Hunger, as the need behind stress.
    Need,
    /// 6. The view, to check what told squares hold.
    ViewToWords,
    /// 7. A mentor's word, remembered against its square.
    Word,
    /// 8. A mentor's word, into the world model.
    WordToModel,
    /// 9. A told square's learned meaning, to the planner.
    Meaning,
    /// 10. Forecasts along each path, to the planner.
    ForecastToPlan,
    /// 11. Learned worths, hunger and novelty, to the planner.
    Values,
    /// 12. The body's needs, to the cry.
    Needs,
    /// 13. Each cry's learned worth and pull, to the planner.
    Cry,
    /// 14. Slept: replay and consolidate.
    Slept,
    /// 15. Fed at a square.
    Fed,
    /// 16. Energy felt after acting, to the worth of what was tried.
    Felt,
    /// 17. Reward (forecast error), to the broadcast signals.
    Reward,
    /// 18. Reward, to credit cries.
    RewardToCry,
    /// 19. A caregiver tended to it.
    Tended,
    /// Route 20: the broadcast signals, as a gain on learning valence
    /// (docs/neuromod-routes, on by default per D82).
    Gain,
    /// Route 21: the broadcast signals, as a gain on learning cry worth.
    GainToCry,
    /// Route 22: the view, to the mushroom (D86).
    ViewToMushroom,
    /// Route 23: reward, to the mushroom.
    RewardToMushroom,
    /// Route 24: the mushroom's approach drive for eating here, to the planner.
    Approach,
    /// Route 25: the waking view and transition, into grounded physics and concepts (D276).
    ViewToConcepts,
    /// Route 26: a speaker's word, into grounded word-concept links or goal trace (D276).
    WordToConcepts,
    /// Route 27: grounded concept-word resonance in view, to orienting (E1, D276).
    ConceptToOrient,
    /// Route 28: believed map squares from memory, into grounded concept imagery (D276).
    MapToConcepts,
    /// Route 29: grounded map-imagery resonance, to the planner (E3, D276).
    ConceptToPlan,
    /// Route 30: grounded foveal concept-word readout, to speech production (E2, D280, D287).
    ConceptToSpeech,
    RewardToLanguage,
}

impl Route {
    /// Every route, in docs/routing order.
    pub const ALL: [Route; 31] = [
        Route::View,
        Route::ForecastToVolatility,
        Route::Hunger,
        Route::Surprise,
        Route::Need,
        Route::ViewToWords,
        Route::Word,
        Route::WordToModel,
        Route::Meaning,
        Route::ForecastToPlan,
        Route::Values,
        Route::Needs,
        Route::Cry,
        Route::Slept,
        Route::Fed,
        Route::Felt,
        Route::Reward,
        Route::RewardToCry,
        Route::Tended,
        Route::Gain,
        Route::GainToCry,
        Route::ViewToMushroom,
        Route::RewardToMushroom,
        Route::Approach,
        Route::ViewToConcepts,
        Route::WordToConcepts,
        Route::ConceptToOrient,
        Route::MapToConcepts,
        Route::ConceptToPlan,
        Route::ConceptToSpeech,
        Route::RewardToLanguage,
    ];

    /// The routes of today's brain (docs/routing § Today's routes): 25 routes.
    /// The gain routes went on by default (D82, D83); the felt-taught mushroom
    /// went on by default (D94, D95); the grounded language and map-imagery
    /// routes (25–29) replaced legacy cell-kind mentor routes (6–9) by default
    /// (D278), while [`Self::LEGACY_MENTOR`] preserves routes 1–24.
    pub const TODAY: [Route; 25] = [
        Route::View,
        Route::ForecastToVolatility,
        Route::Hunger,
        Route::Surprise,
        Route::Need,
        Route::ForecastToPlan,
        Route::Values,
        Route::Needs,
        Route::Cry,
        Route::Slept,
        Route::Fed,
        Route::Felt,
        Route::Reward,
        Route::RewardToCry,
        Route::Tended,
        Route::Gain,
        Route::GainToCry,
        Route::ViewToMushroom,
        Route::RewardToMushroom,
        Route::Approach,
        Route::ViewToConcepts,
        Route::WordToConcepts,
        Route::ConceptToOrient,
        Route::MapToConcepts,
        Route::ConceptToPlan,
    ];

    /// Pre-`D278` 24-route table carrying legacy cell-kind [`crate::mentor::Mentor`]
    /// routes 6–9 (`ViewToWords`, `Word`, `WordToModel`, `Meaning`) and cutting
    /// grounded routes 25–29 (`D278`).
    pub const LEGACY_MENTOR: [Route; 24] = [
        Route::View,
        Route::ForecastToVolatility,
        Route::Hunger,
        Route::Surprise,
        Route::Need,
        Route::ViewToWords,
        Route::Word,
        Route::WordToModel,
        Route::Meaning,
        Route::ForecastToPlan,
        Route::Values,
        Route::Needs,
        Route::Cry,
        Route::Slept,
        Route::Fed,
        Route::Felt,
        Route::Reward,
        Route::RewardToCry,
        Route::Tended,
        Route::Gain,
        Route::GainToCry,
        Route::ViewToMushroom,
        Route::RewardToMushroom,
        Route::Approach,
    ];

    /// Sending and receiving region.
    pub const fn ends(self) -> (Region, Region) {
        use Region::*;
        match self {
            Route::View => (Body, Sensory),
            Route::ForecastToVolatility => (Sensory, Prefrontal),
            Route::Hunger => (Body, Prefrontal),
            Route::Surprise => (Sensory, Neuromod),
            Route::Need => (Prefrontal, Neuromod),
            Route::ViewToWords => (Body, Language),
            Route::Word => (Mentor, Language),
            Route::WordToModel => (Mentor, Sensory),
            Route::Meaning => (Language, Motor),
            Route::ForecastToPlan => (Sensory, Motor),
            Route::Values => (Prefrontal, Motor),
            Route::Needs => (Body, Caregiver),
            Route::Cry => (Caregiver, Motor),
            Route::Slept => (Body, Hippocampus),
            Route::Fed => (Body, Sensory),
            Route::Felt => (Body, Prefrontal),
            Route::Reward => (Prefrontal, Neuromod),
            Route::RewardToCry => (Prefrontal, Caregiver),
            Route::Tended => (Body, Neuromod),
            Route::Gain => (Neuromod, Prefrontal),
            Route::GainToCry => (Neuromod, Caregiver),
            Route::ViewToMushroom => (Body, Mushroom),
            Route::RewardToMushroom => (Neuromod, Mushroom),
            Route::Approach => (Mushroom, Motor),
            Route::ViewToConcepts => (Body, Language),
            Route::WordToConcepts => (Mentor, Language),
            Route::ConceptToOrient => (Language, Motor),
            Route::MapToConcepts => (Hippocampus, Language),
            Route::ConceptToPlan => (Language, Motor),
            Route::RewardToLanguage => (Prefrontal, Language),
            Route::ConceptToSpeech => (Language, Motor),
        }
    }

    const fn bit(self) -> u32 {
        1 << self as u32
    }
}

impl Region {
    const fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// Which routes carry and which regions are awake. Small and `Copy`: two
/// bit sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Table {
    routes: u32,
    awake: u16,
}

const fn mask_of<const N: usize>(list: &[Route; N]) -> u32 {
    let mut m = 0u32;
    let mut i = 0;
    while i < N {
        m |= list[i].bit();
        i += 1;
    }
    m
}

const TODAY_MASK: u32 = mask_of(&Route::TODAY);
const LEGACY_MENTOR_MASK: u32 = mask_of(&Route::LEGACY_MENTOR);

impl Table {
    pub const fn tasks() -> Self {
        Self::today().with(Route::RewardToLanguage)
    }
    pub const fn conversing() -> Self {
        Self::speaking().with(Route::RewardToLanguage)
    }

    /// Every route of today's apprentice (25 routes, grounded language and
    /// map imagery on, legacy cell-kind mentor routes 6–9 off, D278), every
    /// region awake: behaves exactly as no table.
    pub const fn today() -> Self {
        Self {
            routes: TODAY_MASK,
            awake: u16::MAX,
        }
    }

    /// Grounded language and map-imagery table (`D276`, now equal to
    /// [`Self::today`] under `D278`).
    pub const fn grounded() -> Self {
        Self::today()
    }

    /// Grounded language, map imagery, and E2 speech production (`D280`, `D287`).
    pub const fn speaking() -> Self {
        Self {
            routes: TODAY_MASK | Route::ConceptToSpeech.bit(),
            awake: u16::MAX,
        }
    }

    /// Explicit 24-route table for legacy cell-kind [`crate::mentor::Mentor`]
    /// experiments (`1..=24`, carrying routes 6–9 and cutting grounded routes
    /// 25–29, `D278`).
    pub const fn legacy_mentor() -> Self {
        Self {
            routes: LEGACY_MENTOR_MASK,
            awake: u16::MAX,
        }
    }

    /// The same table with `route`.
    pub const fn with(self, route: Route) -> Self {
        Self {
            routes: self.routes | route.bit(),
            ..self
        }
    }

    /// The same table without `route`.
    pub fn without(self, route: Route) -> Self {
        Self {
            routes: self.routes & !route.bit(),
            ..self
        }
    }

    /// The same table with `region` asleep: no route to or from it carries.
    pub fn asleep(self, region: Region) -> Self {
        Self {
            awake: self.awake & !region.bit(),
            ..self
        }
    }

    /// Whether `region` is awake.
    pub fn is_awake(&self, region: Region) -> bool {
        self.awake & region.bit() != 0
    }

    /// Whether `route` carries: listed, and both its ends awake.
    pub fn carries(&self, route: Route) -> bool {
        let (from, to) = route.ends();
        self.routes & route.bit() != 0 && self.is_awake(from) && self.is_awake(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_carries_todays_routes_only() {
        let t = Table::today();
        for r in Route::ALL {
            assert_eq!(t.carries(r), Route::TODAY.contains(&r), "{r:?}");
        }
        assert!(t.carries(Route::Approach));
        assert!(!t.without(Route::Approach).carries(Route::Approach));
        let cut = t.without(Route::Gain);
        assert!(!cut.carries(Route::Gain));
        assert!(cut.with(Route::Gain).carries(Route::Gain));
    }

    #[test]
    fn a_removed_route_stops_alone() {
        let t = Table::today().without(Route::Fed);
        for r in Route::TODAY {
            assert_eq!(t.carries(r), r != Route::Fed, "{r:?}");
        }
    }

    #[test]
    fn a_sleeping_region_neither_sends_nor_receives() {
        let t = Table::today().asleep(Region::Neuromod);
        for r in Route::TODAY {
            let (from, to) = r.ends();
            let touches = from == Region::Neuromod || to == Region::Neuromod;
            assert_eq!(t.carries(r), !touches, "{r:?}");
        }
        assert!(!t.carries(Route::Surprise));
        assert!(t.carries(Route::View));
    }

    #[test]
    fn route_bits_are_distinct() {
        let all = Route::ALL.iter().fold(0u32, |m, r| {
            assert_eq!(m & r.bit(), 0, "{r:?}");
            m | r.bit()
        });
        assert_eq!(all.count_ones(), 31);
        assert!(!Table::today().carries(Route::ConceptToSpeech));
        assert!(!Table::legacy_mentor().carries(Route::ConceptToSpeech));
        assert!(Table::speaking().carries(Route::ConceptToSpeech));
        assert!(
            !Table::speaking()
                .asleep(Region::Language)
                .carries(Route::ConceptToSpeech)
        );
        assert!(
            !Table::speaking()
                .asleep(Region::Motor)
                .carries(Route::ConceptToSpeech)
        );
    }

    #[test]
    fn today_is_grounded_while_legacy_mentor_preserves_routes_six_to_nine() {
        let today = Table::today();
        assert_eq!(today, Table::grounded());
        for r in [
            Route::ViewToWords,
            Route::Word,
            Route::WordToModel,
            Route::Meaning,
        ] {
            assert!(
                !today.carries(r),
                "legacy {r:?} must be off in Table::today() (D278)"
            );
        }
        for r in [
            Route::ViewToConcepts,
            Route::WordToConcepts,
            Route::ConceptToOrient,
            Route::MapToConcepts,
            Route::ConceptToPlan,
        ] {
            assert!(
                today.carries(r),
                "{r:?} must carry in Table::today() (D278)"
            );
        }

        let legacy = Table::legacy_mentor();
        for r in Route::ALL {
            assert_eq!(
                legacy.carries(r),
                Route::LEGACY_MENTOR.contains(&r),
                "{r:?}"
            );
        }
        let lang_asleep = today.asleep(Region::Language);
        for r in [
            Route::ViewToConcepts,
            Route::WordToConcepts,
            Route::ConceptToOrient,
            Route::MapToConcepts,
            Route::ConceptToPlan,
        ] {
            assert!(
                !lang_asleep.carries(r),
                "{r:?} must stop when Language sleeps"
            );
        }
        let hippo_asleep = today.asleep(Region::Hippocampus);
        assert!(!hippo_asleep.carries(Route::MapToConcepts));
        assert!(hippo_asleep.carries(Route::ViewToConcepts));
        assert!(hippo_asleep.carries(Route::ConceptToOrient));
        assert!(hippo_asleep.carries(Route::ConceptToPlan));
    }
}
