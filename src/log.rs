//! Optional, structured, in-memory event logging — the **diagnostic seam**.
//!
//! Companion to [`crate::snapshot`] (the read-only *presentation* seam): where a
//! [`crate::snapshot::Snapshot`] answers "what does the board look like right
//! now," a [`SimLog`] answers "what happened, and why." It exists to let a
//! human (or the Monte-Carlo harness) **interrogate** a run after the fact —
//! e.g. *"why did this center sit idle for 600 years at `reinvest_bias =
//! 1.0`?"* — without reaching into engine internals.
//!
//! Design constraints carried over from the rest of the crate: **zero external
//! dependencies** (no `log`/`tracing` crates — this is a small bespoke
//! facility) and **WASM-portable** (no wall-clock timestamps; every record is
//! stamped with the deterministic sim-years clock, and records are plain owned
//! `Copy` data the host pulls and prints/renders however it likes — there is no
//! assumption of a stdout).
//!
//! **Off by default, and free when off.** Every category in [`LogFilter`]
//! starts disabled, so a fresh [`SimLog`] records nothing. [`SimLog::push`]
//! checks the filter and drops the record (no allocation — every [`LogEvent`]
//! variant is `Copy`) when its category isn't enabled, so a Monte-Carlo sweep
//! across thousands of seeds pays only a branch per event for a facility it
//! isn't using. Logging is pure side-channel bookkeeping: it cannot perturb the
//! deterministic float arithmetic the rest of the engine depends on (see
//! `sim::tests::logging_does_not_affect_outcomes`).

use core::fmt;

use crate::autopilot::BuildOrder;
use crate::galaxy::PlanetId;
use crate::math::Vec3;
use crate::sim::{Entity, HullType, Role};
use crate::units::BandTier;

/// Which subsystem a record came from. Independently toggleable in a
/// [`LogFilter`] so an interrogation can focus on just the part in question
/// (e.g. `Production` alone, to chase a starved-economy question) without
/// paying for — or wading through — the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LogCategory {
    /// Deepen/colonize/mine decisions and the funding behind them
    /// (autopilot-doc §§4–6) — `ProductionDecision`, `BuildApplied`.
    Production,
    /// In-ground density extraction, depletion, and freighter cargo transfer
    /// (sim mineral economy) — `MineralsExtracted`, `MiningExhausted`,
    /// `FreighterTransfer`.
    Mining,
    /// Vehicle lifecycle: spawn, arrival, parking, colony-recycling — the
    /// "vehicles persist; post-arrival behavior varies by role" contract.
    Vehicles,
    /// Per-cycle population growth toward `K`.
    Population,
    /// Survey scan reports reaching an empire's knowledge (light-lagged).
    Scanning,
    /// Round barriers and the cards played at them (the protocol clock).
    Cards,
    /// Fire on the main loop (`Hyades_warfare_tree.md` §8.19, T-133): an
    /// encounter beginning, a hull wrecked, a course changed under fire or its
    /// news — `EncounterBegan`, `HullWrecked`, `CourseChanged`.
    Combat,
}

impl LogCategory {
    pub const ALL: [LogCategory; 7] = [
        LogCategory::Production,
        LogCategory::Mining,
        LogCategory::Vehicles,
        LogCategory::Population,
        LogCategory::Scanning,
        LogCategory::Cards,
        LogCategory::Combat,
    ];
}

/// Which categories [`SimLog`] is collecting. Defaults to **nothing enabled**
/// — the engine stays silent unless asked to talk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LogFilter {
    production: bool,
    mining: bool,
    vehicles: bool,
    population: bool,
    scanning: bool,
    cards: bool,
    combat: bool,
}

impl LogFilter {
    /// Nothing enabled. Equivalent to `LogFilter::default()`; spelled out for
    /// readability at call sites (`sim.set_log_filter(LogFilter::none())`).
    pub fn none() -> Self {
        Self::default()
    }

    /// Every category enabled — full interrogation, highest overhead. Good for
    /// a single re-run of one seed; not meant for a Monte-Carlo sweep.
    pub fn all() -> Self {
        LogFilter {
            production: true,
            mining: true,
            vehicles: true,
            population: true,
            scanning: true,
            cards: true,
            combat: true,
        }
    }

    /// Builder-style: `LogFilter::none().with(LogCategory::Production)`.
    pub fn with(mut self, cat: LogCategory) -> Self {
        self.set(cat, true);
        self
    }

    pub fn set(&mut self, cat: LogCategory, on: bool) {
        match cat {
            LogCategory::Production => self.production = on,
            LogCategory::Mining => self.mining = on,
            LogCategory::Vehicles => self.vehicles = on,
            LogCategory::Population => self.population = on,
            LogCategory::Scanning => self.scanning = on,
            LogCategory::Cards => self.cards = on,
            LogCategory::Combat => self.combat = on,
        }
    }

    #[inline]
    pub fn enabled(&self, cat: LogCategory) -> bool {
        match cat {
            LogCategory::Production => self.production,
            LogCategory::Mining => self.mining,
            LogCategory::Vehicles => self.vehicles,
            LogCategory::Population => self.population,
            LogCategory::Scanning => self.scanning,
            LogCategory::Cards => self.cards,
            LogCategory::Combat => self.combat,
        }
    }

    #[inline]
    pub fn any(&self) -> bool {
        self.production || self.mining || self.vehicles || self.population || self.scanning || self.combat
    }
}

/// One leg of a freighter's center↔outpost shuttle (sim §economy).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreighterLeg {
    /// Loaded cargo from an outpost's stockpile.
    Loaded,
    /// Deposited cargo into a center's stockpile.
    Deposited,
}

/// A structured fact about one instant of the simulation. Every field is
/// `Copy`; the boundary deliberately mirrors the inputs/outputs of the
/// [`crate::autopilot::Autopilot`] trait rather than reaching into its private
/// scoring — logging observes decisions, it doesn't second-guess them.
#[derive(Clone, Copy, Debug)]
pub enum LogEvent {
    /// A production center weighed deepen/colonize/mine this cycle. Carries the
    /// full [`crate::autopilot::ProductionContext`]-shaped state so "why did it
    /// choose `Idle`" is answerable directly from the record (e.g.
    /// `stockpile < infra_cost` ⇒ saving toward an upgrade it can't afford yet).
    ProductionDecision {
        player: u32,
        center: PlanetId,
        pop_level: BandTier,
        infra: f64,
        k_potential: f64,
        stockpile: f64,
        infra_cost: f64,
        colonizer_cost: f64,
        mining_pair_cost: f64,
        mineral_pressure: f64,
        candidates_seen: u32,
        /// **The decision's own per-color affordability test** (T-73), not a
        /// total it can be reconstructed from.
        ///
        /// A works bill is payable in *named colors*, and the galaxy's supply
        /// is single-colored (mean dominant-color share 0.789, 38% of sources
        /// ≥95% one color), so "could this center afford the whole Band" and "did
        /// this center hold enough ore" are different questions with different
        /// answers. Reconstructing the first from `stockpile` and `infra_cost`
        /// counts a color-short center as having *chosen* not to deepen, which
        /// is the opposite of what happened — so the predicate is logged rather
        /// than inferred.
        can_afford_infra: bool,
        chosen: BuildOrder,
    },
    /// A chosen build was funded and applied this cycle. `refined_paid` is the
    /// part of `cost` paid in supers and apex, kt.
    BuildApplied {
        player: u32,
        center: PlanetId,
        order: BuildOrder,
        cost: f64,
        refined_paid: f64,
        stockpile_after: f64,
    },
    /// **A center synthesized a refined material** (galaxy §4.2): `made`
    /// kilotonnes of `material` out of `used` kilotonnes of its precursors, the
    /// difference left at the center as slag (R-O59).
    Synthesized { player: u32, center: PlanetId, material: crate::resources::Material, made: f64, used: f64 },

    /// In-ground density was mined into a stockpile (a center's local take, or
    /// an outpost's periodic [`crate::sim`] mining tick).
    MineralsExtracted { player: u32, planet: PlanetId, amount: f64, density_after: f64 },
    /// A body's density crossed the floor; mining there has stopped for good.
    MiningExhausted { planet: PlanetId },
    /// A freighter loaded at an outpost or deposited at a center.
    /// `refined` is the part of `amount` in supers and apex, kt.
    FreighterTransfer { player: u32, vehicle: Entity, leg: FreighterLeg, amount: f64, refined: f64, at: PlanetId },

    /// A vehicle was built and launched toward a target.
    ///
    /// `settlers` and `endowment` are the two halves of a Colonizer's hold in
    /// kilotons, both zero for every other role. They are here because since
    /// R-O74 a hold is *loaded out of the origin* and R-IND12 decides how much
    /// per destination, so "what did this ship actually carry" stopped being
    /// derivable from the hull — and that split is the only way to tell which of
    /// the three caps was binding (hull, destination, or origin) without
    /// reaching into engine internals. `examples/endowment` reads it.
    /// **A hull generated with the galaxy** (T-131 beds): which seat, which
    /// Design and which role, so a bed can tell its fleet from what the seat's
    /// economy builds.
    FleetGenerated { player: u32, vehicle: Entity, hull: HullType, class: crate::sim::Class, role: Role },
    VehicleSpawned {
        player: u32,
        vehicle: Entity,
        role: Role,
        /// **The hull it was built on** (T-116). Carried because `role` and
        /// `hull` are not recoverable from each other in either direction: a
        /// Medium Systems hull is a colonizer *or* a freighter, and a colony
        /// ship rides a Medium, a General or — under the Warfare card's Design
        /// write — a General Contact hull. Counting colony ships off
        /// `BuildApplied`'s hull alone silently counts freight.
        hull: HullType,
        from: Vec3,
        to: PlanetId,
        settlers: f64,
        endowment: f64,
    },
    /// A vehicle reached its destination and is holding station / idle there —
    /// the resting state for every non-contact role (autopilot-doc post-arrival
    /// behavior: systems vehicles return, offensive units hold station).
    VehicleParked { player: u32, vehicle: Entity, role: Role, at: PlanetId },
    /// A contact (survey) unit reached a target and either continues scouting
    /// (`next = Some`) or has run out of reachable, unscanned worlds (`next =
    /// None`) and holds. Contact units never despawn; this is the same entity
    /// re-tasked, not a respawn.
    ContactArrived { player: u32, vehicle: Entity, planet: PlanetId, next: Option<PlanetId> },
    /// A colony vehicle founded a colony and was **recycled into its level-1
    /// infrastructure** — it does not return, scrap, or persist as a ship.
    ///
    /// `infra` is the founding stock in kilotons, *after* every term that can
    /// set it: the recycled hull, the share of the hold erected on arrival, and
    /// the floor whole Band. It is logged because zero there is an absorbing state
    /// rather than a small number (`Hyades_warfare_tree.md` §8.7), so the
    /// distribution of this one figure is what says whether a Doctrine write
    /// aimed at it is doing anything — and reconstructing it from the hull type
    /// would miss the other two terms.
    ColonyFounded { player: u32, vehicle: Entity, planet: PlanetId, infra: f64 },
    /// **A picket left station to head off a colony ship** (T-115).
    ///
    /// `margin` is how many years it expects to be on the ground before the
    /// colony ship arrives — the slack the race is won by, which is the number
    /// that says whether the mechanic is firing comfortably or on a knife edge.
    /// Logged because the objective cannot distinguish an interception that
    /// never happened from one that happened and did not matter.
    PicketIntercept { player: u32, vehicle: Entity, target: PlanetId, margin: f64 },
    /// A colony vehicle arrived at a target someone else had already claimed
    /// (race under light-lag); it turns back rather than founding.
    ColonyContested { player: u32, vehicle: Entity, planet: PlanetId },
    /// An exhausted Scout reached a friendly colony and scrapped — confirmed
    /// only for this case (`Hyades_vehicle_roles.md` §4.1/§4.6); recovers
    /// some mineral value into the colony it scrapped at.
    VehicleScrapped { player: u32, vehicle: Entity, at: PlanetId, recovered: f64 },

    /// A planet's population advanced one production cycle's logistic step.
    ///
    /// `population` is **kilotons of people** and `k` is the ceiling as a Band
    /// — the two units the pair genuinely are since T-64, rather than two
    /// readings of one ladder. The logistic runs on the mass; `k` is a
    /// classification, and reading it as a whole Band is what makes it comparable to
    /// habitability and infrastructure.
    PopulationStep { planet: PlanetId, population: f64, k: f64 },

    /// A scan result reached an empire's knowledge base (light-delayed from the
    /// contact unit's actual arrival at the world).
    ScanReceived { player: u32, planet: PlanetId },
    /// A card resolved at a round barrier. `card` is the [`crate::cards::CardId`]
    /// index; `round` is the protocol clock, not the sim clock; `target` is the
    /// seat the card names, `None` for a card with no target. The text is the
    /// one sentence presentation S3 asks for: player, card, target, with
    /// rounds counted from 1.
    CardPlayed { player: u32, card: u16, round: u32, target: Option<u32> },

    /// **A hull came within a shooter's fire distance** (T-133, warfare
    /// §8.19.7): the shooter's discharges begin. Logged once per pair entering
    /// reach, so its count is the number of encounters — nothing is held in
    /// place by it, and it says nothing yet about damage.
    EncounterBegan { shooter_seat: u32, target_seat: u32, shooter: Entity, target: Entity },
    /// **A hull reached its wreck point** (T-133, §8.19.5) and is slag.
    /// `player` owns the wreck, `by` is the seat that fired the last discharge,
    /// `damage` the energy it had absorbed in kJ and `slag` the mass it became
    /// in kt — hull, cargo and anyone aboard (design law #11).
    HullWrecked { player: u32, vehicle: Entity, role: Role, by: u32, damage: f64, slag: f64 },
    /// **A hull changed course under a threat or under fire** (T-133, §8.19.7):
    /// the fleet decision a belief event raised. `to` is the new destination.
    CourseChanged { player: u32, vehicle: Entity, role: Role, reason: CourseReason, to: PlanetId },
    /// **A missile round reached the end of its flight** (T-139). `player`
    /// fired it from `vehicle` at a `target_seat` hull; `outcome` says whether
    /// it hit, was shot down by point defense, or missed.
    MissileResolved { player: u32, vehicle: Entity, target: Entity, target_seat: u32, outcome: MissileOutcome },
}

/// **How a missile round's flight ended** (T-139).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissileOutcome {
    /// It delivered its warhead.
    Hit,
    /// A beam within point-defense range of the target destroyed it.
    Intercepted,
    /// The target was gone, or past the round's powered reach.
    Missed,
}

/// **Why a hull changed course** (T-133).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CourseReason {
    /// A colony ship that believes it would be wrecked before founding seeks a
    /// new destination.
    Retarget,
    /// Past its structure, off a post it cannot hold under fire, or breaking
    /// off on believed kinematics — it heads home.
    Withdraw,
    /// A picket leaves its post for a pitched battle whose light has reached
    /// it (T-134 stage 2); `to` is the battle's world.
    Sortie,
}

impl LogEvent {
    /// The category this variant belongs to (used by `SimLog::push`).
    pub fn category(&self) -> LogCategory {
        use LogEvent::*;
        match self {
            ProductionDecision { .. } | BuildApplied { .. } | Synthesized { .. } => LogCategory::Production,
            PicketIntercept { .. } => LogCategory::Combat,
            MineralsExtracted { .. } | MiningExhausted { .. } | FreighterTransfer { .. } => LogCategory::Mining,
            FleetGenerated { .. }
            | VehicleSpawned { .. }
            | VehicleParked { .. }
            | ContactArrived { .. }
            | ColonyFounded { .. }
            | ColonyContested { .. }
            | VehicleScrapped { .. } => LogCategory::Vehicles,
            PopulationStep { .. } => LogCategory::Population,
            ScanReceived { .. } => LogCategory::Scanning,
            CardPlayed { .. } => LogCategory::Cards,
            EncounterBegan { .. } | HullWrecked { .. } | CourseChanged { .. } | MissileResolved { .. } => {
                LogCategory::Combat
            }
        }
    }

    /// The player this record is about, if any (players are 0-indexed seats).
    pub fn player(&self) -> Option<u32> {
        use LogEvent::*;
        match *self {
            ProductionDecision { player, .. }
            | PicketIntercept { player, .. }
            | BuildApplied { player, .. }
            | Synthesized { player, .. }
            | FreighterTransfer { player, .. }
            | FleetGenerated { player, .. }
            | VehicleSpawned { player, .. }
            | VehicleParked { player, .. }
            | ContactArrived { player, .. }
            | ColonyFounded { player, .. }
            | ColonyContested { player, .. }
            | VehicleScrapped { player, .. }
            | ScanReceived { player, .. }
            | HullWrecked { player, .. }
            | CourseChanged { player, .. }
            | MissileResolved { player, .. }
            | CardPlayed { player, .. } => Some(player),
            // An encounter is about two seats, so it belongs to neither.
            MineralsExtracted { player, .. } => Some(player),
            MiningExhausted { .. } | PopulationStep { .. } | EncounterBegan { .. } => None,
        }
    }

    /// The planet this record is principally about, if any.
    pub fn planet(&self) -> Option<PlanetId> {
        use LogEvent::*;
        match *self {
            ProductionDecision { center, .. } | BuildApplied { center, .. } | Synthesized { center, .. } => {
                Some(center)
            }
            MineralsExtracted { planet, .. }
            | MiningExhausted { planet, .. }
            | PopulationStep { planet, .. }
            | ScanReceived { planet, .. } => Some(planet),
            FreighterTransfer { at, .. } | VehicleParked { at, .. } | VehicleScrapped { at, .. } => Some(at),
            CourseChanged { to, .. } => Some(to),
            EncounterBegan { .. } | HullWrecked { .. } | MissileResolved { .. } => None,
            PicketIntercept { target, .. } => Some(target),
            VehicleSpawned { to, .. } => Some(to),
            FleetGenerated { .. } => None,
            ContactArrived { planet, .. } => Some(planet),
            ColonyFounded { planet, .. } | ColonyContested { planet, .. } => Some(planet),
            CardPlayed { .. } => None,
        }
    }

    /// The vehicle entity this record is about, if any. Combine with
    /// [`crate::sim::Simulation::position_at`] to recover its exact trajectory.
    pub fn vehicle(&self) -> Option<Entity> {
        use LogEvent::*;
        match *self {
            FreighterTransfer { vehicle, .. }
            | PicketIntercept { vehicle, .. }
            | FleetGenerated { vehicle, .. }
            | VehicleSpawned { vehicle, .. }
            | VehicleParked { vehicle, .. }
            | ContactArrived { vehicle, .. }
            | ColonyFounded { vehicle, .. }
            | ColonyContested { vehicle, .. }
            | HullWrecked { vehicle, .. }
            | CourseChanged { vehicle, .. }
            | EncounterBegan { target: vehicle, .. }
            | MissileResolved { vehicle, .. }
            | VehicleScrapped { vehicle, .. } => Some(vehicle),
            _ => None,
        }
    }
}

impl fmt::Display for LogEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use LogEvent::*;
        match self {
            ProductionDecision {
                player,
                center,
                pop_level,
                infra,
                k_potential,
                stockpile,
                infra_cost,
                colonizer_cost,
                mining_pair_cost,
                mineral_pressure,
                candidates_seen,
                can_afford_infra,
                chosen,
            } => write!(
                f,
                "P{player} planet#{} production: pop_lvl={pop_level} infra={infra:.2}/{k_potential:.2} \
                 stock={stockpile:.2} (infra_cost={infra_cost:.2} payable={can_afford_infra} \
                 colonizer={colonizer_cost:.2} mining_pair={mining_pair_cost:.2}) \
                 pressure={mineral_pressure:.2} candidates={candidates_seen} -> {chosen:?}",
                center.0
            ),
            BuildApplied { player, center, order, cost, refined_paid, stockpile_after } => write!(
                f,
                "P{player} planet#{} built {order:?} (cost={cost:.2}, {refined_paid:.2} in refined, stockpile now {stockpile_after:.2})",
                center.0
            ),
            Synthesized { player, center, material, made, used } => write!(
                f,
                "P{player} planet#{} synthesized {made:.3} {material:?} from {used:.3} (slag {:.3})",
                center.0,
                used - made
            ),
            MineralsExtracted { player, planet, amount, density_after } => {
                write!(f, "P{player} planet#{} mined {amount:.3} (density now {density_after:.3})", planet.0)
            }
            MiningExhausted { planet } => write!(f, "planet#{} mined out", planet.0),
            FreighterTransfer { player, leg, amount, at, .. } => {
                let verb = match leg {
                    FreighterLeg::Loaded => "loaded",
                    FreighterLeg::Deposited => "deposited",
                };
                write!(f, "P{player} freighter {verb} {amount:.2} at planet#{}", at.0)
            }
            FleetGenerated { player, hull, class, role, .. } => {
                write!(f, "P{player} generated {role:?} {class:?} on {hull:?}")
            }
            VehicleSpawned { player, role, to, .. } => {
                write!(f, "P{player} launched {role:?} -> planet#{}", to.0)
            }
            VehicleParked { player, role, at, .. } => {
                write!(f, "P{player} {role:?} holding station at planet#{}", at.0)
            }
            ContactArrived { player, planet, next, .. } => match next {
                Some(n) => write!(f, "P{player} scout reached planet#{} -> on to planet#{}", planet.0, n.0),
                None => write!(f, "P{player} scout reached planet#{} -> no targets left, holding", planet.0),
            },
            PicketIntercept { player, target, margin, .. } => {
                write!(f, "P{player} picket breaks for planet#{} ({margin:.2} yr ahead)", target.0)
            }
            ColonyFounded { player, planet, infra, .. } => {
                write!(f, "P{player} founded colony at planet#{} (founding stock {infra:.6} kt)", planet.0)
            }
            ColonyContested { player, planet, .. } => {
                write!(f, "P{player} colony ship found planet#{} already claimed, turning back", planet.0)
            }
            VehicleScrapped { player, at, recovered, .. } => {
                write!(f, "P{player} scrapped a Scout at planet#{} (+{recovered:.2} minerals)", at.0)
            }
            PopulationStep { planet, population, k } => {
                write!(f, "planet#{} population {population:.3} (K={k:.2})", planet.0)
            }
            ScanReceived { player, planet } => write!(f, "P{player} scan of planet#{} received", planet.0),
            CardPlayed { player, card, round, target } => {
                match crate::cards::card(crate::cards::CardId(*card)) {
                    Some(c) => write!(f, "P{player} played {:?} {:?} (card {card})", c.tree, c.slant)?,
                    None => write!(f, "P{player} played card {card}")?,
                }
                // Rounds are counted from 1 in text, as the viewer shows them.
                match *target {
                    Some(t) => write!(f, " on P{t}, round {}", round + 1),
                    None => write!(f, ", no target, round {}", round + 1),
                }
            }
            EncounterBegan { shooter_seat, target_seat, .. } => {
                write!(f, "P{shooter_seat} opens fire on a P{target_seat} hull")
            }
            HullWrecked { player, role, by, damage, slag, .. } => {
                write!(f, "P{player} {role:?} wrecked by P{by} ({damage:.3e} kJ absorbed, {slag:.4} kt slag)")
            }
            CourseChanged { player, role, reason, to, .. } => {
                write!(f, "P{player} {role:?} changes course ({reason:?}) for planet#{}", to.0)
            }
            MissileResolved { player, target_seat, outcome, .. } => {
                write!(f, "P{player} missile at a P{target_seat} hull: {outcome:?}")
            }
        }
    }
}

/// One timestamped, categorized fact.
#[derive(Clone, Copy, Debug)]
pub struct LogRecord {
    /// Simulation clock at the moment this was recorded, in years.
    pub time: f64,
    pub category: LogCategory,
    pub event: LogEvent,
}

impl fmt::Display for LogRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[t={:>8.1}] {}", self.time, self.event)
    }
}

/// The in-memory log: a filter plus the records it has collected. Owned by
/// [`crate::sim::Simulation`]; query it after (or during, by stepping and
/// reading between steps) a run.
#[derive(Clone, Debug, Default)]
pub struct SimLog {
    filter: LogFilter,
    records: Vec<LogRecord>,
}

impl SimLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_filter(filter: LogFilter) -> Self {
        SimLog { filter, records: Vec::new() }
    }

    pub fn filter(&self) -> LogFilter {
        self.filter
    }

    pub fn set_filter(&mut self, filter: LogFilter) {
        self.filter = filter;
    }

    /// Record `event` at `time`, if its category is enabled. No-op (no
    /// allocation; `LogEvent` is `Copy`) otherwise — this is the only thing a
    /// `sys_*` call site needs to call, unconditionally.
    #[inline]
    pub(crate) fn push(&mut self, time: f64, event: LogEvent) {
        let category = event.category();
        if self.filter.enabled(category) {
            self.records.push(LogRecord { time, category, event });
        }
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Drop all collected records (keeps the filter). Useful when reusing one
    /// `Simulation` across repeated interrogation windows.
    pub fn clear(&mut self) {
        self.records.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = &LogRecord> {
        self.records.iter()
    }

    pub fn by_category(&self, cat: LogCategory) -> impl Iterator<Item = &LogRecord> {
        self.records.iter().filter(move |r| r.category == cat)
    }

    pub fn by_player(&self, player: u32) -> impl Iterator<Item = &LogRecord> {
        self.records.iter().filter(move |r| r.event.player() == Some(player))
    }

    pub fn by_planet(&self, planet: PlanetId) -> impl Iterator<Item = &LogRecord> {
        self.records.iter().filter(move |r| r.event.planet() == Some(planet))
    }

    /// Records with `start <= time < end`.
    pub fn in_range(&self, start: f64, end: f64) -> impl Iterator<Item = &LogRecord> {
        self.records.iter().filter(move |r| r.time >= start && r.time < end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(player: u32) -> LogEvent {
        LogEvent::ScanReceived { player, planet: PlanetId(3) }
    }

    #[test]
    fn disabled_filter_drops_everything() {
        let mut log = SimLog::new(); // LogFilter::none()
        log.push(10.0, sample(0));
        assert!(log.is_empty(), "default filter should record nothing");
    }

    #[test]
    fn enabling_a_category_captures_only_that_category() {
        let mut log = SimLog::with_filter(LogFilter::none().with(LogCategory::Scanning));
        log.push(1.0, sample(0));
        log.push(2.0, LogEvent::PopulationStep { planet: PlanetId(0), population: 1.0, k: 2.0 });
        assert_eq!(log.len(), 1, "Population category was not enabled, should be dropped");
        assert_eq!(log.iter().next().unwrap().category, LogCategory::Scanning);
    }

    #[test]
    fn query_helpers_filter_correctly() {
        let mut log = SimLog::with_filter(LogFilter::all());
        log.push(1.0, sample(0));
        log.push(2.0, sample(1));
        log.push(3.0, LogEvent::MineralsExtracted { player: 2, planet: PlanetId(5), amount: 1.0, density_after: 0.5 });

        assert_eq!(log.by_player(0).count(), 1);
        assert_eq!(log.by_player(1).count(), 1);
        assert_eq!(log.by_planet(PlanetId(3)).count(), 2); // both scans target planet 3
        assert_eq!(log.by_category(LogCategory::Mining).count(), 1);
        assert_eq!(log.in_range(0.0, 2.5).count(), 2);
    }

    #[test]
    fn all_enables_every_category() {
        let f = LogFilter::all();
        for cat in LogCategory::ALL {
            assert!(f.enabled(cat), "{cat:?} should be enabled by LogFilter::all()");
        }
    }

    #[test]
    fn display_is_human_readable() {
        let rec = LogRecord { time: 123.4, category: LogCategory::Scanning, event: sample(2) };
        let s = rec.to_string();
        assert!(s.contains("123.4"));
        assert!(s.contains("P2"));
        assert!(s.contains("planet#3"));
    }
}
