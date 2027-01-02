//! The **simulation module** — a relativistic discrete-event engine, structured
//! as an **event-driven Entity Component System (ECS)**.
//!
//! ## Architecture
//!
//! Hyades is not tick-based: `Hyades_card_contract.md` §2 mandates *"a
//! discrete-event schedule whose every causal edge carries a light-travel
//! delay."* So this is an **event-driven** ECS — the event queue is the
//! scheduler, and each event dispatches to a **system** that reads/writes
//! **components**:
//!
//! * **Entities** are generational handles ([`Entity`]). Planets, players, and
//!   vehicles are all entities. **Vehicles persist for the whole game** — they
//!   are never despawned. After arriving they keep working: a contact craft flies
//!   on to the next unscanned world, a freighter shuttles cargo home, a colony
//!   vehicle is *recycled into level-1 infrastructure*, a stationed miner holds
//!   position. (Scrap/destroy transitions reuse the same parked-entity machinery.)
//! * **Components** are plain data in typed stores ([`ComponentStore`]).
//!   **Minerals live on planets and ships, never on players**: a planet has an
//!   in-ground `density` ([`MineralField`], which *depletes* as it is mined) and
//!   an extracted `stockpile` ([`Minerals`], the spendable pool); a ship carries
//!   `cargo`. Building a vehicle and upgrading infrastructure both *spend*
//!   minerals from a center's stockpile.
//! * **Systems** are the `sys_*` event handlers.
//! * **Resources** (ECS singletons) are the event queue, seeded RNG, clock,
//!   config, `PopBands`, and the per-seat autopilot policies.
//!
//! ## Continuous, deterministic positions
//!
//! Every spatial entity has an exact `(x, y, z)` at *any* instant, not just at
//! events: planets are fixed points; a ship in flight is placed by the
//! closed-form relativistic flip-and-burn ([`math::position_along`]). Positions
//! are pure functions of deterministic state, so two runs of the same seed agree
//! bit-for-bit — stressed by the determinism tests here and in `tests/`.
//!
//! ## Economy & growth (this slice)
//!
//! Homeworlds start at infrastructure **2** (`K = 2`). Production is gated by
//! development level: **2 = limited** (survey), **3 = medium/rapid** (colony,
//! mining), **4 = all**. Infrastructure deepens one discrete level at a time,
//! costing minerals equal to the *target* level (1→2 costs 2, …). A colony is
//! founded only by a medium/general (colony) vehicle, never an offensive one;
//! founding recycles that vehicle into the new world's level-1 infrastructure.
//! The deepen-vs-colonize-vs-mine trade is an optimal-growth question for the
//! Monte-Carlo balancer (R-AC5/R-AC11); the baseline policy exposes the knobs.
//!
//! ## Interrogation
//!
//! [`Simulation`] carries an optional, off-by-default [`crate::log::SimLog`]
//! (see that module for the design). Call [`Simulation::set_log_filter`] with
//! the categories you want before (or during) a run, then read
//! [`Simulation::log`] to see exactly what each `sys_*` system did and why.

use std::cell::RefCell;
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};
use std::rc::Rc;

use crate::autopilot::{
    class_ordered_for, Autopilot, BaselineAutopilot, BuildOrder, Candidate, Doctrine, PlanetView, ProductionContext,
    RankContext, Ranked, Standing, SurveyStrategy, SurveyView, Tasking,
};
use crate::cards::{self, CardEffect, Order, Target};
use crate::combat::CombatConfig;
use crate::galaxy::{Galaxy, PlanetClass, PlanetId, PlayerId, PopBands};
use crate::log::{FreighterLeg, LogEvent, LogFilter, SimLog};
use crate::matching;
use crate::math::{self, Vec3, G};
use crate::resources::{Archetype, Basic, Material, MineralField, Minerals, Super};
use crate::rng::Rng;
use crate::snapshot::{HoldingSnapshot, PlanetSnapshot, PlayerSnapshot, Snapshot, VehicleKind, VehicleSnapshot};
use crate::transcendental;
use crate::units::{self, Band, BandTier, Kilotons, Length, Measure, Price, Volume};

// =====================================================================
// ECS core — a tiny, dependency-free, deterministic world.
// =====================================================================

/// An entity handle: a bare unique ID and nothing else, per the ECS contract
/// (`docs/Hyades_vehicle_roles.md` §1). A `u64` index into the component
/// stores. No generation counter — nothing is despawned (vehicles persist;
/// scrap/destroy will *mark* an entity via a component, not free its slot), so
/// an ID can never dangle or alias a reused slot, and efficient queries cover
/// the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Entity(pub u64);

/// **The Exchange book in kilotonnes** — [`Simulation::book_census`]. Every
/// field is indexed `[empire][color]`, colors in [`Basic::ALL`] order.
#[derive(Clone, Debug)]
pub struct BookCensus {
    // Every array is indexed in `Material::ALL` order: the three basics, then
    // Red, Green, Blue and apex.
    /// Center shortfalls posted as bids.
    pub bid: Vec<[f64; MATERIALS]>,
    /// Asks from centers' own banks (a color the center is not short of).
    pub ask_yard: Vec<[f64; MATERIALS]>,
    /// Asks from holdings away from a yard: what the owner's haulers cannot move.
    pub ask_away: Vec<[f64; MATERIALS]>,
    /// Everything held away from a yard.
    pub held_away: Vec<[f64; MATERIALS]>,
    /// Room the empire's own haulers have left this round at the rocks it works.
    pub haul_room: Vec<[f64; MATERIALS]>,
    /// Everything banked at the empire's own planets.
    pub banked: Vec<[f64; MATERIALS]>,
    /// What this empire bought at the last barrier, after the purse scale.
    pub filled: Vec<[f64; MATERIALS]>,
    /// The part of [`Self::filled`] it bought from itself (zero while
    /// self-routes are dropped).
    pub filled_self: Vec<[f64; MATERIALS]>,
    /// Refined material its centers' standing orders still lack — what yards
    /// want for orders, apart from a forge's want for supers to make apex.
    pub wanted: Vec<[f64; MATERIALS]>,
    /// Refined material held at its forges.
    pub at_forges: Vec<[f64; MATERIALS]>,
}

/// **How many materials the Exchange keeps a book for** — the three basics,
/// the three supers, apex and ordnance, in `Material::ALL` order. The ordnance
/// book (T-139) is posted to only by an empire whose Doctrine opens it.
pub const MATERIALS: usize = 8;

/// **A hauler's next move** ([`Simulation::plan_next`], T-147): deliver what
/// it carries to a center, or detour to a pile to load `claim` kt more first.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    Deliver(Entity),
    /// Load `claim` kt at a pile or center, priced for delivery to the buyer.
    Pickup(Entity, [f64; 3], Entity),
}

/// A seat's table of its centers' freight prices and the time it was read
/// ([`Doctrine::freight_price_age_years`]).
type PriceTable = (f64, Rc<Vec<DemandRow>>);

/// **One center's side of a delivery's price** ([`Simulation::demand_rows`]):
/// what [`Simulation::demand_value`] reads, read once per
/// [`Simulation::plan_next`] rather than once per candidate buyer per
/// candidate leg.
#[derive(Clone)]
struct DemandRow {
    center: Entity,
    at: Vec3,
    /// The center's per-color shortfall against its next works bill, kt.
    want: [f64; 3],
    /// What it pays per kt of each color, `$`/kt (`demand_value`'s factor).
    pays: [f64; 3],
    /// Its next works bill; `None` for a planet with no economy.
    bill: Option<[Price; 3]>,
    /// Supers and apex it wants, kt, and what it pays for each, `$`/kt —
    /// read only when the cargo priced carries some.
    refined_want: [f64; 4],
    refined_pays: [f64; 4],
}

impl DemandRow {
    /// [`Simulation::demand_value`], term for term; `refined` as there.
    fn value(&self, cargo: &Minerals, refined: bool) -> f64 {
        let q: [f64; 3] = core::array::from_fn(|i| self.want[i].min(cargo.get_basic(Basic::ALL[i])));
        let mut value = 0.0;
        if q.iter().any(|&x| x > 0.0) && self.bill.is_some() {
            for (q, pays) in q.iter().zip(self.pays) {
                if *q > 0.0 {
                    value += q * pays;
                }
            }
        }
        if refined {
            for (i, &m) in Material::REFINED.iter().enumerate() {
                let q = self.refined_want[i].min(cargo.get(m));
                if q > 0.0 {
                    value += q * self.refined_pays[i];
                }
            }
        }
        value
    }
}

/// **A hull away from its standing duty for one freight run** (T-134 stage 2),
/// and the leg it is on. Its role reads `Freighter` for the run; the duty it
/// returns to is its voyage target, which the run does not touch.
#[derive(Clone, Copy, Debug)]
enum SideRun {
    /// A miner carrying its rock's ore to `dest`, then back to the rock.
    Delivery { dest: Entity },
    /// A colony ship flying empty to its empire's pile at `pile`, to load what
    /// `center` is short of.
    Pickup { pile: Entity, center: Entity },
    /// A colony ship carrying that load home to `center`, where it embarks.
    Homeward { center: Entity },
    /// **An ammo run** (T-139): a hauler flying to `source` to load rounds for
    /// the missile hulls at `post`.
    AmmoPickup { source: Entity, post: Entity },
    /// The same hauler, laden, flying to `post`.
    AmmoDeliver { source: Entity, post: Entity },
    /// The hauler returning to `center`, where it stands down.
    AmmoHome { center: Entity },
    /// **A supply run** (T-146): a hauler flying to the forge `source` to load
    /// the supers `yard` lacks.
    SuperPickup { source: Entity, yard: Entity },
    /// The same hauler, laden, flying to `yard`, where it stands down.
    SuperDeliver { yard: Entity },
}

/// **What every empire holds, and where** (T-134, the author's ruling).
///
/// One quantity: what a center's yard spends, what waits on a rock for a
/// hauler, and what a hauler unloads on arrival are all an empire's minerals at
/// a planet. There is one way to reach it — [`Simulation::holding`] and
/// [`Simulation::holding_mut`], by `(empire, planet)` — and two indexes behind
/// it, because the two cases are read at very different rates: an empire's
/// holding at a planet it **owns** is read on every economy tick and build
/// decision, so it is indexed by the planet; everywhere else is keyed
/// `(empire, planet)`. Claiming a planet moves the claimant's holding there from
/// the second index to the first ([`Simulation::claim_planet`]). The split is an
/// index, not a distinction the simulation draws.
struct Holdings {
    /// At a planet the empire owns, indexed by the planet.
    owned: ComponentStore<Minerals>,
    /// At a planet the empire does not own, keyed `(empire, planet)`.
    elsewhere: BTreeMap<(u32, u64), Minerals>,
}

/// **A center's side of an R-MX8 offer** (matching §8.5): the center a hauler
/// serves, its price terms and what it still wants, read once per decision.
struct CenterBid {
    dest: Entity,
    at: Vec3,
    /// [`Simulation::demand_of`] per color.
    pressure: [f64; 3],
    doctrine: Doctrine,
    works: cards::Works,
    want: [Price; 3],
    /// What it still wants of each refined material, net of the hold.
    rwant: [Price; 4],
    /// Whether any of `rwant` is positive — read once, so a bid for ore alone
    /// skips the refined half of every offer.
    wants_refined: bool,
}

/// **Kilotonnes per material** — what a center offers a hauler (R-MX8), or
/// what a hauler still wants: basics in `Basic::ALL` order, and supers and
/// apex in `Material::REFINED` order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Amounts {
    basic: [Price; 3],
    refined: [Price; 4],
}

/// Dense component storage keyed by entity index; iteration is index-ordered for
/// determinism. `None` ⇒ the entity lacks this component.
struct ComponentStore<T> {
    items: Vec<Option<T>>,
}

impl<T> ComponentStore<T> {
    fn new() -> Self {
        ComponentStore { items: Vec::new() }
    }
    fn slot(&mut self, idx: usize) -> &mut Option<T> {
        if idx >= self.items.len() {
            self.items.resize_with(idx + 1, || None);
        }
        &mut self.items[idx]
    }
    fn insert(&mut self, e: Entity, v: T) {
        *self.slot(e.0 as usize) = Some(v);
    }
    fn get(&self, e: Entity) -> Option<&T> {
        self.items.get(e.0 as usize).and_then(|o| o.as_ref())
    }
    fn get_mut(&mut self, e: Entity) -> Option<&mut T> {
        self.items.get_mut(e.0 as usize).and_then(|o| o.as_mut())
    }
    fn contains(&self, e: Entity) -> bool {
        self.get(e).is_some()
    }
    /// One past the highest entity index ever stored.
    fn capacity(&self) -> usize {
        self.items.len()
    }
    /// Clear the component, returning what was there. Vacating a slot is not
    /// the same as never having filled one — the shipyard-occupancy store
    /// (R-O69) is *presence-as-state*, so it needs to be able to empty.
    fn remove(&mut self, e: Entity) -> Option<T> {
        self.items.get_mut(e.0 as usize).and_then(|o| o.take())
    }

    /// Get the component, creating it from `f` if absent. Added for T-69's
    /// berth list, which is grown one entry at a time rather than written whole.
    fn entry_or_insert_with(&mut self, e: Entity, f: impl FnOnce() -> T) -> &mut T {
        let slot = self.slot(e.0 as usize);
        if slot.is_none() {
            *slot = Some(f());
        }
        slot.as_mut().unwrap()
    }
}

/// Marker tag for homeworld planet entities.
#[derive(Clone, Copy, Debug)]
struct Homeworld;

/// Carrying-capacity factors of a planet. Liebig `K = min`, over **Bands**.
///
/// The two ceilings are Band levels and the biosphere is a mass; they are
/// different types because the engine spent a long time treating them as the
/// same `f64`. See [`crate::units`] for the defect and the bridge that closes
/// it.
#[derive(Clone, Copy, Debug)]
struct Factors {
    hab: Band,
    /// [`Self::hab`] as the population mass it admits, `population_mass(hab)` —
    /// **translated once, where the world is built** (T-129), so the carrying
    /// capacity is a minimum of two masses and no decision converts a Band.
    /// Write habitability through [`Self::set_hab`], which keeps the two in step.
    hab_mass: Kilotons,
    /// **Standing biological mass, in kilotons** — the same unit as minerals
    /// and hull dry mass, which is what makes the exchange between them exact.
    ///
    /// Unlike minerals this is a *renewable* stock: it regrows logistically
    /// toward [`Self::bio_max`], and it is the only thing in the engine that
    /// increases without being built. Population growth **consumes** it (L6) —
    /// people are made of biomass, so population mass is conserved rather than
    /// conjured from an open reservoir. The draw is the *mass* the step adds,
    /// `KT(pop_after) − KT(pop_before)`, not the Band increment: a Band is a
    /// magnitude tier, and one more tier is four times the people, not four
    /// more of them.
    biomass: Kilotons,
    /// Pristine biosphere: the ceiling `biomass` regrows toward, also a mass.
    /// Cards raise or lower it; a strike that craters a world's ecology lowers
    /// this, not just the standing stock, which is what makes such damage
    /// durable.
    ///
    /// **Write it through [`Self::set_bio_max`]**, which keeps
    /// [`Self::bio_max_band`] in step. The pair is a cache, and a cache with
    /// two write paths is a bug waiting for a card to find it.
    bio_max: Kilotons,
    /// [`Self::bio_max`] read back onto the Band ladder — **cached, because it
    /// is on the hottest path in the engine.**
    ///
    /// `Kilotons::in_bands` was a `ln` when this cache was written (a
    /// polynomial reading since T-129, still not free), `k_potential` needs it, and
    /// `k_potential` is evaluated once per *scanned planet* per production
    /// decision. That is a transcendental in a loop that runs tens of millions
    /// of times a run, for a quantity nothing has changed since galaxy
    /// generation. Identical value, computed once (R-O70).
    bio_max_band: Band,
    /// **Built infrastructure, stored as the minerals standing in it**
    /// (`Hyades_industry.md` §1.3, T-70).
    ///
    /// It is a `Price` rather than a `Band` because a **Band is a reading, not a
    /// second thing to store** (`AGENTS.md` §4) — and because the infrastructure
    /// ladder *is* the mineral ladder (R-O80), so the reading has to be taken on
    /// the **Cost** scale. `Price` is kilotons carrying that scale marker, which
    /// is what satisfies §1.3's "stored as a mass in kilotons" without silently
    /// moving every infrastructure threshold onto the mass ladder, where the
    /// whole Bands are `^1.5` apart and every gate would mean something different.
    ///
    /// Read the whole Band with [`Factors::infra_band`]; never `in_bands()`, which
    /// would take it on the wrong ladder.
    infra: Price,
}
impl Factors {
    /// Build a set of factors, deriving the cached Band reading of `bio_max`.
    #[inline]
    fn new(hab: Band, biomass: Kilotons, bio_max: Kilotons, infra: Price) -> Factors {
        Factors {
            hab,
            hab_mass: units::population_mass(hab),
            biomass,
            bio_max,
            bio_max_band: bio_max.in_bands(),
            infra,
        }
    }

    /// The only way to move habitability. Keeps [`Self::hab_mass`] in step, for
    /// the same reason [`Self::set_bio_max`] keeps its reading in step.
    #[inline]
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "no card mutates habitability yet; the setter exists so the first one cannot desynchronise the mass"
        )
    )]
    fn set_hab(&mut self, hab: Band) {
        self.hab = hab;
        self.hab_mass = units::population_mass(hab);
    }

    /// The only way to move the pristine ceiling. Keeps the cached Band reading
    /// consistent — the card that craters an ecology must not leave
    /// `k_potential` reading the old world.
    #[inline]
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "no card mutates bio_max yet; the setter exists so the \
                                                     first one cannot desynchronise the cache"
        )
    )]
    fn set_bio_max(&mut self, m: Kilotons) {
        self.bio_max = m;
        self.bio_max_band = m.in_bands();
    }

    /// Liebig's minimum, **over Bands only**.
    ///
    /// The standing biomass is deliberately *not* a term here, and that is the
    /// unit fix. It used to be, which made `K` collapse as population ate the
    /// biosphere and recover as the biosphere regrew — a feedback loop that
    /// read as ecology but was arithmetic on mismatched units, a mass compared
    /// against two levels.
    ///
    /// The biosphere still binds population, in two ways that survive the fix:
    /// its *pristine ceiling* [`Self::bio_max`] enters as a Band (durable
    /// damage lowers what a world can ever hold), and its *standing stock* is
    /// the mass growth is paid out of (transient damage makes growth slow, not
    /// the ceiling low). Splitting those apart is what design law #11's
    /// "renewable stock" actually asks for.
    /// **Infrastructure is not a term** (`Hyades_industry.md` §1.1, T-67).
    ///
    /// It was, and while it was, infrastructure could not be attacked without
    /// attacking population: T-64's discrete logistic goes strongly negative
    /// above `K`, so cutting a world's ceiling makes its population *overshoot
    /// below* the new one rather than settle at it — `2K → 0.25K` in a single
    /// step, pinned by
    /// `a_colony_seeded_above_its_capacity_crashes_below_it`. Every industrial
    /// strike was a population strike with extra steps, and infrastructure is
    /// precisely the war target the design wants to be survivable.
    ///
    /// Removing the term beats softening the logistic: the crash **stays**
    /// where it is wanted — a habitability or biosphere strike still collapses
    /// a population, because those genuinely are a world's capacity to hold
    /// people — and nothing has to be tuned. No decline rate, no second time
    /// constant, and **no clamp**, which matters because a clamp is exactly
    /// what let T-64's broken logistic keep scoring well.
    #[inline]
    fn k(&self) -> Band {
        self.hab.min(self.bio_max_band)
    }
    /// The ceiling infrastructure is built *toward*.
    ///
    /// **Identical to [`Self::k`] since T-67**, and kept as a separate name
    /// because the autopilot's deepening staircase means something different by
    /// it: `k` is what population may reach, `k_potential` is what a center is
    /// still allowed to build. They coincide today; they are not the same
    /// question, and the industrial ramp (`Hyades_industry.md` §6) will give
    /// the second one its own answer.
    ///
    /// `bio_max` is read in Bands here. That is exact rather than a
    /// convenience: a population at Band `b` masses `KT(b)` and the pristine
    /// biosphere masses `KT(bio_max_band)`, so this Band minimum and the mass
    /// budget bind at precisely the same place (pinned by
    /// `the_mass_budget_and_the_band_ceiling_bind_together`).
    #[inline]
    fn k_potential(&self) -> Band {
        self.k()
    }

    /// **`K` as the population mass it admits** — `population_mass(k())`,
    /// without the reading (T-129).
    ///
    /// `population_mass` is monotone, so it commutes with the minimum:
    /// `KT(min(hab, band(bio_max)))` is `min(KT(hab), KT(band(bio_max)))`, and
    /// `KT(band(bio_max))` is `bio_max` itself — the mass the reading was taken
    /// of. The one place the round trip was not the identity is the floor: a
    /// pristine biosphere at or below the ladder's bottom whole Band reads Band zero,
    /// and zero people is no mass (`units::population_mass`), so it admits none.
    #[inline]
    fn k_mass(&self) -> Kilotons {
        if self.bio_max.kilotons() <= Kilotons::whole_band(0) {
            return Kilotons::ZERO;
        }
        self.hab_mass.min(self.bio_max)
    }

    /// **The infrastructure whole Band, read off the stock** — the one place the
    /// Cost-ladder reading is taken (T-70).
    ///
    /// `infra` is stored as the minerals standing in it, so the whole Band is a
    /// reading away. That is a conversion and conversions are not free, so call
    /// it at the **edges** — a
    /// production decision, a log line, a view — and never inside a loop over
    /// entities.
    #[inline]
    fn infra_band(&self, cfg: &SimConfig) -> Band {
        self.infra.band_from(cost_anchor(cfg))
    }
}

/// A vehicle's flight geometry — everything [`math::position_along`] needs to
/// place it at any instant. A parked vehicle has `origin == dest`, `depart ==
/// arrive`, so it reports a fixed point.
///
/// **A course change starts from a moving hull** (T-133, warfare §8.19.7,
/// R-WAR30). A hull that changes course mid-leg first sheds the velocity it
/// has, along the direction it is moving, at the same proper acceleration —
/// the [`Brake`] — and then flies an ordinary rest-to-rest leg from where it
/// stopped. Nothing is dropped for free: stopping costs the time and distance
/// its speed implies, and a hull past its turnover point stops at the very
/// place it was going, which is why turning back after turnover saves nothing.
#[derive(Clone, Copy, Debug)]
struct Motion {
    origin: Vec3,
    dest: Vec3,
    depart: f64,
    arrive: f64,
    accel: f64,
    /// The braking segment flown before `depart`, when this motion began as a
    /// course change on the move. `None` for a leg that starts at rest.
    brake: Option<Brake>,
}

/// **Shedding a velocity** (T-133): from `from` at `start`, moving along `dir`,
/// decelerating at the motion's proper acceleration to rest `length` ly on, at
/// `end`. The time reverse of accelerating from rest, so its arithmetic is
/// [`math::accel_leg_distance`] read backwards.
#[derive(Clone, Copy, Debug)]
struct Brake {
    from: Vec3,
    dir: Vec3,
    start: f64,
    end: f64,
    length: f64,
    /// The proper acceleration it brakes at — the leg's it interrupted.
    accel: f64,
}

/// **A wrecked hull** (T-133): its drive is dead, so it keeps the velocity it
/// had when it was wrecked and coasts in a straight line. It carries its hull,
/// its cargo and the people aboard as slag (design law #11), and raises no
/// events — where it is at any time is closed form.
#[derive(Clone, Copy, Debug)]
struct Wreck {
    /// Where and when it was wrecked, on its reference trajectory.
    from: Vec3,
    since: f64,
    /// Its coordinate velocity then, ly/yr.
    velocity: Vec3,
    /// Everything it carried: dry mass, cargo and settlers.
    mass: Kilotons,
}

impl Wreck {
    fn position_at(&self, t: f64) -> Vec3 {
        self.from.add(self.velocity.scale((t - self.since).max(0.0)))
    }
}

impl Brake {
    /// Where the hull comes to rest.
    fn stop(&self) -> Vec3 {
        self.from.add(self.dir.scale(self.length))
    }
}

impl Motion {
    /// A leg from rest at `origin`, leaving at `depart`.
    fn leg(origin: Vec3, dest: Vec3, depart: f64, accel: f64) -> Motion {
        let dist = origin.distance(dest);
        let travel = if dist > 0.0 { math::ship_travel_years(dist, accel) } else { 0.0 };
        Motion { origin, dest, depart, arrive: depart + travel, accel, brake: None }
    }

    /// **A hull at `at` moving at `velocity`, shedding it from `t`** at proper
    /// acceleration `accel` and then at rest where it stops — the braking
    /// prefix [`Self::come_to_rest`] builds, from a given state.
    fn from_moving(at: Vec3, velocity: Vec3, t: f64, accel: f64) -> Motion {
        let v = velocity.norm();
        let u = v / (1.0 - v * v).sqrt();
        let length = ((1.0 + u * u).sqrt() - 1.0) / accel;
        let brake = Brake { from: at, dir: velocity.normalized(), start: t, end: t + u / accel, length, accel };
        let stop = brake.stop();
        Motion { origin: stop, dest: stop, depart: brake.end, arrive: brake.end, accel, brake: Some(brake) }
    }

    /// Where the hull is at absolute time `t`.
    fn position_at(&self, t: f64) -> Vec3 {
        if let Some(b) = self.brake {
            if t < b.end {
                let covered = (b.length - math::accel_leg_distance(b.accel, b.end - t)).clamp(0.0, b.length);
                return b.from.add(b.dir.scale(covered));
            }
        }
        math::position_along(self.origin, self.dest, self.depart, self.arrive, self.accel, t)
    }

    /// The hull's coordinate velocity at `t`, ly/yr. Proper velocity is
    /// `a · τ` from rest, so the speed is exact at every instant.
    fn velocity_at(&self, t: f64) -> Vec3 {
        if let Some(b) = self.brake {
            if t < b.end {
                let u = b.accel * (b.end - t.max(b.start));
                return b.dir.scale(math::speed_from_proper(u));
            }
        }
        let span = self.arrive - self.depart;
        if t <= self.depart || t >= self.arrive || span <= 0.0 {
            return Vec3::ZERO;
        }
        let tau = t - self.depart;
        let u = self.accel * tau.min(span - tau);
        self.dest.sub(self.origin).normalized().scale(math::speed_from_proper(u))
    }

    /// The fastest the hull moves from `t` to the end of this motion — the
    /// bound encounter detection advances by.
    fn top_speed_from(&self, t: f64) -> f64 {
        let braking = self
            .brake
            .filter(|b| t < b.end)
            .map_or(0.0, |b| math::speed_from_proper(b.accel * (b.end - t.max(b.start))));
        let span = self.arrive - self.depart;
        let peak = if span > 0.0 && t < self.arrive { math::speed_from_proper(self.accel * 0.5 * span) } else { 0.0 };
        braking.max(peak)
    }

    /// Whether the hull is under way at `t` — braking, flying, or waiting out a
    /// departure delay before a leg it has been given.
    fn under_way(&self, t: f64) -> bool {
        t < self.arrive || self.brake.is_some_and(|b| t < b.end)
    }

    /// **The drive's state at `t`**: the proper acceleration flown, and its
    /// sense — `1` gaining speed, `-1` shedding it (a braking prefix, or a leg
    /// past its turnover, which is half its time: the leg is symmetric), `0`
    /// at rest. What the presentation shows as a drive plume.
    fn drive_at(&self, t: f64) -> (f64, i8) {
        if let Some(b) = self.brake {
            if t >= b.start && t < b.end {
                return (b.accel, -1);
            }
        }
        if t >= self.depart && t < self.arrive {
            let turnover = 0.5 * (self.depart + self.arrive);
            return (self.accel, if t < turnover { 1 } else { -1 });
        }
        (0.0, 0)
    }

    /// **Where and when the hull can be at rest, starting now** (T-133): the
    /// stop point, the time it gets there, and the braking segment that takes
    /// it there — `None` when it is already at rest.
    fn come_to_rest(&self, t: f64) -> (Vec3, f64, Option<Brake>) {
        if let Some(b) = self.brake {
            if t < b.end {
                return (b.stop(), b.end, Some(b));
            }
        }
        let span = self.arrive - self.depart;
        if t <= self.depart || t >= self.arrive || span <= 0.0 {
            return (self.position_at(t), t, None);
        }
        let tau = t - self.depart;
        let u = self.accel * tau.min(span - tau);
        let length = ((1.0 + u * u).sqrt() - 1.0) / self.accel;
        let here = self.position_at(t);
        let dir = self.dest.sub(self.origin).normalized();
        let brake = Brake { from: here, dir, start: t, end: t + u / self.accel, length, accel: self.accel };
        (brake.stop(), brake.end, Some(brake))
    }
}

/// A vehicle's semantic destination & survey state.
#[derive(Clone, Copy, Debug)]
struct Voyage {
    target: Entity,
    heading_bias: Option<Vec3>,
    hops: usize,
}

/// Freighter shuttle state: cycle `center → outpost → center`.
#[derive(Clone, Copy, Debug)]
struct Shuttle {
    /// **The pile or center this hauler last set out to load at** (T-147).
    /// It is chosen after every delivery by what one hold is worth there
    /// ([`Simulation::plan_next`]), so it moves; the backlog, the Exchange's
    /// delivery room and the loss record all count the hauler here. A new
    /// hauler starts at the rock its order was placed for.
    base: Entity,
    /// The pile the hauler is at, or heading to, **on this leg**. Equal to
    /// [`Self::base`] at the start of every outbound leg; each detour priced
    /// at a stop moves it on before delivering, and the delivery leg resets it.
    outpost: Entity,
    /// Where this leg's cargo is headed: the buyer the last stop was priced
    /// against ([`Simulation::plan_next`]).
    destination: Entity,
    /// `true` while heading out to the outpost to load; `false` heading to
    /// `destination` with cargo.
    outbound: bool,
    /// **Piles already visited on this outbound leg** (T-91), bounded by
    /// `SimConfig::max_pickup_stops`. Reset to zero when the hauler turns for
    /// its destination, so it is a per-leg counter and not a lifetime one.
    stops: u8,
}

/// Static per-player data. (A player's `PlayerId` is its index in
/// `player_entity`, so it is not duplicated here.)
#[derive(Clone, Copy, Debug)]
struct PlayerInfo {
    home: Entity,
}

/// Per-player fog-of-war knowledge (autopilot-doc §1).
#[derive(Clone, Debug, Default)]
struct Knowledge {
    /// Worlds this empire has close-scanned.
    ///
    /// **A sorted `Vec`, not a `BTreeSet`**, because it is *iterated* on the
    /// hottest path — every production decision walks the whole thing, 1.03
    /// billion elements over a run. A B-tree walk is a pointer chase across
    /// boxed nodes; a sorted `Vec` is a sequential read, and §4's finding is
    /// that **locality beats element count**. Insertion is a binary search plus
    /// a memmove, and insertions are four orders of magnitude rarer than
    /// iterations. Order is identical to the `BTreeSet`'s, so nothing about
    /// determinism or results moves (R-O70).
    scanned: ScannedSet,
    /// Worlds a survey craft has been *dispatched to* (marked at launch, so two
    /// scouts never chase the same target). A **bitmap, not a set**: this is
    /// membership-tested once per planet per `survey_candidates` call and never
    /// iterated, and profiling put that one `BTreeSet::contains` at the top of
    /// the whole engine — 63% of instructions once scouts became plentiful.
    /// O(1) indexed access instead of O(log n) pointer chasing.
    visited: VisitedMask,
    /// Worlds already claimed by a build order this empire has placed.
    ///
    /// **A bitmap, for exactly the reason `visited` is one** — and this one was
    /// missed when that lesson was learned. It is membership-tested once per
    /// scanned world per production decision and *never iterated*: profiled at
    /// **1.03 billion `contains` calls** on seed 1 at the shipped horizon,
    /// every one of them an `O(log n)` walk down a B-tree of boxed nodes.
    /// O(1) indexed access instead of pointer chasing (R-O70).
    targeted: VisitedMask,
    exploited: BTreeSet<PlanetId>,
}

/// Dense per-planet flag set, indexed by [`PlanetId`]. Grows on demand so a
/// default-constructed [`Knowledge`] needs no galaxy size up front.
#[derive(Clone, Debug, Default)]
struct VisitedMask {
    bits: Vec<bool>,
    /// Count of `true` bits, maintained on insert. See [`Self::len`].
    set: usize,
}

/// A sorted, deduplicated set of planet ids, kept in a contiguous `Vec` so
/// iteration is a sequential read. See [`Knowledge::scanned`] for why.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ScannedSet {
    ids: Vec<PlanetId>,
    /// **The subset still worth ranking** (T-101) — every scanned world that is
    /// not yet targeted and not yet owned, in the same ascending order.
    ///
    /// The production candidate scan walks `ids` and rejects **81.9%** of it on
    /// two membership tests: 251.6 M steps over an 800-year three-seat run, of
    /// which 45.4 M survive. Both tests are **monotone** — `Knowledge::targeted`
    /// is only ever inserted and a planet's `owner` is only ever set, with no
    /// `remove` for either anywhere in the engine — so a world that fails one
    /// fails it forever, and 206 M of those steps re-derive a permanent answer.
    ///
    /// This is that answer, cached. Entries are appended when a world is first
    /// scanned and **compacted out in place** during the scan that observes them
    /// rejected, so the set pays for its own maintenance and nothing has to
    /// remember to invalidate it.
    ///
    /// **Compaction, not swap-removal, and that distinction is the whole
    /// landing.** R-O70 tried an incrementally-maintained frontier before: it
    /// cut the scanned count 39% and came out *slower*, because swap-removal
    /// scrambled the order and traded a sequential walk for random access across
    /// three component stores — locality beat count. A retain-style compaction
    /// preserves ascending order, so the walk stays sequential and the survivors
    /// stay a sorted subsequence of `ids`.
    live: Vec<PlanetId>,
}

impl ScannedSet {
    #[inline]
    fn insert(&mut self, pid: PlanetId) -> bool {
        match self.ids.binary_search_by_key(&pid.0, |p| p.0) {
            Ok(_) => false,
            Err(i) => {
                self.ids.insert(i, pid);
                // Sorted insert into the live pool too, so it stays a sorted
                // subsequence and the scan below visits the same worlds in the
                // same order it always did.
                if let Err(j) = self.live.binary_search_by_key(&pid.0, |p| p.0) {
                    self.live.insert(j, pid);
                }
                true
            }
        }
    }
    #[inline]
    fn iter(&self) -> core::slice::Iter<'_, PlanetId> {
        self.ids.iter()
    }
    #[inline]
    fn len(&self) -> usize {
        self.ids.len()
    }
    #[cfg(test)]
    #[inline]
    fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    /// Both sides are sorted, so this is a linear merge rather than a lookup
    /// per element. Test-only — the engine never asks this.
    #[cfg(test)]
    fn is_subset(&self, other: &ScannedSet) -> bool {
        let mut it = other.ids.iter();
        self.ids.iter().all(|want| it.by_ref().any(|have| have == want))
    }
}

impl<'a> IntoIterator for &'a ScannedSet {
    type Item = &'a PlanetId;
    type IntoIter = core::slice::Iter<'a, PlanetId>;
    fn into_iter(self) -> Self::IntoIter {
        self.ids.iter()
    }
}

impl VisitedMask {
    #[inline]
    fn insert(&mut self, pid: PlanetId) {
        let i = pid.0 as usize;
        if i >= self.bits.len() {
            self.bits.resize(i + 1, false);
        }
        if !self.bits[i] {
            self.bits[i] = true;
            self.set = self.set.saturating_add(1);
        }
    }

    #[inline]
    fn contains(&self, pid: PlanetId) -> bool {
        self.bits.get(pid.0 as usize).copied().unwrap_or(false)
    }

    /// **How many planets are flagged.** A running count rather than a walk,
    /// because a production decision asks it and §4's rule is that per-decision
    /// work must be `O(what the decision reads)` — counting 6,725 bools per
    /// decision is exactly the shape of the `holdings_centroid` fault.
    ///
    /// A running total is safe *here* and is not in general: the
    /// `holdings_centroid` memo had to store the recomputed value because float
    /// addition is not associative, so an accumulation in claim order differs
    /// in its last bits from a walk in planet-id order. This is an integer
    /// increment on a set-once flag, so it is exact and order-independent by
    /// construction — the same argument does not transfer to a float.
    #[inline]
    fn len(&self) -> usize {
        self.set
    }
}

/// A ship's current **role** (`Hyades_vehicle_roles.md` §1/§7) — a Component,
/// per-entity mutable data. Distinct from [`HullType`] (what a ship *is*,
/// fixed at build) — a role describes what mission it's currently attempting,
/// and can change dynamically (only Scout↔Reserve↔Scrapped exist today; the
/// full role catalog's Tribute/RKV-strike/Offensive are not implemented).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Scout,
    Colonizer,
    Miner,
    Freighter,
    /// **Denial.** A hull holding an *unclaimed* world so nobody else founds
    /// there (`Hyades_warfare_tree.md` §8, T-112).
    ///
    /// The one role whose product is something that does **not** happen. It
    /// occupies no ground it owns, extracts nothing and builds nothing; its
    /// whole output is the colony a rival did not plant. A standing mission
    /// under roles §4.6, so it never auto-scraps.
    Picket,
    /// **Standing guard at an owned center** (T-139). A missile hull that
    /// stays where its yard is, fires on armed hulls of other empires that
    /// come within its missiles' reach, and rearms from the center it guards.
    /// A standing mission under roles §4.6.
    Sentry,
    /// Standing, re-taskable, never auto-scrapped
    /// (`Hyades_vehicle_roles.md` §4.6 — confirmed for e.g. ROU; applied here
    /// to any non-Scout entity with nothing left to do).
    Reserve,
    /// Terminal: recycled for its mineral value. Confirmed only for an
    /// exhausted Scout (§4.1/§4.6) — not a generic idle fallback.
    Scrapped,
}

impl Role {
    fn kind(self) -> VehicleKind {
        match self {
            Role::Scout => VehicleKind::Scout,
            Role::Colonizer => VehicleKind::Colonizer,
            Role::Miner => VehicleKind::Miner,
            Role::Freighter => VehicleKind::Freighter,
            Role::Picket => VehicleKind::Picket,
            Role::Sentry => VehicleKind::Sentry,
            Role::Reserve => VehicleKind::Reserve,
            Role::Scrapped => VehicleKind::Scrapped,
        }
    }
}

/// The size × class × posture hull taxonomy (`Hyades_vehicle_roles.md` §3) —
/// a Component, fixed at build (changes only via docking to refit, not
/// modeled yet). Orthogonal to [`Role`]: a hull type is what a ship *is*; a
/// role is what it's currently *doing*. Only the types the baseline autopilot
/// actually builds are wired to a role below (§ `role_hull_type`).
///
/// **Four are unreachable as of T-121** — the two Contact *Units*, and the
/// Rapid and General Offensive hulls. The three **Offensive** types in
/// particular have no role at all: T-121 moved the picket onto
/// `LimitedContactVehicle`, so the armed family a card can open is the Contact
/// family and nothing mounts an Offensive hull. They keep their geometry rows,
/// their `competent_role` entry and their place in the spec's full ten-type
/// roster; the arena still spawns them, because spawning ships outside
/// production is what the arena is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HullType {
    LimitedSystems,
    MediumSystems,
    GeneralSystems,
    LimitedContactVehicle,
    LimitedContactUnit,
    GeneralContactVehicle,
    GeneralContactUnit,
    LimitedOffensive,
    RapidOffensive,
    GeneralOffensive,
}

/// **The hull taxonomy's class** (`Hyades_vehicle_roles.md` §3): what a hull
/// is built for. Not [`Class`], which names a Design within a hull type — the
/// word "class" means this in the taxonomy and that in the roster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HullFamily {
    /// Civilian hulls whose volume is mostly hold (LSV, MSV, GSV).
    Systems,
    /// Scouting and picketing hulls (LCV, LCU, GCV, GCU).
    Contact,
    /// Warships (LOU, ROU, GOU).
    Offensive,
}

impl HullType {
    /// The hull's abbreviation in the docs' taxonomy (`Hyades_vehicle_roles.md`
    /// §3): Systems `LSV/MSV/GSV`, Contact `LCV/LCU/GCV/GCU`, Offensive
    /// `LOU/ROU/GOU`.
    pub fn code(self) -> &'static str {
        match self {
            HullType::LimitedSystems => "LSV",
            HullType::MediumSystems => "MSV",
            HullType::GeneralSystems => "GSV",
            HullType::LimitedContactVehicle => "LCV",
            HullType::LimitedContactUnit => "LCU",
            HullType::GeneralContactVehicle => "GCV",
            HullType::GeneralContactUnit => "GCU",
            HullType::LimitedOffensive => "LOU",
            HullType::RapidOffensive => "ROU",
            HullType::GeneralOffensive => "GOU",
        }
    }

    /// Which taxonomy class this hull belongs to.
    pub const fn family(self) -> HullFamily {
        use HullType::*;
        match self {
            LimitedSystems | MediumSystems | GeneralSystems => HullFamily::Systems,
            LimitedContactVehicle | LimitedContactUnit | GeneralContactVehicle | GeneralContactUnit => {
                HullFamily::Contact
            }
            LimitedOffensive | RapidOffensive | GeneralOffensive => HullFamily::Offensive,
        }
    }
}

mod fire;
mod missile;
mod supply;
use fire::{FleetKey, Track};
pub use missile::MissileStats;
pub use supply::SupplyStats;

/// A named **design** within a hull type — the Banks-convention class name.
///
/// Hull, class and role are three separate things (R-O29,
/// `Hyades_standing_layer_and_observation.md` §7): the hull is the object's
/// size and family, the class is the specific design of it an empire has
/// unlocked, and the role is what that object is currently being used for.
/// Only the first two are chosen at production; the role is assigned after and
/// is reassignable.
///
/// **R-O42b (open): the flavour names are proposed, not authored.** §7.1
/// suggests Meadow for the LSV and Tor for the LCV — small landforms, scaling
/// the Banks convention down to Limited sizes — and lists alternates. They are
/// carried here so the roster has something concrete to hold; renaming them is
/// a one-line change and the author's call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    /// The mining Design, on the Limited Systems hull — proposed *Meadow*-class
    /// (alts: Fen, Holm, Croft, Hollow).
    Meadow,
    /// The unarmed survey Design, on the Limited Systems hull — proposed
    /// *Spur*-class, from §7.1's alternates. The default scout.
    Spur,
    /// The armed survey Design, on the Limited Contact hull — proposed
    /// *Tor*-class, §7.1's name for the LCV. The scout once the Warfare card
    /// moves survey onto the Contact family. **A class names one hull** (the
    /// author's ruling): Tor was the survey Design on both shells until it
    /// was split, and a Tor is always armed because every Contact hull is.
    Tor,
    /// The picket Design, on the Limited Contact hull — proposed *Cairn*-class,
    /// a marker on held ground (T-133).
    Cairn,
    /// The Medium colonizer Design, on the Medium Systems hull — proposed
    /// *Delta*-class (T-133).
    Delta,
    /// The General colonizer Design, on the General Systems hull — proposed
    /// *Range*-class, after the Banks GSV class (T-133).
    Range,
    /// The armed General colonizer Design, on the General Contact hull —
    /// proposed *Scarp*-class (T-133).
    Scarp,
    /// The Medium freighter Design, on the Medium Systems hull — proposed
    /// *Ford*-class (T-133).
    Ford,
    /// The General freighter Design, on the General Systems hull — proposed
    /// *Strait*-class, the large crossing to Ford's small one. A freighter is
    /// sized to its rock (T-98), and a class names one hull (the author's
    /// ruling), so the two sizes are two Designs.
    Strait,
    /// **The missile sentry Design**, on the Limited Offensive hull — proposed
    /// *Butte*-class (T-139, a DRAFT name for the author). Tubes and a
    /// magazine in place of beams; its role is [`Role::Sentry`] only.
    Butte,
    /// **The missile picket Design**, on the Limited Offensive hull — proposed
    /// *Mesa*-class (T-139, DRAFT). Butte's loadout under the picket role, a
    /// second class because a class tells two roles on one hull apart (T-121).
    Mesa,
    /// A hull with no authored Design: the Offensive hulls nothing builds, the
    /// arena's spawns, and the seed hulls the galaxy is generated with. It
    /// takes its hull class's default structure (`combat::ByClass`).
    Unnamed,
}

impl Class {
    /// Every class, in declaration order — what a reader of the presentation's
    /// `design` names looks a name up in.
    pub const ALL: [Class; 12] = [
        Class::Meadow,
        Class::Spur,
        Class::Tor,
        Class::Cairn,
        Class::Delta,
        Class::Range,
        Class::Scarp,
        Class::Ford,
        Class::Strait,
        Class::Butte,
        Class::Mesa,
        Class::Unnamed,
    ];

    /// The Design's name, as the docs write it (`Hyades_vehicle_roles.md`
    /// §7.1, R-O42b) — what the presentation labels a hull with.
    pub fn name(self) -> &'static str {
        match self {
            Class::Meadow => "Meadow",
            Class::Spur => "Spur",
            Class::Tor => "Tor",
            Class::Cairn => "Cairn",
            Class::Delta => "Delta",
            Class::Range => "Range",
            Class::Scarp => "Scarp",
            Class::Ford => "Ford",
            Class::Strait => "Strait",
            Class::Butte => "Butte",
            Class::Mesa => "Mesa",
            Class::Unnamed => "Unnamed",
        }
    }

    /// **The freighter Design for a hull** its rock called for (T-98): Ford on
    /// the Medium hull, Strait on the General one.
    pub fn freighter_for(hull: HullType) -> Class {
        if hull == HullType::GeneralSystems {
            Class::Strait
        } else {
            Class::Ford
        }
    }

    /// **Does this Design mount missiles?** (T-139.) The variation hulls:
    /// a Limited Offensive shell whose payload is tubes and a magazine, and
    /// whose magazine is carried mass — cargo at the expense of acceleration.
    pub fn is_missile(self) -> bool {
        matches!(self, Class::Butte | Class::Mesa)
    }

    /// **The roles a missile Design is open to** (T-139, the author's ruling:
    /// "a subset of available roles"): service at a production center, and the
    /// picket a later card may arm. Never survey, colonization or freight —
    /// a magazine on a hull that ranges far from a center is a supply line
    /// the empire cannot hold.
    pub const MISSILE_ROLES: [Role; 2] = [Role::Sentry, Role::Picket];

    /// **The one hull a named Design is on** (the author's ruling: a class
    /// names one hull). `None` only for [`Class::Unnamed`], which is not a name.
    pub fn hull(self) -> Option<HullType> {
        match self {
            Class::Meadow | Class::Spur => Some(HullType::LimitedSystems),
            Class::Tor | Class::Cairn => Some(HullType::LimitedContactVehicle),
            Class::Delta | Class::Ford => Some(HullType::MediumSystems),
            Class::Range | Class::Strait => Some(HullType::GeneralSystems),
            Class::Scarp => Some(HullType::GeneralContactVehicle),
            Class::Butte | Class::Mesa => Some(HullType::LimitedOffensive),
            Class::Unnamed => None,
        }
    }
}

/// The **roster**: which `(hull, class)` designs a player can build at all
/// (R-O28, §5's "Design" — *the roster*, as distinct from Doctrine, which is
/// policy over it).
///
/// Design is **permanent and strictly earlier-is-better**: entries are added by
/// tree cards and never removed, and a scan that reads a roster reads it
/// forever (§5's asymmetric leak — Design never goes stale, Doctrine dies on
/// retasking). That is why this is a set of unlocks rather than a mutable
/// vector of stats.
///
/// Storing it is what unblocks **σ_vector for Design**, which §3 flagged as
/// having no engine component at all: with a roster in the world, the distance
/// between a pre-card and post-card roster is computable.
#[derive(Clone, Debug, Default)]
pub struct Roster {
    /// Sorted, deduplicated — iteration order must be deterministic.
    unlocked: Vec<(HullType, Class)>,
    /// **What each Design is paid in**, where a card has said (sorted by
    /// Design). A Design with no entry is paid in basics alone.
    bills: Vec<((HullType, Class), DesignBill)>,
    /// **A twin of every Design, paid this way** — the same hull, class,
    /// mass and stats as the Design it twins, a different bill. A yard pays
    /// the twin's bill wherever it can, and the Design's own bill otherwise
    /// ([`Simulation::bill_at`]). Seeded only by a bed (`FleetSeeding::twin_bill`).
    twin: Option<DesignBill>,
}

/// **A price no bank can meet** — what the production context quotes for a
/// Design whose refined bill this center can neither pay nor synthesize now
/// ([`Simulation::quote`]). Finite, so nothing downstream divides by an
/// infinity; no stockpile reaches it.
const UNPAYABLE: Price = Price::new(f64::MAX);

/// **An order a center wants most and cannot yet pay** (`Hyades_matching.md`
/// §10.4): the Design it is for, what it owes in each refined material
/// (`Material::REFINED` order) and its basic share. Everything it owes is
/// reserved at the center — priced, in the dual reading, at the order's own
/// value, above anything a lower-ranked order could pay for it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct StandingOrder {
    design: Option<(HullType, Class)>,
    refined: [Price; 4],
    basic: Price,
}

impl StandingOrder {
    /// A standing order known only by what it owes in refined material.
    #[cfg(test)]
    fn refined(refined: [Price; 4]) -> Self {
        StandingOrder { design: None, refined, basic: Price::ZERO }
    }
}

/// What one synthesis run draws and makes ([`Simulation::synthesis_plan`]).
#[derive(Clone, Copy, Debug)]
struct SynthesisPlan {
    basic_draw: [f64; 3],
    super_make: [f64; 3],
    apex_make: f64,
    apex_draw: f64,
}

/// **A center's next works bill, its bank, and whether it forges** — the
/// three things its color wants and its color prices are both read from
/// ([`Simulation::center_book`]).
#[derive(Clone, Copy, Debug)]
struct CenterBook {
    bill: [Price; 3],
    bank: Minerals,
    forge: bool,
}

impl CenterBook {
    /// **Its shortfall per color** against the bill. **A forge wants a
    /// balanced set** (galaxy §4.5): every color up to the largest of what it
    /// holds and of its next whole Band's colors. Each super draws its two
    /// basics 1:1 and apex the three supers equally, so a balanced set of
    /// basics is what synthesis turns wholly into apex.
    fn deficit(&self) -> [Price; 3] {
        let held = Basic::ALL.map(|c| Price::new(self.bank.get_basic(c)));
        if self.forge {
            let top = held.iter().chain(self.bill.iter()).fold(Price::ZERO, |a, &b| a.max(b));
            return held.map(|h| (top - h).max(Price::ZERO));
        }
        core::array::from_fn(|i| (self.bill[i] - held[i]).max(Price::ZERO))
    }

    /// **Its pressure per color** ([`Simulation::color_pressure_of`]): the
    /// shortfall share `1 − held_c / bill_c`, clamped to `[0, 1]`, divided by
    /// `m^γ` — `m` the share of the whole bill still missing and `γ`
    /// [`Doctrine::completion_exponent`]. The division is skipped at `γ = 0`,
    /// so that case is the per-color price alone, bit for bit.
    fn pressure(&self, completion_exponent: f64) -> [f64; 3] {
        if self.forge {
            return [1.0; 3];
        }
        let share: [f64; 3] = core::array::from_fn(|i| {
            if self.bill[i] <= Price::ZERO {
                return 0.0;
            }
            (1.0 - self.bank.get_basic(Basic::ALL[i]) / self.bill[i].kilotons().max(1e-12)).clamp(0.0, 1.0)
        });
        if completion_exponent == 0.0 {
            return share;
        }
        let bill: f64 = self.bill.iter().map(|b| b.kilotons()).sum();
        let missing: f64 = self.deficit().iter().map(|d| d.kilotons()).sum();
        if bill <= 0.0 || missing <= 0.0 {
            return share;
        }
        let scale = transcendental::pow_fast(missing / bill, -completion_exponent);
        share.map(|x| x * scale)
    }
}

/// **An empire's shipping backlog** (T-147, R-P19), read once per economy
/// tick: the prices its centers post per color, weighted by what each wants,
/// and per rock the wanted ore waiting beyond the holds of the haulers based
/// there. What [`Simulation::hauler_quote`] prices a new hauler against.
#[derive(Clone, Debug, Default)]
struct Shipping {
    /// When it was last read; `None` before the first read.
    at: Option<f64>,
    /// `$`/kt per color, Cyan, Magenta, Yellow.
    price: [f64; 3],
    /// `(rock, kt waiting beyond the holds based there per color, share of the
    /// haulers sent there not lost there)`, rock-id order.
    backlog: Vec<(u64, [f64; 3], f64)>,
    /// The entry in `backlog` worth most to a hauler.
    best: Option<usize>,
    /// Counts the reads at which a backlog appeared where there was none, so
    /// a declined decision that waits on events is asked again.
    appeared: u64,
}

/// **What a declined decision is waiting on** (the author's rulings: no
/// decision has a cadence of its own, and a decision is conditioned on the
/// events that can change it). A center whose yard declined is not asked again
/// on an economy tick until one of these has moved:
///
/// - `events` — a card landed; and, unless it declined while **saving** (its
///   bank short of the cheapest price it could not pay, or its whole Band unpayable
///   in some color), its empire scanned a world that can rank as a colony or
///   a mining outpost, targeted a world, any empire claimed one, or its
///   reserve changed, or a shipping backlog appeared where it had none
///   ([`Shipping`]);
/// - `level` — its population crossed a band;
/// - `infra` — its works changed;
/// - `sentries` — the sentries its Doctrine wants;
/// - `above` — its bank reached the cheapest price it could not pay, or
///   `infra_bill` became payable in every color.
///
/// A berth clearing and minerals landing ask it directly, as before.
/// **Where a center's economy tick interval stands** (T-95).
///
/// The economy step (the `$` faucet, mining, growth) is a rate over an
/// interval. A band crossing inside an interval advances it by `partial`
/// years; the tick then advances the remainder, `cycle_years − partial`, so an
/// interval with no crossing is advanced by exactly `cycle_years` as before.
#[derive(Clone, Copy, Debug, Default)]
struct EconClock {
    /// Years of the current interval already advanced by crossings.
    partial: f64,
    /// When the next `ProductionTick` fires.
    next_tick: f64,
    /// Bumped each time a crossing is scheduled; a crossing event carrying an
    /// older value is stale.
    generation: u64,
}

#[derive(Clone, Copy, Debug)]
struct Declined {
    saving: bool,
    events: (u64, u64, usize, u64, usize, u64, u64),
    level: BandTier,
    infra: Price,
    sentries: u32,
    above: Price,
    infra_bill: [Price; 3],
}

/// **What a Design's hull is paid in** — the share of its price in each
/// synthesized material, `Material::REFINED` order (Red, Green, Blue, apex);
/// the rest of the price is basics, drawn as every build draws them.
///
/// The author's ruling: *tier 1 and 2 cards cost CMY minerals only; tier 3 is
/// super-dominated; every win condition is conditioned on apex*, and a card's
/// cost in supers **is** what its Design and Doctrine writes do to production
/// orders — the two are interchangeable. So a tier-3 card does not debit a
/// bank of supers when it is played; it writes a Design whose hulls are made of
/// them, and every yard that builds one pays in them from then on.
///
/// The hull's mass is still its whole price (R-O57): a bill says what the
/// kilotons are, not how many there are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DesignBill {
    /// Shares of the price, each in `[0, 1]`, summing to at most `1`.
    pub refined: [f64; 4],
}

impl DesignBill {
    /// Paid in basics alone — every Design until a card writes otherwise.
    pub const BASICS: DesignBill = DesignBill { refined: [0.0; 4] };

    /// A bill from any four shares: negatives are floored at zero and the set
    /// is scaled down to sum to one if it sums to more. A card's write is
    /// coerced, never rejected (`Order::coerce`).
    pub fn coerced(refined: [f64; 4]) -> Self {
        let mut r = refined.map(|x| if x.is_finite() { x.max(0.0) } else { 0.0 });
        let sum: f64 = r.iter().sum();
        if sum > 1.0 {
            r = r.map(|x| x / sum);
        }
        DesignBill { refined: r }
    }

    pub fn is_basics(&self) -> bool {
        self.refined.iter().all(|&x| x <= 0.0)
    }

    /// Split `price` into the part owed in each refined material and the part
    /// owed in basics. A basics-only bill returns `price` itself as the basic
    /// part, so a card-free build pays exactly what it always has.
    pub fn split(&self, price: Price) -> ([Price; 4], Price) {
        if self.is_basics() {
            return ([Price::ZERO; 4], price);
        }
        let refined = self.refined.map(|x| price * x);
        let owed = refined.iter().fold(Price::ZERO, |a, &b| a + b);
        (refined, (price - owed).max(Price::ZERO))
    }
}

impl Roster {
    /// Add a design. Idempotent; keeps the list sorted so iteration is stable.
    pub fn unlock(&mut self, hull: HullType, class: Class) {
        if let Err(at) = self.unlocked.binary_search(&(hull, class)) {
            self.unlocked.insert(at, (hull, class));
        }
    }

    pub fn has(&self, hull: HullType, class: Class) -> bool {
        self.unlocked.binary_search(&(hull, class)).is_ok()
    }

    /// Can this empire build *any* design of this hull type?
    pub fn has_hull(&self, hull: HullType) -> bool {
        self.unlocked.iter().any(|&(h, _)| h == hull)
    }

    /// The first unlocked class for `hull`, if any — what a build order uses
    /// when doctrine names a hull but not a specific design.
    pub fn class_for(&self, hull: HullType) -> Option<Class> {
        self.unlocked.iter().find(|&&(h, _)| h == hull).map(|&(_, c)| c)
    }

    pub fn designs(&self) -> &[(HullType, Class)] {
        &self.unlocked
    }

    /// **Set what a Design is paid in** — a Design write, permanent like every
    /// other (Design never goes stale). Writing the basics bill removes the
    /// entry, so a roster reads the same whichever way it got there.
    pub fn set_bill(&mut self, hull: HullType, class: Class, bill: DesignBill) {
        let key = (hull, class);
        match self.bills.binary_search_by(|(k, _)| k.cmp(&key)) {
            Ok(at) if bill.is_basics() => {
                self.bills.remove(at);
            }
            Ok(at) => self.bills[at].1 = bill,
            Err(_) if bill.is_basics() => {}
            Err(at) => self.bills.insert(at, (key, bill)),
        }
    }

    /// What this Design is paid in: the written bill, or basics alone.
    /// The bill every Design's twin is paid in, if this empire has twins.
    pub fn twin(&self) -> Option<DesignBill> {
        self.twin
    }

    pub fn set_twin(&mut self, bill: Option<DesignBill>) {
        self.twin = bill;
    }

    pub fn bill_for(&self, hull: HullType, class: Class) -> DesignBill {
        let key = (hull, class);
        self.bills.binary_search_by(|(k, _)| k.cmp(&key)).map_or(DesignBill::BASICS, |at| self.bills[at].1)
    }

    pub fn len(&self) -> usize {
        self.unlocked.len()
    }

    pub fn is_empty(&self) -> bool {
        self.unlocked.is_empty()
    }
}

/// The ratified per-hull geometry (`Hyades_mineral_cost_curve.md` §2.3) — the
/// four numbers that turn a mineral price into a ship.
///
/// **These are spec-ratified, not MC-tuned.** `η` comes from §2.2's role×size
/// sphericity table and `τ` from §2.3's thickness solve; the two
/// `V_reserved` terms are §2.3's ratified role constants. None of them is a
/// free parameter for a search to move — they are what the Band ladders
/// *are*, and moving one without re-deriving the whole Bands breaks the tie
/// `F_mass = F_cost^(3/2)` that R-MC15 ratified.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HullGeometry {
    /// **`η`** — shape efficiency, §2.2. A General Systems Vehicle is a literal
    /// sphere (`1.000`, the anchor the other nine are measured against); every
    /// other hull needs more skin for the same volume, so its cost buys less
    /// ship.
    pub shape_efficiency: f64,
    /// **`τ`** — absolute shell thickness. Rises `Limited < Medium < General`
    /// within a role and by role `Systems < Contact < Offensive`, the second
    /// being the armor statement expressed as geometry rather than as a combat
    /// constant (design law #2).
    pub shell_thickness: Length,
    /// **`a_role`** — the absolute engine/crew/avionics core every hull of this
    /// role carries regardless of size. It is what makes a Limited hull's hold
    /// nearly all core and almost no cargo *as a result* rather than as a
    /// special case.
    pub reserved_core: Volume,
    /// **`b_role`** — the role's own volume-proportional payload: weapons,
    /// magazines, armor backing, sensor arrays. It is what stops an Offensive
    /// hull becoming a freighter simply by being large.
    pub reserved_payload_fraction: f64,
}

// §2.3's thickness ladder, Systems row, and the per-role multipliers on it.
//
// **Written to full precision, not to the spec table's four decimals.** These
// are not free constants: §2.3 *solves* them from the ratified cost and the
// ratified hold, `τ = (cost·η + hold)^(1/3) − hold^(1/3)`, so a rounded value
// misses its whole Band. At four decimals the Medium hull's hold came out
// 0.9977 kt against a `Band I` of 1.000 — 0.2% low, and enough to make a
// Colonizer unable to carry a colony seed defined at exactly that whole Band. The
// whole Bands are what the numbers are *for*; carry them at full width.
//
// They reproduce the whole Bands at the **ratified cost ladder** (1 : 1/10 : 1/50).
// A config that moves `medium_fleet_size` without moving the mass ladder has
// broken `F_mass = F_cost^(3/2)`, and the hold drifts off its whole Band — which is
// the tie being visible rather than a bug.
const TAU_LIMITED: f64 = 0.027_003_351_217_540_383;
const TAU_MEDIUM: f64 = 0.031_654_111_594_258_35;
const TAU_GENERAL: f64 = 0.032_988_014_798_952_3;
const TAU_CONTACT: f64 = 1.8;
const TAU_OFFENSIVE: f64 = 3.0;

impl HullType {
    /// Every hull type, in declaration order. Iterated rather than matched
    /// wherever a check must cover all ten, so a new variant cannot slip past
    /// it silently — [`SimConfig::hull_ladder_fault`] is the one that matters,
    /// because the hull it misses is the one that puts a NaN in hashed state.
    pub const ALL: [HullType; 10] = [
        HullType::LimitedSystems,
        HullType::MediumSystems,
        HullType::GeneralSystems,
        HullType::LimitedContactVehicle,
        HullType::LimitedContactUnit,
        HullType::GeneralContactVehicle,
        HullType::GeneralContactUnit,
        HullType::LimitedOffensive,
        HullType::RapidOffensive,
        HullType::GeneralOffensive,
    ];

    /// This hull's ratified geometry (§2.3). The table is written out rather
    /// than computed so that every one of the ten hulls is greppable and a new
    /// variant cannot inherit a neighbor's shell by accident.
    pub const fn geometry(self) -> HullGeometry {
        use HullType::*;
        let (eta, tau, core, payload) = match self {
            // Systems — roundest, thinnest-skinned, and the only role whose
            // reserved volume does not scale: cargo *is* its payload, which is
            // what makes its hold ladder purely geometric and makes it the row
            // §2.3 solves the ladder on.
            LimitedSystems => (0.86, TAU_LIMITED, 0.079, 0.00),
            MediumSystems => (0.98, TAU_MEDIUM, 0.079, 0.00),
            GeneralSystems => (1.000, TAU_GENERAL, 0.079, 0.00),
            // Contact — between Systems and Offensive on every axis, because
            // §2.3 derives it that way rather than fitting it.
            LimitedContactVehicle | LimitedContactUnit => (0.75, TAU_LIMITED * TAU_CONTACT, 0.132, 0.15),
            GeneralContactVehicle | GeneralContactUnit => (0.96, TAU_GENERAL * TAU_CONTACT, 0.132, 0.15),
            // Offensive — least round, thickest-skinned, largest reserve. The
            // `b` term is what zeroes a warship's hold at every size a warship
            // is actually built at.
            LimitedOffensive => (0.64, TAU_LIMITED * TAU_OFFENSIVE, 0.194, 0.45),
            RapidOffensive => (0.73, TAU_MEDIUM * TAU_OFFENSIVE, 0.194, 0.45),
            GeneralOffensive => (0.93, TAU_GENERAL * TAU_OFFENSIVE, 0.194, 0.45),
        };
        HullGeometry {
            shape_efficiency: eta,
            shell_thickness: Length::new(tau),
            reserved_core: Volume::new(core),
            reserved_payload_fraction: payload,
        }
    }

    /// **Absolute shell thickness `τ`** — the shell model's one geometric input
    /// (§2.3), and the thing that separates cost from capacity.
    ///
    /// Before T-56 this was the literal `1.0` subtracted inside
    /// `cargo_capacity`, which made "a Limited hull is all shell" a
    /// *definition* and left `medium_fleet_size` doing two jobs: since
    /// `r = sqrt(cost ratio)`, the price knob was also the hold knob, and
    /// `AGENTS.md` §2 lists the measurement artifacts that came of it. With a
    /// real `τ` the two are independent functions of one body — cost is the
    /// shell, capacity is the hold.
    pub const fn shell_thickness(self) -> Length {
        self.geometry().shell_thickness
    }

    /// Hull radius, solved from the price rather than square-rooted from it.
    ///
    /// §2 puts cost on the material actually bought, which is the **shell
    /// volume** shape-penalised by `η`:
    ///
    /// ```text
    /// cost · η = r³ − (r − τ)³ = 3τr² − 3τ²r + τ³
    /// ```
    ///
    /// a quadratic in `r` with the positive root
    ///
    /// ```text
    /// r = τ/2 + sqrt(12·τ·cost·η − 3τ⁴) / (6τ)
    /// ```
    ///
    /// **This supersedes `r = sqrt(cost / cost_Limited)`**, which was the
    /// constant-`τ` special case written as if it were the law — it reduces to
    /// `cost ≈ 3r²τ/η ∝ area` exactly when the thickness is held fixed, which
    /// is no longer true across roles or sizes.
    ///
    /// The discriminant goes negative only for a hull too cheap to be built at
    /// its own thickness (`4·cost·η < τ³`), which
    /// [`SimConfig::hull_ladder_fault`] rejects at construction — design law
    /// #16 makes a NaN here a fatal error, not a value. At the ratified ladder
    /// the tightest margin is the LOU's, at 24× clear.
    pub fn hull_radius(self, cfg: &SimConfig) -> Length {
        let g = self.geometry();
        let tau = g.shell_thickness.hull_units();
        let material = self.cost_fraction(cfg) * cfg.general_vehicle_cost * g.shape_efficiency;
        let disc = 12.0 * tau * material - 3.0 * tau * tau * tau * tau;
        Length::new(tau / 2.0 + disc.max(0.0).sqrt() / (6.0 * tau))
    }

    /// The hold's radius, `r − τ`, floored at zero.
    ///
    /// The floor is not a special case for small hulls — it is the statement
    /// that a hull whose skin is as thick as it is wide has no interior at all.
    pub fn hold_radius(self, cfg: &SimConfig) -> Length {
        (self.hull_radius(cfg) - self.shell_thickness()).max(Length::ZERO)
    }

    /// The hold's **volume**, `(r − τ)³` — the geometric quantity that sits on a
    /// whole Band (§2.3), as distinct from the cargo it can carry, which is this
    /// minus the role's `V_reserved` and is a mass.
    ///
    /// At the ratified ladder the Systems row lands on the whole Bands exactly:
    /// `Band Empty` 0.089, `Band I` 1.00, `Band II` 31.6.
    pub fn hold_volume(self, cfg: &SimConfig) -> Volume {
        self.hold_radius(cfg).cubed()
    }

    /// **The whole enclosed volume, `r³`** — shell plus interior, and the stock
    /// Production's objective integrates (`Hyades_production_tree.md` §6.1,
    /// R-PROD5).
    ///
    /// **Why the whole object and not the hold.** Fleet-years used to be taken
    /// in *mass*, and since R-O57 dry mass **is** mineral cost — so the metric
    /// was "minerals committed to hulls, integrated", which is exactly
    /// indifferent between one General hull and the ten Mediums its minerals
    /// would buy. **A metric that cannot tell those apart cannot express design
    /// law #3**, which is a claim about that very ratio. Volume can: measured on
    /// the shipped ladder (`examples/volume_ladder`), an equal-cost General
    /// fleet encloses **2.47×** a Medium one (Systems), **3.49×** (Offensive)
    /// and **1.90×** for Medium over Limited, where mass scores all three at
    /// 1.000 by construction.
    ///
    /// The *hold* would also work directionally and score consolidation higher
    /// still (2.63 / 5.19 / 2.06), and it is the wrong reading for a fleet:
    /// a Limited Offensive hull's interior is 0.0066 against a reserved core of
    /// 0.194, so its hold is entirely spoken for and its cargo is zero.
    /// **Scoring a warship by its hold scores it by the one thing a warship does
    /// not have.** The shell is armor, not waste, and `r³` counts it.
    ///
    /// The decomposition is exact and worth keeping in view:
    /// `r³ = η · shell_mass + hold`. The first term is the ladder price times a
    /// shape efficiency — i.e. the old mass objective's basis — and the second
    /// is the part that grows as `cost^(3/2)`. **Volume-years is mass-years plus
    /// the interior.**
    pub fn hull_volume(self, cfg: &SimConfig) -> Volume {
        self.hull_radius(cfg).cubed()
    }

    /// The **shell's** volume, `r³ − (r − τ)³` — the material actually bought,
    /// and therefore (L6/R-O57) the hull's cost and its dry mass.
    ///
    /// Now genuinely the inverse of [`hull_radius`](Self::hull_radius): this
    /// times `1/η` reproduces the cost that produced the radius, and
    /// `the_shell_model_round_trips_cost_through_geometry` pins it.
    pub fn shell_volume(self, cfg: &SimConfig) -> Volume {
        self.hull_radius(cfg).cubed() - self.hold_volume(cfg)
    }

    /// **Reserved volume** — `a_role + b_role · V` (§2.3): the engine/crew core
    /// plus the role's own scaling payload, both deducted from the hold before
    /// anything can be carried.
    pub fn reserved_volume(self, cfg: &SimConfig) -> Volume {
        let g = self.geometry();
        g.reserved_core + self.hull_radius(cfg).cubed() * g.reserved_payload_fraction
    }

    /// **Volume this hull's Design gives to drive** (R-MC16, T-96) — a share of
    /// what is left of the hold after the role's core, and therefore volume that
    /// is *not* hold.
    ///
    /// R-MC16 ratified the shape: *"Volume sets the ENG-slot ceiling a hull can
    /// mount; realized thrust is a Design quantity drawn from `b_role · V` and
    /// paid for in minerals."* This is that quantity. It comes out of the usable
    /// interior rather than out of `V` because a slot lives in the hold and not
    /// in the skin — §2.3's formula writes `b_role · V`, and the difference is
    /// second-order at every whole Band but the Limited one, where `V` would put
    /// engines inside the shell.
    ///
    /// **It is charged three times**, which is what makes it a trade rather
    /// than an upgrade: it is volume not spent on cargo, mass to be
    /// accelerated, and — because cost *is* dry mass (R-O57, design law #11) —
    /// minerals at the yard.
    pub fn drive_volume(self, cfg: &SimConfig) -> Volume {
        let interior = (self.hold_volume(cfg) - self.reserved_volume(cfg)).max(Volume::ZERO);
        interior * cfg.drive_volume_fraction
    }

    /// **Thrust-producing mass**, `δ · shell + ρ · V_drive` (T-96).
    ///
    /// Two terms, and the first is why a Limited hull still flies. `δ` is the
    /// share of a hull's own *structure* that is drive — nozzles, plumbing,
    /// radiators, the parts of a ship that are engine and hull at once — so it
    /// is already inside the shell mass and is **not** added to it. The second
    /// is the drive a Design mounts in the hold, which is.
    ///
    /// Without the structural term a volumetric law is not merely unbalanced,
    /// it is **degenerate**: a Limited Contact Vehicle's reserved core (0.138)
    /// exceeds its whole hold (0.026), so its usable interior is zero, its drive
    /// would be zero, and **a scout would never move.** Measured across the
    /// ladder, dropping `δ` to zero takes an LCV from 0.91 g to nothing and an
    /// LSV from 1.00 g to 0.06 g.
    pub fn drive_mass(self, cfg: &SimConfig) -> Kilotons {
        let structural = hull_shell_mass(self, cfg) * cfg.structural_drive_fraction;
        structural + Kilotons::new(self.drive_volume(cfg).hull_units_cubed() * cfg.cargo_unit_size)
    }

    /// Cargo capacity **as a mass** (R-O58) — [`Kilotons`], the same unit as
    /// minerals, population, biosphere and the hull itself (L6). Typed rather
    /// than a bare `f64` because it is consumed by an acceleration term, which
    /// needs a mass and nothing else (§4, R-O66).
    ///
    /// ```text
    /// capacity = max(0, hold − V_reserved) · cargo_unit_size
    /// ```
    ///
    /// The whole Band is the **hold**; `V_reserved` is the role deduction on top
    /// of it, and [`SimConfig::cargo_unit_size`] is the one density that turns a
    /// volume into a mass. Three consequences, all of them §2.3's and none of
    /// them special-cased here:
    ///
    /// - **`max(0, ·)` is reached honestly.** A Limited Contact or Offensive
    ///   hull, and a Rapid Offensive one, have a reserve larger than their
    ///   whole hold, so they carry exactly nothing — the *capability* half of
    ///   roles §4's permissive rule, a fact rather than a competence penalty.
    /// - **A Limited Systems hull carries a little**, ~0.010 kt: a scout's
    ///   sample locker, because its core eats 88% of a `Band Empty` hold.
    /// - **A General Offensive Unit still carries ~2.2 kt** — troops, ordnance,
    ///   prize crews — so "Offensive has little to zero cargo" is size-dependent
    ///   rather than a flat zero.
    ///
    /// **The normalizer is gone.** Capacity used to be `(r − 1)³` scaled against
    /// a fixed reference radius `√3`, which made `cargo_unit_size` the hold of a
    /// hull no ladder actually produced and put a derived quantity in a
    /// denominator — the shape of four of the measurement artifacts in
    /// `AGENTS.md` §2. A hold is now a volume and a density converts it.
    ///
    /// **This supersedes the abstract 0 / 1 / 2 unit count** of
    /// `Hyades_vehicle_roles.md` §6. That ladder was confirmed, but as a *unit
    /// count*, and a unit count is not a mass — read as one it puts contents on
    /// a near-linear ladder while the shell model puts them on a cubic one. What
    /// survives is its ordinal content: each larger hull carries strictly more.
    /// The magnitudes are geometry now (R-O64).
    pub fn cargo_capacity(self, cfg: &SimConfig) -> Kilotons {
        // **Drive is a third reservation** (T-96), taken after the role's core
        // and before anything can be carried. Deliberately deducted here and
        // not from [`Self::hold_volume`]: the *hold* is what sits on a whole Band
        // (R-MC15's `F_mass = F_cost^(3/2)` tie is a claim about it), so the
        // whole Bands must not move because a Design mounted a bigger engine.
        let usable = self.hold_volume(cfg) - self.reserved_volume(cfg) - self.drive_volume(cfg);
        Kilotons::new(usable.max(Volume::ZERO).hull_units_cubed() * cfg.cargo_unit_size)
    }

    /// **The largest founding population this hull could deliver** — the people
    /// its hold holds.
    ///
    /// Since T-64 this is the hold mass itself, with no conversion: settlers
    /// are a mass and a hold is a mass, so the "capacity in Bands" step was
    /// converting a number into its own logarithm and back.
    ///
    /// A *capacity*, not a load: what actually flies is this capped at the
    /// target's carrying capacity, because a seed above `K` crashes rather than
    /// settling (T-56 stage 4). The ladder makes the capacities `Band Empty` /
    /// `Band I` / `Band II` for Limited / Medium / General.
    pub fn colony_seed_capacity(self, cfg: &SimConfig) -> Kilotons {
        Kilotons::new(self.hold_volume(cfg).hull_units_cubed() * cfg.cargo_unit_size)
    }

    /// Mineral cost as a fraction of `SimConfig::general_vehicle_cost` — the
    /// **anchor** the geometry is solved from, not a consequence of it.
    ///
    /// The General hull is the unit; `medium_fleet_size` and
    /// `limited_fleet_size` are the `Band I → II` and `Band Empty → I` steps of
    /// the ratified cost ladder (§2.6, R-MC15), so this is `1 : 1/10 : 1/50`.
    fn cost_fraction(self, cfg: &SimConfig) -> f64 {
        use HullType::*;
        match self {
            GeneralSystems | GeneralContactVehicle | GeneralContactUnit | GeneralOffensive => 1.0,
            MediumSystems | RapidOffensive => 1.0 / cfg.medium_fleet_size,
            LimitedSystems | LimitedContactVehicle | LimitedContactUnit | LimitedOffensive => {
                1.0 / cfg.limited_fleet_size
            }
        }
    }
}

/// Which [`HullType`] the baseline autopilot builds for each [`Role`]
/// (`Hyades_vehicle_roles.md` §4's eligibility notes) — a concrete,
/// flagged-placeholder choice among what's *eligible*, not dictated by spec:
/// Scout → LSV, **unarmed by default** (T-121 — the armed Contact hull is
/// locked behind the Warfare card, so no seat flies one unless it is played);
/// Colonizer → MSV (cheapest hull that clears the confirmed 1-pop-cargo
/// floor, §4.2/R-V9); Miner → LSV (spec: "any Systems Vehicle," and the
/// engine already deposits extraction into the outpost's own stockpile, so a
/// Limited miner needs no cargo, §4.3); Freighter → MSV (spec: MSV/GSV,
/// picking the cheaper).
pub fn role_hull_type(role: Role) -> HullType {
    match role {
        Role::Scout => HullType::LimitedSystems,
        Role::Colonizer => HullType::MediumSystems,
        Role::Miner => HullType::LimitedSystems,
        Role::Freighter => HullType::MediumSystems,
        // **The cheapest Contact hull** (T-113, rebased at T-121). §8.6
        // measured why this matters more than anything else about a picket:
        // denial bought with a *colonizer* loses under Warfare's own objective
        // by arithmetic — `ΔW = −k(1 − w_0A)` with `Σ_j w_0j = 1` — whatever
        // the placement. An LCV costs `1/limited_fleet_size` of a General hull
        // against a Medium colonizer's `1/medium_fleet_size`, so the trade
        // stops being one-for-one and starts being one-for-many.
        //
        // It was `LimitedOffensive` until T-121. The two share a cost tier
        // (`cost_fraction`), so the price the §8.6 arithmetic runs on did not
        // move; what changed is that the whole Contact family is now one
        // locked family with one key — the Warfare card — where an Offensive
        // hull sitting beside an unarmed default was a second, keyless door.
        Role::Picket => HullType::LimitedContactVehicle,
        // The missile sentry (T-139): built only once the card writes
        // `sentry_ratio`, so this is the shell a Sentry stands in.
        Role::Sentry => HullType::LimitedOffensive,
        Role::Reserve | Role::Scrapped => HullType::LimitedSystems, // inert; value unused
    }
}

// The two constants this block used to hold — `REFERENCE_MEDIUM_RADIUS` (√3)
// and `UNIT_SHELL_THICKNESS` (1.0) — are **deleted by T-56 stage 3c.** Both
// were consequences of a geometry that no longer exists: capacity was
// `(r − 1)³` normalized against a fixed reference radius, so the shell
// thickness was a literal `1` and `cargo_unit_size` was the hold of a hull no
// ladder actually produced. Thickness is now a ratified per-hull quantity
// (`HullType::geometry`) and capacity is a volume times a density, so there is
// no normalizer left to put a derived quantity in a denominator — which is
// what four of the measurement artifacts in `AGENTS.md` §2 had in common.

// `FOUNDING_INFRA_AT_MEDIUM` is **deleted (R-O77 closed)**. It was the anchor a
// subsidised founding rate scaled from: a Medium hull cost 0.1 minerals and
// became a Band of infrastructure the ladder charges 1.0 for, so founding
// conjured 10× the mass that was spent. There is no rate any more — a hull's
// mass *is* the infrastructure it becomes, which is what design law #11 said
// all along.

/// **The infrastructure ladder — priced in minerals, on the mineral ladder
/// (R-O80 closed).**
///
/// Infrastructure is bought with minerals, so its whole Bands are the *cost* ladder's
/// whole Bands: **`Infra I` costs `minerals I`**, whole Band for whole Band. `general_vehicle_cost`
/// is cost `Band II` (§2.6), which anchors the rest through the ratified
/// factors `5, 10, 20, 40`:
///
/// | whole Band | minerals to be at it | step from the whole Band below |
/// |---|---|---|
/// | `Empty` | 0.02 | — |
/// | `I` | 0.10 | 0.08 |
/// | `II` | 1.00 | 0.90 |
/// | `III` | 20.0 | 19.0 |
/// | `IV` | 800 | 780 |
///
/// **This replaces `round(infra) + 1`**, which charged 1 / 2 / 3 / 4 — a linear
/// count of Band *numerals*, and the last Band-additive quantity in the engine.
/// It arrived in the initial import with no derivation beyond its doc line
/// ("infrastructure upgrades cost minerals equal to the target level") and
/// survived because `Band` still had an `Add`.
///
/// The shape of the economy changes with it: the first two whole Bands get an order
/// of magnitude cheaper and `Band III` becomes a real investment rather than
/// three minerals. That is what a multiplicative ladder means — and it is why
/// the correspondence with hull prices is *exact*. The whole Bands **are** the hull
/// costs (`Limited` 0.02, `Medium` 0.10, `General` 1.00), so a recycled hull
/// buys precisely the infrastructure its minerals would have bought, and
/// [`Simulation::founding_infra`] needs no separate rate.
/// The cost ladder's anchor for this configuration: minerals at cost `Band I`,
/// one step below `general_vehicle_cost` (which §2.6 puts at `Band II`).
///
/// This is the one runtime parameter the ladder takes. Everything else about it
/// is the ratified `COST_LADDER`, carried on the `Qty<Cost>` type itself.
#[inline]
/// **`u = min(1, P / P_req(I))`** for a stock `I` and a population `P` — the
/// staffing factor as a pure function, so a decision can price a stock it does
/// not hold yet (T-108). `1.0` for an empty stock.
fn staffing_of(infra: Price, pop: Kilotons, cfg: &SimConfig) -> f64 {
    if infra <= Price::ZERO {
        return 1.0;
    }
    let p_req = infra.mass_at_same_band_from(cost_anchor(cfg));
    if p_req <= Kilotons::ZERO {
        return 1.0;
    }
    (pop.kilotons() / p_req.kilotons()).clamp(0.0, 1.0)
}

fn cost_anchor(cfg: &SimConfig) -> f64 {
    cfg.general_vehicle_cost / units::COST_LADDER[1]
}

/// **Workable veins in a deposit** — `N(S) = veins_per_band^(band(S) − 1)`
/// (`Hyades_industry.md` §4.2, T-71).
///
/// Two miners cannot work the same vein, so capacity beyond the first must open
/// another one and the best veins go first. That makes extraction *sublinear* in
/// crew — Lanchester's lesson with the sign reversed, because sites are
/// exclusive where fire concentrates. But **crowding is relative to the body**:
/// a bigger deposit has more veins, so `n` miners crowd a pebble and rattle
/// around a seam.
///
/// | deposit | mass | `N` |
/// |---|---|---|
/// | `Band I` | 1 kt | 1 |
/// | `Band II` | 31.6 kt | 10 |
/// | `Band III` | 2,828 kt | 100 |
/// | `Band IV` | 715,500 kt | 1,000 |
///
/// Floored at one: a body always has somewhere to put the first miner, and the
/// `Band Empty` floor (design law #11) means `band()` never returns a magnitude
/// that would drive this to zero.
fn veins(deposit: Kilotons, cfg: &SimConfig) -> f64 {
    let band = deposit.in_bands().bands();
    // `veins_per_band` below 1 would make `powf` of a negative exponent diverge
    // and put an infinity into a quantity the simulation divides by — design
    // law #16 says an infinity is a fatal value, not a small one, because it
    // becomes a NaN in one subtraction. Clamped at the edge rather than checked
    // at every call site.
    let per_band = cfg.veins_per_band.max(1.0);
    transcendental::pow_fast(per_band, band - 1.0).clamp(1.0, MAX_VEINS)
}

/// Ceiling on the vein count, and therefore on any crew derived from it.
///
/// Not a design constant — `Hyades_industry.md` §4.2's ladder tops out at 1,000
/// for `Band IV`, four orders below this. It exists so that a mis-set
/// `veins_per_band` produces an absurd number rather than an unbounded one: a
/// crew is allocated as hulls, so an unclamped `N` is an allocation loop, not a
/// wrong answer.
const MAX_VEINS: f64 = 1.0e7;

/// **Work performed at a site** — `W(n, S) = N(S)^(1−β) · n^β` for `n ≤ N(S)`
/// (`Hyades_industry.md` §4.3, T-71).
///
/// `n` is **extraction capacity in miner-equivalents**: hulls on station for an
/// outpost, infrastructure allocated to extraction for a colony, and the whole
/// point of the shape is that it is *one law for both*. §4.4 is explicit that an
/// asymmetry here would make "outpost or colony?" a question about rate shape
/// when it should be a question about commitment.
///
/// Three properties, and they are why this shape rather than a bare `n^β`:
///
/// - **A full crew pays linearly in richness.** `W(N, S) = N`, so a `Band IV`
///   body worked by its thousand miners yields a thousand times a `Band I`
///   body's one.
/// - **A large crew on a rich rock is rational.** On `Band IV` one miner does
///   `W = 31.6` and a thousand do `W = 1000`.
/// - **A poor rock saturates at once.** On `Band I`, `N = 1` and the second
///   miner adds nothing.
///
/// **Past `N` this is flat, and that is a placeholder** (R-IND9). §4.3 says the
/// marginal miner beyond `N` gets the *floor grade* rather than zero — there is
/// always more poor ore — so the cap should be a knee and not a wall. Flat is
/// the cheaper of the two candidates §4.3 lists and it matters only for absurd
/// crews; R-IND9 is open and says to settle it by what reads better in a log.
fn extraction_work(capacity: f64, deposit: Kilotons, cfg: &SimConfig) -> f64 {
    let n_veins = veins(deposit, cfg);
    let n = capacity.clamp(0.0, n_veins);
    if n <= 0.0 {
        return 0.0;
    }
    let beta = cfg.crowding_beta;
    transcendental::pow_fast(n_veins, 1.0 - beta) * transcendental::pow_fast(n, beta)
}

/// **The share of a deposit's veins a crew effectively works** — `W(n,S)/N(S)`,
/// which reduces to `(n/N)^β` (T-71, R-IND19).
///
/// This is the form the engine multiplies the stock by, and it is **not** what
/// §4.3 writes. §4.3 gives `extraction = ε · S · W`, and that double-counts the
/// deposit: `W` rises with `N` and `N` rises with `S`, so output would go as
/// richness *squared*. Concretely, at `ε = outpost_mining_fraction` a full crew
/// on a `Band III` body would lift **307% of everything present** in one tick —
/// the opposite of §4.3's own "output tracks the stock, so a body depletes
/// asymptotically rather than cliff-edging".
///
/// **Every ratio §4.3 asserts survives the normalization**, because dividing by
/// `N` is a change of scale that `ε` absorbs, and §4.3's claims are all about
/// ratios:
///
/// - *"one miner does `W = 31.6` and a thousand do `W = 1000` — 31.6x the ore
///   for 1000x the hulls"* on `Band IV`: here `(1/1000)^½ = 0.0316` against
///   `(1000/1000)^½ = 1`. **The same 31.6x.**
/// - *"a full crew pays linearly in the deposit's richness"*: a full crew takes
///   `ε·S` on every body, and `S` is the richness. Linear, once.
/// - *"a poor rock saturates immediately"*: on `Band I`, `N = 1`, so the second
///   miner is clamped away and adds nothing.
///
/// So the disagreement is confined to the absolute scale, which was never
/// measured either way (R-IND18), and the engine takes the reading that keeps a
/// body finite. **R-IND19** carries the spec correction.
fn crowding_factor(capacity: f64, deposit: Kilotons, cfg: &SimConfig) -> f64 {
    extraction_work(capacity, deposit, cfg) / veins(deposit, cfg)
}

/// **One miner-equivalent of extraction capacity, in kilotons** (T-71).
///
/// §4.3 says `n` counts "miner hulls on station **plus** units of
/// Infrastructure allocated to extraction", which only type-checks if the two
/// are commensurable — and under R-O57 they already are, because dry mass *is*
/// mineral cost. So the unit is **a miner hull's own mass**: the baseline
/// autopilot mines with `LimitedSystems`, one hull is one unit by construction,
/// and a colony's infrastructure converts at the same rate rather than at a
/// second constant nobody could calibrate.
///
/// Defining it this way is what makes §4.4's "one law, two ways to buy
/// capacity" literally one law instead of two laws that resemble each other.
fn miner_equivalent(cfg: &SimConfig) -> f64 {
    hull_cost(HullType::LimitedSystems, cfg).kilotons().max(1e-12)
}

/// **How many berths a yard has — the *quantity* axis** (`Hyades_industry.md`
/// §3.2, re-derived at R-O88).
///
/// ```text
/// slips(u) = 1 + floor(u / infra_per_slip)
/// ```
///
/// where `u` is the **fabrication share of the center's infrastructure stock**.
/// Linear in the stock and therefore genuinely unbounded — which is what §3.2
/// asks for and what the engine did not do until now.
///
/// ~~`slips(F) = 1 + floor(F / F_slip)`~~ read the *rate*, and T-74 had made the
/// rate a Michaelis–Menten hyperbola bounded by `fab_cap`. So the axis was
/// bounded by `fab_cap / slip_throughput = 2` — **closed, not short**: a yard
/// standing on 10¹² kt of infrastructure still had two berths, and homeworlds
/// are *generated* at whole Band II, already past the only step it had (R-O88).
///
/// **Quantity here, quality in [`Simulation::berth_rate`].** That split is the
/// whole of R-O88's fix: `fab_cap` now bounds what *one berth* can do, so §6.3's
/// per-planet ceiling becomes a per-berth ceiling and §5.3's tree table reads
/// directly — **Production buys fast berths, Expansion buys many slow ones** —
/// with neither tree capped on the axis the other is strong in. A planet's total
/// is `slips × berth_rate`, unbounded in the stock, exactly as "an empire scales
/// by holding more worlds *and* by building more yard" requires.
///
/// **The `1 +` is still load-bearing**, for the same reason as before: a center
/// always has at least one berth, and `t_build` is floored by `t_lead + m /
/// fab_cap` rather than divided down by a berth count that could reach zero.
fn slips(fabrication_stock: f64, cfg: &SimConfig) -> usize {
    let per_slip = infra_per_slip(cfg).max(1e-12);
    1 + (fabrication_stock / per_slip).floor().max(0.0) as usize
}

/// **The infrastructure stock one berth occupies, in kilotons** — *derived, not
/// tuned*: a slipway is sized like the smallest hull it can lay down, so it is
/// one Limited Systems hull.
///
/// This replaces `SimConfig::slip_throughput`, which under R-O88 has no job
/// left: its old meaning ("one slip's throughput, kt/yr") is now what `fab_cap`
/// bounds, and §3.3's approved turnaround schedule is stated in terms of that
/// bound. Deriving the berth size from the hull ladder rather than storing a
/// second constant follows R-O57's rule — where two numbers must agree, keep
/// one.
///
/// **Placeholder anchor** (R-O88): the *form* is the ratified part, the choice
/// of the Limited hull as the unit is not. It is picked so a whole Band-I center keeps
/// exactly the two berths it had before this landed.
#[inline]
fn infra_per_slip(cfg: &SimConfig) -> f64 {
    hull_cost(HullType::LimitedSystems, cfg).kilotons()
}

/// **The knee of the rate curve: one infrastructure whole Band's worth of works, as
/// one employment's share of it** (T-74).
///
/// `infra_price_at_band(1)` is what standing at whole Band I costs — the same number a
/// Medium hull costs (R-O80) — and a default allocation splits the stock three
/// ways. So a whole Band-I center with no works cards played has `u = half` in every
/// employment, sits exactly at half its ceiling, and reproduces the flat
/// constants T-68 and the mining model shipped.
///
/// **That is the anchor and it is the whole calibration.** No number here was
/// fitted to a run; the curve pivots about the configuration that was already
/// ratified, so what T-74 changes is the *shape* around that point rather than
/// the point itself.
fn works_knee(cfg: &SimConfig) -> f64 {
    infra_price_at_band(1, cfg).kilotons() / 3.0
}

/// **A planet's rate for one employment, from its infrastructure** (T-74,
/// `Hyades_industry.md` §6.3).
///
/// ```text
/// u_e    = infra · alloc_w[e] / Σ alloc_w      // this employment's share of the stock
/// rate_e = cap_e · u_e / (u_e + half_e)        // saturating, per planet
/// ```
///
/// **A Michaelis–Menten hyperbola, chosen because its two parameters are exactly
/// the two axes the trees are meant to differ on** — which is why one curve can
/// carry the tall/wide distinction instead of it being imposed:
///
/// - `cap_e` is the **asymptote**, the highest rate this planet can ever reach.
///   **Production raises it** — §5.2's "the highest peak per planet".
/// - `half_e` is the **knee**, the stock at which you are halfway there, so the
///   initial slope is `cap_e / half_e`. **Growth and Expansion lower it** —
///   "better efficiency per kilotonne invested".
///
/// A Production world climbs slowly toward a distant ceiling; an Expansion world
/// reaches most of a nearer one almost at once. Neither is a special case.
///
/// **The ceiling is per planet and the empire total is not capped**, which is
/// why Expansion's cheap low-ceiling works are a strategy rather than a
/// handicap, and why slips growing linearly in `F` (§3.2) does not contradict a
/// bounded `F`: the bound is per yard, and an empire has many yards.
///
/// `cap` and `half` from [`cards::Works`] are **multipliers on the base
/// constants**, base `1.0`, so an empire that has played no works card sits
/// exactly on the shipped curve.
fn employment_stock(infra: Price, works: &cards::Works, e: cards::Employment) -> f64 {
    infra.kilotons() * works.alloc_share(e)
}

fn employment_rate(infra: Price, works: &cards::Works, e: cards::Employment, base_cap: f64, base_half: f64) -> f64 {
    let u = employment_stock(infra, works, e);
    if u <= 0.0 {
        return 0.0;
    }
    let cap = base_cap * works.cap[e.index()];
    let half = (base_half * works.half[e.index()]).max(1e-12);
    cap * u / (u + half)
}

/// **The works bill for a center's next whole Band, split by color** (T-73,
/// `Hyades_industry.md` §5.1/§6.3).
///
/// ```text
/// total   = infra_step_price(stock) / eta_works      // Design, multiplicative
/// bill[c] = total · mix_w[c] / Σ mix_w               // additive-weight share
/// ```
///
/// **This is the mechanism that makes the galaxy's mineral distribution bite on
/// development.** Until now the field bit only on card costs, and T-62 made it
/// log-normal — so which colors a homeworld sits near was an enormous, almost
/// unexpressed fact about a game. A works bill is payable *in named colors*, so
/// a Yellow-poor empire genuinely cannot take the Yellow route however rich it
/// is in total.
///
/// **A mix card can never lower the total** (§5.4/§6.4): `mix_w` is a *share* of
/// a bill only `eta_works` sets, so moving weight between colors moves where
/// the bill lands and nothing else. The orthogonality is structural — not a rule
/// anyone has to remember in review — and `a_mix_card_cannot_change_the_total`
/// asserts it.
///
/// One function, read by both the decision and the build, because the two
/// disagreeing is this repo's recurring failure: `mining_pair_cost` carries a
/// comment begging them to agree, and `settlers_by_hull` exists because they
/// once did not.
fn works_bill(step: Price, works: &cards::Works) -> [Price; 3] {
    let total = step / works.eta_works.max(1e-12);
    let mut bill = [Price::ZERO; 3];
    for (i, &c) in Basic::ALL.iter().enumerate() {
        bill[i] = total * works.mix_share(c);
    }
    bill
}

/// Can this bank pay a color-split bill? **Every color, not the total** —
/// which is the whole content of T-73.
fn can_pay_bill(bank: &Minerals, bill: &[Price; 3]) -> bool {
    Basic::ALL.iter().enumerate().all(|(i, &c)| Price::new(bank.get_basic(c)) + Price::new(1e-9) >= bill[i])
}

/// Pay a color-split bill. Assumes [`can_pay_bill`]; clamps at zero so a
/// rounding crumb cannot drive a color negative.
fn pay_bill(bank: &mut Minerals, bill: &[Price; 3]) {
    for (i, &c) in Basic::ALL.iter().enumerate() {
        let have = bank.get_basic(c);
        bank.add_basic(c, -(bill[i].kilotons().min(have)));
    }
}

/// **How much infrastructure a hold of minerals can actually be erected into**
/// (T-117) — and it is a **conjunction over the three colors**, not a total.
///
/// A whole Band is billed by color: `works_bill` splits it by `works.mix_share(c)`
/// and `can_pay_bill` tests every color separately. So minerals standing in a
/// hold erect only as much as their **scarcest** color allows, in ratio:
///
/// ```text
/// erectable = eta_works · min over c of ( aboard[c] / mix_share(c) )
/// ```
///
/// A hold that is all Cyan erects **nothing**, however much of it there is —
/// which is the same conjunction `Hyades_industry.md` §6.19c measured as the
/// mineral economy's binding constraint, applied at founding instead of at a
/// production decision. Treating the hold as a scalar total was the version
/// this replaces, and it let a single-color hold become infrastructure that no
/// center could have bought with the same minerals.
///
/// Returns what can be erected and what it consumes, so the caller can bank the
/// remainder. Mass is conserved: `consumed + remainder == aboard`.
fn erectable_from(aboard: &Minerals, works: &cards::Works) -> (Price, Minerals) {
    let mut limit = f64::INFINITY;
    for &c in Basic::ALL.iter() {
        let share = works.mix_share(c);
        if share <= 1e-12 {
            // A color the works do not want is not a constraint, and not a
            // contribution either — it stays in the bank.
            continue;
        }
        limit = limit.min(aboard.get_basic(c) / share);
    }
    if !limit.is_finite() || limit <= 0.0 {
        return (Price::ZERO, Minerals::default());
    }
    let mut consumed = Minerals::default();
    for &c in Basic::ALL.iter() {
        let want = limit * works.mix_share(c);
        consumed.add_basic(c, want.min(aboard.get_basic(c)).max(0.0));
    }
    // `eta_works` is what a Production card buys: the same minerals stand up as
    // more works. `works_bill` divides by it, so erecting multiplies.
    (Price::new(limit * works.eta_works.max(1e-12)), consumed)
}

/// The minerals it takes to *stand at* whole infrastructure whole Band `n`.
///
/// Public because whole Band 0 is the **floor** a colony is founded at when nothing
/// else sets its stock, and zero there is an absorbing state rather than a small
/// number (`Hyades_warfare_tree.md` §8.7) — so a harness asking whether a
/// Doctrine write aimed at the founding stock does anything has to compare
/// against this exact quantity rather than a reconstruction of it.
#[inline]
pub fn infra_price_at_band(n: usize, cfg: &SimConfig) -> Price {
    Price::new(Price::whole_band_from(n, cost_anchor(cfg)))
}

/// **The weapons a Design mounts** (T-125, `Hyades_warfare_tree.md` §8.17).
///
/// A loadout is a function of the Design and nothing else. Systems hulls mount
/// nothing — their payload fraction is zero, cargo *is* their payload — so every
/// hull an empire builds without the Warfare card is unarmed. Contact and
/// Offensive hulls mount **beams**, as many as their payload volume holds:
/// `b_role · V` (§2.3) divided by one Limited Contact hull's, floored, at least
/// one. That is design law #2's slot-organic count; nothing here is a combat
/// constant tuned per hull.
///
/// **Accuracy and engagement range are the Design's** (T-133, the author's
/// ruling): fire control is the class's tolerance
/// ([`crate::combat::beam_accuracy_ly`]), and both fire distances are the range
/// that tolerance supports ([`crate::combat::engagement_range_ly`]). Doctrine
/// may ignore either distance, and a role may narrow it through
/// `Standing::fire_distance` (R-WAR33).
///
/// Beam power is a **placeholder** (R-WAR19, T-132), set for how long a fight
/// lasts rather than for realism; fire control reads the arena's tuned value
/// rather than defining a second copy of it. The arena's shots-per-tick is
/// **not** read: damage is a power delivered over time (warfare §8.18), so a
/// per-tick rate would tie a fight's outcome to the integration step.
pub fn design_loadout(hull: HullType, class: Class, cfg: &SimConfig, combat: &CombatConfig) -> crate::combat::Loadout {
    let payload = |h: HullType| h.hull_radius(cfg).cubed() * h.geometry().reserved_payload_fraction;
    let own = payload(hull);
    if own <= Volume::ZERO {
        return crate::combat::Loadout::UNARMED;
    }
    let mounts = (own / payload(HullType::LimitedContactVehicle) + 1e-9).floor().max(1.0) as u32;
    let accuracy = crate::combat::beam_accuracy_ly(class, hull.family(), combat);
    let discharge_years = combat.discharge_days_by_class.of(class, hull.family()) / crate::combat::DAYS_PER_YEAR;
    if class.is_missile() {
        return missile_loadout(hull, mounts, accuracy, discharge_years, cfg, combat);
    }
    let range = crate::combat::engagement_range_ly(accuracy);
    crate::combat::Loadout {
        beams: mounts,
        beam_power_kj_per_year: combat.beam_power_kj_per_year(),
        fire_control_ly: accuracy,
        fire_enemy_ly: range,
        fire_neutral_ly: range,
        discharge_years,
        ..crate::combat::Loadout::UNARMED
    }
}

/// **A missile Design's loadout** (T-139): the payload's mounts as tubes in
/// place of beams, a magazine of [`CombatConfig::missile_rounds_per_tube`]
/// per tube, and rounds that accelerate at
/// [`CombatConfig::missile_accel_multiplier`] times the hull's own empty
/// acceleration (the arena's ratio). Both fire distances are the rounds'
/// powered reach ([`crate::combat::missile_reach_ly`]), three times a beam's
/// from the same hull; the period is the reload.
fn missile_loadout(
    hull: HullType,
    tubes: u32,
    accuracy: f64,
    discharge_years: f64,
    cfg: &SimConfig,
    combat: &CombatConfig,
) -> crate::combat::Loadout {
    let empty_g =
        cfg.drive_specific_thrust * hull.drive_mass(cfg).kilotons() / hull_dry_mass(hull, cfg).kilotons().max(1e-9);
    let missile_accel = combat.missile_accel_multiplier * G * empty_g;
    let reach = crate::combat::missile_reach_ly(missile_accel, combat);
    crate::combat::Loadout {
        beams: 0,
        beam_power_kj_per_year: 0.0,
        fire_control_ly: accuracy,
        fire_enemy_ly: reach,
        fire_neutral_ly: reach,
        discharge_years,
        tubes,
        magazine: tubes * combat.missile_rounds_per_tube,
        missile_accel,
    }
}

/// Minerals to raise infrastructure from the stock `from` to the next whole Band.
///
/// Takes the **stock** rather than a Band since T-70, so the whole Band is derived
/// here rather than at every call site — one reading, one place it can be taken
/// on the wrong ladder.
///
/// **The bill is what the stock is short of the next whole Band, not the width of
/// the whole Band it rounds to** (T-124, design law #11). The purchase moves the
/// stock to exactly `infra_price_at_band(at + 1)`, so any other bill makes or
/// destroys mass: a stock founded between whole Bands — `founding_infra` is a hull's
/// cost, which lands anywhere — paid the full whole Band width and was then snapped
/// up by less, and the difference left the ledger. Measured at 0.0292 kt per
/// such purchase on the 3-seat unit bed, starting at 250 yr. Identical for a
/// stock that stands on a whole Band, which every homeworld does.
fn infra_step_price(from: Price, cfg: &SimConfig) -> Price {
    let at = infra_step_of(from, cfg);
    infra_price_at_step((at + 1).min(infra_steps_to_top()), cfg) - from
}

/// **How finely infrastructure is bought** (T-147, the author's direction:
/// a unit smaller than a whole Band, not continuous, at every stage) — the
/// distance in Bands between the positions an infrastructure stock can stand
/// at. `1.0` is whole Bands.
pub const INFRA_STEP_BANDS: f64 = 1.0;

/// The number of steps from `Band Empty` to the top playable whole Band.
fn infra_steps_to_top() -> usize {
    (BandTier::MAX_PLAYABLE.band().bands() / INFRA_STEP_BANDS).round() as usize
}

/// The minerals it takes to stand at step `k` — ladder position
/// `k · INFRA_STEP_BANDS`. A step on a whole Band reads the whole Band's own
/// price, so whole-Band steps are the whole-Band ladder exactly.
fn infra_price_at_step(k: usize, cfg: &SimConfig) -> Price {
    let at = k as f64 * INFRA_STEP_BANDS;
    if at.fract() == 0.0 {
        infra_price_at_band(at as usize, cfg)
    } else {
        Price::at_band_from(Band::new(at), cost_anchor(cfg))
    }
}

/// The step an infrastructure stock stands nearest.
fn infra_step_of(stock: Price, cfg: &SimConfig) -> usize {
    if INFRA_STEP_BANDS == 1.0 {
        return infra_band_of(stock, cfg);
    }
    let at = stock.band_from(cost_anchor(cfg)).bands();
    (at / INFRA_STEP_BANDS).round().max(0.0) as usize
}

/// The whole Band an infrastructure stock stands at.
#[inline]
fn infra_band_of(stock: Price, cfg: &SimConfig) -> usize {
    stock.nearest_whole_band_from(cost_anchor(cfg))
}

/// **Dry mass ≡ mineral cost (R-O57, L6).** Minerals spent become hull, so a
/// hull's price and its empty mass are one number in one unit (kilotons); there
/// is nothing left here to tune independently.
///
/// This resolves the flagged placeholder rather than reconciling it. The former
/// `hull_dry_mass` was a *reconstruction* — a `SimConfig::dry_mass` constant
/// times a size tier of 1 / 2 / 3, a volume-like proxy — and AGENTS.md §7 asked
/// for it to be checked against git history before anything was built on top.
/// Conservation makes the check moot: no independent value can be correct,
/// because any value other than the cost is mass appearing from or vanishing
/// into the hull.
///
/// What the tier proxy was actually costing: with `dry_mass = 1.0` and
/// `cargo_mass_per_unit = 0.2`, one mineral massed **6.0 units as a hull**
/// (a Medium hull costing 1/3 of a mineral and massing 2.0) and **0.2 units as
/// cargo** — a 30× discrepancy depending only on which side of the airlock the
/// mass was on. That is the contradiction R-O57 exists to remove.
///
/// Combat is untouched by the re-basing. `Combatant::max_accel` is
/// `hull_base_thrust · factor / hull_dry_mass`, and thrust is defined below as
/// thrust-to-mass × dry mass, so the dry mass cancels exactly — empty-hull
/// acceleration depends only on [`hull_thrust_to_mass`], as it did before.
pub fn hull_dry_mass(hull: HullType, cfg: &SimConfig) -> Kilotons {
    hull_shell_mass(hull, cfg) + Kilotons::new(hull.drive_volume(cfg).hull_units_cubed() * cfg.cargo_unit_size)
}

/// **The shell alone** — the material the cost ladder prices, before a Design
/// mounts anything in the hold (T-96).
///
/// This is what [`hull_dry_mass`] used to be, and the split is the whole of
/// T-96's accounting: the *shell* is what `hull_radius` is solved from and what
/// the `1 : 1/10 : 1/50` ladder names, while the *dry mass* is the shell plus
/// whatever drive the Design put inside it. Keeping them separate is what stops
/// the geometry going circular — radius is solved from the shell, and the drive
/// is then fitted into the hold that radius implies.
fn hull_shell_mass(hull: HullType, cfg: &SimConfig) -> Kilotons {
    Kilotons::new(hull.cost_fraction(cfg) * cfg.general_vehicle_cost)
}

/// Empty-hull thrust-to-mass, in g — Offensive hulls
/// out-accelerate haulers, and the Rapid Offensive Unit is the fastest thing in
/// the game (`Hulls_classes_the_qualitative_counter-graph.md`: "the Culture's
/// fastest ships"). Placeholder magnitudes, monotone by intent (R-ARENA3).
///
/// **R-O65 (new, open): the shell model predicts these should be flat within a
/// family, and they are not.** Under R-O58 thrust scales with surface area and
/// so does dry mass, so empty-hull acceleration is *size-independent* — a
/// Limited and a General Systems hull should accelerate alike when empty, with
/// the whole per-class spread living in what they can carry. The residual
/// 1.2 / 1.1 / 1.0 Systems ladder here predates the shell model and says the
/// opposite. It is deliberately **not** flattened in this change: it is an
/// MC-tuned combat surface, and AGENTS.md §6 requires explicit ratification
/// before those move. Flattening it is a one-line change once ratified, and it
/// touches nothing in `sim` — the sim flies every hull on its own drive
/// (`Simulation::laden_accel`), so only `arena`/`combat` read this.
fn hull_thrust_to_mass(hull: HullType) -> f64 {
    use HullType::*;
    match hull {
        GeneralSystems => 1.0,
        MediumSystems => 1.1,
        LimitedSystems => 1.2,
        GeneralContactVehicle => 1.2,
        GeneralContactUnit => 1.3,
        LimitedContactVehicle => 1.4,
        LimitedContactUnit => 1.5,
        GeneralOffensive => 1.6,
        LimitedOffensive => 2.0,
        RapidOffensive => 3.0,
    }
}

/// Thrust force such that `base_thrust / dry_mass · G` reproduces the hull's
/// empty-hull accel — so cargo mass (added in the denominator elsewhere) is the
/// only thing that derates it, matching the loadout acceleration query.
pub fn hull_base_thrust(hull: HullType, cfg: &SimConfig) -> f64 {
    hull_thrust_to_mass(hull) * hull_dry_mass(hull, cfg).kilotons()
}

/// Per-hull thrust-factor spread (unit-mean-ish jitter a spawner draws within).
/// The Rapid Offensive Unit is pinned to the top of its range by the arena
/// spawner rather than drawn, so it is always the fastest.
pub fn hull_thrust_multiplier_range(_hull: HullType) -> (f64, f64) {
    (0.85, 1.0)
}

/// Mineral cost of building one ship in `role`, under the "1 CMY mineral = 1
/// fleet" model (`role_hull_type` picks the type, [`HullType::cost_fraction`]
/// picks the fraction of `general_vehicle_cost`).
///
/// **Only for the paths where the role still picks the hull** — the paired
/// Freighter, and the Scout. A build that names its hull is priced by
/// [`hull_cost`], because the two stopped agreeing the moment Doctrine could
/// order a heavier colonizer.
fn role_cost(role: Role, cfg: &SimConfig) -> Price {
    hull_cost(role_hull_type(role), cfg)
}

/// Mineral cost of building one hull. Same number as [`hull_dry_mass`] under
/// L6/R-O57 — cost *is* dry mass — but read at the point of purchase rather
/// than the point of flight.
fn hull_cost(hull: HullType, cfg: &SimConfig) -> Price {
    // **Including the drive** (T-96). Cost is dry mass and dry mass now includes
    // whatever the Design mounted, so a faster hull is a dearer one — which is
    // the third of the three charges `HullType::drive_volume` levies, and the
    // one that keeps a Design from being a free upgrade.
    hull_dry_mass(hull, cfg).on_scale::<units::Cost>()
}

/// The component world: entity bookkeeping plus every typed store.
struct World {
    /// Next entity ID to hand out. Monotonic — IDs are never recycled (nothing
    /// is despawned), so `next` doubles as the live entity count.
    next: u64,

    // planet components
    position: ComponentStore<Vec3>,
    factors: ComponentStore<Factors>,
    density: ComponentStore<MineralField>,
    population: ComponentStore<Kilotons>,
    /// **Wreckage standing at a site, in kilotons** (R-O59, T-03).
    ///
    /// A hull destroyed in an engagement does not leave the ledger — design law
    /// #11 has no exclusions, and "the loser's ships vanish" would be the
    /// largest mass leak in the engine on the one path Warfare runs on. Its dry
    /// mass (which R-O57 makes its mineral cost exactly) lands here.
    ///
    /// **Inert by design, and that is R-O59's own answer**: slag is useless by
    /// default and a tier-1 card makes it refinable. Nothing reads this yet, so
    /// it is a conserved tally rather than an economy — which is the whole
    /// point, because a salvage yield would be a Warfare *reward* nobody has
    /// ratified. `slag_conserves_the_mass_of_what_it_destroyed` pins the sum.
    slag: ComponentStore<Kilotons>,
    planet_id: ComponentStore<PlanetId>,
    homeworld: ComponentStore<Homeworld>,
    archetype: ComponentStore<Archetype>,
    /// **Shipyard occupancy** — present iff this center has a build under way,
    /// holding the clock time it finishes (R-O69).
    ///
    /// The center is the thing that is busy, not the hull: a build ties up the
    /// yard for `build_years` and the next decision is taken when it clears.
    /// Presence is the whole state — the economy tick skips an occupied center,
    /// and [`EventKind::BuildDecision`] removes it on arrival.
    /// **Occupied berths at a center — completion times, ascending** (T-69,
    /// `Hyades_industry.md` §3.2).
    ///
    /// Was one `f64`: a yard held exactly one build. Slips make concurrency
    /// linear in fabrication throughput, so a rich center runs several builds
    /// at once and this is the list of when each clears.
    ///
    /// It stays presence-as-state — an empty list means an idle yard — for the
    /// same reason R-O69 needed a store that can vacate.
    berths: ComponentStore<Vec<f64>>,

    // shared
    owner: ComponentStore<PlayerId>,

    // vehicle components
    role: ComponentStore<Role>,
    hull_type: ComponentStore<HullType>,
    /// **What this hull is made of** (R-IND21, T-119).
    ///
    /// Cost is dry mass (R-O57) and cost was one scalar, so every path that
    /// returned a hull's minerals to the world — scrap salvage, wreckage, the
    /// founding ceiling's overflow — had to *guess* a color split, in the one
    /// dimension the mineral economy is actually constrained by (§6.19c). This
    /// is the record instead: whatever the bank paid at build time, carried for
    /// the hull's life and handed back in the same proportions.
    ///
    /// A `Minerals`, not three floats, because a hull built from supers or apex
    /// then drops supers or apex with no further change here — the composition
    /// is whatever bought it, and better material makes better salvage.
    ///
    /// Absent for a hull nobody paid for (the seed scouts at game start), which
    /// `composition_of` reads as the ladder's own even split.
    hull_minerals: ComponentStore<Minerals>,
    /// **What this hull's Design mounts** (T-125), stamped when it is built and
    /// never changed after (design law #12: no retroactive refits). Absent is
    /// unarmed, which is every hull the Warfare card has not unlocked.
    loadout: ComponentStore<crate::combat::Loadout>,
    /// **The Design class a hull was built to** (T-133), stamped once at
    /// construction like its loadout. Absent reads as [`Class::Unnamed`].
    design_class: ComponentStore<Class>,
    /// **Energy a hull has absorbed and survived, kJ** (T-133, warfare
    /// §8.19.5). Carried from one encounter to the next, so the wreck roll
    /// repeats with further damage rather than starting over. Absent is
    /// undamaged. Nothing repairs it yet (R-WAR31).
    hull_damage: ComponentStore<f64>,
    /// **Which trajectory a hull is on** (T-133): a generation that changes on
    /// every course, and where and when the current one began.
    track: ComponentStore<Track>,
    /// **A hull's station-keeping**, drawn once from its own fork when it is
    /// first fired on or fires (T-133) — a pure function of the seed and the
    /// entity, cached because every discharge reads it.
    station: ComponentStore<crate::combat::StationKeeping>,
    /// **A wrecked hull, still on its course** (T-133, the author's ruling:
    /// "Wrecked hulls continue on their course at the moment of destruction").
    wreck: ComponentStore<Wreck>,
    /// **A hull heading home off its mission** (T-172): the year it withdrew,
    /// from `fire::withdraw` until it arrives home or is wrecked. Read only by
    /// the snapshot, so a viewer can count it apart from hulls still on their
    /// role.
    withdrawing: ComponentStore<f64>,
    motion: ComponentStore<Motion>,
    voyage: ComponentStore<Voyage>,
    cargo: ComponentStore<Minerals>,
    /// Population carried as cargo (`Hyades_vehicle_roles.md` §4.2/§6) — only
    /// ever nonzero on a Colonizer, consumed on founding. A separate store
    /// rather than folding into `cargo: Minerals`, since pop isn't a mineral;
    /// the fully generic mineral|pop|embarked-fleet cargo slot the loadout
    /// doc describes is future work (§6 there), this is the minimum that
    /// makes "1 pop as cargo" real.
    pop_cargo: ComponentStore<Kilotons>,
    home_center: ComponentStore<Entity>,
    shuttle: ComponentStore<Shuttle>,

    // player components
    player_info: ComponentStore<PlayerInfo>,
    knowledge: ComponentStore<Knowledge>,
    /// Tunable doctrine knobs (`Hyades_vehicle_roles.md` §9, confirmed this
    /// conversation: "autopilot isn't a resource because these are just
    /// components and systems"). Seeded once from
    /// [`Autopilot::default_doctrine`] at bootstrap; the live, authoritative
    /// value from then on is this component, not anything owned by the
    /// `autopilots` Vec — which is now a stateless per-seat algorithm
    /// selector, not a behavioral-state holder.
    doctrine: ComponentStore<Doctrine>,
    /// Per-player **Design**: the roster of unlocked `(hull, class)` designs
    /// (R-O28). Written only by tree cards; permanent once written.
    roster: ComponentStore<Roster>,
    /// **The folded works layer, per empire** (`Hyades_industry.md` §6.2, T-73).
    ///
    /// Recomputed from the played multiset in `CardId` order, never accumulated
    /// at play time — see [`cards::Works::fold`] for why that is a desync and
    /// not merely untidy. Identity until a works card exists.
    works: ComponentStore<cards::Works>,
    /// **The multiset the `works` fold is taken over** (T-75b).
    ///
    /// A card play appends `(CardId, WorksWrite)` here and `works` is then
    /// re-derived from the whole list. Keeping the list is what makes the
    /// derivation possible at all: a running product cannot be re-accumulated
    /// in `CardId` order after the fact, because the order it *was* accumulated
    /// in is already baked into its low bits (§6.5).
    works_writes: ComponentStore<Vec<(cards::CardId, cards::WorksWrite)>>,
    /// **The `$` ledger, per empire** (`Hyades_politics_trade_and_intelligence.md`
    /// §2, T-82).
    ///
    /// `$` is a **claim, not a substance** (R-P1, ratified): it has no mass,
    /// occupies no hold, cannot be mined and cannot be shot down. That is what
    /// makes a faucet legal at all — design law #11 conserves mass with no
    /// exclusions, so a `$` that *were* a commodity would make minting illegal
    /// and the economy a closed barter system.
    ///
    /// It is **replicated state**, so design law #16 applies with no softening:
    /// a NaN here is an unreproducible desync. `credit` is the only writer and
    /// it refuses non-finite deltas.
    purse: ComponentStore<f64>,
}

/// **The cross-empire Exchange — one book per basic color**
/// (`Hyades_politics_trade_and_intelligence.md` §2.10, T-84).
///
/// A `Resource` in the ECS sense, like the event queue: the Exchange never
/// mutates world state, it produces `Fill`s and the caller turns those into
/// events (§10.0). Indexed in `Basic::ALL` order so the set has a canonical
/// order — which §10.5 needs, because per-round clearing over a *set* is what
/// keeps price from being a function of event ordering.
/// One color's bids and asks for a round.
#[derive(Default, Clone)]
struct Market {
    bids: Vec<matching::Offer>,
    asks: Vec<matching::Offer>,
}

#[derive(Default)]
struct Exchange {
    /// One color's offers for the round, rebuilt at every barrier. Plain lists
    /// rather than [`matching::Book`]: two empires can hold ore on the same
    /// rock, so an offer is not identified by its planet alone (T-134).
    markets: [Market; MATERIALS],
    /// **How much each empire's haulers move away from a planet per round**,
    /// kilotonnes, keyed `(empire, planet)` — measured at the barrier from the
    /// haulers based there (T-134). What an empire can take delivery of at a
    /// rock, and what it cannot move from one, are both read off it.
    haul: BTreeMap<(u32, u64), f64>,
    /// Whether [`Self::haul`] has been measured yet — it is first measured at
    /// the first round barrier, and an empty map before then means "not yet
    /// measured", not "no haulers".
    haul_measured: bool,
    /// **Contracts in flight** — matched, escrowed, not yet settled (T-85).
    ///
    /// §10.2: *"this is the state §3.3 needs and the engine has no analogue
    /// for — it is the first thing in the engine that is **owed** rather than
    /// owned."* A `Vec` appended in fill order, which is deterministic because
    /// `match_wave` is.
    contracts: BTreeMap<u64, Contract>,
    /// Next contract id. Monotonic — an id is never reused, so a settlement
    /// event cannot be delivered to a different contract than the one that
    /// scheduled it.
    next_id: u64,
    /// Contracts settled, and `$` burned to transit, since the run began.
    /// Diagnostic only — §10.8's guard is a census.
    settled: u64,
    defaulted: u64,
    burned: f64,
    /// **Cumulative offers posted per color**, `(bids, asks)` — the census
    /// §10.8 asks for, and the only way to see the book's *depth* once clearing
    /// drains it. Live depth after a wave is the unmatched remainder, which
    /// answers a different question.
    posted: [(u64, u64); MATERIALS],
    /// Kilotonnes struck at the last barrier, by buyer and color, and the part
    /// the buyer bought from itself — a census ([`Simulation::book_census`]).
    last_fill: Vec<[f64; MATERIALS]>,
    last_fill_self: Vec<[f64; MATERIALS]>,
    /// **Flows the purse could not fully fund**, cumulative (§10.8's census).
    ///
    /// Since R-MX7 the clearing only produces flows between empires that share
    /// a venue and never pairs an empire with itself, so the three rejections
    /// this used to count (self-trade, no venue, no price) cannot occur. What
    /// remains is the purse: an empire whose bill at its cleared price exceeds
    /// its ledger has every flow scaled down by the same factor.
    unfunded: u64,
    /// Flows the clearing produced, before the purse.
    fills: u64,
    /// Kilotons actually delivered, per color — the volume the market moved.
    /// Without it a census can only say trade *happened*, not whether it
    /// happened at a scale that could move anything.
    traded: [f64; MATERIALS],
    /// The same deliveries per empire, `(bought, sold)` kilotonnes per
    /// material, keyed by seat (T-147): what each empire took from the
    /// market and gave to it.
    flows: BTreeMap<u32, ([f64; MATERIALS], [f64; MATERIALS])>,
}

/// **A cleared trade, escrowed and awaiting settlement at its venue** (T-85).
///
/// Everything needed to settle without re-deriving it: who owes whom, what, how
/// much `$` is locked, and **where the goods change hands**. The venue is on the
/// contract rather than looked up later because the parties' shared outposts can
/// change between clearing and settlement — a rock mines out, a crew is
/// retasked — and a contract whose venue moved is a contract neither side
/// agreed to.
#[derive(Clone, Copy, Debug)]
struct Contract {
    buyer: PlayerId,
    seller: PlayerId,
    /// **The center that owes the ore.** Recorded at match rather than looked
    /// up at settlement, because §3.3's default case turns on *this* bank being
    /// short — re-deriving "some center of the seller's" at settlement would
    /// make a default impossible to express.
    seller_center: Entity,
    color: Material,
    /// Kilotons of ore the seller owes.
    qty: f64,
    /// `$` locked from the buyer's purse at match (§2.3's `E`).
    escrow: f64,
    /// **Where the seller leaves the ore** (§10.6). A rock both parties work —
    /// **not the buyer's world**, because a foreign hull near a colony is a
    /// card and not the default.
    seller_drop: Entity,
    /// **Where the buyer leaves its side, when its side is goods.**
    ///
    /// A contract has **two locations, not one** (author's ruling): *leave
    /// Yellow at X in exchange for Magenta at Y*. The two legs need not meet at
    /// the same rock, and each is chosen by **the party making that delivery**,
    /// minimizing *its own* transit — which supersedes R-P17's symmetric
    /// "minimum summed transit". A shipper pays for its own leg, so a shipper
    /// picks its own drop; a single compromise venue would make each side pay
    /// for the other's geography, and §7.1's default transaction is *balanced*.
    ///
    /// `None` when the buyer settles in `$`, which has no location at all.
    buyer_drop: Option<Entity>,
    /// When the contract was struck — the burn is measured from here to
    /// settlement.
    ///
    /// **There is deliberately no `deliver_at`.** The scheduled `ContractDue`
    /// event *is* the delivery time, and storing it twice would be two facts
    /// that must agree with nothing checking that they do — the same defect
    /// `mining_pair_cost` needed a comment to guard against and
    /// `Candidate::settlers_by_hull` exists to avoid.
    ///
    /// **The obligation is struck instantly; only the goods are light-lagged**
    /// (author's ruling: *debt can travel faster than light*). That is not an
    /// exception to design law #15 — it is R-P1 being taken seriously. `$` and
    /// the claim it denominates are **not substances**: they have no mass,
    /// occupy no hold and cross no distance, so there is nothing for light-lag
    /// to bind. And the contract is struck at the **round barrier**, which is
    /// the protocol clock's synchronisation point (§10.5) rather than an in-world
    /// observation — the same moment cards resolve and the `Works` fold is
    /// recomputed.
    ///
    /// The asymmetry is the design: **the ledger is instant and the freight is
    /// not.** A deal can be agreed across the theatre in a round while the ore
    /// it commits takes decades to arrive, and everything that can happen to
    /// that ore on the way (§8.1 — attack, diversion, theft, blockade) is the
    /// gap between the two.
    struck: f64,
}

impl World {
    fn new() -> Self {
        World {
            next: 0,
            position: ComponentStore::new(),
            factors: ComponentStore::new(),
            density: ComponentStore::new(),
            population: ComponentStore::new(),
            slag: ComponentStore::new(),
            planet_id: ComponentStore::new(),
            homeworld: ComponentStore::new(),
            archetype: ComponentStore::new(),
            berths: ComponentStore::new(),
            owner: ComponentStore::new(),
            role: ComponentStore::new(),
            hull_type: ComponentStore::new(),
            hull_minerals: ComponentStore::new(),
            loadout: ComponentStore::new(),
            design_class: ComponentStore::new(),
            hull_damage: ComponentStore::new(),
            track: ComponentStore::new(),
            station: ComponentStore::new(),
            wreck: ComponentStore::new(),
            withdrawing: ComponentStore::new(),
            motion: ComponentStore::new(),
            voyage: ComponentStore::new(),
            cargo: ComponentStore::new(),
            pop_cargo: ComponentStore::new(),
            home_center: ComponentStore::new(),
            shuttle: ComponentStore::new(),
            player_info: ComponentStore::new(),
            knowledge: ComponentStore::new(),
            doctrine: ComponentStore::new(),
            roster: ComponentStore::new(),
            works: ComponentStore::new(),
            works_writes: ComponentStore::new(),
            purse: ComponentStore::new(),
        }
    }

    /// Spawn a fresh entity. Vehicles persist for the game, so IDs are never
    /// recycled — the counter only moves forward, and handles never dangle.
    fn spawn(&mut self) -> Entity {
        let e = Entity(self.next);
        self.next += 1;
        e
    }

    fn entity_at(&self, index: usize) -> Entity {
        Entity(index as u64)
    }

    fn entity_count(&self) -> usize {
        self.next as usize
    }
}

// =====================================================================
// Events — a resource, not part of the component world.
// =====================================================================

#[derive(Clone, Debug)]
enum EventKind {
    /// A contact (survey) craft reaches its target and close-scans it.
    ContactArrive { vehicle: Entity },
    /// A scan result reaches the empire (light-lagged); knowledge updates.
    ScanReport { player: Entity, planet: Entity },
    /// A colony vehicle reaches its target and founds a colony.
    ColonyArrive { vehicle: Entity },
    /// A mining vehicle reaches its outpost and stations to extract.
    MiningArrive { vehicle: Entity },
    /// A freighter completes a shuttle leg (load at outpost / deposit at center).
    FreighterArrive { vehicle: Entity },
    /// A returning vehicle reaches home and parks (e.g. a jilted colony ship).
    ReturnArrive { vehicle: Entity },
    /// **A hull on a side duty delivers** (T-134 stage 2): a miner that left
    /// its rock for one freight run reaches the center it is carrying to,
    /// unloads, and heads back to its crew.
    DutyArrive { vehicle: Entity },
    /// A manned outpost extracts ore from its dwindling density.
    MiningTick { outpost: Entity },
    /// A production center's **economy** step: mine + grow. Cadence-driven, one
    /// per center per `cycle_years`, because both halves are *rates over an
    /// interval* and an interval is what they need.
    ///
    /// It no longer carries the build decision (R-O69). It still *takes* one
    /// when the yard is free, because an empty yard has no completion event to
    /// wake it — mining is what changes a saving center's situation, so the
    /// mining step is the right place to reconsider.
    ProductionTick { center: Entity },
    /// **A center's population crosses a band edge** (T-95, the author's
    /// ruling of 2026-12-01). Solved from the closed-form logistic at the
    /// center's last economy step and raised at the crossing, so a decision
    /// waiting on a population band is asked when the band is reached rather
    /// than at the next tick. `generation` drops a crossing a later step
    /// superseded.
    BandCrossing { center: Entity, generation: u64 },
    /// **A production center decides what to build** — the event that replaced
    /// the cadence (R-O69).
    ///
    /// Fires when the yard clears: `build_years` after a build was committed.
    /// The decision is the moment the center's situation actually changed, which
    /// is the §4 rule the production tick was the last exception to.
    ///
    /// The other trigger the design calls for — **a build interrupted by
    /// hostiles** — has nothing to raise it yet: no combat is wired into the
    /// simulation loop (`combat::resolve_engagement` is never called from
    /// `sim.rs`). When it is, interruption is *this* event scheduled at the
    /// moment of the strike, after clearing `building_until`; the seam is here
    /// so that is a scheduling call and not a redesign. **T-52.**
    BuildDecision { center: Entity },
    /// **A contract's freight leg completes at its drop** (T-77). Carries the
    /// contract id rather than an index, because ids are never reused and
    /// indices shift when a contract settles.
    ContractDue { id: u64 },
    /// An exhausted Scout reaches a friendly colony and scraps
    /// (`Hyades_vehicle_roles.md` §4.1/§4.6 — confirmed, LCV only).
    ScrapArrive { vehicle: Entity },
    /// **A hull comes within a shooter's fire distance** (T-133, warfare
    /// §8.19.7). Found by encounter detection when either hull starts a
    /// trajectory or takes station, and scheduled for the instant it happens.
    /// `gs` and `gt` are the two hulls' track generations when it was found:
    /// if either has changed course since, the prediction is stale and the
    /// event is dropped — the new trajectory ran its own detection.
    EncounterBegin { shooter: Entity, target: Entity, gs: u32, gt: u32 },
    /// **A search for the moment two moving hulls meet, continued** (T-133).
    /// Detection between two hulls that are both under way advances in bounded
    /// steps and resumes here rather than running unbounded on one event.
    EncounterSeek { shooter: Entity, target: Entity, gs: u32, gt: u32 },
    /// **One weapons discharge** (T-133, §8.19.7): a shooter fires on the
    /// hulls in its reach and schedules its next discharge one Design period
    /// later, for as long as anything it fires on is in reach.
    Discharge { shooter: Entity },
    /// **The energy of a discharge lands** (T-133): at the discharge's own
    /// instant, after every discharge due at that instant has fired, so fire is
    /// simultaneous and no side shoots first by index (T-125).
    Hits { shooter: Entity },
    /// **Light carrying an armed hull's approach reaches a hull it will fire
    /// on** (T-133, belief event A, R-WAR30): the target's fleet can decide
    /// before the first shot. Stale when either hull has changed course.
    ThreatSeen { target: Entity, shooter: Entity, gs: u32, gt: u32 },
    /// A picket reaches the world it is to hold and takes station (T-112).
    PicketArrive { vehicle: Entity },
    /// **A missile round reaches its target's position** (T-139): point
    /// defense, then the hit or the miss.
    MissileArrive { missile: u64 },
    /// **A round enters point-defense range of its target** (T-139, R-WAR45):
    /// the defender that can finish it before impact commits its mounts now.
    MissileEnters { missile: u64 },
    /// A new sentry leaves its yard's berth and takes station at the center.
    SentryArrive { vehicle: Entity },
    /// A missile hull out of rounds reaches the center it flew to rearm at.
    RearmArrive { vehicle: Entity },
    /// A pitched battle's light reaches a posted picket (T-134 stage 2).
    BattleSeen { picket: Entity },
    /// A picket on a sortie reaches the battle.
    SortieArrive { vehicle: Entity },
    /// A picket at a battle checks, one firing period after arriving, whether
    /// it found anything in reach.
    SortieHold { vehicle: Entity },
    /// **The light of a colony-ship launch reaches a watching capital**
    /// (T-123). Scheduled at `depart + distance(port, capital)` and only for a
    /// seat whose Doctrine blockades, so a run nobody plays the card in
    /// raises none.
    LaunchSeen { observer: u32, center: Entity },
    /// **A blockader asks whether its port is still worth standing at**
    /// (T-125, R-WAR18) — every [`SimConfig::intercept_reassess_years`] after
    /// it takes station, the same cadence a picket re-reads a trajectory on.
    BlockadeReassess { vehicle: Entity },
    /// **A picket takes a second look at the ship it is chasing** (R-WAR10,
    /// T-120).
    ///
    /// An interception is a *guess*: light delivers a departure point, a time
    /// and a bearing, and the destination is inferred from them. The guess can
    /// be wrong — and a colony ship that launches on a bearing it does not
    /// intend to keep is running a feint, which is yomi content rather than a
    /// modeling gap. This is the picket re-reading the trajectory when fresh
    /// light reaches it, and re-aiming if the quarry is no longer going where
    /// it looked like going.
    PicketReassess { picket: Entity, quarry: Entity },
    /// **The round barrier** (`Hyades_netcode.md` §1) — the protocol clock's
    /// only tick. Cards are played here and nowhere else.
    ///
    /// A scheduled event like everything else, because this is a discrete-event
    /// engine: the barrier is not a tick sweep and not a wall-clock timer
    /// (net §1.1 forbids the latter outright — a state transition that depends
    /// on a local clock is the classic lockstep desync).
    RoundBoundary { round: u32 },
}

impl EventKind {
    /// The hull this event is the arrival of, for the events that end a leg.
    fn arrival_of(&self) -> Option<Entity> {
        match *self {
            EventKind::ContactArrive { vehicle }
            | EventKind::ColonyArrive { vehicle }
            | EventKind::MiningArrive { vehicle }
            | EventKind::FreighterArrive { vehicle }
            | EventKind::ReturnArrive { vehicle }
            | EventKind::DutyArrive { vehicle }
            | EventKind::ScrapArrive { vehicle }
            | EventKind::PicketArrive { vehicle }
            | EventKind::SentryArrive { vehicle }
            | EventKind::RearmArrive { vehicle }
            | EventKind::SortieArrive { vehicle } => Some(vehicle),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
struct Event {
    time: f64,
    seq: u64,
    kind: EventKind,
}

// Min-heap ordering: earliest time first, ties broken by insertion sequence.
impl PartialEq for Event {
    fn eq(&self, o: &Self) -> bool {
        self.time == o.time && self.seq == o.seq
    }
}
impl Eq for Event {}
impl PartialOrd for Event {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Event {
    fn cmp(&self, o: &Self) -> Ordering {
        self.time.partial_cmp(&o.time).unwrap_or(Ordering::Equal).then(self.seq.cmp(&o.seq))
    }
}

// =====================================================================
// Public config / reports.
// =====================================================================

/// Tunable simulation knobs (placeholders pending R-AC/R-M). The MC balancer
/// sweeps these alongside the [`crate::autopilot::Doctrine`].
#[derive(Clone, Copy, Debug)]
pub struct SimConfig {
    pub horizon_years: f64,
    /// **The economic integration step** — how often a center mines, grows its
    /// population, regrows its biosphere and mints `$`. Every one of those is a
    /// rate over an interval, so this is an Euler step and smaller is more
    /// faithful; 50 years is a *coarse* step on a logistic.
    ///
    /// Since T-88 it is **only** that. It used to double as the retry cadence
    /// for a saving center's build decision, which is why it could not be
    /// lowered: the fidelity argument wants 1 yr and the decision count is what
    /// costs throughput. Since the author's ruling that no decision has a
    /// cadence of its own, a center with a free berth is asked on every tick.
    ///
    /// **Ratified at 5.0** (was 50.0), on the author's directive to improve the
    /// granularity of the economic simulation. At 50 the logistic advanced by
    /// `r·dt = 0.873` per step, which under-integrates a homeworld's population
    /// by **~4x at 300 yr** — stable under design law #11's `r < 2` bound and
    /// nowhere near accurate. Measured against work-years at 1,500 yr:
    /// **+21.00% ± 4.19, 8/8 seeds**, replicated on four the value was not
    /// chosen against.
    ///
    /// **5 rather than 1 because the answer saturates there** — 1/yr scores the
    /// same +20.3% on the original bed for another 10% of throughput, and the
    /// per-refinement change is already down to 1.22x at 5. The cost is
    /// **93.3 → 71.1 yr/s** on the standard bed.
    ///
    /// **Every gradient measured before this lands is consumed**: the operating
    /// point moved and moved a long way (colony-years +19.9%). Re-measure rather
    /// than stepping along an old direction — `AGENTS.md` §2 has recorded this
    /// trap twice already.
    pub cycle_years: f64,
    /// **The cadence the per-cycle rates were ratified at** (T-88).
    ///
    /// `growth_rate`, `biosphere_regen_rate` and `outpost_mining_fraction` are
    /// all *per tick*, not per year — `growth_rate` is documented as `1/cycle`
    /// and the logistic steps it once per [`SimConfig::cycle_years`]. So
    /// shrinking the tick for fidelity does not refine the same economy, it runs
    /// **a different and much faster one**: at `cycle_years = 1` the population
    /// grows fifty times faster in real time, and the objective duly reports
    /// **+58.6% work-years**, which is not a measurement of anything.
    ///
    /// That is the trap this constant closes. Every per-cycle rate is now
    /// multiplied by `cycle_years / rate_reference_years`, so it means *per
    /// `rate_reference_years`* and the step size stops changing the economy.
    /// **No ratified magnitude moves**: at the shipped `cycle_years = 50` the
    /// factor is exactly `1.0` and the arithmetic is bit-identical, which is
    /// what makes the re-denomination safe to land without re-ratifying four
    /// Monte-Carlo-tuned knobs.
    ///
    /// It is not itself a tunable. Changing it *would* rescale all three at
    /// once; it records the cadence they were measured at and should move only
    /// if they are re-ratified at another one.
    pub rate_reference_years: f64,
    /// **Specific thrust `k`** — kilotonne-g of thrust per kilotonne of drive
    /// mounted (T-96, R-MC16). *The* standard measure of impulse: one unit of
    /// engine delivers one proportionate unit of acceleration, the same for
    /// every hull, every role and every size.
    ///
    /// **Derived from an anchor, not chosen.** Solved so that an *empty Limited
    /// Systems hull still flies at 1 g*, which is what it did under the law this
    /// replaces — so scouts and miners, which fly small hulls mostly empty, are
    /// where they were (an LCV lands at 0.911 g) and the change is legible as
    /// something that happened to the *large* end of the ladder. At
    /// `drive_volume_fraction = 0.01` and `structural_drive_fraction = 0.05`
    /// that anchor gives **18.21**.
    ///
    /// **Placeholder magnitude pinned to R-MC16**, not Monte-Carlo ratified: it
    /// is one number standing in for a propulsion technology the Design layer
    /// does not exist to describe yet.
    pub drive_specific_thrust: f64,
    /// **`δ` — the share of a hull's own shell that is drive** (T-96): nozzles,
    /// plumbing, radiators, the parts that are engine and structure at once.
    ///
    /// Already inside the shell mass, so it adds none — it is a statement about
    /// what the shell *is*, not a second purchase. **Without it a volumetric
    /// drive is degenerate rather than merely unbalanced**: a Limited Contact
    /// Vehicle's reserved core exceeds its entire hold, so its usable interior
    /// is zero and a purely volumetric law gives it zero thrust. A scout would
    /// never move.
    ///
    /// It is a hull constant rather than a Design field because it is structure;
    /// the Design axis is [`Self::drive_volume_fraction`] beside it.
    pub structural_drive_fraction: f64,
    /// **`φ` — the share of usable interior a Design gives to drive** (T-96),
    /// and the knob "dedicate slots to additional engines" means.
    ///
    /// **This is a Design quantity standing in a config field.** R-MC16 requires
    /// it to be per-`Class` — realized thrust is what a hull *bought*, and design
    /// law #10 needs it to vary, or observed acceleration would name the hull
    /// class outright and the inverse problem collapses. It is global here
    /// because Design writes cannot reach thrust until `on_refit` lands (T-08);
    /// moving it onto `Class` is T-97.
    ///
    /// **Ratified at 0.01 against the alternatives, and the sweep is the reason**
    /// (`examples/drive_probe`). Against `today`, with `δ` fixed at 0.05 and the
    /// Limited hull's empty acceleration pinned:
    ///
    /// | `φ` | GSV ÷ MSV round trip | MSV cost | MSV kt/yr/kt$ | GSV kt/yr/kt$ |
    /// |---|---|---|---|---|
    /// | *today* | 1.252 | 1.000 | 1.000 | 1.000 |
    /// | 0.005 | 1.036 | 1.046 | 1.031 | 1.126 |
    /// | **0.01** | **1.011** | 1.092 | **1.016** | **1.044** |
    /// | 0.02 | 1.001 | 1.184 | 0.954 | 0.867 |
    /// | 0.05 | 0.997 | 1.461 | 0.770 | 0.548 |
    ///
    /// Turnaround parity arrives by 0.01 and everything past it is paid for in
    /// hold and minerals for no further gain — the drive stops buying speed and
    /// starts buying mass. At 0.01 throughput per kilotonne of hull **improves**
    /// for both hulls: the drive pays for itself in shorter voyages.
    pub drive_volume_fraction: f64,
    /// **How many piles one outbound leg may draw from** (T-91).
    ///
    /// A hold is filled from `stock[(player, rock)]` — one map entry —
    /// and a rock is one color (mean dominant share **0.789** over 6,725
    /// sources). So at `1` every delivery in the engine is mono-colored *by
    /// construction*, a bank is a sum of mono-colored lumps, and **99.7% of
    /// banked ore cannot pay a balanced whole Band at any price** (`Hyades_industry.md`
    /// §6.23). A works bill is a conjunction over three colors (T-73), so that
    /// is the whole of the mineral economy's remaining constraint.
    ///
    /// Three routing and selection fixes failed against it and the reason is
    /// structural rather than statistical: **if every unit of delivery is atomic
    /// in the dimension you need to mix, mixing is not a routing problem.** This
    /// is the knob that removes the atomicity.
    ///
    /// **`6`, chosen by Monte Carlo with [`Self::trade_decay_lambda`]** (T-147,
    /// on the twin bed, `examples/forge_sweep`; appendix §D.53): jointly with
    /// `λ = 0.04`, **+8.79% ± 0.78 on the tree composite and +28.2% ± 1.6
    /// centers built to Band IV works**, 16/16 runs over eight seeds on
    /// `Random` and `ColorRotated` ground. The two interact: more stops alone
    /// peak lower (`λ = 0.01`: 3 → +3.0%, 4 → +4.6%, 6 → +4.4%, 8 → +2.6%) and
    /// a sharper `λ` alone gains nothing past 0.02. Expansion pays −3.5%.
    /// *Supersedes* R-O92's `2`, ratified on the standard bed before the works
    /// bill was priced per color, where `2` was a peak and `6` gave back the
    /// gain (industry §6.20 keeps that table). `1` against `2` is still the
    /// largest effect in the sweep: −65% centers built.
    ///
    /// **`2` since the freight planner prices every stop** (T-147, appendix
    /// §D.56): with [`Doctrine::freight_shortlist`] `1` and
    /// [`Doctrine::freight_price_age_years`] `25`, the cheapest planning that
    /// keeps its gain — 2.4x the throughput of pricing six stops exactly, with
    /// work-years up rather than down. Every stop re-runs the planner, so the
    /// cap is a cost as well as a route length.
    pub max_pickup_stops: usize,
    /// **Irreducible per-hull lead time, `t_lead`** (`Hyades_industry.md` §3.2,
    /// T-68) — tooling and crew, the part of a build that does not scale with
    /// industry.
    ///
    /// This replaced a flat `build_years = 10.0`, under which a Limited hull and
    /// a General hull took the same ten years despite a **50x** mass ratio. Time
    /// now tracks mass, and because dry mass *is* mineral cost (R-O57) the time
    /// ladder and the price ladder are **one ladder** with no second constant to
    /// tune and no way for them to drift apart.
    ///
    /// **Approved starting value, not MC-ratified** (§3.3).
    pub build_lead_years: f64,
    /// **Fabrication ceiling, kt/yr — of one *berth*** (T-74 for the curve,
    /// R-O88 for the denomination). Production raises it; `Hyades_industry.md`
    /// §6.3.
    ///
    /// ~~The asymptote a single *planet* can ever reach.~~ Re-denominated at
    /// R-O88, because `slips` read this rate and was therefore bounded by it —
    /// `fab_cap / slip_throughput = 2` was the whole of §3.2's "build wide"
    /// axis, closed at two berths however rich the yard. The ceiling is now what
    /// one berth can do, and a planet's total is `slips × berth_rate`, unbounded
    /// in the stock.
    ///
    /// **0.2 → 0.1, and that is a re-denomination rather than a retune.** The
    /// old code divided a planet-wide `F` by `slips`, which was always exactly
    /// 2 at every whole Band a center can occupy, so halving the ceiling reproduces
    /// the old per-berth rate **bit-for-bit** — pinned by
    /// `turnaround_is_unchanged_and_only_the_berth_count_opened`. It also makes
    /// §3.3's approved turnaround schedule read off this constant directly:
    /// `t_build → t_lead + m / fab_cap` is 2.2 / 3.0 / 12.0 yr for the three
    /// Systems hulls, which is the table §3.3 approved.
    ///
    /// **Placeholder magnitude** (R-IND3), like every coefficient in §5.
    pub fab_cap: f64,
    pub colony_seed_pop: BandTier,
    pub max_survey_hops: usize,

    /// Minimum development level to build medium vehicles (colony/mining).
    ///
    /// **Ratified at `Band II`, down from `Band III` (R-O80, T-61).** It had to
    /// move with the infrastructure ladder. `K = min(hab, bio_max, infra)` caps
    /// population, so this is really a gate on *infrastructure*, and the
    /// corrected ladder charges **20 minerals cumulative to reach `Band III`
    /// against 6 under the old linear one**. An expansion gate cannot sit one
    /// whole Band above a step that costs twenty times the last one: at `Band III`
    /// the standard bed produced **zero colonies in 4,000 years** on both
    /// seeds, homeworlds stalling at `Band II` and never affording a colonizer.
    ///
    /// At `Band II` the same bed gives 10,105,286 and 10,037,745 colony-years
    /// on seeds 1 and 7 — the best figures this project has recorded, +15% on
    /// the subsidised best, with the first colony founded at 65 yr against 185.
    ///
    /// The production schedule's "2 = limited, 3 = medium, 4 = all" is retired
    /// with it: that schedule was written against a linear price ladder and
    /// does not survive the ladder being multiplicative.
    pub medium_min_level: BandTier,
    /// Minimum development level to build *limited* vehicles — the Scout/LCV
    /// survey craft. The same production schedule that puts medium at
    /// `Band III` puts limited at **2** (`Band II`); before this field existed
    /// the autopilot returned `Idle` for everything below `medium_min_level`,
    /// so the limited tier was unreachable and a `Band II` center could do
    /// nothing but hoard minerals.
    pub limited_min_level: BandTier,
    /// Mineral cost of one General Systems Vehicle — "1 CMY mineral = 1 fleet"
    /// (`Hyades_vehicle_roles.md` §6, confirmed this conversation, revising
    /// the earlier "3 CMY = 3 fleets" anchor to the same ratio in cleaner
    /// units).
    pub general_vehicle_cost: f64,
    /// How many Medium Systems Vehicles one `general_vehicle_cost` buys —
    /// "a medium fleet... starting guess: 3" (§6) — **superseded twice.**
    ///
    /// **Ratified at 10 as the `Band I → II` step of the cost ladder**
    /// (`Hyades_mineral_cost_curve.md` §2.6, R-MC15), replacing the MC-tuned
    /// 4.45. The ladder is now `1 : 10 : 50`, and it is no longer a free
    /// parameter: it *is* a Band step, so it is bound by the ratified growth
    /// rule `1 < F₍ₙ₊₁₎/Fₙ < 10` and by `F_mass = F_cost^(3/2)`.
    ///
    /// **Measured before adopting** (`examples/hull_ladder`, the standard
    /// four-seed CRN bed, 4,000 yr), because T-56's acceptance test is that
    /// making General hulls *relatively more expensive* must not slow
    /// colonization down:
    ///
    /// | | colony-years | vs shipped | doubling |
    /// |---|---|---|---|
    /// | shipped (4.45 / 9.0) | 8,011,139 | — | 284.5 yr |
    /// | ratified (10 / 50) | 8,697,322 | **+8.6%** | **265.0 yr** |
    ///
    /// Every seed improved (+8.0, +2.9, +13.9, +10.0) and the doubling time
    /// fell by 19.5 years. **The gain is the price, not the hold** — and that
    /// needed an ablation, because `hull_radius` is `sqrt(cost ratio)`, so this
    /// field also moves the Medium hold 0.96 → 24.07 kt. Re-run with
    /// `cargo_unit_size` rescaled to hold the Medium hull's capacity at its
    /// shipped 0.959 kt, the ladder still gives **+7.6%** and 269.3 yr. So
    /// roughly seven of the eight points are the cost change.
    ///
    /// The old MC ratification is superseded, not overturned: its +32.7 ± 3.6
    /// elasticity was measured on the *coverage* objective at a lower operating
    /// point, and it pointed the same way this ladder went.
    ///
    /// This discharges design law #6 for the ladder: 1 : 3 : 9 was scaffolding
    /// to be replaced rather than a target, and it has been.
    pub medium_fleet_size: f64,
    /// How many Limited Systems Vehicles one `general_vehicle_cost` buys —
    /// "a large fleet... starting guess: 9" (§6).
    ///
    /// **Ratified at 50** — `5 × medium_fleet_size`, the `Empty → I` step of
    /// the cost ladder (§2.6, R-MC15). Not independently tunable any more: with
    /// `medium_fleet_size` it forms the two lowest whole Bands of a Band ladder, and
    /// their ratio is what the growth rule constrains.
    pub limited_fleet_size: f64,
    /// Minerals a homeworld starts with, to seed the first infra deepening.
    /// **Homeworld only** — confirmed this conversation: colonies get no
    /// founding seed. (An earlier turn added `colony_seed_minerals`,
    /// mirroring this field, after diagnosing that colonies were
    /// permanently mineral-starved; corrected — the actual fix is that
    /// mining outposts are supposed to cover the deficiency, with the
    /// autopilot hauling minerals to wherever they're needed, not a founding
    /// windfall. See `sys_freighter_arrive` / `most_needed_center`.)
    pub homeworld_start_minerals: f64,
    /// Enforce the Design roster: refuse to build a hull type the player has
    /// not unlocked (R-O28/R-O42).
    ///
    /// **Defaults to `false`, and that is a stopgap, not a preference.** §7.1
    /// ratifies a starting roster of LSV + LCV only, which is correct for the
    /// card game — but the engine has **no card system**, so there is no unlock
    /// path and enforcement would permanently forbid the Medium hull the
    /// colonizer and freighter are built on. Expansion would halt at turn 0.
    /// The roster is therefore seeded and queryable now (so σ_vector for Design
    /// is measurable) but not yet binding. Flip this on with the card layer, or
    /// with a doctrine that can unlock designs.
    pub enforce_roster: bool,
    /// **Population staffs industry** (T-107, `Hyades_industry.md` §1.8).
    ///
    /// When on, every output path reads the *worked* stock rather than the
    /// standing one:
    ///
    /// ```text
    /// I_worked = I · u,    u = min(1, P / P_req(I))
    /// ```
    ///
    /// | symbol | name | unit | set by |
    /// |---|---|---|---|
    /// | `I` | the center's infrastructure stock | kt (cost ladder) | `Factors::infra` |
    /// | `P` | the center's population | kt (mass ladder) | `World::population` |
    /// | `P_req(I)` | the population that stock needs to be fully worked | kt (mass ladder) | the people mass at `I`'s Band reading |
    /// | `u` | the staffing factor | dimensionless, `[0, 1]` | this switch |
    ///
    /// **`P_req` is not a new magnitude: one Band of people staffs one Band of
    /// infrastructure.** That is the relation galaxy generation already writes
    /// into every homeworld — population and infrastructure both at Band 2,
    /// annotated *"K = min = 2"* from when infrastructure was a term in `K` —
    /// so a homeworld at `t = 0` is exactly fully staffed and nothing moves at
    /// the reference state. `u`'s **shape** (linear, clamped) is the simplest
    /// monotone form the spec admits, and it is a placeholder: **R-IND22**.
    ///
    /// `u ≤ 1`, so the switch can only remove output — the property §1.8 asks
    /// of the first landing, because it makes the measurement an ablation
    /// against a known baseline.
    ///
    /// **Default on (T-125, R-IND23 resolved by the author).** Off, a Growth
    /// card moves population and nothing else: measured at T-124, the first
    /// Growth card raised population +0.745 in log and work-years −0.014.
    pub population_staffs_industry: bool,
    /// **How wide a cone a picket will guess into** (R-WAR10, T-120), in
    /// radians of half-angle off the observed bearing.
    ///
    /// Light delivers a direction, not a destination, so every world within
    /// some angle of that direction is a candidate. The angle is what decides
    /// whether the guess is easy or hard: at zero a picket only backs a world
    /// exactly on the line and almost never finds one, and at π it backs the
    /// nearest scanned world regardless of where the ship is pointing, which is
    /// not inference at all.
    ///
    /// **Placeholder, 0.15 rad ≈ 8.6°** (R-WAR12). It is a *legibility* knob
    /// rather than a physical one — it sets how much a feint is worth, because
    /// a wider cone makes a decoy bearing likelier to catch the world the ship
    /// actually wants.
    pub intercept_cone_radians: f64,
    /// **How often a picket takes another look** (R-WAR10, T-120), in years.
    ///
    /// An interception is a guess made on one observation; this is the cadence
    /// at which fresh light lets the picket revise it. Shorter makes deception
    /// harder to sustain and costs events; longer makes a feint durable.
    ///
    /// **Placeholder, 25 yr** (R-WAR12) — roughly a third of a colony ship's
    /// 25-ly crossing, so a chase gets two or three looks.
    pub intercept_reassess_years: f64,
    /// Fraction of a center's local density mined into its stockpile per cycle.
    pub center_mining_fraction: f64,
    /// Logistic regrowth rate of planetary **biosphere mass** per production
    /// cycle, as a fraction of the remaining deficit below `bio_max`.
    ///
    /// Biosphere is the one renewable stock (L6): population growth consumes it
    /// 1:1 and it grows back on its own. The rate is what turns a razed
    /// ecology into a *durable* wound rather than a momentary one — set it high
    /// and biological damage is cosmetic, set it low and a strike costs the
    /// victim centuries. **Placeholder magnitude** pending MC (R-O63); `0.10`
    /// recovers roughly a third of a deficit over four cycles.
    pub biosphere_regen_rate: f64,
    /// **Re-task a mining pair when its rock runs dry**, instead of leaving the
    /// miner and its freighter parked on a dead world for the rest of the match.
    ///
    /// A pair is built for one rock: `Shuttle { outpost, .. }` fixes the pickup
    /// leg at spawn and only the *delivery* leg is need-routed, so exhaustion
    /// used to end both hulls' working lives. Measured on seed 1 at the shipped
    /// defaults (`examples/mining_probe -- census`): **2,029 of 2,188 outposts
    /// mine out**, a rock lasts a mean of **808 years**, and **39% of all
    /// outpost-years are spent on an exhausted one** — a miner and a freighter
    /// each, paid for and idle.
    ///
    /// With this on, an exhausted pair goes to Reserve (roles §4.6 — standing
    /// and re-taskable, never auto-scrapped) and the next center that wants a
    /// mining pair takes the reserved hulls nearest its target instead of
    /// buying new ones: no mineral cost, no build delay, only the flight.
    pub recycle_mining_pairs: bool,
    /// Fraction of an outpost's density extracted per mining tick.
    ///
    /// **MC-ratified at 0.238** by a verified gradient step (`gradient_probe`
    /// then `gradient_step`): elasticity +14.5 ± 5.8 points per ln, moved α = 0.5 along
    /// the normalized gradient and confirmed on the same CRN seeds. The step as
    /// a whole bought **+10.99 ± 1.86 points** of coverage, 38.26% → 49.25%.
    /// Not a solo optimum — one component of a joint move, and it should be
    /// re-derived jointly if any of the other three changes.
    ///
    /// The weakest of the four: 14.5 against 2 SE of 11.6 clears significance
    /// but not comfortably. First candidate to re-check on a wider bed.
    pub outpost_mining_fraction: f64,
    /// **The crowding exponent β** (`Hyades_industry.md` §4.3, T-71).
    ///
    /// Work at a site is `W(n, S) = N(S)^(1−β) · n^β`, so β = 1 is no crowding
    /// at all and β = 0 makes every extra unit of capacity worthless.
    /// **Placeholder `1/2`** — §4.3's own value, never measured (R-IND18).
    pub crowding_beta: f64,
    /// **Workable veins per Band of deposit mass** (`Hyades_industry.md` §4.2,
    /// T-71) — `N(S) = veins_per_band^(band(S) − 1)`.
    ///
    /// This is the term whose absence would have killed the mining ramp. A bare
    /// `n^β` crowds a `Band I` pebble and a `Band IV` seam identically, so
    /// nobody would ever put a large crew anywhere; the design wants hundreds or
    /// thousands of miners on a high-value outpost. **Placeholder `10`** — "a
    /// decade per Band", the design's own language for an order of magnitude
    /// (R-IND18).
    pub veins_per_band: f64,
    pub mining_tick_years: f64,
    /// Density below which a body is considered mined out.
    pub density_floor: f64,
    /// The **reference hold**, in kilotons — the scale factor on
    /// [`HullType::cargo_capacity`]'s geometric ladder.
    ///
    /// Every other hull's capacity is this times its usable-volume ratio to
    /// [`REFERENCE_MEDIUM_RADIUS`] (R-O58), so a Limited hull carries nothing
    /// and a General one carries far more than twice as much.
    ///
    /// ~~What a Medium hull carries~~ — **it is the hold of a hull at the
    /// reference radius √3, which the Medium hull only has when
    /// `medium_fleet_size == 3`.** The normalizer is a constant on purpose (see
    /// [`REFERENCE_MEDIUM_RADIUS`]); it is this doc line that was stale.
    ///
    /// **Ratified at 1.0 — `KT(I)`, one kiloton** (§2.6, R-MC15), where the
    /// spec puts `Band I` for every quantity on the mass ladder. At the
    /// ratified cost ladder the Medium radius is `√5` and a Medium hull carries
    /// **4.81 kt**, so this field and the hull's real hold still differ by the
    /// normalizer; making them the same number needs the per-`(role, size)`
    /// thickness and `η` of §2.3 (T-56 stage 3c).
    ///
    /// **Adopting it was free, and provably so.** On top of the ratified cost
    /// ladder, moving this 5.0 → 1.0 cuts every hold five-fold — Medium
    /// 24.07 → 4.81 kt, General 2,852 → 570 kt — and reproduces the four-seed
    /// bed **bit-identically** (`examples/hull_ladder`). Both values sit above
    /// the binding threshold the table below already records.
    ///
    /// **That matters for the table, which is why it is corrected here.** Its
    /// x-axis is this field, not the hold any hull actually has, and since
    /// R-O58 the cost ladder *is* the capacity ladder — so `medium_fleet_size`
    /// silently rescales what every row means. The table was taken at
    /// `medium_fleet_size = 4.45`, where "past roughly 1–5" meant *past roughly
    /// 0.19–0.96 kt of real Medium hold*. At the ratified ladder this field's
    /// 1.0 is a 4.81 kt hold, already clear of it. AGENTS.md §2: a parameter
    /// that reaches the objective through a derived quantity cannot be swept
    /// alone.
    ///
    /// **This is a floor requirement, not a tuning dial** — measured, not
    /// assumed (`examples/binding_check.rs`, 4 seeds, 4,000 yr):
    ///
    /// | `cargo_unit_size` | 0.05 | 0.2 | 1.0 | 5.0 | 25 | 100 |
    /// |---|---|---|---|---|---|---|
    /// | mean coverage | 2.7% | 20.6% | 36.9% | 38.3% | 38.3% | 38.3% |
    ///
    /// The results at 5, 25 and 100 are **bit-identical**: past roughly 1–5 the
    /// hold stops binding, because `load = cap.min(avail)` and an outpost never
    /// accumulates a full hold between visits. Below that it is a cliff, not a
    /// slope — at 0.2 the economy loses half its coverage and at 0.05 it dies.
    ///
    /// So there is nothing to gain by raising it and a great deal to lose by
    /// lowering it. `gradient_probe` correctly reports its local elasticity as
    /// **exactly zero on every seed**; that is a true statement about this
    /// operating point and not a wiring bug, which is what the wide sweep was
    /// run to establish.
    pub cargo_unit_size: f64,

    /// **Transit discount rate `λ`, per year** — how fast the value of a
    /// delivery decays with time in flight
    /// (`Hyades_politics_trade_and_intelligence.md` §1.3).
    ///
    /// One constant with two jobs, which is the whole reason it is a single
    /// number: on the Exchange it is the travel-time discount *and* the `$`
    /// sink (the seller receives `E·exp(−λt)` and the remainder is burned); in
    /// the engine today it is what makes freighter routing trade need against
    /// distance instead of chasing the neediest center across the galaxy.
    ///
    /// **Ratified at `0.01` (half-life 69 yr) — R-P2's condition is met, and
    /// by a wide margin.** `examples/lambda_routing.rs`, 3 seats, 3 seeds,
    /// 4,000 yr:
    ///
    /// | λ | half-life | mean coverage |
    /// |---|---|---|
    /// | 0 (`most_needed_center`) | ∞ | 14.35% |
    /// | 0.002 | 347 yr | 27.71% |
    /// | 0.005 | 139 yr | 35.20% |
    /// | **0.010** | **69 yr** | **39.04%** |
    /// | 0.020 | 35 yr | 36.88% |
    /// | 0.050 | 14 yr | 36.74% |
    ///
    /// A genuine interior optimum, not an endpoint, and **2.7× the shipped
    /// baseline** — a larger effect than the entire five-parameter doctrine
    /// search produced. The scale is physically sensible: a laden hop of
    /// 10–30 ly at 1 g takes 20–45 yr, so a 69-year half-life discriminates
    /// exactly at the range real hauls happen.
    ///
    /// `λ = 0` still reduces exactly to `most_needed_center`, which remains the
    /// permanent oracle (design law #5) and is still tested as such.
    ///
    /// **Re-chosen at `0.04` by Monte Carlo on the tree composite** (T-147,
    /// politics §1.8's re-ratification, with [`Self::max_pickup_stops`] at `6`;
    /// appendix §D.53). The table above is coverage alone at the old operating
    /// point. On the twin bed with per-color works bills, `λ` and the stops a
    /// leg may make interact: at two stops nothing above `0.02` gains, and at
    /// four to six `0.02`–`0.04` is a plateau, `0.04` highest and `0.05` below
    /// it. Placeholder magnitude within that plateau.
    pub trade_decay_lambda: f64,
    /// **`Y_super`** — super mass out per basic mass in (galaxy §4.2, cost curve
    /// §5.0): `3 basics → 2 supers + 1 slag`. R-M2's value; placeholder.
    pub super_yield: f64,
    /// **`Y_apex`** — apex mass out per super mass in: `2 supers → 1 apex + 1
    /// slag`, drawn from Red, Green and Blue in equal parts (the author's
    /// ruling). R-M2's value; placeholder.
    pub apex_yield: f64,
    /// **The `$` faucet rate** — `$` minted per kilotonne of fabrication capacity
    /// per year (`Hyades_politics_trade_and_intelligence.md` §1.5, T-82).
    ///
    /// `$_income = base · production`, with **production the works fabrication
    /// rate**, which is what R-P3 ratified: income tracks what an empire can
    /// *make*, not how many people it has, so the biggest empire does not also
    /// automatically hold the deepest purse.
    ///
    /// **R-P16 is resolved rather than shipped.** §10.3 decided to ship this
    /// against infrastructure stock as an explicit placeholder *because T-74 had
    /// not landed and there was no fabrication rate to read*. T-74 has landed,
    /// so the faucet reads the real quantity and the placeholder is not needed.
    ///
    /// **Placeholder magnitude** (R-P2) — nothing spends `$` yet, so no
    /// measurement can price it.
    pub dollar_per_fabrication: f64,

    /// **Years before the first round barrier fires** (`Hyades_netcode.md` §1).
    ///
    /// The opening is deliberately card-free: seats bootstrap survey and
    /// colonization from their homeworlds before anyone can play. Default
    /// **200 yr** — two centuries — proposed for the initial implementation and
    /// **to be tuned by Monte Carlo and playtesting** (R-P12).
    pub years_to_first_round: f64,
    /// **Years between round barriers.** Default **400 yr** — four centuries.
    /// At the 4,000-year horizon that is ~10 rounds, which is the board-game
    /// round count the 30–45 minute target implies. Also **MC- and
    /// playtest-tunable** (R-P12); `0.0` disables the round layer entirely.
    pub years_per_round: f64,

    /// Fraction of a scrapped vehicle's `general_vehicle_cost`-equivalent
    /// value recovered into the nearest friendly colony's stockpile
    /// (`Hyades_vehicle_roles.md` §4.6 — the mineral-recovery reasoning is
    /// confirmed, the recovery *rate* is a placeholder pending MC).
    pub scrap_recovery_fraction: f64,

    pub seed: u64,
}

/// Default for [`SimConfig::recycle_mining_pairs`]. Kept as a named constant
/// rather than a literal because it is the switch an A/B measurement flips —
/// `examples/mining_probe -- recycle` compares both settings on the same seeds.
///
/// **`true`, ratified on request** ("use the mining outpost strategy that leads
/// to the greatest amount of colonies"). Paired on the **8-seed** bed:
/// **+1.69 ± 0.53 points of colonies** (3.2 SE), 47.67% → 49.36%, per-seed
/// [+0.5, +0.1, +3.0, +1.2, +1.5, +3.7, +0.0, +3.5] — up on every seed, down on
/// none. The standard four could not resolve it (+1.19 ± 0.64, 1.9 SE) because
/// seed 42 alone swings +3.0 points.
///
/// It is by a wide margin the largest effect available on this surface, which
/// says more about the surface than about the effect: five of the six mining
/// *knobs* cannot be told from noise at all
/// (`docs/experiments/` §A.5). Tuning was exhausted; this
/// is a term.
pub const RECYCLE_MINING_PAIRS_DEFAULT: bool = true;

impl SimConfig {
    /// **Is the derived hull ladder usable?** `None` if fine, `Some(reason)` if
    /// the configuration produces a degenerate one.
    ///
    /// **T-56 stage 3c untied the two ladders**, and this check changed with
    /// them. Radius used to be `sqrt(cost / cost_Limited)` with capacity
    /// `(r − 1)³` against a fixed reference, so `medium_fleet_size` was
    /// simultaneously the price and the hold. Cost is now the shell volume and
    /// capacity the hold volume — two functions of one body, separated by a
    /// ratified per-hull `τ` — so a price change no longer silently rescales
    /// every cargo bay.
    ///
    /// **Two failures, and they are different in kind.**
    ///
    /// - `medium_fleet_size ≥ limited_fleet_size` is a **naming contradiction**:
    ///   a hull the taxonomy calls bigger would cost no more, and (via the
    ///   solve) be no larger. Refused.
    /// - A hull priced below its own skin — `4·cost·η < τ³` — is a **geometric
    ///   impossibility**: the quadratic in `hull_radius` has no real root, and
    ///   design law #16 makes the resulting NaN a fatal error rather than a
    ///   value. Refused here, at construction, so it can never reach hashed
    ///   state. At the ratified ladder the tightest margin is the Limited
    ///   Offensive hull's, 24× clear.
    ///
    /// **There is no "too close" soft bound**, and the reason is worth keeping.
    /// An earlier version refused `r_M < 1.25` because the General : Medium
    /// capacity ratio blew up there — an artifact of normalizing capacity
    /// against the *live* Medium radius, i.e. dividing by a quantity that goes
    /// to zero. There is no normalizer at all now. A narrow ladder just means
    /// the Medium hull is nearly all shell and hauls nearly nothing, which is a
    /// real economic consequence rather than a modeling failure.
    pub fn hull_ladder_fault(&self) -> Option<&'static str> {
        if self.medium_fleet_size >= self.limited_fleet_size {
            return Some(
                "medium_fleet_size >= limited_fleet_size: the Medium hull is no larger than the \
                 Limited one, so a hull the taxonomy calls bigger is in fact smaller",
            );
        }
        for hull in HullType::ALL {
            let g = hull.geometry();
            let tau = g.shell_thickness.hull_units();
            let material = hull.cost_fraction(self) * self.general_vehicle_cost * g.shape_efficiency;
            // The discriminant of the radius solve, checked directly: NaN first,
            // because a NaN comparison is false either way round and design law
            // #16 makes it fatal rather than merely wrong.
            let disc = 12.0 * tau * material - 3.0 * tau * tau * tau * tau;
            if disc.is_nan() || disc < 0.0 || !hull.hull_radius(self).is_finite() {
                return Some(
                    "a hull is priced below its own shell (4·cost·η < τ³): the radius solve has no \
                     real root, which would put a NaN in replicated state (design law #16)",
                );
            }
        }
        None
    }

    pub fn new(seed: u64) -> Self {
        SimConfig {
            horizon_years: 4000.0,
            cycle_years: 5.0,
            rate_reference_years: 50.0,
            drive_specific_thrust: 18.21,
            structural_drive_fraction: 0.05,
            drive_volume_fraction: 0.01,
            max_pickup_stops: 2,
            build_lead_years: 2.0,
            fab_cap: 0.1,
            // "requires 1 pop as cargo to start a new colony" — confirmed,
            // not a placeholder (`Hyades_vehicle_roles.md` §4.2/R-V9).
            colony_seed_pop: BandTier::I,
            // 120 — ratified with the snowball defaults: a 40-hop chain retired
            // scouts while most of the galaxy was still dark.
            max_survey_hops: 120,
            medium_min_level: BandTier::II,
            limited_min_level: BandTier::II,
            general_vehicle_cost: 1.0,
            medium_fleet_size: 10.0,
            limited_fleet_size: 50.0,
            homeworld_start_minerals: 3.0,
            enforce_roster: false,
            // Off: the mechanic is unratified and every measured number in the
            // tree was taken without it. See the field doc.
            // **On by default since T-125 — the author's decision** (R-IND23):
            // without it population is not a factor of production and no
            // Growth card can reach its own tree's stock.
            population_staffs_industry: true,
            intercept_cone_radians: 0.15,
            intercept_reassess_years: 25.0,
            recycle_mining_pairs: RECYCLE_MINING_PAIRS_DEFAULT,
            center_mining_fraction: 0.15,
            biosphere_regen_rate: 0.127,
            outpost_mining_fraction: 0.238,
            crowding_beta: 0.5,
            veins_per_band: 10.0,
            mining_tick_years: 50.0,
            density_floor: 0.01,
            cargo_unit_size: 1.0,
            trade_decay_lambda: 0.04,
            super_yield: 2.0 / 3.0,
            apex_yield: 0.5,
            dollar_per_fabrication: 1.0,
            years_to_first_round: 200.0,
            years_per_round: 400.0,
            scrap_recovery_fraction: 0.5,
            seed,
        }
    }
}

/// Per-empire end-of-run summary.
#[derive(Clone, Debug, Default)]
pub struct PlayerReport {
    pub planets_owned: usize,
    pub colonies: usize,
    pub mining_outposts: usize,
    /// The empire's people, **as a mass** — see
    /// [`crate::snapshot::PlayerSnapshot::total_population`] for why a sum of
    /// Bands would not mean anything.
    pub total_population: Kilotons,
    pub scanned: usize,
}

/// The Monte-Carlo-readable outcome of a run.
#[derive(Clone, Debug)]
pub struct SimReport {
    pub time_years: f64,
    pub events_processed: u64,
    pub players: Vec<PlayerReport>,
    pub planets_scanned_total: usize,
}

/// One group from [`Simulation::fleets_at`]: an owner's same-[`Role`] ships
/// currently in the same theater. A query result, not stored state.
#[derive(Clone, Debug)]
pub struct FleetSummary {
    pub owner: u32,
    pub role: Role,
    pub theater: PlanetId,
    pub ships: Vec<Entity>,
}

// =====================================================================
// Simulation = World (components) + resources (scheduler/policies).
// =====================================================================

/// The simulation: an ECS [`World`] plus the discrete-event resources.
pub struct Simulation {
    world: World,
    config: SimConfig,
    /// Reused buffer for `fill_survey_candidates` — see that method. Not state:
    /// cleared on every use, so it never affects results.
    survey_scratch: Vec<SurveyView>,
    /// **Each seat's unvisited worlds, in planet order, pruned as they are
    /// visited** (T-126). `visited` only grows, so a world dropped from this
    /// list never needs to come back, and a stable `retain` keeps the ascending
    /// order the survey scan has always walked in — the same compaction T-101
    /// used on the production scan, and bit-identical for the same reason.
    /// Filled lazily on a seat's first survey.
    survey_unvisited: Vec<Option<Vec<Entity>>>,
    bands: PopBands,

    planet_entity: Vec<Entity>,
    /// Memo for [`Simulation::mineral_bands`], indexed by `PlanetId`. `Cell`
    /// rather than `RefCell` because the entry is `Copy` and the engine is
    /// single-threaded by construction (§4: no threads), so this costs a load
    /// and a store and carries no borrow flag.
    mineral_band_cache: Vec<core::cell::Cell<([f64; 3], [f64; 3])>>,
    player_entity: Vec<Entity>,
    /// **Each seat's centrality field, per planet** (T-07): `exp(−d / s)` with
    /// `d` the distance to the seat's **nearest** center, indexed by
    /// `PlanetId`. Raised by one center's term in [`Simulation::claim_planet`],
    /// rebuilt by
    /// [`Simulation::ensure_hub_field`] when a seat loses a center or its
    /// `centrality_scale` moves — see `hub_field_scale`.
    hub_field: Vec<Vec<f64>>,
    /// The `centrality_scale` each seat's `hub_field` was built at; `NaN`
    /// means stale. `NaN` compares unequal to every scale, so one test covers
    /// both a loss of a center and a Doctrine write.
    hub_field_scale: Vec<f64>,
    /// **The planets each seat owns, in entity order** — an index over
    /// `world.owner`, written with it in [`Simulation::claim_planet`] and at
    /// construction, so a freight decision walks an empire's own centers
    /// rather than the galaxy (R-MX8 put one such walk on every milk-run stop).
    owned_planets: Vec<Vec<Entity>>,

    autopilots: Vec<Box<dyn Autopilot>>,
    queue: BinaryHeap<Reverse<Event>>,
    /// Seeded RNG resource. Reserved for stochastic systems (the wreck roll, sim
    /// §4); the colonization/growth slice is deterministic without it.
    #[allow(dead_code)]
    rng: Rng,
    clock: f64,
    seq: u64,
    events_processed: u64,
    /// Outpost indices with an active mining tick (dedup).
    active_mines: BTreeSet<u64>,
    /// Which miners are working which outpost, so exhaustion can find the hulls
    /// it stranded — and so extraction knows how many hands are on the rock
    /// (T-57). Keyed by outpost entity index; `BTreeMap` for deterministic
    /// iteration, like every other collection in here, and the crew is a `Vec`
    /// in arrival order for the same reason.
    ///
    /// **It was one `Entity` until T-57.** A mining outpost could only ever have
    /// a single operator *by data structure*, which is why "how many miners per
    /// outpost" was not a value anyone could tune — there was no term in the
    /// model for it.
    mine_crew: BTreeMap<(u32, u64), Vec<Entity>>,
    /// **The tuned combat surface** (T-111) — the same `CombatConfig` the arena
    /// sweeps with, held here so the simulation resolves fights with the engine's
    /// one fighting model rather than a second set of constants.
    ///
    /// Everything in it is globally Monte-Carlo-tuned and may not be changed
    /// silently (the working agreement). It is not part of `SimConfig` because
    /// `SimConfig` is the *economy*'s surface and these are weapons; keeping them
    /// apart is what lets `tests/balance.rs` hold its goldens while the economy
    /// moves underneath. Override with [`Simulation::set_combat_config`].
    combat: CombatConfig,
    /// **Who is holding each unclaimed world, and since when** (T-112).
    ///
    /// Planet id → `(seat, hull, established_at)`. One picket per world: a
    /// second adds no denial, so the first to arrive holds it and later
    /// arrivals are redundant.
    ///
    /// `established_at` is not bookkeeping — it is the **light-lag origin**. A
    /// rival learns of the picket no earlier than `established_at +
    /// distance / c`, and that gap is the whole counterplay window (card
    /// contract §2: *"a reaction to a detected fleet is scheduled by the
    /// distance to the responder"*).
    ///
    /// **Several hulls may hold one world** (T-125, author's specification:
    /// "pickets can accumulate at more than one per site, like miners"). The
    /// holder is one seat; the stack is every hull that seat has standing
    /// there, oldest first, and all of them defend it.
    picket: BTreeMap<u64, (u32, Vec<Entity>, f64)>,
    /// **Pickets in flight, per world** (T-113) — how many hulls this empire
    /// has already dispatched to hold a world that nobody holds yet.
    ///
    /// Needed because [`Doctrine::picket_claims_target`] fires on a *state*
    /// (the world is not held) that a hull already under way is on its way to
    /// change. Without it a center lays down a fresh picket every decision for
    /// the whole voyage, which is waste rather than a runaway — `picket_reserve`
    /// still bounds the empire — but it is waste on the expansion loop's own
    /// budget.
    ///
    /// Marking the world held at *dispatch* would be the cheaper index and is
    /// wrong: `picket` is what `picket_blocks` reads to turn a rival colonizer
    /// back, so an entry written before the hull arrives would deny at a
    /// distance with no light-lag — the exact instant global state change
    /// design law #15 exists to rule out.
    ///
    /// Leak-free because the only exit from "in flight" is `PicketArrive`,
    /// which `spawn_courier` schedules unconditionally, and an in-flight hull
    /// is at no site so no engagement can destroy it.
    picket_inbound: BTreeMap<u64, u32>,
    /// **How many haulers each center is the destination of** (T-99): the
    /// hulls in role `Freighter` whose [`Shuttle::destination`] is that
    /// center, keyed by the center's entity id. [`Self::freighter_hull`] reads
    /// it to size a new hauler for its share of the center's fabrication rate.
    ///
    /// Maintained, not recounted, and kept exact by one rule: every write of a
    /// role or a destination goes through [`Self::set_role`] /
    /// [`Self::set_destination`], which call [`Self::recount_hauler`].
    /// `hauler_post` is the other half — the center each vehicle is counted
    /// at — so a change moves one count from the old center to the new one
    /// with no scan. `the_hauler_census_matches_a_full_scan` checks it against
    /// a scan after a run.
    haulers_bound: BTreeMap<u64, u32>,
    hauler_post: BTreeMap<u64, Entity>,
    /// **How many worlds each seat is holding**, so the build decision can ask
    /// in `O(1)`. Derivable from [`Self::picket`] by scanning it, which is
    /// hundreds of entries on a run that plays the card — §4's locality rule
    /// forbids that on a decision path.
    picket_count: Vec<u32>,
    /// **Who is standing at each rival port** (T-123, R-WAR16) —
    /// `(center, seat) → hull`.
    ///
    /// Kept apart from [`Self::picket`] because the two answer different
    /// questions: a picket holds *unclaimed* ground against a colony ship's
    /// arrival, a blockader stands on a rival's *owned* center against its
    /// departure. Keyed center-first so the launch path finds every hull
    /// standing at one port with a range read.
    ///
    /// **A stack, like a mining crew** (T-125): several of one seat's hulls
    /// may stand at one port, and all of them fight what leaves it.
    blockade: BTreeMap<(u64, u32), Vec<Entity>>,
    /// **Blockaders in flight**, `(seat, center)`, so a port already being
    /// covered is not chosen again. Cleared on `PicketArrive`, the only exit.
    blockade_bound: BTreeMap<(u32, u64), u32>,
    /// **The rival launches each seat has seen**, per port (T-123):
    /// `center → count`, indexed by observing seat.
    ///
    /// Written by [`EventKind::LaunchSeen`], which lands at the observer's
    /// capital `distance / c` after the drive lit. This is the store a
    /// blockader's placement reads, and it holds nothing light has not
    /// delivered (design law #15).
    launches_seen: Vec<BTreeMap<u64, u32>>,
    /// **The same sightings, in the order they arrived, for recency** (T-125,
    /// R-WAR18): `(seen_at, port)` per observing seat, pruned to the last
    /// [`SimConfig::intercept_reassess_years`]. Launch origins move as colonies
    /// become centers, so a cumulative count parks hulls on ports whose traffic
    /// has gone elsewhere; this window is what placement ranks by.
    launches_recent: Vec<VecDeque<(f64, u64)>>,
    /// **Every colony-ship launch, in order** (T-125): `(depart, port,
    /// launcher)`. A launch is an event whose light reaches every capital in
    /// time whether or not anyone is watching; this is what a seat that starts
    /// blockading mid-game recalls — only the launches whose light has already
    /// arrived (`recall_seen_launches`).
    launch_history: Vec<(f64, u64, u32)>,
    /// **Armed hulls in play** (T-133): the shooters encounter detection
    /// checks every new trajectory against. Empty in a game nobody played the
    /// Warfare card in, which makes detection one `is_empty()` per trajectory.
    armed: BTreeSet<Entity>,
    /// **Armed hulls that may fire on an unarmed one** — `armed` less the
    /// sentries, which fire only on armed hulls (T-139). Detection for an
    /// unarmed hull walks this; equal to `armed` in a game without sentries.
    open_fire: BTreeSet<Entity>,
    /// **Per shooter, the hulls it has in reach and fires on** (T-133).
    in_reach: BTreeMap<Entity, BTreeSet<Entity>>,
    /// Shooters with a discharge scheduled — one loop per shooter.
    firing: BTreeSet<Entity>,
    /// Shots a discharge has committed and not yet landed, per shooter.
    pending_hits: BTreeMap<Entity, Vec<(Entity, f64)>>,
    /// **Missile rounds in flight** (T-139), by launch id.
    missiles: BTreeMap<u64, missile::Missile>,
    /// The next round's id.
    next_missile: u64,
    /// **Warhead energy in flight at each target**, kJ — a launcher does not
    /// fire rounds a target is already owed.
    missile_inbound: BTreeMap<Entity, f64>,
    /// **The time each beam hull's mounts are committed to point defense**
    /// (T-139, R-WAR45 ruled): `(start, end)` intervals, in order and not
    /// overlapping. A discharge inside one delivers nothing offensive.
    pd_busy: BTreeMap<Entity, Vec<(f64, f64)>>,
    /// **Spent rounds**, kt: every round ends as debris, whatever it did.
    ordnance_debris: f64,
    /// **Sentries per center** (T-139): ordered, posted or standing — what
    /// the build branch counts, so a lost one leaves a place a priced build
    /// may fill (R-WAR46 ruled: replacing losses is a pricing question).
    sentries: BTreeMap<u64, Vec<Entity>>,
    /// **Sentries each center has lost to fire** (R-WAR47): what
    /// `Doctrine::sentry_loss_price` multiplies into the next one's price.
    sentries_lost: BTreeMap<u64, u32>,
    /// **Ammo runs in flight**, by `(seat, post)`: the hauler flying it.
    ammo_runs: BTreeMap<(u32, u64), Entity>,
    /// **Missile hulls flying to a center to rearm**: `(post, center)`.
    rearm_trips: BTreeMap<u64, (Entity, Entity)>,
    /// **Rounds a center's hulls wait on and it cannot make**, kt — its bid
    /// in the ordnance book (T-139).
    ordnance_short: BTreeMap<u64, f64>,
    /// Missile and supply counts since the run began (T-139).
    missile_stats: MissileStats,
    /// **Hulls fired on at their destination** since their current trajectory
    /// began — hit by a shooter whose fire distance covers the world they are
    /// flying to. A colony ship among them does not found (T-133, the
    /// author's ruling).
    fired_on_at_destination: BTreeSet<Entity>,
    /// **One decision per fleet per shooter** (T-133, R-WAR30): the fleet is
    /// the unit that decides, so a second hit from the same shooter on the
    /// same fleet raises nothing.
    responded: BTreeSet<(FleetKey, Entity)>,
    /// Per seat, worlds it believes an enemy holds — where a threat was seen
    /// or a shot came from. A retargeting colony ship avoids them.
    threatened: Vec<BTreeSet<u64>>,
    /// **Per seat, ports it has seen missile sentries guard** (T-139): a
    /// picket of that seat was turned away from them. It blockades none.
    sentried: Vec<BTreeSet<u64>>,
    /// Ore an outpost has extracted **for one player**, awaiting a freighter.
    ///
    /// Keyed by `(player, outpost)`, and that is the correction: the rock's
    /// `stockpile` component is one pile per *planet*, so two empires working
    /// the same body were filling and drawing from the same heap — either could
    /// haul away what the other's miners dug. Outposts are never claimed
    /// (`claim_planet` is for colonies), so nothing stopped it.
    ///
    /// **The body is shared; the pile is not.** `density` stays per-planet
    /// because a rock is one physical object and every crew on it depletes the
    /// same ore — contesting a field is a real mechanic, and a card that lets
    /// an empire draw from a rival's pile is a *card*, not the default.
    /// Every empire's minerals, by planet — see [`Holdings`] (T-134).
    holdings: Holdings,
    /// **Hulls away on a side duty, and the leg each is on** (T-134 stage 2),
    /// keyed by entity id.
    side_runs: BTreeMap<u64, SideRun>,
    /// Freight runs miners have made, for the census.
    side_run_count: u64,
    /// Freight runs colony ships have made before embarking, for the census.
    embark_run_count: u64,
    /// **Pickets away from their posts at a pitched battle** (T-134 stage 2),
    /// keyed by entity id. Counted in flight to their post on
    /// [`Self::picket_inbound`] (and [`Self::blockade_bound`] for a port)
    /// from the moment they leave, so the return is an ordinary
    /// `PicketArrive`.
    sorties: BTreeMap<u64, fire::Sortie>,
    /// Posted pickets a battle's light is on its way to, and the battle — its
    /// site, its world and when it is believed decided. The first one seen;
    /// the rest arrive while the picket is already answering.
    battle_called: BTreeMap<u64, (Vec3, Entity, f64)>,
    /// Sorties pickets have flown, for the census.
    sortie_count: u64,
    /// **The cross-empire Exchange** (T-84). Rebuilt and cleared at the round
    /// barrier (§10.5), never continuously — a continuous book makes price a
    /// function of event ordering, and two clients that tie-break a match
    /// differently clear at different prices, which is an unreproducible desync.
    exchange: Exchange,
    /// Whether the round barrier posts to the Exchange at all (T-84).
    ///
    /// Exists for the inertness ablation and nothing else: `AGENTS.md` §2 puts
    /// ablation first among the three kinds of proof, and "posting changes
    /// nothing" is only checkable against a run that did not post.
    exchange_posting: bool,
    /// Whether a struck contract is ever scheduled to settle (T-77).
    ///
    /// Separate from `exchange_posting` so the two stages stay separable: with
    /// posting on and this off, contracts are struck and `$` is escrowed and
    /// **no kilotonne moves**, which is what makes §10.7's stage-4 inertness a
    /// checkable claim rather than one T-77 silently invalidated. It is also
    /// the ablation for attributing T-77's own effect.
    exchange_settlement: bool,
    /// Per-player pools of hulls whose rock ran dry, awaiting re-tasking. Push
    /// order is event order, so these are deterministic; selection is by
    /// distance to the new target, not by position in the pool.
    reserve_miners: Vec<Vec<Entity>>,
    reserve_freighters: Vec<Vec<Entity>>,
    /// Per seat, [`Shipping`].
    shipping: Vec<Shipping>,
    /// **Haulers sent to each rock, and lost there** — wrecked, or withdrawn
    /// from it under fire — keyed `(seat, rock)` (T-147). What a hauler's price
    /// reads to see the loss (R-WAR47's rule, applied to freight).
    hauler_record: BTreeMap<(u32, u64), (u32, u32)>,
    /// **What each hauler has set out to load** (T-147): `(seat, pile, kt per
    /// color)` by hauler, from the delivery that chose the pile to its arrival
    /// there ([`Simulation::best_source`]).
    route_claims: BTreeMap<u64, (u32, u64, [f64; 3])>,
    /// The same claims summed per `(seat, pile)`, so a pile is priced net of
    /// what haulers already flying to it will lift.
    route_reserved: BTreeMap<(u32, u64), [f64; 3]>,
    /// Each seat's last table of its centers' freight prices and when it was
    /// read ([`Doctrine::freight_price_age_years`]).
    demand_cache: RefCell<Vec<Option<PriceTable>>>,
    /// **Each center's standing order** — the order it wants most and cannot
    /// yet pay, because it owes a refined material the center neither holds nor
    /// can synthesize (`Hyades_matching.md` §10.4, the author's ruling on
    /// priced production). Recorded at the decision that chose it and cleared
    /// at the next decision unless chosen again, or when it is paid. Its
    /// refined shortfall is the demand freight and the Exchange answer, and
    /// what it owes is reserved from every other use of the holding
    /// ([`Simulation::available_at`]).
    standing: BTreeMap<u64, StandingOrder>,
    /// Optional diagnostic event log — off (records nothing) until
    /// [`Simulation::set_log_filter`] enables a category. See [`crate::log`].
    log: SimLog,
    /// Protocol round index (`Hyades_netcode.md` §1's third clock). Distinct
    /// from `clock`, which is sim years, and from anything wall-clock.
    current_round: u32,
    /// Count of card plays whose effect is not implemented yet.
    inert_card_plays: u64,
    /// Cards that landed, and planets claimed, since the run began — two of
    /// the events a declined decision waits on ([`Declined`]).
    cards_played: u64,
    claims: u64,
    /// Per empire: scanned worlds that rank as a colony or production center,
    /// and as a mining outpost at full pressure — the scans that can change a
    /// declined decision ([`Declined`]).
    scanned_colony_class: Vec<u64>,
    scanned_mining_class: Vec<u64>,
    /// **What each center's last declined decision is waiting on**, keyed by
    /// center ([`Declined`]).
    declined: BTreeMap<u64, Declined>,
    /// **Each center's economy clock** (T-95), keyed by center: where its
    /// current tick interval stands, so a band crossing can advance the
    /// economy part of the way and the tick advance the rest.
    econ_clock: BTreeMap<u64, EconClock>,
    /// **The hull Design each center last chose** (planet entity id), whose
    /// twin it keeps wanting until it can pay one (`FleetSeeding::twin_bill`).
    /// Empty unless a bed seeds twins.
    twin_design: BTreeMap<u64, (HullType, Class)>,
    /// **The forges, by `(empire, planet)`**, kept by each center's economy
    /// tick; a stale entry is filtered on read (`supply::forges_of`).
    forges: BTreeSet<(u32, u64)>,
    /// The supply run in flight to each yard (planet entity id).
    super_runs: BTreeMap<u64, Entity>,
    supply_stats: SupplyStats,
}

/// **What a picket saw of a colony ship** — the one observation its guess is
/// made from (R-WAR10, T-120). Bundled because the guess reads all three and
/// nothing else: where the ship left from, which way it is moving, and when
/// that light reached the picket.
#[derive(Clone, Copy, Debug)]
struct Sighting {
    origin: Vec3,
    bearing: Vec3,
    t_see: f64,
}

/// **A hull as it leaves the yard** — the type, and the minerals that bought it
/// (R-IND21, T-119).
///
/// One value rather than two parameters because they are one fact: a hull's
/// composition is meaningless without knowing which hull it is (the mass it
/// scales to comes from the type), and a type without a composition is the
/// guess this replaces. Every dispatcher takes it whole.
/// What [`Simulation::apply_hull_order`] decided before the bill, carried to
/// [`Simulation::dispatch_hulls`] (T-06): the job, the crew and its hauler,
/// and the hulls taken from Reserve.
struct HullPlan {
    role: Role,
    target: Option<PlanetId>,
    crew: usize,
    reused_miners: Vec<Entity>,
    reused_freighter: Option<Entity>,
    paired_freighter: bool,
    hauler: HullType,
    blockade_port: Option<Entity>,
    launch_delay: f64,
    bank_before: Minerals,
}

#[derive(Clone, Copy, Debug)]
struct BuiltHull {
    hull: HullType,
    /// The Design's class — with the hull, what the loadout is read from.
    class: Class,
    /// What the bank actually handed over. Scaled to the hull's own dry mass by
    /// `stamp_composition`, so a withdrawal that paid for several hulls splits
    /// by mass rather than being counted once per hull.
    mix: Minerals,
}

impl BuiltHull {
    /// A hull nobody paid for — the seed scouts the galaxy is generated with.
    /// `composition_of` reads the absent record as an even split and says so.
    fn unpaid(hull: HullType) -> Self {
        Self { hull, class: Class::Unnamed, mix: Minerals::default() }
    }
}

impl Simulation {
    /// Build a simulation, ingesting a generated [`Galaxy`] into the ECS world.
    pub fn new(galaxy: Galaxy, config: SimConfig, autopilots: Vec<Box<dyn Autopilot>>) -> Self {
        Self::new_logged(galaxy, config, autopilots, LogFilter::none())
    }

    /// [`Self::new`] with the log filter set **before** the galaxy is
    /// bootstrapped, so what happens at `t = 0` — the opening survey launches,
    /// the fleets the galaxy was generated with — is recorded. `set_log_filter`
    /// after construction has already missed it.
    pub fn new_logged(
        galaxy: Galaxy,
        config: SimConfig,
        autopilots: Vec<Box<dyn Autopilot>>,
        filter: LogFilter,
    ) -> Self {
        // Refuse a degenerate hull ladder rather than simulating one. A config
        // where nothing can carry cargo still *runs* — it produces numbers, and
        // they look like an economy's — which is exactly why this must be loud.
        // Design law #14's rule against benchmarking a broken configuration
        // only helps if the broken configuration is recognizable.
        if let Some(why) = config.hull_ladder_fault() {
            panic!("degenerate hull ladder: {why}");
        }
        let n = galaxy.homeworlds.len();
        assert_eq!(autopilots.len(), n, "need one autopilot per seat");
        let seeding = galaxy.fleets.clone();

        let mut world = World::new();

        let mut planet_entity = Vec::with_capacity(galaxy.planets.len());
        for pl in &galaxy.planets {
            let e = world.spawn();
            world.position.insert(e, pl.position);
            world.factors.insert(
                e,
                Factors::new(
                    pl.habitability,
                    // **Every world is at its pristine ceiling at t=0** — one
                    // generated value, read as a mass, used for both the stock
                    // and the ceiling. There is no design reason for a world to
                    // start below its own ceiling, and no generator spread to
                    // reconcile: `biomass == bio_max` here holds by
                    // construction rather than by convention.
                    pl.biosphere.in_kilotons(),
                    pl.biosphere.in_kilotons(),
                    // Galaxy generation states the starting whole Band; the engine stores
                    // the stock that whole Band costs (T-70).
                    infra_price_at_band(pl.infrastructure.round().bands().max(0.0) as usize, &config),
                ),
            );
            world.density.insert(e, pl.minerals);
            world.population.insert(e, pl.population);
            world.planet_id.insert(e, pl.id);
            if pl.is_homeworld {
                world.homeworld.insert(e, Homeworld);
            }
            if let Some(a) = pl.archetype {
                world.archetype.insert(e, a);
            }
            if let Some(o) = pl.owner {
                world.owner.insert(e, o);
            }
            planet_entity.push(e);
        }

        let mut player_entity = Vec::with_capacity(n);
        for &hw_pid in galaxy.homeworlds.iter().take(n) {
            let home = planet_entity[hw_pid.0 as usize];

            let e = world.spawn();
            world.player_info.insert(e, PlayerInfo { home });
            let mut k = Knowledge::default();
            k.scanned.insert(hw_pid);
            k.visited.insert(hw_pid);
            world.knowledge.insert(e, k);
            player_entity.push(e);
        }

        let mut sim = Simulation {
            world,
            config,
            survey_scratch: Vec::new(),
            survey_unvisited: vec![None; n],
            bands: galaxy.bands,
            mineral_band_cache: (0..planet_entity.len())
                .map(|_| core::cell::Cell::new(([f64::NAN; 3], [0.0; 3])))
                .collect(),
            planet_entity,
            player_entity,
            hub_field: vec![Vec::new(); n],
            hub_field_scale: vec![f64::NAN; n],
            owned_planets: vec![Vec::new(); n],
            autopilots,
            queue: BinaryHeap::new(),
            rng: Rng::new(config.seed),
            clock: 0.0,
            seq: 0,
            events_processed: 0,
            active_mines: BTreeSet::new(),
            mine_crew: BTreeMap::new(),
            combat: CombatConfig::default(),
            picket: BTreeMap::new(),
            picket_inbound: BTreeMap::new(),
            haulers_bound: BTreeMap::new(),
            hauler_post: BTreeMap::new(),
            picket_count: vec![0; n],
            blockade: BTreeMap::new(),
            blockade_bound: BTreeMap::new(),
            launches_seen: vec![BTreeMap::new(); n],
            launches_recent: vec![VecDeque::new(); n],
            launch_history: Vec::new(),
            armed: BTreeSet::new(),
            open_fire: BTreeSet::new(),
            in_reach: BTreeMap::new(),
            firing: BTreeSet::new(),
            pending_hits: BTreeMap::new(),
            missiles: BTreeMap::new(),
            next_missile: 0,
            missile_inbound: BTreeMap::new(),
            pd_busy: BTreeMap::new(),
            ordnance_debris: 0.0,
            sentries: BTreeMap::new(),
            sentries_lost: BTreeMap::new(),
            ammo_runs: BTreeMap::new(),
            rearm_trips: BTreeMap::new(),
            ordnance_short: BTreeMap::new(),
            missile_stats: MissileStats::default(),
            fired_on_at_destination: BTreeSet::new(),
            responded: BTreeSet::new(),
            threatened: vec![BTreeSet::new(); n],
            sentried: vec![BTreeSet::new(); n],
            holdings: Holdings { owned: ComponentStore::new(), elsewhere: BTreeMap::new() },
            side_runs: BTreeMap::new(),
            side_run_count: 0,
            embark_run_count: 0,
            sorties: BTreeMap::new(),
            battle_called: BTreeMap::new(),
            sortie_count: 0,
            exchange: Exchange::default(),
            exchange_posting: true,
            exchange_settlement: true,
            reserve_miners: vec![Vec::new(); n],
            reserve_freighters: vec![Vec::new(); n],
            shipping: vec![Shipping::default(); n],
            hauler_record: BTreeMap::new(),
            route_claims: BTreeMap::new(),
            route_reserved: BTreeMap::new(),
            demand_cache: RefCell::new(vec![None; n]),
            standing: BTreeMap::new(),
            current_round: 0,
            inert_card_plays: 0,
            cards_played: 0,
            claims: 0,
            scanned_colony_class: vec![0; n],
            scanned_mining_class: vec![0; n],
            declined: BTreeMap::new(),
            econ_clock: BTreeMap::new(),
            twin_design: BTreeMap::new(),
            forges: BTreeSet::new(),
            super_runs: BTreeMap::new(),
            supply_stats: SupplyStats::default(),
            log: SimLog::with_filter(filter),
        };
        for &e in &sim.planet_entity {
            if let Some(o) = sim.world.owner.get(e).copied() {
                sim.holdings.owned.insert(e, Minerals::default());
                sim.owned_planets[o.0 as usize].push(e);
            }
        }
        sim.bootstrap();
        sim.seed_fleets(&seeding);
        sim
    }

    /// **Build the fleets the galaxy was generated with** (T-133 follow-up,
    /// T-131's beds). Every fleet gets the same spend and its hull count from
    /// its Design's dry mass (R-O57), so the count is the engine's and not the
    /// bed's. The hulls are unpaid, like the opening survey craft: generated,
    /// not built.
    ///
    /// **A hull's role decides how it starts.** A mission role leaves its
    /// seat's home port through the engine's own launcher for that role, aimed
    /// by the engine's own rule — a scout at the survey frontier, a colony ship
    /// at the nearest known world it can found (the rule a retargeting colonist
    /// uses), a miner at the known rocks nearest first and round again, a
    /// freighter at its seat's generated mining sites in turn. A
    /// station role — picket, reserve — takes the fleet's position and
    /// velocity: parked at rest, or shedding the velocity from there. A
    /// mission hull with nowhere to go stands in Reserve at its home port.
    fn seed_fleets(&mut self, seeding: &crate::galaxy::FleetSeeding) {
        if let Some(bill) = seeding.twin_bill {
            for &pe in &self.player_entity {
                if let Some(r) = self.world.roster.get_mut(pe) {
                    r.set_twin(Some(bill));
                }
            }
        }
        // **A surveyed start**: each seat has scanned every world within the
        // known radius of its homeworld, so a colonizer or miner fleet has
        // somewhere to go at `t = 0`.
        if seeding.known_radius_ly > 0.0 {
            for p in 0..self.player_entity.len() {
                let home = self.world.player_info.get(self.player_entity[p]).unwrap().home;
                let at = *self.world.position.get(home).unwrap();
                let known: Vec<PlanetId> = self
                    .planet_entity
                    .iter()
                    .filter(|&&e| self.world.position.get(e).is_some_and(|q| q.distance(at) <= seeding.known_radius_ly))
                    .map(|&e| *self.world.planet_id.get(e).unwrap())
                    .collect();
                let k = self.world.knowledge.get_mut(self.player_entity[p]).unwrap();
                for pid in known {
                    k.scanned.insert(pid);
                }
            }
        }
        let mut sites: Vec<Vec<Entity>> = vec![Vec::new(); self.player_entity.len()];
        let mut next_site = vec![0usize; self.player_entity.len()];
        for f in &seeding.fleets {
            let mass = hull_dry_mass(f.hull, &self.config).kilotons();
            let count = (seeding.spend_kt / mass).round() as usize;
            assert!(count > 0, "a fleet spend of {} kt buys no {:?} ({mass} kt)", seeding.spend_kt, f.hull);
            let seat = f.seat;
            let home = self.world.player_info.get(self.player_entity[seat]).unwrap().home;
            let home_pos = *self.world.position.get(home).unwrap();
            let rocks = if f.role == Role::Miner { self.known_rocks(seat, home) } else { Vec::new() };
            for k in 0..count {
                let built = BuiltHull { hull: f.hull, class: f.class, mix: Minerals::default() };
                let e = Entity(self.world.next);
                let launched = match f.role {
                    Role::Scout => self.launch_survey(seat, home_pos, Vec3::ZERO, 0, 0.0, built),
                    Role::Colonizer => match self.nearest_colony_site(seat, f.hull, home, home_pos) {
                        Some((w, pid)) => {
                            self.mark_targeted(seat, pid);
                            self.spawn_courier(seat, Role::Colonizer, built, home, w, 0.0);
                            true
                        }
                        None => false,
                    },
                    Role::Miner if !rocks.is_empty() => {
                        let w = rocks[k % rocks.len()];
                        if k < rocks.len() {
                            sites[seat].push(w);
                        }
                        self.spawn_courier(seat, Role::Miner, built, home, w, 0.0);
                        true
                    }
                    Role::Freighter if !sites[seat].is_empty() => {
                        let outpost = sites[seat][next_site[seat] % sites[seat].len()];
                        next_site[seat] += 1;
                        self.spawn_freighter(seat, home, home_pos, outpost, f.hull, 0.0);
                        self.world.design_class.insert(e, f.class);
                        true
                    }
                    // A sentry fleet stands at its seat's homeworld, counted
                    // there as the center's sentries (T-139).
                    Role::Sentry => {
                        self.spawn_sentry(seat, built, home, 0.0);
                        true
                    }
                    _ => false,
                };
                if !launched {
                    self.world.spawn();
                    let station = matches!(f.role, Role::Picket | Role::Reserve);
                    let role = if station { f.role } else { Role::Reserve };
                    self.world.owner.insert(e, PlayerId(seat as u32));
                    self.set_role(e, role);
                    self.world.hull_type.insert(e, f.hull);
                    self.stamp_loadout(e, built);
                    self.world.home_center.insert(e, home);
                    let (at, velocity) = if station { (f.position, f.velocity) } else { (home_pos, Vec3::ZERO) };
                    if velocity.norm() == 0.0 {
                        self.park(e, at);
                    } else {
                        let accel = self.laden_accel(e);
                        self.world.motion.insert(e, Motion::from_moving(at, velocity, self.clock, accel));
                        self.track_changed(e);
                    }
                }
                // **A fleet generated with the galaxy is a whole Design**: a
                // missile Design starts with its magazine full, its rounds
                // generated with it as its hulls are.
                self.fill_magazine(e);
                self.log.push(
                    self.clock,
                    LogEvent::FleetGenerated {
                        player: seat as u32,
                        vehicle: e,
                        hull: f.hull,
                        class: f.class,
                        role: f.role,
                    },
                );
            }
        }
    }

    /// **The nearest known world a colony ship of `hull` from `home` can found,
    /// measured from `from`** — scanned, unowned, not already targeted by this
    /// empire, not believed held by an enemy (T-133). The colonist's rule: a
    /// retargeting colony ship and a generated one choose the same way.
    fn nearest_colony_site(&self, p: usize, hull: HullType, home: Entity, from: Vec3) -> Option<(Entity, PlanetId)> {
        let knowledge = self.world.knowledge.get(self.player_entity[p])?;
        let mut candidates: Vec<(f64, Entity, PlanetId)> = knowledge
            .scanned
            .iter()
            .filter(|pid| !knowledge.targeted.contains(**pid))
            .filter_map(|&pid| {
                let w = *self.planet_entity.get(pid.0 as usize)?;
                if self.world.owner.contains(w) || self.threatened[p].contains(&w.0) {
                    return None;
                }
                Some((self.world.position.get(w)?.distance(from), w, pid))
            })
            .collect();
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        candidates
            .into_iter()
            .find(|&(_, w, _)| self.colony_seed_for(hull, home, w).is_some_and(|k| k > Kilotons::ZERO))
            .map(|(_, w, pid)| (w, pid))
    }

    /// **The known rocks, nearest first** — where a generated miner fleet
    /// goes, one hull per rock and then round again, so crews stack by the
    /// engine's crowding law (T-71). A rock is what the seat's own autopilot
    /// classifies as a mining outpost from its home port — the rule its built
    /// miners are tasked by — so a generated miner never stands on a world the
    /// same seat would settle (a colony mines itself, `sys_production_tick`).
    fn known_rocks(&mut self, p: usize, home: Entity) -> Vec<Entity> {
        let pe = self.player_entity[p];
        self.ensure_hub_field(p);
        let (Some(knowledge), Some(doctrine)) = (self.world.knowledge.get(pe), self.world.doctrine.get(pe)) else {
            return Vec::new();
        };
        let from = *self.world.position.get(home).unwrap();
        let ctx = RankContext {
            color_price: self.color_prices(p, &doctrine.rank),
            mineral_pressure: self.mineral_pressure_of(home),
        };
        let mut rocks: Vec<(f64, Entity)> = knowledge
            .scanned
            .iter()
            .filter_map(|&pid| {
                let w = *self.planet_entity.get(pid.0 as usize)?;
                if self.world.owner.contains(w)
                    || self.autopilots[p].rank(doctrine, &self.view_for(w, p), &ctx).class != PlanetClass::MiningOutpost
                {
                    return None;
                }
                Some((self.world.position.get(w)?.distance(from), w))
            })
            .collect();
        rocks.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        rocks.into_iter().map(|(_, w)| w).collect()
    }

    /// Convenience: every seat runs the baseline colonization/growth policy.
    pub fn with_baseline(galaxy: Galaxy, config: SimConfig) -> Self {
        let n = galaxy.homeworlds.len();
        let autopilots: Vec<Box<dyn Autopilot>> =
            (0..n).map(|_| Box::new(BaselineAutopilot::default()) as Box<dyn Autopilot>).collect();
        Simulation::new(galaxy, config, autopilots)
    }

    #[inline]
    pub fn clock(&self) -> f64 {
        self.clock
    }
    /// The year the run stops at (`SimConfig::horizon_years`).
    #[inline]
    pub fn horizon_years(&self) -> f64 {
        self.config.horizon_years
    }
    /// The round barriers' schedule: the first barrier's year and the years
    /// between barriers (`SimConfig::years_to_first_round`,
    /// `SimConfig::years_per_round`). `None` when the round layer is off.
    pub fn round_schedule(&self) -> Option<(f64, f64)> {
        (self.config.years_per_round > 0.0).then_some((self.config.years_to_first_round, self.config.years_per_round))
    }
    #[inline]
    pub fn events_processed(&self) -> u64 {
        self.events_processed
    }
    #[inline]
    fn players(&self) -> usize {
        self.player_entity.len()
    }

    // --- diagnostic log (optional; off by default) --------------------------

    /// Choose which categories to collect from this point on. Defaults to
    /// [`LogFilter::none`] (nothing recorded). Safe to call mid-run — e.g. turn
    /// on `Production` only for the window you're interrogating, then turn it
    /// back off. Does not affect simulation outcomes (see
    /// `tests::logging_does_not_affect_outcomes`).
    /// Wreckage standing at a planet, in kilotons — inert (R-O59, T-03).
    pub fn slag_at(&self, planet: PlanetId) -> Kilotons {
        self.planet_entity
            .get(planet.0 as usize)
            .and_then(|&e| self.world.slag.get(e))
            .copied()
            .unwrap_or(Kilotons::ZERO)
    }

    pub fn set_log_filter(&mut self, filter: LogFilter) {
        self.log.set_filter(filter);
    }

    /// The diagnostic log collected so far. Empty unless
    /// [`Simulation::set_log_filter`] has enabled at least one category.
    pub fn log(&self) -> &SimLog {
        &self.log
    }

    /// Drop collected records without changing the active filter.
    pub fn clear_log(&mut self) {
        self.log.clear();
    }

    // --- doctrine (a per-player Component; `Hyades_vehicle_roles.md` §9) ---

    /// Player `p`'s live doctrine. Authoritative from bootstrap onward and
    /// written only by cards (`apply_orders`); the `Autopilot` object passed to
    /// [`Simulation::new`] is never consulted again after its
    /// `default_doctrine()` seeds this at construction.
    pub fn doctrine(&self, p: usize) -> &Doctrine {
        self.world.doctrine.get(self.player_entity[p]).expect("every player has a doctrine")
    }

    // --- setup -------------------------------------------------------------

    fn bootstrap(&mut self) {
        for p in 0..self.players() {
            let pe = self.player_entity[p];
            let home = self.world.player_info.get(pe).unwrap().home;

            // Seed this seat's Doctrine component — the *only* time
            // `default_doctrine()` is read; the component is authoritative
            // from here on (`Hyades_vehicle_roles.md` §9).
            self.world.doctrine.insert(pe, self.autopilots[p].default_doctrine());

            // Seed this seat's Design roster. **One design: LSV(Meadow)**, so
            // at turn 0 a scout, a settler and a hauler are literally the same
            // object and the long-range observable carries almost no
            // information, because every empire's fleet looks identical.
            // Inscrutability early is total *by construction* rather than by
            // card design, and legibility grows as rosters diverge.
            //
            // **This contradicts R-O42 / standing-layer §7.1, which ratified
            // LSV + LCV (T-121).** The Contact family is now the armed family
            // and the Warfare card is its only key, so seeding an LCV would
            // hand every seat the thing the card is supposed to sell. The
            // §7.1 argument — that the opening roster must be one indistinct
            // object — is *better* served by one design than by two.
            //
            // See `roster_permits` for why this does not yet *restrict* what
            // production may build: `enforce_roster` defaults off, because the
            // Medium hull every colonizer rides still has no unlock path
            // outside the Technology tree (T-25).
            let mut roster = Roster::default();
            roster.unlock(HullType::LimitedSystems, Class::Meadow);
            self.world.roster.insert(pe, roster);
            self.world.works.insert(pe, cards::Works::default());
            self.world.works_writes.insert(pe, Vec::new());
            self.world.purse.insert(pe, 0.0);

            // Seed the homeworld's stockpile so it can begin deepening infra.
            let seed = self.config.homeworld_start_minerals / 3.0;
            let s = self.held_at_mut(home).unwrap();
            s.cyan += seed;
            s.magenta += seed;
            s.yellow += seed;

            self.schedule(self.config.cycle_years, EventKind::ProductionTick { center: home });

            // Opening survey fan-out: contact craft, one per cube-face heading,
            // built free as starting units (§2). Under `SurveyStrategy::GlobalPool`
            // (R-AC3) even the opener gets no heading — every craft, including
            // the fan-out, picks the globally nearest unscanned world.
            let home_pos = *self.world.position.get(home).unwrap();
            let doctrine_here = *self.world.doctrine.get(pe).unwrap();
            let vehicles = doctrine_here.survey_vehicles;
            for i in 0..vehicles {
                let heading = match doctrine_here.survey_strategy {
                    SurveyStrategy::GlobalPool => Vec3::ZERO,
                    SurveyStrategy::OpeningSectors | SurveyStrategy::PersistentSectors => Vec3::CUBE_FACES[i % 6],
                };
                // Bootstrap craft are *seeded*, not built — no yard made them,
                // so they leave at once (autopilot-doc §2).
                let survey_hull = Standing::of(&doctrine_here).design_for(Role::Scout).0;
                self.launch_survey(p, home_pos, heading, 0, 0.0, BuiltHull::unpaid(survey_hull));
            }
        }

        // The round barrier's first tick. Scheduled once here; each boundary
        // schedules its own successor, so the protocol clock is a chain of
        // events rather than anything the run loop knows about.
        if self.config.years_per_round > 0.0 {
            self.schedule(self.config.years_to_first_round, EventKind::RoundBoundary { round: 0 });
        }
    }

    // --- the round layer ---------------------------------------------------

    /// **The round barrier** (`Hyades_netcode.md` §5) — collect this round's
    /// orders, coerce them, apply them in **seat-index order**, schedule the
    /// next boundary.
    ///
    /// Seat order is not a detail: net §5 P2 requires every client to apply
    /// orders in the same sequence, and seat index is the only ordering every
    /// client agrees on before the orders exist.
    fn sys_round_boundary(&mut self, round: u32) {
        self.current_round = round;

        // Collect. In a networked match these arrive over the wire; here the
        // autopilots supply them, which is exactly the dropout path net §5.3
        // specifies (a disconnected seat is handed to `BaselineAutopilot` and
        // generates zero traffic).
        let mut orders: Vec<Order> = Vec::with_capacity(self.player_entity.len());
        for p in 0..self.player_entity.len() {
            let pe = self.player_entity[p];
            let doctrine = *self.world.doctrine.get(pe).unwrap();
            let seat = PlayerId(p as u32);
            let proposed = self.autopilots[p].choose_card(&doctrine, seat, round).unwrap_or(Order::pass(seat));
            orders.push(proposed);
        }

        self.apply_orders(round, &orders);

        // **The Exchange clears at the barrier, not continuously** (§10.5).
        // Cards have just resolved and the `Works` fold has been recomputed, so
        // this is the moment the standing layer is coherent — and a round is a
        // *set*, which is what gives the book a canonical order. Posting is
        // inert until T-85 wires clearing.
        //
        // What each empire's haulers move in a round is measured here whether
        // or not the book posts: the Exchange's delivery room and the side
        // duties both read it (T-134).
        self.exchange.haul = self.haul_per_round();
        self.exchange.haul_measured = true;
        if self.exchange_posting {
            self.post_exchange_offers();
            self.clear_exchange();
        }

        let next = round.saturating_add(1);
        if self.clock + self.config.years_per_round <= self.config.horizon_years {
            self.schedule(self.config.years_per_round, EventKind::RoundBoundary { round: next });
        }
    }

    /// **The sole inbound channel** (design law #15, net §11).
    ///
    /// Everything the outside world can do to the simulation goes through here.
    /// It is *total*: every input maps to a legal state transition, and an
    /// illegal order coerces to `pass` rather than being rejected (net §5.1) —
    /// rejection is how a lockstep system desyncs, because one client's
    /// rejection is another's acceptance.
    ///
    /// Public because the presentation layer must be able to reach it. Nothing
    /// else may cross the seam inbound.
    pub fn apply_orders(&mut self, round: u32, orders: &[Order]) {
        let mut sorted: Vec<Order> = orders.to_vec();
        sorted.sort_by_key(|o| o.seat.0);
        for o in sorted {
            let p = o.seat.0 as usize;
            if p >= self.player_entity.len() {
                continue;
            }
            let cost = Price::new(o.card.and_then(cards::card).map(|c| c.cost).unwrap_or(0.0));
            let affordable = cost <= Price::ZERO || self.empire_can_afford(p, cost);
            let Some(id) = o.coerce(affordable).card else { continue };
            let Some(c) = cards::card(id) else { continue };
            if c.cost > 0.0 {
                self.empire_spend(p, Price::new(c.cost));
            }
            self.cards_played += 1;
            self.apply_card_effect(p, c, o.target, round);
        }
    }

    /// Total basic minerals across an empire's holdings. Cards are paid from
    /// the empire, not from one center — design law #7 puts cards at
    /// empire/macro scale, so a per-center purse would be the wrong grain.
    ///
    /// **Public because a harness has to know whether a play took.** An order
    /// that fails this predicate coerces to a *pass* rather than erroring, so a
    /// harness that assumes a card landed measures its absence while looking
    /// like a measurement.
    ///
    /// Earliest legal play is the **round-0 barrier**, at
    /// `years_to_first_round` (200 yr by default) — the opening is card-free by
    /// protocol (`Hyades_netcode.md` §1). T-120 and T-121 measured cards played
    /// at `t ≈ 0` instead, paying the price out of the bootstrap bank, and
    /// T-122 found that alone cost ~550 colonies on one seed. `t = 0` is not a
    /// state a real game reaches with a card in hand.
    pub fn empire_can_afford(&self, p: usize, cost: Price) -> bool {
        let me = PlayerId(p as u32);
        let mut total = Price::ZERO;
        for &e in &self.planet_entity {
            if self.world.owner.get(e).copied() == Some(me) {
                if let Some(s) = self.held_at(e) {
                    total += s.basic_total();
                    if total >= cost {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Draw `cost` from the empire's holdings, richest planet first so the draw
    /// is deterministic and does not strand a center that was about to build.
    fn empire_spend(&mut self, p: usize, cost: Price) {
        let me = PlayerId(p as u32);
        let mut holdings: Vec<(Entity, Price)> = self
            .planet_entity
            .iter()
            .filter(|&&e| self.world.owner.get(e).copied() == Some(me))
            .filter_map(|&e| self.held_at(e).map(|s| (e, s.basic_total())))
            .filter(|&(_, t)| t > Price::ZERO)
            .collect();
        // Richest first; entity id breaks ties so the order is total.
        holdings.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal).then(a.0 .0.cmp(&b.0 .0)));
        let mut remaining = cost;
        for (e, avail) in holdings {
            if remaining <= Price::ZERO {
                break;
            }
            let take = remaining.min(avail);
            take_basics(self.held_at_mut(e).unwrap(), take);
            remaining -= take;
        }
    }

    /// Lay down every write in a card's bundle, in slice order (`Card::effects`).
    /// The order is fixed at compile time, so two clients applying the same card
    /// apply the same writes in the same sequence — which matters for the same
    /// reason `WriteWorks` folds in `CardId` order rather than play order.
    fn apply_card_effect(&mut self, p: usize, c: &cards::Card, target: Target, round: u32) {
        for &effect in c.effects {
            self.apply_one_write(p, c, effect, target);
        }
        let target = match target {
            Target::Player(t) => Some(t.0),
            Target::None => None,
        };
        self.log.push(self.clock, LogEvent::CardPlayed { player: p as u32, card: c.id.0, round, target });
    }

    fn apply_one_write(&mut self, p: usize, c: &cards::Card, effect: CardEffect, target: Target) {
        match effect {
            CardEffect::WriteDoctrine(w) => {
                let pe = self.player_entity[p];
                let was = self.blockade_doctrine(p);
                cards::apply_doctrine_write(self.world.doctrine.get_mut(pe).unwrap(), w);
                self.classify_sentries(p);
                if !was && self.blockade_doctrine(p) {
                    self.recall_seen_launches(p);
                }
            }
            CardEffect::UnlockDesign(hull, class) => {
                let pe = self.player_entity[p];
                self.world.roster.get_mut(pe).unwrap().unlock(hull, class);
            }
            CardEffect::WriteDesignBill(hull, class, shares) => {
                let pe = self.player_entity[p];
                self.world.roster.get_mut(pe).unwrap().set_bill(hull, class, DesignBill::coerced(shares));
            }
            CardEffect::DiscloseScans => {
                // politics §5.2/§5.3. The *subject* is whose scan record is
                // published — which need not be the player playing the card.
                // Publishing someone else's holdings is the attack, and it is
                // not opt-in: no consent is sought anywhere on this path.
                let subject = match target {
                    Target::Player(s) => s.0 as usize,
                    Target::None => p,
                };
                if subject >= self.player_entity.len() {
                    return;
                }
                let published: Vec<PlanetId> =
                    self.world.knowledge.get(self.player_entity[subject]).unwrap().scanned.iter().copied().collect();
                for q in 0..self.player_entity.len() {
                    if q == subject {
                        continue;
                    }
                    for &pid in &published {
                        if self.world.knowledge.get_mut(self.player_entity[q]).unwrap().scanned.insert(pid) {
                            self.note_scanned(q, pid);
                        }
                    }
                }
            }
            CardEffect::WriteWorks(w) => {
                // **Record, then re-derive** (T-75b, §6.5). The list is the
                // state; `Works` is a cache of the fold over it. Doing it the
                // other way — multiplying the coefficient in place — would make
                // the result depend on play order in its last bits, which is a
                // desync and not a rounding difference.
                let pe = self.player_entity[p];
                self.world.works_writes.get_mut(pe).unwrap().push((c.id, w));
                let folded = cards::Works::fold(self.world.works_writes.get(pe).unwrap());
                *self.world.works.get_mut(pe).unwrap() = folded;
            }
            CardEffect::NotYetImplemented => {
                self.inert_card_plays += 1;
            }
        }
    }

    /// The protocol round this run has reached. Presentation-readable.
    pub fn current_round(&self) -> u32 {
        self.current_round
    }

    /// How many card plays resolved to [`CardEffect::NotYetImplemented`] — the
    /// honest measure of how much of the card layer is still scaffolding.
    pub fn inert_card_plays(&self) -> u64 {
        self.inert_card_plays
    }

    // --- scheduling resource ----------------------------------------------

    fn schedule(&mut self, delay: f64, kind: EventKind) {
        self.seq += 1;
        self.queue.push(Reverse(Event { time: self.clock + delay.max(0.0), seq: self.seq, kind }));
    }

    fn schedule_at(&mut self, time: f64, kind: EventKind) {
        self.seq += 1;
        self.queue.push(Reverse(Event { time: time.max(self.clock), seq: self.seq, kind }));
    }

    // --- continuous position ----------------------------------------------

    /// Exact `(x, y, z)` of any spatial entity at absolute time `t`. Planets are
    /// fixed; ships are placed by the relativistic flip-and-burn. `None` for
    /// non-spatial entities (players).
    pub fn position_at(&self, e: Entity, t: f64) -> Option<Vec3> {
        if let Some(m) = self.world.motion.get(e) {
            // Through the motion, so a braking segment is read (T-133).
            Some(m.position_at(t))
        } else if let Some(w) = self.world.wreck.get(e) {
            Some(w.position_at(t))
        } else {
            self.world.position.get(e).copied()
        }
    }

    /// Positions of every spatial entity at time `t`, in entity-index order.
    /// Deterministic: a pure function of state and `t`.
    pub fn positions_at(&self, t: f64) -> Vec<Vec3> {
        let mut out = Vec::with_capacity(self.world.entity_count());
        for i in 0..self.world.entity_count() {
            let e = self.world.entity_at(i);
            if let Some(p) = self.position_at(e, t) {
                out.push(p);
            }
        }
        out
    }

    // --- the run loop ------------------------------------------------------

    /// When the next event falls, if the run has one before its horizon.
    pub fn next_event_time(&self) -> Option<f64> {
        match self.queue.peek() {
            Some(Reverse(ev)) if ev.time <= self.config.horizon_years => Some(ev.time),
            _ => None,
        }
    }

    pub fn step(&mut self) -> bool {
        match self.queue.peek() {
            Some(Reverse(ev)) if ev.time <= self.config.horizon_years => {}
            _ => return false,
        }
        let Reverse(ev) = self.queue.pop().unwrap();
        self.clock = ev.time;
        self.events_processed += 1;
        // **An arrival belongs to the leg that scheduled it** (T-133). A hull
        // that changed course or was wrecked since has a different leg, or
        // none, and its old arrival is dropped here rather than in every
        // handler.
        if let Some(vehicle) = ev.kind.arrival_of() {
            if !self.arrival_is_current(vehicle, ev.time) {
                return true;
            }
        }
        match ev.kind {
            EventKind::ContactArrive { vehicle } => self.sys_contact_arrive(vehicle),
            EventKind::ScanReport { player, planet } => self.sys_scan_report(player, planet),
            EventKind::ColonyArrive { vehicle } => self.sys_colony_arrive(vehicle),
            EventKind::MiningArrive { vehicle } => self.sys_mining_arrive(vehicle),
            EventKind::DutyArrive { vehicle } => self.sys_duty_arrive(vehicle),
            EventKind::FreighterArrive { vehicle } => self.sys_freighter_arrive(vehicle),
            EventKind::ReturnArrive { vehicle } => self.sys_return_arrive(vehicle),
            EventKind::MiningTick { outpost } => self.sys_mining_tick(outpost),
            EventKind::ProductionTick { center } => self.sys_production_tick(center),
            EventKind::BandCrossing { center, generation } => self.sys_band_crossing(center, generation),
            EventKind::BuildDecision { center } => self.sys_build_decision(center),
            EventKind::ContractDue { id } => self.sys_contract_due(id),
            EventKind::ScrapArrive { vehicle } => self.sys_scrap_arrive(vehicle),
            EventKind::PicketArrive { vehicle } => self.sys_picket_arrive(vehicle),
            EventKind::BattleSeen { picket } => self.sys_battle_seen(picket),
            EventKind::SortieArrive { vehicle } => self.sys_sortie_arrive(vehicle),
            EventKind::SortieHold { vehicle } => self.sys_sortie_hold(vehicle),
            EventKind::EncounterBegin { shooter, target, gs, gt } => self.sys_encounter_begin(shooter, target, gs, gt),
            EventKind::EncounterSeek { shooter, target, gs, gt } => self.sys_encounter_seek(shooter, target, gs, gt),
            EventKind::Discharge { shooter } => self.sys_discharge(shooter),
            EventKind::Hits { shooter } => self.sys_hits(shooter),
            EventKind::MissileArrive { missile } => self.sys_missile_arrive(missile),
            EventKind::MissileEnters { missile } => self.sys_missile_enters(missile),
            EventKind::SentryArrive { vehicle } => self.sys_sentry_arrive(vehicle),
            EventKind::RearmArrive { vehicle } => self.sys_rearm_arrive(vehicle),
            EventKind::ThreatSeen { target, shooter, gs, gt } => self.sys_threat_seen(target, shooter, gs, gt),
            EventKind::LaunchSeen { observer, center } => {
                *self.launches_seen[observer as usize].entry(center.0).or_insert(0) += 1;
                self.launches_recent[observer as usize].push_back((self.clock, center.0));
            }
            EventKind::BlockadeReassess { vehicle } => self.sys_blockade_reassess(vehicle),
            EventKind::PicketReassess { picket, quarry } => self.sys_picket_reassess(picket, quarry),
            EventKind::RoundBoundary { round } => self.sys_round_boundary(round),
        }
        true
    }

    pub fn run(&mut self) -> SimReport {
        while self.step() {}
        self.clock = self.clock.max(0.0).min(self.config.horizon_years);
        self.report()
    }

    // --- systems -----------------------------------------------------------

    fn sys_contact_arrive(&mut self, vehicle: Entity) {
        let voyage = *self.world.voyage.get(vehicle).unwrap();
        let owner = *self.world.owner.get(vehicle).unwrap();
        let p = owner.0 as usize;
        let pe = self.player_entity[p];
        let here = self.position_at(voyage.target, self.clock).unwrap();
        let reached_pid = *self.world.planet_id.get(voyage.target).unwrap();

        // Scan must travel home before a foundry can act on it (light-lag).
        let home = self.world.player_info.get(pe).unwrap().home;
        let home_pos = *self.world.position.get(home).unwrap();
        let delay = math::signal_delay_years(here.distance(home_pos));
        self.schedule(delay, EventKind::ScanReport { player: pe, planet: voyage.target });

        // Contact unit: continue scouting to the next nearest unscanned world.
        if voyage.hops + 1 < self.config.max_survey_hops {
            let mut cands = core::mem::take(&mut self.survey_scratch);
            self.fill_survey_candidates(p, &mut cands);
            let doctrine = *self.world.doctrine.get(pe).unwrap();
            let next = self.autopilots[p].choose_survey_target(&doctrine, here, voyage.heading_bias, &cands);
            self.survey_scratch = cands;
            if let Some(next_pid) = next {
                self.world.knowledge.get_mut(pe).unwrap().visited.insert(next_pid);
                let next = self.planet_entity[next_pid.0 as usize];
                let accel = self.laden_accel(vehicle);
                let dest = *self.world.position.get(next).unwrap();
                let arrive = self.set_leg(vehicle, here, dest, accel, 0.0);
                let v = self.world.voyage.get_mut(vehicle).unwrap();
                v.target = next;
                v.hops += 1;
                self.schedule_at(arrive, EventKind::ContactArrive { vehicle });
                self.log.push(
                    self.clock,
                    LogEvent::ContactArrived { player: p as u32, vehicle, planet: reached_pid, next: Some(next_pid) },
                );
                return;
            }
        }
        self.log
            .push(self.clock, LogEvent::ContactArrived { player: p as u32, vehicle, planet: reached_pid, next: None });
        // LCV, mission exhausted: head for the nearest friendly colony to
        // scrap (`Hyades_vehicle_roles.md` §4.1 — confirmed this
        // conversation). Every other hull type in this role would go to
        // Reserve instead (§4.6); only Scout-via-LCV is confirmed to scrap,
        // and LCV is the only hull type this role currently builds.
        if let Some(dest_e) = self.nearest_owned_planet(p, here) {
            let dest_pos = *self.world.position.get(dest_e).unwrap();
            let accel = self.laden_accel(vehicle);
            let arrive = self.set_leg(vehicle, here, dest_pos, accel, 0.0);
            self.schedule_at(arrive, EventKind::ScrapArrive { vehicle });
        } else {
            // No owned world at all (shouldn't happen — the homeworld always
            // is one) — fall back to Reserve rather than lose the ship.
            self.set_role(vehicle, Role::Reserve);
            self.park(vehicle, here);
        }
    }

    fn sys_scan_report(&mut self, player: Entity, planet: Entity) {
        let pid = *self.world.planet_id.get(planet).unwrap();
        if self.world.knowledge.get_mut(player).unwrap().scanned.insert(pid) {
            self.note_scanned(self.player_index(player) as usize, pid);
        }
        self.log.push(self.clock, LogEvent::ScanReceived { player: self.player_index(player), planet: pid });
    }

    fn sys_colony_arrive(&mut self, vehicle: Entity) {
        let voyage = *self.world.voyage.get(vehicle).unwrap();
        let owner = *self.world.owner.get(vehicle).unwrap();
        let p = owner.0 as usize;
        let target = voyage.target;
        let here = self.position_at(target, self.clock).unwrap();
        let target_pid = *self.world.planet_id.get(target).unwrap();

        // **Fired on at its world and survived, it leaves** (T-133, warfare
        // §8.19.2, the author's ruling). The colonists are not suicidal: a ship
        // hit by a gun that covers this world believes the next shot kills it
        // before the colony stands, so it seeks another world rather than
        // founding here. A ship nobody fired on here founds, whoever is
        // standing here.
        if self.fired_on_at_destination.contains(&vehicle) {
            self.retarget_colonizer(vehicle);
            return;
        }

        if !self.world.owner.contains(target) {
            // Found the colony; recycle the vehicle's hull into level-1 infra.
            self.claim_planet(target, owner);
            {
                // The hull is what is being recycled, so read it off the ship
                // that actually arrived. Defaulting matches `sys_freighter_arrive`:
                // a courier constructed without one is a test fixture, not a
                // build, and the Medium hull is the baseline colonizer.
                let hull = self.world.hull_type.get(vehicle).copied().unwrap_or(HullType::MediumSystems);
                // **Only a hull that is actually consumed becomes the stock**
                // (roles §4.2, T-113). A colonizer that flies on to picket keeps
                // its minerals in the hull, so it has none to leave here — and
                // what it leaves instead is whatever the hold was loaded with,
                // credited just below.
                let recycles = !self.stays_armed_after_founding(p, vehicle);
                // **What the ceiling turns away is banked, not burned**
                // (T-118, design law #11). `founding_infra` clamps the recycled
                // hull to the top playable whole Band's price, and the clamped-off
                // remainder used to vanish — the mass ledger found it as
                // exactly one hull's worth of ore going missing at the first
                // founding (a 0.10921 kt Medium hull crediting 0.0892 of
                // infrastructure, the 0.0200 difference gone). It is still
                // minerals; it just cannot stand up here, so it lands in the
                // new colony's stockpile like any other ore.
                let (founded_at, overflow) = if recycles {
                    let raw = hull_cost(hull, &self.config).max(Price::ZERO);
                    let capped = self.founding_infra(hull);
                    (capped, (raw - capped).max(Price::ZERO))
                } else {
                    (Price::ZERO, Price::ZERO)
                };
                if overflow > Price::ZERO {
                    // **In the hull's own composition** (R-IND21, T-119) — the
                    // ceiling turns away minerals, and which minerals it turns
                    // away is a fact about what the hull was built from rather
                    // than an even split nobody chose.
                    let spill = self.composition_of(vehicle, overflow);
                    if let Some(bank) = self.held_at_mut(target) {
                        bank.add_all(&spill);
                    }
                }
                // **Added to what is already standing, not `max`'d over it**
                // (T-118). A wild world is generated with some infrastructure,
                // and `max` threw it away whenever the recycled hull was worth
                // more — the ledger found it as one hull's worth of ore going
                // missing at the first founding (hulls −0.10921, infrastructure
                // only +0.0892, the 0.0200 already on the world gone). This is
                // the same `max`-where-a-sum-belongs defect T-117 fixed on the
                // hold, on the other credit of the same line.
                let f = self.world.factors.get_mut(target).unwrap();
                f.infra += founded_at;
            }
            // Seed population from the pop *carried as cargo*
            // (`Hyades_vehicle_roles.md` §4.2/R-V9 — confirmed, not a flat
            // constant applied on arrival regardless of what was brought).
            //
            // **Credited, not assigned** (R-O74). These people were debited from
            // the founding center at launch, so they are *added* to whatever the
            // world holds rather than `max`'d into place. An unowned world holds
            // zero (`galaxy.rs`), so the two agreed until settlers had to come
            // from somewhere — at which point `max` would have destroyed the
            // difference silently.
            let carried_pop = self.world.pop_cargo.get(vehicle).copied().unwrap_or(Kilotons::ZERO);
            {
                let pop = self.world.population.get_mut(target).unwrap();
                *pop += carried_pop;
            }
            self.world.pop_cargo.insert(vehicle, Kilotons::ZERO);
            // **And the rest of the hold lands with them.** The old rule here
            // was "no mineral seed for colonies, homeworlds only" — superseded:
            // a hold may carry any mix of settlers and minerals, and the
            // minerals jumpstart production (`Hyades_industry.md` §1.7). This
            // is not a new grant, it is the endowment the founding center
            // already paid for out of its own bank at launch.
            let endowment = self.world.cargo.get(vehicle).copied().unwrap_or_default();
            if endowment.basic_total() > Price::ZERO {
                // **Part of the hold is erected rather than banked** (T-113).
                //
                // A colony whose hull did not recycle has a full bank and no
                // way to spend it: `employment_rate` is exactly `0.0` at a
                // stock of zero, so nothing mines and nothing builds (§8.7).
                // Erecting a share of the endowment *as* the stock is not a
                // grant — infrastructure **is** the minerals standing in it
                // (T-70, R-O57), so this is the same kilotons on the same
                // ladder, placed rather than stored.
                //
                // Default share is 0.0, so the shipped galaxy banks all of it
                // exactly as before.
                // **The hold adds to the hull's credit; it does not compete
                // with it** (T-117). This was a `max`, so a colony that
                // recycled its hull *and* landed minerals got whichever was
                // bigger and the other vanished — which is not conservation,
                // it is a comparison standing where a sum belongs.
                //
                // **And the hold erects in ratio, not in total.** A whole Band is
                // billed per color (`works_bill`), so minerals standing in a
                // hold are worth only what their scarcest color allows:
                // `erectable_from` is that conjunction, and it hands back what
                // it consumed so the rest can be banked rather than lost.
                //
                // Default share is 0.0, so the shipped galaxy banks all of it.
                let share = self.doctrine_of(p).founding_infra_share.clamp(0.0, 1.0);
                let mut remaining = endowment;
                let offered = take_basics(&mut remaining, endowment.basic_total() * share);
                let works = self.world.works.get(self.player_entity[p]).copied().unwrap_or_default();
                let (erected, consumed) = erectable_from(&offered, &works);
                // Whatever the ratio could not use goes to the bank with the
                // rest — it is still the colony's, just not standing up yet.
                let mut to_bank = remaining;
                for &c in Basic::ALL.iter() {
                    to_bank.add_basic(c, (offered.get_basic(c) - consumed.get_basic(c)).max(0.0));
                }
                if let Some(bank) = self.held_at_mut(target) {
                    bank.add_basics(&to_bank);
                }
                let f = self.world.factors.get_mut(target).unwrap();
                f.infra += erected;
                self.world.cargo.insert(vehicle, Minerals::default());
            }
            // **The floor, applied once and unconditionally** (§8.7).
            //
            // Zero infrastructure is not a small stock, it is an absorbing
            // state: `employment_rate` returns exactly `0.0` there and
            // `fabrication_rate` is `slips × berth_rate`, so a colony founded at
            // zero can never mine, never build and never recover. Measured
            // before this existed, a card that left colonies at zero took its
            // own player from 769 colonies to **10**.
            //
            // A `max` rather than a `min`, and outside the picket branch: it
            // catches *any* route to zero — a hull that left, a hold that was
            // empty, a share of nothing — instead of the one that happened to
            // be found first. **Placeholder whole Band (R-WAR6).**
            // **And the founding center pays for it** (R-IND22, resolved).
            //
            // The top-up used to appear from nowhere, which was the last
            // exception to design law #11 left in the engine. It is a
            // *transfer* now: the parent center that dispatched the colonizer
            // is billed for whatever the floor costs above what the colony
            // already has, exactly as it was billed for the settlers and the
            // endowment (R-O74). A parent too poor to pay leaves its child at
            // whatever it could afford — so the guard degrades rather than
            // conjuring, and a bankrupt empire cannot found its way to free
            // infrastructure.
            let founding_stock = {
                let floor = infra_price_at_band(0, &self.config).max(Price::new(1e-9));
                let standing = self.world.factors.get(target).map(|f| f.infra).unwrap_or(Price::ZERO);
                let shortfall = (floor - standing).max(Price::ZERO);
                let paid = if shortfall > Price::ZERO {
                    let home = self.world.home_center.get(vehicle).copied();
                    match home.and_then(|h| self.held_at_mut(h)) {
                        Some(bank) => {
                            let take = shortfall.kilotons().min(bank.basic_total().kilotons());
                            let p = Price::new(take);
                            if bank.try_spend_total(p) {
                                p
                            } else {
                                Price::ZERO
                            }
                        }
                        None => Price::ZERO,
                    }
                } else {
                    Price::ZERO
                };
                let f = self.world.factors.get_mut(target).unwrap();
                f.infra += paid;
                f.infra
            };
            let pid = *self.world.planet_id.get(target).unwrap();
            if self.world.knowledge.get_mut(self.player_entity[p]).unwrap().scanned.insert(pid) {
                self.note_scanned(p, pid);
            }
            self.schedule(self.config.cycle_years, EventKind::ProductionTick { center: target });
            self.log.push(
                self.clock,
                LogEvent::ColonyFounded {
                    player: p as u32,
                    vehicle,
                    planet: target_pid,
                    infra: founding_stock.kilotons(),
                },
            );
            // **The hull either becomes the colony or holds the next world**
            // (T-112). Under `picket_after_founding` it is not recycled — it
            // flies on and denies somewhere. The infrastructure credited above
            // is the same either way, which is deliberate and is the card's
            // price: roles §4.2 makes `founding_infra` the *recycled hull*, so
            // a colony founded by a ship that leaves is a colony whose starting
            // stock walked away. Charging it here rather than skipping the
            // credit keeps `founding_infra` one expression.
            // **A picket standing here has nothing left to deny** (T-115).
            //
            // Its whole product is a colony somebody does not found, and this
            // world now has one. Leaving it parked would be a hull doing
            // nothing for the rest of the run — and the empire's `picket_count`
            // would keep counting it, so `picket_reserve` would throttle the
            // replacements it should be buying. It goes back to the frontier.
            //
            // Ordered after the founding rather than before it, because
            // `dispatch_picket` refuses any world that is already owned and
            // this one has just become so — the pass that re-aims it must see
            // the board as it now is.
            if let Some((seat, hulls)) = self.vacate_picket(target) {
                for hull in hulls {
                    self.dispatch_picket(seat, hull, target);
                }
            }
            if self.stays_armed_after_founding(p, vehicle) {
                self.dispatch_picket(p, vehicle, target);
            } else {
                // **Recycled: the hull *became* the infrastructure**, so it
                // leaves the fleet (T-118). It used to be parked and keep its
                // role and hull type, which counted its dry mass twice — once
                // as a live hull and once as the `founding_infra` credited from
                // it just above. `Role::Scrapped` is the engine's retirement
                // marker (`destroy_free_hulls` uses the same one) and nothing
                // re-tasks a parked colonizer, so this retires an object that
                // was already inert and stops the double count.
                self.park(vehicle, here);
                self.set_role(vehicle, Role::Scrapped);
            }
        } else {
            // Contested (R-AC8): a systems vehicle returns home, carried pop
            // and all — nothing is lost, it's available to re-task
            // (`Hyades_vehicle_roles.md` §4.2).
            self.bounce_colonizer(vehicle, target, here, p, target_pid);
        }
    }

    /// Turn a colonizer around, people and endowment intact (R-AC8, roles §4.2).
    ///
    /// One expression for the two reasons a ship gives up on a world: someone
    /// claimed it first, or someone is **standing on it** (T-112). The second
    /// was written as a copy of the first before it was factored out, which is
    /// the shape of a divergence waiting to happen — the unload-on-return rule
    /// lives in `sys_return_arrive` and only works if both paths reach it.
    fn bounce_colonizer(&mut self, vehicle: Entity, target: Entity, here: Vec3, p: usize, target_pid: PlanetId) {
        let home = *self.world.home_center.get(vehicle).unwrap_or(&target);
        let home_pos = *self.world.position.get(home).unwrap();
        let accel = self.laden_accel(vehicle);
        let arrive = self.set_leg(vehicle, here, home_pos, accel, 0.0);
        self.schedule_at(arrive, EventKind::ReturnArrive { vehicle });
        self.log.push(self.clock, LogEvent::ColonyContested { player: p as u32, vehicle, planet: target_pid });
    }

    fn sys_mining_arrive(&mut self, vehicle: Entity) {
        let voyage = *self.world.voyage.get(vehicle).unwrap();
        let owner = *self.world.owner.get(vehicle).unwrap();
        let p = owner.0 as usize;
        let outpost = voyage.target;
        let here = self.position_at(outpost, self.clock).unwrap();
        let pid = *self.world.planet_id.get(outpost).unwrap();

        // Miner holds station and extracts; mark the outpost in production.
        self.park(vehicle, here);
        self.world.knowledge.get_mut(self.player_entity[p]).unwrap().exploited.insert(pid);
        self.log.push(self.clock, LogEvent::VehicleParked { player: p as u32, vehicle, role: Role::Miner, at: pid });
        self.mine_crew.entry((p as u32, outpost.0)).or_default().push(vehicle);
        if self.active_mines.insert(outpost.0) {
            self.schedule(self.config.mining_tick_years, EventKind::MiningTick { outpost });
        }
    }

    // --- Denial: pickets, light-lagged warning, and diversion (T-112) --------

    /// **Does this colonizer keep its hull and go to the frontier after
    /// founding?** (T-112, T-125.) One predicate for both halves of the
    /// decision — whether the hull is credited as the colony's stock and
    /// whether it is dispatched — because two readings of one write is how they
    /// come to disagree (`AGENTS.md` §6's standing-layer rule).
    ///
    /// Yes only when the hull is **armed** — a picket that cannot shoot denies
    /// nothing — and Doctrine says hold ground. An unarmed colonizer always
    /// becomes its colony's stock.
    fn stays_armed_after_founding(&self, seat: usize, vehicle: Entity) -> bool {
        self.world.loadout.get(vehicle).is_some_and(|l| l.is_armed())
            && !Standing::of(&self.doctrine_of(seat)).recycles_on_founding()
    }

    /// Does this seat blockade rival ports (T-123)?
    fn blockade_doctrine(&self, seat: usize) -> bool {
        self.doctrine_of(seat).picket_blockades
    }

    /// **What a hull is made of, and what it gives back** (R-IND21, T-119).
    ///
    /// Scaled to `want` — so the same record answers "what does half of this
    /// hull recover" and "what does all of it slag" without a second store.
    ///
    /// A hull nobody paid for falls back to an even split across the three
    /// basics. That is a guess, and it is confined to the seed scouts the
    /// galaxy is generated with: everything the engine *builds* carries what
    /// the bank actually handed over.
    fn composition_of(&self, vehicle: Entity, want: Price) -> Minerals {
        if want <= Price::ZERO {
            return Minerals::default();
        }
        let built = self.world.hull_minerals.get(vehicle).copied();
        let total = built.map(|m| m.total());
        match (built, total) {
            (Some(m), Some(t)) if t > Price::new(1e-12) => {
                let f = want.kilotons() / t.kilotons();
                Minerals {
                    cyan: m.cyan * f,
                    magenta: m.magenta * f,
                    yellow: m.yellow * f,
                    red: m.red * f,
                    green: m.green * f,
                    blue: m.blue * f,
                    apex: m.apex * f,
                    ordnance: 0.0,
                }
            }
            _ => {
                let each = want.kilotons() / 3.0;
                Minerals { cyan: each, magenta: each, yellow: each, ..Minerals::default() }
            }
        }
    }

    /// **Record what a hull was built from**, scaled to its own dry mass.
    ///
    /// One build can lay down several hulls out of one withdrawal (a mining
    /// crew and its freighter), so the *mix* is what is shared and each hull
    /// takes its own mass in that mix.
    /// **Mount the Design's weapons and record its class** (T-125, T-133).
    /// Once, at construction.
    fn stamp_loadout(&mut self, vehicle: Entity, built: BuiltHull) {
        if built.class != Class::Unnamed {
            self.world.design_class.insert(vehicle, built.class);
        }
        let l = design_loadout(built.hull, built.class, &self.config, &self.combat);
        if l.is_armed() {
            self.world.loadout.insert(vehicle, l);
        }
    }

    fn stamp_composition(&mut self, vehicle: Entity, hull: HullType, mix: &Minerals) {
        let paid = mix.total();
        if paid <= Price::new(1e-12) {
            return;
        }
        let f = hull_cost(hull, &self.config).kilotons() / paid.kilotons();
        self.world.hull_minerals.insert(
            vehicle,
            Minerals {
                cyan: mix.cyan * f,
                magenta: mix.magenta * f,
                yellow: mix.yellow * f,
                red: mix.red * f,
                green: mix.green * f,
                blue: mix.blue * f,
                apex: mix.apex * f,
                ordnance: 0.0,
            },
        );
    }

    /// **Take a picket off station and off the books**, returning the seat that
    /// held it and the hull that was standing there.
    ///
    /// One function because the count and the map have to move together: every
    /// other path that removes a `picket` entry has to decrement
    /// `picket_count`, and the one place that forgot would give the empire a
    /// permanent phantom holding that `picket_reserve` throttles against.
    fn vacate_picket(&mut self, world: Entity) -> Option<(usize, Vec<Entity>)> {
        let (seat, hulls, _) = self.picket.remove(&world.0)?;
        self.picket_count[seat as usize] = self.picket_count[seat as usize].saturating_sub(hulls.len() as u32);
        Some((seat as usize, hulls))
    }

    /// **Take one hull off a stack** — the world stays held while any remain.
    fn detach_picket(&mut self, world: Entity, hull: Entity) -> Option<usize> {
        let (seat, stack, _) = self.picket.get_mut(&world.0)?;
        let seat = *seat;
        let before = stack.len();
        stack.retain(|&h| h != hull);
        if stack.len() == before {
            return None;
        }
        self.picket_count[seat as usize] = self.picket_count[seat as usize].saturating_sub(1);
        if stack.is_empty() {
            self.picket.remove(&world.0);
        }
        Some(seat as usize)
    }

    /// **Send a just-freed colonizer to hold the best nearby unclaimed world.**
    ///
    /// The target is the nearest unclaimed, unpicketed world this empire has
    /// scanned — *nearest*, not best, because denial is about being there and a
    /// picket that is still in transit denies nothing. The scan is over this
    /// player's own `scanned` set, which is the fleet-bounded collection §4's
    /// locality rule allows, and it runs once per founding.
    fn dispatch_picket(&mut self, p: usize, vehicle: Entity, from: Entity) {
        let origin = *self.world.position.get(from).unwrap();
        // **The frontier is the rival's port, once one has been seen** (T-125).
        // A blockading seat sends a freed armed hull where it would send a new
        // picket: the port it has seen launch the most and does not yet cover.
        if self.blockade_doctrine(p) {
            if let Some(port) = self.blockade_target(p) {
                self.bind(p as u32, port.0);
                self.launch_picket(vehicle, origin, port, 0.0);
                return;
            }
        }
        // **Placement is the mechanism, and both rules tried are refuted**
        // (T-112, `Hyades_warfare_tree.md` §8.6).
        //
        // *Nearest to the founding* — this one — squats on the picketing
        // empire's **own** frontier, so it threatens nobody: measured at
        // **493–793 pickets for 3–12 diversions per run**, one to two percent
        // utilization. *Nearest to the closest rival homeworld* is worse, and
        // for the opposite reason: **24–32 pickets and zero diversions**,
        // because a world this empire has scanned and a rival has not yet
        // claimed barely exists — near a rival, everything visible is already
        // owned. There is no contested frontier to stand on.
        //
        // The simpler rule is kept because it at least fields pickets. Neither
        // is a design that works; see the write-up.
        let aim = origin;
        let mut best: Option<(Entity, f64)> = None;
        let scanned: Vec<PlanetId> =
            self.world.knowledge.get(self.player_entity[p]).unwrap().scanned.iter().copied().collect();
        for pid in scanned {
            let Some(&e) = self.planet_entity.get(pid.0 as usize) else { continue };
            if self.world.owner.contains(e) || self.picket.contains_key(&e.0) || e == from {
                continue;
            }
            let d = self.world.position.get(e).unwrap().distance(aim);
            // Deterministic argmin: distance, tie-broken by planet id.
            if best.is_none_or(|(be, bd)| d < bd || (d == bd && e.0 < be.0)) {
                best = Some((e, d));
            }
        }
        let Some((world, _)) = best else {
            // Nowhere to hold. The hull stands down rather than vanishing.
            let at = *self.world.planet_id.get(from).unwrap();
            self.release_to_reserve(vehicle, Role::Colonizer, at);
            return;
        };
        self.launch_picket(vehicle, origin, world, 0.0);
    }

    /// **Put a hull on a picket leg**, from wherever it is to `world`, departing
    /// `delay` years from now.
    ///
    /// The one place a picket leg is created, because three callers now make
    /// them — a colonizer that kept its hull, a picket whose world was
    /// colonized out from under it, and an interception — and each has to book
    /// the same in-flight ledger. `spawn_courier` books one for every
    /// `Role::Picket` it launches and none of these go through it, so a world
    /// with a picket already on its way would otherwise read as unclaimed to
    /// [`Doctrine::picket_claims_target`] and buy a second hull for ground that
    /// is already spoken for. One ledger, every dispatcher.
    ///
    /// Returns the arrival time.
    fn launch_picket(&mut self, vehicle: Entity, origin: Vec3, world: Entity, delay: f64) -> f64 {
        self.set_role(vehicle, Role::Picket);
        self.world.voyage.insert(vehicle, Voyage { target: world, heading_bias: None, hops: 0 });
        let dest = *self.world.position.get(world).unwrap();
        // The hull's own empty acceleration, not a flat constant (R-WAR9). An
        // LOU mounts a small drive and makes **0.94 ly/yr²** where an empty
        // Medium hull makes 2.45 — which is what decides whether it wins the
        // race in `offer_interception`, so the flat figure was answering that
        // question with a number belonging to no hull in particular.
        let accel = self.laden_accel(vehicle);
        // **A picket re-aimed in flight sheds its velocity first** (T-133,
        // R-WAR30): it used to start the new leg from rest where it stood — a
        // free stop.
        let under_way = self.world.motion.get(vehicle).is_some_and(|m| m.under_way(self.clock));
        let arrive = if under_way {
            self.course_change(vehicle, dest)
        } else {
            self.set_leg(vehicle, origin, dest, accel, delay)
        };
        *self.picket_inbound.entry(world.0).or_default() += 1;
        self.schedule_at(arrive, EventKind::PicketArrive { vehicle });
        arrive
    }

    /// **A picket that can see this launch and beat it there goes** (T-115,
    /// [`Doctrine::picket_intercepts`]).
    ///
    /// Called once per colony-ship launch, on the *launching* seat's target.
    /// `from_center` is the yard the hull left — the light a picket sees comes
    /// from there and not from the empire's capital — and `depart` is when its
    /// drive lit, which `spawn_courier`'s `launch_delay` can put in the future.
    /// Every standing picket is a candidate; the one that can be on the ground
    /// earliest, and still before the colony ship, leaves station.
    ///
    /// ```text
    /// t_see   = depart + distance(origin, station)      // light, c = 1
    /// t_reach = t_see  + ship_travel_years(station → world)
    /// feasible iff t_reach < t_arrive(colony ship)
    /// ```
    ///
    /// **Cost is `O(pickets held)`, not `O(galaxy)`** (§4). `picket` is a
    /// fleet-bounded map — `picket_reserve` bounds it per empire — and in a
    /// galaxy where nobody plays the card it is empty, so the whole feature is
    /// one `is_empty()` on the launch path.
    ///
    /// **It reads no more than light delivers.** The launch time, the origin
    /// and the destination are all properties of an event the picket sees at
    /// `t_see`; the arrival time it is racing is one its own crew can compute
    /// from the observed acceleration, which is design law #10's observable.
    /// What it does *not* get is a re-decision when the colony ship changes
    /// course — it committed on what it saw, and arriving at a world nobody
    /// comes to is the cost of having guessed.
    /// **Guess where a colony ship is going, from the light that reaches you**
    /// (R-WAR10, T-120).
    ///
    /// Called once per colony-ship launch. The picket is **not told the
    /// destination** — light delivers a departure point, a departure time and a
    /// **bearing**, and everything else is inference. That is design law #10
    /// taken at its word: acceleration is the observable, intent is not.
    ///
    /// ```text
    /// t_see   = depart + |origin − station|              // light, c = 1
    /// bearing = the direction the hull is actually moving
    /// guess   = a world this picket has scanned, within `intercept_cone` of
    ///           that bearing, that it can be standing on before the ship
    /// ```
    ///
    /// **The guess can be wrong, and that is the mechanic.** Two worlds close
    /// together on the same bearing are indistinguishable at range, so a picket
    /// backs one; and a colony ship that launches on a bearing it does not
    /// intend to keep — diverting later — has spent nothing to put a picket in
    /// the wrong place. [`Self::sys_picket_reassess`] is the other side of it:
    /// the picket re-reads the trajectory as fresh light arrives.
    ///
    /// **Candidates come from the picketing empire's own `scanned` set**, not
    /// from the board. A world it has never surveyed is not a world it can
    /// guess at, which keeps the inference inside what this player knows
    /// (design law #15).
    fn offer_interception(&mut self, launcher: usize, from_center: Entity, ship: Entity, depart: f64) {
        if self.picket.is_empty() {
            return;
        }
        let Some(&origin_pos) = self.world.position.get(from_center) else { return };
        let Some(motion) = self.world.motion.get(ship).copied() else { return };
        let bearing = motion.dest.sub(motion.origin).normalized();
        if bearing.norm() <= 0.0 {
            return;
        }
        let colony_arrival = motion.arrive;

        let mut best: Option<(f64, Entity, Entity, Entity, f64)> = None;
        for (&w, (seat, stack, _)) in self.picket.iter() {
            let seat = *seat as usize;
            let Some(&hull) = stack.last() else { continue };
            if seat == launcher || !self.doctrine_of(seat).picket_intercepts {
                continue;
            }
            // The map is keyed by the world **entity** id, not by `PlanetId` —
            // they index different arrays and the engine has no total order
            // between them.
            let from = Entity(w);
            let Some(&station) = self.world.position.get(from) else { continue };
            let t_see = depart + origin_pos.distance(station);
            let accel = self.laden_accel(hull);
            let seen = Sighting { origin: origin_pos, bearing, t_see };
            let Some((guess, t_reach)) = self.guess_destination(seat, seen, station, accel) else {
                continue;
            };
            if t_reach >= colony_arrival {
                continue;
            }
            // Deterministic argmin over a sorted map: earliest on the ground,
            // ties broken by the world it is leaving.
            if best.is_none_or(|(bt, ..)| t_reach < bt) {
                best = Some((t_reach, hull, from, guess, t_see - self.clock));
            }
        }
        let Some((t_reach, hull, from, guess, delay)) = best else { return };
        let Some(seat) = self.detach_picket(from, hull) else { return };
        let station = *self.world.position.get(from).unwrap();
        self.launch_picket(hull, station, guess, delay);
        let pid = *self.world.planet_id.get(guess).unwrap();
        self.log.push(
            self.clock,
            LogEvent::PicketIntercept {
                player: seat as u32,
                vehicle: hull,
                target: pid,
                margin: colony_arrival - t_reach,
            },
        );
        // **Look again when the next light gets here.** The picket committed on
        // one observation; the quarry has the whole voyage to make that
        // observation wrong.
        self.schedule(
            delay.max(0.0) + self.config.intercept_reassess_years,
            EventKind::PicketReassess { picket: hull, quarry: ship },
        );
    }

    /// **Which world on this bearing the picket backs.**
    ///
    /// Among worlds this seat has scanned, unowned and unheld: those within
    /// `intercept_cone` of the observed bearing, and reachable before the
    /// deadline. Ties go to the one **nearest the origin along the bearing** —
    /// a colony ship is a slow, expensive object and the near world on a line
    /// is the cheaper errand, so it is the better prior. It is a prior, not
    /// knowledge, which is the whole point.
    fn guess_destination(&self, seat: usize, seen: Sighting, station: Vec3, accel: f64) -> Option<(Entity, f64)> {
        let Sighting { origin, bearing, t_see } = seen;
        let cos_cone = transcendental::cos(self.config.intercept_cone_radians.clamp(0.0, core::f64::consts::PI));
        let scanned: Vec<PlanetId> =
            self.world.knowledge.get(self.player_entity[seat])?.scanned.iter().copied().collect();
        let mut best: Option<(f64, Entity, f64)> = None;
        for pid in scanned {
            let Some(&e) = self.planet_entity.get(pid.0 as usize) else { continue };
            if self.world.owner.contains(e) || self.picket.contains_key(&e.0) {
                continue;
            }
            let Some(&pos) = self.world.position.get(e) else { continue };
            let along = pos.sub(origin);
            let range = along.norm();
            if range <= 0.0 {
                continue;
            }
            // Inside the cone the observed bearing sweeps out.
            if along.normalized().dot(bearing) < cos_cone {
                continue;
            }
            let t_reach = t_see + math::ship_travel_years(station.distance(pos), accel);
            // Deterministic argmin: nearest along the bearing, ties by id.
            if best.is_none_or(|(br, be, _)| range < br || (range == br && e.0 < be.0)) {
                best = Some((range, e, t_reach));
            }
        }
        best.map(|(_, e, t)| (e, t))
    }

    /// **The picket re-reads the trajectory, and re-aims if it was wrong**
    /// (R-WAR10, T-120).
    ///
    /// What it sees is where the quarry *was* when the light left it, which is
    /// the whole reason a feint works: a ship that has already turned still
    /// looks, for `distance` years, like it is going where it was going.
    ///
    /// Three outcomes, and the second is the interesting one:
    /// the quarry is gone or landed and the picket holds its course; the
    /// bearing now points at a different world and the picket re-aims; or the
    /// guess still stands and nothing happens but another look.
    fn sys_picket_reassess(&mut self, picket: Entity, quarry: Entity) {
        if self.world.role.get(picket).copied() != Some(Role::Picket) {
            return;
        }
        let Some(&owner) = self.world.owner.get(picket) else { return };
        let seat = owner.0 as usize;
        let Some(&voyage) = self.world.voyage.get(picket) else { return };
        let Some(here) = self.position_at(picket, self.clock) else { return };
        // Still chasing something? A quarry that has landed, turned back or
        // been destroyed stops being a reason to keep looking.
        if self.world.role.get(quarry).copied() != Some(Role::Colonizer) {
            return;
        }
        let Some(qm) = self.world.motion.get(quarry).copied() else { return };
        if qm.arrive <= self.clock {
            return;
        }
        // **Light-lagged**: read the quarry where it was when this light left.
        let lag = self.position_at(quarry, self.clock).map(|p| p.distance(here)).unwrap_or(0.0);
        let seen_at = (self.clock - lag).max(qm.depart);
        let Some(seen) = self.position_at(quarry, seen_at) else { return };
        let bearing = qm.dest.sub(qm.origin).normalized();
        if bearing.norm() <= 0.0 {
            return;
        }
        let accel = self.laden_accel(picket);
        let sighting = Sighting { origin: seen, bearing, t_see: self.clock };
        if let Some((guess, t_reach)) = self.guess_destination(seat, sighting, here, accel) {
            if guess != voyage.target && t_reach < qm.arrive {
                // **Re-aim.** The leg is replaced from where the picket is now,
                // so the distance already flown is not refunded — a picket that
                // took the feint has paid for it.
                if let Some(n) = self.picket_inbound.get_mut(&voyage.target.0) {
                    *n = n.saturating_sub(1);
                    if *n == 0 {
                        self.picket_inbound.remove(&voyage.target.0);
                    }
                }
                self.launch_picket(picket, here, guess, 0.0);
                let pid = *self.world.planet_id.get(guess).unwrap();
                self.log.push(
                    self.clock,
                    LogEvent::PicketIntercept {
                        player: seat as u32,
                        vehicle: picket,
                        target: pid,
                        margin: qm.arrive - t_reach,
                    },
                );
            }
        }
        // Keep looking until the chase resolves one way or the other.
        self.schedule(self.config.intercept_reassess_years, EventKind::PicketReassess { picket, quarry });
    }

    fn sys_picket_arrive(&mut self, vehicle: Entity) {
        let Some(&voyage) = self.world.voyage.get(vehicle) else { return };
        let world = voyage.target;
        // Off the in-flight ledger before any early return below, so a picket
        // that arrives second and stands down still clears its reservation.
        if let Some(n) = self.picket_inbound.get_mut(&world.0) {
            *n -= 1;
            if *n == 0 {
                self.picket_inbound.remove(&world.0);
            }
        }
        let Some(&owner) = self.world.owner.get(vehicle) else { return };
        let Some(here) = self.position_at(world, self.clock) else { return };
        let pid = *self.world.planet_id.get(world).unwrap();
        self.park(vehicle, here);
        // A blockader takes station on a rival's port rather than on open
        // ground (T-123), and is counted against the same reserve.
        if self.take_bound(owner.0, world.0) {
            let rival_port = self.world.owner.get(world).is_some_and(|o| o.0 != owner.0);
            if rival_port {
                self.blockade.entry((world.0, owner.0)).or_default().push(vehicle);
                self.picket_count[owner.0 as usize] += 1;
                self.schedule(self.config.intercept_reassess_years, EventKind::BlockadeReassess { vehicle });
                self.log.push(
                    self.clock,
                    LogEvent::VehicleParked { player: owner.0, vehicle, role: Role::Picket, at: pid },
                );
            } else {
                self.release_to_reserve(vehicle, Role::Picket, pid);
            }
            return;
        }
        // **The holder's hulls stack** (T-125); a rival's hull cannot share
        // ground another seat holds, and an owned world is nobody's to hold.
        let held_by_other = self.picket.get(&world.0).is_some_and(|&(h, _, _)| h != owner.0);
        if held_by_other || self.world.owner.contains(world) {
            self.release_to_reserve(vehicle, Role::Picket, pid);
            return;
        }
        if let Some((_, stack, _)) = self.picket.get_mut(&world.0) {
            stack.push(vehicle);
            self.picket_count[owner.0 as usize] += 1;
            self.log
                .push(self.clock, LogEvent::VehicleParked { player: owner.0, vehicle, role: Role::Picket, at: pid });
            return;
        }
        self.picket.insert(world.0, (owner.0, vec![vehicle], self.clock));
        self.picket_count[owner.0 as usize] += 1;
        self.log.push(self.clock, LogEvent::VehicleParked { player: owner.0, vehicle, role: Role::Picket, at: pid });
    }

    // --- The port strike (T-123, R-WAR16) ------------------------------------

    /// **Send the light of a colony-ship launch to every capital that is
    /// watching for it.**
    ///
    /// Only seats whose Doctrine blockades are watching, so a run in which
    /// nobody plays the card schedules nothing here. `depart` is when the drive
    /// lights; the capital sees it `distance / c` later.
    fn report_launch(&mut self, launcher: usize, center: Entity, depart_in: f64) {
        self.launch_history.push((self.clock + depart_in, center.0, launcher as u32));
        let port = *self.world.position.get(center).unwrap();
        for q in 0..self.player_entity.len() {
            if q == launcher || !self.blockade_doctrine(q) {
                continue;
            }
            let home = self.world.player_info.get(self.player_entity[q]).unwrap().home;
            let capital = *self.world.position.get(home).unwrap();
            // c = 1, distance in light-years, time in years (`math`).
            self.schedule(depart_in + port.distance(capital), EventKind::LaunchSeen { observer: q as u32, center });
        }
    }

    /// Blockaders this seat has on station now (T-125 census accessor).
    pub fn blockaders_on_station(&self, seat: usize) -> usize {
        self.blockade.iter().filter(|&(&(_, s), _)| s as usize == seat).map(|(_, v)| v.len()).sum()
    }

    /// Distinct ports this seat has a hull standing at or flying to.
    fn ports_covered(&self, seat: usize) -> usize {
        let s = seat as u32;
        let standing = self.blockade.keys().filter(|&&(_, q)| q == s).map(|&(c, _)| c);
        let flying = self.blockade_bound.range((s, 0)..=(s, u64::MAX)).map(|(&(_, c), _)| c);
        standing.chain(flying).collect::<BTreeSet<u64>>().len()
    }

    /// Hulls this seat has in flight to a port (T-125 census accessor).
    pub fn blockaders_in_flight(&self, seat: usize) -> usize {
        self.blockade_bound.range((seat as u32, 0)..=(seat as u32, u64::MAX)).map(|(_, &n)| n as usize).sum()
    }

    /// **What a seat has already seen, at the moment it starts to blockade**
    /// (T-125). Launches are light, and light reaches a capital whether or not
    /// its empire was watching for it; a seat whose Doctrine turns to the
    /// blockade mid-game records every launch whose light has already arrived,
    /// and schedules the rest to arrive when they would. Nothing here is read
    /// before light could deliver it (design law #15).
    ///
    /// Without it the blockade starts from an empty record at the round-0
    /// barrier and reaches station a century later, after the rivals' fastest
    /// expansion (appendix §D.4's census: 1.2 blockaders on station against
    /// 9,569 rival launches in 300–400 yr).
    fn recall_seen_launches(&mut self, p: usize) {
        let home = self.world.player_info.get(self.player_entity[p]).unwrap().home;
        let capital = *self.world.position.get(home).unwrap();
        let mut arrived: Vec<(f64, u64)> = Vec::new();
        for i in 0..self.launch_history.len() {
            let (depart, c, launcher) = self.launch_history[i];
            if launcher as usize == p {
                continue;
            }
            let port = *self.world.position.get(Entity(c)).unwrap();
            let seen_at = depart + port.distance(capital);
            if seen_at <= self.clock {
                arrived.push((seen_at, c));
            } else {
                self.schedule(seen_at - self.clock, EventKind::LaunchSeen { observer: p as u32, center: Entity(c) });
            }
        }
        arrived.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (t, c) in arrived {
            *self.launches_seen[p].entry(c).or_insert(0) += 1;
            self.launches_recent[p].push_back((t, c));
        }
    }

    /// **Where this seat's next blockader goes** (T-123, stacked at T-125).
    ///
    /// **Cover first, then stack.** One armed hull destroys any unarmed colony
    /// ship, so a second hull at a port adds nothing against the ships most
    /// ports launch — measured: allocating by launches per committed hull
    /// halved the card's effect, and covering only *recently* active ports
    /// first still cost 44% of it (appendix §D.4). So every uncovered port this
    /// seat has seen launch wins over any stack; only once every one is covered
    /// does a hull stack, on the port with the most recent launches per hull already
    /// committed there (the author's "like miners"). Recent launches first,
    /// all-time launches to break a tie, then the lower entity id; `exclude`
    /// keeps a moving hull from choosing the port it is leaving.
    ///
    /// `O(ports seen)`, read once per picket built or moved, not per event (§4).
    fn blockade_target_excluding(&mut self, p: usize, exclude: Option<u64>) -> Option<Entity> {
        let seat = p as u32;
        let recent = self.recent_launches(p);
        let mut best: Option<(u64, bool, u64, u64, u64)> = None; // (port, open, recent, total, hulls + 1)
        for (&c, &n) in &self.launches_seen[p] {
            if Some(c) == exclude || self.sentried[p].contains(&c) {
                continue;
            }
            let k = self.blockade.get(&(c, seat)).map_or(0, |v| v.len() as u64)
                + self.blockade_bound.get(&(seat, c)).copied().unwrap_or(0) as u64
                + 1;
            let r = recent.get(&c).copied().unwrap_or(0) as u64;
            let n = n as u64;
            let open = k == 1;
            // An open port beats any stack; within a class compare r/k then n/k
            // by cross-multiplying — exact, no division.
            let better = match best {
                None => true,
                Some((_, bo, br, bn, bk)) => (open, r * bk, n * bk) > (bo, br * k, bn * k),
            };
            if better {
                best = Some((c, open, r, n, k));
            }
        }
        best.map(|(c, ..)| Entity(c))
    }

    /// **Rival ports this seat has seen launch and would blockade** — every
    /// one but those it has seen missile sentries guard (T-139). Equal to the
    /// count of ports seen while it has seen none.
    fn blockade_ports_seen(&self, p: usize) -> usize {
        if self.sentried[p].is_empty() {
            return self.launches_seen[p].len();
        }
        self.launches_seen[p].keys().filter(|c| !self.sentried[p].contains(c)).count()
    }

    fn blockade_target(&mut self, p: usize) -> Option<Entity> {
        self.blockade_target_excluding(p, None)
    }

    /// Book one hull in flight to a port.
    fn bind(&mut self, seat: u32, port: u64) {
        *self.blockade_bound.entry((seat, port)).or_insert(0) += 1;
    }

    /// Take one hull off the in-flight book on arrival; false if none was bound.
    fn take_bound(&mut self, seat: u32, port: u64) -> bool {
        match self.blockade_bound.get_mut(&(seat, port)) {
            Some(n) if *n > 1 => {
                *n -= 1;
                true
            }
            Some(_) => {
                self.blockade_bound.remove(&(seat, port));
                true
            }
            None => false,
        }
    }

    /// **Launches this seat has seen in the last reassessment window, per
    /// port** (R-WAR18). Prunes the window as it reads it, so the log stays the
    /// size of one window's traffic.
    fn recent_launches(&mut self, p: usize) -> BTreeMap<u64, u32> {
        let cutoff = self.clock - self.config.intercept_reassess_years;
        let log = &mut self.launches_recent[p];
        while log.front().is_some_and(|&(t, _)| t < cutoff) {
            log.pop_front();
        }
        let mut out = BTreeMap::new();
        for &(_, c) in log.iter() {
            *out.entry(c).or_insert(0u32) += 1;
        }
        out
    }

    /// **Move a blockader off a port that has gone quiet** (T-125, R-WAR18).
    ///
    /// If its port launched nothing this seat saw in the last window, and some
    /// port it does not cover did, it leaves for that one; otherwise it stays
    /// and asks again one window later. Reads only what light has delivered to
    /// its capital.
    fn sys_blockade_reassess(&mut self, vehicle: Entity) {
        let Some((center, seat)) = self.blockade.iter().find(|(_, stack)| stack.contains(&vehicle)).map(|(&k, _)| k)
        else {
            return; // struck, or already moved
        };
        let p = seat as usize;
        let recent = self.recent_launches(p);
        if recent.get(&center).copied().unwrap_or(0) == 0 {
            if let Some(port) = self.blockade_target_excluding(p, Some(center)) {
                if recent.get(&port.0).copied().unwrap_or(0) > 0 {
                    self.leave_blockade(center, seat, vehicle);
                    self.bind(seat, port.0);
                    let origin = *self.world.position.get(Entity(center)).unwrap();
                    self.launch_picket(vehicle, origin, port, 0.0);
                    return;
                }
            }
        }
        self.schedule(self.config.intercept_reassess_years, EventKind::BlockadeReassess { vehicle });
    }

    /// Take one hull off a port's stack and off the books.
    fn leave_blockade(&mut self, center: u64, seat: u32, hull: Entity) {
        if let Some(stack) = self.blockade.get_mut(&(center, seat)) {
            let before = stack.len();
            stack.retain(|&h| h != hull);
            if stack.len() < before {
                self.picket_count[seat as usize] = self.picket_count[seat as usize].saturating_sub(1);
            }
            if stack.is_empty() {
                self.blockade.remove(&(center, seat));
            }
        }
    }

    /// Destroy hulls that are not in a crew index (pickets and colonizers).
    fn destroy_free_hulls(&mut self, dead: &[Entity]) -> Kilotons {
        let mut mass = Kilotons::ZERO;
        for &e in dead {
            let hull = *self.world.hull_type.get(e).unwrap_or(&HullType::LimitedSystems);
            mass += hull_dry_mass(hull, &self.config);
            // **The people aboard die with it** (design law #11). A colonizer's
            // settlers were debited from its origin at launch (R-O74), so
            // dropping the hull without them would put the mass back into the
            // ledger as a gain. This is the one path in the engine where
            // population is destroyed rather than moved, and it is Warfare's.
            let pop = self.world.pop_cargo.get(e).copied().unwrap_or(Kilotons::ZERO);
            mass += pop;
            mass += self.world.cargo.get(e).copied().unwrap_or_default().total().on_scale::<units::Mass>();
            self.world.pop_cargo.insert(e, Kilotons::ZERO);
            self.world.cargo.insert(e, Minerals::default());
            self.set_role(e, Role::Scrapped);
            self.world.motion.remove(e);
            self.world.hull_damage.remove(e);
        }
        mass
    }

    /// This seat's standing Doctrine.
    fn doctrine_of(&self, seat: usize) -> Doctrine {
        *self.world.doctrine.get(self.player_entity[seat]).unwrap()
    }

    fn sys_freighter_arrive(&mut self, vehicle: Entity) {
        let mut sh = *self.world.shuttle.get(vehicle).unwrap();
        let p = self.world.owner.get(vehicle).unwrap().0;
        // Capacity is now the *hull's*, not the role's (R-O58): it is a mass
        // derived from usable interior volume, so it must be read off the ship
        // that is actually here rather than off whatever hull the baseline
        // autopilot happens to pick for Freighters.
        let hull = *self.world.hull_type.get(vehicle).unwrap_or(&HullType::MediumSystems);
        let cap = hull.cargo_capacity(&self.config);

        if sh.outbound {
            self.release_route(vehicle);
            // At the outpost: load ore from its stockpile into cargo.
            // **Its owner's pile, not the rock's.** Outposts are never claimed,
            // so a per-planet heap let either empire haul away what the other's
            // miners dug.
            // **At a center, only its abundance, and only what the Exchange
            // would ship** (R-MX8, the author's ruling). Once this empire owns
            // the rock, what stands there is that colony's holding, which its
            // own yard spends first; a hauler takes the part above the
            // colony's next works bill that the center it serves still wants,
            // where that center's discounted price beats this one's
            // ([`Self::center_offer`]).
            let yard_here = self.world.owner.get(sh.outpost).is_some_and(|o| o.0 == p);
            // **Room, not capacity** (T-91). On a milk run the hold already
            // carries what the earlier stops on this leg put in it, so the
            // budget for this pile is what is left. At `max_pickup_stops = 1`
            // the cargo is always empty here — it was zeroed on delivery — so
            // this is `cap` and the arithmetic below is the pre-T-91 one.
            let mut aboard = self.world.cargo.get(vehicle).copied().unwrap_or_default();
            let mut room = (cap.on_scale::<units::Cost>() - aboard.total()).max(Price::ZERO);
            // **At a pile, the buyer is chosen before the load** (the author's
            // ruling: pricing based on demand). The pile is priced at every
            // center of the empire — what each wants of it at what it pays,
            // discounted by the voyage — and the hold is loaded for the best
            // one. Loading against the last destination's want first left a
            // hauler empty wherever that center lacked nothing the pile held,
            // and an empty hold priced every center at zero.
            //
            // **Re-priced at every stop** (T-147): on what is aboard plus what
            // this pile could add, so a later stop loads for the buyer the
            // whole hold is worth most to.
            let mut priced = false;
            // The centers' side of the price, kept for the next leg's planning
            // at this stop (nothing here moves a center's bank), keyed by
            // whether the cargo it priced carried supers or apex.
            let mut rows: Option<(bool, Rc<Vec<DemandRow>>)> = None;
            if !yard_here {
                let pile = self.holding(p, sh.outpost).copied().unwrap_or_default();
                let mut probe = aboard;
                for c in Basic::ALL {
                    probe.add_basic(c, pile.get_basic(c).min(room.kilotons()));
                }
                let at = self.position_at(sh.outpost, self.clock).unwrap();
                let accel = G * self.thrust_to_mass(hull, cap);
                let lambda = self.config.trade_decay_lambda;
                let d = if lambda > 0.0 {
                    let refined = probe.refined_total() > Price::ZERO;
                    let table = self.shared_demand_rows(PlayerId(p), &self.doctrine_of(p as usize), refined);
                    let d = Self::best_row(&table, lambda, at, &probe, refined, accel).map(|k| table[k].center);
                    rows = Some((refined, table));
                    d
                } else {
                    self.best_delivery_center(PlayerId(p), at, &probe, accel)
                };
                if let Some(d) = d {
                    sh.destination = d;
                    self.set_destination(vehicle, d);
                    priced = true;
                }
            }
            let rwant = self.refined_want(sh.destination, &aboard);
            let offer = if yard_here {
                let want = self.wanted_here(sh.destination, PlayerId(p), &aboard);
                // Priced at a full hold: the slowest the leg can be.
                let accel = G * self.thrust_to_mass(hull, cap);
                let want = Amounts { basic: want, refined: rwant };
                Some(self.center_offer(PlayerId(p), sh.outpost, sh.destination, &want, accel))
            } else {
                None
            };
            // **Refined first** — supers and apex the center it serves owes an
            // order it has declined for want of them. At a center, what the
            // offer names; at a pile, what the want names and the pile holds.
            let rtake = match offer {
                Some(o) => o.refined,
                None => {
                    let pile = self.holding(p, sh.outpost).copied().unwrap_or_default();
                    let mut t = [Price::ZERO; 4];
                    for (i, &m) in Material::REFINED.iter().enumerate() {
                        t[i] = rwant[i].min(Price::new(pile.get(m)));
                    }
                    t
                }
            };
            let mut rmoved = Minerals::default();
            if rtake.iter().any(|q| *q > Price::ZERO) {
                let pile = self.holding_mut(p, sh.outpost);
                for (i, &m) in Material::REFINED.iter().enumerate() {
                    let q = rtake[i].min(room).kilotons().min(pile.get(m)).max(0.0);
                    if q > 0.0 {
                        pile.add(m, -q);
                        rmoved.add(m, q);
                        room = (room - Price::new(q)).max(Price::ZERO);
                    }
                }
            }
            let refined_loaded = rmoved.refined_total();
            if refined_loaded > Price::ZERO {
                self.world.cargo.get_mut(vehicle).unwrap().add_all(&rmoved);
                aboard = self.world.cargo.get(vehicle).copied().unwrap_or_default();
                let outpost_pid = *self.world.planet_id.get(sh.outpost).unwrap();
                self.log.push(
                    self.clock,
                    LogEvent::FreighterTransfer {
                        player: p,
                        vehicle,
                        leg: FreighterLeg::Loaded,
                        amount: refined_loaded.kilotons(),
                        refined: refined_loaded.kilotons(),
                        at: outpost_pid,
                    },
                );
            }
            // A hold is a mass and a stockpile is a price; the same kilotons,
            // two ladders (R-O57). `on_scale` is the crossing, said out loud.
            let avail = match offer {
                Some(o) => o.basic.iter().fold(Price::ZERO, |a, &b| a + b),
                None => self.holding_mut(p, sh.outpost).basic_total(),
            };
            let load = room.min(avail);
            // Whether this leg may still detour to another pile or center.
            let stop_left = (sh.stops as usize + 1) < self.config.max_pickup_stops;
            if load > Price::ZERO {
                // **Load against what the buyer is short of** (R-O89), rather
                // than in the ratio this rock happens to hold. `destination` is
                // the buyer this stop was priced against, just above.
                //
                // **Net of what is already aboard** (T-91): an earlier stop on
                // this leg may already have covered a color, and a want that
                // does not subtract it makes the run fetch the same color
                // twice and still land short in the third.
                //
                // At a center the offer is the want, and a hold is never topped
                // up past it: what the center keeps is its own to spend.
                let want = match offer {
                    Some(o) => o.basic,
                    // **Only what the buyer wants** (T-147): ore it does not
                    // want is worth nothing on this leg, and the next stop is
                    // priced rather than filled ([`Self::plan_next`]).
                    None => self.wanted_here(sh.destination, PlayerId(p), &aboard),
                };
                let moved = take_for_deficit(self.holding_mut(p, sh.outpost), &want, load);
                self.world.cargo.get_mut(vehicle).unwrap().add_basics(&moved);
                let outpost_pid = *self.world.planet_id.get(sh.outpost).unwrap();
                self.log.push(
                    self.clock,
                    LogEvent::FreighterTransfer {
                        player: p,
                        vehicle,
                        leg: FreighterLeg::Loaded,
                        // What actually came out of the pile, which is at most
                        // what the buyer wants and can be less than the room.
                        amount: moved.basic_total().kilotons(),
                        refined: 0.0,
                        at: outpost_pid,
                    },
                );
            }
            // Stop shuttling once the outpost is exhausted and empty.
            //
            // **The predicate has to be the miner's, not a stricter one.**
            // `sys_mining_tick` stops when the *yield* falls to the floor
            // (`density × outpost_mining_fraction <= density_floor`), so at the
            // shipped values a rock stops producing at metallicity 0.042 — while
            // this branch used to wait for 0.01. In that band the mine is dead
            // and the freighter does not know it, so it shuttles empty round
            // trips for the rest of the match: measured on seed 1, **not one
            // freighter of 2,655 ever reached this branch.** Same test, same
            // verdict, and the hull becomes re-taskable when its rock dies.
            //
            // **Read the hauler's own rock, not the pile it is standing on**
            // (T-91). Retirement ends the miner/hauler pair, so the question is
            // whether *that* rock is finished; an intermediate stop on a milk
            // run is somebody else's mine and says nothing about this pair.
            // Equivalent at `max_pickup_stops = 1`, where every stop is `base`.
            if sh.outpost == sh.base {
                let dens = self.world.density.get(sh.base).unwrap().total_mass().kilotons();
                let exhausted = dens * self.config.outpost_mining_fraction <= self.config.density_floor;
                // **A rock this empire has settled is a colony, and a colony
                // mines itself** (`sys_production_tick`). Its hauler would be
                // routed to the center it is standing on — a leg of zero length
                // arriving at the instant it leaves — and shuttle there forever
                // without the clock moving. The pair's mission is over the same
                // way an exhausted rock's is.
                let settled = self.world.owner.get(sh.base).is_some_and(|o| o.0 == p);
                // **And only with an empty hold** (T-147). A milk run of three
                // or more stops can come back to its own base with what the
                // earlier stops loaded; retiring it there put a laden hull in
                // Reserve, and the next side run to take it wrote over the
                // hold (appendix §D.53).
                let empty = self.world.cargo.get(vehicle).is_none_or(|c| c.total() <= Price::new(1e-9));
                if load + refined_loaded <= Price::new(1e-9) && (exhausted || settled) && empty {
                    let here = self.position_at(sh.base, self.clock).unwrap();
                    let outpost_pid = *self.world.planet_id.get(sh.base).unwrap();
                    self.park(vehicle, here);
                    if self.config.recycle_mining_pairs {
                        self.release_to_reserve(vehicle, Role::Freighter, outpost_pid);
                    } else {
                        self.log.push(
                            self.clock,
                            LogEvent::VehicleParked { player: p, vehicle, role: Role::Freighter, at: outpost_pid },
                        );
                    }
                    return;
                }
            }
            // **The next leg is priced at every stop** (T-147, the author's
            // direction): deliver what is aboard now, or detour to a pile to
            // load more first — whichever is worth more at its buyer's prices,
            // discounted over the legs ([`Self::plan_next`]). A load a center
            // let go of goes to the center it was priced against (R-MX8): the
            // offer passed the Exchange's gate for that buyer and no other.
            let home = *self.world.home_center.get(vehicle).unwrap_or(&sh.outpost);
            let here = self.position_at(sh.outpost, self.clock).unwrap();
            let cargo = self.world.cargo.get(vehicle).copied().unwrap_or_default();
            let dest = if offer.is_some() && load + refined_loaded > Price::new(1e-9) {
                sh.destination
            } else {
                self.refresh_shipping(p as usize);
                let room = (cap.on_scale::<units::Cost>() - cargo.total()).max(Price::ZERO).kilotons();
                let refined = cargo.refined_total() > Price::ZERO;
                let table = rows.as_ref().filter(|(r, _)| *r == refined).map(|(_, t)| t.as_slice());
                let room = if stop_left { room } else { 0.0 };
                match self.plan_next(p, hull, here, &cargo, room, table) {
                    Some(Next::Pickup(next, claim, buyer)) => {
                        self.claim_route(vehicle, p, next, claim);
                        self.set_destination(vehicle, buyer);
                        let to = *self.world.position.get(next).unwrap();
                        let accel = self.laden_accel(vehicle);
                        let arrive = self.set_leg(vehicle, here, to, accel, 0.0);
                        {
                            let s = self.world.shuttle.get_mut(vehicle).unwrap();
                            s.outpost = next;
                            s.stops += 1;
                        }
                        self.schedule_at(arrive, EventKind::FreighterArrive { vehicle });
                        return;
                    }
                    Some(Next::Deliver(d)) => d,
                    None if priced => sh.destination,
                    None => home,
                }
            };
            self.set_destination(vehicle, dest);
            let cargo = self.world.cargo.get(vehicle).copied().unwrap_or_default();
            self.net_committed_delivery(p, dest, &cargo);

            let from = self.position_at(sh.outpost, self.clock).unwrap();
            let to = *self.world.position.get(dest).unwrap();
            // Laden run: acceleration derated by the ore just loaded.
            let accel = self.laden_accel(vehicle);
            let arrive = self.set_leg(vehicle, from, to, accel, 0.0);
            self.world.shuttle.get_mut(vehicle).unwrap().outbound = false;
            self.schedule_at(arrive, EventKind::FreighterArrive { vehicle });
        } else {
            // At the destination: deposit cargo into its stockpile.
            let cargo = *self.world.cargo.get(vehicle).unwrap();
            // Every tier: a hold may carry supers and apex as well as ore.
            self.held_at_mut(sh.destination).unwrap().add_all(&cargo);
            self.world.cargo.insert(vehicle, Minerals::default());
            if cargo.total() > Price::ZERO {
                let dest_pid = *self.world.planet_id.get(sh.destination).unwrap();
                self.log.push(
                    self.clock,
                    LogEvent::FreighterTransfer {
                        player: p,
                        vehicle,
                        leg: FreighterLeg::Deposited,
                        amount: cargo.total().kilotons(),
                        refined: cargo.refined_total().kilotons(),
                        at: dest_pid,
                    },
                );
            }
            // **The center's situation just changed, so it decides now** (T-88).
            //
            // This is the mechanism the retry floor is only a backstop for. A
            // saving center is waiting for exactly one thing — minerals — and
            // ore landing in its bank is the event that changes whether it can
            // buy anything. Before this it waited out the economy tick, so a
            // delivery arriving one year after a tick sat unspent for the next
            // forty-nine.
            //
            // It is also **cheaper than the cadence it replaces**: measured on
            // the standard bed there are ~26,800 deposits against ~99,000
            // production ticks over 1,500 yr, so moving the retry onto the
            // arrival lowers the decision count while raising its
            // responsiveness. `AGENTS.md` §4's rule exactly — entities evaluate
            // on their own arrival events, and the evaluation is `O(1)` to
            // reach.
            if cargo.total() > Price::ZERO {
                self.wake_on_minerals(sh.destination);
            }
            // **The next pile is chosen by what it is worth** (T-147, the
            // author's direction: dynamically pick a route based on `$`). The
            // hauler goes where one hold is worth most at its buyer's prices,
            // discounted over both legs ([`Self::plan_next`]), and that pile
            // becomes its base, so the
            // backlog and the Exchange's delivery room count it there. With
            // nothing worth carrying anywhere it goes back to its base. This
            // is also where the per-leg stop counter resets (T-91).
            let from = self.position_at(sh.destination, self.clock).unwrap();
            self.refresh_shipping(p as usize);
            let room = cap.kilotons();
            let (source, claim, buyer) = match self.plan_next(p, hull, from, &Minerals::default(), room, None) {
                Some(Next::Pickup(s, claim, b)) => (s, claim, b),
                _ => (sh.base, [0.0; 3], sh.destination),
            };
            if source != sh.base {
                self.hauler_record.entry((p, source.0)).or_default().0 += 1;
            }
            self.claim_route(vehicle, p, source, claim);
            let to = *self.world.position.get(source).unwrap();
            let accel = self.laden_accel(vehicle);
            let arrive = self.set_leg(vehicle, from, to, accel, 0.0);
            {
                let s = self.world.shuttle.get_mut(vehicle).unwrap();
                s.outbound = true;
                s.base = source;
                s.outpost = source;
                s.destination = buyer;
                s.stops = 0;
            }
            self.recount_hauler(vehicle);
            self.schedule_at(arrive, EventKind::FreighterArrive { vehicle });
        }
    }

    fn sys_return_arrive(&mut self, vehicle: Entity) {
        let here = self.position_at(vehicle, self.clock).unwrap_or(Vec3::ZERO);
        // A ship that bounced home (e.g. a contested Colonizer) has nothing
        // left to do under its old role; it goes to Reserve — standing,
        // re-taskable, never auto-scrapped (`Hyades_vehicle_roles.md` §4.6).
        // Scrapping is confirmed only for an exhausted Scout (§4.1), handled
        // separately in `sys_contact_arrive`.
        self.set_role(vehicle, Role::Reserve);
        self.world.withdrawing.remove(vehicle);
        // **Unload before parking** (R-O74). A bounced Colonizer is carrying
        // people and minerals that were debited from its home center, and this
        // is where "nothing is lost" stops being a comment and becomes an
        // entry: park it still laden and the endowment sits in a hold forever,
        // which is a slow leak rather than an obvious one.
        if let Some(&home) = self.world.home_center.get(vehicle) {
            let pop = self.world.pop_cargo.get(vehicle).copied().unwrap_or(Kilotons::ZERO);
            if pop > Kilotons::ZERO && self.world.population.contains(home) {
                let at_home = self.world.population.get_mut(home).unwrap();
                *at_home += pop;
                self.world.pop_cargo.insert(vehicle, Kilotons::ZERO);
            }
            let cargo = self.world.cargo.get(vehicle).copied().unwrap_or_default();
            if cargo.total() > Price::ZERO && self.owns_planet(home) {
                self.held_at_mut(home).unwrap().add_all(&cargo);
                self.world.cargo.insert(vehicle, Minerals::default());
            }
        }
        if let (Some(&owner), Some(&role), Some(&home)) =
            (self.world.owner.get(vehicle), self.world.role.get(vehicle), self.world.home_center.get(vehicle))
        {
            let pid = *self.world.planet_id.get(home).unwrap();
            self.log.push(self.clock, LogEvent::VehicleParked { player: owner.0, vehicle, role, at: pid });
        }
        self.park(vehicle, here); // idle, available for future tasking
    }

    /// An exhausted Scout reaches a friendly colony and scraps: recycled for
    /// its mineral value (`Hyades_vehicle_roles.md` §4.1/§4.6, confirmed —
    /// "reclaiming the mineral value is the rational move" once a
    /// completable mission is genuinely done). Marked `Role::Scrapped`, not
    /// removed — entities never despawn (this conversation's origin point);
    /// the entity ID stays resolvable, it just stops being tasked.
    /// **A hull stands down and is broken up.** Mass is conserved across it
    /// (design law #11, T-118).
    ///
    /// Two things here used to leak, and the ledger found both:
    ///
    /// - **The recovered fraction was priced off `Role::Scout`**, whatever hull
    ///   actually scrapped. Every hull that was not a scout credited the wrong
    ///   mass — too little for a big one, too much for a small one — which is
    ///   the anti-pattern T-117's standing layer exists to remove: read the
    ///   hull off the thing in front of you.
    /// - **The rest of the hull simply vanished.** `scrap_recovery_fraction` is
    ///   0.5, so half of every scrapped hull left the ledger. Design law #11 is
    ///   explicit that *wastage degrades to slag rather than vanishing*, so the
    ///   unrecovered half is now slag at the site — inert, conserved, and not a
    ///   salvage yield (R-O59).
    ///
    /// And when there is nowhere to deliver salvage to, the **whole** hull
    /// becomes slag rather than the whole hull disappearing.
    fn sys_scrap_arrive(&mut self, vehicle: Entity) {
        let here = self.position_at(vehicle, self.clock).unwrap_or(Vec3::ZERO);
        let owner = self.world.owner.get(vehicle).copied();
        let hull = self.world.hull_type.get(vehicle).copied().unwrap_or(HullType::LimitedContactVehicle);
        let dry = hull_dry_mass(hull, &self.config);
        self.set_role(vehicle, Role::Scrapped);
        self.park(vehicle, here);

        let dest = self.nearest_owned_planet(owner.map(|o| o.0 as usize).unwrap_or(0), here);
        let recovered = match dest {
            Some(_) => dry * self.config.scrap_recovery_fraction.clamp(0.0, 1.0),
            // Nowhere to take it: nothing is recovered and all of it is slag.
            None => Kilotons::ZERO,
        };
        if let Some(dest_e) = dest {
            // **Salvage comes back as what the hull was made of** (R-IND21).
            // A hull built from supers returns supers; the even split it used
            // to credit was a guess in the one dimension that binds (§6.19c).
            let salvage = self.composition_of(vehicle, recovered.on_scale::<units::Cost>());
            let stock = self.held_at_mut(dest_e).unwrap();
            stock.add_all(&salvage);
            if let Some(o) = owner {
                let pid = *self.world.planet_id.get(dest_e).unwrap();
                self.log.push(
                    self.clock,
                    LogEvent::VehicleScrapped { player: o.0, vehicle, at: pid, recovered: recovered.kilotons() },
                );
            }
        }
        // **The remainder is slag, and it is left where the breaking happened.**
        // Deposited on the nearest owned world when there is one, because slag
        // is a per-planet store and a hull in open space has no site of its own;
        // that is a modeling choice the ledger makes visible rather than hides.
        let wasted = dry - recovered;
        if wasted > Kilotons::ZERO {
            let site = dest.or_else(|| self.nearest_owned_planet(owner.map(|o| o.0 as usize).unwrap_or(0), here));
            if let Some(site) = site {
                let total = *self.world.slag.get(site).unwrap_or(&Kilotons::ZERO) + wasted;
                self.world.slag.insert(site, total);
            }
        }
    }

    fn sys_mining_tick(&mut self, outpost: Entity) {
        let pid = *self.world.planet_id.get(outpost).unwrap();
        // **Extraction is per-miner now, not per-rock (T-57).**
        //
        // `outpost_mining_fraction` was the fraction of remaining density a
        // *rock* yielded per tick, with the miner standing on it contributing
        // nothing but the schedule: a second hull would have extracted no more,
        // and a better one no more either. It is now the fraction **one miner**
        // works, and a crew of `n` works `n` times as much — capped at the whole
        // remaining field, because a rock cannot yield more than it holds.
        //
        // A crew of one is arithmetically identical to the old expression,
        // which is what keeps the shipped configuration bit-identical.
        //
        // **Each player's crew works the shared rock into that player's own
        // pile.** The body is one physical object and every crew on it depletes
        // the same ore — so a contested field runs out sooner for everybody,
        // which is the mechanic — but the ore each empire lifts is its own.
        let crews: Vec<(u32, usize)> = self
            .mine_crew
            .range((0u32, outpost.0)..=(u32::MAX, outpost.0))
            .filter(|((_, o), _)| *o == outpost.0)
            .map(|((pl, _), c)| (*pl, c.len()))
            .collect();
        let mut any = false;
        let mut lifted: Vec<(u32, usize, f64)> = Vec::new();
        for (player, crew) in crews {
            let amt = {
                let d = self.world.density.get(outpost).unwrap();
                // A fraction of the ore actually present — a **mass**, since
                // T-62 made the field's colors Bands and only their masses add.
                //
                // **Crowding, scaled to the deposit** (§4.3, T-71). Extraction is
                // `ε · S · W(n, S)` with `n` the crew in miner-equivalents — one
                // Limited hull, one unit. `ε` is `outpost_mining_fraction`
                // unchanged, which is what pins the calibration: on a `Band I`
                // body `N = 1`, so `W(1, S) = 1` and a lone miner extracts
                // exactly what it did before T-71.
                let stock = d.total_mass();
                let n = crew.max(1) as f64;
                let work = crowding_factor(n, stock, &self.config);
                stock.kilotons() * (self.config.outpost_mining_fraction * work).min(1.0)
            };
            if amt <= self.config.density_floor {
                continue;
            }
            any = true;
            let extracted = self.world.density.get_mut(outpost).unwrap().extract(Kilotons::new(amt));
            self.holding_mut(player, outpost).add_basics(&extracted);
            lifted.push((player, crew, extracted.basic_total().kilotons()));
            let density_after = self.world.density.get(outpost).unwrap().total_mass().kilotons();
            self.log.push(
                self.clock,
                LogEvent::MineralsExtracted {
                    player,
                    planet: pid,
                    amount: extracted.basic_total().kilotons(),
                    density_after,
                },
            );
        }
        if any {
            self.schedule(self.config.mining_tick_years, EventKind::MiningTick { outpost });
            for (player, crew, amount) in lifted {
                self.consider_freight_run(player, outpost, crew, amount);
            }
        } else {
            self.active_mines.remove(&outpost.0); // mined out
            self.log.push(self.clock, LogEvent::MiningExhausted { planet: pid });
            // The rock is done, but the hulls are not. Roles §4.6: a standing
            // mission that ends puts the vehicle in Reserve, re-taskable —
            // only a *completable* mission (an exhausted Scout) scraps. Every
            // player's crew stands down, since the rock is done for all of them.
            let keys: Vec<(u32, u64)> = self
                .mine_crew
                .range((0u32, outpost.0)..=(u32::MAX, outpost.0))
                .filter(|((_, o), _)| *o == outpost.0)
                .map(|(k, _)| *k)
                .collect();
            for k in keys {
                if let Some(crew) = self.mine_crew.remove(&k) {
                    if self.config.recycle_mining_pairs {
                        for miner in crew {
                            self.release_to_reserve(miner, Role::Miner, pid);
                        }
                    }
                }
            }
        }
    }

    /// **A miner weighs one freight run against staying on its rock** (T-134
    /// stage 2) — the first duty of an empire's internal exchange of hull time.
    ///
    /// Two rates in kilotonnes per year, weighed by [`Standing::takes_freight_run`]:
    /// what one miner of this crew adds to the empire's pile here, **zero when
    /// that pile already exceeds what its haulers move in a round** (the ore
    /// would go nowhere), and what one run delivers — the part of this pile the
    /// best center wants, up to the miner's hold, over the laden round trip.
    /// One miner leaves per tick and the last never does, so the rock keeps a
    /// crew and its ticks. Nothing before the first barrier, when the haulers'
    /// rate has not been measured yet.
    fn consider_freight_run(&mut self, player: u32, rock: Entity, crew: usize, lifted: f64) {
        if crew < 2 || !self.exchange.haul_measured {
            return;
        }
        let Some(&miner) = self.mine_crew.get(&(player, rock.0)).and_then(|c| c.last()) else { return };
        let Some(&hull) = self.world.hull_type.get(miner) else { return };
        let hold = hull.cargo_capacity(&self.config).on_scale::<units::Cost>();
        let pile = self.holding(player, rock).copied().unwrap_or_default();
        if hold <= Price::ZERO || pile.basic_total() <= Price::ZERO {
            return;
        }
        let here = *self.world.position.get(rock).unwrap();
        let owner = PlayerId(player);
        // A probe of what a full hold from this pile would carry, to choose the
        // center by the same need-and-distance score every hauler uses.
        let probe = {
            let f = (hold / pile.basic_total()).min(1.0);
            Minerals { cyan: pile.cyan * f, magenta: pile.magenta * f, yellow: pile.yellow * f, ..Default::default() }
        };
        let probe_accel = G * self.thrust_to_mass(hull, probe.basic_total().on_scale::<units::Mass>());
        let Some(dest) = self.best_delivery_center(owner, here, &probe, probe_accel) else { return };
        let want = self.wanted_here(dest, owner, &Minerals::default());
        let mut load = pile;
        let moved = take_for_deficit(&mut load, &want, hold.min(pile.basic_total()));
        if moved.basic_total() <= Price::ZERO {
            return;
        }
        let dest_at = *self.world.position.get(dest).unwrap();
        let accel = G * self.thrust_to_mass(hull, moved.basic_total().on_scale::<units::Mass>());
        let trip = math::ship_travel_years(here.distance(dest_at), accel)
            + math::ship_travel_years(here.distance(dest_at), G * self.thrust_to_mass(hull, Kilotons::ZERO));
        let movable = self.exchange.haul.get(&(player, rock.0)).copied().unwrap_or(0.0);
        let mining_rate = if pile.basic_total().kilotons() > movable {
            0.0
        } else {
            lifted / crew as f64 / self.config.mining_tick_years
        };
        let freight_rate = moved.basic_total().kilotons() / trip.max(1e-9);
        let doctrine = self.doctrine_of(player as usize);
        if !Standing::of(&doctrine).takes_freight_run(mining_rate, freight_rate) {
            return;
        }
        // Leave: out of the crew, the load out of the pile and into the hold.
        if let Some(c) = self.mine_crew.get_mut(&(player, rock.0)) {
            c.pop();
        }
        self.load_side_cargo(miner, owner, rock, load, moved);
        self.set_role(miner, Role::Freighter);
        self.side_runs.insert(miner.0, SideRun::Delivery { dest });
        self.side_run_count += 1;
        let arrive = self.set_leg(miner, here, dest_at, accel, 0.0);
        self.schedule_at(arrive, EventKind::DutyArrive { vehicle: miner });
    }

    /// **A hull on a side run reaches the end of a leg** (T-134 stage 2).
    fn sys_duty_arrive(&mut self, vehicle: Entity) {
        let Some(run) = self.side_runs.remove(&vehicle.0) else { return };
        let Some(owner) = self.world.owner.get(vehicle).copied() else { return };
        match run {
            SideRun::Delivery { dest } => {
                self.deliver_side_cargo(vehicle, owner, dest);
                // Back to the rock, which rejoins the crew on arrival.
                let Some(rock) = self.world.voyage.get(vehicle).map(|v| v.target) else { return };
                self.set_role(vehicle, Role::Miner);
                let from = *self.world.position.get(dest).unwrap();
                let to = *self.world.position.get(rock).unwrap();
                let accel = self.laden_accel(vehicle);
                let arrive = self.set_leg(vehicle, from, to, accel, 0.0);
                self.schedule_at(arrive, EventKind::MiningArrive { vehicle });
            }
            SideRun::Pickup { pile, center } => {
                let hull = self.world.hull_type.get(vehicle).copied().unwrap_or(HullType::MediumSystems);
                let hold = hull.cargo_capacity(&self.config).on_scale::<units::Cost>();
                let want = self.wanted_here(center, owner, &Minerals::default());
                let mut left = self.holding(owner.0, pile).copied().unwrap_or_default();
                let room = hold.min(left.basic_total());
                let moved = take_for_deficit(&mut left, &want, room);
                if moved.basic_total() > Price::ZERO {
                    self.load_side_cargo(vehicle, owner, pile, left, moved);
                }
                self.side_runs.insert(vehicle.0, SideRun::Homeward { center });
                let from = *self.world.position.get(pile).unwrap();
                let to = *self.world.position.get(center).unwrap();
                let accel = self.laden_accel(vehicle);
                let arrive = self.set_leg(vehicle, from, to, accel, 0.0);
                self.schedule_at(arrive, EventKind::DutyArrive { vehicle });
            }
            SideRun::Homeward { center } => {
                self.deliver_side_cargo(vehicle, owner, center);
                if self.world.owner.get(center) == Some(&owner) {
                    self.set_role(vehicle, Role::Colonizer);
                    self.embark(vehicle, center, 0.0);
                } else {
                    // Home was lost while the ship was away: nobody there to
                    // send, so the hull stands down where it is.
                    let pid = *self.world.planet_id.get(center).unwrap();
                    let at = *self.world.position.get(center).unwrap();
                    self.park(vehicle, at);
                    self.release_to_reserve(vehicle, Role::Freighter, pid);
                }
            }
            ammo @ (SideRun::AmmoPickup { .. } | SideRun::AmmoDeliver { .. } | SideRun::AmmoHome { .. }) => {
                self.ammo_leg(vehicle, ammo)
            }
            supply @ (SideRun::SuperPickup { .. } | SideRun::SuperDeliver { .. }) => self.super_leg(vehicle, supply),
        }
    }

    /// Load a side run's hold at `at`: the holding keeps `left`, the hull
    /// carries `moved`.
    fn load_side_cargo(&mut self, vehicle: Entity, owner: PlayerId, at: Entity, left: Minerals, moved: Minerals) {
        *self.holding_mut(owner.0, at) = left;
        self.world.cargo.insert(vehicle, moved);
        let pid = *self.world.planet_id.get(at).unwrap();
        self.log.push(
            self.clock,
            LogEvent::FreighterTransfer {
                player: owner.0,
                vehicle,
                leg: FreighterLeg::Loaded,
                amount: moved.basic_total().kilotons(),
                refined: moved.refined_total().kilotons(),
                at: pid,
            },
        );
    }

    /// Unload a side run's hold into its empire's holding at `at` — at a world
    /// the empire has since lost, it lands there all the same, as the empire's
    /// holding at a planet it does not own.
    fn deliver_side_cargo(&mut self, vehicle: Entity, owner: PlayerId, at: Entity) {
        let cargo = self.world.cargo.get(vehicle).copied().unwrap_or_default();
        if cargo.total() <= Price::ZERO {
            return;
        }
        self.holding_mut(owner.0, at).add_all(&cargo);
        self.world.cargo.insert(vehicle, Minerals::default());
        let pid = *self.world.planet_id.get(at).unwrap();
        self.log.push(
            self.clock,
            LogEvent::FreighterTransfer {
                player: owner.0,
                vehicle,
                leg: FreighterLeg::Deposited,
                amount: cargo.basic_total().kilotons(),
                refined: cargo.refined_total().kilotons(),
                at: pid,
            },
        );
        self.wake_on_minerals(at);
    }

    /// Freight runs miners have made since the run began (T-134 stage 2).
    pub fn side_runs_made(&self) -> u64 {
        self.side_run_count
    }

    /// Freight runs colony ships have made before embarking (T-134 stage 2).
    pub fn embark_runs_made(&self) -> u64 {
        self.embark_run_count
    }

    /// Sorties pickets have flown to pitched battles (T-134 stage 2).
    pub fn sorties_flown(&self) -> u64 {
        self.sortie_count
    }

    fn sys_production_tick(&mut self, center: Entity) {
        let owner = match self.world.owner.get(center).copied() {
            Some(o) => o,
            None => return,
        };
        let p = owner.0 as usize;
        let pe = self.player_entity[p];
        let center_pid = *self.world.planet_id.get(center).unwrap();
        let doctrine = *self.world.doctrine.get(pe).unwrap();

        // 0) **The `$` faucet** (§2.3, T-82). Income accrues where production
        // happens, on the cadence a rate needs — the economy tick is an
        // interval, and `$_income = base · production · dt` is a rate over one.
        // No new cadence and no per-player sweep: summing over centers *is* the
        // empire's production.
        //
        // **Nothing reads the purse yet**, which is the point of this stage: the
        // ledger and the faucet land inert and the bed stays bit-identical, so
        // the first thing that spends `$` is measured against a known baseline
        // (§10.7 stages 1–3).
        //
        // **The interval is what is left of this tick after any band crossing
        // inside it advanced part of it** (T-95, [`EconClock`]); with no
        // crossing it is exactly `cycle_years`.
        let cycle = self.config.cycle_years;
        let clock = self.clock;
        let ec = self.econ_clock.entry(center.0).or_default();
        let dt_years = cycle - ec.partial;
        ec.partial = 0.0;
        ec.next_tick = clock + cycle;
        self.advance_economy(center, center_pid, &doctrine, dt_years);

        // 3) Decide, but only if the yard is free.
        //
        // **This is the decoupling (R-O69).** The economy above is a rate over
        // an interval and legitimately wants a cadence; the *decision* is not,
        // and pinning it to the same 50-year tick capped every center at one
        // build per cycle however rich it was. Measured before the change
        // (`examples/cadence_throttle`, seeds 1 and 7): the median funded build
        // fired at **5.5x the cost of what it bought**, 82% of funded builds
        // could have been made at least twice that cycle and 55% at least five
        // times, with a worst case of 112x. That is a serial dependency setting
        // the expansion-loop time constant, not an economy running dry.
        //
        // A center with a build under way is skipped: its decision comes from
        // [`EventKind::BuildDecision`] when the yard clears. A center with an
        // empty yard has no such event pending, so the mining step doubles as
        // its retry — mining is what changes a saving center's situation.
        //
        // **No decision has a cadence of its own** (the author's ruling). A
        // center with a free berth is asked when a berth clears, when minerals
        // land (`wake_on_minerals`), and on an economy tick only once something
        // its last declined decision waited on has moved ([`Declined`]). T-88's
        // retry floor, which asked a saving center at most every 50 years, is
        // deleted; a forge forges after its yard has decided (galaxy §4.5,
        // R-MX17).
        if self.free_berths(center) > 0 && !self.still_declined(center) {
            self.sys_build_decision(center);
        } else {
            self.forge(p, center);
        }

        self.schedule(self.config.cycle_years, EventKind::ProductionTick { center });
        self.schedule_band_crossing(center, &doctrine);
    }

    /// **The economy step over `dt_years`**: the `$` faucet, the center's own
    /// mining, and the population logistic. Rates over an interval, so the
    /// interval is the argument (T-95): a tick passes what is left of its
    /// cycle, a band crossing the years since the last step.
    fn advance_economy(&mut self, center: Entity, center_pid: PlanetId, doctrine: &Doctrine, dt_years: f64) {
        let pe = self.player_entity[self.world.owner.get(center).unwrap().0 as usize];
        self.credit(pe, self.config.dollar_per_fabrication * self.fabrication_rate(center) * dt_years);
        let scale = self.tick_scale(dt_years);
        // 1) Local mining: the center works its own density into its stockpile.
        self.mine_own_deposit(center, center_pid, scale);
        // 2) Grow: population logistic toward `K`, paid for out of the planet's
        // standing biological mass.
        self.grow_population(center, center_pid, doctrine, scale);
    }

    /// **Schedule the center's next band crossing, if it falls before its next
    /// tick** (T-95). The logistic has a closed form, so the time it reaches a
    /// band edge is solved, not discovered on the next sweep:
    ///
    /// ```text
    /// t = ln( E·(K − x) / (x·(K − E)) ) / r
    /// ```
    ///
    /// with `x` the population, `K` the carrying capacity, `E` the next edge
    /// between them, all in kt, and `r = growth_rate / rate_reference_years`
    /// per year. It holds growing toward `K` and shrinking toward it alike.
    /// The biomass draw can only slow growth, so a crossing solved this way is
    /// a lower bound on the time; a crossing that finds the edge not yet
    /// reached costs one decision that changes nothing. At most one crossing
    /// is scheduled per interval, so a crossing adds at most one event per
    /// tick per center.
    fn schedule_band_crossing(&mut self, center: Entity, doctrine: &Doctrine) {
        let r = doctrine.growth_rate / self.config.rate_reference_years.max(1e-12);
        let x = self.world.population.get(center).unwrap().max(units::POPULATION_SEED_FLOOR).kilotons();
        let k = self.world.factors.get(center).unwrap().k_mass().kilotons();
        if r <= 0.0 || k <= 0.0 || x <= 0.0 {
            return;
        }
        let edge = if x < k {
            self.bands.edges.iter().map(|e| e.kilotons()).find(|&e| e > x && e < k)
        } else {
            self.bands.edges.iter().rev().map(|e| e.kilotons()).find(|&e| e <= x && e > k)
        };
        let Some(e) = edge else { return };
        let t = transcendental::ln(e * (k - x) / (x * (k - e))) / r;
        // A margin past the root, so the step lands on the far side of the edge:
        // the step's `exp` is a fit with relative error 5.2e-9, so the margin
        // buys 1e-7 of relative growth, `1e-7 / r` years (about 6e-6 yr at the
        // shipped rate).
        let t = t + 1e-7 / r;
        let ec = self.econ_clock.get_mut(&center.0).unwrap();
        if t.is_nan() || t <= 0.0 || self.clock + t >= ec.next_tick {
            return;
        }
        ec.generation += 1;
        let generation = ec.generation;
        self.schedule(t, EventKind::BandCrossing { center, generation });
    }

    /// **A band crossing** (T-95): advance the economy to now, then ask the
    /// center to decide if what its last declined decision waited on moved —
    /// which a new population band does.
    fn sys_band_crossing(&mut self, center: Entity, generation: u64) {
        let Some(owner) = self.world.owner.get(center).copied() else { return };
        let Some(ec) = self.econ_clock.get(&center.0).copied() else { return };
        if ec.generation != generation {
            return;
        }
        let since = self.clock - (ec.next_tick - self.config.cycle_years + ec.partial);
        if since <= 0.0 {
            return;
        }
        self.econ_clock.get_mut(&center.0).unwrap().partial += since;
        let doctrine = *self.world.doctrine.get(self.player_entity[owner.0 as usize]).unwrap();
        let center_pid = *self.world.planet_id.get(center).unwrap();
        self.advance_economy(center, center_pid, &doctrine, since);
        if self.free_berths(center) > 0 && !self.still_declined(center) {
            self.sys_build_decision(center);
        }
    }

    /// Step 1 of [`Self::sys_production_tick`]: the center works its own
    /// deposit into its holding (T-06 split it out; no behavior change).
    fn mine_own_deposit(&mut self, center: Entity, center_pid: PlanetId, scale: f64) {
        let amt = {
            let d = self.world.density.get(center).unwrap();
            let stock = d.total_mass();
            // **Same law as an outpost's crew, different way of buying `n`**
            // (§4.4, T-71). `extraction_rate` returns the center's capacity in
            // miner-equivalents; the deposit decides what that capacity is worth.
            let work = crowding_factor(self.extraction_rate(center), stock, &self.config);
            // Scaled with the tick for the same reason as growth above — this
            // one runs on `cycle_years`; an *outpost*'s extraction runs on
            // `mining_tick_years` and is left alone, since that cadence is not
            // what this scales.
            stock.kilotons() * (self.config.outpost_mining_fraction * work * scale).min(1.0)
        };
        if amt > 0.0 {
            let extracted = self.world.density.get_mut(center).unwrap().extract(Kilotons::new(amt));
            self.held_at_mut(center).unwrap().add_basics(&extracted);
            let density_after = self.world.density.get(center).unwrap().total_mass().kilotons();
            self.log.push(
                self.clock,
                LogEvent::MineralsExtracted {
                    player: self.world.owner.get(center).map_or(0, |o| o.0),
                    planet: center_pid,
                    amount: extracted.basic_total().kilotons(),
                    density_after,
                },
            );
        }
    }

    /// Step 2 of [`Self::sys_production_tick`]: one closed-form logistic step
    /// of the population, paid out of biomass, then biosphere regrowth (T-06
    /// split it out; no behavior change).
    fn grow_population(&mut self, center: Entity, center_pid: PlanetId, doctrine: &Doctrine, scale: f64) {
        // **Two constraints, two units, and they are not the same constraint.**
        // The logistic ceiling `K = min(hab, bio_max, infra)` is a Band — a
        // magnitude tier — and says how large this world's civilization can
        // ever get. The *payment* is a mass in kilotons drawn from `biomass`,
        // and says how fast it can get there. Before the units were typed
        // these were one term: the standing stock sat inside the Liebig
        // minimum, so a mass was being compared against two levels and a
        // world's ceiling fell every time its people ate.
        //
        // Population is **not** an exception to mass conservation (L6,
        // amended): a kiloton of people is a kiloton of biosphere that stopped
        // being biosphere. But the exchange is a *mass* difference, not a Band
        // difference — one more Band is `BAND_STEP` times the people, not
        // `BAND_STEP` more of them — which is why the draw is
        // `KT(after) − KT(before)` and not `after − before`.
        //
        // Biosphere then regrows logistically toward `bio_max`, which makes it
        // the only self-replenishing stock in the engine and puts a *rate* —
        // not just a ceiling — between an empire and its population. A world
        // grown faster than its ecology can regrow stalls until it recovers,
        // without its ceiling moving.
        // **Per *cycle*, so they scale with the step** (T-88). Both are rates
        // over an interval and the interval is `cycle_years`; without this the
        // tick size is a hidden multiplier on the whole economy.
        let dt = scale;
        let growth = doctrine.growth_rate * dt;
        let regen = self.config.biosphere_regen_rate * doctrine.biosphere_regen_bonus * dt;
        let k = self.world.factors.get(center).unwrap().k();
        let k_mass = self.world.factors.get(center).unwrap().k_mass();
        {
            let pop_now = *self.world.population.get(center).unwrap();
            // **The logistic runs on the people, not on their Band** (T-64).
            //
            // Directed: *"Growth and construction and cost are denominated by
            // mass. All logistic functions are applied to real population, not
            // Bands."* It used to step `s + r·s·(1 − s/K)` with `s` and `K` as
            // *ladder positions*, then convert both ends to mass to pay the
            // biomass draw — which is a logistic in log space wearing a
            // logistic's clothes. A Band difference is not an amount of
            // anything, so `r` there was a rate of change of an exponent: the
            // same `growth_rate` meant a different number of people at every
            // point on the ladder, compounding hardest where the ladder is
            // widest.
            //
            // Now `K`'s mass is the carrying capacity and the step is the
            // textbook one. `growth_rate` finally means what its name says —
            // the fraction a small population adds per cycle — and its ratified
            // value is re-measured rather than carried across (T-64 step 5).
            let cap = k_mass;
            // The logistic has a fixed point at zero, so a founding population
            // needs a floor to grow off. The floor moves the *population*; the
            // mass baseline below stays at the true prior value, so the bump is
            // paid for like any other growth rather than conjured.
            let start = pop_now.max(units::POPULATION_SEED_FLOOR);
            let mut target = start;
            if cap > Kilotons::ZERO {
                target = Kilotons::new(logistic_step(start.kilotons(), cap.kilotons(), growth));
            }
            let mass_before = pop_now;
            let f = self.world.factors.get_mut(center).unwrap();
            let mut draw = target - mass_before;
            if draw > f.biomass {
                // Cannot make more people than there is biomass to make them
                // of. Spend the whole standing stock and land wherever that
                // reaches — the shortfall throttles the *rate*, never `K`.
                draw = f.biomass.max(Kilotons::ZERO);
                target = mass_before + draw;
            }
            // A shrinking population returns its mass: `draw` is negative here.
            f.biomass = (f.biomass - draw).max(Kilotons::ZERO);
            *self.world.population.get_mut(center).unwrap() = target;

            // Logistic regrowth toward the pristine ceiling, in kilotons — and
            // the logistic runs on the world's **living mass**, biosphere plus
            // people, not on the biosphere alone.
            //
            // That is design law #11 taken at its word rather than half of it.
            // If people are made of biomass then they are part of the standing
            // ecology, and two things follow that the biosphere-only form got
            // wrong. A world whose population has eaten its biosphere down to
            // nothing is not sterile — `r·0·(1 − 0)` is zero, so under the old
            // form such a world could *never* recover, a trap state a
            // mass-denominated draw can now actually reach. And a world filled
            // to its ceiling with people has no spare ecological niche, so its
            // biosphere must not regrow into one: `living == bio_max` is
            // saturation whether the mass is standing in forests or walking
            // around in cities.
            //
            // The rate stays relative, so `biosphere_regen_rate` keeps its
            // meaning and its ratified value under the rebasing.
            if f.bio_max > Kilotons::ZERO && regen > 0.0 {
                let headroom = 1.0 - f.biomass.kilotons() / f.bio_max.kilotons();
                if headroom > 0.0 {
                    // **The multiplier counts the people; the ceiling does
                    // not.** Both halves are deliberate.
                    //
                    // Counting people in the multiplier is what stops a trap
                    // the mass-denominated draw makes reachable: a population
                    // can now empty its biosphere *exactly*, and `r·0·(1 − 0)`
                    // is zero, so a biosphere-only logistic would leave such a
                    // world permanently sterile. A world with people on it is
                    // not sterile.
                    //
                    // Leaving them out of the ceiling is design law #11 taken
                    // literally: biosphere "regrows logistically toward
                    // `bio_max`", full stop. Making the population share that
                    // ceiling is a *stronger* coupling than the law asks for,
                    // and it does double duty with `K`, which already caps
                    // population at `min(hab, bio_max, infra)`. Measured on the
                    // standard four-seed bed, the two forms are **bit-identical
                    // in colony count** — the mass budget never binds at the
                    // shipped defaults — so this is settled on fidelity to the
                    // spec, not on a number. If a starvation die-back ever
                    // lands (R-O67), the shared ceiling is the form to revisit.
                    let seeded = (f.biomass + target).max(Kilotons::ZERO);
                    // The ceiling applies to the *regrowth* only, never to the
                    // standing stock: a clamp that can push `biomass` downward
                    // is a silent mass sink, and it would quietly absorb any
                    // over-ceiling state a card wrote rather than letting the
                    // conservation checks see it.
                    f.biomass = (f.biomass + seeded * (regen * headroom)).min(f.bio_max.max(f.biomass));
                }
            }
        }
        self.log.push(
            self.clock,
            LogEvent::PopulationStep {
                planet: center_pid,
                population: self.world.population.get(center).unwrap().kilotons(),
                k: k.bands(),
            },
        );
    }

    /// A center chooses its next build, and occupies its yard if it commits.
    ///
    /// Reached two ways: the economy tick above when the yard is idle, and
    /// `BuildDecision` when a build finishes. Committing spends the minerals and
    /// applies the build immediately — `apply_build_with` is unchanged, so a
    /// vehicle's launch delay and arrival time are exactly what they were — and
    /// then holds the yard for `build_years` before the next decision. **The
    /// only behavioral change is the cadence of decisions**, from
    /// `cycle_years` to `build_years` for a center that keeps finding things to
    /// buy.
    fn sys_build_decision(&mut self, center: Entity) {
        // **Retire the berths that have cleared, not the whole yard** (T-69).
        // Reached two ways — the economy tick with a berth free, and a
        // `BuildDecision` scheduled when one clears — and in both cases the
        // question is how many are still occupied, not whether any are.
        if let Some(b) = self.world.berths.get_mut(center) {
            let now = self.clock;
            b.retain(|&t| t > now + 1e-12);
            if b.is_empty() {
                self.world.berths.remove(center);
            }
        }
        // **Fill every free berth, not one** (T-69). Committing a single build
        // per decision would leave the extra slips permanently idle while still
        // dividing the yard's throughput among them — all of concurrency's cost
        // and none of its benefit, which would measure as a regression for a
        // reason that has nothing to do with the mechanism. The loop terminates
        // because each commit takes a berth and `commit_one_build` returns
        // `false` the moment the center cannot or will not buy anything more.
        while self.free_berths(center) > 0 {
            if !self.commit_one_build(center) {
                break;
            }
        }
        // **A forge forges what its yard leaves** (galaxy §4.5; R-MX17, the
        // author's ruling): survival and Designs paid in supers are priced
        // above forging, so the forge runs after every decision and never
        // ahead of one.
        if let Some(o) = self.world.owner.get(center).copied() {
            self.forge(o.0 as usize, center);
        }
    }

    /// One pass of the production decision: pick an order, commit it if it is
    /// affordable and worth doing, and occupy a berth for its build time.
    /// Returns whether anything was committed — which is what stops
    /// [`Self::sys_build_decision`]'s loop.
    fn commit_one_build(&mut self, center: Entity) -> bool {
        let owner = match self.world.owner.get(center).copied() {
            Some(o) => o,
            None => return false, // lost the world; no yard to run
        };
        let p = owner.0 as usize;
        let pe = self.player_entity[p];
        let doctrine = *self.world.doctrine.get(pe).unwrap();
        let center_pid = *self.world.planet_id.get(center).unwrap();

        let (infra, infra_band, k_potential) = {
            let f = self.world.factors.get(center).unwrap();
            // One reading, taken at the edge — the decision and the log line
            // both want the whole Band, and `band_from` is a conversion (`AGENTS.md` §4).
            (f.infra, f.infra_band(&self.config), f.k_potential())
        };
        let level = self.bands.level(*self.world.population.get(center).unwrap());
        let center_pos = *self.world.position.get(center).unwrap();
        // Every mineral tier: an order a Design bill makes payable in supers is
        // payable out of them (identical to the basics total while none are
        // held). Rounds pay for nothing.
        let stock_total = self.held_at(center).unwrap().spendable_total();
        // Minerals to buy the next whole level, from the stock standing there —
        // and since T-73 the bill is payable *in colors*, so the split and the
        // bank both go into the context.
        let target_level = infra_step_price(infra, &self.config);
        let works = self.world.works.get(pe).copied().unwrap_or_default();
        let bank = self.held_at(center).copied().unwrap_or_default();
        let infra_bill = works_bill(target_level, &works);
        let stockpile_by_color = [
            Price::new(bank.get_basic(Basic::Cyan)),
            Price::new(bank.get_basic(Basic::Magenta)),
            Price::new(bank.get_basic(Basic::Yellow)),
        ];

        // **A center too poor to buy anything does not need to look at the
        // galaxy first** (T-88 / T-52).
        //
        // Measured on the standard bed, **79.8% of production decisions return
        // `Idle`** and each one first walks this player's scanned set — 110
        // planets per decision, 10.7 M steps over a 1,500-year run, the largest
        // loop left in the engine. Most of that is spent proving something the
        // bank already knew.
        //
        // The guard is a *necessary* condition for any commit, not a re-
        // implementation of the policy: every order the autopilot can return
        // costs at least `floor` in total, and per-color affordability implies
        // affordability of the total, so a bank below it cannot buy anything the
        // scan could propose. `mining_pair_price` is priced at a crew of one,
        // which is its minimum, so the bound stays below the real price rather
        // than guessing it.
        //
        // Behavior is unchanged by construction — the skipped decisions are
        // exactly the ones whose `apply_build_with` would have declined — and
        // the log still records the decision, with `candidates_seen = 0`
        // meaning *scanned*, which for this branch is the honest number.
        let floor = infra_bill
            .iter()
            .fold(Price::ZERO, |a, &b| a + b)
            .min(role_cost(Role::Scout, &self.config))
            .min(hull_cost(HullType::MediumSystems, &self.config))
            .min(self.mining_pair_price(p, 1, None));
        if stock_total + Price::new(1e-9) < floor {
            self.log.push(
                self.clock,
                LogEvent::ProductionDecision {
                    player: p as u32,
                    center: center_pid,
                    pop_level: level,
                    infra: infra_band.bands(),
                    k_potential: k_potential.bands(),
                    stockpile: stock_total.kilotons(),
                    infra_cost: target_level.kilotons(),
                    colonizer_cost: hull_cost(HullType::MediumSystems, &self.config).kilotons(),
                    mining_pair_cost: self.mining_pair_price(p, 1, None).kilotons(),
                    mineral_pressure: self.mineral_pressure_of(center),
                    candidates_seen: 0,
                    can_afford_infra: false,
                    chosen: BuildOrder::Idle,
                },
            );
            self.record_declined(center, floor, infra_bill);
            return false;
        }

        // Live mineral pressure for this center: 1 when broke for its next infra
        // upgrade, 0 when it can comfortably afford it. Drives the ranking toward
        // mining when the empire is short.
        let mineral_pressure = self.mineral_pressure_of(center);
        self.ensure_hub_field(p);
        let rctx = RankContext { color_price: self.color_prices(p, &doctrine.rank), mineral_pressure };
        // **Reduce, do not materialize (R-O70).** Both consumers —
        // `production_choice` and `assign_role` — read exactly four things off
        // this list: the per-class argmax by `score_then_id` for
        // ProductionCenter, Colony and MiningOutpost, and the count. They never
        // iterate it for anything else.
        //
        // Building a `Vec` of every non-Barren scanned world to hand over three
        // winners is §4's "do not materialize a collection you only `max_by`
        // over", at the engine's hottest scale: thousands of 112-byte pushes
        // per decision, and decisions now fire on build completion rather than
        // once per 50 years (R-O69), which is what made the waste visible.
        //
        // The reduction is exact, not an approximation. `score_then_id` is a
        // total order (ids are unique), so the maximum of a class is unique and
        // the max of the per-class maxima *is* the max of the whole list —
        // independent of scan order. `candidate_count` still carries the true
        // count, because `survey_reserve` is a threshold on the size of the
        // frontier and not on the size of this slice.
        // **The General-tier colonizer is a doctrine read, not a constant**
        // (T-116). Bound once here because four separate places downstream have
        // to agree about it — the two settler figures, the price the context
        // carries, and the founding whole Band — and `general_colonizer_hull` is the
        // same function `production_choice` names the hull with.
        let general_hull = crate::autopilot::general_colonizer_hull(&doctrine);
        // Per hull, not per candidate: a colony ship's hold and its laden
        // drive depend on the Design alone.
        let colony_hulls = [HullType::MediumSystems, general_hull]
            .map(|h| (h.colony_seed_capacity(&self.config), self.colony_ship_accel(h)));
        let mut count = 0usize;
        // **Six slots, not three: the per-class winner and the per-class winner
        // among held ground** (T-113).
        //
        // The reduction above is exact for a consumer that reads the argmax of a
        // class. `assign_role`'s colonizer arm reads the argmax of a *subset* —
        // the worlds this empire's pickets are standing on — and the maximum of
        // a set does not carry the maximum of its subsets, so a three-slot
        // reduction hands that consumer nothing to choose over: a held world
        // survives to the list only when it already won its class outright, and
        // the preference is then a no-op by construction. Measured that way
        // (`examples/denial_census`, 8 seeds): the held-ground arm reproduced the
        // arm without it to every printed digit.
        //
        // Cost is one extra comparison per survivor and one extra `Candidate`
        // construction per improvement *within* the held subset, which is empty
        // in every galaxy where no player has the Warfare doctrine — see
        // `any_pickets` below. The slice stays `O(1)` in memory and the walk
        // stays sequential, which is what §4's locality rule is actually about.
        let mut best: [Option<Candidate>; 6] = [None; 6];
        let survey_frontier = self.survey_frontier(p);
        // Hoisted so the shipped default bed pays one bool for this whole
        // feature: with no picket anywhere on the board there is no held subset
        // to reduce, and the per-survivor map probe never runs.
        let any_pickets = !self.picket.is_empty() || !self.picket_inbound.is_empty();
        // **A forge builds for its survival and for Designs paid in supers**
        // (galaxy §4.5; R-MX17, the author's ruling: a Design paid in supers
        // is priced higher than forging). Every other order is priced out
        // below, so a forge whose Designs are all paid in basics reads no
        // world and does not walk the pool.
        let forge = self.is_forge(center);
        let super_billed = self.super_billed_designs(p, center, &doctrine, general_hull);
        // **Below the limited tier the policy reads no candidate** — it deepens
        // or saves — so neither does the engine.
        let reads_candidates = level >= self.config.limited_min_level;
        if reads_candidates && (!forge || super_billed.iter().any(|&b| b)) {
            // **Walk the live pool and compact it in the same pass** (T-101).
            //
            // The two filters are monotone, so an entry that fails one is dead
            // for the rest of the run: observing that is the only chance to
            // record it, and doing it here means the pool pays for its own
            // maintenance with no invalidation hook to forget.
            //
            // Taken by value rather than borrowed, because the loop reads
            // `self.world.owner`, `self.planet_entity` and the autopilot while
            // it writes the pool. `mem::take` on a `Vec` is a pointer swap, the
            // borrow it needs ends immediately, and the pool goes back below —
            // the alternative is threading a second lifetime through `view_of`
            // and `rank` for no gain.
            let mut live = core::mem::take(&mut self.world.knowledge.get_mut(pe).unwrap().scanned.live);
            let mut keep = 0usize;
            for i in 0..live.len() {
                let pid = live[i];
                if self.world.knowledge.get(pe).unwrap().targeted.contains(pid) {
                    continue;
                }
                let e = self.planet_entity[pid.0 as usize];
                if self.world.owner.contains(e) {
                    continue;
                }
                // Survivor: keep it, compacting toward the front. `keep <= i`
                // always, so this never reads an element it has not visited.
                live[keep] = pid;
                keep += 1;
                let view = self.view_for(e, p);
                let ranked = self.autopilots[p].rank(&doctrine, &view, &rctx);
                let slot = match ranked.class {
                    PlanetClass::ProductionCenter => 0,
                    PlanetClass::Colony => 1,
                    PlanetClass::MiningOutpost => 2,
                    PlanetClass::Barren => continue,
                };
                count += 1;
                let beats = |cur: &Option<Candidate>| match cur {
                    None => true,
                    Some(c) => Ranked::score_then_id(&ranked, &c.ranked).is_gt(),
                };
                let held_by_me =
                    any_pickets && self.picket.get(&e.0).is_some_and(|&(holder, _, _)| holder as usize == p);
                // A hull already on its way counts for the *claim* decision and
                // not for the *settle* one: a picket in flight is a
                // reservation, and a world is only safe to send a colonizer to
                // once the hull is standing on it.
                let claim_inbound = any_pickets && self.picket_inbound.contains_key(&e.0);
                let wins_class = beats(&best[slot]);
                let wins_held = held_by_me && beats(&best[HELD + slot]);
                if wins_class || wins_held {
                    // The per-hull settler figure is computed for the reduced
                    // winners only, not for every scanned world — the reduction
                    // is exactly what makes that affordable (R-O70).
                    let settlers_by_hull =
                        colony_hulls.map(|(hold, accel)| self.settler_target(center, e, hold, accel));
                    let mining_crew = self.mining_crew_for(center, e);
                    let cand = Candidate { view, ranked, settlers_by_hull, mining_crew, held_by_me, claim_inbound };
                    if wins_class {
                        best[slot] = Some(cand);
                    }
                    if wins_held {
                        best[HELD + slot] = Some(cand);
                    }
                }
            }
            live.truncate(keep);
            self.world.knowledge.get_mut(pe).unwrap().scanned.live = live;
        }
        let cands: Vec<Candidate> = flatten_candidate_slots(&best);
        self.refresh_shipping(p);
        let (hauler, hauler_cost, hauler_value, hauler_cost_value) = self.hauler_quote(p, center);
        // Built after `cands`, so the survey decision can see how much frontier
        // this empire has left to aim at.
        let mut ctx = ProductionContext {
            center_pos,
            level,
            infra: infra_band.bands(),
            k_potential: k_potential.bands(),
            stockpile_total: stock_total,
            medium_min_level: self.config.medium_min_level,
            limited_min_level: self.config.limited_min_level,
            infra_cost: target_level,
            infra_bill,
            step_return: self.step_return(
                center,
                doctrine.develop_forecast_cycles.unwrap_or(0.0) * self.config.rate_reference_years,
            ),
            stockpile_by_color,
            colonizer_cost: hull_cost(HullType::MediumSystems, &self.config),
            general_colonizer_cost: hull_cost(general_hull, &self.config),
            medium_seed_capacity: HullType::MediumSystems.colony_seed_capacity(&self.config),
            general_seed_capacity: general_hull.colony_seed_capacity(&self.config),
            medium_founding_infra: self.founding_infra_band(HullType::MediumSystems),
            general_founding_infra: self.founding_infra_band(general_hull),
            // The *true* price of a pair to this center right now. With
            // recycling on, a half that comes out of Reserve is not bought, and
            // the context has to say so or the decision is made on a price the
            // build step will not charge: a center too poor for a new pair would
            // sit Idle next to hulls it already owns. `apply_build_with` takes
            // the nearest reserved hull of each kind, so this matches what it
            // will actually spend.
            // **Priced for the crew the chosen rock would get** (T-72). The
            // autopilot only ever spends this on `best_mining`, and since T-71
            // the crew is a property of the deposit — so pricing it from a flat
            // doctrine count would put a number in front of the decision that
            // the build step will not charge, which is the exact defect the
            // comment above is about. `Candidate::mining_crew` is the one
            // computation of the rule; this reads it rather than repeating it.
            // **And priced for the rock it would be built for** (T-98). The
            // hull is now a function of the pair, so quoting it without the
            // target reintroduces exactly the drift this line was written to
            // close: a number in front of the decision that the build step will
            // not charge.
            mining_pair_cost: {
                let best = cands.iter().find(|c| c.ranked.class == PlanetClass::MiningOutpost);
                let crew = best.map_or(1, |c| c.mining_crew);
                let pair = best.map(|c| (center, self.planet_entity[c.ranked.id.0 as usize]));
                self.mining_pair_price(p, crew, pair)
            },
            picket_cost: hull_cost(HullType::LimitedContactVehicle, &self.config),
            // Hulls already flying to a port count against the reserve, or
            // the blockade-first branch builds one per decision while they
            // travel (T-125).
            pickets_held: self.picket_count[p] as usize + self.blockaders_in_flight(p),
            // **Build ahead of expansion only to cover a port** (T-125). Hulls
            // may stack, but a stack buys nothing against an unarmed colony
            // ship; building the reserve out past coverage cost the card 42%
            // of its effect (appendix §D.4).
            blockade_ready: self.blockade_doctrine(p) && self.blockade_ports_seen(p) > self.ports_covered(p),
            sentry_cost: self.sentry_price(),
            sentries_here: self.sentries.get(&center.0).map_or(0, |s| s.len() as u32),
            sentries_lost: self.sentries_lost.get(&center.0).copied().unwrap_or(0),
            defended: self.defended_at(center),
            light_vehicle_cost: role_cost(Role::Scout, &self.config),
            candidate_count: count,
            survey_frontier,
            forge,
            hauler,
            hauler_cost,
            hauler_value,
            hauler_cost_value,
        };

        // **At a forge, an order paid only in basics is priced out**: its
        // basics are the forge's synthesis's, worth the forge premium to it
        // (galaxy §4.5). A Design paid in supers keeps its price — it is
        // priced higher than forging (R-MX17) — and so does survival.
        if forge {
            ctx.infra_cost = UNPAYABLE;
            ctx.infra_bill = [UNPAYABLE; 3];
            ctx.hauler_cost = UNPAYABLE;
            let [colonizer, general, miner, scout, picket] = super_billed;
            for (billed, cost) in [
                (colonizer, &mut ctx.colonizer_cost),
                (general, &mut ctx.general_colonizer_cost),
                (miner, &mut ctx.mining_pair_cost),
                (scout, &mut ctx.light_vehicle_cost),
                (picket, &mut ctx.picket_cost),
            ] {
                if !billed {
                    *cost = UNPAYABLE;
                }
            }
        }
        // What this center wants is decided afresh; a need recorded at an
        // earlier decision stands only while the policy still chooses it.
        self.standing.remove(&center.0);
        let mut order = self.autopilots[p].production_choice(&doctrine, &ctx, &cands);
        // **A Design the yard cannot pay in refined material is wanted, not
        // built.** The policy chose on plain prices; if what it chose owes a
        // super or apex this center neither holds nor can synthesize now, the
        // need is recorded — the demand freight and the Exchange answer — and
        // the policy chooses again with that Design quoted unpayable, so the
        // yard builds what it can meanwhile. Never runs while every Design is
        // paid in basics.
        if let BuildOrder::Hull { hull_type, class } = order {
            let price = self.design_price(&doctrine, hull_type, class);
            if self.quote(p, center, hull_type, class, price) == UNPAYABLE {
                let bill = self.world.roster.get(pe).map_or(DesignBill::BASICS, |r| r.bill_for(hull_type, class));
                let (refined, basic) = bill.split(price);
                self.standing.insert(center.0, StandingOrder { design: Some((hull_type, class)), refined, basic });
                // The second choice sees only what the standing order leaves.
                let avail = self.available_at(center);
                ctx.stockpile_total = avail.spendable_total();
                ctx.stockpile_by_color = Basic::ALL.map(|c| Price::new(avail.get_basic(c)));
                // The context prices per hull; the Limited Systems hull carries
                // two Designs (the scout's Spur and the miner's Meadow), so the
                // price struck is the one this Design's order stands for.
                let standing = Standing::of(&doctrine);
                if (hull_type, class) == standing.design_for(Role::Scout) {
                    ctx.light_vehicle_cost = UNPAYABLE;
                } else if (hull_type, class) == standing.design_for(Role::Picket) {
                    ctx.picket_cost = UNPAYABLE;
                } else if (hull_type, class) == standing.design_for(Role::Sentry) {
                    ctx.sentry_cost = UNPAYABLE;
                } else if class == class_ordered_for(HullType::LimitedSystems) {
                    ctx.mining_pair_cost = UNPAYABLE;
                } else if hull_type == HullType::MediumSystems {
                    ctx.colonizer_cost = UNPAYABLE;
                } else {
                    ctx.general_colonizer_cost = UNPAYABLE;
                }
                order = self.autopilots[p].production_choice(&doctrine, &ctx, &cands);
            }
        }
        // A twin the yard cannot pay is wanted while the Design is built on
        // its own bill (`FleetSeeding::twin_bill`).
        self.want_twin(p, center, &doctrine, order);
        self.seek_supers(p as u32, center);
        self.log.push(
            self.clock,
            LogEvent::ProductionDecision {
                player: p as u32,
                center: center_pid,
                pop_level: level,
                infra: infra_band.bands(),
                k_potential: k_potential.bands(),
                stockpile: stock_total.kilotons(),
                infra_cost: target_level.kilotons(),
                colonizer_cost: ctx.colonizer_cost.kilotons(),
                mining_pair_cost: ctx.mining_pair_cost.kilotons(),
                mineral_pressure,
                candidates_seen: count as u32,
                // The predicate the decision actually used, not one the reader
                // has to rebuild from totals — see the field's doc.
                can_afford_infra: can_pay_bill(&bank, &infra_bill),
                chosen: order,
            },
        );
        // Committing occupies the yard. Only a build that actually spent counts:
        // `apply_build_with` declines on an unaffordable price, a roster gate, or
        // a hull with no job worth doing, and a center that built nothing must
        // not be held busy for it.
        let committed = self.apply_build_with(p, center, center_pos, order, &cands);
        if committed.is_none() {
            let above = [
                ctx.colonizer_cost,
                ctx.general_colonizer_cost,
                ctx.mining_pair_cost,
                ctx.light_vehicle_cost,
                ctx.picket_cost,
                ctx.sentry_cost,
                if ctx.hauler.is_some() { ctx.hauler_cost } else { UNPAYABLE },
            ]
            .into_iter()
            .filter(|&c| c > stock_total)
            .fold(UNPAYABLE, |a, b| a.min(b));
            self.record_declined(center, above, ctx.infra_bill);
        } else {
            self.declined.remove(&center.0);
        }
        let Some(committed) = committed else {
            // The yard stays free and the next economy tick retries, which is
            // the right cadence for a center whose situation only changes as it
            // mines. Returning `false` also ends the fill loop — a center that
            // declined this order will decline it again at the same instant.
            return false;
        };
        let done = self.clock + self.build_time(center, committed);
        let b = self.world.berths.entry_or_insert_with(center, Vec::new);
        b.push(done);
        // Ascending, so the list reads as "when does the next one clear" and
        // stays deterministic however completions interleave.
        b.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
        self.schedule_at(done, EventKind::BuildDecision { center });
        true
    }

    // --- build application -------------------------------------------------

    /// **How long a yard is occupied making `mass`** — `t_build = t_lead + m /
    /// F_slip` (`Hyades_industry.md` §3.2, T-68).
    ///
    /// Takes the **mass actually committed**, which is what makes one expression
    /// cover every order the engine has: a hull, an infrastructure whole Band, or a
    /// whole mining pair. Under R-O57 dry mass and mineral cost are the same
    /// number, so "what this build costs" and "how much stuff it is" are not two
    /// quantities — and a mining pair drawn partly from Reserve is cheaper *and*
    /// quicker, because there is genuinely less to fabricate.
    ///
    /// It is a `Price` on the way in and kilotons on the way out: the same
    /// amount, read on the ladder each side wants (`units::Qty::on_scale`).
    ///
    /// **Stage 2 is the single-slip case.** `slips(F)` and the emergent soft
    /// floor are T-69; this is deliberately the `slips = 1` specialisation of
    /// the same formula, so landing concurrency changes the divisor rather than
    /// the model.
    fn build_time(&self, center: Entity, mass: Price) -> f64 {
        // **One berth's rate, not the planet's** (R-O88). A hull occupies a
        // berth, so what sets its turnaround is what that berth can do — and
        // `berth_rate` saturates at `fab_cap`, which makes the floor
        // `t_lead + m / fab_cap` emergent rather than imposed. Industry buys
        // more ships at once, never faster ships, and now the "more at once"
        // half is genuinely unbounded.
        let per_berth = self.berth_rate(center).max(1e-12);
        self.config.build_lead_years + mass.on_scale::<units::Mass>().kilotons().max(0.0) / per_berth
    }

    /// **The infrastructure this center can actually work** — the stock times
    /// the staffing factor `u` when `population_staffs_industry` is on, and the
    /// standing stock otherwise (T-107).
    ///
    /// The one place output reads infrastructure. Every rate — extraction,
    /// per-berth throughput, berth count — goes through here, so population
    /// reaches all three together or none of them; a staffing rule applied at
    /// one call site and forgotten at another would let an understaffed world
    /// build at full speed while mining at a trickle.
    fn worked_infra(&self, center: Entity) -> Price {
        let Some(f) = self.world.factors.get(center) else { return Price::ZERO };
        if !self.config.population_staffs_industry {
            return f.infra;
        }
        f.infra * self.staffing(center)
    }

    /// **`u = min(1, P / P_req(I))`** — the fraction of a center's standing
    /// infrastructure its people can work (T-107, R-IND22). See
    /// [`SimConfig::population_staffs_industry`] for why `P_req` is the people
    /// mass at the stock's own Band reading rather than a new constant.
    pub fn staffing(&self, center: Entity) -> f64 {
        let Some(f) = self.world.factors.get(center) else { return 0.0 };
        let p = self.world.population.get(center).copied().unwrap_or(Kilotons::ZERO);
        staffing_of(f.infra, p, &self.config)
    }

    /// **The fraction of the next whole Band this center's people will work**
    /// (T-108, `Hyades_industry.md` §1.8): `(W(I', P_f) − W(I, P_f)) / (I' − I)`,
    /// with `W(I, P) = I · u(P / P_req(I))`, `I'` the stock one whole Band up,
    /// and `P_f` the population **forecast** `horizon` years ahead on the
    /// closed-form logistic toward `K` (the author's ruling of 2026-11-02:
    /// the test reads future population, not today's). `horizon = 0` reads
    /// today's people; `horizon = ∞` reads `K`, the population the world
    /// converges to. `1.0` when staffing is off and at the top of the ladder.
    ///
    /// It reads the **worked stock**, the one input every output path takes
    /// (`worked_infra`), rather than output itself: extraction and fabrication
    /// are both monotone in it, so the sign and the zero are exact and the
    /// magnitude is the step's staffed share.
    pub fn step_return(&self, center: Entity, horizon: f64) -> f64 {
        if !self.config.population_staffs_industry {
            return 1.0;
        }
        let Some(f) = self.world.factors.get(center) else { return 1.0 };
        let now = f.infra;
        let next = infra_price_at_step((infra_step_of(now, &self.config) + 1).min(infra_steps_to_top()), &self.config);
        let width = (next - now).kilotons();
        if width <= 0.0 {
            return 1.0;
        }
        let p = self.population_forecast(center, horizon);
        let worked = |i: Price| i.kilotons() * staffing_of(i, p, &self.config);
        (worked(next) - worked(now)) / width
    }

    /// **This center's population `horizon` years ahead**, on the closed-form
    /// logistic toward its carrying capacity — the same solution the growth
    /// step applies, at the owner's `growth_rate` per reference cycle. Ignores
    /// biomass, founding and fire, so it is a forecast and not a replay.
    fn population_forecast(&self, center: Entity, horizon: f64) -> Kilotons {
        let p = self.world.population.get(center).copied().unwrap_or(Kilotons::ZERO);
        let k = self.capacity_of(center);
        if horizon <= 0.0 || p <= Kilotons::ZERO {
            return p;
        }
        if horizon.is_infinite() {
            return k;
        }
        let r = self
            .world
            .owner
            .get(center)
            .and_then(|o| self.world.doctrine.get(self.player_entity[o.0 as usize]))
            .map_or(0.0, |d| d.growth_rate)
            / self.config.rate_reference_years.max(1e-12);
        let (x, kk) = (p.kilotons(), k.kilotons());
        let denom = x + (kk - x) * transcendental::exp(-r * horizon);
        if denom <= 0.0 || !denom.is_finite() {
            return k;
        }
        Kilotons::new((kk * x / denom).clamp(x.min(kk), x.max(kk)))
    }

    /// **The fabrication share of this center's infrastructure stock, kt** — the
    /// quantity both yard axes are bought with (R-O88). Worked stock, not
    /// standing stock (T-107).
    fn fabrication_stock(&self, center: Entity) -> f64 {
        employment_stock(self.worked_infra(center), &self.works_of(center), cards::Employment::Fabrication)
    }

    /// **One berth's throughput, kt/yr — the *quality* axis** (T-74's curve,
    /// R-O88's denomination). Michaelis–Menten on the stock, saturating at
    /// `fab_cap`: Production raises the ceiling, Growth and Expansion lower the
    /// knee. See [`slips`] for the quantity axis this is paired with.
    fn berth_rate(&self, center: Entity) -> f64 {
        let infra = self.worked_infra(center);
        employment_rate(
            infra,
            &self.works_of(center),
            cards::Employment::Fabrication,
            self.config.fab_cap,
            works_knee(&self.config),
        )
    }

    /// **This center's total fabrication throughput, kt/yr** — `slips ×
    /// berth_rate`, so it is unbounded in the stock (R-O88).
    ///
    /// This is the *demand* figure — what the center can consume — and it is
    /// what `mining_crew_for` and the `$` faucet read. It is **not** what
    /// [`Self::build_time`] reads: a hull sits in one berth, so its turnaround
    /// is the berth's rate and not the yard's.
    fn fabrication_rate(&self, center: Entity) -> f64 {
        slips(self.fabrication_stock(center), &self.config) as f64 * self.berth_rate(center)
    }

    /// This center's owner's works, or the card-free default if it is unowned.
    fn works_of(&self, center: Entity) -> cards::Works {
        self.world
            .owner
            .get(center)
            .and_then(|o| self.world.works.get(self.player_entity[o.0 as usize]))
            .copied()
            .unwrap_or_default()
    }

    /// **Minerals landed here — decide now** (T-88). A delivery is what a
    /// saving center was waiting on, so it is asked the moment one lands
    /// rather than at its next economy tick.
    ///
    /// A center with no free berth is skipped: its decision already has a
    /// `BuildDecision` pending for when the yard clears, and the minerals will
    /// still be there.
    fn wake_on_minerals(&mut self, center: Entity) {
        if self.world.owner.get(center).is_none() || self.free_berths(center) == 0 {
            return;
        }
        self.sys_build_decision(center);
    }

    /// **How much of a reference cycle an economy step of `dt_years` is**
    /// (T-88; the interval is an argument since T-95).
    ///
    /// Every per-cycle rate is multiplied by this, which is what makes
    /// [`SimConfig::cycle_years`] an *integration step* rather than a knob that
    /// silently rescales the economy. Exactly `1.0` for a whole tick at the
    /// shipped values; a band crossing passes the part of a tick it advances.
    #[inline]
    fn tick_scale(&self, dt_years: f64) -> f64 {
        dt_years / self.config.rate_reference_years.max(1e-12)
    }

    /// **How many berths this center has spare** (T-69). Zero means every slip
    /// is busy and the yard cannot commit again until one clears.
    fn free_berths(&self, center: Entity) -> usize {
        let total = slips(self.fabrication_stock(center), &self.config);
        let busy = self.world.berths.get(center).map(|b| b.len()).unwrap_or(0);
        total.saturating_sub(busy)
    }

    /// **This center's extraction capacity, in miner-equivalents** (T-71).
    ///
    /// ~~The fraction of its own density it works per cycle~~ — T-74 shipped that
    /// as a Michaelis–Menten curve on infrastructure, and §4.3a retired the form:
    /// MM has **no deposit term**, so it would make crowding identical on a
    /// `Band I` pebble and a `Band IV` seam, which is the exact fault §4.2 exists
    /// to correct. Extraction saturates once, through §4.3's crowding law; §6.3's
    /// curve stays where it belongs, on fabrication.
    ///
    /// So this returns `n`, and [`crowding_factor`] turns `n` into a rate
    /// against the body being worked — the **same law an outpost's crew runs
    /// on** (§4.4). The two differ only in how capacity is bought: hulls for an
    /// outpost, infrastructure for a colony.
    ///
    /// The works coefficients keep their tree meanings on §4.3's parameters
    /// (§4.3a): `cap[Extraction]` scales the capacity a given stock buys —
    /// Production's asymptote — and `half[Extraction]` divides it, so lowering
    /// the knee buys more work per kilotonne, which is Growth and Expansion's
    /// signature.
    fn extraction_rate(&self, center: Entity) -> f64 {
        let infra = self.worked_infra(center);
        let works = self
            .world
            .owner
            .get(center)
            .and_then(|o| self.world.works.get(self.player_entity[o.0 as usize]))
            .copied()
            .unwrap_or_default();
        let e = cards::Employment::Extraction;
        let stock = infra.kilotons() * works.alloc_share(e);
        if stock <= 0.0 {
            return 0.0;
        }
        let scale = works.cap[e.index()] / works.half[e.index()].max(1e-12);
        stock * scale / miner_equivalent(&self.config)
    }

    /// Apply a production order. `candidates` is the empire's current candidate
    /// list, used to **task** a finished hull — production decides *what object*
    /// to make, role assignment decides *what it is for* (R-O29).
    /// Apply a chosen build, returning **the mass it actually committed** —
    /// `None` for a decline (unaffordable, gated by the roster, or a hull with
    /// no job worth doing), in which case the caller must not occupy the yard
    /// for a build that never happened.
    ///
    /// It returns the *committed* price rather than a bare `bool` because since
    /// T-68 the yard is held for `build_time(mass)`, and the mass is only known
    /// here: recycling means a mining pair's real price depends on what was
    /// sitting in Reserve when the order was placed. Returning `true` and
    /// re-deriving the cost outside would have been a second copy of that rule,
    /// which is how `mining_pair_cost` came to need a comment explaining that it
    /// must match what `apply_build_with` will spend.
    fn apply_build_with(
        &mut self,
        p: usize,
        center: Entity,
        center_pos: Vec3,
        order: BuildOrder,
        candidates: &[Candidate],
    ) -> Option<Price> {
        match order {
            BuildOrder::Idle => None,
            BuildOrder::UpgradeInfrastructure => self.apply_infra_upgrade(p, center),
            BuildOrder::Hull { hull_type, class } => {
                self.apply_hull_order(p, center, center_pos, (hull_type, class), candidates)
            }
        }
    }

    /// [`BuildOrder::UpgradeInfrastructure`]: buy the next whole Band of works
    /// if the holding can pay its color bill (T-06 split it out of
    /// [`Self::apply_build_with`]; no behavior change).
    fn apply_infra_upgrade(&mut self, p: usize, center: Entity) -> Option<Price> {
        let center_pid = *self.world.planet_id.get(center).unwrap();
        let order = BuildOrder::UpgradeInfrastructure;
        let target = infra_step_price(self.world.factors.get(center).unwrap().infra, &self.config);
        // **Pay the color bill, not the total** (T-73). Same
        // `works_bill` the decision was made against.
        let works = self.world.works.get(self.player_entity[p]).copied().unwrap_or_default();
        // What a standing order leaves (§10.4); the whole holding when
        // there is none.
        let bank_now = self.available_at(center);
        let bill = works_bill(target, &works);
        let payable = can_pay_bill(&bank_now, &bill);
        // What was actually committed is the bill, not the ladder step:
        // `eta_works` divides the total, so an efficiency card makes the
        // whole Band genuinely cheaper — and the yard is held for what was
        // built (T-68), which has to be the same number.
        let billed: Price = bill.iter().fold(Price::ZERO, |a, &b| a + b);
        // A whole Band that bills nothing buys nothing — the top of the
        // ladder — and must not hold a berth (appendix §D.40).
        if payable && billed > Price::ZERO {
            pay_bill(self.held_at_mut(center).unwrap(), &bill);
            let f = self.world.factors.get_mut(center).unwrap();
            // **A step is bought, not incremented.** The stock moves to
            // exactly what standing at the next step costs, so the ladder
            // stays the single source of the number (T-70, T-147).
            let next = (infra_step_of(f.infra, &self.config) + 1).min(infra_steps_to_top());
            f.infra = infra_price_at_step(next, &self.config);
            let stockpile_after = self.held_at(center).unwrap().basic_total();
            self.log.push(
                self.clock,
                LogEvent::BuildApplied {
                    player: p as u32,
                    center: center_pid,
                    order,
                    cost: billed.kilotons(),
                    refined_paid: 0.0,
                    stockpile_after: stockpile_after.kilotons(),
                },
            );
            Some(billed)
        } else {
            None
        }
    }

    /// [`BuildOrder::Hull`]: task the hull, price the order, take the bill and
    /// dispatch what was built (T-06 split it out of [`Self::apply_build_with`];
    /// no behavior change).
    fn apply_hull_order(
        &mut self,
        p: usize,
        center: Entity,
        center_pos: Vec3,
        ordered: (HullType, Class),
        candidates: &[Candidate],
    ) -> Option<Price> {
        let (hull_type, class) = ordered;
        let center_pid = *self.world.planet_id.get(center).unwrap();
        let order = BuildOrder::Hull { hull_type, class };
        if !self.roster_permits(p, hull_type) {
            return None;
        }
        let doctrine = *self.world.doctrine.get(self.player_entity[p]).unwrap();
        // The job is chosen here, after the object exists — not in the
        // order, which is all a rival could read off the shipyard.
        let tasking = self.autopilots[p].assign_role(&doctrine, hull_type, class, candidates);
        let Some(Tasking { role, target }) = tasking else {
            return None; // nothing worth building this hull for right now
        };

        // **A Scout with no frontier is a hull that never exists, and
        // the minerals for it vanish** — design law #11, on the path
        // that was 96% of all production.
        //
        // `try_spend_total` runs below, *before* the role is dispatched,
        // and `launch_survey` spawns nothing when `choose_survey_target`
        // returns `None`. So the bank was debited, the yard held for
        // `build_time`, and no object came out: mass destroyed, not
        // converted. `assign_role` cannot catch this — the seam hands it
        // candidates, never the survey frontier (design law #15) — so it
        // belongs here, beside the roster gate, under the same contract
        // this arm already states: *a hull with no job worth doing is
        // declined.*
        //
        // The policy also declines it now (`ProductionContext::survey_frontier`),
        // which is where the 484,136 → 18,066 hull builds came from. This
        // is the guard that keeps the invariant true for any *other*
        // caller — a card, or a future autopilot.
        if role == Role::Scout && self.survey_frontier(p) == 0 {
            return None;
        }

        let (target, blockade_port) = match self.resolve_hull_target(p, center, role, target) {
            Ok(t) => t,
            Err(outcome) => return outcome,
        };

        // A Miner is produced together with the Freighter that hauls for
        // it (roles §5: the nearest center produces both), so the pair is
        // one economic act even though it is two objects.
        let paired_freighter = role == Role::Miner;
        // **The roster gate asks about the hull that will be built**
        // (T-98), which is now a function of the pair — so it is decided
        // below, once the target is known, and checked there.
        if paired_freighter && target.is_none() {
            return None;
        }

        let crew = self.order_crew(center, role, target, candidates);
        let target_entity = target.map(|t| self.planet_entity[t.0 as usize]);
        let (reused_miners, reused_freighter) = self.take_reserved_crew(p, role, target_entity, crew);
        // **Price the hull that was ordered, not the hull the role
        // implies.** R-O29 moved the hull choice into `BuildOrder`, but
        // this line kept reading it back off the role — which agreed
        // only because `role_hull_type` happened to invert
        // `assign_role`. It stops agreeing the moment Doctrine can pick
        // a heavier colonizer, and the failure would have been silent:
        // a General hull bought at a Medium hull's price.
        let mut cost = hull_cost(hull_type, &self.config) * (crew - reused_miners.len().min(crew)) as f64;
        // **Derived from the pair, not from the role** (T-98). Decided
        // once, here, and carried to both the price and the spawn — the
        // two must read the same hull or a General hull gets bought at a
        // Medium hull's price, which is the drift the comment above is
        // about.
        let hauler = match target_entity {
            Some(te) if paired_freighter => self.freighter_hull(p, center, te, crew),
            _ => role_hull_type(Role::Freighter),
        };
        if paired_freighter && !self.roster_permits(p, hauler) {
            return None;
        }
        if paired_freighter && reused_freighter.is_none() {
            cost += hull_cost(hauler, &self.config);
        }

        // **A picket does not claim the world it holds** (T-113).
        //
        // `targeted` means *a colonizer of ours is already flying
        // there*, and it is never cleared — so marking it for a picket
        // permanently deletes that world from this empire's own
        // candidate list. `assign_role` sends pickets to the
        // *highest-ranked* world, so at `picket_reserve = 128` the card
        // was burning its own 128 best targets. A picket denies rivals
        // (`picket_blocks` tests `holder != seat`); it must not deny
        // its owner.
        if let Some(t) = target {
            if role != Role::Picket && role != Role::Freighter {
                self.mark_targeted(p, t);
            }
        }
        // **The whole order occupies one yard, so it launches as one
        // unit** (T-68). The delay every hull in this order waits out is
        // the order's own `t_build`, which is also exactly how long the
        // caller holds the yard — one number, computed once, rather than
        // a per-ship time that could drift from the occupancy. Hulls
        // taken from Reserve are already built and leave at once.
        let launch_delay = self.build_time(center, cost);
        // Snapshot before the debit, so a dispatch that produces no
        // object can put the bank back *exactly* (T-118).
        // `try_spend_total` removes proportionally across the three
        // colors, so a flat refund would change the mix — and the mix
        // is the mineral economy's binding constraint (§6.19c).
        // Nothing else touches this bank between here and the dispatch.
        let bank_before = *self.held_at(center).unwrap();
        // **What the order is paid in** — each Design's bill, for the
        // hulls actually bought (R-TECH, the author's ruling: a card's
        // cost in supers is what its Design writes do to production).
        let bought = (crew - reused_miners.len().min(crew)) as f64;
        let new_hauler = (paired_freighter && reused_freighter.is_none())
            .then(|| (hauler, Standing::of(&doctrine).design_for(Role::Freighter).1));
        let refined = self.order_bill(p, center, ordered, bought, new_hauler, cost);
        let Some(build_mix) = self.take_order(p, center, cost, &refined, Some((hull_type, class))) else {
            // Put anything taken from Reserve back, or the hulls vanish
            // on a build that never happened.
            for e in reused_miners {
                self.reserve_miners[p].push(e);
            }
            if let Some(e) = reused_freighter {
                self.reserve_freighters[p].push(e);
            }
            return None;
        };
        let plan = HullPlan {
            role,
            target,
            crew,
            reused_miners,
            reused_freighter,
            paired_freighter,
            hauler,
            blockade_port,
            launch_delay,
            bank_before,
        };
        self.dispatch_hulls(
            p,
            center,
            center_pos,
            &doctrine,
            BuiltHull { hull: hull_type, class, mix: build_mix },
            plan,
        );
        let stockpile_after = self.held_at(center).unwrap().basic_total();
        self.log.push(
            self.clock,
            LogEvent::BuildApplied {
                player: p as u32,
                center: center_pid,
                order,
                cost: cost.kilotons(),
                refined_paid: build_mix.red + build_mix.green + build_mix.blue + build_mix.apex,
                stockpile_after: stockpile_after.kilotons(),
            },
        );
        Some(cost)
    }

    /// Where a finished hull of `role` goes before it is paid for: a rival
    /// port for a blockader, the best backlog for a hauler, else the
    /// autopilot's `target`. Returns the target and the blockaded port, or
    /// `Err` with the order's outcome when it ends here — declined, or served
    /// by a hauler from Reserve (T-06, out of [`Self::apply_hull_order`]).
    fn resolve_hull_target(
        &mut self,
        p: usize,
        center: Entity,
        role: Role,
        target: Option<PlanetId>,
    ) -> Result<(Option<PlanetId>, Option<Entity>), Option<Price>> {
        // **A blockading picket goes to a rival port** (T-123), chosen
        // here, before the bill, so a hull with nowhere to go is never
        // paid for (T-125: `assign_role` hands a blockader no world).
        let blockade_port =
            if role == Role::Picket && self.blockade_doctrine(p) { self.blockade_target(p) } else { None };
        if role == Role::Picket && target.is_none() && blockade_port.is_none() {
            return Err(None);
        }
        let target = blockade_port.map(|e| *self.world.planet_id.get(e).unwrap()).or(target);
        // **A hauler goes to the rock whose backlog is worth most**
        // (T-147), chosen before the bill, so a hauler with no backlog
        // to serve is never paid for.
        let target = if role == Role::Freighter {
            let rock = self.shipping[p].best.map(|i| Entity(self.shipping[p].backlog[i].0)).ok_or(None)?;
            // One in Reserve goes first: it is already paid for.
            let at = *self.world.position.get(rock).unwrap();
            if let Some(e) = self.take_nearest_reserve(p, false, at) {
                let hold = self.world.hull_type.get(e).copied().unwrap_or(HullType::MediumSystems);
                self.retask_freighter(e, p, center, rock);
                self.ship_backlog(p, rock, hold.cargo_capacity(&self.config).kilotons());
                return Err(Some(Price::ZERO));
            }
            self.world.planet_id.get(rock).copied()
        } else {
            target
        };
        Ok((target, blockade_port))
    }

    /// How many miners an order of `role` crews: one, except a Miner's, which
    /// reads the target's crew (T-06, out of [`Self::apply_hull_order`]).
    fn order_crew(&self, center: Entity, role: Role, target: Option<PlanetId>, candidates: &[Candidate]) -> usize {
        // Recycling is checked *before* pricing, because a hull taken
        // from Reserve is not bought: the pair's cost is only the halves
        // that still have to be built. A center that could not afford a
        // new pair can therefore still open an outpost with idle hulls,
        // which is the whole point — 39% of outpost-years were being
        // spent on exhausted rocks.
        // **The crew is the target's, not the doctrine's** (T-72). Read
        // from the candidate list so it is bit-identical to what
        // `mining_pair_cost` quoted; falling back to the deposit only if
        // the target is not among the candidates.
        if role == Role::Miner {
            match target.map(|t| self.planet_entity[t.0 as usize]) {
                Some(te) => candidates
                    .iter()
                    .find(|c| self.planet_entity[c.view.id.0 as usize] == te)
                    .map_or_else(|| self.mining_crew_for(center, te), |c| c.mining_crew),
                None => 1,
            }
        } else {
            1
        }
    }

    /// Hulls taken from Reserve for a mining order — one per crew slot and one
    /// hauler, nearest first — when recycling is on (T-06, out of
    /// [`Self::apply_hull_order`]).
    fn take_reserved_crew(
        &mut self,
        p: usize,
        role: Role,
        target_entity: Option<Entity>,
        crew: usize,
    ) -> (Vec<Entity>, Option<Entity>) {
        match (self.config.recycle_mining_pairs, role, target_entity) {
            (true, Role::Miner, Some(te)) => {
                let at = *self.world.position.get(te).unwrap();
                // One reserved hull per crew slot, nearest first.
                let mut taken = Vec::new();
                while taken.len() < crew {
                    match self.take_nearest_reserve(p, true, at) {
                        Some(e) => taken.push(e),
                        None => break,
                    }
                }
                (taken, self.take_nearest_reserve(p, false, at))
            }
            _ => (Vec::new(), None),
        }
    }

    /// **What an order is paid in** — each Design's bill for the hulls
    /// actually bought, or the roster's twins where the yard can pay them for
    /// the whole order (T-06, out of [`Self::apply_hull_order`]).
    fn order_bill(
        &self,
        p: usize,
        center: Entity,
        ordered: (HullType, Class),
        bought: f64,
        new_hauler: Option<(HullType, Class)>,
        cost: Price,
    ) -> [Price; 4] {
        let (hull_type, class) = ordered;
        let roster = self.world.roster.get(self.player_entity[p]);
        let owed_with = |bill_of: &dyn Fn(HullType, Class) -> DesignBill| {
            let (mut owed, _) = bill_of(hull_type, class).split(hull_cost(hull_type, &self.config) * bought);
            if let Some((hauler, fclass)) = new_hauler {
                let (more, _) = bill_of(hauler, fclass).split(hull_cost(hauler, &self.config));
                for i in 0..4 {
                    owed[i] += more[i];
                }
            }
            owed
        };
        let own = owed_with(&|h, c| roster.map_or(DesignBill::BASICS, |r| r.bill_for(h, c)));
        // **The twins, where the yard can pay them for the whole order.**
        match roster.and_then(|r| r.twin()) {
            Some(twin) => {
                let twins = owed_with(&|_, _| twin);
                let owed = twins.iter().fold(Price::ZERO, |a, &b| a + b);
                if self.payable(center, &twins, (cost - owed).max(Price::ZERO)) {
                    twins
                } else {
                    own
                }
            }
            None => own,
        }
    }

    /// Sends what an order built, or took from Reserve, on its way (T-06, out
    /// of [`Self::apply_hull_order`]).
    fn dispatch_hulls(
        &mut self,
        p: usize,
        center: Entity,
        center_pos: Vec3,
        doctrine: &Doctrine,
        built: BuiltHull,
        plan: HullPlan,
    ) {
        let HullPlan {
            role,
            target,
            crew,
            reused_miners,
            reused_freighter,
            paired_freighter,
            hauler,
            blockade_port,
            launch_delay,
            bank_before,
        } = plan;
        let hull_type = built.hull;
        match (role, target) {
            (Role::Scout, _) => {
                // Under `PersistentSectors` (R-AC3), a paid-for replenishment
                // Scout inherits an outward heading from home through the
                // center that built it, instead of always pooling globally.
                // `normalized()` returns `ZERO` for a center at home itself,
                // which degrades to global pool for that one craft — the
                // correct degenerate case, not a special case to add.
                let heading = match doctrine.survey_strategy {
                    SurveyStrategy::PersistentSectors => {
                        let home = self.world.player_info.get(self.player_entity[p]).unwrap().home;
                        let home_pos = *self.world.position.get(home).unwrap();
                        center_pos.sub(home_pos).normalized()
                    }
                    SurveyStrategy::GlobalPool | SurveyStrategy::OpeningSectors => Vec3::ZERO,
                };
                // **Refund a survey craft that never launched**
                // (T-118). The bank was debited above, before the
                // object exists; `launch_survey` spawns nothing when
                // `choose_survey_target` finds nowhere to go, and the
                // minerals used to simply vanish. R-O86 removed most of
                // this path by refusing to *order* a scout with an
                // empty frontier — the residue is the frontier going
                // empty between the order and the dispatch, which the
                // mass ledger found as 8 hulls' worth of ore in a
                // 200-year bed.
                if !self.launch_survey(p, center_pos, heading, 0, launch_delay, built) {
                    *self.held_at_mut(center).unwrap() = bank_before;
                }
            }
            (Role::Sentry, _) => {
                self.spawn_sentry(p, built, center, launch_delay);
            }
            (Role::Freighter, Some(t)) => {
                let te = self.planet_entity[t.0 as usize];
                self.spawn_freighter(p, center, center_pos, te, hull_type, launch_delay);
                self.ship_backlog(p, te, hull_type.cargo_capacity(&self.config).kilotons());
            }
            (r, Some(t)) => {
                let te = self.planet_entity[t.0 as usize];
                if let Some(port) = blockade_port {
                    self.bind(p as u32, port.0);
                }
                // A crew, not an operator (T-57). Reserved hulls first —
                // they are already paid for — then newly built ones.
                let mut reused = reused_miners.into_iter();
                for _ in 0..crew {
                    match reused.next() {
                        Some(e) => self.retask_miner(e, p, center, te),
                        None => self.spawn_courier(p, r, built, center, te, launch_delay),
                    }
                }
                if paired_freighter {
                    match reused_freighter {
                        Some(e) => self.retask_freighter(e, p, center, te),
                        None => self.spawn_freighter(p, center, center_pos, te, hauler, launch_delay),
                    }
                }
            }
            (_, None) => {}
        }
    }

    /// **Withdraw an order's price from a center's holding** — `refined` in the
    /// synthesized materials it names, the rest of `price` in basics — and
    /// hand back what was taken, or `None` and take nothing.
    ///
    /// A center short of a refined material it owes synthesizes it first when
    /// it can ([`Self::synthesize_for`]); what it still cannot pay is recorded
    /// as its **refined need**, which freight and the Exchange read, and the
    /// build is declined. An order with no refined part is exactly the
    /// basics-only withdrawal every build has always made.
    fn take_order(
        &mut self,
        p: usize,
        center: Entity,
        price: Price,
        refined: &[Price; 4],
        design: Option<(HullType, Class)>,
    ) -> Option<Minerals> {
        let owed = refined.iter().fold(Price::ZERO, |a, &b| a + b);
        // **Another order draws only on what the standing order leaves**
        // (§10.4). The standing order itself pays from the whole holding.
        let another = self.standing.get(&center.0).is_some_and(|o| design.is_none() || o.design != design);
        if another {
            let mut avail = self.available_at(center);
            let short = Material::REFINED.iter().enumerate().any(|(i, &m)| avail.get(m) + 1e-9 < refined[i].kilotons());
            if short {
                return None;
            }
            let mut taken = avail.try_take_total((price - owed).max(Price::ZERO))?;
            let stock = self.held_at_mut(center).unwrap();
            stock.add_basic(Basic::Cyan, -taken.cyan);
            stock.add_basic(Basic::Magenta, -taken.magenta);
            stock.add_basic(Basic::Yellow, -taken.yellow);
            for (i, &m) in Material::REFINED.iter().enumerate() {
                let q = refined[i].kilotons();
                stock.add(m, -q);
                taken.add(m, q);
            }
            return Some(taken);
        }
        if owed <= Price::ZERO {
            return self.held_at_mut(center).unwrap().try_take_total(price);
        }
        let basic_part = (price - owed).max(Price::ZERO);
        self.synthesize_for(p, center, refined, basic_part);
        let bank = *self.held_at(center).unwrap();
        let short = Material::REFINED.iter().enumerate().any(|(i, &m)| bank.get(m) + 1e-9 < refined[i].kilotons());
        if short || bank.basic_total() + Price::new(1e-9) < basic_part {
            self.standing.insert(center.0, StandingOrder { design, refined: *refined, basic: basic_part });
            return None;
        }
        let stock = self.held_at_mut(center).unwrap();
        let mut taken = stock.try_take_total(basic_part)?;
        for (i, &m) in Material::REFINED.iter().enumerate() {
            let q = refined[i].kilotons().min(stock.get(m));
            stock.add(m, -q);
            taken.add(m, q);
        }
        self.standing.remove(&center.0);
        Some(taken)
    }

    /// **Synthesize at `center` what an order owes in refined materials and
    /// the holding lacks** (galaxy §4.2 and §4.5, the author's ruling on apex).
    ///
    /// ```text
    /// super s   ← its two recipe basics, half each:   made = Y_super · used
    /// apex      ← Red, Green and Blue, a third each:  made = Y_apex  · used
    /// slag      = used − made, left at the center (R-O59)
    /// ```
    ///
    /// Only at a center whose population reads **Band IV** (§5.2, technology
    /// §3.2). All or nothing: the plan runs only if every precursor is on hand
    /// and the basics left afterwards still pay `basic_reserve`, the order's
    /// basic part — a partial run would turn basics into slag and leave the
    /// order unpayable. Apex draws on supers synthesized in the same plan.
    ///
    /// There is no supply chain here: a center synthesizes from its own
    /// holding, so a homeworld rich in its two native precursors makes its
    /// native super unaided, and a super whose precursors lie elsewhere needs
    /// them hauled in first (§4.5, R-M5).
    fn synthesize_for(&mut self, p: usize, center: Entity, owed: &[Price; 4], basic_reserve: Price) {
        if let Some(plan) = self.synthesis_plan(center, owed, basic_reserve) {
            self.run_synthesis(p, center, plan);
        }
    }

    /// Carry out a synthesis plan at `center`: draw the basics, make the
    /// supers and apex, leave the yield's loss as slag, and log each material.
    fn run_synthesis(&mut self, p: usize, center: Entity, plan: SynthesisPlan) {
        let ys = self.config.super_yield;
        let center_pid = *self.world.planet_id.get(center).unwrap();
        let mut slag = 0.0;
        let stock = self.held_at_mut(center).unwrap();
        for (i, &c) in Basic::ALL.iter().enumerate() {
            stock.add_basic(c, -plan.basic_draw[i]);
        }
        let mut made_log = Vec::new();
        for (i, s) in Super::ALL.iter().enumerate() {
            if plan.super_make[i] > 0.0 {
                let m = Material::of_super(*s);
                stock.add(m, plan.super_make[i]);
                let spent = plan.super_make[i] / ys;
                slag += spent - plan.super_make[i];
                made_log.push((m, plan.super_make[i], spent));
            }
        }
        if plan.apex_make > 0.0 {
            for s in Super::ALL {
                stock.add(Material::of_super(s), -plan.apex_draw);
            }
            stock.add(Material::Apex, plan.apex_make);
            slag += 3.0 * plan.apex_draw - plan.apex_make;
            made_log.push((Material::Apex, plan.apex_make, 3.0 * plan.apex_draw));
        }
        let standing = *self.world.slag.get(center).unwrap_or(&Kilotons::ZERO);
        self.world.slag.insert(center, standing + Kilotons::new(slag));
        for (material, made, used) in made_log {
            self.log
                .push(self.clock, LogEvent::Synthesized { player: p as u32, center: center_pid, material, made, used });
        }
    }

    /// **A forge forges** (galaxy §4.5, the author's ruling: once a center
    /// clears population `Band IV`, its primary purpose is to forge supers and
    /// apex). At each economy tick, after its yard has decided, on what the
    /// yard left:
    ///
    /// ```text
    /// m        = min_c basic_c                 the balanced part of its basics
    /// super s += Y_super · m                   each super takes m/2 of each recipe basic
    /// super s += Y_super · 2 · min(rest_a, rest_b)   the one recipe pair left over
    /// apex    += Y_apex · 3 · min_s super_s    from the balanced part of its supers
    /// ```
    ///
    /// What is left is one basic, waiting on the colors that would pair it —
    /// the forge's bid ([`Self::color_deficit`]). Its survival comes first:
    /// basics for the sentries its Doctrine wants and for the rounds its
    /// sentries lack ([`Self::survival_reserve`]) are kept back in proportion.
    /// Supers its empire's centers wait on, and supers it has sold and not yet
    /// delivered, are kept back from apex.
    fn forge(&mut self, p: usize, center: Entity) {
        self.note_forge(p, center);
        if !self.is_forge(center) {
            return;
        }
        if let Some(plan) = self.forge_plan(p, center) {
            self.run_synthesis(p, center, plan);
        }
        self.supply_from_forge(p, center);
    }

    /// What [`Self::forge`] would make, without making it. `None` when it
    /// would make nothing.
    fn forge_plan(&self, p: usize, center: Entity) -> Option<SynthesisPlan> {
        let (ys, ya) = (self.config.super_yield, self.config.apex_yield);
        if ys <= 0.0 || ya <= 0.0 {
            return None;
        }
        let free = self.free_of_order(center);
        let total = free.basic_total().kilotons();
        let kept = if total > 0.0 { (self.survival_reserve(center).kilotons() / total).min(1.0) } else { 0.0 };
        let mut rest: [f64; 3] = core::array::from_fn(|i| free.get_basic(Basic::ALL[i]) * (1.0 - kept));
        let m = rest.iter().copied().fold(f64::INFINITY, f64::min).max(0.0);
        let mut basic_draw = [m; 3];
        let mut super_make = [ys * m; 3];
        for r in rest.iter_mut() {
            *r -= m;
        }
        for (i, s) in Super::ALL.iter().enumerate() {
            let (a, b) = s.recipe();
            let q = rest[a as usize].min(rest[b as usize]);
            if q > 0.0 {
                super_make[i] += ys * 2.0 * q;
                basic_draw[a as usize] += q;
                basic_draw[b as usize] += q;
                rest[a as usize] -= q;
                rest[b as usize] -= q;
            }
        }
        let keep = self.supers_kept(p, center);
        let apex_draw = (0..3)
            .map(|i| free.get(Material::of_super(Super::ALL[i])) + super_make[i] - keep[i])
            .fold(f64::INFINITY, f64::min)
            .max(0.0);
        let apex_make = ya * 3.0 * apex_draw;
        if apex_make <= 0.0 && super_make.iter().all(|&x| x <= 0.0) {
            return None;
        }
        Some(SynthesisPlan { basic_draw, super_make, apex_make, apex_draw })
    }

    /// **Supers a forge keeps out of apex**, kt per super: what its empire's
    /// centers wait on (§10.4: an empire sells only what none of its centers
    /// waits on, and a forge supplies its own empire first), and what this
    /// forge has sold on the Exchange and not yet delivered.
    fn supers_kept(&self, p: usize, center: Entity) -> [f64; 3] {
        let mut keep = [0.0f64; 3];
        if !self.standing.is_empty() {
            for &e in &self.owned_planets[p] {
                let short = self.refined_short(e);
                for (i, k) in keep.iter_mut().enumerate() {
                    *k += short[i].kilotons();
                }
            }
        }
        for c in self.exchange.contracts.values() {
            if c.seller.0 as usize == p && c.seller_center == center {
                if let Some(i) = Material::REFINED.iter().take(3).position(|&m| m == c.color) {
                    keep[i] += c.qty;
                }
            }
        }
        keep
    }

    /// **What a center defends** (T-139): everything it holds, every tier on
    /// the mass scale, and its population. Sentries are bought in proportion.
    fn defended_at(&self, center: Entity) -> Kilotons {
        self.held_at(center).map_or(Kilotons::ZERO, |h| h.total().on_scale::<units::Mass>())
            + self.world.population.get(center).copied().unwrap_or(Kilotons::ZERO)
    }

    /// **What [`Self::synthesize_for`] would do**, without doing it: `None` at
    /// a center below population Band IV, with nothing to make, or where the
    /// precursors or the basic reserve fall short.
    fn synthesis_plan(&self, center: Entity, owed: &[Price; 4], basic_reserve: Price) -> Option<SynthesisPlan> {
        let bank = *self.held_at(center)?;
        self.synthesis_plan_on(center, &bank, owed, basic_reserve)
    }

    /// [`Self::synthesis_plan`] against `bank` — the whole holding, or the part
    /// of it a sale may draw on.
    fn synthesis_plan_on(
        &self,
        center: Entity,
        bank: &Minerals,
        owed: &[Price; 4],
        basic_reserve: Price,
    ) -> Option<SynthesisPlan> {
        if !self.is_forge(center) {
            return None;
        }
        let plan = self.precursor_draw(bank, owed)?;
        let used: f64 = plan.basic_draw.iter().sum();
        let feasible = Basic::ALL.iter().enumerate().all(|(i, &c)| bank.get_basic(c) + 1e-12 >= plan.basic_draw[i])
            && bank.basic_total() - Price::new(used) + Price::new(1e-9) >= basic_reserve;
        feasible.then_some(plan)
    }

    /// **What synthesizing `owed` out of `bank` would draw and make**, before
    /// asking whether the bank can afford it: apex first, as a draw on the
    /// three supers, then each super from its recipe. `None` when nothing is
    /// to be made.
    fn precursor_draw(&self, bank: &Minerals, owed: &[Price; 4]) -> Option<SynthesisPlan> {
        let (ys, ya) = (self.config.super_yield, self.config.apex_yield);
        if ys <= 0.0 || ya <= 0.0 {
            return None;
        }
        let apex_make = (owed[3].kilotons() - bank.apex).max(0.0);
        let apex_draw = apex_make / ya / 3.0;
        let mut super_make = [0.0f64; 3];
        let mut basic_draw = [0.0f64; 3];
        for (i, s) in Super::ALL.iter().enumerate() {
            let m = Material::of_super(*s);
            super_make[i] = (owed[i].kilotons() + apex_draw - bank.get(m)).max(0.0);
            let (a, b) = s.recipe();
            let half = super_make[i] / ys / 2.0;
            basic_draw[a as usize] += half;
            basic_draw[b as usize] += half;
        }
        if apex_make <= 0.0 && super_make.iter().all(|&x| x <= 0.0) {
            return None;
        }
        Some(SynthesisPlan { basic_draw, super_make, apex_make, apex_draw })
    }

    /// **The part of a center's holding that is not reserved** (priced
    /// production, `Hyades_matching.md` §10.4).
    ///
    /// A standing order reserves what it owes: the refined material it needs,
    /// up to what is held; at a forge, the precursors it would draw to make the
    /// rest; and its basic share, taken from the remaining basics in
    /// proportion. Read in the dual: those kilotonnes are priced at the
    /// standing order's value, and every order the policy ranked below it is
    /// worth less per kilotonne, so none can buy them. Every use of the holding
    /// other than paying the standing order itself — another build, a whole Band, an
    /// ask on the Exchange, an offer to a hauler — draws on this. With no
    /// standing order it is the holding itself, exactly.
    fn available_at(&self, center: Entity) -> Minerals {
        let mut avail = self.free_of_order(center);
        // **A forge's basics are its synthesis's** (galaxy §4.5, the author's
        // ruling): no other build, whole Band, ask or hauler draws on them. Its own
        // survival does — a sentry pays from the whole holding, and rounds
        // are made from [`Self::free_of_order`].
        if self.is_forge(center) {
            for c in Basic::ALL {
                avail.add_basic(c, -avail.get_basic(c));
            }
        }
        avail
    }

    /// [`Self::available_at`] before a forge keeps its basics back: the
    /// holding less what its standing order reserves.
    pub(super) fn free_of_order(&self, center: Entity) -> Minerals {
        let bank = self.held_at(center).copied().unwrap_or_default();
        if self.standing.is_empty() {
            return bank;
        }
        let Some(order) = self.standing.get(&center.0).copied() else {
            return bank;
        };
        let mut avail = bank;
        for (i, &m) in Material::REFINED.iter().enumerate() {
            avail.add(m, -order.refined[i].kilotons().min(bank.get(m)).max(0.0));
        }
        let pre = if self.is_forge(center) {
            self.precursor_draw(&bank, &order.refined).map_or([0.0; 3], |plan| plan.basic_draw)
        } else {
            [0.0; 3]
        };
        let rest: [f64; 3] = core::array::from_fn(|i| (bank.get_basic(Basic::ALL[i]) - pre[i]).max(0.0));
        let rest_total: f64 = rest.iter().sum();
        for (i, &c) in Basic::ALL.iter().enumerate() {
            let share = if rest_total > 0.0 { order.basic.kilotons() * rest[i] / rest_total } else { 0.0 };
            let reserve = (pre[i] + share).min(bank.get_basic(c));
            avail.add_basic(c, -reserve);
        }
        avail
    }

    /// **What the yard at `center` would be charged for a hull of this Design**,
    /// as the production context quotes it: its price, or [`UNPAYABLE`] when
    /// the Design owes a refined material the center neither holds nor can
    /// synthesize now. A Design paid in basics is quoted at its price exactly,
    /// so a card-free decision is unchanged; one the yard cannot pay is not
    /// chosen, and the yard builds something it can while freight and the
    /// Exchange bring what is missing.
    fn quote(&self, p: usize, center: Entity, hull: HullType, class: Class, price: Price) -> Price {
        let bill = self.bill_at(p, center, hull, class, price);
        let (refined, basic) = bill.split(price);
        if bill.is_basics() || self.payable(center, &refined, basic) {
            price
        } else {
            UNPAYABLE
        }
    }

    /// Can `center` pay `refined` now — from what it holds, or by forging it
    /// with `basic` kept back?
    fn payable(&self, center: Entity, refined: &[Price; 4], basic: Price) -> bool {
        let Some(bank) = self.held_at(center) else { return false };
        let held = Material::REFINED.iter().enumerate().all(|(i, &m)| bank.get(m) + 1e-9 >= refined[i].kilotons());
        held || self.synthesis_plan(center, refined, basic).is_some()
    }

    /// **The bill the yard at `center` pays for this Design**: its twin's
    /// (`Roster::twin`) where the empire has twins and the center can pay the
    /// twin's refined part now, the Design's own bill otherwise.
    fn bill_at(&self, p: usize, center: Entity, hull: HullType, class: Class, price: Price) -> DesignBill {
        let Some(roster) = self.world.roster.get(self.player_entity[p]) else { return DesignBill::BASICS };
        if let Some(twin) = roster.twin() {
            let (refined, basic) = twin.split(price);
            if self.payable(center, &refined, basic) {
                return twin;
            }
        }
        roster.bill_for(hull, class)
    }

    /// **What a twin wants that the yard could not pay** — the refined part of
    /// the twin of the hull Design this center last chose, recorded as its
    /// standing order so freight and the Exchange bring it, while the yard
    /// builds on the Design's own bill meanwhile. The want outlives decisions
    /// that choose no hull: a yard that builds hulls prefers its twin until it
    /// can pay one. Nothing when the empire has no twins, the twin is payable
    /// now, or another order already stands.
    fn want_twin(&mut self, p: usize, center: Entity, doctrine: &Doctrine, order: BuildOrder) {
        let Some(twin) = self.world.roster.get(self.player_entity[p]).and_then(|r| r.twin()) else { return };
        if let BuildOrder::Hull { hull_type, class } = order {
            self.twin_design.insert(center.0, (hull_type, class));
        }
        let Some(&(hull_type, class)) = self.twin_design.get(&center.0) else { return };
        if self.standing.contains_key(&center.0) {
            return;
        }
        let price = self.design_price(doctrine, hull_type, class);
        if self.bill_at(p, center, hull_type, class, price) == twin {
            return;
        }
        let (refined, _) = twin.split(price);
        self.standing.insert(center.0, StandingOrder { design: Some((hull_type, class)), refined, basic: Price::ZERO });
    }

    /// May player `p` build `hull`? Always yes while `enforce_roster` is off —
    /// see that field for why it is off. Kept as one predicate so turning
    /// enforcement on is a config change rather than a code change.
    fn roster_permits(&self, p: usize, hull: HullType) -> bool {
        if !self.config.enforce_roster {
            return true;
        }
        self.world.roster.get(self.player_entity[p]).map(|r| r.has_hull(hull)).unwrap_or(false)
    }

    /// What a mining pair costs player `p` this cycle: the halves that are not
    /// already sitting in Reserve. Equals the full price whenever recycling is
    /// off, which is what keeps the flag a clean A/B.
    /// **How many miners to put on this body — the crew that meets the buyer's
    /// unmet demand, and no more** (`Hyades_industry.md` §4.5, T-87).
    ///
    /// **Crew is not a parameter.** It was `miners_per_outpost` (T-57, a flat
    /// hull count) and then `miner_vein_fraction` (T-72, a share of the rock),
    /// and both were policies someone had to tune against an objective that
    /// could not price them. The measured verdict on the second was monotone in
    /// the wrong direction — every crew size scored worse than the one below,
    /// on both seeds and both objectives (§6.15) — and the reason is now the
    /// model rather than a footnote: **ore nobody can spend is a cost.** A crew
    /// sized without reference to demand buys hulls, freight and entity count
    /// to bring forward a resource the empire is not short of.
    ///
    /// So the crew *falls out* of demand. There is no knob.
    ///
    /// **Demand**, in kilotons per year, is what the founding center can
    /// actually consume and currently cannot get:
    ///
    /// ```text
    /// D = fabrication_rate(center) · mineral_pressure(center)
    /// ```
    ///
    /// Both terms already exist and both already run on this decision path.
    /// `fabrication_rate` is the rate the yard turns minerals into mass — the
    /// only sink that consumes ore — and `mineral_pressure` is `1.0` when the
    /// center is broke for its next whole Band and `0.0` when it is comfortable. A
    /// center with a full bank has no unmet demand and opens a mine with one
    /// hull; a starved one crews to its throughput.
    ///
    /// **Supply** is §4.3's law read forwards, so the crew is that law inverted:
    ///
    /// ```text
    /// supply(n) = ε · S · (n/N)^β / T          kt/yr, T = mining_tick_years
    /// n*        = N · (D · T / (ε · S))^(1/β)   clamped to [1, N]
    /// ```
    ///
    /// The sign this produces is the interesting part and it is the opposite of
    /// both retired policies: **a richer rock wants a smaller crew**, because it
    /// meets the same demand with fewer hands. Deposit mass grows as `N^{3/2}`
    /// while the demand target does not grow at all, so `n*` *falls* as the body
    /// gets richer. Under a flat fraction it rose. That inversion is why this is
    /// a model change and not a retuning.
    ///
    /// **R-IND20: demand is read at the founding center, not empire-wide.** An
    /// outpost feeds the whole empire through freight, so the correct demand is
    /// the empire's unmet total; that is an `O(planets)` scan on a decision path
    /// (`AGENTS.md` §4) and would need the `holdings_centroid` memo treatment.
    /// The center that pays for the pair is the defensible local proxy, and the
    /// difference is what R-IND20 is for.
    fn mining_crew_for(&self, center: Entity, planet: Entity) -> usize {
        let stock = self.world.density.get(planet).map(|d| d.total_mass()).unwrap_or(Kilotons::ZERO);
        let ore = stock.kilotons();
        if ore <= 0.0 {
            return 1;
        }
        let demand = self.fabrication_rate(center) * self.mineral_pressure_of(center);
        if demand <= 0.0 {
            return 1;
        }
        let n_veins = veins(stock, &self.config);
        // What one full crew would lift per year, against what is wanted per
        // year. Both sides are kt/yr, which is the check that this is a rate
        // comparison and not two magnitudes that happen to be `f64`.
        let full_crew_rate = self.config.outpost_mining_fraction * ore / self.config.mining_tick_years.max(1e-12);
        let share = (demand / full_crew_rate.max(1e-12)).clamp(0.0, 1.0);
        let beta = self.config.crowding_beta.max(1e-6);
        let want = n_veins * transcendental::pow_fast(share, 1.0 / beta);
        (want.round().clamp(1.0, n_veins.min(MAX_VEINS)) as usize).max(1)
    }

    /// **Which hull hauls for this mining pair** (T-98) — derived from what the
    /// rock yields and what the destination can absorb, not read off the role.
    ///
    /// ~~`role_hull_type(Role::Freighter) => MediumSystems`~~, whose doc comment
    /// read *"spec: MSV/GSV, picking the cheaper."* That rule was correct under
    /// the pre-R-O58 ladder, where fragmenting genuinely was cheaper per unit
    /// hauled, and has been backwards since: cost per kilotonne hauled is
    /// **0.109** for a Medium against **0.032** for a General. It survived
    /// because the General hull's turnaround made it a bad idea anyway, and
    /// T-96 removed that (round trip 1.252 → 1.011).
    ///
    /// **The rule is throughput per mineral, which is design law #3's own
    /// quantity:**
    ///
    /// ```text
    /// flow  = min(supply_rate, demand_rate)        kt/yr, the binding side
    /// load  = min(capacity, flow · round_trip)     what the hold actually carries
    /// score = load / round_trip / hull_cost        kt delivered per year, per kt of hull
    /// ```
    ///
    /// and the two rates are the forecast the decision is keyed to:
    ///
    /// - **Supply** is this rock's yield into this player's pile — the deposit,
    ///   its crowding factor at the crew that is being built for it, and the
    ///   mining cadence. Exactly the expression `sys_mining_tick` runs, read
    ///   forward.
    /// - **Demand** is what the destination can turn into objects, which is its
    ///   fabrication throughput (`slips × berth_rate`). Minerals arriving faster
    ///   than a center can fabricate are minerals that sit in a bank.
    ///
    /// **`min` is the point.** A thin rock cannot fill a big hold however hungry
    /// the center, and a center at one berth cannot spend a rich rock however
    /// fast it yields — so the hull is sized to the *bottleneck*, and the
    /// decision says "small hull here, large hull there" rather than picking a
    /// global winner. Below the crossover `load` is `flow · round_trip` for every
    /// hull, the capacity term drops out, and the cheapest hull wins on cost
    /// alone; above it `load` saturates at `capacity` and the General hull's 3.4×
    /// mass efficiency takes over.
    ///
    /// **The round trip is solved, not assumed**, because it depends on the load
    /// and the load depends on the round trip. Two fixed-point passes from a full
    /// hold; it converges immediately because the laden leg is bounded and the
    /// empty leg does not move.
    ///
    /// **Cost, stated rather than discovered later.** This is `O(1)` in galaxy
    /// size — it reads one deposit, one center and one distance — but it is three
    /// hulls × two passes × two travel solves, so ~12 square roots per mining-pair
    /// build. Builds are orders of magnitude rarer than arrivals, which is the
    /// budget `AGENTS.md` §4 actually sets.
    ///
    /// **The demand term is this hauler's share** (T-99, the author's ruling of
    /// 2026-12-01: the option with the highest tree KPIs). A center served by
    /// ten haulers absorbs its fabrication rate once, not ten times, so a new
    /// hauler sizes for `fabrication_rate / (n + 1)`, where `n` is the haulers
    /// already bound for the center ([`Self::haulers_bound`]) and the `+ 1` is
    /// the one being built. The supply term is exactly this rock's yield to
    /// this player. Measured against the ceiling: composite +3.44% ± 0.57,
    /// 8/8 seeds, with General haulers 6.1x fewer, hauler spend −58% and
    /// freight delivered +1.9% ± 1.2 (appendix §D.69).
    fn freighter_hull(&self, p: usize, center: Entity, outpost: Entity, crew: usize) -> HullType {
        // Supply: the rock's yield per year, as `sys_mining_tick` computes it.
        let deposit = self.world.density.get(outpost).map(|d| d.total_mass()).unwrap_or(Kilotons::ZERO);
        let work = crowding_factor(crew.max(1) as f64, deposit, &self.config);
        let per_tick = deposit.kilotons() * (self.config.outpost_mining_fraction * work).min(1.0);
        let supply = per_tick / self.config.mining_tick_years.max(1e-12);
        // Demand: this hauler's share of what the destination can fabricate
        // per year.
        let bound = self.haulers_bound.get(&center.0).copied().unwrap_or(0);
        let demand = self.fabrication_rate(center) / f64::from(bound + 1);
        let flow = supply.min(demand).max(0.0);

        let (Some(&a), Some(&b)) = (self.world.position.get(center), self.world.position.get(outpost)) else {
            return HullType::MediumSystems;
        };
        let d = a.distance(b);

        // **Liquidity, which is design law #3's own counterweight** —
        // *indivisibility as a liability*, and the half a steady-state
        // throughput rule cannot see. The score below is a *rate*: it says what a
        // hull returns per mineral once it is flying, and says nothing about the
        // years spent saving for it. A General hauler returns 2.86x a Medium's
        // and costs **12x**, so a center whose bank is thin buys one big hull
        // instead of twelve cheap ones and stops expanding while it saves.
        //
        // Measured without this term: **+60.2% work-years and −9.3%
        // colony-years, 1/4 seeds**, and `all_fair_counts_run_and_expand`
        // founding nothing in forty years. The development gain was real and it
        // was being paid for out of the expansion loop.
        //
        // So the candidate set is what this center could pay for **now**,
        // alongside the crew it is buying. No new constant: the budget is the
        // bank, which is the constraint the decision already lives under. Early,
        // banks are thin and the cheap hull wins because it is the only one
        // there; late, the forecast decides on merit. The cheapest hull is never
        // filtered out, so the choice is total.
        let bank = self.held_at(center).map(|b| b.basic_total()).unwrap_or(Price::ZERO);
        let budget = (bank - role_cost(Role::Miner, &self.config) * crew as f64).max(Price::ZERO);

        let mut best: Option<(HullType, f64, f64)> = None;
        for hull in [HullType::LimitedSystems, HullType::MediumSystems, HullType::GeneralSystems] {
            if !self.roster_permits(p, hull) {
                continue;
            }
            let cap = hull.cargo_capacity(&self.config).kilotons();
            let cost = hull_cost(hull, &self.config).kilotons();
            if cap <= 0.0 || cost <= 0.0 {
                continue;
            }
            // **A total, not a per-color, reading.** The real payment still goes
            // through the per-color conjunction — this is a forecast input and
            // reconstructing a conjunction from a total is the mistake §6.19c
            // records (44.7% "outbid" against a true 0.9%). Here it only has to
            // rank, and it is deliberately permissive: quoting a hull the center
            // then cannot pay for costs a declined build, not a wrong one.
            if best.is_some() && hull_cost(hull, &self.config) > budget {
                continue;
            }
            let empty = math::ship_travel_years(d, G * self.thrust_to_mass(hull, Kilotons::ZERO));
            // Seed with a full hold, then re-solve once against the load that
            // implies. The laden leg is monotone in the load, so one pass is
            // enough to land inside a percent of the fixed point.
            let mut load = cap;
            let mut round = f64::INFINITY;
            for _ in 0..2 {
                let laden = math::ship_travel_years(d, G * self.thrust_to_mass(hull, Kilotons::new(load)));
                round = laden + empty;
                load = cap.min(flow * round);
            }
            if !round.is_finite() || round <= 0.0 {
                continue;
            }
            let score = load / round / cost;
            // Deterministic total order: score, then the cheaper hull, then
            // declaration order. Ties are real here — below the crossover every
            // hull carries `flow · round_trip` and only cost separates them.
            let better = match best {
                None => true,
                Some((_, bs, bc)) => score > bs + 1e-12 || ((score - bs).abs() <= 1e-12 && cost < bc),
            };
            if better {
                best = Some((hull, score, cost));
            }
        }
        best.map_or(HullType::MediumSystems, |(h, _, _)| h)
    }

    /// **Priced for the hull that will actually be built** (T-98). `pair` is the
    /// `(center, rock)` the freighter would serve; `None` prices the *floor* —
    /// the cheapest hauler that exists — which is what the skip-scan guard wants
    /// and what a quote for an unchosen rock has to be, since a floor that
    /// overestimates skips a build the center could afford.
    fn mining_pair_price(&self, p: usize, crew: usize, pair: Option<(Entity, Entity)>) -> Price {
        let full_miner = role_cost(Role::Miner, &self.config);
        let full_freighter = match pair {
            Some((center, outpost)) => hull_cost(self.freighter_hull(p, center, outpost, crew), &self.config),
            None => hull_cost(HullType::LimitedSystems, &self.config),
        };
        if !self.config.recycle_mining_pairs {
            return full_miner * crew as f64 + full_freighter;
        }
        // Only the hulls that still have to be *built* are priced; the rest come
        // out of Reserve. A crew of `n` can draw up to `n` reserved miners.
        let from_reserve = self.reserve_miners[p].len().min(crew);
        let miners = full_miner * (crew - from_reserve) as f64;
        let freighter = if self.reserve_freighters[p].is_empty() { full_freighter } else { Price::ZERO };
        miners + freighter
    }

    /// A hull whose mission ended puts itself in Reserve and joins its owner's
    /// pool (`Hyades_vehicle_roles.md` §4.6). It keeps its position — Reserve is
    /// a standing state, not a recall — so the flight it will eventually make is
    /// paid from wherever the rock left it.
    /// Write a vehicle's role. Every role write outside the tests comes through
    /// here, so the hauler census ([`Self::haulers_bound`]) cannot drift.
    pub(super) fn set_role(&mut self, e: Entity, role: Role) {
        self.world.role.insert(e, role);
        self.recount_hauler(e);
    }

    /// Point a hauler at a new destination, keeping the census exact.
    fn set_destination(&mut self, vehicle: Entity, destination: Entity) {
        if let Some(s) = self.world.shuttle.get_mut(vehicle) {
            s.destination = destination;
        }
        self.recount_hauler(vehicle);
    }

    /// Move `e` in the hauler census to wherever its role and destination now
    /// put it: counted at its destination while it is a `Freighter` with a
    /// shuttle, uncounted otherwise. `O(log n)`.
    fn recount_hauler(&mut self, e: Entity) {
        let now = match (self.world.role.get(e), self.world.shuttle.get(e)) {
            (Some(Role::Freighter), Some(s)) => Some(s.destination),
            _ => None,
        };
        let was = self.hauler_post.get(&e.0).copied();
        if was == now {
            return;
        }
        if let Some(c) = was {
            if let Some(n) = self.haulers_bound.get_mut(&c.0) {
                *n -= 1;
                if *n == 0 {
                    self.haulers_bound.remove(&c.0);
                }
            }
            self.hauler_post.remove(&e.0);
        }
        if let Some(c) = now {
            *self.haulers_bound.entry(c.0).or_default() += 1;
            self.hauler_post.insert(e.0, c);
        }
    }

    fn release_to_reserve(&mut self, vehicle: Entity, role: Role, at: PlanetId) {
        self.release_route(vehicle);
        let Some(&owner) = self.world.owner.get(vehicle) else { return };
        let p = owner.0 as usize;
        self.set_role(vehicle, Role::Reserve);
        match role {
            Role::Miner => self.reserve_miners[p].push(vehicle),
            _ => self.reserve_freighters[p].push(vehicle),
        }
        self.log.push(self.clock, LogEvent::VehicleParked { player: owner.0, vehicle, role: Role::Reserve, at });
    }

    /// Take the reserved hull **nearest the target** out of `pool`, if any.
    ///
    /// Nearest rather than first: these hulls are scattered across every rock
    /// the empire has ever worked out, so the choice is a real distance and the
    /// flight is the whole cost of recycling. The scan is `O(idle hulls of one
    /// kind for one player)` — bounded by the fleet, not by the galaxy, and run
    /// only when a center actually orders a mining pair (§4's locality rule).
    fn take_nearest_reserve(&mut self, p: usize, miner: bool, target: Vec3) -> Option<Entity> {
        let pool = if miner { &self.reserve_miners[p] } else { &self.reserve_freighters[p] };
        let mut best: Option<(usize, f64)> = None;
        for (i, &e) in pool.iter().enumerate() {
            let Some(pos) = self.position_at(e, self.clock) else { continue };
            let d = pos.distance(target);
            // Deterministic argmin: distance, tie-broken by pool order.
            if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((i, d));
            }
        }
        let (i, _) = best?;
        let pool = if miner { &mut self.reserve_miners[p] } else { &mut self.reserve_freighters[p] };
        Some(pool.remove(i))
    }

    /// Send a reserved hull back out on a fresh mining mission. No build delay:
    /// the ship exists, so only the flight is ahead of it.
    fn retask_miner(&mut self, e: Entity, p: usize, center: Entity, target: Entity) {
        let from = self.position_at(e, self.clock).unwrap_or(Vec3::ZERO);
        let dest = *self.world.position.get(target).unwrap();
        self.set_role(e, Role::Miner);
        self.world.voyage.insert(e, Voyage { target, heading_bias: None, hops: 0 });
        self.world.home_center.insert(e, center);
        let accel = self.laden_accel(e);
        let arrive = self.set_leg(e, from, dest, accel, 0.0);
        self.schedule_at(arrive, EventKind::MiningArrive { vehicle: e });
        let target_pid = *self.world.planet_id.get(target).unwrap();
        self.log.push(
            self.clock,
            LogEvent::VehicleSpawned {
                player: p as u32,
                vehicle: e,
                role: Role::Miner,
                hull: self.world.hull_type.get(e).copied().unwrap_or(role_hull_type(Role::Miner)),
                from,
                to: target_pid,
                settlers: 0.0,
                endowment: 0.0,
            },
        );
    }

    /// Re-bind a reserved freighter to a new outpost. The pickup leg is the
    /// fixed one (`sys_freighter_arrive`), so re-binding it is exactly what
    /// recycling means for this hull.
    fn retask_freighter(&mut self, e: Entity, p: usize, center: Entity, outpost: Entity) {
        let from = self.position_at(e, self.clock).unwrap_or(Vec3::ZERO);
        let dest = *self.world.position.get(outpost).unwrap();
        self.set_role(e, Role::Freighter);
        self.world.home_center.insert(e, center);
        self.world.shuttle.insert(e, Shuttle { base: outpost, outpost, destination: center, outbound: true, stops: 0 });
        self.recount_hauler(e);
        self.hauler_record.entry((p as u32, outpost.0)).or_default().0 += 1;
        let accel = self.laden_accel(e);
        let arrive = self.set_leg(e, from, dest, accel, 0.0);
        self.schedule_at(arrive, EventKind::FreighterArrive { vehicle: e });
        let outpost_pid = *self.world.planet_id.get(outpost).unwrap();
        self.log.push(
            self.clock,
            LogEvent::VehicleSpawned {
                player: p as u32,
                vehicle: e,
                role: Role::Freighter,
                hull: self.world.hull_type.get(e).copied().unwrap_or(role_hull_type(Role::Freighter)),
                from,
                to: outpost_pid,
                settlers: 0.0,
                endowment: 0.0,
            },
        );
    }

    /// **The infrastructure a colony has the instant it is founded — the
    /// recycled hull, converted as a mass** (R-O76).
    ///
    /// `sys_colony_arrive` has always said the colony ship's hull *becomes* the
    /// colony's first infrastructure, and then awarded one Band regardless of
    /// what was recycled — which pinned every new colony's `K` at one Band and
    /// made a heavier colony ship pointless by construction.
    ///
    /// **The hull's mass *is* the infrastructure it becomes — no rate, no
    /// subsidy (R-O77 closed).** Dry mass is the mineral cost (L6/R-O57), so
    /// the conversion is the identity and the only work here is reading the
    /// mass back onto the ladder:
    ///
    /// ```text
    /// infra = band_of(hull_cost)
    /// ```
    ///
    /// | hull | cost / infra mass | founding infra |
    /// |---|---|---|
    /// | Limited | 0.02 kt | `Band 0` — founds nothing |
    /// | Medium | 0.10 kt | **`Band 0.33`** |
    /// | General | 1.00 kt | **`Band I`** |
    ///
    /// **This is what removing the subsidy does, and it is meant to hurt.**
    /// Until now a Medium hull's 0.1 minerals became a whole Band of
    /// infrastructure that the ladder charges 1.0 for — founding conjured 10×
    /// the mass spent, in flat contradiction of design law #11. With the
    /// conjuring gone a Medium colonizer founds at a *third* of a whole Band, and a
    /// General hull is the only one that reaches `Band I`: the first
    /// configuration in which "a Medium hull unless a General is required"
    /// has ever had a case where a General is required.
    ///
    /// A colony founded at `Band 0.33` is a real colony that is badly short of
    /// everything, which is the intended pressure — it must be supplied rather
    /// than born adequate.
    ///
    /// **Two earlier versions of this were wrong, both in the same way.** The
    /// first summed Band numerals (`b(b+1)/2`, the cumulative `1+2+3+4 = 10` of
    /// the linear price ladder) and put a General hull at `Band IV`. The second
    /// did the arithmetic in kilotons but kept the subsidised rate, giving
    /// `Band 1.67`. `I + II + III + IV` is not `X`, and a 10× conjuring is not a
    /// conversion.
    ///
    /// R-V9 needs no special case at either end: a Limited hull's mass reads
    /// below `Band Empty`, so its colony would have no carrying capacity and
    /// [`Self::colony_seed_for`] declines.
    fn founding_infra(&self, hull: HullType) -> Price {
        // **The recycled hull's minerals *are* the stock** (T-70), so this is a
        // price and no longer a Band — the clamp is to what the top playable
        // whole Band costs rather than to the whole Band's index. Same content, one ladder
        // reading fewer, and it lands on the ladder's own value rather than on
        // a Band that has to be converted back the moment it is spent against.
        let ceiling = infra_price_at_band(BandTier::MAX_PLAYABLE.band().bands() as usize, &self.config);
        hull_cost(hull, &self.config).min(ceiling).max(Price::ZERO)
    }

    /// [`Self::founding_infra`] as a whole Band, for the surfaces that want the
    /// reading rather than the stock.
    #[inline]
    fn founding_infra_band(&self, hull: HullType) -> Band {
        self.founding_infra(hull).band_from(cost_anchor(&self.config))
    }

    /// **The carrying capacity a colony will have the moment it is founded** —
    /// the world's own, and nothing to do with the hull that got there (T-67).
    ///
    /// It used to take the hull, because `K` included infrastructure and
    /// founding set infrastructure to what the recycled hull bought
    /// ([`Self::founding_infra`]) — that dependence was the whole of R-O76.
    /// With infrastructure out of `K` there is no such dependence, and the
    /// parameter went with it.
    ///
    /// It is still the number a colony ship must not exceed: a population above
    /// `K` does not settle back to it, it *crashes* below it
    /// (`a_colony_seeded_above_its_capacity_crashes_below_it`). What changed is
    /// that the engine can no longer *cause* that by founding — the seed is
    /// capped here — so the crash is reachable only by an attack on
    /// habitability or biosphere, which is exactly the design intent.
    fn founding_capacity(&self, target: Entity) -> Kilotons {
        let f = self.world.factors.get(target).unwrap();
        // **The hull no longer caps this** (T-67). Infrastructure left `K`, so a
        // colony seeds to the *world's* own ceiling whatever hull founded it;
        // the recycled hull still lands as industrial stock, which is now its
        // whole job. R-O76's "seed depth does not pay" measured the mismatch
        // between what a hull carried and what the colony could hold, and there
        // is no mismatch left to measure.
        f.k_mass()
    }

    /// **The founding population a colony ship of this hull carries** — the
    /// Band its hold masses (T-56 stage 4b), **capped at the target's
    /// carrying capacity.**
    ///
    /// This is what makes a heavier colonizer worth its price. The hold ladder
    /// is the mass ladder (§2.6, R-MC15), so a General hull's hold is a whole
    /// Band above a Medium's: the colony it founds *starts* a Band further up
    /// the population ladder and compounds from there, against a hull that cost
    /// `medium_fleet_size` times as much. Whether the head start beats the count
    /// is T-56's acceptance test, and it is measured, not assumed.
    ///
    /// **`None` is R-V9 expressed as physics.** "A Colonizer must be Medium or
    /// larger" used to be a rule about hull types; it is now a consequence — a
    /// Limited hull's hold sits at `Band Empty`, below `colony_seed_pop`, so it
    /// cannot carry a viable founding population. `colony_seed_pop` keeps its
    /// ratified value and changes job: from *the* seed to the **floor** a hull
    /// must clear to found anything.
    ///
    /// **Since T-67 the hull no longer sets the colony's `K`.** Infrastructure
    /// left the carrying-capacity minimum, so both viable hulls seed to the
    /// *world's* ceiling and the hold is the only thing that distinguishes
    /// them. R-O76's measured "seed depth does not pay" was about the mismatch
    /// between hold and ceiling; there is no mismatch left, and the hull-choice
    /// question is reopened as R-IND11.
    ///
    /// **R-O74 (new, open): these settlers are conjured, and stage 4b makes
    /// that 31× louder.** Nothing debits the founding center's population or
    /// biosphere for the people put aboard, which was already a design law #11
    /// violation at `Band I` and is a bigger one at `Band II`. It is recorded
    /// rather than fixed here because drawing the seed from the origin is a
    /// behavior change that would dominate the measurement stage 4 exists to
    /// take — and mixing the two is exactly the confound this staging avoids.
    fn colony_seed_for(&self, hull: HullType, origin: Entity, target: Entity) -> Option<Kilotons> {
        // **R-V9 is enforced on the hold, and since T-67 it has to be.**
        //
        // It used to fall out of the infrastructure coupling: `founding_capacity`
        // was `k_potential.min(infra.max(founding_infra(hull)))`, a Limited
        // hull's `founding_infra` is `Band Empty`, and `population_mass` maps
        // that to *zero* — so the seed was zero and the hull was refused. That
        // was a coincidence of two unrelated rules, and removing infrastructure
        // from `K` dissolved it: a Limited hull would now found a colony of
        // 0.089 kt, quietly, in a build nobody changed on purpose.
        //
        // So the rule is stated where roles §4 says it lives — as **capability,
        // not competence**: a hull founds nothing unless its *hold* can carry a
        // full `colony_seed_pop`. A Medium hull's hold is `Band I` exactly and a
        // Limited hull's is `Band Empty`, so the ratified rule and the geometry
        // now agree without either propping the other up.
        let floor = units::population_mass_at_tier(self.config.colony_seed_pop);
        let hold = hull.colony_seed_capacity(&self.config);
        if hold < floor * (1.0 - 1e-9) {
            return None;
        }
        // What actually flies is the least of three things, and the third is the
        // one R-O74 was missing. The **world** caps it, because a seed above `K`
        // would crash rather than settle. The **hold** caps it, because that is
        // capability. And the **origin** decides it — not as a share of what it
        // has, but as the split that maximizes the growth of the combined
        // origin-plus-colony system under a travel discount (R-IND12; see
        // `settler_target`, which also defines every symbol it uses).
        Some(hold.min(self.founding_capacity(target)).min(self.settler_target(
            origin,
            target,
            hold,
            self.colony_ship_accel(hull),
        )))
    }

    /// **How many settlers a center sends, and where the number comes from
    /// (R-IND12).**
    ///
    /// Every symbol, before any of them is used:
    ///
    /// | symbol | meaning | unit |
    /// |---|---|---|
    /// | `x_p` | the origin's current population | kt |
    /// | `K_p` | the origin's carrying capacity, `population_mass(k())` | kt |
    /// | `K_c` | the target's carrying capacity, same function | kt |
    /// | `x_0` | the floor a colony would otherwise start from, [`units::POPULATION_SEED_FLOOR`] | kt |
    /// | `r` | logistic growth rate per cycle, `Doctrine::growth_rate` | 1/cycle |
    /// | `tau` | one-way transit, origin → target, at the colony ship's laden drive ([`Self::colony_ship_accel`]) | yr |
    /// | `delta` | discount on a gain that arrives `tau` late | — |
    /// | `S` | settlers put aboard | kt |
    /// | `g(x, K)` | the logistic rate `r·x·(1 − x/K)` — the engine's own step | kt/cycle |
    ///
    /// **The sizing is demand-side, not supply-side.** An earlier version shipped
    /// a *fraction of the parent* and the author's ruling retired it: a fraction
    /// is irrelevant. What decides the amount is `K` against the hold, the
    /// build-out the destination will pay for (see [`Self::endowment_minerals`]),
    /// and the growth of the **combined** origin-plus-colony system under a
    /// travel discount.
    ///
    /// **Total growth is not what varies — timing is.** Both worlds reach their
    /// own ceiling eventually whatever is shipped, so "the total growth of the
    /// combined system" is a statement about *when*, which is exactly what the
    /// colony-years guard measures. So price the seed in time:
    ///
    /// ```text
    /// value(S) = T_c(S) = ln[ (S / (K_c − S)) · ((K_c − x_0) / x_0) ] / r
    ///            -- the time the seed saves the child, floor -> S
    /// cost(S)  = T_p(S) = S / g(x_p − S, K_p)
    ///            -- the time the origin needs to regrow what it gave away
    /// maximize   delta · T_c(S) − T_p(S)
    /// ```
    ///
    /// **`r` cancels.** Both terms carry `1/r`, so the split is independent of
    /// `growth_rate` — which matters, because that knob is separately ratified
    /// (R-O84) and a policy that moved with it would couple two things that were
    /// measured apart.
    ///
    /// **Two rival formulations were tried and rejected on measurement**, which
    /// is the reason this one is written out rather than asserted:
    ///
    /// - *Marginal next-cycle rate*, `g(x_p − S) + delta·g(S)`: closed form, and
    ///   it ships **nothing at all** whenever the origin is below `K_p/2` and the
    ///   target is far. That is precisely the early game, when colonizing matters
    ///   most, so it would have stalled expansion by construction.
    /// - *Sum of fill times*: strips a full origin to 99% of itself at zero
    ///   distance, and ships nothing from one at its ceiling when the target is
    ///   far — wrong in both directions at the same operating point.
    ///
    /// **The optimum is found on a fixed grid, not by root-finding**, because
    /// the objective is **not unimodal**: sampled over 4,000 random
    /// configurations it has more than one turning point in ~4.6% of them. A
    /// bisection or golden-section search would silently return a local optimum
    /// in those, and it would do it deterministically, which is the worst kind of
    /// wrong — reproducible and invisible. [`Self::ENDOWMENT_GRID`] evaluations
    /// per launch is a few thousand per run, against a growth step that runs per
    /// planet per cycle; this is not a hot path.
    ///
    /// **The discount is `delta = 1 / (1 + tau / cycle_years)`** — a gain landing
    /// `n` production cycles late is worth `1/(1+n)` of one landing now.
    /// Hyperbolic rather than exponential, and chosen because it needs **no new
    /// constant**: `cycle_years` already exists and is the natural clock for a
    /// quantity denominated per cycle. Whether the form should be exponential is
    /// **R-IND14**, open.
    fn settler_target(&self, center: Entity, target: Entity, hold: Kilotons, accel: f64) -> Kilotons {
        let x_p = self.world.population.get(center).copied().unwrap_or(Kilotons::ZERO);
        let k_p = self.capacity_of(center);
        let k_c = self.capacity_of(target);
        let x_0 = units::POPULATION_SEED_FLOOR;
        let hi = hold.min(k_c).min((x_p - x_0).max(Kilotons::ZERO));
        if hi <= Kilotons::ZERO || k_p <= Kilotons::ZERO || k_c <= x_0 {
            return Kilotons::ZERO;
        }
        // **A destination-limited seed fills the world, and that is the model
        // rather than an exception to it.** `T_c(S)` is `ln(S/(K_c − S) · …)`,
        // which diverges as `S` approaches `K_c`: a colony landed at its own
        // ceiling has no growth left to wait through, so the time it saves is
        // unbounded. The grid below cannot represent its own endpoint — the
        // top point would be an infinity — so the case is taken here, where it
        // is legible, instead of being lost as a 1/32 shortfall nobody notices.
        if hi >= k_c * (1.0 - 1e-12) {
            return hi.min(k_c);
        }
        let delta = self.travel_discount(center, target, accel);
        Kilotons::new(best_endowment(
            hi.kilotons(),
            x_p.kilotons(),
            k_p.kilotons(),
            k_c.kilotons(),
            x_0.kilotons(),
            delta,
            Self::ENDOWMENT_GRID,
        ))
        .min(hi)
    }

    /// Grid resolution for [`Self::settler_target`]. Stated as a constant
    /// because it is part of the answer: the objective is not unimodal, so the
    /// split is the best of this many candidates rather than a solved optimum,
    /// and changing it changes results.
    const ENDOWMENT_GRID: usize = 32;

    /// A planet's carrying capacity as a **mass** — `population_mass(k())`,
    /// which since T-67 is `min(hab, bio_max)` and has no infrastructure term.
    fn capacity_of(&self, planet: Entity) -> Kilotons {
        self.world.factors.get(planet).map(|f| f.k_mass()).unwrap_or(Kilotons::ZERO)
    }

    /// `delta = 1 / (1 + tau / cycle_years)` — see [`Self::settler_target`] for
    /// what the symbols are and why the form is hyperbolic.
    ///
    /// `tau` is the colony ship's own flight time at `accel`, which callers take
    /// from [`Self::colony_ship_accel`] — never a flat rate standing in for the
    /// Design.
    fn travel_discount(&self, center: Entity, target: Entity, accel: f64) -> f64 {
        let (a, b) = (self.world.position.get(center), self.world.position.get(target));
        let tau = match (a, b) {
            (Some(&from), Some(&to)) => {
                let d = from.distance(to);
                if d > 0.0 {
                    math::ship_travel_years(d, accel)
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        1.0 / (1.0 + tau / self.config.cycle_years.max(1e-9))
    }

    /// **The minerals a center sends with the settlers — sized by what the
    /// destination will build, not by what the origin happens to hold.**
    ///
    /// Terms:
    ///
    /// | symbol | meaning | unit |
    /// |---|---|---|
    /// | `H` | the hull's hold capacity | kt |
    /// | `S` | settlers already loaded | kt |
    /// | `I_0` | founding infrastructure, the recycled hull | Band |
    /// | `I_star` | the build-out the site is worth developing to | Band |
    /// | `C(I_0 → I_star)` | cumulative whole Band price over that range | kt (as `Price`) |
    /// | `K_c` | the target's carrying capacity | Band |
    /// | `D` | the target's mineral abundance | Band |
    ///
    /// A hold is a volume, not a passenger list, and the author's ruling is that
    /// it may carry a mix: *"the cargo hold needn't be filled with space or pop.
    /// It can hold a combination of pop and minerals to jumpstart production."*
    /// The settlers are capped by `K_c`, so the leftover volume is real and the
    /// question is only what it is worth filling with.
    ///
    /// **The demand is the intended build-out**, `E = min(H − S, C(I_0 →
    /// I_star), bank)`. Sending more than the destination will spend is freight
    /// for ore that then sits in a stockpile; sending less means it waits on a
    /// freighter for something the colonizer had room for.
    ///
    /// **`I_star` is where works value enters, and works are superadditive in
    /// `K` and `D`** (§5, author's ruling: *"Works have higher value on high K
    /// world and high mineral density worlds, and the highest on the
    /// combination"*). A product has exactly that property — a positive cross
    /// partial — and a product of masses is a **sum on the Band ladder**, so the
    /// placeholder is the midpoint `I_star = (K_c + D) / 2`, i.e. the geometric
    /// mean of the two masses.
    ///
    /// **Placeholder, and flagged as one: R-IND13.** The real works-value
    /// function is §5's and needs T-73/T-74; this is the cheapest form with the
    /// right cross partial, not a claim about magnitudes.
    ///
    /// The build-out is the **destination's** (`target`); the bank is the
    /// founding center's. Until the trio homeworld it was priced on the
    /// founding center by mistake, which a homeworld's own deposit had hidden.
    fn endowment_minerals(&self, center: Entity, target: Entity, hull: HullType, settlers: Kilotons) -> Price {
        let spare = (hull.colony_seed_capacity(&self.config) - settlers).max(Kilotons::ZERO);
        if spare <= Kilotons::ZERO {
            return Price::ZERO;
        }
        let bank = self.held_at(center).map(|s| s.basic_total()).unwrap_or(Price::ZERO);
        let demand = self.build_out_price(target, hull);
        // A hold is a mass and a bank is a price; the same kilotons read on two
        // ladders (`units::Qty::on_scale`), crossed explicitly rather than by
        // arithmetic that happens to typecheck.
        spare.on_scale::<units::Cost>().min(demand).min(bank).max(Price::ZERO)
    }

    /// `C(I_0 → I_star)` — what the destination's intended build-out costs, as
    /// the sum of the infrastructure whole Bands between the recycled hull's whole Band and
    /// the works-value whole Band. See [`Self::endowment_minerals`] for the symbols.
    fn build_out_price(&self, target: Entity, hull: HullType) -> Price {
        let Some(f) = self.world.factors.get(target) else {
            return Price::ZERO;
        };
        let density = self.world.density.get(target).map(|d| d.abundance()).unwrap_or(Band::ZERO);
        // The works whole Band: geometric mean of capacity and abundance, which on the
        // Band ladder is their midpoint (R-IND13, placeholder).
        let i_star = Band::new((f.k().bands() + density.bands()) * 0.5);
        let from = infra_band_of(self.founding_infra(hull), &self.config);
        let to = i_star.round().bands().max(0.0) as usize;
        let mut total = Price::ZERO;
        for whole_band in (from + 1)..=to {
            total += infra_price_at_band(whole_band, &self.config);
        }
        total
    }

    fn mark_targeted(&mut self, p: usize, target: PlanetId) {
        self.world.knowledge.get_mut(self.player_entity[p]).unwrap().targeted.insert(target);
    }

    /// Spawn a colony/mining courier flying `center → target`.
    ///
    /// Takes the **hull that was ordered**, not `role_hull_type(role)`. The two
    /// agreed until Doctrine could choose a colonizer's hull; reading the hull
    /// back off the role would have flown a Medium ship on a General ship's
    /// bill, and nothing would have complained.
    fn spawn_courier(
        &mut self,
        p: usize,
        role: Role,
        built: BuiltHull,
        center: Entity,
        target: Entity,
        launch_delay: f64,
    ) {
        let hull = built.hull;
        let e = self.world.spawn();
        self.world.owner.insert(e, PlayerId(p as u32));
        self.set_role(e, role);
        self.world.hull_type.insert(e, hull);
        self.stamp_composition(e, hull, &built.mix);
        self.stamp_loadout(e, built);
        self.world.voyage.insert(e, Voyage { target, heading_bias: None, hops: 0 });
        if role == Role::Colonizer {
            if !self.start_embark_run(p, e, center, launch_delay) {
                self.embark(e, center, launch_delay);
            }
            return;
        }
        // The launch point *is* the center — it was passed in alongside it until
        // T-68 needed a seventh argument, and the two were always the same read.
        let from = *self.world.position.get(center).unwrap();
        let dest = *self.world.position.get(target).unwrap();
        self.world.cargo.insert(e, Minerals::default());
        self.world.pop_cargo.insert(e, Kilotons::ZERO);
        let accel = self.laden_accel(e);
        self.world.home_center.insert(e, center);
        let target_pid = *self.world.planet_id.get(target).unwrap();
        let spawned = LogEvent::VehicleSpawned {
            player: p as u32,
            vehicle: e,
            role,
            hull,
            from,
            to: target_pid,
            settlers: 0.0,
            endowment: 0.0,
        };
        let arrive = self.set_leg(e, from, dest, accel, launch_delay);
        let ev = match role {
            Role::Picket => EventKind::PicketArrive { vehicle: e },
            _ => EventKind::MiningArrive { vehicle: e },
        };
        if role == Role::Picket {
            *self.picket_inbound.entry(target.0).or_default() += 1;
        }
        self.schedule_at(arrive, ev);
        self.log.push(self.clock, spawned);
    }

    /// **A colony ship loads at `center` and flies for its voyage target.**
    ///
    /// Its launch is logged here (`VehicleSpawned`), with the settlers and
    /// endowment aboard — for a ship that ran freight first (T-134 stage 2),
    /// after that run, since this is when it leaves for the colony.
    fn embark(&mut self, e: Entity, center: Entity, launch_delay: f64) {
        let p = self.world.owner.get(e).unwrap().0 as usize;
        let hull = *self.world.hull_type.get(e).unwrap();
        let target = self.world.voyage.get(e).unwrap().target;
        let from = *self.world.position.get(center).unwrap();
        let dest = *self.world.position.get(target).unwrap();
        // A Colonizer carries its founding population as cargo, consumed on
        // arrival (`Hyades_vehicle_roles.md` §4.2), and **how much is what the
        // hull's hold masses** (T-56 stage 4b) rather than a flat constant.
        //
        // **Both halves of the hold are loaded out of the origin** (R-O74
        // closed): the settlers are debited from `center`'s population and the
        // minerals from its stockpile, so a launch moves mass rather than
        // creating it. Load before the ship exists as far as the books are
        // concerned — the debit and the credit are the same statement.
        let settlers = self.colony_seed_for(hull, center, target).unwrap_or(Kilotons::ZERO);
        let minerals = self.endowment_minerals(center, target, hull, settlers);
        if settlers > Kilotons::ZERO {
            let pop = self.world.population.get_mut(center).unwrap();
            *pop = (*pop - settlers).max(Kilotons::ZERO);
        }
        let endowment = self.held_at_mut(center).map(|bank| take_basics(bank, minerals)).unwrap_or_default();
        self.world.cargo.insert(e, endowment);
        self.world.pop_cargo.insert(e, settlers);
        // **Read the acceleration *after* the hold is loaded** (R-WAR9,
        // standing-layer item 5 / R-O32).
        //
        // This line used to be `civilian_accel_g · G`, computed before the
        // settlers and the endowment went aboard and never re-read — so the
        // colonization leg was flown at the empty-hull rate while every
        // `laden_accel` call site in the engine was freight. R-O32 is recorded
        // as having closed exactly that: *"it was massless, so a laden colony
        // ship flew like an empty hull"*. It had closed it for the arena's
        // `laden_accel` and not for this dispatcher.
        //
        // It is not a small correction. A Medium colonizer under a full hold
        // accelerates at **0.241 ly/yr² against 2.446 empty**, a 10.2x swing,
        // which is design law #3's load-state broadcast (§9.2) finally applying
        // to the hull it was written about. Downstream, a colony ship's travel
        // time exceeds light's by **~8.1 years** rather than 1.92, and that
        // overhead is the entire window an interceptor has to work in
        // (`Hyades_warfare_tree.md` §8.9.5).
        //
        // `laden_accel` reads the hull's own drive as well as its load (T-96),
        // so this also stops the leg pretending every hull has the same thrust.
        let accel = self.laden_accel(e);
        self.world.home_center.insert(e, center);
        let target_pid = *self.world.planet_id.get(target).unwrap();
        let spawned = LogEvent::VehicleSpawned {
            player: p as u32,
            vehicle: e,
            role: Role::Colonizer,
            hull,
            from,
            to: target_pid,
            settlers: settlers.kilotons(),
            endowment: endowment.basic_total().kilotons(),
        };
        // Its launch is seen (T-123): the light leaves when the drive lights.
        // A blockader at the port meets it as it leaves — found by encounter
        // detection when its leg starts, like any other hull's (T-133).
        self.report_launch(p, center, launch_delay);
        let arrive = self.set_leg(e, from, dest, accel, launch_delay);
        // The light leaves when the drive lights, not when the yard
        // finishes the paperwork: `launch_delay` is part of `depart`
        // (`set_leg`), and a picket that read `now` would be reacting to a
        // hull that has not moved yet.
        // **The ship, not its destination** (R-WAR10). A picket is handed
        // the hull it can see and infers the rest; passing `target` here
        // was the engine telling it where the ship was going.
        self.offer_interception(p, center, e, self.clock + launch_delay);
        self.schedule_at(arrive, EventKind::ColonyArrive { vehicle: e });
        self.log.push(self.clock, spawned);
    }

    /// **A colony ship whose origin is still growing runs freight first**
    /// (T-134 stage 2, the author's direction). When the origin — not the
    /// hold, not the world — is what limits the settlers it would carry now
    /// ([`Standing::runs_freight_before_embarking`]), the hull flies empty to
    /// the nearest pile its empire holds of anything `center` is short of,
    /// brings a load home, and embarks on arrival with what the origin sends
    /// then. Nothing before the first barrier, and nothing when no pile holds
    /// what the center wants. Returns whether the run started.
    fn start_embark_run(&mut self, p: usize, e: Entity, center: Entity, launch_delay: f64) -> bool {
        if !self.exchange.haul_measured {
            return false;
        }
        let hull = *self.world.hull_type.get(e).unwrap();
        let target = self.world.voyage.get(e).unwrap().target;
        let Some(seed) = self.colony_seed_for(hull, center, target) else { return false };
        let room = hull.colony_seed_capacity(&self.config).min(self.founding_capacity(target));
        let origin_limits = seed < room * (1.0 - 1e-9);
        if !Standing::of(&self.doctrine_of(p)).runs_freight_before_embarking(origin_limits) {
            return false;
        }
        if hull.cargo_capacity(&self.config) <= Kilotons::ZERO {
            return false;
        }
        let owner = PlayerId(p as u32);
        let want = self.wanted_here(center, owner, &Minerals::default());
        let home = *self.world.position.get(center).unwrap();
        let wanted = |m: &Minerals| {
            (m.cyan > 0.0 && want[0] > Price::ZERO)
                || (m.magenta > 0.0 && want[1] > Price::ZERO)
                || (m.yellow > 0.0 && want[2] > Price::ZERO)
        };
        let seat = p as u32;
        let pile = self
            .holdings
            .elsewhere
            .range((seat, 0)..=(seat, u64::MAX))
            .filter(|(_, m)| wanted(m))
            .filter_map(|(&(_, at), _)| self.world.position.get(Entity(at)).map(|x| (home.distance(*x), at)))
            .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        let Some((_, at)) = pile else { return false };
        let pile = Entity(at);
        self.set_role(e, Role::Freighter);
        self.world.cargo.insert(e, Minerals::default());
        self.world.pop_cargo.insert(e, Kilotons::ZERO);
        self.world.home_center.insert(e, center);
        self.side_runs.insert(e.0, SideRun::Pickup { pile, center });
        self.embark_run_count += 1;
        let dest = *self.world.position.get(pile).unwrap();
        let accel = self.laden_accel(e);
        let arrive = self.set_leg(e, home, dest, accel, launch_delay);
        self.schedule_at(arrive, EventKind::DutyArrive { vehicle: e });
        true
    }

    fn spawn_freighter(
        &mut self,
        p: usize,
        center: Entity,
        from: Vec3,
        outpost: Entity,
        hull: HullType,
        launch_delay: f64,
    ) {
        let dest = *self.world.position.get(outpost).unwrap();
        let e = self.world.spawn();
        self.world.owner.insert(e, PlayerId(p as u32));
        self.set_role(e, Role::Freighter);
        self.world.hull_type.insert(e, hull);
        self.world.design_class.insert(e, Class::freighter_for(hull));
        self.world.cargo.insert(e, Minerals::default());
        self.world.home_center.insert(e, center);
        self.world.shuttle.insert(e, Shuttle { base: outpost, outpost, destination: center, outbound: true, stops: 0 });
        self.recount_hauler(e);
        self.hauler_record.entry((p as u32, outpost.0)).or_default().0 += 1;
        let accel = self.laden_accel(e);
        let arrive = self.set_leg(e, from, dest, accel, launch_delay);
        self.schedule_at(arrive, EventKind::FreighterArrive { vehicle: e });
        let outpost_pid = *self.world.planet_id.get(outpost).unwrap();
        self.log.push(
            self.clock,
            LogEvent::VehicleSpawned {
                player: p as u32,
                vehicle: e,
                role: Role::Freighter,
                hull: self.world.hull_type.get(e).copied().unwrap_or(role_hull_type(Role::Freighter)),
                from,
                to: outpost_pid,
                settlers: 0.0,
                endowment: 0.0,
            },
        );
    }

    /// Dispatch a survey craft. `hull` is **the hull the yard actually built**
    /// (T-116).
    ///
    /// It used to be `role_hull_type(Role::Scout)`, hardcoded — so
    /// `apply_build_with` debited a center for one hull and this spawned a
    /// different one, discarding what was paid for. Invisible until now only
    /// because every Limited hull shares a price and a mass (§8.9.7), so the
    /// substitution was free in both directions; it is still the yard's output
    /// being thrown away, and it is the third independent reason
    /// `Doctrine::scout_hull_offensive` measured inert.
    fn launch_survey(
        &mut self,
        p: usize,
        from: Vec3,
        heading: Vec3,
        hops: usize,
        launch_delay: f64,
        built: BuiltHull,
    ) -> bool {
        let mut cands = core::mem::take(&mut self.survey_scratch);
        self.fill_survey_candidates(p, &mut cands);
        let bias = if heading == Vec3::ZERO { None } else { Some(heading) };
        let doctrine = *self.world.doctrine.get(self.player_entity[p]).unwrap();
        let picked = self.autopilots[p].choose_survey_target(&doctrine, from, bias, &cands);
        self.survey_scratch = cands;
        if let Some(target_pid) = picked {
            self.world.knowledge.get_mut(self.player_entity[p]).unwrap().visited.insert(target_pid);
            let target = self.planet_entity[target_pid.0 as usize];
            let dest = *self.world.position.get(target).unwrap();
            let e = self.world.spawn();
            self.world.owner.insert(e, PlayerId(p as u32));
            self.set_role(e, Role::Scout);
            self.world.hull_type.insert(e, built.hull);
            self.stamp_composition(e, built.hull, &built.mix);
            self.stamp_loadout(e, built);
            self.world.voyage.insert(e, Voyage { target, heading_bias: bias, hops });
            self.world.cargo.insert(e, Minerals::default());
            let accel = self.laden_accel(e);
            let arrive = self.set_leg(e, from, dest, accel, launch_delay);
            self.schedule_at(arrive, EventKind::ContactArrive { vehicle: e });
            self.log.push(
                self.clock,
                LogEvent::VehicleSpawned {
                    hull: built.hull,
                    player: p as u32,
                    vehicle: e,
                    role: Role::Scout,
                    from,
                    to: target_pid,
                    settlers: 0.0,
                    endowment: 0.0,
                },
            );
            true
        } else {
            false
        }
    }

    /// Set a vehicle's flight leg and return its arrival time.
    fn set_leg(&mut self, e: Entity, origin: Vec3, dest: Vec3, accel: f64, build_delay: f64) -> f64 {
        let leg = self.plan_leg(origin, dest, accel, build_delay);
        self.world.motion.insert(e, leg);
        self.track_changed(e);
        leg.arrive
    }

    /// The leg [`Self::set_leg`] would fly, without flying it — so a ship's
    /// departure can be fired upon before its arrival is scheduled (T-133).
    fn plan_leg(&self, origin: Vec3, dest: Vec3, accel: f64, build_delay: f64) -> Motion {
        Motion::leg(origin, dest, self.clock + build_delay, accel)
    }

    /// Acceleration (ly/yr²) for a vehicle setting out *now*: its Design's
    /// drive thrust over its dry mass plus what it is carrying, so a
    /// fully-loaded freighter leaves its outpost slower than it returns empty.
    ///
    /// **This is the only acceleration a hull flies at** (the author's ruling:
    /// the sim does not overwrite a ship's Design). There is no flat civilian
    /// or survey rate any more; every leg, and every forecast of a leg, reads
    /// the hull's own drive and load.
    ///
    /// **Every mass here is in one unit, kilotons (R-O57/L6).** There is no
    /// cargo-mass coefficient any more: a mineral in the hold masses exactly
    /// what that mineral massed when it was hull, which is the whole content of
    /// conservation. The two constants this replaces — a flat `dry_mass` and a
    /// `cargo_mass_per_unit` of 0.2 — disagreed by 30× about what a mineral
    /// weighs, and the flat dry mass additionally derated a Limited hull exactly
    /// as hard as a General one.
    ///
    /// The consequence is that laden spreads get much wider, which is R-O58's
    /// point rather than a side effect. Empty, the Systems hulls fly at 1.00 /
    /// 2.37 / 5.06 g (Limited / Medium / General, T-96's drive ladder); with a
    /// full hold a Limited hull keeps 0.70 g and a General one drops to 0.23 g.
    /// Large hulls broadcast their load state; small ones do not (§9.2's
    /// non-combat source of small-fleet value).
    fn laden_accel(&self, e: Entity) -> f64 {
        // **Colony cargo mass ≡ mineral cargo mass** (R-O32,
        // `Hyades_standing_layer_and_observation.md` §6.2). A hold full of
        // settlers weighs what a hold full of ore weighs, so the burn cannot be
        // used to tell a colonizer from a freighter. Before this, `pop_cargo`
        // was massless and a laden colony ship accelerated exactly like an empty
        // hull — a free read on the one thing §6.2 exists to conceal, since
        // acceleration is the long-range observable.
        // **Three masses, and each reading is taken explicitly.** Acceleration
        // is `thrust / mass`, so every term below has to be kilotons or the
        // ratio is meaningless — the defect R-O66 found in `K` one module over,
        // in the one place design law #10 makes observable.
        //
        // Minerals convert 1:1 because L6/R-O57 made cost and dry mass one
        // number: a mineral in the hold masses exactly what it massed as hull.
        // That is an identity, not a coefficient, which is why there is no
        // `cargo_mass_per_unit` any more.
        // Cargo in a hold is a mass; the same minerals in a bank are a price.
        let minerals = self.world.cargo.get(e).map(|m| m.total()).unwrap_or(Price::ZERO).on_scale::<units::Mass>();
        let pop = self.world.pop_cargo.get(e).copied().unwrap_or(Kilotons::ZERO);
        let hull = self.world.hull_type.get(e).copied().unwrap_or(HullType::MediumSystems);
        let dry = hull_dry_mass(hull, &self.config).max(Kilotons::new(1e-9));
        let laden = dry + minerals + pop;
        // **Thrust is what the hull mounts, not what it masses** (T-96, R-MC16).
        //
        // This used to be `base_g · dry / laden`, i.e. thrust proportional to
        // *dry mass* — and dry mass is the shell, which goes as `r²` while the
        // load it has to push goes as `r³`. So laden acceleration fell as `1/r`
        // by construction and the largest hull was the most sluggish: a laden
        // GSV flew at **0.317x** a laden MSV and took 1.25x as long door to
        // door, which is design law #3's consolidation advantage being paid
        // back in turnaround. With thrust drawn from mounted drive instead,
        // drive and cargo both scale `r³`, the shell term shrinks away, and
        // laden acceleration becomes **size-independent** — measured at 1.01x
        // across the Medium-to-General step, with nothing tuned to produce it.
        G * self.thrust_to_mass(hull, laden - dry)
    }

    /// **Acceleration in `g`, for a hull carrying a stated load** (T-96, T-98).
    ///
    /// Factored out of [`Self::laden_accel`] so the *forecast* a build decision
    /// runs on and the *flight* it produces are one expression. They were about
    /// to be two, and `AGENTS.md` §2 has the standing case for why that goes
    /// wrong silently: a policy that prices a voyage differently from the engine
    /// that flies it is choosing against a world it does not live in.
    fn thrust_to_mass(&self, hull: HullType, load: Kilotons) -> f64 {
        let dry = hull_dry_mass(hull, &self.config).max(Kilotons::new(1e-9));
        let thrust = self.config.drive_specific_thrust * hull.drive_mass(&self.config).kilotons();
        thrust / (dry + load.max(Kilotons::ZERO)).kilotons()
    }

    /// **A colony ship's acceleration, laden as it launches** — ly/yr². The hold
    /// leaves full: settlers, and minerals in whatever volume they do not take
    /// (`endowment_minerals`, R-O74), so the load is `colony_seed_capacity`.
    /// The forecast `settler_target` discounts with, and the flight
    /// `spawn_courier` flies, are then the same number.
    fn colony_ship_accel(&self, hull: HullType) -> f64 {
        G * self.thrust_to_mass(hull, hull.colony_seed_capacity(&self.config))
    }

    /// Park a vehicle at `pos` (degenerate motion ⇒ fixed position, not in flight).
    fn park(&mut self, e: Entity, pos: Vec3) {
        let accel = self.laden_accel(e);
        self.world
            .motion
            .insert(e, Motion { origin: pos, dest: pos, depart: self.clock, arrive: self.clock, accel, brake: None });
        self.track_changed(e);
    }

    /// Fill `out` with this player's unowned, unvisited worlds. Takes a caller-
    /// owned buffer rather than returning a fresh `Vec`: this runs on every
    /// scout hop and every launch, and the list can hold thousands of
    /// `PlanetView`s, so allocating one per call was pure churn (memcpy alone
    /// was 4% of engine instructions). Callers `mem::take` the scratch buffer,
    /// fill it, and put it back.
    /// **How many worlds a survey craft could still be dispatched to.**
    ///
    /// Exactly the size of the set [`Self::fill_survey_candidates`] offers, since
    /// that filters on `visited` and nothing else — `visited` is marked at
    /// *launch*, so a world with a craft already inbound is not frontier. At zero
    /// [`Self::launch_survey`] picks nothing and spawns nothing, which is why
    /// both the policy (`ProductionContext::survey_frontier`) and the build path
    /// read this rather than a candidate count.
    ///
    /// `O(1)` — `VisitedMask` keeps the count. A production decision asks it.
    fn survey_frontier(&self, p: usize) -> usize {
        let visited = &self.world.knowledge.get(self.player_entity[p]).unwrap().visited;
        self.planet_entity.len().saturating_sub(visited.len())
    }

    fn fill_survey_candidates(&mut self, p: usize, out: &mut Vec<SurveyView>) {
        out.clear();
        let mut worlds = self.survey_unvisited[p].take().unwrap_or_else(|| self.planet_entity.clone());
        let visited = &self.world.knowledge.get(self.player_entity[p]).unwrap().visited;
        worlds.retain(|&e| !visited.contains(*self.world.planet_id.get(e).unwrap()));
        for &e in &worlds {
            let pid = *self.world.planet_id.get(e).unwrap();
            // Remote tier only (autopilot-doc §1): position plus the K-ceiling
            // factors, which spectroscopy reads at interstellar range.
            //
            // Fog is **per player, not per unit** — `Knowledge` is one shared set
            // on the player entity, so a world any of this empire's craft has
            // been sent to is excluded for all of them. Nothing here models an
            // individual scout's ignorance; that would be a second, per-entity
            // fog layer, and cards issue *instant global* orders (card-contract
            // §2) so the command layer already acts empire-wide.
            //
            // Ownership is not filtered because it is not in the remote tier —
            // an unscanned world's owner is unknown to the *empire*, not merely
            // to the craft. Whether the autopilot should instead see realized
            // ownership everywhere (R-AC1's omniscient command view) is R-SIM3.
            let f = self.world.factors.get(e).unwrap();
            // Inferential tier (R-SIM3): a pop-Band-IV world radiates the waste heat of
            // billions, which spectrometry reads across interstellar distance.
            // Reported unconditionally; `Doctrine::survey_avoids_inhabited`
            // decides whether the policy acts on it, and defaults to off.
            let pop = *self.world.population.get(e).unwrap();
            let industrial_signature = self.bands.level(pop) >= BandTier::IV;
            out.push(SurveyView {
                id: pid,
                position: *self.world.position.get(e).unwrap(),
                habitability: f.hab,
                // **The cached reading, not a fresh `ln`** (T-126). This scan
                // walks every unvisited planet per survey decision, and at twelve
                // seats this one conversion was ~40% of all instructions on the
                // combat bed (callgrind). `bio_max_band` is kept in step by
                // `set_bio_max`, so the value is the same `f64` and the run is
                // bit-identical.
                biosphere: f.bio_max_band,
                industrial_signature,
            });
        }
        self.survey_unvisited[p] = Some(worlds);
    }

    /// **The three per-color Band readings of a planet's minerals, memoized**
    /// (T-100) — the single largest cost in the engine before this landed.
    ///
    /// `BaselineAutopilot::rank` scores a world's ore as
    /// `Σ_c color_price_c · Band(m_c)`, and `Band(·)` was a `ln` (a polynomial
    /// since T-129). The production
    /// candidate scan reaches `rank` **45.4 M times** over an 800-year
    /// three-seat run (T-52), so that is ~136 M logarithms for a quantity that
    /// changes only when the rock is mined. Ablated — replacing the three
    /// conversions with a constant — throughput goes **80.2 → 187.4 yr/s** and
    /// `ns/event` **27,892 → 15,969**, which is what says this is worth a cache
    /// and the `sqrt`+`exp` in `centrality` beside it is not (89.0 yr/s).
    ///
    /// **Keyed on the field's own bits, so it cannot go stale.** The obvious
    /// design is an invalidation hook at every `density` write, and the obvious
    /// failure of that design is the write somebody adds later — including in a
    /// test, where `world.density.get_mut` is reached directly in eight places.
    /// Comparing the three stored masses against the live ones is three `f64`
    /// compares against three `ln`s, and it is correct by construction rather
    /// than by everyone remembering.
    ///
    /// **Bit-identical.** The cached value is the same `f64` the conversion
    /// returns, and `rank` sums it in the same order, so nothing reassociates —
    /// which is the property R-O70 needed for `holdings_centroid` and for the
    /// same reason: float addition is not associative and a memo that changes
    /// the order changes the run.
    ///
    /// The `NaN` key is the empty sentinel and needs no flag: `NaN != NaN`, so
    /// an untouched entry always misses.
    fn mineral_bands(&self, e: Entity) -> [f64; 3] {
        // Borrowed, never copied: a `MineralField` carries the supers and apex
        // as well, and this reads three of its fields. Copying it here was the
        // same memory-traffic tax `PlanetView` was carrying, one level down.
        let Some(m) = self.world.density.get(e) else { return [0.0; 3] };
        let key = [m.get(Basic::Cyan).kilotons(), m.get(Basic::Magenta).kilotons(), m.get(Basic::Yellow).kilotons()];
        let pid = self.world.planet_id.get(e).map_or(usize::MAX, |p| p.0 as usize);
        let Some(slot) = self.mineral_band_cache.get(pid) else {
            return key.map(|kt| Kilotons::new(kt).in_bands().bands());
        };
        let (k, v) = slot.get();
        if k == key {
            return v;
        }
        let v = key.map(|kt| Kilotons::new(kt).in_bands().bands());
        slot.set((key, v));
        v
    }

    fn view_of(&self, e: Entity) -> PlanetView {
        let f = self.world.factors.get(e).unwrap();
        PlanetView {
            id: *self.world.planet_id.get(e).unwrap(),
            position: *self.world.position.get(e).unwrap(),
            habitability: f.hab,
            // **The cached reading, not a fresh `ln`** (T-100). `Factors` keeps
            // `bio_max` and its Band in step precisely so this conversion is
            // paid once per *write* rather than once per read, and `view_of`
            // runs 45.4 M times over an 800-year run — R-O70's standing note
            // that a `ln` on the hot path is what `bio_max_band` exists to
            // delete, applied to the caller that was still recomputing it.
            biosphere: f.bio_max_band,
            mineral_bands: self.mineral_bands(e),
            owner: self.world.owner.get(e).copied(),
            pop_level: self.bands.level(*self.world.population.get(e).unwrap()),
            // Player-relative: `view_for` fills it from the seat's field.
            centrality: 0.0,
        }
    }

    /// **Seat `p`'s centrality field, current** (T-07). Rebuilds it when it is
    /// stale — a center lost, or `centrality_scale` written — and is otherwise
    /// a comparison. Call before building views for `p`.
    ///
    /// The field is a running maximum, and a maximum does not depend on the
    /// order its terms arrive in, so a rebuild reproduces the running field
    /// bit for bit. Only a lost center needs the rebuild: a maximum cannot be
    /// taken back.
    fn ensure_hub_field(&mut self, p: usize) {
        let scale = self.world.doctrine.get(self.player_entity[p]).unwrap().rank.centrality_scale;
        if self.hub_field_scale[p] == scale {
            return;
        }
        self.hub_field[p] = vec![0.0; self.planet_entity.len()];
        self.hub_field_scale[p] = scale;
        for i in 0..self.owned_planets[p].len() {
            let c = self.owned_planets[p][i];
            self.add_center_to_hub_field(p, c);
        }
    }

    /// Raises every planet's field for seat `p` to one center's term,
    /// `exp(−d / s)`, where that term is larger: the nearest center sets the
    /// field. One pass over the planets per founding (~3,400 a run on the
    /// standard bed), so the accurate `exp`, not the hot-path fit.
    fn add_center_to_hub_field(&mut self, p: usize, center: Entity) {
        let at = *self.world.position.get(center).unwrap();
        let scale = self.hub_field_scale[p];
        for (i, &e) in self.planet_entity.iter().enumerate() {
            let d = self.world.position.get(e).unwrap().distance(at);
            let term = crate::transcendental::exp(-d / scale);
            if term > self.hub_field[p][i] {
                self.hub_field[p][i] = term;
            }
        }
    }

    /// The view of planet `e` **as seat `p` ranks it** — the shared fields
    /// plus `p`'s centrality there. Call [`Self::ensure_hub_field`] for `p`
    /// first.
    fn view_for(&self, e: Entity, p: usize) -> PlanetView {
        let mut v = self.view_of(e);
        v.centrality = self.hub_field[p][v.id.0 as usize];
        v
    }

    /// Whether `e` is a planet some empire owns — a place with a yard.
    fn owns_planet(&self, e: Entity) -> bool {
        self.world.planet_id.contains(e) && self.world.owner.contains(e)
    }

    /// **What the owner of planet `e` holds there** (T-134) — the minerals its
    /// yard spends. The same quantity as ore waiting on a rock or unloaded from
    /// a hold: one entry in [`Self::stock`], read at a planet the empire owns.
    /// `None` for a planet nobody owns.
    fn held_at(&self, e: Entity) -> Option<&Minerals> {
        self.holdings.owned.get(e)
    }

    /// Mutable [`Self::held_at`].
    fn held_at_mut(&mut self, e: Entity) -> Option<&mut Minerals> {
        self.holdings.owned.get_mut(e)
    }

    /// **Empire `p`'s minerals at planet `at`** (T-134), `None` if it holds
    /// nothing there — the one read of [`Holdings`].
    fn holding(&self, p: u32, at: Entity) -> Option<&Minerals> {
        if self.world.owner.get(at).is_some_and(|o| o.0 == p) {
            self.holdings.owned.get(at)
        } else {
            self.holdings.elsewhere.get(&(p, at.0))
        }
    }

    /// Mutable [`Self::holding`], creating an empty holding if there was none.
    fn holding_mut(&mut self, p: u32, at: Entity) -> &mut Minerals {
        if self.world.owner.get(at).is_some_and(|o| o.0 == p) && self.world.planet_id.contains(at) {
            self.holdings.owned.entry_or_insert_with(at, Minerals::default)
        } else {
            self.holdings.elsewhere.entry((p, at.0)).or_default()
        }
    }

    /// **The only sanctioned way to give a planet an owner.**
    ///
    /// Ownership is what moves `owned_planets` and the centrality field
    /// ([`Self::ensure_hub_field`]), so both are written here and nowhere else.
    /// Writing `world.owner` directly for a *planet* leaves every subsequent
    /// rank reading a stale field — silently, and only on some seeds.
    fn claim_planet(&mut self, planet: Entity, owner: PlayerId) {
        self.claims += 1;
        let prev = self.world.owner.get(planet).copied();
        if let Some(prev) = prev {
            self.owned_planets[prev.0 as usize].retain(|&e| e != planet);
        }
        self.world.owner.insert(planet, owner);
        let list = &mut self.owned_planets[owner.0 as usize];
        if let Err(at) = list.binary_search(&planet) {
            list.insert(at, planet);
        }
        // What the claimant already held here is now its holding at a planet it
        // owns: the same minerals, moved to the owned index (see `Holdings`).
        let there = self.holdings.elsewhere.remove(&(owner.0, planet.0)).unwrap_or_default();
        let h = self.holdings.owned.entry_or_insert_with(planet, Minerals::default);
        h.add_all(&there);
        if let Some(prev) = prev {
            self.hub_field_scale[prev.0 as usize] = f64::NAN;
        }
        let o = owner.0 as usize;
        if !self.hub_field_scale[o].is_nan() && prev != Some(owner) {
            self.add_center_to_hub_field(o, planet);
        }
    }

    /// **What a center will pay for one kilotonne of each color, in `$`/kt**
    /// (politics §3.2, T-84), Cyan, Magenta, Yellow.
    ///
    /// ```text
    /// wtp_c = base_value[c] · doctrine_demand[c] · color_pressure_c(center) · forge premium
    /// ```
    ///
    /// The fourth term §3.2 names — `risk_discount(counterparty)` — is not here
    /// because it is a property of *whom you are trading with*, not of what you
    /// want, so it belongs at match time and needs reputation (T-86).
    ///
    /// The two Doctrine fields default to the works mix
    /// (`Hyades_industry.md` §6.10) rather than to a second independent
    /// statement of what an empire wants.
    ///
    /// All three colors at once, because every caller reads more than one and
    /// each color's pressure reads the same bill (appendix §D.47: per-color
    /// calls re-read it and doubled the cost of an event).
    fn willingness_to_pay(&self, center: Entity, doctrine: &Doctrine) -> [f64; 3] {
        let d = self.demand_of(center, doctrine);
        core::array::from_fn(|i| doctrine.base_value[i] * doctrine.doctrine_demand[i] * d[i])
    }

    /// **How hard a center pulls on each color**: its
    /// [`Self::color_pressure_of`], times [`Doctrine::forge_premium`] at a
    /// forge — the one factor the Exchange's bids, a center's offer test and
    /// freight's delivery score all read, so a forge outbids and out-pulls
    /// every other use by the same margin.
    fn demand_of(&self, center: Entity, doctrine: &Doctrine) -> [f64; 3] {
        let premium = self.forge_premium_at(center, doctrine);
        self.color_pressure_of(center, doctrine).map(|p| p * premium)
    }

    /// **A center's pressure on each color** (T-147, R-P19): the share of its
    /// next works bill in that color it does not hold, `1 − held_c / bill_c`,
    /// clamped to `[0, 1]`; `1` at a forge, which forges whatever it holds.
    ///
    /// *Supersedes* the total-based [`Self::mineral_pressure_of`] in every
    /// price. That one reads the bank's total against the bill's total, so a
    /// center holding more than its bill in all but one color read zero and
    /// priced the color it lacked at zero: no bid on the Exchange, no hauler
    /// routed to it, and its bank stood there for the rest of the run
    /// (appendix §D.45).
    fn color_pressure_of(&self, center: Entity, doctrine: &Doctrine) -> [f64; 3] {
        if self.is_forge(center) {
            return [1.0; 3];
        }
        let Some(o) = self.world.owner.get(center).copied() else { return [0.0; 3] };
        self.center_book(center, o).map_or([0.0; 3], |b| b.pressure(doctrine.completion_exponent))
    }

    /// **[`Doctrine::forge_premium`] at a forge, falling with what it holds**
    /// (T-147, the author's ruling: a forge's price varies with its holding);
    /// `1` elsewhere.
    ///
    /// ```text
    /// premium · B / (B + H)
    /// ```
    ///
    /// `H` is everything the forge holds, every tier, kt; `B` the price of a
    /// whole Band IV works stock, kt — the ladder's own scale, no new constant.
    /// An empty forge bids the full premium, one holding `B` half of it, and
    /// one holding `(premium − 1)·B` what an ordinary center pays at full
    /// pressure. Nothing consumes supers or apex card-free, so a forge's
    /// holding grows and its pull on freight falls (appendix §D.46).
    fn forge_premium_at(&self, center: Entity, doctrine: &Doctrine) -> f64 {
        if self.is_forge(center) {
            let b = doctrine.forge_holding_scale
                * infra_price_at_band(BandTier::MAX_PLAYABLE.band().bands() as usize, &self.config).kilotons();
            let h = self.held_at(center).map_or(0.0, |m| m.total().kilotons());
            let floor = doctrine.forge_price_floor;
            floor + (doctrine.forge_premium - floor) * b / (b + h)
        } else {
            1.0
        }
    }

    /// **Which of a seat's ordered Designs a Design write bills in supers or
    /// apex**: the Medium and General colonizers, the miner, the scout and the
    /// picket, in that order — the orders whose price a forge's production
    /// context carries. A Design whose own bill is basics counts when its twin
    /// is what `center` would pay ([`Self::bill_at`]): a forge falls back to
    /// no basics-only order.
    fn super_billed_designs(&self, p: usize, center: Entity, doctrine: &Doctrine, general_hull: HullType) -> [bool; 5] {
        let Some(roster) = self.world.roster.get(self.player_entity[p]) else { return [false; 5] };
        let standing = Standing::of(doctrine);
        let billed = |(h, c): (HullType, Class)| {
            !roster.bill_for(h, c).is_basics()
                || !self.bill_at(p, center, h, c, self.design_price(doctrine, h, c)).is_basics()
        };
        [
            billed((HullType::MediumSystems, class_ordered_for(HullType::MediumSystems))),
            billed((general_hull, class_ordered_for(general_hull))),
            billed((HullType::LimitedSystems, class_ordered_for(HullType::LimitedSystems))),
            billed(standing.design_for(Role::Scout)),
            billed(standing.design_for(Role::Picket)),
        ]
    }

    /// The event counters a declined decision at `center` is conditioned on.
    fn decision_events(&self, center: Entity) -> Option<(u64, u64, usize, u64, usize, u64, u64)> {
        let p = self.world.owner.get(center)?.0 as usize;
        let k = self.world.knowledge.get(self.player_entity[p])?;
        let reserve = self.reserve_miners[p].len() + self.reserve_freighters[p].len();
        Some((
            self.scanned_colony_class[p],
            self.scanned_mining_class[p],
            k.targeted.set,
            self.claims,
            reserve,
            self.cards_played,
            self.shipping[p].appeared,
        ))
    }

    /// **Count a newly scanned world by the class it can rank as** for empire
    /// `p` — colony or production center (which no center's bank moves), or
    /// mining outpost at full mineral pressure (the most a center's bank can
    /// make of it). A world that ranks Barren even then can change no
    /// decision, and is not counted ([`Declined`]).
    fn note_scanned(&mut self, p: usize, pid: PlanetId) {
        let e = self.planet_entity[pid.0 as usize];
        let pe = self.player_entity[p];
        let doctrine = *self.world.doctrine.get(pe).unwrap();
        // The most each color's price can reach ([`Self::color_prices`]), as
        // `mineral_pressure` is taken at its most: a world counted here is one
        // some state of the bank can make rank, so a decision waiting on scans
        // is never left waiting on one that could have changed it.
        let rctx = RankContext { color_price: [Self::color_price_ceiling(&doctrine.rank); 3], mineral_pressure: 1.0 };
        self.ensure_hub_field(p);
        let view = self.view_for(e, p);
        match self.autopilots[p].rank(&doctrine, &view, &rctx).class {
            PlanetClass::ProductionCenter | PlanetClass::Colony => self.scanned_colony_class[p] += 1,
            PlanetClass::MiningOutpost => self.scanned_mining_class[p] += 1,
            PlanetClass::Barren => {}
        }
    }

    /// The sentries `center`'s Doctrine wants now.
    fn sentries_wanted_at(&self, center: Entity) -> u32 {
        let Some(o) = self.world.owner.get(center) else { return 0 };
        let lost = self.sentries_lost.get(&center.0).copied().unwrap_or(0);
        Standing::of(&self.doctrine_of(o.0 as usize)).sentries_wanted(
            self.defended_at(center),
            self.sentry_price(),
            lost,
        )
    }

    /// **Record what a declined decision at `center` waits on** ([`Declined`]):
    /// `above` is the cheapest price its bank could not pay, `infra_bill` the
    /// whole Band it could not pay in every color.
    fn record_declined(&mut self, center: Entity, above: Price, infra_bill: [Price; 3]) {
        let Some(events) = self.decision_events(center) else { return };
        let level = self.bands.level(self.world.population.get(center).copied().unwrap_or(Kilotons::ZERO));
        let infra = self.world.factors.get(center).map_or(Price::ZERO, |f| f.infra);
        let sentries = self.sentries_wanted_at(center);
        let bank = self.held_at(center).copied().unwrap_or_default();
        let saving = bank.spendable_total() < above || !can_pay_bill(&bank, &infra_bill);
        self.declined.insert(center.0, Declined { saving, events, level, infra, sentries, above, infra_bill });
    }

    /// **Has nothing a declined decision at `center` waited on moved?** Then
    /// asking again would reach the same answer by the same road, and the tick
    /// skips it.
    fn still_declined(&self, center: Entity) -> bool {
        let Some(d) = self.declined.get(&center.0) else { return false };
        let Some(bank) = self.held_at(center) else { return false };
        let level = self.bands.level(self.world.population.get(center).copied().unwrap_or(Kilotons::ZERO));
        let infra = self.world.factors.get(center).map_or(Price::ZERO, |f| f.infra);
        let events = self.decision_events(center);
        // A saving center waits on money; the pool and the reserve move what
        // it would buy, not whether it can (the author's ruling: a decision is
        // conditioned on the events that can change it).
        let pool_quiet = if d.saving { events.is_some_and(|e| e.5 == d.events.5) } else { events == Some(d.events) };
        pool_quiet
            && level == d.level
            && infra == d.infra
            && bank.spendable_total() < d.above
            && !can_pay_bill(bank, &d.infra_bill)
            && self.sentries_wanted_at(center) == d.sentries
    }

    /// **What the yard charges for one hull of a Design**: the sentry's price
    /// (hull and magazine) for the sentry, the hull's price otherwise. Read
    /// from the Design, not the shell: the sentry shares Limited Offensive
    /// with the picket and the miner shares Limited Systems with the scout,
    /// and a forge's context prices those orders differently (galaxy §4.5).
    fn design_price(&self, doctrine: &Doctrine, hull: HullType, class: Class) -> Price {
        if (hull, class) == Standing::of(doctrine).design_for(Role::Sentry) {
            self.sentry_price()
        } else {
            hull_cost(hull, &self.config)
        }
    }

    /// **A forge**: a center whose population reads `Band IV` (galaxy §4.5).
    /// It synthesizes, and its basics are kept for synthesis.
    fn is_forge(&self, center: Entity) -> bool {
        self.world.owner.contains(center)
            && self.world.population.get(center).is_some_and(|&pop| self.bands.level(pop) >= BandTier::IV)
    }

    /// **Post every empire's bids and asks to the cross-empire books** (T-84).
    ///
    /// Runs at the round barrier and rebuilds the books from scratch, because
    /// §10.5 clears a **set** rather than a stream: a book carried across rounds
    /// would make a stale offer's position in it depend on when it was posted,
    /// which is the event-ordering dependence per-round clearing exists to
    /// avoid.
    ///
    /// **A center bids for what it is short of and asks with what it is long
    /// of**, both read off the same place — its own bank against its own next
    /// works bill. That is what makes this move Yellow from the Yellow-rich to
    /// the Yellow-poor rather than shuffling mass at random: T-73 measured
    /// 1,494 of 1,515 banks single-colored, so nearly every center is
    /// simultaneously long one color and short the other two.
    ///
    /// **Nothing clears yet.** This stage is inert by construction (§10.7
    /// stages 1–3) and the guard is a bit-identical bed.
    fn post_exchange_offers(&mut self) {
        for m in self.exchange.markets.iter_mut() {
            *m = Market::default();
        }
        let players = self.player_entity.len();
        for p in 0..players {
            let pe = self.player_entity[p];
            let doctrine = *self.world.doctrine.get(pe).unwrap();
            let owner = PlayerId(p as u32);
            // **Sell only what no center of yours is waiting on** (§10.4): the
            // empire's own refined shortfall comes off its refined asks first.
            let mut empire_short = [0.0f64; 4];
            for k in 0..self.owned_planets[p].len() {
                let short = self.refined_need(self.owned_planets[p][k]);
                for i in 0..4 {
                    empire_short[i] += short[i].kilotons();
                }
            }
            // Planet-id order, which is the engine's canonical iteration order
            // and the only one every client agrees on before the round exists.
            for k in 0..self.planet_entity.len() {
                let e = self.planet_entity[k];
                if self.world.owner.get(e).copied() != Some(owner) {
                    continue;
                }
                let deficit = self.color_deficit(e, owner);
                // What a standing order leaves (§10.4): reserved stock is not
                // for sale.
                let bank = self.available_at(e);
                let pos = *self.world.position.get(e).unwrap();
                let at = [pos.x, pos.y, pos.z];
                let wtp = self.willingness_to_pay(e, &doctrine);
                for (i, &c) in Basic::ALL.iter().enumerate() {
                    let short = deficit[i].kilotons();
                    if short > 1e-9 {
                        let price = wtp[i];
                        if price > 0.0 {
                            self.exchange.posted[i].0 += 1;
                            self.exchange.markets[i].bids.push(matching::Offer {
                                entity: e.0,
                                price,
                                qty: short,
                                pos: at,
                                owner,
                            });
                        }
                    } else {
                        // Long: whatever this bill does not claim is sellable.
                        // A center with no bill to pay is long everything it
                        // holds, which is exactly the Yellow-rich empire the
                        // Yellow-poor one needs to reach.
                        let spare = bank.get_basic(c);
                        if spare > 1e-9 {
                            self.exchange.posted[i].1 += 1;
                            self.exchange.markets[i].asks.push(matching::Offer {
                                entity: e.0,
                                price: wtp[i],
                                qty: spare,
                                pos: at,
                                owner,
                            });
                        }
                    }
                }
                self.post_refined_offers(e, owner, &doctrine, &bank, &mut empire_short);
                self.post_ordnance_offers(e, owner, &doctrine, &deficit, &bank);
            }
        }

        // **Every holding is the same quantity, so every holding can sell**
        // (T-134). Ore an empire holds where it has no yard is sellable for the
        // part its own haulers cannot move this round — the same measure that
        // limits what a buyer can take delivery of — and it asks nothing for
        // it: ore that will not move before the next barrier is worth nothing
        // to its owner within the round. Amounts in each color in proportion
        // to what the holding contains.
        let away: Vec<((u32, u64), Minerals)> = self.holdings.elsewhere.iter().map(|(k, m)| (*k, *m)).collect();
        let trades_ordnance: Vec<bool> =
            (0..players).map(|p| Standing::of(&self.doctrine_of(p)).trades_ordnance()).collect();
        for ((p, at), m) in away {
            // Every tier: supers and apex a contract delivered to a rock are
            // held there like ore.
            let total = m.total().kilotons();
            let moved = self.exchange.haul.get(&(p, at)).copied().unwrap_or(0.0);
            let spare = total - moved;
            if spare <= 1e-9 || total <= 0.0 {
                continue;
            }
            let Some(pos) = self.world.position.get(Entity(at)).copied() else {
                continue;
            };
            for (i, &c) in Material::ALL.iter().enumerate() {
                // The ordnance book is the Doctrine's to open (T-139).
                if c == Material::Ordnance && !trades_ordnance[p as usize] {
                    continue;
                }
                let qty = spare * m.get(c) / total;
                if qty > 1e-9 {
                    self.exchange.posted[i].1 += 1;
                    self.exchange.markets[i].asks.push(matching::Offer {
                        entity: at,
                        price: 0.0,
                        qty,
                        pos: [pos.x, pos.y, pos.z],
                        owner: PlayerId(p),
                    });
                }
            }
        }
    }

    /// **A center's offers in the refined books** — supers and apex.
    ///
    /// - **Bids** for what its last declined order still lacks, at
    ///   [`Self::refined_wtp`].
    /// - **Asks** for what it holds above that order, at its own price (zero:
    ///   a center with a surplus is not short).
    ///
    /// A forge (galaxy §4.5, R-MX18) bids, at its premium, for the supers that
    /// complete a balanced set, and asks zero for the rest of what it has
    /// forged — nothing it has yet to make. An ask at the precursors' cost
    /// would equal an ordinary center's bid, which the clearing discounts by
    /// transit, so it would never sell to an order.
    fn post_refined_offers(
        &mut self,
        e: Entity,
        owner: PlayerId,
        doctrine: &Doctrine,
        bank: &Minerals,
        empire_short: &mut [f64; 4],
    ) {
        let pos = *self.world.position.get(e).unwrap();
        let at = [pos.x, pos.y, pos.z];
        let short = self.refined_need(e);
        for (i, &m) in Material::REFINED.iter().enumerate() {
            let book = 3 + i;
            if short[i].kilotons() > 1e-9 {
                let price = self.refined_wtp(e, i, doctrine);
                if price > 0.0 {
                    self.exchange.posted[book].0 += 1;
                    self.exchange.markets[book].bids.push(matching::Offer {
                        entity: e.0,
                        price,
                        qty: short[i].kilotons(),
                        pos: at,
                        owner,
                    });
                }
                continue;
            }
            // `bank` is what the standing order leaves, so the center's own
            // need is already out; the empire's other centers come next.
            let mut spare = bank.get(m).max(0.0);
            let kept = spare.min(empire_short[i]);
            empire_short[i] -= kept;
            spare -= kept;
            if spare > 1e-9 {
                self.exchange.posted[book].1 += 1;
                self.exchange.markets[book].asks.push(matching::Offer {
                    entity: e.0,
                    price: self.refined_wtp(e, i, doctrine),
                    qty: spare,
                    pos: at,
                    owner,
                });
            }
        }
    }

    /// **What each empire's haulers carry away from a planet in one round**
    /// (T-134), kilotonnes, keyed `(empire, planet)`.
    ///
    /// Each hauler based at a rock carries one full hold per laden round trip
    /// to the center it serves, so over `years_per_round` it moves
    /// `hold · years_per_round / round_trip`. Nothing here is a new constant:
    /// the hold is the hull's, the trip is its own drive over the distance, and
    /// the interval is the round's.
    fn haul_per_round(&self) -> BTreeMap<(u32, u64), f64> {
        let mut out: BTreeMap<(u32, u64), f64> = BTreeMap::new();
        for (k, sh) in self.world.shuttle.items.iter().enumerate() {
            let Some(sh) = sh else { continue };
            let e = Entity(k as u64);
            if self.world.role.get(e).copied() != Some(Role::Freighter) {
                continue;
            }
            let (Some(o), Some(&hull)) = (self.world.owner.get(e), self.world.hull_type.get(e)) else {
                continue;
            };
            let (Some(from), Some(to)) = (self.world.position.get(sh.base), self.world.position.get(sh.destination))
            else {
                continue;
            };
            let hold = hull.cargo_capacity(&self.config);
            let trip = 2.0 * math::ship_travel_years(from.distance(*to), G * self.thrust_to_mass(hull, hold));
            if trip > 0.0 {
                *out.entry((o.0, sh.base.0)).or_default() += hold.kilotons() * self.config.years_per_round / trip;
            }
        }
        out
    }

    /// **How much more of color `c` empire `p` can take delivery of at planet
    /// `at` this round** (T-134): unlimited where it has a yard, otherwise what
    /// its haulers carry away in a round less what already waits there.
    fn delivery_room(&self, p: u32, at: Entity, c: Material) -> f64 {
        if self.world.owner.get(at).is_some_and(|o| o.0 == p) {
            return f64::INFINITY;
        }
        let moved = self.exchange.haul.get(&(p, at.0)).copied().unwrap_or(0.0);
        let waiting = self.holding(p, at).map_or(0.0, |m| m.get(c));
        (moved - waiting).max(0.0)
    }

    /// **The outposts an empire has crew standing on**, in outpost-id order
    /// (T-85). The candidate venues it can settle a trade at.
    fn worked_outposts(&self, p: PlayerId) -> Vec<u64> {
        self.mine_crew
            .range((p.0, 0u64)..=(p.0, u64::MAX))
            .filter(|(_, crew)| !crew.is_empty())
            .map(|((_, o), _)| *o)
            .collect()
    }

    /// **Where two empires can hand goods over** — a rock they both work
    /// (`Hyades_politics_trade_and_intelligence.md` §2.3, T-85).
    ///
    /// **R-P17, decided — and not as it was first framed.** The venue is the
    /// shared rock nearest **the party making this delivery**, because a
    /// contract has *two* drops and each side ships its own (see
    /// [`Contract::buyer_drop`]). The first formulation minimized the two
    /// parties' *summed* transit, which is the right answer only if there is one
    /// venue for both legs — and there is not.
    ///
    /// `None` means these two empires cannot trade at all right now, and that is
    /// the mechanic rather than a failure: **geography is the trade
    /// constraint.** An empire with no rock in common with anyone is landlocked,
    /// and reaching one is a reason to go somewhere.
    ///
    /// `mine` and `theirs` are the two empires' [`Self::worked_outposts`],
    /// read once per barrier by the caller. [`Self::nearest_first`] orders the
    /// result from a shipper: the nearest is where a leg is priced, and the
    /// rest are where it spills when the buyer has no more room there.
    fn common_rocks(mine: &[u64], theirs: &[u64]) -> Vec<u64> {
        // Both lists are id-sorted, so this is a linear merge rather than a
        // nested scan — a center can work thousands of rocks (§4.5).
        let mut out = Vec::new();
        let (mut i, mut j) = (0usize, 0usize);
        while i < mine.len() && j < theirs.len() {
            match mine[i].cmp(&theirs[j]) {
                Ordering::Less => i += 1,
                Ordering::Greater => j += 1,
                Ordering::Equal => {
                    out.push(mine[i]);
                    i += 1;
                    j += 1;
                }
            }
        }
        out
    }

    /// `rocks` ordered nearest `ship_from` first, with their distances; id
    /// breaks ties, so the order is total and does not depend on which party
    /// is named first.
    fn nearest_first(&self, rocks: &[u64], ship_from: Vec3) -> Vec<(f64, u64)> {
        let mut out: Vec<(f64, u64)> = rocks
            .iter()
            .filter_map(|&o| self.world.position.get(Entity(o)).map(|at| (ship_from.distance(*at), o)))
            .collect();
        out.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        out
    }

    /// **Clear every color book into escrowed contracts** (§10.5, T-85).
    ///
    /// The first stage of the Exchange that is **not** inert, and §10.7 says to
    /// expect it to move the bed rather than assume it will not — it is the same
    /// shape as the industry stage that broke §6.7's neutrality plan, because it
    /// changes what a purchase costs.
    ///
    /// Three filters between a `Fill` and a `Contract`, and each one is a design
    /// statement rather than a guard:
    ///
    /// - **No self-trades.** An empire filling its own ask is a no-op that would
    ///   burn `$` and move nothing. §4's Corner — buying a mineral you have no
    ///   use for so a rival cannot have it — is a *different* play and stays
    ///   legal, because it has a real counterparty.
    /// - **A shared venue, or no trade.** §10.6: goods change hands at a rock
    ///   both parties work. This is what makes trade geographic.
    /// - **What the purse can actually pay.** Escrow is locked at match, so a
    ///   bid beyond the ledger is trimmed to what it can fund rather than
    ///   creating a debt nobody agreed to.
    fn clear_exchange(&mut self) {
        let now = self.clock;
        let lambda = self.config.trade_decay_lambda;
        let players = self.player_entity.len();
        // The rocks a seller and a buyer both work do not depend on where the
        // seller ships from or on the color, so the set is found once per
        // (seller, buyer) this barrier; the buyer's total room over it once per
        // color. A route needs only the nearest of them, and the full
        // nearest-first order is built only where a flow has to be placed.
        let worked: Vec<Vec<u64>> = (0..players).map(|p| self.worked_outposts(PlayerId(p as u32))).collect();
        let mut shared: BTreeMap<(u32, u32), Vec<u64>> = BTreeMap::new();
        let mut nearest: BTreeMap<(u32, u64, u32), Option<(f64, u64)>> = BTreeMap::new();
        // Room left at each (buyer, venue, color), drawn down as flows are placed.
        let mut room: BTreeMap<(u32, u64, usize), f64> = BTreeMap::new();
        // (color, flow, place sold from, venue, leg years), in color then flow order.
        let mut cleared: Vec<(usize, matching::Flow, Entity, Entity, f64)> = Vec::new();
        for i in 0..MATERIALS {
            // A book nobody bids in clears nothing; skipping it spares the
            // seller routes a card-free game never uses on the refined books.
            if self.exchange.markets[i].bids.is_empty() {
                continue;
            }
            let market = std::mem::take(&mut self.exchange.markets[i]);
            let (bids, asks) = (&market.bids, &market.asks);
            let mut buyers: Vec<PlayerId> = bids.iter().map(|b| b.owner).collect();
            buyers.sort();
            buyers.dedup();
            let color = Material::ALL[i];
            let mut total_room: BTreeMap<(u32, u32), f64> = BTreeMap::new();
            let mut routes: Vec<Vec<matching::Route>> = Vec::with_capacity(asks.len());
            let mut accel: Vec<f64> = Vec::with_capacity(asks.len());
            for a in asks {
                let mut rs = Vec::new();
                let s_at = *self.world.position.get(Entity(a.entity)).unwrap();
                // One laden leg of the seller's standing Freighter Design, the
                // lot aboard up to its hold — the same leg the contract flies,
                // so the price the clearing charged for transit is the burn the
                // settlement takes.
                let (hull, _) = Standing::of(&self.doctrine_of(a.owner.0 as usize)).design_for(Role::Freighter);
                let lot = Price::new(a.qty).on_scale::<units::Mass>().min(hull.cargo_capacity(&self.config));
                let g = G * self.thrust_to_mass(hull, lot);
                accel.push(g);
                for &b in buyers.iter().filter(|&&b| b != a.owner) {
                    let set = shared
                        .entry((a.owner.0, b.0))
                        .or_insert_with(|| Self::common_rocks(&worked[a.owner.0 as usize], &worked[b.0 as usize]));
                    let near = *nearest.entry((a.owner.0, a.entity, b.0)).or_insert_with(|| {
                        set.iter()
                            .filter_map(|&o| self.world.position.get(Entity(o)).map(|at| (s_at.distance(*at), o)))
                            .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)))
                    });
                    let Some((d, _)) = near else { continue };
                    // **The leg carries no more than the buyer can move on**:
                    // the buyer's room, this round, over every rock it shares
                    // with the seller.
                    let cap = *total_room.entry((a.owner.0, b.0)).or_insert_with(|| {
                        set.iter()
                            .map(|&o| {
                                *room.entry((b.0, o, i)).or_insert_with(|| self.delivery_room(b.0, Entity(o), color))
                            })
                            .sum()
                    });
                    let t = math::ship_travel_years(d, g);
                    rs.push(matching::Route { buyer: b, decay: lambda * t, cap });
                }
                routes.push(rs);
            }
            // Place each flow at the buyer's venues nearest the seller, as far
            // as each has room: two asks can reach one venue, and the room at a
            // venue is shared between them. What finds no room is not sold.
            for f in matching::clear_spatial(bids, asks, &routes) {
                let a = asks[f.ask];
                let place = Entity(a.entity);
                let s_at = *self.world.position.get(place).unwrap();
                let list = self.nearest_first(&shared[&(a.owner.0, f.buyer.0)], s_at);
                let mut left = f.qty;
                for (d, o) in list {
                    if left <= 1e-9 {
                        break;
                    }
                    let r = room
                        .entry((f.buyer.0, o, i))
                        .or_insert_with(|| self.delivery_room(f.buyer.0, Entity(o), color));
                    let take = left.min(*r);
                    if take <= 1e-9 {
                        continue;
                    }
                    *r -= take;
                    left -= take;
                    let mut g = f;
                    g.qty = take;
                    cleared.push((i, g, place, Entity(o), math::ship_travel_years(d, accel[f.ask])));
                }
            }
            self.exchange.markets[i] = market;
        }

        // **What the purse can actually pay.** Escrow is locked at clearing, so
        // an empire whose bill at its cleared prices exceeds its ledger has all
        // of its flows scaled by one factor — no flow is favored by the order
        // it was listed in.
        self.exchange.last_fill = vec![[0.0; MATERIALS]; players];
        self.exchange.last_fill_self = vec![[0.0; MATERIALS]; players];
        let mut bill = vec![0.0f64; players];
        for (_, f, _, _, _) in &cleared {
            bill[f.buyer.0 as usize] += f.qty * f.price;
        }
        let scale: Vec<f64> = (0..players)
            .map(|p| {
                let purse = self.purse_of(PlayerId(p as u32));
                if bill[p] <= purse {
                    1.0
                } else if purse > 0.0 {
                    purse / bill[p]
                } else {
                    0.0
                }
            })
            .collect();

        for (i, f, place, seller_drop, t) in cleared {
            self.exchange.fills += 1;
            let s = scale[f.buyer.0 as usize];
            if s < 1.0 {
                self.exchange.unfunded += 1;
            }
            let qty = f.qty * s;
            let escrow = qty * f.price;
            if qty <= 1e-9 || !escrow.is_finite() {
                continue;
            }
            self.exchange.last_fill[f.buyer.0 as usize][i] += qty;
            if f.seller == f.buyer {
                self.exchange.last_fill_self[f.buyer.0 as usize][i] += qty;
            }
            let pe = self.player_entity[f.buyer.0 as usize];
            self.credit(pe, -escrow);
            // The buyer's side is `$` in the default transaction, and `$` has no
            // location. A goods counter-leg is the buyer's own contract on
            // another color's book, with its own drop — which is how "leave
            // Yellow at X in exchange for Magenta at Y" is expressed.
            let buyer_drop = None;
            let id = self.exchange.next_id;
            self.exchange.next_id += 1;
            self.exchange.contracts.insert(
                id,
                Contract {
                    buyer: f.buyer,
                    seller: f.seller,
                    seller_center: place,
                    color: Material::ALL[i],
                    qty,
                    escrow,
                    seller_drop,
                    buyer_drop,
                    struck: now,
                },
            );
            if self.exchange_settlement {
                self.schedule(t, EventKind::ContractDue { id });
            }
        }
    }

    /// **A contract's freight arrives at its drop** (§3.3, §10.6, T-77).
    ///
    /// The ore leaves the seller's bank and lands in the **buyer's pile at the
    /// shared outpost** — not at the buyer's world. The buyer's own freighter
    /// collects it on the need-based route it was already flying, which is why
    /// this needs no cross-empire hull and why a foreign hull near a colony
    /// stays a card rather than the default.
    ///
    /// **Mass is conserved** (design law #11): every kilotonne debited from the
    /// seller is credited to the buyer, and the `$` burn is not mass — `$` was
    /// never in the mass ledger (R-P1).
    ///
    /// **Both outcomes share the burn, which is what §2.3's sink is.**
    ///
    /// | | seller gets | buyer gets | burned |
    /// |---|---|---|---|
    /// | delivered | `E · exp(−λ·t)` | the ore | `E · (1 − exp(−λ·t))` |
    /// | **defaulted** | nothing | `E · exp(−λ·t)` | the same |
    ///
    /// §3.3: *"the buyer loses the burn, the seller loses the cargo, the loss is
    /// shared"* — **which is what makes escorting worth paying for** (R-IND10,
    /// resolved there). A default is not a free option for the seller: it keeps
    /// nothing and forfeits the sale.
    ///
    /// Default here is *inability*, not malice — the bank is short because the
    /// center spent the ore, or lost the world. Deliberate default is a card
    /// (§7.2), and interdiction is T-86.
    fn sys_contract_due(&mut self, id: u64) {
        let Some(c) = self.exchange.contracts.remove(&id) else {
            return; // already settled or cancelled
        };
        let t = (self.clock - c.struck).max(0.0);
        let keep = transcendental::exp_in_minus_0_8_to_0(-self.config.trade_decay_lambda * t);
        let paid = c.escrow * keep;
        let burn = c.escrow - paid;

        // Does the seller still have it? `get_basic` is the color the contract
        // names, not the bank total — a center rich in Cyan cannot settle a
        // Yellow contract, which is the whole point of the color axis.
        // The seller's holding at the place it sells from (T-134): a world it
        // has since lost is no longer its holding, so that defaults too.
        let mut held = self.holding(c.seller.0, c.seller_center).map_or(0.0, |b| b.get(c.color));
        // **A center makes the rounds it sold** (T-139), from basics.
        if held + 1e-9 < c.qty && c.color == Material::Ordnance && self.owns_planet(c.seller_center) {
            self.fabricate_rounds(c.seller.0, c.seller_center, c.qty - held);
            held = self.holding(c.seller.0, c.seller_center).map_or(0.0, |b| b.get(c.color));
        }
        let delivered = held + 1e-9 >= c.qty;

        if delivered {
            self.holding_mut(c.seller.0, c.seller_center).add(c.color, -c.qty);
            // **Into the buyer's own holding at that rock** — which is already
            // keyed `(player, planet)` and is already what a laden
            // freighter loads from, so the collection leg needs no new code at
            // all. The buyer's hauler picks the ore up on the route it was
            // flying anyway, which is the amendment's whole claim made literal.
            self.holding_mut(c.buyer.0, c.seller_drop).add(c.color, c.qty);
            let se = self.player_entity[c.seller.0 as usize];
            self.credit(se, paid);
            self.exchange.settled += 1;
            self.exchange.traded[c.color as usize] += c.qty;
            self.exchange.flows.entry(c.buyer.0).or_default().0[c.color as usize] += c.qty;
            self.exchange.flows.entry(c.seller.0).or_default().1[c.color as usize] += c.qty;
        } else {
            let be = self.player_entity[c.buyer.0 as usize];
            self.credit(be, paid);
            self.exchange.defaulted += 1;
        }
        self.exchange.burned += burn;
    }

    /// Contracts in flight, and what the Exchange has settled and burned.
    /// Diagnostic — §10.8's guard is a census, not a scalar.
    pub fn exchange_state(&self) -> (usize, u64, f64) {
        (self.exchange.contracts.len(), self.exchange.settled, self.exchange.burned)
    }

    /// Contracts that **defaulted** — the seller's bank was short the color it
    /// owed, or it had lost the world, when the freight came due (§3.3).
    pub fn exchange_defaults(&self) -> u64 {
        self.exchange.defaulted
    }

    /// Turn the whole Exchange off — posting, clearing and settlement (T-77).
    ///
    /// The ablation `AGENTS.md` §2 puts first among the three kinds of proof:
    /// "trade narrowed color dispersion" is only a claim if there is a run
    /// without trade to compare against.
    pub fn set_exchange_enabled(&mut self, on: bool) {
        self.exchange_posting = on;
        self.exchange_settlement = on;
    }

    /// Kilotons delivered per color, in `Basic::ALL` order.
    pub fn exchange_traded(&self) -> [f64; MATERIALS] {
        self.exchange.traded
    }

    /// **What empire `p` has bought and sold on the Exchange**, delivered
    /// kilotonnes per material (`Material::ALL` order) — the per-seat split of
    /// [`Self::exchange_traded`].
    pub fn exchange_flows(&self, p: PlayerId) -> ([f64; MATERIALS], [f64; MATERIALS]) {
        self.exchange.flows.get(&p.0).copied().unwrap_or(([0.0; MATERIALS], [0.0; MATERIALS]))
    }

    /// **What an empire's centers want and cannot afford**, per color (kt).
    ///
    /// The sum of `color_deficit` over every center it owns — each center's
    /// shortfall against its **next** infrastructure whole Band, in the colors that
    /// whole Band is billed in. This is demand in the only sense the engine has one:
    /// a purchase a center would make and cannot.
    ///
    /// Paired with [`Self::outpost_holdings`] it answers the question that
    /// matters about the mineral economy: **is ore sitting idle at outposts
    /// while centers are short of it?** If both are large at once, the binding
    /// constraint is *transport*, not extraction — and no amount of mining or
    /// trading fixes it.
    pub fn unmet_color_demand(&self, p: PlayerId) -> [Price; 3] {
        let mut out = [Price::ZERO; 3];
        for &e in &self.planet_entity {
            if self.world.owner.get(e).copied() != Some(p) {
                continue;
            }
            let d = self.color_deficit(e, p);
            for i in 0..3 {
                out[i] += d[i];
            }
        }
        out
    }

    /// **What an empire holds above its centers' next bills**, per color: each
    /// center's bank less its next works bill, where positive, summed — and
    /// the ore waiting at outposts, which no bill claims. A forge keeps its
    /// basics for synthesis and contributes nothing.
    ///
    /// Read beside [`Self::unmet_color_demand`]: a color short at some
    /// centers while this is large for the same color is held in the wrong
    /// place, which is a delivery problem and not a supply one.
    pub fn color_surplus(&self, p: PlayerId) -> [Price; 3] {
        let mut out = [Price::ZERO; 3];
        for &e in &self.owned_planets[p.0 as usize] {
            if self.is_forge(e) {
                continue;
            }
            let (Some(bill), Some(bank)) = (self.next_bill(e, p), self.held_at(e)) else { continue };
            for (i, &c) in Basic::ALL.iter().enumerate() {
                out[i] += (Price::new(bank.get_basic(c)) - bill[i]).max(Price::ZERO);
            }
        }
        let away = self.outpost_holdings(p);
        for (i, &c) in Basic::ALL.iter().enumerate() {
            out[i] += Price::new(away.get_basic(c));
        }
        out
    }

    /// **Read an empire's shipping backlog** ([`Shipping`]), at most once per
    /// economy tick: per color, the want-weighted mean of the prices its
    /// centers post ([`Self::willingness_to_pay`]); per rock it holds ore at,
    /// the ore its centers want ([`Self::color_deficit`], summed) beyond the
    /// holds of the haulers already based there, flying or not, which lift it
    /// on their next visits.
    fn refresh_shipping(&mut self, p: usize) {
        if self.shipping[p].at.is_some_and(|t| self.clock - t < self.config.cycle_years) {
            return;
        }
        let owner = PlayerId(p as u32);
        let doctrine = self.doctrine_of(p);
        let (mut want, mut paid) = ([0.0f64; 3], [0.0f64; 3]);
        for &e in &self.owned_planets[p] {
            let d = self.color_deficit(e, owner);
            if d.iter().all(|w| *w <= Price::ZERO) {
                continue;
            }
            let wtp = self.willingness_to_pay(e, &doctrine);
            for i in 0..3 {
                let w = d[i].kilotons();
                if w > 0.0 {
                    want[i] += w;
                    paid[i] += w * wtp[i];
                }
            }
        }
        let price: [f64; 3] = core::array::from_fn(|i| if want[i] > 0.0 { paid[i] / want[i] } else { 0.0 });
        let hold = HullType::MediumSystems.cargo_capacity(&self.config).kilotons();
        // The holds already based at each rock.
        let mut based: BTreeMap<u64, f64> = BTreeMap::new();
        for (k, sh) in self.world.shuttle.items.iter().enumerate() {
            let Some(sh) = sh else { continue };
            let e = Entity(k as u64);
            if self.world.owner.get(e).copied() != Some(owner)
                || self.world.role.get(e).copied() != Some(Role::Freighter)
            {
                continue;
            }
            let h = self.world.hull_type.get(e).copied().unwrap_or(HullType::MediumSystems);
            *based.entry(sh.base.0).or_default() += h.cargo_capacity(&self.config).kilotons();
        }
        let mut backlog = Vec::new();
        for (&(_, rock), pile) in self.holdings.elsewhere.range((p as u32, 0)..=(p as u32, u64::MAX)) {
            let wanted: [f64; 3] = core::array::from_fn(|i| pile.get_basic(Basic::ALL[i]).min(want[i]).max(0.0));
            let total: f64 = wanted.iter().sum();
            let lifted = based.get(&rock).copied().unwrap_or(0.0);
            if total > lifted {
                let keep = (total - lifted) / total;
                let (sent, lost) = self.hauler_record.get(&(p as u32, rock)).copied().unwrap_or((0, 0));
                let survives = if sent > 0 { 1.0 - f64::from(lost.min(sent)) / f64::from(sent) } else { 1.0 };
                backlog.push((rock, wanted.map(|w| w * keep), survives));
            }
        }
        let had = self.shipping[p].best.is_some();
        let s = &mut self.shipping[p];
        s.at = Some(self.clock);
        s.price = price;
        s.backlog = backlog;
        s.best = Self::best_backlog(&s.backlog, &s.price, hold);
        if !had && s.best.is_some() {
            s.appeared += 1;
        }
    }

    /// **What one hold of a rock's backlog is worth**, `$`: up to `hold` kt
    /// of the waiting ore at `price`, times the share of haulers sent there
    /// that were not lost there — a trip that does not come back delivers
    /// nothing (the risk premium of politics §3, read from the empire's own
    /// record rather than set).
    fn trip_worth(b: &[f64; 3], survives: f64, price: &[f64; 3], hold: f64) -> f64 {
        let total: f64 = b.iter().sum();
        let take = if total > 0.0 { (hold / total).min(1.0) } else { 0.0 };
        survives * (0..3).map(|i| b[i] * take * price[i]).sum::<f64>()
    }

    /// The entry of `backlog` one hold of which is worth most at `price`;
    /// rock id breaks ties.
    fn best_backlog(backlog: &[(u64, [f64; 3], f64)], price: &[f64; 3], hold: f64) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for (k, (_, b, survives)) in backlog.iter().enumerate() {
            let w = Self::trip_worth(b, *survives, price, hold);
            if w > 0.0 && best.is_none_or(|(_, bw)| w > bw) {
                best = Some((k, w));
            }
        }
        best.map(|(k, _)| k)
    }

    /// Every center of `owner`'s demand rows ([`DemandRow`]), in
    /// `owned_planets` order.
    fn demand_rows(&self, owner: PlayerId, doctrine: &Doctrine, refined: bool) -> Vec<DemandRow> {
        let owned = &self.owned_planets[owner.0 as usize];
        let mut rows = Vec::with_capacity(owned.len());
        for &e in owned {
            let book = self.center_book(e, owner);
            let want = book.map_or([Price::ZERO; 3], |b| b.deficit());
            let mut pays = [0.0; 3];
            if let Some(b) = book {
                let premium = self.forge_premium_at(e, doctrine);
                let pressure = b.pressure(doctrine.completion_exponent);
                for i in 0..3 {
                    pays[i] = doctrine.base_value[i] * doctrine.doctrine_demand[i] * (pressure[i] * premium);
                }
            }
            let (mut refined_want, mut refined_pays) = ([0.0; 4], [0.0; 4]);
            if refined {
                let rwant = self.refined_need(e);
                for i in 0..4 {
                    refined_want[i] = rwant[i].kilotons();
                    refined_pays[i] = self.refined_wtp(e, i, doctrine);
                }
            }
            rows.push(DemandRow {
                center: e,
                at: *self.world.position.get(e).unwrap(),
                want: want.map(|w| w.kilotons()),
                pays,
                bill: book.map(|b| b.bill),
                refined_want,
                refined_pays,
            });
        }
        rows
    }

    /// [`Self::demand_rows`] as `owner`'s Doctrine lets it be read: fresh, or
    /// from the table read within [`Doctrine::freight_price_age_years`]. A
    /// cargo carrying supers or apex is always priced fresh.
    fn shared_demand_rows(&self, owner: PlayerId, doctrine: &Doctrine, refined: bool) -> Rc<Vec<DemandRow>> {
        let age = doctrine.freight_price_age_years;
        if age <= 0.0 || refined {
            return Rc::new(self.demand_rows(owner, doctrine, refined));
        }
        let mut cache = self.demand_cache.borrow_mut();
        let slot = &mut cache[owner.0 as usize];
        if let Some((read, rows)) = slot.as_ref() {
            if self.clock - *read < age {
                return rows.clone();
            }
        }
        let rows = Rc::new(self.demand_rows(owner, doctrine, false));
        *slot = Some((self.clock, rows.clone()));
        rows
    }

    /// **A delivery committed against a seat's price table** (T-147): while
    /// [`Doctrine::freight_price_age_years`] keeps the table, the buyer's
    /// shortfall in it falls by what the hauler carries, so the next hauler
    /// deciding before the table is read again does not price the same
    /// shortfall. Nothing to do when the seat reads its centers fresh.
    fn net_committed_delivery(&mut self, seat: u32, buyer: Entity, cargo: &Minerals) {
        let mut cache = self.demand_cache.borrow_mut();
        let Some((_, rows)) = cache[seat as usize].as_mut() else { return };
        let Some(k) = rows.iter().position(|r| r.center == buyer) else { return };
        let row = &mut Rc::make_mut(rows)[k];
        for (i, &c) in Basic::ALL.iter().enumerate() {
            row.want[i] = (row.want[i] - cargo.get_basic(c)).max(0.0);
        }
    }

    /// [`Self::best_delivery_center`] over precomputed rows at `λ > 0`: the
    /// same scores in the same order.
    fn best_row(
        rows: &[DemandRow],
        lambda: f64,
        from: Vec3,
        cargo: &Minerals,
        refined: bool,
        accel: f64,
    ) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for (k, r) in rows.iter().enumerate() {
            let value = r.value(cargo, refined);
            if value <= 0.0 {
                continue;
            }
            // The discount is at most 1, so a value already below the best
            // score cannot reach it: skip the leg.
            if best.is_some_and(|(_, bs)| value < bs) {
                continue;
            }
            let t = math::ship_travel_years(from.distance(r.at), accel);
            let score = value * transcendental::exp_fast(-lambda * t);
            let better = match best {
                None => true,
                Some((bk, bs)) => score > bs || (score == bs && r.center.0 < rows[bk].center.0),
            };
            if better {
                best = Some((k, score));
            }
        }
        best.map(|(k, _)| k)
    }

    /// **Where a hauler at `from` goes next** (T-147, the author's direction:
    /// reprice the next leg at each stop). Two kinds of move, each valued at
    /// the buyer its cargo would be worth most to ([`Self::demand_value`] at
    /// [`Self::best_delivery_center`]'s choice), discounted by every leg before
    /// the delivery, `exp(−λ · Σ t)`:
    ///
    /// - **deliver** what is `aboard` now;
    /// - **detour** to one of `seat`'s piles, or to one of its centers for
    ///   what the center holds above its own next works bill (R-MX8), net of
    ///   what other haulers have claimed there, and deliver `aboard` plus
    ///   what that source adds — up to `room` kt, in the colors the empire pays
    ///   most for. The [`Doctrine::freight_shortlist`] best piles and best centers by an
    ///   upper bound at the prices the empire's centers post
    ///   ([`Shipping::price`]) are priced exactly; a center's load is capped
    ///   at what the Exchange's gate lets it ship to that buyer
    ///   ([`Self::center_offer`]).
    ///
    /// The larger wins; a detour carries what its buyer wants beyond what is
    /// aboard, which is what the hauler claims. `None` when nothing is worth
    /// carrying anywhere. Detours are offered only while there is `room` (a
    /// caller with no stop left passes none), and the pile the hauler stands
    /// on is one of them: each stop takes a color only
    /// up to its share of the room, so staying can be the best next stop
    /// (appendix §D.55). `rows` is the centers' side of the price when the
    /// caller already read it for a cargo of the same kind.
    ///
    /// Without centers among the sources the planner lost 41.5% of the tree
    /// composite by 1,500 yr: center-to-center freight is as large as outpost
    /// freight after 500 yr, and it stopped (appendix §D.54–§D.55).
    fn plan_next(
        &self,
        seat: u32,
        hull: HullType,
        from: Vec3,
        aboard: &Minerals,
        room: f64,
        rows: Option<&[DemandRow]>,
    ) -> Option<Next> {
        self.plan_next_valued(seat, hull, from, aboard, room, rows).map(|(n, _)| n)
    }

    /// [`Self::plan_next`] with the move's discounted value, `$`.
    fn plan_next_valued(
        &self,
        seat: u32,
        hull: HullType,
        from: Vec3,
        aboard: &Minerals,
        room: f64,
        rows: Option<&[DemandRow]>,
    ) -> Option<(Next, f64)> {
        let owner = PlayerId(seat);
        let doctrine = self.doctrine_of(seat as usize);
        let lambda = self.config.trade_decay_lambda;
        let refined = aboard.refined_total() > Price::ZERO;
        let laden = aboard.total() > Price::new(1e-9);
        if !laden && room <= 1e-9 {
            return None;
        }
        // Every center's side of the price, read once for every buyer this
        // call weighs.
        let built;
        let rows = match rows {
            Some(r) => r,
            None => {
                built = self.shared_demand_rows(owner, &doctrine, refined);
                &built[..]
            }
        };
        let pick = |at: Vec3, cargo: &Minerals, accel: f64| -> Option<usize> {
            if lambda <= 0.0 {
                let b = self.best_delivery_center(owner, at, cargo, accel)?;
                rows.iter().position(|r| r.center == b)
            } else {
                Self::best_row(rows, lambda, at, cargo, refined, accel)
            }
        };
        let mut best: Option<(Next, f64)> = None;
        if laden {
            let accel = G * self.thrust_to_mass(hull, Kilotons::new(aboard.total().kilotons()));
            if let Some(k) = pick(from, aboard, accel) {
                let r = &rows[k];
                let t = math::ship_travel_years(from.distance(r.at), accel);
                let v = r.value(aboard, refined) * transcendental::exp_fast(-lambda * t);
                best = Some((Next::Deliver(r.center), v));
            }
        }
        if room <= 1e-9 {
            return best;
        }
        let price = self.shipping.get(seat as usize)?.price;
        if price.iter().all(|x| *x <= 0.0) {
            return best;
        }
        let shortlist = doctrine.freight_shortlist;
        if shortlist == 0 {
            return best;
        }
        let mut order = [0usize, 1, 2];
        order.sort_by(|&a, &b| price[b].total_cmp(&price[a]).then(a.cmp(&b)));
        let leg = G * self.thrust_to_mass(hull, Kilotons::new(aboard.total().kilotons()));
        // One hold filled in the order the empire pays most for, from what a
        // source offers per color: what it takes and what that is worth at the
        // posted prices. More offered never fills for less, so a fill from an
        // upper bound on the offer bounds the fill from the offer.
        let fill = |offer: [f64; 3]| -> ([f64; 3], f64) {
            let mut left = room;
            let mut take = [0.0; 3];
            let mut value = 0.0;
            for &i in &order {
                if price[i] <= 0.0 || left <= 0.0 {
                    continue;
                }
                let q = offer[i].max(0.0).min(left);
                take[i] = q;
                left -= q;
                value += q * price[i];
            }
            (take, value)
        };
        // Whether a source worth at most `value` can enter a shortlist: the
        // discount is at most 1, and the margin keeps a bound computed by a
        // different sum of roundings from excluding what the exact sum admits.
        let may_enter = |short: &[(f64, u64, [f64; 3], f64, bool)], value: f64| {
            value > 0.0 && (short.len() < shortlist || value * (1.0 + 1e-9) > short[short.len() - 1].0)
        };
        let mut short: Vec<(f64, u64, [f64; 3], f64, bool)> = Vec::with_capacity(2 * shortlist + 1);
        for (&(_, rock), pile) in self.holdings.elsewhere.range((seat, 0)..=(seat, u64::MAX)) {
            let offer = Basic::ALL.map(|c| pile.get_basic(c));
            if !may_enter(&short, fill(offer).1) {
                continue;
            }
            let held = self.route_reserved.get(&(seat, rock)).copied().unwrap_or([0.0; 3]);
            let (take, value) = fill(core::array::from_fn(|i| offer[i] - held[i]));
            if value <= 0.0 || (short.len() == shortlist && value <= short[short.len() - 1].0) {
                continue;
            }
            let Some(&at) = self.world.position.get(Entity(rock)) else { continue };
            let t1 = math::ship_travel_years(from.distance(at), leg);
            let bound = value * transcendental::exp_fast(-lambda * t1);
            if short.len() < shortlist || bound > short[short.len() - 1].0 {
                let k = short.iter().position(|x| bound > x.0 || (bound == x.0 && rock < x.1)).unwrap_or(short.len());
                short.insert(k, (bound, rock, take, t1, false));
                short.truncate(shortlist);
            }
        }
        // **And a center's abundance** (R-MX8): what it holds above its own
        // next works bill, net of what haulers have already claimed there.
        // Priced exactly below at the Exchange's gate for its buyer.
        {
            let mut cshort: Vec<(f64, u64, [f64; 3], f64, bool)> = Vec::with_capacity(shortlist + 1);
            for r in rows {
                let (e, at) = (r.center, r.at);
                let Some(bill) = r.bill else { continue };
                // The bank bounds what is free of orders and forging.
                let Some(held_bank) = self.held_at(e) else { continue };
                let ub = Basic::ALL.map(|c| held_bank.get_basic(c));
                if !may_enter(&cshort, fill(core::array::from_fn(|i| ub[i] - bill[i].kilotons())).1) {
                    continue;
                }
                let bank = self.available_at(e);
                let held = self.route_reserved.get(&(seat, e.0)).copied().unwrap_or([0.0; 3]);
                let (take, value) =
                    fill(core::array::from_fn(|i| bank.get_basic(Basic::ALL[i]) - bill[i].kilotons() - held[i]));
                if value <= 0.0 || (cshort.len() == shortlist && value <= cshort[cshort.len() - 1].0) {
                    continue;
                }
                let t1 = math::ship_travel_years(from.distance(at), leg);
                let bound = value * transcendental::exp_fast(-lambda * t1);
                if cshort.len() < shortlist || bound > cshort[cshort.len() - 1].0 {
                    let k =
                        cshort.iter().position(|x| bound > x.0 || (bound == x.0 && e.0 < x.1)).unwrap_or(cshort.len());
                    cshort.insert(k, (bound, e.0, take, t1, true));
                    cshort.truncate(shortlist);
                }
            }
            short.extend(cshort);
        }
        for &(_, rock, take, t1, center) in &short {
            let at = *self.world.position.get(Entity(rock)).unwrap();
            let mut probe = *aboard;
            for (i, &c) in Basic::ALL.iter().enumerate() {
                probe.add_basic(c, take[i]);
            }
            let laden = G * self.thrust_to_mass(hull, Kilotons::new(probe.total().kilotons()));
            let Some(k) = pick(at, &probe, laden) else { continue };
            let buyer = &rows[k];
            let b = buyer.center;
            if center && b.0 == rock {
                continue;
            }
            let mut claim: [f64; 3] =
                core::array::from_fn(|i| take[i].min((buyer.want[i] - aboard.get_basic(Basic::ALL[i])).max(0.0)));
            if center {
                // What the Exchange would let this center ship to `b`.
                let wants = Amounts { basic: self.wanted_here(b, owner, aboard), refined: [Price::ZERO; 4] };
                let o = self.center_offer(owner, Entity(rock), b, &wants, laden);
                for (q, o) in claim.iter_mut().zip(o.basic) {
                    *q = q.min(o.kilotons());
                }
            }
            let mut probe = *aboard;
            for (i, &c) in Basic::ALL.iter().enumerate() {
                probe.add_basic(c, claim[i]);
            }
            if claim.iter().all(|q| *q <= 1e-9) {
                continue;
            }
            let t2 = math::ship_travel_years(at.distance(buyer.at), laden);
            let v = buyer.value(&probe, refined) * transcendental::exp_fast(-lambda * (t1 + t2));
            if best.as_ref().is_none_or(|(_, bv)| v > *bv) {
                best = Some((Next::Pickup(Entity(rock), claim, b), v));
            }
        }
        best.filter(|(_, v)| *v > 0.0)
    }

    /// Book `claim` kt at `pile` for `vehicle`.
    fn claim_route(&mut self, vehicle: Entity, seat: u32, pile: Entity, claim: [f64; 3]) {
        self.release_route(vehicle);
        if claim.iter().all(|q| *q <= 0.0) {
            return;
        }
        self.route_claims.insert(vehicle.0, (seat, pile.0, claim));
        let r = self.route_reserved.entry((seat, pile.0)).or_default();
        for i in 0..3 {
            r[i] += claim[i];
        }
    }

    /// Release whatever `vehicle` had booked.
    pub(super) fn release_route(&mut self, vehicle: Entity) {
        let Some((seat, pile, claim)) = self.route_claims.remove(&vehicle.0) else { return };
        if let Some(r) = self.route_reserved.get_mut(&(seat, pile)) {
            for i in 0..3 {
                r[i] = (r[i] - claim[i]).max(0.0);
            }
            if r.iter().all(|q| *q <= 1e-9) {
                self.route_reserved.remove(&(seat, pile));
            }
        }
    }

    /// **The hauler `center` would build, and both sides of its price**
    /// ([`ProductionContext::hauler`]): the hull for the best rock, its cost,
    /// one trip's worth at the empire's prices, and its cost at this center's.
    fn hauler_quote(&self, p: usize, center: Entity) -> (Option<HullType>, Price, f64, f64) {
        let s = &self.shipping[p];
        let Some((_, b, survives)) = s.best.map(|i| s.backlog[i]) else {
            return (None, UNPAYABLE, 0.0, 0.0);
        };
        let hull = self.backlog_hull(p, center, b.iter().sum());
        // A hauler in Reserve is already paid for (`mining_pair_price`).
        let cost = if self.reserve_freighters[p].is_empty() { hull_cost(hull, &self.config) } else { Price::ZERO };
        let value = Self::trip_worth(&b, survives, &s.price, hull.cargo_capacity(&self.config).kilotons());
        // What the payment draws is proportional to the bank, so its worth here
        // is the bank-weighted price.
        let bank = self.held_at(center).copied().unwrap_or_default();
        let doctrine = self.doctrine_of(p);
        let held: f64 = Basic::ALL.iter().map(|&c| bank.get_basic(c)).sum();
        let own = if held > 0.0 {
            let wtp = self.willingness_to_pay(center, &doctrine);
            Basic::ALL.iter().enumerate().map(|(i, &c)| bank.get_basic(c) * wtp[i]).sum::<f64>() / held
        } else {
            0.0
        };
        (Some(hull), cost, value, cost.kilotons() * own)
    }

    /// **The hull a backlog hauler is built on**: of the Systems hulls this
    /// center may build and can pay for now (T-98's liquidity rule), the one
    /// whose trip lifts the most of `backlog` kt per kilotonne it costs;
    /// the cheaper on a tie, and the cheapest with a hold when none is
    /// affordable, so the decision saves toward a real hull.
    ///
    /// *Not* [`Self::freighter_hull`], which sizes a miner's hauler to the
    /// rock's mining rate: a pile the Exchange delivered to a small rock got a
    /// Limited hull, whose hold is a sliver of the pile, and seed 1 of the
    /// twin bed built 25,301 → 648,743 freighters in the sixty years after the
    /// 1,000-year barrier (appendix §D.48).
    fn backlog_hull(&self, p: usize, center: Entity, backlog: f64) -> HullType {
        let bank = self.held_at(center).map_or(Price::ZERO, |b| b.basic_total());
        let mut best: Option<(HullType, f64, Price)> = None;
        let mut cheapest: Option<(HullType, Price)> = None;
        for hull in [HullType::LimitedSystems, HullType::MediumSystems, HullType::GeneralSystems] {
            let cap = hull.cargo_capacity(&self.config).kilotons();
            let cost = hull_cost(hull, &self.config);
            if !self.roster_permits(p, hull) || cap <= 0.0 || cost <= Price::ZERO {
                continue;
            }
            if cheapest.is_none_or(|(_, c)| cost < c) {
                cheapest = Some((hull, cost));
            }
            if bank + Price::new(1e-9) < cost {
                continue;
            }
            let lift = cap.min(backlog) / cost.kilotons();
            if best.is_none_or(|(_, l, c)| lift > l || (lift == l && cost < c)) {
                best = Some((hull, lift, cost));
            }
        }
        best.map(|(h, _, _)| h).or(cheapest.map(|(h, _)| h)).unwrap_or(HullType::MediumSystems)
    }

    /// A hauler sent to `rock` takes one hold off its backlog.
    fn ship_backlog(&mut self, p: usize, rock: Entity, hold: f64) {
        let s = &mut self.shipping[p];
        if let Some(k) = s.backlog.iter().position(|(r, _, _)| *r == rock.0) {
            let b = &mut s.backlog[k].1;
            let total: f64 = b.iter().sum();
            let keep = if total > hold { (total - hold) / total } else { 0.0 };
            for x in b.iter_mut() {
                *x *= keep;
            }
        }
        let medium = HullType::MediumSystems.cargo_capacity(&self.config).kilotons();
        let s = &mut self.shipping[p];
        s.best = Self::best_backlog(&s.backlog, &s.price, medium);
    }

    /// **An empire's ore waiting at outposts**, summed over every pile it holds.
    ///
    /// Delivered ore lands here, not in a bank (§10.6) — so a census that reads
    /// only planet stockpiles **cannot see what the Exchange moved**. That is
    /// the metric-blindness `AGENTS.md` §2 keeps warning about, and it made the
    /// first color-flow reading look like trade changed nothing.
    pub fn outpost_holdings(&self, p: PlayerId) -> Minerals {
        let mut out = Minerals::default();
        for (_, m) in self.holdings.elsewhere.range((p.0, 0)..=(p.0, u64::MAX)) {
            out.add_basics(m);
        }
        out
    }

    /// **Everything an empire holds, wherever it is** (T-134): its yards'
    /// holdings and the ore waiting on rocks, one quantity.
    pub fn holdings(&self, p: PlayerId) -> Minerals {
        let mut out = Minerals::default();
        for (_, m) in self.holdings.elsewhere.range((p.0, 0)..=(p.0, u64::MAX)) {
            out.add_basics(m);
        }
        for &e in &self.planet_entity {
            if self.world.owner.get(e).copied() == Some(p) {
                if let Some(m) = self.holdings.owned.get(e) {
                    out.add_basics(m);
                }
            }
        }
        out
    }

    /// Flows the clearing produced, and how many of them the buyer's purse
    /// could not fully fund.
    pub fn exchange_unfunded(&self) -> (u64, u64) {
        (self.exchange.fills, self.exchange.unfunded)
    }

    /// Cumulative `(bids, asks)` posted per color, in `Basic::ALL` order.
    /// **The book as posted at the last barrier, in kilotonnes, per empire and
    /// color** — a read-only census (T-134): what centers bid for, what yards
    /// and away holdings ask, what is held away from a yard, the room the
    /// empire's own haulers have left this round, and what its centers bank.
    pub fn book_census(&self) -> BookCensus {
        let n = self.player_entity.len();
        let mut c = BookCensus {
            bid: vec![[0.0; MATERIALS]; n],
            ask_yard: vec![[0.0; MATERIALS]; n],
            ask_away: vec![[0.0; MATERIALS]; n],
            held_away: vec![[0.0; MATERIALS]; n],
            haul_room: vec![[0.0; MATERIALS]; n],
            banked: vec![[0.0; MATERIALS]; n],
            filled: self.exchange.last_fill.clone(),
            filled_self: self.exchange.last_fill_self.clone(),
            wanted: vec![[0.0; MATERIALS]; n],
            at_forges: vec![[0.0; MATERIALS]; n],
        };
        c.filled.resize(n, [0.0; MATERIALS]);
        c.filled_self.resize(n, [0.0; MATERIALS]);
        for (i, m) in self.exchange.markets.iter().enumerate() {
            for b in &m.bids {
                c.bid[b.owner.0 as usize][i] += b.qty;
            }
            for a in &m.asks {
                let yard = self.world.owner.get(Entity(a.entity)).is_some_and(|o| *o == a.owner);
                let side = if yard { &mut c.ask_yard } else { &mut c.ask_away };
                side[a.owner.0 as usize][i] += a.qty;
            }
        }
        for (&(p, _), m) in &self.holdings.elsewhere {
            for (i, &col) in Material::ALL.iter().enumerate() {
                c.held_away[p as usize][i] += m.get(col);
            }
        }
        for (p, room) in c.haul_room.iter_mut().enumerate().take(n) {
            for o in self.worked_outposts(PlayerId(p as u32)) {
                for (i, &col) in Material::ALL.iter().enumerate() {
                    let r = self.delivery_room(p as u32, Entity(o), col);
                    if r.is_finite() {
                        room[i] += r;
                    }
                }
            }
        }
        for &e in &self.planet_entity {
            if let (Some(o), Some(m)) = (self.world.owner.get(e), self.held_at(e)) {
                let o = o.0 as usize;
                for (i, &col) in Material::ALL.iter().enumerate() {
                    c.banked[o][i] += m.get(col);
                }
                let short = self.refined_short(e);
                for (k, s) in short.iter().enumerate() {
                    c.wanted[o][3 + k] += s.kilotons();
                }
                if self.is_forge(e) {
                    for (k, &col) in Material::REFINED.iter().enumerate() {
                        c.at_forges[o][3 + k] += m.get(col);
                    }
                }
            }
        }
        c
    }

    pub fn exchange_posted(&self) -> [(u64, u64); MATERIALS] {
        self.exchange.posted
    }

    /// **Who is contracted to move what, and where** — the Exchange census
    /// (§10.8, T-85).
    ///
    /// Returns one row per contract in flight: `(buyer, seller, color,
    /// kilotons, escrow, seller_drop, buyer_drop, struck)`. §10.8 is explicit
    /// that the guard for Exchange work is a **census** and not colony-years,
    /// because colony-years is inverted for anything that changes how minerals
    /// are spent — so the state has to be readable, not just summarized.
    ///
    /// It is also what answers the design's actual question: **does Yellow move
    /// from Yellow-rich empires to Yellow-poor ones?** That is a claim about
    /// direction and counterparties, and no scalar carries it.
    #[allow(clippy::type_complexity)]
    pub fn exchange_contracts(&self) -> Vec<(PlayerId, PlayerId, Material, f64, f64, PlanetId, Option<PlanetId>, f64)> {
        self.exchange
            .contracts
            .values()
            .map(|c| {
                let drop = *self.world.planet_id.get(c.seller_drop).unwrap();
                let pay = c.buyer_drop.and_then(|e| self.world.planet_id.get(e).copied());
                (c.buyer, c.seller, c.color, c.qty, c.escrow, drop, pay, c.struck)
            })
            .collect()
    }

    /// How many offers stand on each color's book. Diagnostic — the interim
    /// guard for Exchange work is a census, not colony-years (§10.8).
    pub fn exchange_depth(&self) -> [(usize, usize); 3] {
        let m = &self.exchange.markets;
        [(m[0].bids.len(), m[0].asks.len()), (m[1].bids.len(), m[1].asks.len()), (m[2].bids.len(), m[2].asks.len())]
    }

    /// **Add to an empire's `$` ledger** — the only writer (T-82).
    ///
    /// Refuses a non-finite delta rather than propagating it. Design law #16 is
    /// explicit that a NaN in replicated state is a *fatal value*, not a small
    /// one: core WASM picks NaN payloads nondeterministically, so a NaN that
    /// reaches the hashed state is an intermittent desync with no reproducer.
    /// The purse is replicated, so the guard belongs at the write and not at
    /// the digest.
    ///
    /// A negative balance is *not* refused — debt is a legitimate state for a
    /// claim, and §2.1 is explicit that `$` is an obligation rather than a
    /// substance. What is refused is a value that is not a number.
    fn credit(&mut self, player: Entity, delta: f64) {
        if !delta.is_finite() {
            return;
        }
        if let Some(p) = self.world.purse.get_mut(player) {
            let next = *p + delta;
            if next.is_finite() {
                *p = next;
            }
        }
    }

    /// An empire's `$` balance. Presentation-readable; the simulation reads it
    /// only through the Exchange.
    pub fn purse_of(&self, player: PlayerId) -> f64 {
        self.player_entity.get(player.0 as usize).and_then(|&e| self.world.purse.get(e)).copied().unwrap_or(0.0)
    }

    /// Live mineral pressure for `center`: `1.0` when broke for its next
    /// infra upgrade, `0.0` when it can comfortably afford it. Callable for
    /// *any* owned production center, not just from within its own
    /// production tick — a Query (`Hyades_vehicle_roles.md` §1), computed
    /// fresh, never stored, which is what lets [`Self::most_needed_center`]
    /// compare need across the whole empire.
    /// **What empire `p` pays, relatively, for each color of ore** (T-147,
    /// the author's ruling: holdings-based pricing) — the per-color weight
    /// [`BaselineAutopilot::rank`] puts on a world's deposit.
    ///
    /// ```text
    /// cover_c = held_c / mix_w[c]
    /// w_c     = 1 + g · (1 − cover_c / max_c cover_c)        g = holdings_price_gain
    /// price_c = 4 · w_c / Σ w
    /// ```
    ///
    /// `held_c` is everything the empire holds of color `c`, at its own worlds
    /// and at outposts; `mix_w` is its works mix, what its whole Bands bill in. The
    /// best-covered color is priced lowest, a color it holds none of highest,
    /// and the three sum to 4 as the archetype weight `[1, 1, 2]` did — so at
    /// `g = 1` an empire with two colors banked and none of the third prices
    /// exactly as the archetype poor in it used to, and an empire holding
    /// nothing prices every color alike. Read without light-lag: these are the
    /// empire's own books.
    fn color_prices(&self, p: usize, rank: &crate::autopilot::RankWeights) -> [f64; 3] {
        let mut held = [0.0f64; 3];
        let mut add = |m: &Minerals| {
            for (c, &b) in Basic::ALL.iter().enumerate() {
                held[c] += m.get_basic(b);
            }
        };
        for &e in &self.owned_planets[p] {
            if let Some(m) = self.held_at(e) {
                add(m);
            }
        }
        for (_, m) in self.holdings.elsewhere.range((p as u32, 0)..=(p as u32, u64::MAX)) {
            add(m);
        }
        let works = self.world.works.get(self.player_entity[p]).copied().unwrap_or_default();
        let cover: [f64; 3] = core::array::from_fn(|c| held[c] / works.mix_w[c].max(1e-12));
        let top = cover.iter().copied().fold(0.0, f64::max);
        let g = rank.holdings_price_gain;
        let w: [f64; 3] = core::array::from_fn(|c| 1.0 + g * if top > 0.0 { 1.0 - cover[c] / top } else { 0.0 });
        let sum: f64 = w.iter().sum();
        w.map(|x| 4.0 * x / sum)
    }

    /// The most one color's price can reach under [`Self::color_prices`]: the
    /// whole gap on that color alone, `4 · (1 + g) / (3 + g)`.
    fn color_price_ceiling(rank: &crate::autopilot::RankWeights) -> f64 {
        let g = rank.holdings_price_gain;
        4.0 * (1.0 + g) / (3.0 + g)
    }

    /// **A center's pressure on its whole bank**: `1 − total held / total of
    /// the next works bill`, clamped; `1` at a forge. Read by `rank`, the
    /// mining crew and the `λ = 0` routing oracle. Prices read the per-color
    /// [`Self::color_pressure_of`], because a total cannot see the one color
    /// a bill is waiting on.
    fn mineral_pressure_of(&self, center: Entity) -> f64 {
        // A forge wants basics without end: whatever it holds it forges.
        if self.is_forge(center) {
            return 1.0;
        }
        let infra = self.world.factors.get(center).map(|f| f.infra).unwrap_or(Price::ZERO);
        let stock = self.held_at(center).map(|s| s.basic_total()).unwrap_or(Price::ZERO);
        // The price of this center's *next* whole Band — the same function the build
        // path charges, rather than a second copy of `round(infra) + 1`.
        let target_level = infra_step_price(infra, &self.config);
        (1.0 - stock / target_level.max(Price::new(1e-9))).clamp(0.0, 1.0)
    }

    /// The owned production center with the highest live mineral pressure —
    /// "autopilot must haul minerals to where they are needed for
    /// infrastructure upgrades and ship building," confirmed this
    /// conversation. This is the query a Freighter re-runs every time it
    /// loads cargo, so delivery tracks *current* need empire-wide rather
    /// than a route fixed at build time. Deterministic: ties broken by
    /// entity id. `None` only if this owner holds no production center at
    /// all (shouldn't happen — the homeworld always counts).
    fn most_needed_center(&self, owner: PlayerId) -> Option<Entity> {
        self.planet_entity.iter().copied().filter(|&e| self.world.owner.get(e).copied() == Some(owner)).max_by(
            |&a, &b| {
                self.mineral_pressure_of(a)
                    .partial_cmp(&self.mineral_pressure_of(b))
                    .unwrap_or(core::cmp::Ordering::Equal)
                    .then(a.cmp(&b))
            },
        )
    }

    /// **Where a hauler should take what it carries — priced by demand** (the
    /// author's ruling). Each center is scored at what the cargo is worth to
    /// it, discounted by the voyage:
    ///
    /// ```text
    /// score = exp(−λ · t) · ( Σ_c min(cargo_c, want_c) · wtp_c
    ///                       + Σ_r min(cargo_r, rwant_r) · rwtp_r )
    /// ```
    ///
    /// `want` is the center's color deficit against its next bill and `wtp`
    /// its willingness to pay ([`Self::willingness_to_pay`], the price its
    /// Exchange bid carries); the refined terms are the same for supers and
    /// apex. `None` when the cargo is worth nothing to any center, and the
    /// caller falls back to the hauler's own home center rather than a
    /// tie-break. *Supersedes* R-IND17's completion score, which priced a
    /// center by the share of its shortfall the cargo closed: an empty hold
    /// closed nothing anywhere, and a tie-break sent it to the lowest-id
    /// center, a colony, which it then loaded for and could not serve
    /// (appendix §D.38).
    ///
    /// This is the *same* `λ` the Exchange discounts a trade by
    /// (`Hyades_politics_trade_and_intelligence.md` §1.3), and that is the
    /// claim R-P2 conditions its ratification on: one constant should price a
    /// delivery whether the counterparty is your own colony or a rival's.
    /// Internal haulage is just a trade you clear with yourself, so if the
    /// discount is right for one it should be right for the other.
    ///
    /// **`λ = 0` reduces exactly to [`most_needed_center`]**, which is the
    /// shipped default and keeps this behavior-neutral until it is ratified.
    /// That degeneracy is also why design law #5 keeps `most_needed_center`
    /// permanently: it was already the oracle for single-supply matching, and
    /// it is now the oracle for zero-discount routing too — the same function
    /// checking two different generalisations.
    ///
    /// `accel` is the hauler's own, laden with `cargo` ([`Self::laden_accel`]),
    /// so the voyage is priced at the rate it will be flown.
    fn best_delivery_center(&self, owner: PlayerId, from: Vec3, cargo: &Minerals, accel: f64) -> Option<Entity> {
        let lambda = self.config.trade_decay_lambda;
        if lambda <= 0.0 {
            return self.most_needed_center(owner);
        }
        let doctrine = self.doctrine_of(owner.0 as usize);
        let mut best: Option<(Entity, f64)> = None;
        // Supers and apex aboard go where an order is waiting for them; the
        // term is read only when the hold carries some.
        let refined_aboard = cargo.refined_total() > Price::ZERO;
        for &e in &self.owned_planets[owner.0 as usize] {
            let value = self.demand_value(e, owner, cargo, &doctrine, refined_aboard);
            if value <= 0.0 {
                continue;
            }
            let d = from.distance(*self.world.position.get(e).unwrap());
            let t = math::ship_travel_years(d, accel);
            let score = value * transcendental::exp_fast(-lambda * t);
            // Entity id breaks ties so the choice is total and deterministic.
            let better = match best {
                None => true,
                Some((be, bs)) => score > bs || (score == bs && e.0 < be.0),
            };
            if better {
                best = Some((e, score));
            }
        }
        best.map(|(e, _)| e)
    }

    /// **What `cargo` is worth to `center` at its demand prices** — each
    /// color's want, capped by what is aboard, at what the center pays for it
    /// (`best_delivery_center`'s numerator).
    fn demand_value(
        &self,
        center: Entity,
        owner: PlayerId,
        cargo: &Minerals,
        doctrine: &Doctrine,
        refined: bool,
    ) -> f64 {
        // One read of the bill for both the want and the price.
        let book = self.center_book(center, owner);
        let want = book.map_or([Price::ZERO; 3], |b| b.deficit());
        let q: [f64; 3] = core::array::from_fn(|i| want[i].kilotons().min(cargo.get_basic(Basic::ALL[i])));
        let mut value = 0.0;
        if let (true, Some(b)) = (q.iter().any(|&x| x > 0.0), book) {
            let premium = self.forge_premium_at(center, doctrine);
            let pressure = b.pressure(doctrine.completion_exponent);
            for i in 0..3 {
                if q[i] > 0.0 {
                    value += q[i] * (doctrine.base_value[i] * doctrine.doctrine_demand[i] * (pressure[i] * premium));
                }
            }
        }
        if refined {
            let rwant = self.refined_need(center);
            for (i, &m) in Material::REFINED.iter().enumerate() {
                let q = rwant[i].kilotons().min(cargo.get(m));
                if q > 0.0 {
                    value += q * self.refined_wtp(center, i, doctrine);
                }
            }
        }
        value
    }

    /// A center's per-color shortfall against its **next works bill** — the
    /// quantity T-73 made meaningful and nothing was measuring.
    fn color_deficit(&self, center: Entity, owner: PlayerId) -> [Price; 3] {
        self.center_book(center, owner).map_or([Price::ZERO; 3], |b| b.deficit())
    }

    /// **What a center's color prices and wants are read from** — its next
    /// works bill, its bank and whether it forges — read once for a caller
    /// that wants both ([`CenterBook`]). `None` for a planet with no economy.
    fn center_book(&self, center: Entity, owner: PlayerId) -> Option<CenterBook> {
        Some(CenterBook {
            bill: self.next_bill(center, owner)?,
            bank: self.held_at(center).copied().unwrap_or_default(),
            forge: self.is_forge(center),
        })
    }

    /// A center's next works bill, per color — what its next whole Band costs. `None`
    /// for a planet with no economy.
    fn next_bill(&self, center: Entity, owner: PlayerId) -> Option<[Price; 3]> {
        let f = self.world.factors.get(center)?;
        let step = infra_step_price(f.infra, &self.config);
        let works = self.world.works.get(self.player_entity[owner.0 as usize]).copied().unwrap_or_default();
        Some(works_bill(step, &works))
    }

    /// **What center `origin` lets a hauler carry to center `dest`** (R-MX8,
    /// the author's ruling: a hauler may haul from a center with an abundance
    /// to a center with demand, under the Exchange's journey discount).
    ///
    /// Per color: the origin's **abundance** — its holding above its own next
    /// works bill — capped at what `dest` still `want`s, and only where the
    /// Exchange would ship it: `dest`'s price discounted over the leg,
    /// `wtp(dest)·exp(−λ·t)`, beats `origin`'s own `wtp(origin)` (matching
    /// §8.1's rule for an ask). `t` is the leg `origin → dest` at `accel`.
    /// Nothing moves from a center to itself.
    fn center_offer(&self, owner: PlayerId, origin: Entity, dest: Entity, want: &Amounts, accel: f64) -> Amounts {
        match self.center_bid(owner, dest, want) {
            Some(bid) => self.offer_from(origin, &bid, accel),
            None => Amounts::default(),
        }
    }

    /// The buying side of [`Self::center_offer`], read once per decision so a
    /// milk run weighing every center it owns does not re-read it per center.
    /// `None` when nothing is wanted.
    fn center_bid(&self, owner: PlayerId, dest: Entity, want: &Amounts) -> Option<CenterBid> {
        if want.basic.iter().all(|w| *w <= Price::ZERO) && want.refined.iter().all(|w| *w <= Price::ZERO) {
            return None;
        }
        Some(CenterBid {
            dest,
            at: *self.world.position.get(dest)?,
            pressure: self.demand_of(dest, &self.doctrine_of(owner.0 as usize)),
            doctrine: self.doctrine_of(owner.0 as usize),
            works: self.world.works.get(self.player_entity[owner.0 as usize]).copied().unwrap_or_default(),
            want: want.basic,
            rwant: want.refined,
            wants_refined: want.refined.iter().any(|w| *w > Price::ZERO),
        })
    }

    /// The selling side: what `origin` offers `bid`. The abundance is read
    /// first, so a center long nothing the buyer wants costs no leg and no
    /// discount.
    #[allow(clippy::needless_range_loop)] // one index over several parallel arrays
    fn offer_from(&self, origin: Entity, bid: &CenterBid, accel: f64) -> Amounts {
        let mut out = Amounts::default();
        if origin == bid.dest {
            return out;
        }
        let Some(f) = self.world.factors.get(origin) else { return out };
        let bill = works_bill(infra_step_price(f.infra, &self.config), &bid.works);
        // What a standing order at the origin has not reserved (§10.4).
        let bank = self.available_at(origin);
        let mut abundance = [Price::ZERO; 3];
        for (i, &c) in Basic::ALL.iter().enumerate() {
            if bid.want[i] > Price::ZERO {
                abundance[i] = (Price::new(bank.get_basic(c)) - bill[i]).max(Price::ZERO);
            }
        }
        // Refined abundance is what the origin holds above what its own last
        // declined order owes — the same rule, with the order in place of the
        // works bill.
        // `available_at` has already taken the origin's own refined need out.
        let mut rabundance = [Price::ZERO; 4];
        if bid.wants_refined {
            for (i, &m) in Material::REFINED.iter().enumerate() {
                if bid.rwant[i] > Price::ZERO {
                    rabundance[i] = Price::new(bank.get(m)).max(Price::ZERO);
                }
            }
        }
        if abundance.iter().all(|a| *a <= Price::ZERO) && rabundance.iter().all(|a| *a <= Price::ZERO) {
            return out;
        }
        let Some(from) = self.world.position.get(origin) else { return out };
        let t = math::ship_travel_years(from.distance(bid.at), accel);
        let discount = transcendental::exp_fast(-self.config.trade_decay_lambda * t);
        // `willingness_to_pay`, term for term, on both sides of §8.1's test.
        let own = self.demand_of(origin, &bid.doctrine);
        for i in 0..3 {
            if abundance[i] <= Price::ZERO {
                continue;
            }
            let k = bid.doctrine.base_value[i] * bid.doctrine.doctrine_demand[i];
            if k * bid.pressure[i] * discount > k * own[i] {
                out.basic[i] = abundance[i].min(bid.want[i]);
            }
        }
        for i in 0..4 {
            if !bid.wants_refined || rabundance[i] <= Price::ZERO {
                continue;
            }
            // `refined_wtp` term for term: the buyer is short (it wants), the
            // origin is not (it has abundance), so the test is the discount.
            // Only the origin's own order counts against it: a forge's demand
            // for apex comes after its empire's orders (galaxy §4.5).
            let k = self.refined_floor(&bid.doctrine, i) * bid.doctrine.refined_demand[i];
            let own = if self.refined_short(origin)[i] > Price::ZERO { 1.0 } else { 0.0 };
            if k * discount > k * own {
                out.refined[i] = rabundance[i].min(bid.rwant[i]);
            }
        }
        out
    }

    /// A center's refined shortfall: what its last declined order owes in each
    /// refined material, less what it holds. Zero where no order is waiting.
    fn refined_short(&self, center: Entity) -> [Price; 4] {
        if self.standing.is_empty() {
            return [Price::ZERO; 4];
        }
        let Some(need) = self.standing.get(&center.0).map(|o| o.refined) else {
            return [Price::ZERO; 4];
        };
        let bank = self.held_at(center).copied().unwrap_or_default();
        let mut out = [Price::ZERO; 4];
        for (i, &m) in Material::REFINED.iter().enumerate() {
            out[i] = (need[i] - Price::new(bank.get(m))).max(Price::ZERO);
        }
        out
    }

    /// [`Self::refined_short`] net of what a hold already carries toward it.
    fn refined_want(&self, center: Entity, aboard: &Minerals) -> [Price; 4] {
        let mut want = self.refined_need(center);
        if want.iter().all(|w| *w <= Price::ZERO) {
            return want;
        }
        for (i, &m) in Material::REFINED.iter().enumerate() {
            want[i] = (want[i] - Price::new(aboard.get(m))).max(Price::ZERO);
        }
        want
    }

    /// **The floor price of a refined material**, `$`/kt: what its precursors
    /// cost at the basics' mean floor — `1 / Y_super` kilotonnes of basics for a
    /// super, `1 / (Y_super · Y_apex)` for apex. Derived, not a field.
    fn refined_floor(&self, doctrine: &Doctrine, i: usize) -> f64 {
        let basic = doctrine.base_value.iter().sum::<f64>() / 3.0;
        let ys = self.config.super_yield.max(1e-12);
        if i < 3 {
            basic / ys
        } else {
            basic / (ys * self.config.apex_yield.max(1e-12))
        }
    }

    /// `1` where a center is short of refined material `i` for an order it has
    /// declined, `0` otherwise — the refined counterpart of
    /// [`Self::mineral_pressure_of`]: a declined order is fully blocked.
    fn refined_pressure(&self, center: Entity, i: usize) -> f64 {
        if self.refined_need(center)[i] > Price::ZERO {
            1.0
        } else {
            0.0
        }
    }

    /// **What a center pays for one kilotonne of refined material `i`**, `$`/kt:
    /// its floor, times the Doctrine's refined demand, times its pressure.
    fn refined_wtp(&self, center: Entity, i: usize, doctrine: &Doctrine) -> f64 {
        self.refined_floor(doctrine, i)
            * doctrine.refined_demand[i]
            * self.refined_pressure(center, i)
            * self.forge_premium_at(center, doctrine)
    }

    /// **What a center wants of each refined material**, kt: its declined
    /// order's shortfall ([`Self::refined_short`]) and, at a forge, the supers
    /// that complete a balanced set — every super up to the largest it holds,
    /// which is what apex draws (galaxy §4.5; R-MX18, the author's ruling:
    /// forges bid on the supers they have demand for).
    fn refined_need(&self, center: Entity) -> [Price; 4] {
        let mut need = self.refined_short(center);
        if self.is_forge(center) {
            let bank = self.held_at(center).copied().unwrap_or_default();
            let held = Super::ALL.map(|s| bank.get(Material::of_super(s)));
            let top = held.iter().copied().fold(0.0, f64::max);
            for (i, h) in held.iter().enumerate() {
                need[i] += Price::new(top - h);
            }
        }
        need
    }

    /// **What a hauler standing on a pile should still be looking for** — the
    /// destination's shortfall, net of the cargo already in the hold (T-91).
    ///
    /// [`Self::color_deficit`] answers "what is this center short of", which
    /// is the right question for the *first* pile of a leg and the wrong one
    /// for the second: ore already aboard is ore that is going to land there.
    /// Without the subtraction a milk run tops up the color it just loaded and
    /// arrives as mono-colored as before, having spent an extra transit to do
    /// it. Reduces to `color_deficit` on an empty hold, which is every stop at
    /// `max_pickup_stops = 1`.
    fn wanted_here(&self, center: Entity, owner: PlayerId, aboard: &Minerals) -> [Price; 3] {
        let mut want = self.color_deficit(center, owner);
        for (i, &c) in Basic::ALL.iter().enumerate() {
            want[i] = (want[i] - Price::new(aboard.get_basic(c))).max(Price::ZERO);
        }
        want
    }

    /// The nearest planet owned by player `p` to `from` — used to send an
    /// exhausted Scout home to scrap (`sys_contact_arrive`). `None` only if
    /// the player owns nothing at all (shouldn't happen; the homeworld always
    /// counts).
    fn nearest_owned_planet(&self, p: usize, from: Vec3) -> Option<Entity> {
        let me = PlayerId(p as u32);
        self.planet_entity.iter().copied().filter(|&e| self.world.owner.get(e).copied() == Some(me)).min_by(|&a, &b| {
            let da = from.distance(*self.world.position.get(a).unwrap());
            let db = from.distance(*self.world.position.get(b).unwrap());
            da.partial_cmp(&db).unwrap_or(core::cmp::Ordering::Equal)
        })
    }

    /// The nearest planet (any owner, or none) to `from` — the "co-located"
    /// half of Fleet's definition (§5): a ship's *theater* is the system
    /// nearest to its current position.
    fn nearest_planet_id(&self, from: Vec3) -> PlanetId {
        self.planet_entity
            .iter()
            .copied()
            .min_by(|&a, &b| {
                let da = from.distance(*self.world.position.get(a).unwrap());
                let db = from.distance(*self.world.position.get(b).unwrap());
                da.partial_cmp(&db).unwrap_or(core::cmp::Ordering::Equal)
            })
            .map(|e| *self.world.planet_id.get(e).unwrap())
            .expect("galaxy has at least one planet")
    }

    /// Resolve a player *entity* handle back to its seat index (≤12 players,
    /// so the linear scan is trivial). Only events that originate from a raw
    /// player `Entity` (currently just `ScanReport`) need this.
    fn player_index(&self, e: Entity) -> u32 {
        self.player_entity.iter().position(|&pe| pe == e).expect("not a player entity") as u32
    }

    // --- reporting ---------------------------------------------------------

    pub fn report(&self) -> SimReport {
        let mut players = vec![PlayerReport::default(); self.players()];
        for (p, rep) in players.iter_mut().enumerate() {
            let me = PlayerId(p as u32);
            for &e in &self.planet_entity {
                if self.world.owner.get(e).copied() == Some(me) {
                    rep.planets_owned += 1;
                    if !self.world.homeworld.contains(e) {
                        rep.colonies += 1;
                    }
                    rep.total_population += *self.world.population.get(e).unwrap();
                }
            }
            let k = self.world.knowledge.get(self.player_entity[p]).unwrap();
            rep.mining_outposts = k.exploited.len();
            rep.scanned = k.scanned.len();
        }
        SimReport {
            time_years: self.clock,
            events_processed: self.events_processed,
            planets_scanned_total: players.iter().map(|r| r.scanned).sum(),
            players,
        }
    }

    /// A read-only picture for the presentation / command layer at the current
    /// instant, including every ship's exact position.
    /// **Weigh the whole simulation** (T-118, design law #11).
    ///
    /// Walks every mass-bearing store once. Not on any hot path — it is for
    /// tests, censuses and the netcode digest — so it reads clearly rather than
    /// incrementally, and a full walk cannot drift out of step with the state
    /// the way a running total would.
    /// **Where the unworked stock sits** (T-107/T-122), kt, as
    /// `(worked, idle_on_growing_worlds, idle_on_capped_worlds)`.
    ///
    /// The split is by whether the world's population can still rise: a world
    /// at `P ≥ 0.95 K` has reached its ceiling, and a card that speeds growth
    /// cannot staff anything there — only a change to `K` can. The 0.95 is a
    /// reading threshold for an instrument, not a model magnitude.
    pub fn staffing_split(&self, p: usize) -> (f64, f64, f64) {
        let me = PlayerId(p as u32);
        let (mut worked, mut idle_growing, mut idle_capped) = (0.0, 0.0, 0.0);
        for &e in &self.planet_entity {
            if self.world.owner.get(e).copied() != Some(me) {
                continue;
            }
            let Some(f) = self.world.factors.get(e) else { continue };
            let standing = f.infra.kilotons();
            let u = self.staffing(e);
            worked += standing * u;
            let idle = standing * (1.0 - u);
            let pop = self.world.population.get(e).copied().unwrap_or(Kilotons::ZERO);
            if pop.kilotons() >= 0.95 * self.capacity_of(e).kilotons() {
                idle_capped += idle;
            } else {
                idle_growing += idle;
            }
        }
        (worked, idle_growing, idle_capped)
    }

    /// **One player's tree stocks, for card valuation** (T-120).
    ///
    /// Returns `(colonies, infrastructure kt)`. Expansion's stock is the colony
    /// count and Growth's interim stock is infrastructure in kilotons
    /// (R-TREE3, until works exist) — and Warfare's is built from the first of
    /// these across seats, since `W_i = C_i − Σ_j w_ij C_j` is a *difference*
    /// and has no store of its own.
    pub fn tree_stock(&self, p: usize) -> (usize, f64) {
        let me = PlayerId(p as u32);
        let mut colonies = 0usize;
        let mut infra = 0.0;
        for &e in &self.planet_entity {
            if self.world.owner.get(e).copied() != Some(me) {
                continue;
            }
            colonies += 1;
            if let Some(f) = self.world.factors.get(e) {
                infra += f.infra.on_scale::<units::Mass>().kilotons();
            }
        }
        (colonies, infra)
    }

    pub fn mass_ledger(&self) -> MassLedger {
        let mut m = MassLedger::default();
        for &e in &self.planet_entity {
            if let Some(d) = self.world.density.get(e) {
                m.in_ground += d.total_mass().kilotons();
            }
            if let Some(f) = self.world.factors.get(e) {
                m.infrastructure += f.infra.on_scale::<units::Mass>().kilotons();
                m.biomass += f.biomass.kilotons();
            }
            if let Some(p) = self.world.population.get(e) {
                m.population += p.kilotons();
            }
            if let Some(s) = self.world.slag.get(e) {
                m.slag += s.kilotons();
            }
        }
        for stock in self.holdings.owned.items.iter().flatten().chain(self.holdings.elsewhere.values()) {
            m.held += stock.total().on_scale::<units::Mass>().kilotons();
        }
        // Vehicles. `role` is the liveness test: `Role::Scrapped` is how the
        // engine retires a hull, and a scrapped hull's mass has already gone
        // somewhere else (slag, or back into a bank), so counting it here would
        // double it.
        for i in 0..self.world.next {
            let e = Entity(i);
            if let Some(w) = self.world.wreck.get(e) {
                m.wrecks += w.mass.kilotons();
            }
            if self.world.role.get(e).copied() == Some(Role::Scrapped) {
                continue;
            }
            if let Some(&h) = self.world.hull_type.get(e) {
                m.hulls += hull_dry_mass(h, &self.config).kilotons();
            }
            if let Some(c) = self.world.cargo.get(e) {
                m.in_cargo += c.total().on_scale::<units::Mass>().kilotons();
            }
            if let Some(p) = self.world.pop_cargo.get(e) {
                m.settlers += p.kilotons();
            }
        }
        m.ordnance_spent = self.ordnance_outside();
        m
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot_at(self.clock)
    }

    /// **The theater at `t`**, for `t` from the clock up to the next event
    /// ([`Self::next_event_time`]): every state an event writes is as the
    /// last event left it, and every hull is where its motion has it at `t`.
    /// A replay frame is taken this way, so frames fall on their own years
    /// and not on whichever event came first after them.
    pub fn snapshot_at(&self, t: f64) -> Snapshot {
        debug_assert!(t >= self.clock, "a snapshot cannot look back before the clock");
        let planets = self
            .planet_entity
            .iter()
            .map(|&e| {
                let f = self.world.factors.get(e).unwrap();
                let pop = *self.world.population.get(e).unwrap();
                PlanetSnapshot {
                    id: *self.world.planet_id.get(e).unwrap(),
                    position: *self.world.position.get(e).unwrap(),
                    habitability: f.hab,
                    biosphere: f.biomass.in_bands(),
                    bio_max: f.bio_max_band,
                    biomass: f.biomass,
                    bio_max_mass: f.bio_max,
                    infrastructure: f.infra_band(&self.config),
                    works: f.infra,
                    k: f.k(),
                    population: pop,
                    pop_level: self.bands.level(pop),
                    density: *self.world.density.get(e).unwrap(),
                    stockpile: self.held_at(e).copied().unwrap_or_default(),
                    owner: self.world.owner.get(e).map(|o| o.0),
                    is_homeworld: self.world.homeworld.contains(e),
                }
            })
            .collect();

        // Vehicles are every hull in the theater, a wreck included: its role
        // is `Scrapped` and it has no motion, only a wreck's coast. A hull
        // scrapped without a wreck was recycled — its mass is back in a bank —
        // and is no longer anywhere.
        let mut vehicles = Vec::new();
        for i in 0..self.world.entity_count() {
            let e = self.world.entity_at(i);
            if let Some(&role) = self.world.role.get(e) {
                let motion = self.world.motion.get(e);
                let wreck = self.world.wreck.get(e);
                if role == Role::Scrapped && wreck.is_none() {
                    continue;
                }
                let hull = self.world.hull_type.get(e).copied().unwrap_or_else(|| role_hull_type(role));
                let class = self.world.design_class.get(e).copied().unwrap_or(Class::Unnamed);
                let loadout = self.world.loadout.get(e).copied().unwrap_or(crate::combat::Loadout::UNARMED);
                let (velocity, (accel, burn), in_flight) = match (motion, wreck) {
                    (Some(m), _) => (m.velocity_at(t), m.drive_at(t), m.arrive > t),
                    (None, Some(w)) => (w.velocity, (0.0, 0), w.velocity.norm() > 0.0),
                    (None, None) => (Vec3::ZERO, (0.0, 0), false),
                };
                let damage = if wreck.is_some() {
                    1.0
                } else {
                    let carried = self.world.hull_damage.get(e).copied().unwrap_or(0.0);
                    if carried > 0.0 {
                        carried / self.structure_of(e)
                    } else {
                        0.0
                    }
                };
                vehicles.push(VehicleSnapshot {
                    id: e.0,
                    owner: self.world.owner.get(e).map(|o| o.0).unwrap_or(0),
                    kind: role.kind(),
                    position: self.position_at(e, t).unwrap_or(Vec3::ZERO),
                    cargo: *self.world.cargo.get(e).unwrap_or(&Minerals::default()),
                    dry_mass: hull_dry_mass(hull, &self.config),
                    volume: hull.hull_volume(&self.config),
                    in_flight,
                    hull: hull.code(),
                    design: class.name(),
                    beams: loadout.beams,
                    tubes: loadout.tubes,
                    damage,
                    wrecked_at: wreck.map(|w| w.since),
                    withdrawing: wreck.is_none() && self.world.withdrawing.contains(e),
                    velocity,
                    accel,
                    burn,
                    destination: self.world.voyage.get(e).and_then(|v| self.world.planet_id.get(v.target).copied()),
                    settlers: self.world.pop_cargo.get(e).copied().unwrap_or(Kilotons::ZERO),
                });
            }
        }

        let players = (0..self.players())
            .map(|p| {
                let me = PlayerId(p as u32);
                let pe = self.player_entity[p];
                let mut snap = PlayerSnapshot::default();
                for &e in &self.planet_entity {
                    if self.world.owner.get(e).copied() == Some(me) {
                        snap.planets_owned += 1;
                        snap.total_population += *self.world.population.get(e).unwrap();
                        snap.stockpile_total += self.held_at(e).unwrap().basic_total().kilotons();
                    }
                }
                snap.ships = vehicles.iter().filter(|v| v.owner == p as u32).count() as u32;
                let k = self.world.knowledge.get(pe).unwrap();
                snap.mining_outposts = k.exploited.len() as u32;
                snap.planets_scanned = k.scanned.len() as u32;
                snap
            })
            .collect();

        let mut holdings: Vec<HoldingSnapshot> = Vec::new();
        for &e in &self.planet_entity {
            if let (Some(o), Some(m)) = (self.world.owner.get(e), self.held_at(e)) {
                holdings.push(HoldingSnapshot {
                    planet: *self.world.planet_id.get(e).unwrap(),
                    owner: o.0,
                    minerals: *m,
                });
            }
        }
        for (&(p, at), m) in &self.holdings.elsewhere {
            let planet = *self.world.planet_id.get(Entity(at)).unwrap();
            holdings.push(HoldingSnapshot { planet, owner: p, minerals: *m });
        }
        holdings.retain(|h| h.minerals.total().kilotons() > 0.0);
        holdings.sort_by_key(|h| (h.planet.0, h.owner));

        Snapshot { time_years: t, players, planets, vehicles, holdings }
    }

    /// Fleet = same owner + same [`Role`] + co-located, computed fresh —
    /// **not** stored anywhere (`Hyades_vehicle_roles.md` §5, confirmed this
    /// conversation: "same-role and co-located is correct for fleets").
    /// "Co-located" = nearest system to a ship's position at `t`
    /// ([`Self::nearest_planet_id`]) — the same theater granularity the rest
    /// of the engine already uses (a star system is one point).
    pub fn fleets_at(&self, t: f64) -> Vec<FleetSummary> {
        let mut groups: std::collections::BTreeMap<(u32, Role, u32), Vec<Entity>> = std::collections::BTreeMap::new();
        for i in 0..self.world.entity_count() {
            let e = self.world.entity_at(i);
            let (Some(&role), Some(&owner)) = (self.world.role.get(e), self.world.owner.get(e)) else {
                continue;
            };
            let Some(pos) = self.position_at(e, t) else { continue };
            let theater = self.nearest_planet_id(pos);
            groups.entry((owner.0, role, theater.0)).or_default().push(e);
        }
        groups
            .into_iter()
            .map(|((owner, role, theater), ships)| FleetSummary { owner, role, theater: PlanetId(theater), ships })
            .collect()
    }
}

/// Remove `amount` total basics from a bank, in proportion to holdings, and
/// return what was removed (a freighter loading at an outpost).
fn take_basics(bank: &mut Minerals, amount: Price) -> Minerals {
    let total = bank.basic_total();
    let take = amount.min(total).max(Price::ZERO);
    let mut out = Minerals::default();
    if total <= Price::ZERO || take <= Price::ZERO {
        return out;
    }
    let f = take / total;
    out.cyan = bank.cyan * f;
    out.magenta = bank.magenta * f;
    out.yellow = bank.yellow * f;
    bank.cyan -= out.cyan;
    bank.magenta -= out.magenta;
    bank.yellow -= out.yellow;
    out
}

/// **The settler split [`Simulation::settler_target`] picks**, as a pure
/// function of the kilotons involved: the best of `grid` evenly spaced seeds
/// `s ∈ (0, hi]` by `delta · ln(s/(kc − s) · (kc − x0)/x0) − s / (left·(1 −
/// left/kp))`, `left = xp − s` — the child's saved growth time, discounted by
/// the voyage, against the origin's regrowth time. Symbols as in
/// `settler_target`; `delta ∈ (0, 1]`.
///
/// **The logarithm is `log2_fast`, four multiplies** (T-130), with `ln 2`
/// folded into `delta` once per call — `delta · ln a = (delta · ln 2) · log₂ a`
/// — so the budget buys a degree-4 polynomial rather than a degree-3 one plus a
/// scaling multiply. Absolute error in `ln a` at most 6.1e-5, against measured
/// arguments `a ∈ [13.8, 5.7e6]` whose logarithms run 2.6 to 15.6. This is the
/// engine's largest logarithm site: 4.9–14.1 million calls per run on the
/// measured beds.
///
/// T-127's tangent-bound prune is gone with the exact logarithm. It relied on
/// `ln` being concave, which an approximation holds only up to its error, and
/// the bound itself cost a division — more than the four multiplies it saved.
fn best_endowment(hi: f64, xp: f64, kp: f64, kc: f64, x0: f64, delta: f64, grid: usize) -> f64 {
    let head = (kc - x0) / x0;
    let delta_ln2 = delta * core::f64::consts::LN_2;
    let mut best = (f64::NEG_INFINITY, 0.0);
    for i in 1..=grid {
        let s = hi * (i as f64) / (grid as f64);
        if s >= kc || s >= xp {
            break;
        }
        // Time the seed saves the child: floor -> S on its own logistic.
        let log2_saved = transcendental::log2_fast((s / (kc - s)) * head);
        // Time the origin needs to regrow it. An origin already at or over
        // its ceiling has no headroom to regrow *into*, and its people are
        // surplus rather than growth — so the gift costs it nothing.
        let left = xp - s;
        let rate = left * (1.0 - left / kp);
        let t_p = if rate > 1e-15 { s / rate } else { 0.0 };
        let score = delta_ln2 * log2_saved - t_p;
        if score > best.0 {
            best = (score, s);
        }
    }
    best.1
}

/// **Advance the population logistic across one tick — exactly, not by an Euler
/// step** (T-94).
///
/// ```text
/// dx/dt = r·x·(1 − x/K)        ⇒        x(t+Δ) = K·x / (x + (K − x)·e^(−rΔ))
/// ```
///
/// The ceiling is constant across a tick — `K = min(hab, bio_max)` and
/// `bio_max` is the *pristine* biosphere (R-O66), not the standing stock — so
/// the population step is an **autonomous** logistic over the interval and has
/// a closed form. Biomass enters only afterwards, as a throttle on the draw, so
/// it does not couple into the integration.
///
/// **Why this is not a tuning change.** `growth_rate = 0.873` per cycle means
/// `r·Δ = 0.873` at the ratified cadence, which is not a small step by any
/// reading: measured on the standard bed at 300 yr, a homeworld reaches 1,154
/// at `cycle_years = 50` and 5,491 as the tick goes to zero. The Euler form was
/// **79% low**, and still 21% low at T-88's refined `cycle_years = 5` (4,333).
/// Refining the tick was the right call and it bought +21%; it was buying back
/// truncation error ten times a year, and this buys the rest of it once.
///
/// Three properties the Euler form did not have, and each retires something:
///
/// - **Exact composition.** The map is a Möbius transform in `x`, so `n` steps
///   of `Δ/n` equal one step of `Δ` to floating point. The answer stops
///   depending on `cycle_years` at all, which is what lets the tick go back up
///   without paying the accuracy for it.
/// - **Unconditional monotonicity.** `e^(−rΔ) ∈ (0, 1)` for every `r > 0`, so
///   the step moves toward `K` and never past it — at any `r`. **Design law
///   #11's `r < 2` ceiling was a property of the Euler step, not of the model**
///   (T-64 derived it from the conjugacy to the logistic map with `μ = 1 + r`).
///   There is no period-doubling in a closed form.
/// - **The clamp is provably inert.** The old `.clamp(0.0, c)` was
///   load-bearing, and dangerously so: `AGENTS.md` §2 records that it hid a
///   too-large `r` by collapsing the logistic into a step function that filled a
///   world in one cycle *and scored well doing it*. The clamp below can only
///   fire on a last-bit rounding, and it is written as the interval the
///   mathematics already guarantees — `[min(x, K), max(x, K)]` — so a future
///   reader can see that it asserts the invariant rather than enforcing it.
///
/// **`x > K` is handled by the same formula**, not by a branch: the denominator
/// is `x − (x − K)·e^(−rΔ) > K > 0`, so an over-ceiling world decays toward `K`
/// monotonically. That is the case a razed biosphere or a card-written
/// population reaches.
///
/// **Cost: one `exp` per center per tick**, and it is
/// [`crate::transcendental::exp`] — built from IEEE-exact operations, so the
/// step is bit-identical native and wasm32 (T-127; the host libm's `exp`
/// disagrees with the wasm32 build's on ~10% of inputs). Measured, the call is
/// under the run-to-run noise; the tick is dominated by everything around it.
fn logistic_step(x: f64, k: f64, r_dt: f64) -> f64 {
    let denom = x + (k - x) * transcendental::exp_in_minus_0_2_to_0(-r_dt);
    // Design law #16: a non-finite denominator is a fatal value, not a number
    // to divide by. It is unreachable for finite inputs — the denominator is
    // bounded below by `min(x, K) > 0` — so this is the invariant written down,
    // not a case being handled.
    if denom <= 0.0 || denom.is_nan() {
        return k;
    }
    (k * x / denom).clamp(x.min(k), x.max(k))
}

/// **Fill a hold against the destination's shortfall, not in proportion to the
/// pile** (R-O89, T-76).
///
/// [`take_basics`] splits a load across colors in whatever ratio the pile
/// happens to hold. That is the right rule for "move some ore" and the wrong one
/// for "move what is needed": since T-73 a works bill is payable in **named
/// colors**, and the galaxy's supply is single-colored (6,725 sources, mean
/// dominant share **0.789**, 38% at >=95% one color, T-81). So a hauler standing
/// on a rock that holds the Magenta a center is short of would load 79% Yellow
/// and close nothing — while the Magenta stayed in the dirt.
///
/// **This is the term the pickup leg never had.** T-81/R-IND17 gave the
/// *delivery* leg a color term — where a full hold goes. Nothing gave the
/// *load* one: what went into the hold was decided by geology. Measured over
/// eight seeds at 1,500 yr, adding it is **+8.40% ± 1.86 work-years, 8/8
/// positive** (`Hyades_industry.md` §6.20) on **the same tonnage** — 20,259 →
/// 20,292 kt delivered over 26,800 → 26,746 trips. The fleet did not haul more;
/// it hauled the right thing.
///
/// **The split is the deficit's own ratio, not neediest-color-first.** A bill is
/// a *conjunction* — the whole Band pays only when every color clears — so what
/// matters is `min_c bank[c]/bill[c]`, not the sum of anything. Filling the
/// neediest color first maximizes that sum and lands mono-colored loads, and
/// `try_spend_total` drains a bank **proportionally** for every hull, so the one
/// color a hauler carefully accumulated is diluted before the other two arrive.
/// Measured head-to-head on the standard bed, proportional beats neediest-first
/// by **+3.84% ± 0.20, 4/4 seeds** — a tiny error bar next to the ±3.06 either
/// scores against baseline, which is CRN pairing doing its job.
///
/// The hold is filled **along** that direction, not merely up to the shortfall:
/// a hauler that would fly home light instead overshoots in the ratio the
/// destination wants, because the next whole Band is already waiting behind this one
/// and ore banked in the right proportion is ore the following bill can spend.
///
/// **Then it tops up.** If the pile cannot supply the wanted direction — the
/// color is simply not in this rock — the remaining room loads proportionally,
/// because a half-empty hull has spent the same transit for less and banked ore
/// still buys hulls even when it buys no whole Band. A center that is short of nothing
/// skips the first pass entirely and this reduces to [`take_basics`].
///
/// **Only what is wanted** (T-147): each color at most its shortfall, and the
/// rest of the room is left for the next stop. Ore a buyer does not want is
/// worth nothing on this leg, and whether to stop again is priced
/// ([`Simulation::plan_next`]) rather than filled. The full-hold top-up this
/// replaced is appendix §D.55.
fn take_for_deficit(bank: &mut Minerals, deficit: &[Price; 3], capacity: Price) -> Minerals {
    let mut out = Minerals::default();
    let mut room = capacity.max(Price::ZERO);
    if room <= Price::ZERO {
        return out;
    }
    let short = deficit.iter().fold(Price::ZERO, |a, &b| a + b);
    // Each color is capped **twice** — at what is wanted, and at its
    // proportional share of the hold. The second cap is the one that does the
    // work: the infrastructure ladder is geometric, so a whole Band's bill
    // outgrows a hold, and past that point `min(want, room)` is just `room` and
    // one pile of one color takes everything — the atomicity the milk run
    // exists to break (T-91).
    for (i, &c) in Basic::ALL.iter().enumerate() {
        let share = if short > Price::ZERO { capacity * (deficit[i] / short) } else { Price::ZERO };
        let take = deficit[i].min(share).min(Price::new(bank.get_basic(c))).min(room).max(Price::ZERO);
        if take > Price::ZERO {
            bank.add_basic(c, -take.kilotons());
            out.add_basic(c, take.kilotons());
            room -= take;
        }
    }
    out
}

/// **Where the held-ground half of the candidate reduction starts** (T-113).
///
/// Slots `0..HELD` are the per-class winners and `HELD..2*HELD` the per-class
/// winners among held ground, so this is both the number of `PlanetClass`
/// values the scan keeps and the offset between the two halves. One definition,
/// because the scan and `flatten_candidate_slots` have to agree about it and a
/// constant with two definitions is an edit waiting to go wrong.
const HELD: usize = 3;

/// **Flatten the six-slot candidate reduction into the list the policy reads**
/// (T-113).
///
/// Slots `0..3` are the per-class winners; slots `3..6` are the per-class
/// winners *among worlds this empire's pickets hold*. The held winner of a
/// class is dropped when it already **is** that class's winner, so no world
/// appears twice.
///
/// Every consumer reads the list through `filter(..).max_by(score_then_id)`,
/// which a duplicate would not disturb — but a list that names a world twice is
/// one a future consumer can miscount, and the guard costs one comparison.
/// Extracted from the scan so that guard is testable without standing up a
/// simulation.
fn flatten_candidate_slots(best: &[Option<Candidate>; 6]) -> Vec<Candidate> {
    let mut v: Vec<Candidate> = best[..HELD].iter().flatten().copied().collect();
    for slot in 0..HELD {
        if let Some(h) = best[HELD + slot] {
            if best[slot].is_none_or(|c| c.ranked.id != h.ranked.id) {
                v.push(h);
            }
        }
    }
    v
}

/// **Every kilotonne the simulation is holding, broken out by where it stands**
/// (T-118, design law #11).
///
/// Mass conservation is the engine's most load-bearing invariant and it was
/// asserted in prose. This is the reading that makes it checkable: sum it, run,
/// sum again, and the difference is a leak unless something accounted for it.
///
/// Broken out rather than totalled because a single number that has moved tells
/// you nothing about *which* path leaked, and every conservation defect this
/// project has found was a specific transfer with one end missing — settlers
/// written into a hold with nothing debited (R-O74), a hull massing 30x more as
/// hull than as cargo (R-O57), a `max` where a sum belonged (T-117).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MassLedger {
    /// Undug minerals, still in the ground.
    pub in_ground: f64,
    /// Minerals an empire holds at a planet — at a yard or waiting on a rock,
    /// one quantity (T-134).
    pub held: f64,
    /// Minerals in a hold, in flight or parked.
    pub in_cargo: f64,
    /// Minerals standing as infrastructure — infrastructure **is** the minerals
    /// in it (T-70, R-O57), so this is mass and not a level.
    pub infrastructure: f64,
    /// Hull dry mass of every vehicle that still exists. Cost *is* dry mass
    /// (R-O57), so a fleet is a mineral holding that happens to fly.
    pub hulls: f64,
    /// People living on a world. Population is biosphere (design law #11).
    pub population: f64,
    /// Settlers riding in a hold.
    pub settlers: f64,
    /// Standing biomass that is not people.
    pub biomass: f64,
    /// Slag standing at a planet, inert (R-O59) — the unrecovered half of a
    /// scrapped hull.
    pub slag: f64,
    /// Wrecked hulls still on their course, with everything aboard (T-133).
    pub wrecks: f64,
    /// Missile rounds in flight and spent rounds' debris (T-139). Rounds in a
    /// hold or a holding are in `in_cargo` and `held`.
    pub ordnance_spent: f64,
}

impl MassLedger {
    /// Every store summed. The quantity design law #11 says cannot change
    /// except through a channel that accounts for it.
    pub fn total(&self) -> f64 {
        self.in_ground
            + self.held
            + self.in_cargo
            + self.infrastructure
            + self.hulls
            + self.population
            + self.settlers
            + self.biomass
            + self.slag
            + self.wrecks
            + self.ordnance_spent
    }

    /// Per-store differences, for saying *where* a leak is rather than that
    /// there is one.
    pub fn delta(&self, other: &MassLedger) -> MassLedger {
        MassLedger {
            in_ground: other.in_ground - self.in_ground,
            held: other.held - self.held,
            in_cargo: other.in_cargo - self.in_cargo,
            infrastructure: other.infrastructure - self.infrastructure,
            hulls: other.hulls - self.hulls,
            population: other.population - self.population,
            settlers: other.settlers - self.settlers,
            biomass: other.biomass - self.biomass,
            slag: other.slag - self.slag,
            wrecks: other.wrecks - self.wrecks,
            ordnance_spent: other.ordnance_spent - self.ordnance_spent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autopilot::Ranked;
    use crate::cards::CardId;
    use crate::galaxy::GalaxyConfig;

    /// Unit tests exercise *mechanics*, not the full expansion arc. The shipped
    /// defaults now snowball to thousands of vehicles across the 4,000-year
    /// horizon — that is the design, but it turns every full `run()` into a
    /// multi-second sim and the suite from 6 s into 315 s. So tests pin a short
    /// horizon; long-run coverage questions belong in an example or the offline
    /// search, not here.
    /// **A survey craft with nothing to survey is never built, and the minerals
    /// for it are never spent** (R-O86, design law #11).
    ///
    /// The leak this pins was on the engine's busiest path. `apply_build_with`
    /// debits the bank and holds the yard *before* dispatching the role, and
    /// `launch_survey` spawns nothing when the frontier is empty — so the order
    /// destroyed mass rather than converting it. On the standard bed that was
    /// **96% of every hull build**: 484,136 → 18,066 on seed 1 once the policy
    /// and this guard both stopped issuing it, with colony count and
    /// colony-years unmoved.
    ///
    /// Asserted as conservation rather than as a decline, because the decline is
    /// the implementation and the invariant is the point: the bank does not move
    /// unless an object came out.
    /// **Holdings-based pricing** (T-147, autopilot spec §3.9): the color an
    /// empire holds least of, against its works mix, is priced highest; the
    /// three prices sum to 4; ore at an outpost counts as ore at a world.
    #[test]
    fn an_empire_prices_highest_the_color_its_holdings_lack() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 5), test_cfg(5));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let rank = crate::autopilot::RankWeights::default();
        let mix = sim.world.works.get(sim.player_entity[0]).copied().unwrap_or_default().mix_w;
        for e in sim.owned_planets[0].clone() {
            if let Some(m) = sim.held_at_mut(e) {
                *m = Minerals::default();
            }
        }
        sim.holdings.elsewhere.retain(|&(p, _), _| p != 0);
        let close = |a: [f64; 3], b: [f64; 3]| (0..3).all(|c| (a[c] - b[c]).abs() < 1e-12);
        assert!(close(sim.color_prices(0, &rank), [4.0 / 3.0; 3]), "holding nothing prices every color alike");

        // Cyan and Yellow in their works-mix proportion, no Magenta: at the
        // shipped gain, the archetype weight `[1, 1, 2]` on the color missing.
        sim.held_at_mut(home).unwrap().add_basic(Basic::Cyan, 10.0 * mix[0]);
        sim.held_at_mut(home).unwrap().add_basic(Basic::Yellow, 10.0 * mix[2]);
        let prices = sim.color_prices(0, &rank);
        assert!(close(prices, [1.0, 2.0, 1.0]), "{prices:?}");
        assert_eq!(prices[1], Simulation::color_price_ceiling(&rank), "a color held at zero reaches the ceiling");

        // The Magenta arrives at an outpost: the empire holds every color in
        // proportion again.
        let rock = sim.planet_entity.iter().copied().find(|&e| sim.world.owner.get(e).is_none()).unwrap();
        sim.holding_mut(0, rock).add_basic(Basic::Magenta, 10.0 * mix[1]);
        assert!(close(sim.color_prices(0, &rank), [4.0 / 3.0; 3]));
    }

    #[test]
    fn a_scout_build_with_no_frontier_left_spends_nothing() {
        let mut sim = Simulation::with_baseline(Galaxy::generate(GalaxyConfig::new(2, 5)).unwrap(), test_cfg(5));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let home_pos = *sim.world.position.get(home).unwrap();
        // Fund it well past a scout's price so the decline cannot be poverty.
        sim.held_at_mut(home).unwrap().add_basic(Basic::Cyan, 1_000.0);

        // The hull the *default* standing layer surveys with, read rather than
        // named: naming one would make this test fail whenever a Doctrine write
        // moves the role, which is a different fact than the one it asserts.
        let doctrine = *sim.world.doctrine.get(sim.player_entity[0]).unwrap();
        let order = Standing::of(&doctrine).scout_order();
        let bank = |sim: &Simulation| sim.held_at(home).unwrap().basic_total();
        let vehicles = |sim: &Simulation| sim.world.role.items.iter().filter(|r| **r == Some(Role::Scout)).count();

        // With frontier left it builds and the mass becomes a hull.
        let before = (bank(&sim), vehicles(&sim));
        assert!(sim.survey_frontier(0) > 0, "a fresh galaxy has somewhere to scout");
        assert!(sim.apply_build_with(0, home, home_pos, order, &[]).is_some(), "a fresh galaxy buys a scout");
        assert!(bank(&sim) < before.0, "it was paid for");
        assert_eq!(vehicles(&sim), before.1 + 1, "and an object came out");

        // Dispatch a craft at every world, so `choose_survey_target` has nothing
        // left to pick — the state a colonized galaxy reaches and then stays in.
        let pids: Vec<PlanetId> = sim.planet_entity.iter().map(|&e| *sim.world.planet_id.get(e).unwrap()).collect();
        {
            let k = sim.world.knowledge.get_mut(sim.player_entity[0]).unwrap();
            for pid in pids {
                k.visited.insert(pid);
            }
        }
        assert_eq!(sim.survey_frontier(0), 0);

        let before = (bank(&sim), vehicles(&sim));
        assert!(sim.apply_build_with(0, home, home_pos, order, &[]).is_none(), "the order must be declined");
        assert_eq!(bank(&sim), before.0, "mass is conserved: a build that produced nothing spent nothing");
        assert_eq!(vehicles(&sim), before.1, "and nothing was created either");
    }

    /// **The economy tick must not move the population at all** (T-88, then
    /// T-94 — and the second landing reversed what this asserts).
    ///
    /// Two different things were wrong with `cycle_years` and only one of them
    /// was a bug.
    ///
    /// The bug: `growth_rate` is documented `1/cycle` and the logistic stepped
    /// it once per tick *regardless of the tick's length*, so shrinking the tick
    /// ran a fifty-times-faster economy rather than a better-integrated one. The
    /// objective duly reported **+58.6% work-years** for `cycle_years = 1`,
    /// which measured nothing. [`Simulation::tick_scale`] closes that, and it is
    /// still what this test guards.
    ///
    /// **What changed at T-94 is the second half.** With the rate correctly
    /// denominated, a 50-year forward Euler step was still a *bad* step —
    /// `r·dt = 0.873`, nowhere near the small-step regime — so refining it was a
    /// real gain and this test asserted **convergence**: each refinement moving
    /// the answer less than the last (1.99, 1.55, 1.22 on the shipped galaxy).
    /// That was the right assertion for an approximation that improves as you
    /// refine it.
    ///
    /// The step is now the **closed form**, which composes exactly, so there is
    /// nothing left to converge to and **invariance is the stronger claim.** On
    /// this bed the four tick sizes give 5,230 / 5,193 / 5,363 / 5,385 — a 3.7%
    /// spread across a 10x range, against **3.78x** under the Euler step.
    ///
    /// **This is not a return to the test's first version.** That one asserted
    /// invariance against an integrator that genuinely should have moved, failed
    /// at 2.92x, and was wrong to. The same assertion is right now for the
    /// opposite reason, and it still catches the original defect loudly: a
    /// per-cycle rate applied per tick without `tick_scale` moves this by the
    /// **step ratio**, which is 10x and nowhere near the bound below.
    #[test]
    fn the_economy_tick_does_not_move_the_population() {
        let pop_at = |cycle: f64| -> f64 {
            let mut cfg = test_cfg(1);
            cfg.horizon_years = 300.0;
            cfg.cycle_years = cycle;
            // Shared small bed (see `test_galaxy`); this reads one homeworld's
            // population and nothing else, so the scenery is pure cost and the
            // horizon stays where the comparison is legible.
            let mut sim = Simulation::with_baseline(test_galaxy(2, 1), cfg);
            sim.run();
            sim.snapshot()
                .planets
                .iter()
                .filter(|p| p.is_homeworld && p.owner == Some(0))
                .map(|p| p.population.kilotons())
                .sum()
        };
        // One world, not the empire total: the empire's population also counts
        // *colonies*, and the tick changes how many get founded, so the
        // aggregate conflates the integrator with the expansion loop and cannot
        // answer this question. (It was written that way first, and said 2.92x.)
        let pops = [pop_at(50.0), pop_at(25.0), pop_at(10.0), pop_at(5.0)];
        let lo = pops.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = pops.iter().copied().fold(0.0f64, f64::max);
        assert!(lo > 0.0, "the bed must grow a population to compare: {pops:?}");
        // The residual spread is the expansion loop, not the integrator: this
        // bed also colonizes, and which worlds it reaches by year 300 moves with
        // the tick for reasons that have nothing to do with the logistic (T-95).
        // 1.5 leaves five times the observed margin and is still far below the
        // 10x a missing `tick_scale` would produce.
        assert!(
            hi / lo < 1.5,
            "the population must not track the tick size — got {pops:?}, spread {:.3}x. The closed form composes \
             exactly, so a spread near the step ratio means a per-cycle rate is being applied per tick without \
             `tick_scale` (T-88), and one merely large means the step is an approximation again (T-94).",
            hi / lo
        );
    }

    /// **One freighter hold buys exactly one infrastructure whole Band, and the
    /// margin is 2.3%** (R-O90).
    ///
    /// This is not a knob and nobody set it. It is a coincidence between two
    /// independently ratified ladders — the hull cost ladder sets a Medium
    /// freighter's hold, the infrastructure cost ladder sets what a whole Band costs —
    /// and the engine's whole development rate turns on which side of it the
    /// defaults land:
    ///
    /// | | kt |
    /// |---|---|
    /// | Medium hold | **0.921** |
    /// | whole Band 1 → 2, the step above founding | **0.900** |
    /// | trips per whole Band | **0.977** |
    ///
    /// A colony is founded at whole Band 1 exactly (its stock *is* the recycled hull's
    /// 0.100 kt, T-70/R-O57), so the step above founding is the one every colony
    /// in the galaxy faces first, and a round trip is ~124 years
    /// (`examples/freight_gap`). One trip or two is therefore a factor of two on
    /// the whole development schedule.
    ///
    /// **Measured, by sweeping `cargo_unit_size`** (which scales holds and
    /// nothing else) at 1,500 yr on seeds 1 and 7:
    ///
    /// | `cargo_unit_size` | Medium hold | colony-years | work-years |
    /// |---|---|---|---|
    /// | 0.95 | 0.875 | 1,333,212 | 413,473 |
    /// | 0.98 | 0.903 | 1,294,462 | 436,873 |
    /// | **1.00** | **0.921** | **2,564,425** | **1,055,511** |
    /// | 1.05 | 0.967 | 2,550,150 | 1,028,645 |
    /// | 1.25 | 1.151 | 2,597,512 | 1,158,315 |
    ///
    /// A **step**, not a slope: 2% below the default halves the game and 25%
    /// above it buys ~1%. `examples/tree_gradient` found it as the three largest
    /// elasticities in the engine — `general_vehicle_cost`, `medium_fleet_size`
    /// and `cargo_unit_size`, which are the three knobs that set this hold — all
    /// reporting a ~50% collapse on one side and nothing on the other.
    ///
    /// **The test is here because three separately MC-tuned constants can walk
    /// off this edge without anything else failing.** It does not assert the
    /// margin is *correct* — that is R-O90, open — only that a change which
    /// crosses it has to say so.
    #[test]
    fn one_freighter_hold_covers_one_infrastructure_band() {
        let cfg = SimConfig::new(1);
        let hold = HullType::MediumSystems.cargo_capacity(&cfg);
        let founding = hull_cost(HullType::MediumSystems, &cfg);
        let step = infra_step_price(founding, &cfg);
        assert_eq!(infra_band_of(founding, &cfg), 1, "a colony is founded standing on whole Band 1");
        let trips = step.kilotons() / hold.kilotons();
        assert!(
            trips <= 1.0,
            "a Medium hold ({:.4} kt) no longer covers the whole_band above founding ({:.4} kt): {trips:.4} trips. \
             This is a cliff, not a gradient — 2% the wrong side of it halves colony-years and work-years \
             (R-O90). If that is intended, move this assertion and say why.",
            hold.kilotons(),
            step.kilotons()
        );
        assert!(
            trips > 0.90,
            "the hold now overshoots the whole_band by more than 10% ({trips:.4} trips). Not a fault, but the \
             coincidence this test pins has stopped being one and the sweep in the doc comment is stale."
        );
    }

    /// **An intermediate stop keeps the room for the piles still ahead**
    /// (T-91) — the whole difference between a milk run and a sequence of
    /// ordinary pickups.
    ///
    /// The share cap is the load-bearing half and the third case is why. A
    /// works bill grows geometrically with the whole Band (`infra_step_price`), so
    /// past the whole Band where a bill outgrows a hold, `min(want, room)` is just
    /// `room` — the first pile takes everything and the run is a normal pickup
    /// with extra transit. That is the regime development actually happens in.
    #[test]
    fn an_intermediate_stop_takes_its_share_and_leaves_the_rest() {
        let kt = Price::new;
        let cyan_only = || Minerals { cyan: 100.0, ..Default::default() };

        // An even three-color want over a 6 kt hold gives Cyan a 2 kt share.
        // The pile holds nothing else, so 4 kt of room survives the stop.
        let mut pile = cyan_only();
        let got = take_for_deficit(&mut pile, &[kt(3.0), kt(3.0), kt(3.0)], kt(6.0));
        assert!((got.cyan - 2.0).abs() < 1e-9, "cyan {}", got.cyan);
        assert!((got.basic_total().kilotons() - 2.0).abs() < 1e-9, "and no bulk top-up: {got:?}");

        // A bill far larger than the hold: the want cap is inert and only the
        // share cap stops this pile from filling the hull.
        let mut pile = cyan_only();
        let big = take_for_deficit(&mut pile, &[kt(90.0), kt(90.0), kt(90.0)], kt(6.0));
        assert!((big.cyan - 2.0).abs() < 1e-9, "still one third of the hold, not all of it: {big:?}");
    }

    /// **A mineral buys exactly the same works whether it deepens or founds
    /// (R-O87), which is why `reinvest_bias` cannot move work-years.**
    ///
    /// Work-years is `∫ Σ_p infra_p dt` — the Growth tree's objective
    /// (`Hyades_trees_and_card_value.md` §2.3.3) — and `reinvest_bias` is the
    /// knob that chooses between the only two things a center can spend
    /// minerals on. The natural expectation is that turning it up buys works.
    /// It does not, and the reason is an identity rather than a tuning
    /// accident:
    ///
    /// - **Deepen.** The bill is `infra_step_price / eta_works` and the stock
    ///   moves to exactly the next whole Band, so works rise by `infra_step_price`.
    ///   Works per mineral = `eta_works`.
    /// - **Found.** The bill is the colonizer's price, and the new colony's
    ///   stock is `founding_infra = hull_cost` — the recycled hull's minerals
    ///   *are* the stock (T-70), because a hull's mass is its cost (R-O57,
    ///   design law #11). Works per mineral = **1**.
    ///
    /// So at `eta_works = 1` the two routes are worth the same to the metric,
    /// to the last bit, and the bias is choosing between equals.
    ///
    /// **This is an identity about *stock*, and it is only half the argument —
    /// the half about *flow* runs the other way.** A colony is founded with a
    /// recycled hull and cannot keep improving that way, so what the two routes
    /// buy *afterwards* is not symmetric: deepening raises this center's build
    /// rate forever. Priced off the engine's own functions, whole Band I → II is
    /// **+29.0% hull/yr for 0.90 kt — nine colonizers — and pays itself back in
    /// 62 years** against a 1,500-year horizon. That should dominate, and the
    /// reason it does not is three separate facts, none of them this identity
    /// (`Hyades_industry.md` §6.19a, `examples/founding_tree`):
    ///
    /// 1. **Homeworlds are generated at `Band 2.0`** (`galaxy.rs`), which is
    ///    exactly where fabrication saturates, so the whole Band worth +29% is one
    ///    they already have. Whole Band II → III costs 19 kt — 190 colonizers — for
    ///    **+3.2%**.
    /// 2. **`slips` never grows.** `1 + ⌊F / slip_throughput⌋` with
    ///    `F < fab_cap = 0.2` and `slip_throughput = 0.1` is **2 berths at every
    ///    whole Band** (R-O85).
    /// 3. **Build rate governs a fifth of the timeline.** Measured at a
    ///    homeworld: yard utilization **18.8%**, and the gap from one decision
    ///    to the next is **1.5 yr after a committed build against 29.6 yr after
    ///    an `Idle`**, because `commit_one_build` returning `None` schedules
    ///    nothing and the next attempt is the economy tick at
    ///    `cycle_years = 50`. That is **T-88**, and it throttles the only
    ///    channel this knob has.
    ///
    /// **`eta_works` is the intended lever**, and it is a Design card's to
    /// move: it divides the deepening bill and nothing else, so a Production
    /// card genuinely does make a mineral buy more works. This test pins the
    /// *baseline* — card-free, the choice is neutral — so the day a ladder
    /// change or a card makes it non-neutral, the bias is worth re-sweeping and
    /// this is what says so.
    #[test]
    fn a_mineral_buys_the_same_works_whether_it_deepens_or_founds() {
        let cfg = SimConfig::new(1);
        let sim = Simulation::with_baseline(Galaxy::generate(GalaxyConfig::new(2, 1)).unwrap(), test_cfg(1));
        let works = cards::Works::default();
        assert_eq!(works.eta_works, 1.0, "the card-free baseline is what this identity is about");

        // Found: what the colonizer costs, against the works its hull becomes.
        let hull = hull_cost(HullType::MediumSystems, &cfg);
        assert_eq!(
            sim.founding_infra(HullType::MediumSystems),
            hull,
            "a recycled hull's minerals are the colony's works stock"
        );

        // Deepen, at every whole Band a center can actually stand on: what the bill
        // costs, against the works the whole Band adds.
        for n in 0..BandTier::MAX_PLAYABLE.band().bands() as usize {
            let stand = infra_price_at_band(n, &cfg);
            let step = infra_step_price(stand, &cfg);
            let billed: Price = works_bill(step, &works).iter().fold(Price::ZERO, |a, &b| a + b);
            let gained = infra_price_at_band(n + 1, &cfg) - stand;
            assert!(
                (billed - gained).kilotons().abs() < 1e-12,
                "whole Band {n}: billed {billed:?} against {gained:?} of works gained"
            );
            // And therefore the same works per mineral as founding does.
            let deepen_yield = gained / billed;
            let found_yield = sim.founding_infra(HullType::MediumSystems) / hull;
            assert!(
                (deepen_yield - found_yield).abs() < 1e-12,
                "whole_band {n}: deepening yields {deepen_yield} works per mineral, founding {found_yield} — \
                 reinvest_bias is no longer neutral for work-years and R-O87 wants re-sweeping"
            );
        }
    }

    /// **The build-wide axis is open, and turnaround did not move (R-O88).**
    ///
    /// Two ratified sections used to disagree and the engine implemented the
    /// intersection. `Hyades_industry.md` §3.2 says `slips` "scales without
    /// limit"; §6.3 (T-74) made the fabrication rate a Michaelis–Menten
    /// hyperbola bounded by `fab_cap`; and `slips` read that rate. So the axis
    /// was `fab_cap / slip_throughput = 2` berths — **closed, not short**: a
    /// yard on 10¹² kt of infrastructure still had two, and homeworlds are
    /// *generated* at whole Band II, already past the only step it had.
    ///
    /// The fix splits `F`'s two roles. `slips` is the **quantity** axis and
    /// reads the fabrication *stock*, unbounded. `berth_rate` is the **quality**
    /// axis and is the MM curve, now denominated per berth. §5.3's tree table
    /// then reads directly — Production buys fast berths, Expansion buys many
    /// slow ones — and neither tree is capped on the axis the other is strong
    /// in.
    ///
    /// **What this test is for is the claim that the change is surgical.**
    /// `fab_cap` went 0.2 → 0.1, which is a re-denomination and not a retune:
    /// the old code divided a planet-wide rate by a `slips` that was *always
    /// exactly 2* at every whole Band a center can occupy, so halving the ceiling
    /// reproduces the old per-berth rate bit-for-bit. Turnaround is therefore
    /// **unchanged at every playable whole Band**, and the only thing that moved is
    /// how many hulls a yard can have in the water at once.
    #[test]
    fn turnaround_is_unchanged_and_only_the_berth_count_opened() {
        let cfg = SimConfig::new(1);
        let works = cards::Works::default();
        let knee = works_knee(&cfg);

        for n in 1..=BandTier::MAX_PLAYABLE.band().bands() as usize {
            let stock = infra_price_at_band(n, &cfg);
            let u = employment_stock(stock, &works, cards::Employment::Fabrication);

            // What the pre-R-O88 engine charged: a planet-wide rate at
            // `fab_cap = 0.2`, divided by a berth count that was always 2.
            let old_planet_rate = 0.2 * u / (u + knee);
            let old_per_berth = old_planet_rate / 2.0;
            let new_per_berth = employment_rate(stock, &works, cards::Employment::Fabrication, cfg.fab_cap, knee);
            assert!(
                (old_per_berth - new_per_berth).abs() < 1e-15,
                "whole_band {n}: per-berth rate moved, {old_per_berth} → {new_per_berth}. \
                 R-O88 was supposed to be a re-denomination, not a retune"
            );

            // And the berth count is the thing that opened.
            let want = 1 + (u / infra_per_slip(&cfg)).floor() as usize;
            assert_eq!(slips(u, &cfg), want);
        }

        // Whole Band I keeps exactly the two berths it had; everything above opens.
        let berths = |n: usize| {
            slips(employment_stock(infra_price_at_band(n, &cfg), &works, cards::Employment::Fabrication), &cfg)
        };
        assert_eq!(berths(1), 2, "a whole Band-I yard is unchanged, which is what anchors the placeholder");
        assert!(berths(2) > berths(1), "whole Band II must now buy berths — it bought none before");
        assert!(berths(3) > berths(2));
        assert!(berths(4) > berths(3));

        // §3.3's approved schedule is now read off one constant.
        for (hull, want) in
            // **Moved by T-96**, and correctly: `t_build` tracks hull mass, and a
            // hull now masses its drive as well as its shell. ~~2.2 / 3.0 /
            // 12.0~~ — a bigger engine is more to fabricate, and the General
            // hull's is the biggest because drive scales with the hold.
            [
                (HullType::LimitedSystems, 2.2010),
                (HullType::MediumSystems, 3.0921),
                (HullType::GeneralSystems, 15.1544),
            ]
        {
            let m = hull_cost(hull, &cfg).on_scale::<units::Mass>().kilotons();
            assert!((cfg.build_lead_years + m / cfg.fab_cap - want).abs() < 1e-3, "{hull:?} floor moved");
        }
    }

    /// **The unit tests' galaxy: small, and that is the point** (`AGENTS.md` §2,
    /// "reduce the galaxy before the horizon").
    ///
    /// Measured in debug, which is how tests run: a 2-seat 60-year run costs
    /// **2,382 ms on the full field and 21 ms at 200 planets** — 110x, for
    /// scenery almost none of these tests read. Generation itself is noise
    /// either way (5–8 ms), so the cost is the *run*, and it is the planet count
    /// that drives it rather than the horizon: trimming `test_cfg` from 60 yr to
    /// 25 moved the target by under a second and started making assertions
    /// vacuous, while this took it from **62 s to single digits**.
    ///
    /// **What it trades**, so it is not rediscovered: a small field exercises
    /// every path fewer times and is worse at catching a fault that only appears
    /// at scale. That is why `tests/determinism.rs::full_run_reports_are_bit_identical`
    /// keeps full-size galaxies across every seat count (R-NET14) — shrink the
    /// scenery on tests that pin a *mechanism*, never on the one whose question
    /// **is** scale.
    fn test_galaxy(players: usize, seed: u64) -> Galaxy {
        let mut g = GalaxyConfig::new(players, seed);
        g.planet_count = 200;
        Galaxy::generate(g).unwrap()
    }

    /// The super-billed bed's horizon: past the barriers, long enough for a
    /// homeworld to reach Band IV and trade.
    const SUPER_BED_HORIZON: f64 = 1500.0;

    /// Past the first barrier by enough for both side runs to fire on the
    /// `test_galaxy(3, 11)` bed (T-134 stage 2). Probed: 250 passes, 220 has no
    /// colony-ship run, so 400 leaves 150 years of room for 0.08 s.
    const SIDE_RUN_HORIZON: f64 = 400.0;

    fn test_cfg(seed: u64) -> SimConfig {
        let mut cfg = SimConfig::new(seed);
        cfg.horizon_years = 60.0;
        cfg
    }

    /// For tests that run the sim **twice and compare the two bit-for-bit**.
    ///
    /// Those assert an *arithmetic identity* — logging is a side channel, the
    /// round layer is inert while everyone passes — and `AGENTS.md` §2 already
    /// settled what that costs: "determinism is a property of the arithmetic,
    /// not of how long you accumulate it." Two runs is two horizons, so these
    /// pay double for a horizon that buys them nothing.
    ///
    /// **Pinned at 120 yr, and it has now had to move twice for the same
    /// reason.** T-68 made `t_build` track mass (a Medium hull 10 yr → 3.0), so
    /// a center decides three times as often and 600 yr became 250. R-O88 opened
    /// the build-wide axis, so a yard has berths instead of two, and 250 became
    /// 120: the two paired tests were **35.5 s and 25.4 s of a 54 s target**
    /// between them. The identity is unchanged both times; only the bill was.
    ///
    /// **Probed past the value shipped, per `AGENTS.md` §2.** At 60 yr both
    /// still pass and the target is faster again, so 120 is roughly double the
    /// point where anything binds. What keeps that honest is
    /// [`paired_mechanism_fired`], which every caller asserts: a horizon cut
    /// until the runs are empty leaves "these two runs agree" true and
    /// meaningless.
    fn paired_cfg(seed: u64) -> SimConfig {
        let mut cfg = SimConfig::new(seed);
        cfg.horizon_years = 120.0;
        cfg
    }

    /// The guard for [`paired_cfg`]: a paired identity is vacuously true on two
    /// runs that did nothing, so assert that the run actually ran.
    fn paired_mechanism_fired(report: &SimReport) {
        assert!(
            report.events_processed > 1_000,
            "a paired run processed only {} events — the horizon has been cut past the point where              the identity asserts anything",
            report.events_processed
        );
    }

    #[test]
    fn only_an_inverted_hull_ladder_is_refused() {
        // The fault is now **one** condition, not two, and the story of how it
        // got to be two is the useful part.
        //
        // R-O58 coupled the cost ladder to the capacity ladder, so
        // `medium_fleet_size` is not just a price — it also sets how much
        // bigger a Medium hull is than a Limited one. Capacity used to be
        // normalized against the *live* Medium radius, i.e. divided by a
        // quantity that goes to zero as the ladder narrows, which made the
        // General : Medium ratio appear to diverge. That looked like a physical
        // absurdity and got a guard (`r_M < 1.25`). It was an artifact of the
        // normalizer. Against a fixed reference nothing diverges and narrow
        // ladders are perfectly meaningful, so the guard is gone.
        //
        // **Pins both legs of the ladder**, rather than varying one against
        // whatever the other currently defaults to. This test asserts a
        // *structural* property of the shell model, so inheriting a ratified
        // value makes it a test of that value instead — which is exactly what
        // happened when T-56 stage 3b moved `limited_fleet_size` 9 → 50 and
        // three tests failed for reasons that had nothing to do with what they
        // were checking.
        let mut cfg = SimConfig::new(1);
        cfg.limited_fleet_size = 9.0;

        cfg.medium_fleet_size = 3.0;
        assert!(cfg.hull_ladder_fault().is_none(), "the reference 1:3:9 ladder must be valid");
        let g_wide = HullType::GeneralSystems.cargo_capacity(&cfg);

        let l_hold = HullType::LimitedSystems.hold_volume(&cfg);
        let spread_wide = HullType::MediumSystems.hold_volume(&cfg) / l_hold;

        // **Narrow is legal**, and stage 3c changed what "narrow" does. It used
        // to drive the Medium hull's hold toward *zero*, because capacity was
        // `(r − 1)³` and `r` was a ratio to the Limited hull. Now the hold is
        // set by the price and the hull's own thickness, so a Medium hull
        // priced like a Limited one simply *has a Limited hull's hold*: the two
        // converge instead of collapsing. Same conclusion — a narrow ladder is
        // a real economic statement, not a modeling failure — reached by
        // arithmetic that no longer has a denominator in it.
        cfg.medium_fleet_size = 8.0;
        assert!(cfg.hull_ladder_fault().is_none(), "a narrow ladder is meaningful, not a fault");
        let spread_narrow = HullType::MediumSystems.hold_volume(&cfg) / l_hold;
        assert!(
            spread_narrow < 1.5 && spread_narrow < spread_wide,
            "a Medium hull priced like a Limited one must hold like one: {spread_narrow} vs {spread_wide}"
        );
        // Stated as an invariance rather than a magnitude: the General hull is
        // priced off `general_vehicle_cost` alone, so moving `medium_fleet_size`
        // must leave it *exactly* where it was. An absolute threshold here would
        // only be a test of `cargo_unit_size`, which is what it silently became
        // before stage 3b moved that value.
        assert_eq!(HullType::GeneralSystems.cargo_capacity(&cfg), g_wide, "General is untouched");

        // **Inverted is not.** A "Medium" hull cheaper — and therefore smaller
        // — than a "Limited" one is a contradiction in the naming, not a
        // physics the model can express, so it is still refused.
        cfg.medium_fleet_size = 9.0;
        assert!(cfg.hull_ladder_fault().is_some(), "equal costs means Medium is not larger");
        cfg.medium_fleet_size = 12.0;
        assert!(cfg.hull_ladder_fault().is_some(), "Medium cheaper than Limited inverts the ladder");
    }

    #[test]
    #[should_panic(expected = "degenerate hull ladder")]
    fn constructing_a_sim_on_a_degenerate_ladder_panics() {
        let galaxy = test_galaxy(3, 1);
        let mut cfg = test_cfg(1);
        // Both legs pinned: the fault is `medium ≥ limited`, and stating only
        // one side makes the test depend on the other's ratified value.
        cfg.limited_fleet_size = 9.0;
        cfg.medium_fleet_size = 12.0;
        let _ = Simulation::with_baseline(galaxy, cfg);
    }

    /// **T-75b: a works card play is recorded and the state re-derived, so the
    /// empire's works are independent of the order its cards were played in.**
    ///
    /// `cards::works_fold_is_order_independent` already pins [`cards::Works::fold`]
    /// itself. This pins the *engine's* half, which is the half that can go
    /// wrong in a way the fold cannot see: `apply_card_effect` could multiply
    /// the coefficient into the live `Works` and every fold test would still
    /// pass. The state that must be order-independent is the one the simulation
    /// reads, so assert it there.
    ///
    /// Bit-identical, not approximately equal — §6.5 is explicit that this is a
    /// desync condition and not a tidiness preference.
    #[test]
    fn playing_works_cards_in_any_order_leaves_the_same_empire_state() {
        use cards::{Card, CardId, Employment, Slant, Tree, WorksWrite};
        // `Card::effects` is a `'static` slice because `TIER0` is a const, so a
        // fixture built from runtime values leaks one array per card. Six of
        // them, once, in one test.
        let card = |i: u16, w: WorksWrite| Card {
            id: CardId(i),
            tree: Tree::Production,
            slant: Slant::Balanced,
            cost: 0.8,
            effects: Box::leak(Box::new([CardEffect::WriteWorks(w)])),
            needs_subject: false,
            status: cards::Status::Provisional { r_code: "R-CARD-fixture" },
        };
        // Multiplicative *and* additive writes, with factors chosen so the
        // permutations genuinely differ in float order — an order-insensitive
        // fixture would let a broken implementation through.
        let deck = [
            card(4, WorksWrite::Cap(Employment::Fabrication, 1.3)),
            card(1, WorksWrite::EtaWorks(1.1)),
            card(7, WorksWrite::Cap(Employment::Fabrication, 0.7)),
            card(2, WorksWrite::AllocWeight(Employment::Extraction, 0.1)),
            card(9, WorksWrite::AllocWeight(Employment::Extraction, 1.3)),
            card(3, WorksWrite::MixWeight(Basic::Yellow, 1.7)),
        ];
        let guard: f64 = deck
            .iter()
            .filter_map(|c| match c.sole_effect() {
                Some(CardEffect::WriteWorks(WorksWrite::Cap(_, f))) => Some(f),
                Some(CardEffect::WriteWorks(WorksWrite::EtaWorks(f))) => Some(f),
                _ => None,
            })
            .product();
        assert_ne!(guard, 1.3 * 0.7 * 1.1, "fixture must be order-sensitive to be worth running");

        let play = |order: &[usize]| {
            let galaxy = test_galaxy(2, 4);
            let mut sim = Simulation::with_baseline(galaxy, test_cfg(4));
            for &i in order {
                sim.apply_card_effect(0, &deck[i], Target::None, 0);
            }
            *sim.world.works.get(sim.player_entity[0]).unwrap()
        };

        let want = play(&[0, 1, 2, 3, 4, 5]);
        for order in [[5, 4, 3, 2, 1, 0], [2, 0, 5, 1, 4, 3], [1, 3, 0, 4, 2, 5], [3, 5, 1, 0, 2, 4]] {
            let got = play(&order);
            assert_eq!(
                got.eta_works.to_bits(),
                want.eta_works.to_bits(),
                "eta_works differs under {order:?}: {} vs {}",
                got.eta_works,
                want.eta_works
            );
            for i in 0..3 {
                assert_eq!(got.cap[i].to_bits(), want.cap[i].to_bits(), "cap[{i}] differs under {order:?}");
                assert_eq!(got.half[i].to_bits(), want.half[i].to_bits(), "half[{i}] differs under {order:?}");
                assert_eq!(got.alloc_w[i].to_bits(), want.alloc_w[i].to_bits(), "alloc_w[{i}] under {order:?}");
                assert_eq!(got.mix_w[i].to_bits(), want.mix_w[i].to_bits(), "mix_w[{i}] under {order:?}");
            }
        }

        // And the writes actually landed — an implementation that dropped every
        // one of them would satisfy every assertion above.
        assert_ne!(want, cards::Works::default(), "the plays must have moved the state");

        // The rate the simulation reads moves with it, which is the only reason
        // any of this matters.
        let galaxy = test_galaxy(2, 4);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(4));
        let yard = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let before = sim.fabrication_rate(yard);
        sim.apply_card_effect(0, &card(4, WorksWrite::Cap(Employment::Fabrication, 2.0)), Target::None, 0);
        assert!(sim.fabrication_rate(yard) > before, "a cap card must raise the yard's rate");
    }

    #[test]
    fn the_round_layer_is_behavior_neutral_while_everyone_passes() {
        // The baseline autopilot's `choose_card` returns `None`, so adding the
        // round layer must move *nothing*. This is what keeps every coverage
        // number in the tree — and the offline search resting on them — valid
        // across the card layer landing. Verified at the shipped defaults:
        // seed 1 / 3 seats / 4 kyr gives 1,044 colonies with and without.
        let galaxy = test_galaxy(3, 1);
        let mut with_rounds = Simulation::with_baseline(galaxy, paired_cfg(1));
        let a = with_rounds.run();
        paired_mechanism_fired(&a);

        let galaxy = test_galaxy(3, 1);
        let mut cfg = paired_cfg(1);
        cfg.years_per_round = 0.0; // disables the layer entirely
        let mut without = Simulation::with_baseline(galaxy, cfg);
        let b = without.run();

        for (pa, pb) in a.players.iter().zip(b.players.iter()) {
            assert_eq!(pa.colonies, pb.colonies);
            assert_eq!(pa.planets_owned, pb.planets_owned);
            assert_eq!(pa.total_population.kilotons().to_bits(), pb.total_population.kilotons().to_bits());
        }
        assert_eq!(a.planets_scanned_total, b.planets_scanned_total);
    }

    #[test]
    fn round_boundaries_fire_on_the_specified_cadence() {
        // **Rounds expressed against the horizon, not against a constant.** The
        // barrier is a scheduled event, so this pins that it chains itself
        // rather than being swept for — and the arithmetic is stated in terms of
        // `horizon_years` so that trimming `paired_cfg` cannot silently change
        // what the test asserts. It did once: R-O88 took the horizon 250 → 120
        // and the hard-coded `1` became a `0`, which is a test that was reading
        // a constant it did not own.
        let galaxy = test_galaxy(3, 1);
        let mut cfg = paired_cfg(1);
        let period = cfg.horizon_years / 3.0;
        cfg.years_to_first_round = period;
        cfg.years_per_round = period;
        let mut sim = Simulation::with_baseline(galaxy, cfg);
        sim.run();
        assert_eq!(sim.current_round(), 2, "three periods to the horizon means barriers 0, 1 and 2");

        // And it chains rather than firing once, and stops at the horizon rather
        // than running away. **Shortened the cadence, not the horizon**
        // (`AGENTS.md` §2 — cut samples, not the question): this used to buy its
        // extra barriers with a 1,400 yr run, which cost **437 s of a 507 s unit
        // target** once T-68 made hulls 3-4x quicker to build and the entity
        // count followed. A 25 yr cadence at 250 yr exercises **ten** barriers
        // where the long run exercised four, and the property under test — the
        // barrier reschedules itself and the last one lands below the horizon —
        // is exactly the same property, now better covered for 6% of the cost.
        let galaxy = test_galaxy(3, 1);
        let mut cfg = paired_cfg(1);
        let fine = cfg.horizon_years / 10.0;
        cfg.years_to_first_round = fine;
        cfg.years_per_round = fine;
        let mut chained = Simulation::with_baseline(galaxy, cfg);
        chained.run();
        assert_eq!(chained.current_round(), 9, "ten periods to the horizon means the last barrier is round 9");
    }

    #[test]
    fn apply_orders_is_total_and_an_illegal_order_costs_nothing() {
        // net §5.1 / design law #15. Every input maps to a legal transition:
        // a bogus seat, a bogus card and an unaffordable card must all leave
        // the sim untouched rather than panicking or half-applying.
        let galaxy = test_galaxy(3, 1);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(1));
        let before = sim.world.doctrine.get(sim.player_entity[0]).unwrap().growth_rate;

        sim.apply_orders(
            0,
            &[
                Order { seat: PlayerId(99), card: Some(CardId(3)), target: Target::None }, // no such seat
                Order { seat: PlayerId(0), card: Some(CardId(999)), target: Target::None }, // no such card
                Order { seat: PlayerId(1), card: None, target: Target::None },             // pass
            ],
        );

        assert_eq!(sim.world.doctrine.get(sim.player_entity[0]).unwrap().growth_rate, before);
    }

    /// **T-07: the centrality field is read from the seat's nearest center**,
    /// kept as a running maximum in `claim_planet` (the author's ruling of
    /// 2026-11-28). Checks that a rebuild reproduces the running field bit for
    /// bit, that a center reads exactly `exp(0) = 1`, that a founding raises
    /// the field to the new center's term exactly where that center is the
    /// nearer, and that losing a center rebuilds the field without it.
    /// **T-95: a band crossing is solved from the closed-form logistic and
    /// raised at the crossing.** A homeworld is put 3% below a band edge it
    /// can reach; the crossing must be scheduled before the next tick, and
    /// advancing the economy to it must land the population on the far side
    /// of the edge, with the advanced years recorded as part of the interval.
    #[test]
    fn a_band_crossing_is_scheduled_at_the_closed_form_time_and_lands_past_the_edge() {
        let mut sim = Simulation::with_baseline(test_galaxy(3, 1), test_cfg(1));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let k = sim.world.factors.get(home).unwrap().k_mass();
        let e = *sim.bands.edges.iter().find(|&&e| e < k).expect("an edge below K");
        sim.world.population.insert(home, Kilotons::new(e.kilotons() * 0.97));
        // Ample biomass, so the draw cannot throttle the step.
        sim.world.factors.get_mut(home).unwrap().biomass = k * 10.0;
        let before = sim.bands.level(*sim.world.population.get(home).unwrap());
        sim.econ_clock.insert(home.0, EconClock { partial: 0.0, next_tick: sim.config.cycle_years, generation: 0 });
        let doctrine = *sim.world.doctrine.get(sim.player_entity[0]).unwrap();
        sim.queue.clear();
        sim.schedule_band_crossing(home, &doctrine);
        let ev = sim.queue.pop().expect("a crossing before the next tick").0;
        let EventKind::BandCrossing { center, generation } = ev.kind else { panic!("expected a band crossing") };
        assert!(ev.time > 0.0 && ev.time < sim.config.cycle_years, "crossing at {} yr", ev.time);
        sim.clock = ev.time;
        sim.sys_band_crossing(center, generation);
        let after = *sim.world.population.get(home).unwrap();
        assert!(after >= e, "the step lands past the edge: {} kt against {} kt", after.kilotons(), e.kilotons());
        assert!(after.kilotons() < e.kilotons() * 1.0001, "and not far past it: {} kt", after.kilotons());
        assert!(sim.bands.level(after) > before, "the population is in the next band");
        assert_eq!(sim.econ_clock[&home.0].partial, ev.time, "the advanced years are part of the interval");
        // A stale generation is dropped without advancing anything.
        sim.clock = ev.time + 1.0;
        sim.sys_band_crossing(center, generation + 7);
        assert_eq!(*sim.world.population.get(home).unwrap(), after);
    }

    #[test]
    fn the_centrality_field_follows_the_nearest_center() {
        let mut sim = Simulation::with_baseline(test_galaxy(3, 1), test_cfg(1));
        let p = 0;
        sim.ensure_hub_field(p);
        // Found three colonies the way the engine does, with the field live.
        let unowned: Vec<Entity> =
            sim.planet_entity.iter().copied().filter(|&e| !sim.world.owner.contains(e)).take(3).collect();
        for e in unowned {
            sim.claim_planet(e, PlayerId(p as u32));
        }
        assert_eq!(sim.owned_planets[p].len(), 4, "the homeworld and three colonies");
        let running = sim.hub_field[p].clone();
        sim.hub_field_scale[p] = f64::NAN;
        sim.ensure_hub_field(p);
        assert_eq!(running, sim.hub_field[p], "a maximum does not depend on claim order");
        for &c in &sim.owned_planets[p] {
            let pid = sim.world.planet_id.get(c).unwrap().0 as usize;
            assert_eq!(sim.hub_field[p][pid], 1.0, "a center is its own nearest center");
        }
        let free =
            sim.planet_entity.iter().copied().find(|&e| !sim.world.owner.contains(e)).expect("an unowned planet");
        let before = sim.hub_field[p].clone();
        sim.claim_planet(free, PlayerId(p as u32));
        let at = *sim.world.position.get(free).unwrap();
        let s = sim.hub_field_scale[p];
        for (i, &e) in sim.planet_entity.iter().enumerate() {
            let d = sim.world.position.get(e).unwrap().distance(at);
            let want = before[i].max(crate::transcendental::exp(-d / s));
            assert_eq!(sim.hub_field[p][i], want, "planet {i}");
        }
        // A maximum cannot be taken back, so a lost center marks the field
        // stale and the next read rebuilds it without that center.
        sim.claim_planet(free, PlayerId(1));
        assert!(sim.hub_field_scale[p].is_nan(), "a lost center marks the field stale");
        sim.ensure_hub_field(p);
        assert_eq!(before, sim.hub_field[p], "the rebuilt field is the field before the founding");
    }

    #[test]
    fn a_step_returns_its_staffed_share_and_deepening_the_unstaffed_loses_stock() {
        // T-108. With the next Band's people the whole step is worked. At
        // exactly the people today's stock needs, the step raises `P_req`
        // faster than the stock (`∝ I^1.5` within a Band), so the worked stock
        // *falls*: the return is negative, which is the case the test exists
        // to refuse. Off, staffing is not a factor and every step returns 1.
        let mut cfg = test_cfg(1);
        cfg.population_staffs_industry = true;
        let mut sim = Simulation::with_baseline(test_galaxy(3, 1), cfg);
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        // At `t = 0` a homeworld stands at 1 kt of stock with 1,076 kt of
        // people; the next whole Band is 20 kt and needs 2,828 kt, so about a
        // third of it would be worked.
        let f = *sim.world.factors.get(home).unwrap();
        let next = infra_price_at_step(infra_step_of(f.infra, &sim.config) + 1, &sim.config);
        let r_start = sim.step_return(home, 0.0);
        assert!(r_start > 0.0 && r_start < 1.0, "a homeworld can staff part of its next Band, got {r_start}");
        sim.world.population.insert(home, next.mass_at_same_band_from(cost_anchor(&sim.config)));
        let r_rich = sim.step_return(home, 0.0);
        assert!((r_rich - 1.0).abs() < 1e-9, "with the next Band's people the whole step is worked, got {r_rich}");

        let f = *sim.world.factors.get(home).unwrap();
        let p = f.infra.mass_at_same_band_from(cost_anchor(&sim.config));
        sim.world.population.insert(home, p);
        let r_exact = sim.step_return(home, 0.0);
        assert!(r_exact < 0.0, "deepening an exactly staffed center lowers its worked stock, got {r_exact}");
        sim.world.population.insert(home, p * 2.0);
        let r_double = sim.step_return(home, 0.0);
        assert!(r_exact < r_double && r_double <= 1.0, "more people, more of the step worked: {r_exact} -> {r_double}");

        sim.config.population_staffs_industry = false;
        assert_eq!(sim.step_return(home, 0.0), 1.0);
    }

    #[test]
    fn a_homeworld_starts_exactly_staffed_and_losing_people_unstaffs_it() {
        // **T-107's anchor, pinned.** `P_req` is the people mass at the stock's
        // own Band reading. A homeworld starts at population `Band II .785`
        // (T-147) over infrastructure at Band 2 — about 34 times the people
        // its stock needs — so at `t = 0` it is fully staffed and switching
        // the rule on moves nothing there. If generation or either ladder's
        // anchor ever moves below that, this fails before a measurement
        // silently starts from an understaffed homeworld.
        let mut cfg = test_cfg(1);
        cfg.population_staffs_industry = true;
        let mut sim = Simulation::with_baseline(test_galaxy(3, 1), cfg);
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let u0 = sim.staffing(home);
        assert!((u0 - 1.0).abs() < 1e-9, "a homeworld starts fully staffed, got u = {u0}");

        // At exactly the people the stock needs, half of them work half of it
        // — `u` is linear below 1.
        let f = *sim.world.factors.get(home).unwrap();
        let p = f.infra.mass_at_same_band_from(cost_anchor(&sim.config));
        assert!(sim.world.population.get(home).unwrap().kilotons() > 30.0 * p.kilotons());
        sim.world.population.insert(home, p);
        assert!((sim.staffing(home) - 1.0).abs() < 1e-9);
        sim.world.population.insert(home, p * 0.5);
        let u_half = sim.staffing(home);
        assert!((u_half - 0.5).abs() < 1e-9, "half the people should staff half the stock, got {u_half}");

        // And it reaches output: extraction and a berth both fall with it.
        let staffed = {
            sim.world.population.insert(home, p);
            (sim.extraction_rate(home), sim.berth_rate(home))
        };
        sim.world.population.insert(home, p * 0.5);
        let thin = (sim.extraction_rate(home), sim.berth_rate(home));
        assert!(thin.0 < staffed.0, "extraction must read the worked stock");
        assert!(thin.1 < staffed.1, "a berth must read the worked stock");

        // Off, population is not an argument — the pre-T-107 engine exactly.
        sim.config.population_staffs_industry = false;
        assert_eq!(sim.extraction_rate(home), staffed.0);
    }

    #[test]
    fn an_unaffordable_card_is_a_pass_and_an_affordable_one_lands() {
        // **T-120, reframed at T-122.** `apply_orders` coerces an unaffordable
        // card to a *pass* rather than failing, so a bed that issues its orders
        // and then runs cannot tell "the card did nothing" from "the card was
        // never played". Pinned in both directions.
        //
        // This test is about the predicate, not about *when* a card is legal.
        // It plays at construction because that is the cheapest state with a
        // known bank; earliest legal play is the round-0 barrier at
        // `years_to_first_round`, and the opening before it is card-free.
        let galaxy = test_galaxy(3, 1);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(1));
        let card = cards::card(cards::CardId(3)).unwrap();
        assert!(card.cost > 0.0, "a free card would make this question vacuous");
        assert!(sim.empire_can_afford(0, Price::new(card.cost)), "the seeded homeworld bank must cover it");

        let before = sim.world.doctrine.get(sim.player_entity[0]).unwrap().growth_rate;
        sim.apply_orders(0, &[Order { seat: PlayerId(0), card: Some(cards::CardId(3)), target: Target::None }]);
        assert!(
            sim.world.doctrine.get(sim.player_entity[0]).unwrap().growth_rate > before,
            "the write must land, not coerce to a pass"
        );

        // And the coercion is real: a price above the whole empire's holdings
        // leaves the doctrine where it is.
        let sim2 = Simulation::with_baseline(test_galaxy(3, 1), test_cfg(1));
        assert!(!sim2.empire_can_afford(0, Price::new(1e9)));
        let g0 = sim2.world.doctrine.get(sim2.player_entity[0]).unwrap().growth_rate;
        assert_eq!(
            Order { seat: PlayerId(0), card: Some(cards::CardId(3)), target: Target::None }.coerce(false).card,
            None,
            "an unaffordable order is a pass"
        );
        assert_eq!(sim2.world.doctrine.get(sim2.player_entity[0]).unwrap().growth_rate, g0);
    }

    #[test]
    fn a_politics_card_publishes_a_rivals_scans_without_asking() {
        // politics §5.3 / §6 — disclosure is the attack, and it is not opt-in.
        // Player 0 publishes player 1's scan record; player 2, who is not
        // involved at all, learns everything player 1 knew.
        let galaxy = test_galaxy(3, 1);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(1));
        sim.run();

        let scanned_of = |s: &Simulation, p: usize| s.world.knowledge.get(s.player_entity[p]).unwrap().scanned.clone();
        let victim = scanned_of(&sim, 1);
        let bystander_before = scanned_of(&sim, 2);
        assert!(!victim.is_empty(), "the victim must know something worth publishing");
        assert!(!victim.is_subset(&bystander_before), "and the bystander must not already know it");

        // Fund the attacker so the play is affordable, then publish.
        let attacker_home = sim
            .planet_entity
            .iter()
            .copied()
            .find(|&e| sim.world.owner.get(e).copied() == Some(PlayerId(0)) && sim.owns_planet(e));
        if let Some(h) = attacker_home {
            let s = sim.held_at_mut(h).unwrap();
            s.cyan += 100.0;
        }
        sim.apply_orders(1, &[Order { seat: PlayerId(0), card: Some(CardId(2)), target: Target::Player(PlayerId(1)) }]);

        let bystander_after = scanned_of(&sim, 2);
        assert!(victim.is_subset(&bystander_after), "everything the victim knew is now public");
        assert!(bystander_after.len() > bystander_before.len(), "and the bystander strictly gained");
    }

    fn run_default(players: usize, seed: u64) -> (Simulation, SimReport) {
        let galaxy = test_galaxy(players, seed);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(seed));
        let report = sim.run();
        (sim, report)
    }

    #[test]
    fn survey_scans_planets() {
        let (_sim, report) = run_default(3, 42);
        assert!(report.planets_scanned_total > 3, "exploration stalled: {report:?}");
    }

    #[test]
    fn empires_expand_beyond_the_homeworld() {
        // **Its own horizon, not `test_cfg`'s** (the trio homeworld): a
        // homeworld mines nothing of its own, so its first colony waits on
        // freight from its companions. Probed on seed 42: 80 yr founds none,
        // 100 yr founds one; 120 ships.
        let mut cfg = test_cfg(42);
        cfg.horizon_years = 120.0;
        let report = Simulation::with_baseline(test_galaxy(3, 42), cfg).run();
        let total_colonies: usize = report.players.iter().map(|p| p.colonies).sum();
        assert!(total_colonies > 0, "no colonies founded: {report:?}");
    }

    #[test]
    fn population_grows_past_the_starting_towns() {
        let (_sim, report) = run_default(3, 42);
        // 3 homeworlds start at pop 2 each (=6); growth must exceed that.
        let total_pop: f64 = report.players.iter().map(|p| p.total_population.kilotons()).sum();
        assert!(total_pop > 6.5, "population did not grow: {total_pop}");
    }

    #[test]
    fn deterministic_same_seed_same_outcome() {
        // **The third paired-run test, and the most expensive of them** — six
        // seats, run twice. `paired_cfg` for the same reason as the other two:
        // determinism is a property of the arithmetic, not of how long you
        // accumulate it (`AGENTS.md` §2), and after T-68 this one run was 65 s
        // of a 68 s unit target on its own. `tests/determinism.rs` is the
        // full-scale guard; this is the in-module smoke version of it.
        let mk = |seed: u64| {
            let galaxy = test_galaxy(6, seed);
            let mut sim = Simulation::with_baseline(galaxy, paired_cfg(seed));
            let report = sim.run();
            (sim, report)
        };
        let (_a, ra) = mk(7);
        let (_b, rb) = mk(7);
        paired_mechanism_fired(&ra);
        assert_eq!(ra.events_processed, rb.events_processed);
        assert_eq!(ra.planets_scanned_total, rb.planets_scanned_total);
        let pa: Vec<usize> = ra.players.iter().map(|p| p.planets_owned).collect();
        let pb: Vec<usize> = rb.players.iter().map(|p| p.planets_owned).collect();
        assert_eq!(pa, pb);
    }

    #[test]
    fn vehicles_persist_they_do_not_despawn() {
        // Every spawned entity is still present at the end (planets + players +
        // every vehicle ever built); the engine never recycles indices.
        let (sim, _r) = run_default(3, 5);
        let vehicles =
            (0..sim.world.entity_count()).filter(|&i| sim.world.role.get(sim.world.entity_at(i)).is_some()).count();
        assert!(vehicles >= 18, "expected the 6×3 opening scouts to persist, got {vehicles}");
    }

    #[test]
    fn minerals_deplete_when_mined() {
        // The homeworld mines its own density every cycle, so its metallicity
        // must fall over the game.
        let galaxy = test_galaxy(3, 11);
        let hw = galaxy.homeworlds[0];
        let before = galaxy.planet(hw).minerals.total_mass().kilotons();
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(11));
        sim.run();
        let after = {
            let e = sim.planet_entity[hw.0 as usize];
            sim.world.density.get(e).unwrap().total_mass().kilotons()
        };
        assert!(after < before, "density did not deplete: {before} -> {after}");
    }

    #[test]
    fn positions_are_deterministic_and_continuous() {
        // Two identical runs must agree bit-for-bit on every entity's position
        // across a grid of times; and motion must never exceed c between samples.
        let mk = || {
            let g = test_galaxy(3, 23);
            Simulation::with_baseline(g, SimConfig::new(23))
        };
        let mut a = mk();
        let mut b = mk();
        // advance both identically by stepping
        for _ in 0..2000 {
            a.step();
            b.step();
        }
        let t = a.clock();
        let pa = a.positions_at(t);
        let pb = b.positions_at(t);
        assert_eq!(pa.len(), pb.len());
        for (x, y) in pa.iter().zip(pb.iter()) {
            assert_eq!(x.x.to_bits(), y.x.to_bits());
            assert_eq!(x.y.to_bits(), y.y.to_bits());
            assert_eq!(x.z.to_bits(), y.z.to_bits());
        }
        // continuity / sub-luminal: small time step ⇒ small displacement (≤ c·dt).
        let dt = 0.5;
        let p0 = a.positions_at(t);
        let p1 = a.positions_at(t + dt);
        for (u, v) in p0.iter().zip(p1.iter()) {
            assert!(u.distance(*v) <= dt + 1e-6, "entity moved faster than light");
        }
    }

    #[test]
    fn logging_is_silent_by_default() {
        let (sim, _r) = run_default(3, 17);
        assert!(sim.log().is_empty(), "no category was enabled; log should be empty");
    }

    #[test]
    fn enabling_a_category_captures_real_events() {
        let galaxy = test_galaxy(3, 17);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(17));
        sim.set_log_filter(crate::log::LogFilter::all());
        sim.run();

        assert!(!sim.log().is_empty(), "expected records once logging is enabled");
        assert!(sim.log().by_category(crate::log::LogCategory::Production).count() > 0);
        assert!(sim.log().by_category(crate::log::LogCategory::Mining).count() > 0);
        assert!(sim.log().by_category(crate::log::LogCategory::Vehicles).count() > 0);
        assert!(sim.log().by_category(crate::log::LogCategory::Scanning).count() > 0);
        // every player appears in at least one record
        for p in 0..3u32 {
            assert!(sim.log().by_player(p).count() > 0, "no records for player {p}");
        }
    }

    #[test]
    fn logging_does_not_affect_outcomes() {
        // The whole point of the diagnostic seam is that it's a pure side
        // channel: turning it on must not change a single bit of the
        // simulation's deterministic results.
        let mk = |logging: bool| {
            // Six seats, small bed. This asserts an *identity* — the log is a
            // pure side channel — so it needs the mechanism to have fired and
            // nothing else; the seat count is what makes the log interesting
            // (every player must appear) and the planet count was pure scenery.
            // It was 58 s of a 67 s unit target on the full field.
            let mut s = Simulation::with_baseline(test_galaxy(6, 2024), paired_cfg(2024));
            if logging {
                s.set_log_filter(crate::log::LogFilter::all());
            }
            s
        };
        let mut quiet = mk(false);
        let mut loud = mk(true);
        let rq = quiet.run();
        let rl = loud.run();

        paired_mechanism_fired(&rq);
        assert_eq!(rq.events_processed, rl.events_processed);
        assert_eq!(rq.planets_scanned_total, rl.planets_scanned_total);
        for (pq, pl) in rq.players.iter().zip(rl.players.iter()) {
            assert_eq!(pq.planets_owned, pl.planets_owned);
            assert_eq!(pq.colonies, pl.colonies);
            assert_eq!(pq.mining_outposts, pl.mining_outposts);
            assert_eq!(pq.total_population.kilotons().to_bits(), pl.total_population.kilotons().to_bits());
        }
        assert!(!loud.log().is_empty());
        assert!(quiet.log().is_empty());
    }

    /// **Combat off reproduces the galaxy bit-for-bit** (T-111).
    ///
    /// **A galaxy nobody armed fires no shot** (T-111, T-133). There is no
    /// master switch: fire needs a Design that mounts weapons, and only the
    /// Warfare card's hulls do, so a card-free run never enters the fire path.
    /// Every coverage, colony-year and work-year figure this project measured
    /// before anything fought rests on that, so it is asserted here rather
    /// than assumed: no armed hull, no encounter, and two runs agree.
    #[test]
    fn a_galaxy_nobody_armed_fires_no_shot() {
        let mk = || Simulation::with_baseline(test_galaxy(3, 2024), paired_cfg(2024));
        let mut a = mk();
        let mut b = mk();
        a.set_log_filter(crate::log::LogFilter::none().with(crate::log::LogCategory::Combat));
        let ra = a.run();
        let rb = b.run();
        paired_mechanism_fired(&ra);
        assert!(a.armed.is_empty(), "no Design the card-free standing layer builds is armed");
        assert_eq!(ra.events_processed, rb.events_processed);
        for (pa, pb) in ra.players.iter().zip(rb.players.iter()) {
            assert_eq!(pa.colonies, pb.colonies);
            assert_eq!(pa.total_population.kilotons().to_bits(), pb.total_population.kilotons().to_bits());
        }
        // **Nothing was destroyed *by fire*, which is not the same claim as
        // "no slag"** (T-118): scrapping a hull leaves its unrecovered half as
        // slag, so a peaceful galaxy accumulates it from ordinary retirement.
        assert_eq!(a.log().iter().count(), 0, "an unarmed galaxy logged a combat event");
    }

    /// A bed where two empires have actually grown into each other.
    ///
    /// **The horizon is the whole content of this helper.** `paired_cfg`'s
    /// 120 yr produces 12 occupied sites and **zero** shared ones — the seats
    /// are still expanding into empty space and have not met. So a combat test
    /// at 120 yr passes or fails on whether anyone has *met*, which is not what
    /// it is asking. `AGENTS.md` §2's rule about horizons cut past the point a
    /// mechanism fires, arrived at from the other side: this one had to go
    /// **up**.
    fn contact_cfg(seed: u64) -> SimConfig {
        let mut cfg = SimConfig::new(seed);
        cfg.horizon_years = 400.0;
        cfg
    }

    /// Three seats whose doctrine says a neutral is an enemy, and one of which
    /// carries the Warfare card's writes — **since T-125 a fight needs a
    /// Design that mounts weapons**, and only that card's hulls do, so a table
    /// of hostile but unarmed empires fights and kills nothing.
    fn belligerents(galaxy: Galaxy, cfg: SimConfig) -> Simulation {
        let autopilots: Vec<Box<dyn Autopilot>> = (0..3)
            .map(|i| {
                let mut d = Doctrine { engage_neutrals: true, ..Doctrine::default() };
                if i == 0 {
                    crate::cards::apply_doctrine_write(&mut d, crate::cards::DoctrineWrite::ArmedFrontier);
                }
                Box::new(BaselineAutopilot::new(d)) as Box<_>
            })
            .collect();
        Simulation::new(galaxy, cfg, autopilots)
    }

    /// **Armed hulls that meet fire, and what they wreck is slag** (T-111,
    /// T-133, design law #11). The counterpart of the test above: with the
    /// Warfare card's writes on one seat, encounters begin, hulls are wrecked,
    /// and every kilotonne a wreck logged is still in the galaxy — a wreck
    /// keeps its course (the author's ruling), so it is counted where it is,
    /// not at a planet. `mass_is_conserved_through_the_blockade` weighs the
    /// whole board.
    #[test]
    fn armed_hulls_that_meet_fire_and_their_wrecks_are_slag() {
        let mut sim = belligerents(test_galaxy(3, 2024), contact_cfg(2024));
        sim.set_log_filter(crate::log::LogFilter::none().with(crate::log::LogCategory::Combat));
        sim.run();
        let (mut encounters, mut wrecks, mut logged_slag) = (0usize, 0usize, 0.0);
        for r in sim.log().iter() {
            match r.event {
                LogEvent::EncounterBegan { .. } => encounters += 1,
                LogEvent::HullWrecked { slag, .. } => {
                    wrecks += 1;
                    logged_slag += slag;
                }
                _ => {}
            }
        }
        assert!(encounters > 0, "armed hulls met nobody — detection never fired");
        assert!(wrecks > 0, "nothing was wrecked, so the slag half asserts nothing");
        let (count, standing) = (0..sim.world.next)
            .filter_map(|i| sim.world.wreck.get(Entity(i)))
            .fold((0usize, 0.0), |(n, m), w| (n + 1, m + w.mass.kilotons()));
        assert_eq!(count, wrecks, "every wreck logged is a wreck in the galaxy");
        assert!(
            (standing - logged_slag).abs() <= 1e-12 * logged_slag.max(1.0),
            "{logged_slag} kt logged, {standing} kt in wrecks"
        );
        let lightest = HullType::ALL.iter().map(|&h| hull_dry_mass(h, &sim.config).kilotons()).fold(f64::MAX, f64::min);
        assert!(logged_slag >= wrecks as f64 * lightest - 1e-9, "{wrecks} wrecks logged only {logged_slag} kt");
    }

    /// **Only the Warfare card arms a hull** (T-125). Every Design the default
    /// standing layer builds is unarmed; after the card's writes, every role
    /// that moved onto the Contact family mounts beams.
    #[test]
    fn only_the_warfare_card_arms_a_hull() {
        let cfg = test_cfg(1);
        let combat = CombatConfig::default();
        let plain = Doctrine::default();
        let mut armed = Doctrine::default();
        crate::cards::apply_doctrine_write(&mut armed, crate::cards::DoctrineWrite::ArmedFrontier);
        for role in [Role::Scout, Role::Colonizer, Role::Miner, Role::Freighter] {
            let (hull, class) = crate::autopilot::Standing::of(&plain).design_for(role);
            assert!(!design_loadout(hull, class, &cfg, &combat).is_armed(), "{role:?} on {hull:?} is armed by default");
        }
        for h in crate::autopilot::Standing::of(&plain).colonizer_ladder() {
            assert!(!design_loadout(h, Class::Unnamed, &cfg, &combat).is_armed(), "colonizer {h:?} armed by default");
        }
        for role in [Role::Scout, Role::Picket] {
            let (hull, class) = crate::autopilot::Standing::of(&armed).design_for(role);
            assert!(
                design_loadout(hull, class, &cfg, &combat).is_armed(),
                "{role:?} on {hull:?} unarmed under the card"
            );
        }
        let gcv = design_loadout(HullType::GeneralContactVehicle, Class::Unnamed, &cfg, &combat);
        let lcv = design_loadout(HullType::LimitedContactVehicle, Class::Unnamed, &cfg, &combat);
        assert_eq!(lcv.beams, 1, "the Limited Contact hull is the unit mount");
        assert!(gcv.beams > lcv.beams, "a bigger payload mounts more beams (design law #2): {} vs 1", gcv.beams);
    }

    /// **An empty side is a walkover, not a panic** (T-111).
    ///
    /// `laser_ships[0]` was an arena assumption — a scenario always seeds both
    /// fleets. The simulation reaches the empty case legitimately (a crew that
    /// left between the arrival and the shot), and a panic in the event loop on
    /// a legal board state is a crash, not a rule.
    #[test]
    fn an_engagement_with_one_empty_side_is_a_walkover() {
        use crate::combat::{Combatant, FleetTrajectory};
        let cfg = SimConfig::new(1);
        let combat = CombatConfig::default();
        let mut rng = Rng::new(1);
        let fleets = [FleetTrajectory { origin: Vec3::ZERO, velocity: Vec3::ZERO }; 2];
        let one = crate::arena::spawn_fleet(
            &mut rng,
            0,
            3,
            Role::Miner,
            HullType::LimitedSystems,
            crate::combat::STATION_RADIUS,
            crate::combat::STATION_PERIOD,
        );
        let none: Vec<Combatant> = Vec::new();

        let a = crate::combat::resolve_engagement(&cfg, &combat, &mut rng, &fleets, &one, &none, 0.1, 0.0005, 0.05);
        assert_eq!(a.laser_survivors, 3);
        assert_eq!(a.missile_survivors, 0);
        let b = crate::combat::resolve_engagement(&cfg, &combat, &mut rng, &fleets, &none, &one, 0.1, 0.0005, 0.05);
        assert_eq!(b.laser_survivors, 0);
        assert_eq!(b.missile_survivors, 3);
    }

    /// **A Design's engagement range is where its fire control stops holding**
    /// (T-133, the author's ruling that engagement range depends on weapon
    /// accuracy). Against the reference target — station-keeping at the
    /// midpoints of the spread — `laser_hit_check` hits at 99% of the range and
    /// misses at 101% of it, in every orbital plane and phase. A more accurate
    /// Design reaches farther, and the range reaches the Design through its
    /// loadout.
    #[test]
    fn engagement_range_is_where_fire_control_stops_holding() {
        use crate::combat::{
            engagement_range_ly, laser_hit_check, Combatant, FleetTrajectory, StationKeeping, STATION_PERIOD,
            STATION_RADIUS,
        };
        let combat = CombatConfig::default();
        let accuracy = combat.laser_hit_tolerance;
        let range = engagement_range_ly(accuracy);
        assert!((7.8e-3..8.0e-3).contains(&range), "the arena's accuracy reaches {range} ly");
        let radius = 0.5 * (STATION_RADIUS.0 + STATION_RADIUS.1);
        let period = 0.5 * (STATION_PERIOD.0 + STATION_PERIOD.1);
        let fleets = [FleetTrajectory { origin: Vec3::ZERO, velocity: Vec3::ZERO }];
        for seed in 1..=20u64 {
            let mut rng = Rng::new(seed);
            let target = Combatant {
                role: Role::Colonizer,
                hull: HullType::MediumSystems,
                thrust_factor: 1.0,
                fleet: 0,
                station: StationKeeping::draw(&mut rng, (radius, radius), (period, period)),
                maneuver_velocity: Vec3::ZERO,
                maneuver_start: 0.0,
                maneuver_origin_offset: Vec3::ZERO,
            };
            // The light-crossing is measured to the target's position, so place
            // the shooter at the wanted distance from it, not from the fleet.
            let at = |d: f64| target.position_at(&fleets, 0.0).add(Vec3::new(d, 0.0, 0.0));
            assert!(laser_hit_check(at(0.99 * range), &target, &fleets, 0.0, accuracy), "seed {seed}: hit inside");
            assert!(!laser_hit_check(at(1.01 * range), &target, &fleets, 0.0, accuracy), "seed {seed}: miss outside");
        }
        let mut last = 0.0;
        for k in [0.25, 0.5, 1.0, 2.0, 4.0] {
            let r = engagement_range_ly(k * accuracy);
            assert!(r > last, "a more tolerant fire control reaches farther: {k} gives {r}");
            last = r;
        }
        let cfg = test_cfg(1);
        let cairn = design_loadout(HullType::LimitedContactVehicle, Class::Cairn, &cfg, &combat);
        assert_eq!(cairn.fire_control_ly, accuracy, "the Cairn fires with its class's accuracy");
        assert_eq!(cairn.fire_enemy_ly, range, "and its fire distances are that accuracy's range");
        assert_eq!(cairn.fire_neutral_ly, range);
        let sharp = CombatConfig {
            fire_control_by_class: crate::combat::ByClass { cairn: 0.25, ..combat.fire_control_by_class },
            ..combat
        };
        let sharp_cairn = design_loadout(HullType::LimitedContactVehicle, Class::Cairn, &cfg, &sharp);
        assert!(sharp_cairn.fire_enemy_ly < range, "a class write moves its range, and only its own");
        let scarp = design_loadout(HullType::GeneralContactVehicle, Class::Scarp, &cfg, &sharp);
        assert_eq!(scarp.fire_enemy_ly, range);
    }

    /// **A wreck point is past the structure and follows its curve** (T-133,
    /// warfare §8.19.5). No hull is wrecked within its structure, the point
    /// rises with the hull's draw, and the draw maps onto the Weibull odds
    /// `1 − e^(−(x / x₀)^(1/γ))` within the run-path arithmetic's error — at
    /// the shipped spread, which takes the exact square root, and at one that
    /// takes the general power.
    #[test]
    fn a_wreck_point_is_past_the_structure_and_follows_its_curve() {
        let s = 1.0e9;
        for spread in [0.5, 1.0 / 3.0] {
            let c = CombatConfig { wreck_spread: spread, ..CombatConfig::default() };
            assert_eq!(crate::combat::wreck_point_kj(s, 0.0, &c), s, "the lowest draw is wrecked at its structure");
            for u in [1e-9, 1e-6, 3e-5] {
                let at = crate::combat::wreck_point_kj(s, u, &c);
                assert!(at.is_finite() && at >= s, "spread {spread}: a low draw at u = {u} is a wreck point, {at}");
            }
            let mut last = s;
            for i in 1..1000 {
                let u = i as f64 / 1000.0;
                let at = crate::combat::wreck_point_kj(s, u, &c);
                assert!(at > last, "spread {spread}: the wreck point rises with the draw, at u = {u}");
                last = at;
                // The odds of a wreck point at or below `at` are `u` itself.
                let over = (at - s) / s / c.wreck_scale;
                let odds = 1.0 - crate::transcendental::exp(-crate::transcendental::pow(over, 1.0 / spread));
                assert!((odds - u).abs() < 2e-4, "spread {spread}: u = {u} maps to odds {odds}");
            }
        }
    }

    /// **Denial off reproduces the galaxy bit-for-bit** (T-112).
    ///
    /// Same property and same reason as `combat_off_is_bit_identical`: the card
    /// is measured to be *harmful to its own player*, so it must be
    /// unreachable by default or every number in the tree moves.
    #[test]
    fn picketing_off_is_bit_identical() {
        let mk = || Simulation::with_baseline(test_galaxy(3, 2024), paired_cfg(2024));
        let mut a = mk();
        let mut b = mk();
        let ra = a.run();
        let rb = b.run();
        paired_mechanism_fired(&ra);
        assert!(!Doctrine::default().picket_after_founding, "the card must ship unplayed");
        assert_eq!(ra.events_processed, rb.events_processed);
        assert!(a.picket.is_empty(), "nobody played the card and {} worlds are held", a.picket.len());
    }

    /// **A colony founded by a departing picket is never a multiplicative
    /// zero** (T-112, R-WAR6).
    ///
    /// The defect this pins is the one that cost 57% of the card-player's
    /// colonies: `employment_rate` returns exactly `0.0` for a stock of zero
    /// and `fabrication_rate` is `slips × berth_rate`, so a colony founded at
    /// infra 0 can never mine, never build and never recover. The hull walking
    /// away is a price; zero is an absorbing state.
    /// **The six-slot reduction carries held ground and never names a world
    /// twice** (T-113).
    ///
    /// The three-slot reduction it replaced was exact for a consumer reading
    /// the argmax of a *class*; `assign_role`'s colonizer arm reads the argmax
    /// of a **subset** of a class, and the maximum of a set does not carry the
    /// maxima of its subsets. With three slots a held world reached the policy
    /// only when it already won its class outright, so the preference was a
    /// no-op by construction — which is how it measured
    /// (`examples/denial_census`: the arm reproduced the arm without it to
    /// every printed digit).
    #[test]
    fn the_candidate_reduction_carries_held_ground_without_duplicating_it() {
        let c = |id: u32, score: f64, class: PlanetClass, held: bool| Candidate {
            view: PlanetView {
                id: PlanetId(id),
                position: Vec3::ZERO,
                habitability: Band::new(1.0),
                biosphere: Band::new(1.0),
                mineral_bands: [1.0; 3],
                owner: None,
                pop_level: BandTier::I,
                centrality: 1.0,
            },
            ranked: Ranked { id: PlanetId(id), score, class },
            settlers_by_hull: [Kilotons::ZERO; 2],
            mining_crew: 1,
            held_by_me: held,
            claim_inbound: false,
        };
        let winner = c(1, 9.0, PlanetClass::Colony, false);
        let held = c(2, 4.0, PlanetClass::Colony, true);

        // A held world that is *not* its class winner survives the reduction —
        // this is the whole point, and the three-slot form dropped it.
        let mut slots: [Option<Candidate>; 6] = [None; 6];
        slots[1] = Some(winner);
        slots[4] = Some(held);
        let out = flatten_candidate_slots(&slots);
        assert_eq!(out.len(), 2, "both the class winner and the held winner must reach the policy");
        assert!(out.iter().any(|x| x.ranked.id == held.ranked.id && x.held_by_me));

        // When the held world *is* the class winner there is one world, and the
        // list must say so once.
        let both = c(3, 9.0, PlanetClass::Colony, true);
        let mut same: [Option<Candidate>; 6] = [None; 6];
        same[1] = Some(both);
        same[4] = Some(both);
        let out = flatten_candidate_slots(&same);
        assert_eq!(out.len(), 1, "a world that wins its class and is held is still one world");

        // And an empty held subset reproduces the old three-slot list exactly.
        let mut plain: [Option<Candidate>; 6] = [None; 6];
        plain[1] = Some(winner);
        let out = flatten_candidate_slots(&plain);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].ranked.id, winner.ranked.id);
    }

    #[test]
    fn a_picketed_founding_still_leaves_a_workable_colony() {
        let cfg = SimConfig::new(1);
        let floor = infra_price_at_band(0, &cfg);
        assert!(floor > Price::ZERO, "the floor whole Band must be a real quantity, got {floor:?}");
        // The thing that would break: an employment rate of exactly zero.
        let works = cards::Works::default();
        let rate = employment_rate(floor, &works, cards::Employment::Fabrication, cfg.fab_cap, works_knee(&cfg));
        assert!(rate > 0.0, "a colony at the floor whole Band must still fabricate, got {rate}");
        let dead = employment_rate(Price::ZERO, &works, cards::Employment::Fabrication, cfg.fab_cap, works_knee(&cfg));
        assert_eq!(dead, 0.0, "zero must still be the absorbing state this floor exists to avoid");
    }

    /// **Mass is conserved** (design law #11, T-118).
    ///
    /// The engine's most load-bearing invariant, asserted in prose until now.
    /// `mass_ledger` weighs every store; with the one legitimate *source*
    /// switched off — biosphere regrowth, the only renewable stock — the total
    /// must not move at all.
    ///
    /// Broken out per store on failure, because "mass changed" says nothing
    /// about which transfer lost an end, and every conservation defect this
    /// project has found was exactly that: settlers written into a hold with
    /// nothing debited (R-O74), a hull massing 30x more as hull than as cargo
    /// (R-O57), a `max` standing where a sum belonged (T-117).
    #[test]
    fn mass_is_conserved_with_regrowth_off() {
        // Several seats and seeds, because every leak this found was on a path
        // that only some runs walk: the first was in scrapping, which needs a
        // scout to exhaust; the second in founding, which needs a colony.
        for (seats, seed) in [(2usize, 4u64), (3, 11), (3, 7), (6, 2)] {
            let mut cfg = test_cfg(seed);
            cfg.horizon_years = 200.0;
            cfg.biosphere_regen_rate = 0.0;
            let mut sim = Simulation::with_baseline(test_galaxy(seats, seed), cfg);
            let before = sim.mass_ledger();
            assert!(before.total() > 0.0, "the bed must hold some mass for this to say anything");
            sim.run();
            let after = sim.mass_ledger();
            let d = before.delta(&after);
            // The mechanism has to have fired, or this passes vacuously on a
            // simulation that did nothing (`AGENTS.md` §2's trim guard).
            assert!(d.hulls.abs() > 0.0, "{seats} seats / seed {seed}: no hull was ever built or retired");
            let drift = (after.total() - before.total()).abs() / before.total();
            assert!(
                drift < 1e-9,
                "{seats} seats / seed {seed}: mass is not conserved: {:.6} -> {:.6} ({:+.6} absolute)\n  {d:#?}",
                before.total(),
                after.total(),
                after.total() - before.total()
            );
        }
    }

    /// **Mass is conserved through both side runs** (T-134 stage 2): a miner's
    /// delivery and return, and a colony ship's pickup, delivery home and
    /// embarkation. Neither runs before the first barrier, so this bed runs
    /// past it, and it fails if either never fired.
    #[test]
    fn mass_is_conserved_through_side_runs() {
        let mut cfg = test_cfg(11);
        cfg.horizon_years = SIDE_RUN_HORIZON;
        cfg.biosphere_regen_rate = 0.0;
        let mut sim = Simulation::with_baseline(test_galaxy(3, 11), cfg);
        let before = sim.mass_ledger();
        sim.run();
        assert!(sim.side_runs_made() > 0, "no miner ran freight");
        assert!(sim.embark_runs_made() > 0, "no colony ship ran freight before embarking");
        let after = sim.mass_ledger();
        let drift = (after.total() - before.total()).abs() / before.total();
        assert!(drift < 1e-9, "mass is not conserved: {:#?}", before.delta(&after));
    }

    /// **Pricing freight at zero turns both side runs off** (T-134 stage 2) —
    /// the Doctrine write a card makes, read through the one resolver.
    #[test]
    fn a_zero_freight_price_turns_every_side_run_off() {
        let mut cfg = test_cfg(11);
        cfg.horizon_years = SIDE_RUN_HORIZON;
        let d = Doctrine {
            duty_price: crate::autopilot::DutyPrices { freight: 0.0, ..Default::default() },
            ..Doctrine::default()
        };
        let autopilots: Vec<Box<dyn Autopilot>> =
            (0..3).map(|_| Box::new(BaselineAutopilot::new(d)) as Box<dyn Autopilot>).collect();
        let mut sim = Simulation::new(test_galaxy(3, 11), cfg, autopilots);
        sim.run();
        assert_eq!((sim.side_runs_made(), sim.embark_runs_made()), (0, 0));
    }

    /// **Mass is conserved when a colonizer keeps its hull** (T-118, T-119).
    ///
    /// The paths the default galaxy never walks are the ones that move mass
    /// most violently. This one is the colonizer that flies on to picket
    /// rather than becoming the colony's stock, with the top-up to the floor whole Band
    /// billed to the founding center (R-IND22), so nothing is exempt. Hulls
    /// wrecked by fire, with the settlers aboard, are
    /// `mass_is_conserved_through_the_blockade`'s.
    #[test]
    fn mass_is_conserved_under_the_warfare_card() {
        let mut cfg = test_cfg(5);
        cfg.horizon_years = 200.0;
        cfg.biosphere_regen_rate = 0.0;
        let galaxy = test_galaxy(3, 5);
        let autopilots: Vec<Box<dyn Autopilot>> = (0..3)
            .map(|i| {
                let d = Doctrine { engage_neutrals: i == 0, picket_after_founding: i == 0, ..Doctrine::default() };
                Box::new(BaselineAutopilot::new(d)) as Box<dyn Autopilot>
            })
            .collect();
        let mut sim = Simulation::new(galaxy, cfg, autopilots);
        let before = sim.mass_ledger();
        sim.run();
        let after = sim.mass_ledger();
        let d = before.delta(&after);
        // **Non-vacuity.** Every assertion below holds trivially on a run where
        // the card never fired, and this bed is small — so the paths that move
        // mass violently have to be shown to have happened.
        assert!(
            !sim.picket.is_empty() || d.slag > 0.0,
            "the card never fielded a picket and nothing was ever wrecked, so this proves nothing"
        );
        let drift = (after.total() - before.total()).abs() / before.total();
        assert!(
            drift < 1e-9,
            "mass is not conserved under the card: {:.6} -> {:.6} ({:+.6} absolute)\n  {d:#?}",
            before.total(),
            after.total(),
            after.total() - before.total()
        );
    }

    /// **A whole Band bought from between whole Bands erects exactly what it bills**
    /// (T-124, design law #11).
    ///
    /// `founding_infra` is a hull's cost, so a colony's stock starts wherever
    /// that lands on the ladder. The purchase sets the stock to the next whole Band;
    /// the bill used to be the width of the whole Band the stock *rounds* to, so a
    /// stock above its whole Band lost the difference and one below it gained it.
    /// Found by the blockade's conservation test at 250 yr, on a run with no
    /// card played. Both directions are asserted.
    #[test]
    fn an_off_band_upgrade_erects_what_it_bills() {
        let cfg = test_cfg(5);
        for offset in [0.1113, -0.3] {
            let mut sim = Simulation::with_baseline(test_galaxy(2, 5), cfg);
            let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
            let home_pos = *sim.world.position.get(home).unwrap();
            let whole_band = Band::new(1.0 + offset);
            let stock = Price::at_band_from(whole_band, cost_anchor(&sim.config));
            sim.world.factors.get_mut(home).unwrap().infra = stock;
            let bank = sim.held_at_mut(home).unwrap();
            bank.cyan += 50.0;
            bank.magenta += 50.0;
            bank.yellow += 50.0;
            let before = sim.mass_ledger();
            let paid = sim.apply_build_with(0, home, home_pos, BuildOrder::UpgradeInfrastructure, &[]);
            assert!(paid.is_some(), "offset {offset}: the upgrade must land for this to say anything");
            let after = sim.mass_ledger();
            let drift = after.total() - before.total();
            assert!(drift.abs() < 1e-9 * before.total(), "offset {offset}: the upgrade moved {drift:+e} kt");
        }
    }

    /// **Mass is conserved through the card's fire, over a whole run** (T-123,
    /// T-133). The constructed tests pin one wreck each; this one lets the
    /// armed seat find its own fights and asserts it wrecked something, so the
    /// ledger is checked on the path the card actually walks.
    #[test]
    fn mass_is_conserved_through_the_blockade() {
        let mut cfg = test_cfg(5);
        // 40 years past the barrier the card is played at (T-147): 30 strikes
        // here, 2 at 200 yr and 166 at 250 yr, where the run costs 11 s.
        cfg.horizon_years = 240.0;
        cfg.biosphere_regen_rate = 0.0;
        let autopilots: Vec<Box<dyn Autopilot>> = (0..3)
            .map(|i| {
                let mut d = Doctrine::default();
                if i == 0 {
                    crate::cards::apply_doctrine_write(&mut d, crate::cards::DoctrineWrite::ArmedFrontier);
                }
                Box::new(BaselineAutopilot::new(d)) as Box<dyn Autopilot>
            })
            .collect();
        let mut sim = Simulation::new(test_galaxy(3, 5), cfg, autopilots);
        sim.set_log_filter(LogFilter::none().with(crate::log::LogCategory::Combat));
        let before = sim.mass_ledger();
        sim.run();
        let after = sim.mass_ledger();
        let strikes = sim.log().iter().filter(|r| matches!(r.event, LogEvent::HullWrecked { by: 0, .. })).count();
        // Non-vacuity (`AGENTS.md` §2's trim guard): a card that never wrecked
        // anything leaves this passing on a run that proved nothing.
        assert!(strikes > 0, "the armed seat never wrecked a hull");
        let drift = (after.total() - before.total()).abs() / before.total();
        assert!(drift < 1e-9, "mass is not conserved through {strikes} strikes: {:#?}", before.delta(&after));
    }

    /// **A hull is made of specific minerals and gives them back** (R-IND21,
    /// T-119).
    ///
    /// Cost is one scalar (R-O57), so every path that returned a hull's mass to
    /// the world used to guess an even color split — in the one dimension the
    /// mineral economy is actually constrained by (§6.19c). A hull records what
    /// the bank handed over and returns it in the same proportions.
    ///
    /// **And better material makes better salvage**: the composition is
    /// whatever bought the hull, so one built from supers or apex drops supers
    /// or apex with no further rule. Asserted here directly, because nothing
    /// spends supers on a hull yet and an emergent test would sit at zero.
    #[test]
    fn a_hull_returns_the_minerals_it_was_built_from() {
        let mut cfg = test_cfg(3);
        cfg.horizon_years = 10.0;
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), cfg);
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let hull = HullType::MediumSystems;
        let price = hull_cost(hull, &sim.config);

        // A lopsided hull: two parts Cyan to one part Yellow, no Magenta.
        let lopsided = sim.world.spawn();
        sim.world.hull_type.insert(lopsided, hull);
        let paid = Minerals { cyan: 2.0, yellow: 1.0, ..Minerals::default() };
        sim.stamp_composition(lopsided, hull, &paid);
        let back = sim.composition_of(lopsided, price);
        assert!((back.basic_total() - price).kilotons().abs() < 1e-12, "it gives back exactly its cost");
        assert_eq!(back.magenta, 0.0, "it was not built from Magenta and does not invent any");
        assert!((back.cyan - 2.0 * back.yellow).abs() < 1e-12, "and the two-to-one ratio survives");

        // Half of it recovers half of each, which is what scrapping reads.
        let half = sim.composition_of(lopsided, price * 0.5);
        assert!((half.cyan - back.cyan * 0.5).abs() < 1e-12);
        assert!((half.yellow - back.yellow * 0.5).abs() < 1e-12);

        // **Better material, better loot.** A hull bought with supers and apex
        // returns them; nothing else in the engine has to know.
        let rich = sim.world.spawn();
        sim.world.hull_type.insert(rich, hull);
        sim.stamp_composition(rich, hull, &Minerals { red: 1.0, apex: 1.0, ..Minerals::default() });
        let loot = sim.composition_of(rich, price);
        assert!(loot.red > 0.0 && loot.apex > 0.0, "a super/apex hull drops supers and apex, got {loot:?}");
        assert_eq!(loot.basic_total(), Price::ZERO, "and no basics it was never made of");
        assert!((loot.red + loot.apex - price.kilotons()).abs() < 1e-12, "still exactly its cost");

        // A hull nobody paid for falls back to an even split, and says so.
        let free = sim.world.spawn();
        sim.world.hull_type.insert(free, hull);
        let split = sim.composition_of(free, price);
        assert!((split.cyan - split.magenta).abs() < 1e-12 && (split.magenta - split.yellow).abs() < 1e-12);
        let _ = home;
    }

    /// **A picket guesses, and a feint makes it guess wrong** (R-WAR10, T-120).
    ///
    /// The picket is handed a *bearing*, not a destination. Two worlds on the
    /// same bearing are indistinguishable at range, so it backs the nearer one
    /// — and a colony ship aimed at the far one has spent nothing to put a
    /// picket in the wrong place.
    ///
    /// That is the whole deception channel, and it exists because the inference
    /// is real: an engine that told the picket where the ship was going could
    /// not be feinted, whatever else it modeled.
    #[test]
    fn a_picket_backs_the_near_world_on_a_bearing_and_can_be_feinted() {
        let (sim, picket, decoy, _) = feint_fixture();
        assert_eq!(
            sim.world.voyage.get(picket).map(|v| v.target),
            Some(decoy),
            "it backs the *near* world on the bearing — which is the wrong one, and is the point"
        );
    }

    /// Two unclaimed worlds on one bearing out of seat 1's home — a decoy near,
    /// the prize far — a seat-0 picket standing beside the decoy, and seat 1's
    /// colonizer launched at the prize. Returns `(sim, picket, decoy, prize)`
    /// after the launch, so the picket has already chosen.
    fn feint_fixture() -> (Simulation, Entity, Entity, Entity) {
        let mut cfg = test_cfg(606);
        cfg.horizon_years = 5.0;
        let mut sim = Simulation::with_baseline(test_galaxy(2, 606), cfg);
        {
            let d = sim.world.doctrine.get_mut(sim.player_entity[0]).unwrap();
            d.picket_intercepts = true;
        }
        let home1 = sim.world.player_info.get(sim.player_entity[1]).unwrap().home;
        let home1_pos = *sim.world.position.get(home1).unwrap();

        // Constructed, because a bed this size will not offer a collinear pair
        // (§8.9.5's geometry note).
        let free: Vec<Entity> = sim
            .planet_entity
            .iter()
            .copied()
            .filter(|&e| !sim.world.owner.contains(e) && sim.world.factors.contains(e))
            .take(3)
            .collect();
        assert!(free.len() >= 3, "need a decoy, a prize and somewhere to stand");
        let (decoy, prize, station) = (free[0], free[1], free[2]);
        let out = Vec3::new(1.0, 0.0, 0.0);
        sim.world.position.insert(decoy, home1_pos.add(out.scale(20.0)));
        sim.world.position.insert(prize, home1_pos.add(out.scale(40.0)));
        // Beside the decoy, so it can reach either in time.
        sim.world.position.insert(station, home1_pos.add(out.scale(20.5)));

        // The picket rides the Limited Contact hull since T-121.
        let picket = sim.world.spawn();
        sim.world.owner.insert(picket, PlayerId(0));
        sim.world.role.insert(picket, Role::Picket);
        sim.world.hull_type.insert(picket, HullType::LimitedContactVehicle);
        sim.picket.insert(station.0, (0, vec![picket], sim.clock));
        sim.picket_count[0] += 1;
        {
            let k = sim.world.knowledge.get_mut(sim.player_entity[0]).unwrap();
            for e in [decoy, prize] {
                k.scanned.insert(*sim.world.planet_id.get(e).unwrap());
            }
        }

        // Same bearing as the decoy, so a guessing picket cannot tell them apart.
        sim.spawn_courier(1, Role::Colonizer, BuiltHull::unpaid(HullType::MediumSystems), home1, prize, 0.0);
        assert!(!sim.picket.contains_key(&station.0), "the picket should have broken for the bearing");
        (sim, picket, decoy, prize)
    }

    /// **A picket whose world gets colonized goes back to the frontier**
    /// (T-115). Its product is a colony somebody does not found, and this world
    /// now has one — so a hull left parked there is a hull doing nothing, and
    /// worse, one `picket_reserve` keeps counting against the replacements it
    /// should be buying.
    #[test]
    fn a_picket_leaves_a_world_that_has_been_colonized() {
        let mut cfg = test_cfg(77);
        cfg.horizon_years = 50.0;
        let mut sim = Simulation::with_baseline(test_galaxy(2, 77), cfg);
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let home_pos = *sim.world.position.get(home).unwrap();
        let target = *sim
            .planet_entity
            .iter()
            .filter(|&&e| !sim.world.owner.contains(e) && sim.world.factors.contains(e))
            .min_by(|&&a, &&b| {
                let d = |e| sim.world.position.get(e).unwrap().distance(home_pos);
                d(a).partial_cmp(&d(b)).unwrap().then(a.0.cmp(&b.0))
            })
            .expect("an unclaimed world");

        // Seat 0 holds it, and seat 0 then settles it — the held-ground
        // preference T-113 added is exactly what produces this situation.
        let picket = sim.world.spawn();
        sim.world.owner.insert(picket, PlayerId(0));
        sim.world.role.insert(picket, Role::Picket);
        sim.world.hull_type.insert(picket, HullType::LimitedOffensive);
        sim.picket.insert(target.0, (0, vec![picket], sim.clock));
        sim.picket_count[0] += 1;

        // Somewhere for it to go. `dispatch_picket` re-aims within this seat's
        // own scanned set — the fleet-bounded collection §4 allows — so without
        // a second known world the honest outcome is Reserve and the test would
        // be asserting on an empty frontier rather than on the re-aim.
        let elsewhere: Vec<PlanetId> = sim
            .planet_entity
            .iter()
            .filter(|&&e| e != target && !sim.world.owner.contains(e) && sim.world.factors.contains(e))
            .take(4)
            .map(|&e| *sim.world.planet_id.get(e).unwrap())
            .collect();
        assert!(!elsewhere.is_empty(), "the bed needs at least one other unclaimed world");
        {
            let k = sim.world.knowledge.get_mut(sim.player_entity[0]).unwrap();
            for pid in &elsewhere {
                k.scanned.insert(*pid);
            }
        }

        sim.spawn_courier(0, Role::Colonizer, BuiltHull::unpaid(HullType::MediumSystems), home, target, 0.0);
        sim.run();

        assert!(sim.world.owner.contains(target), "the colony should have been founded");
        assert!(!sim.picket.contains_key(&target.0), "nothing is left to deny on a world that is now a colony");
        // The count is the posts the seat holds now — the re-aimed picket may
        // already stand at its new one — and the colony is not among them.
        let held: usize = sim.picket.values().filter(|(seat, _, _)| *seat == 0).map(|(_, v, _)| v.len()).sum();
        assert_eq!(sim.picket_count[0] as usize, held, "and the empire must stop counting it as ground held");
        // The hull is re-tasked, not parked and not destroyed.
        assert_eq!(sim.world.role.get(picket).copied(), Some(Role::Picket), "it is still a picket");
        assert_ne!(
            sim.world.voyage.get(picket).map(|v| v.target),
            Some(target),
            "aimed somewhere new, not at the world it just left"
        );
    }

    /// **The colonization leg is flown laden** (R-WAR9 resolved, standing-layer
    /// item 5 / R-O32).
    ///
    /// `spawn_courier` used to read `civilian_accel_g · G` **before** the hold
    /// was loaded and never re-read it, so the leg flew at the empty-hull rate
    /// while every `laden_accel` call site in the engine was freight — even
    /// though `AGENTS.md` §7 records R-O32 as having closed exactly that
    /// (*"it was massless, so a laden colony ship flew like an empty hull"*).
    ///
    /// It was found by needing the number for something else: an interceptor's
    /// whole window is the colony ship's travel time minus light's, which is
    /// **1.92 years** for an empty hull and **~8.1** for a laden one
    /// (`Hyades_warfare_tree.md` §8.9.5). Four times the window, and it is the
    /// difference between a mechanic that fires on a tenth of the field and one
    /// that fires on half of it.
    ///
    /// Asserted as the identity rather than against a golden acceleration, so
    /// it survives any retune of the drive ladder.
    #[test]
    fn the_colonization_leg_is_flown_at_the_rate_its_own_load_implies() {
        let mut cfg = test_cfg(31);
        cfg.horizon_years = 5.0;
        let mut sim = Simulation::with_baseline(test_galaxy(2, 31), cfg);
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let home_pos = *sim.world.position.get(home).unwrap();
        let target = *sim
            .planet_entity
            .iter()
            .filter(|&&e| !sim.world.owner.contains(e) && sim.world.factors.contains(e))
            .min_by(|&&a, &&b| {
                let d = |e| sim.world.position.get(e).unwrap().distance(home_pos);
                d(a).partial_cmp(&d(b)).unwrap().then(a.0.cmp(&b.0))
            })
            .expect("an unclaimed world");
        let ship = Entity(sim.world.next);
        sim.spawn_courier(0, Role::Colonizer, BuiltHull::unpaid(HullType::MediumSystems), home, target, 0.0);

        // It is carrying something — otherwise this test says nothing.
        let pop = sim.world.pop_cargo.get(ship).copied().unwrap_or(Kilotons::ZERO);
        assert!(pop > Kilotons::ZERO, "the hull must actually be laden for the comparison to bite");

        let flown = sim.world.motion.get(ship).expect("under way").accel;
        let empty = G * sim.thrust_to_mass(HullType::MediumSystems, Kilotons::ZERO);
        let laden = sim.laden_accel(ship);
        assert!(laden < empty, "a laden hull is the slower one, or there is nothing to check");
        assert_eq!(flown, laden, "R-O32: the leg flies at the rate its own load implies");
        assert_ne!(flown, empty, "R-WAR9: and not at the empty-hull rate it used to");
    }

    /// **A picket leaves station to head off a colony ship it can beat there**
    /// (T-115). The race is run under light-lag and is allowed to be lost: the
    /// launch is seen at `depart + distance(origin, station)`, the flight takes
    /// what it takes, and the interception is attempted only when the sum lands
    /// before the colony ship does.
    ///
    /// Placed directly rather than waited for, for the reason §8.6 gives about
    /// the diversion test: on the standard bed the contested-frontier event is
    /// a one-in-a-hundred occurrence, so an emergent test would sit at zero.
    #[test]
    fn a_picket_intercepts_a_colony_ship_it_can_beat_there() {
        let mut cfg = test_cfg(909);
        cfg.horizon_years = 10.0;
        let mut sim = Simulation::with_baseline(test_galaxy(2, 909), cfg);
        {
            let d = sim.world.doctrine.get_mut(sim.player_entity[0]).unwrap();
            d.picket_intercepts = true;
        }
        assert!(!Doctrine::default().picket_intercepts, "the write must ship unplayed");

        let home1 = sim.world.player_info.get(sim.player_entity[1]).unwrap().home;

        // **The geometry is constructed rather than searched for**, and that is
        // a statement about this 200-planet bed and not about the mechanic
        // (`examples/intercept_probe`). A laden colony ship's flight-time
        // overhead over light **saturates at ≈8.14 years**, in which an empty
        // LOU covers **6.29 ly** — against a median nearest-neighbor spacing of
        // **6.16 ly** on the shipped field, so about half of it is
        // interceptable. The unit bed is a twentieth of that field and its
        // spacing is correspondingly wider, so placing the station keeps this
        // test about the criterion, the departure delay and the argmin, and
        // leaves how often the real field offers such a pair to the census.
        // Each party at its own Design's rate: an empty Limited Offensive picket
        // and a laden Medium colony ship.
        let picket_accel = G * sim.thrust_to_mass(HullType::LimitedOffensive, Kilotons::ZERO);
        let colony_accel = sim.colony_ship_accel(HullType::MediumSystems);
        let free: Vec<Entity> = sim
            .planet_entity
            .iter()
            .copied()
            .filter(|&e| !sim.world.owner.contains(e) && sim.world.factors.contains(e))
            .collect();
        assert!(free.len() >= 2, "the bed needs two unclaimed worlds");
        let home1_pos = *sim.world.position.get(home1).unwrap();
        let contested = *free
            .iter()
            .max_by(|&&a, &&b| {
                let d = |e| sim.world.position.get(e).unwrap().distance(home1_pos);
                d(a).partial_cmp(&d(b)).unwrap().then(a.0.cmp(&b.0))
            })
            .unwrap();
        let station = *free.iter().find(|&&e| e != contested).unwrap();
        let contested_pos = *sim.world.position.get(contested).unwrap();
        let out = contested_pos.sub(home1_pos).normalized();
        // **Between the launcher and the prize, not behind it.** A station 0.5 ly
        // *beyond* the contested world pays 0.5 ly of extra light to hear the
        // launch and loses the race by 0.05 yr; the same 0.5 ly on the near
        // side wins it by about a year. Forward deployment is the whole
        // geometry of interception, and the sign of one term is what says so.
        sim.world.position.insert(station, contested_pos.sub(out.scale(0.5)));
        let picket = sim.world.spawn();
        sim.world.owner.insert(picket, PlayerId(0));
        sim.world.role.insert(picket, Role::Picket);
        sim.world.hull_type.insert(picket, HullType::LimitedOffensive);
        sim.picket.insert(station.0, (0, vec![picket], sim.clock));
        sim.picket_count[0] += 1;

        // Diagnostic in the message, so a failure says which term missed.
        let sp = *sim.world.position.get(station).unwrap();
        let t_see = home1_pos.distance(sp);
        let t_reach = t_see + math::ship_travel_years(sp.distance(contested_pos), picket_accel);
        let colony_reach = math::ship_travel_years(home1_pos.distance(contested_pos), colony_accel);
        assert!(t_reach < colony_reach, "constructed race must be winnable: {t_reach:.3} vs {colony_reach:.3}");

        // **The picket can only guess at worlds it has surveyed** (R-WAR10).
        // It is not told the destination any more — it reads a bearing and
        // backs a world of its own that lies along it — so seat 0 has to know
        // this world exists. Without this the test asserts the *absence* of an
        // interception, which is a different claim.
        {
            let pid = *sim.world.planet_id.get(contested).unwrap();
            sim.world.knowledge.get_mut(sim.player_entity[0]).unwrap().scanned.insert(pid);
        }

        let ship = Entity(sim.world.next);
        sim.spawn_courier(1, Role::Colonizer, BuiltHull::unpaid(HullType::MediumSystems), home1, contested, 0.0);

        assert!(
            !sim.picket.contains_key(&station.0),
            "it should have left the world nobody was racing for: reach {t_reach:.3} vs {colony_reach:.3}"
        );
        assert_eq!(sim.picket_count[0], 0, "and come off the books while it is in flight");
        assert_eq!(
            sim.world.voyage.get(picket).map(|v| v.target),
            Some(contested),
            "aimed at the world the colony ship is going to"
        );
        let m = sim.world.motion.get(picket).expect("it is under way");
        assert!(m.depart > sim.clock, "it cannot leave before the light gets there: {} vs {}", m.depart, sim.clock);
        let colony_arrival = sim.world.motion.get(ship).unwrap().arrive;
        assert!(m.arrive < colony_arrival, "and it only goes if it wins: {} vs {colony_arrival}", m.arrive);
    }

    /// **A seat that starts to blockade recalls what light has already
    /// delivered, and nothing more** (T-125, design law #15). A launch whose
    /// light has reached the capital is recorded at once; one still in transit
    /// is scheduled to arrive when it would.
    #[test]
    fn a_new_blockader_recalls_only_launches_whose_light_has_arrived() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 909), test_cfg(909));
        let home0 = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let home1 = sim.world.player_info.get(sim.player_entity[1]).unwrap().home;
        let lag = sim.world.position.get(home1).unwrap().distance(*sim.world.position.get(home0).unwrap());
        assert!(lag > 1.0, "the bed needs the capitals apart");
        // Seat 1 launched twice from its homeworld: long ago, and just now.
        sim.launch_history.push((sim.clock - lag - 1.0, home1.0, 1));
        sim.launch_history.push((sim.clock, home1.0, 1));
        // And seat 0's own launch, which it does not record against itself.
        sim.launch_history.push((sim.clock - lag - 1.0, home0.0, 0));
        sim.recall_seen_launches(0);
        assert_eq!(sim.launches_seen[0].get(&home1.0), Some(&1), "only the launch whose light has arrived");
        assert!(!sim.launches_seen[0].contains_key(&home0.0), "a seat does not blockade itself");
        // The second arrives when its light does.
        sim.config.horizon_years = sim.clock + lag + 1.0;
        while sim.step() {
            if sim.launches_seen[0].get(&home1.0) == Some(&2) {
                break;
            }
        }
        assert_eq!(sim.launches_seen[0].get(&home1.0), Some(&2), "the in-transit launch lands");
        assert!(sim.clock >= lag - 1e-9, "and not before its light could: {} < {lag}", sim.clock);
    }

    /// **Pickets stack like a mining crew** (T-125, author's specification).
    /// Two of one seat's hulls arriving at one world both stand on it and both
    /// count against the reserve; a rival's hull cannot share ground another
    /// seat holds; and taking one hull off leaves the world held.
    #[test]
    fn pickets_stack_on_held_ground_like_a_crew() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 909), test_cfg(909));
        let world = *sim
            .planet_entity
            .iter()
            .find(|&&e| !sim.world.owner.contains(e) && sim.world.factors.contains(e))
            .expect("the bed needs an unclaimed world");
        let home0 = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let from = *sim.world.position.get(home0).unwrap();
        let hull = |sim: &mut Simulation, seat: u32| {
            let e = sim.world.spawn();
            sim.world.owner.insert(e, PlayerId(seat));
            sim.world.hull_type.insert(e, HullType::LimitedContactVehicle);
            sim.launch_picket(e, from, world, 0.0);
            e
        };
        let (a, b, rival) = (hull(&mut sim, 0), hull(&mut sim, 0), hull(&mut sim, 1));
        sim.sys_picket_arrive(a);
        sim.sys_picket_arrive(b);
        sim.sys_picket_arrive(rival);
        assert_eq!(sim.picket.get(&world.0).map(|(s, v, _)| (*s, v.clone())), Some((0, vec![a, b])), "a stack of two");
        assert_eq!(sim.picket_count[0], 2, "both count against the reserve");
        assert_eq!(sim.picket_count[1], 0, "a rival cannot stand on held ground");
        assert_eq!(sim.world.role.get(rival).copied(), Some(Role::Reserve), "it stands down instead");
        assert_eq!(sim.detach_picket(world, b), Some(0));
        assert!(sim.picket.contains_key(&world.0), "one hull still holds it");
        assert_eq!(sim.picket_count[0], 1);
    }

    /// **A blockade at a rival's port wrecks the colony ship leaving it, and
    /// the people and cargo aboard become slag** (T-123, R-WAR16, T-133).
    ///
    /// Constructed rather than waited for, like the picket tests beside it: the
    /// assertion is about the wreck and the ledger, and how often the real
    /// field offers a blockade is `examples/card_probe`'s question. The
    /// blockader is a General Contact (Scarp) hull, whose 317 mounts deliver
    /// many structures per discharge, so the wreck check's odds round to one
    /// and the ledger half of this test does not rest on a draw.
    #[test]
    fn a_blockader_wrecks_the_colony_ship_leaving_its_port() {
        let mut cfg = test_cfg(909);
        cfg.horizon_years = 10.0;
        cfg.biosphere_regen_rate = 0.0;
        let mut sim = Simulation::with_baseline(test_galaxy(2, 909), cfg);
        sim.set_log_filter(LogFilter::none().with(crate::log::LogCategory::Combat));
        sim.world.doctrine.get_mut(sim.player_entity[0]).unwrap().picket_blockades = true;
        assert!(!Doctrine::default().picket_blockades, "the write must ship unplayed");

        let home0 = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let home1 = sim.world.player_info.get(sim.player_entity[1]).unwrap().home;
        let port = *sim.world.position.get(home1).unwrap();
        let target = *sim
            .planet_entity
            .iter()
            .find(|&&e| !sim.world.owner.contains(e) && sim.world.factors.contains(e))
            .expect("the bed needs an unclaimed world");
        let beams = design_loadout(HullType::GeneralContactVehicle, Class::Scarp, &sim.config, &sim.combat);
        assert!(beams.is_armed(), "the Warfare card's General Contact Design mounts beams");
        let blockader = sim.world.spawn();
        sim.world.owner.insert(blockader, PlayerId(0));
        sim.world.role.insert(blockader, Role::Picket);
        sim.world.hull_type.insert(blockader, HullType::GeneralContactVehicle);
        sim.world.design_class.insert(blockader, Class::Scarp);
        sim.world.loadout.insert(blockader, beams);
        sim.world.home_center.insert(blockader, home0);
        sim.world.voyage.insert(blockader, Voyage { target: home1, heading_bias: None, hops: 0 });
        sim.park(blockader, port);
        sim.blockade.insert((home1.0, 0), vec![blockader]);
        sim.picket_count[0] += 1;

        let pop_before = *sim.world.population.get(home1).unwrap();
        let before = sim.mass_ledger();
        let ship = Entity(sim.world.next);
        sim.spawn_courier(1, Role::Colonizer, BuiltHull::unpaid(HullType::MediumSystems), home1, target, 0.0);
        assert!(*sim.world.population.get(home1).unwrap() < pop_before, "settlers must have boarded");
        while sim.world.role.get(ship).copied() != Some(Role::Scrapped) && sim.clock < 1.0 && sim.step() {}
        let after = sim.mass_ledger();

        assert_eq!(sim.world.role.get(ship).copied(), Some(Role::Scrapped), "the colony ship is wrecked leaving");
        let wreck = sim.log().iter().find_map(|r| match r.event {
            LogEvent::HullWrecked { vehicle, by, .. } if vehicle == ship => Some((r.time, by)),
            _ => None,
        });
        let (when, by) = wreck.expect("and the wreck is logged");
        assert_eq!(by, 0, "by the blockading seat");
        let arrive = sim.world.motion.get(ship).map_or(f64::INFINITY, |m| m.arrive);
        assert!(when < arrive, "before it could found");
        assert_eq!(sim.world.owner.get(target), None, "and nobody founds its world");
        assert_eq!(sim.blockade.get(&(home1.0, 0)), Some(&vec![blockader]), "the armed blockade holds");
        // **The wreck keeps its course** (the author's ruling): it was wrecked
        // leaving, within fire distance of the port, and coasts on at the
        // velocity it had.
        let w = *sim.world.wreck.get(ship).expect("the wreck is in the galaxy");
        assert!(w.mass.kilotons() > 0.0);
        assert!(w.from.distance(port) <= beams.fire_neutral_ly * 2.0, "wrecked leaving the port: {:?}", w.from);
        let later = w.since + 1.0;
        let drift = sim.position_at(ship, later).unwrap().distance(w.from.add(w.velocity.scale(1.0)));
        assert!(drift < 1e-12, "and it coasts in a straight line");
        // An unpaid hull is the one thing created here; everything it carried
        // was debited from the port and has to reappear as slag.
        let hull = hull_dry_mass(HullType::MediumSystems, &sim.config).kilotons();
        let drift = after.total() - before.total() - hull;
        assert!(drift.abs() < 1e-9 * before.total(), "mass must be conserved through the wreck: {drift:+e}");

        // The launch was still *seen* — by seat 0 only, and not before the
        // light could reach its capital.
        let lag = port.distance(*sim.world.position.get(home0).unwrap());
        sim.config.horizon_years = lag + 1.0;
        while sim.step() {
            if sim.launches_seen[0].contains_key(&home1.0) {
                break;
            }
        }
        assert!(sim.clock >= lag - 1e-9, "seen at {} before its light arrived at {lag}", sim.clock);
        assert!(sim.launches_seen[0].contains_key(&home1.0), "the launch must be seen within {lag} yr");
        assert!(sim.launches_seen[1].is_empty(), "a seat that does not blockade watches nothing");

        // Placement reads that store: the port seen launching is the target,
        // unless this seat already stands there or has a hull on the way.
        sim.blockade.clear();
        assert_eq!(sim.blockade_target(0), Some(home1), "the port it has seen launch");
        sim.bind(0, home1.0);
        assert_eq!(sim.blockade_target(0), Some(home1), "hulls stack at a port like a mining crew (T-125)");
    }

    /// Seat 1 launches a colony ship at the unclaimed world nearest its home;
    /// returns `(sim, ship, world)` with the ship under way.
    fn colony_ship_under_way(seed: u64) -> (Simulation, Entity, Entity) {
        let mut cfg = test_cfg(seed);
        cfg.horizon_years = 400.0;
        let mut sim = Simulation::with_baseline(test_galaxy(2, seed), cfg);
        sim.set_log_filter(
            LogFilter::none().with(crate::log::LogCategory::Combat).with(crate::log::LogCategory::Vehicles),
        );
        let home1 = sim.world.player_info.get(sim.player_entity[1]).unwrap().home;
        let home1_pos = *sim.world.position.get(home1).unwrap();
        let world = *sim
            .planet_entity
            .iter()
            .filter(|&&e| !sim.world.owner.contains(e) && sim.world.factors.contains(e))
            .min_by(|&&a, &&b| {
                let d = |e| sim.world.position.get(e).unwrap().distance(home1_pos);
                d(a).total_cmp(&d(b)).then(a.0.cmp(&b.0))
            })
            .expect("an unclaimed world");
        // Seat 1 knows the field, so a ship that turns away has somewhere to go.
        let known: Vec<PlanetId> = sim.planet_entity.iter().map(|&e| *sim.world.planet_id.get(e).unwrap()).collect();
        let k = sim.world.knowledge.get_mut(sim.player_entity[1]).unwrap();
        for pid in known {
            k.scanned.insert(pid);
        }
        let ship = Entity(sim.world.next);
        sim.spawn_courier(1, Role::Colonizer, BuiltHull::unpaid(HullType::MediumSystems), home1, world, 0.0);
        (sim, ship, world)
    }

    /// A seat-0 picket takes station on `world` now, carrying `loadout`.
    fn picket_on(sim: &mut Simulation, world: Entity, loadout: crate::combat::Loadout) -> Entity {
        let picket = sim.world.spawn();
        sim.world.owner.insert(picket, PlayerId(0));
        sim.world.role.insert(picket, Role::Picket);
        sim.world.hull_type.insert(picket, HullType::LimitedContactVehicle);
        sim.world.design_class.insert(picket, Class::Cairn);
        sim.world.loadout.insert(picket, loadout);
        let home0 = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        sim.world.home_center.insert(picket, home0);
        sim.world.voyage.insert(picket, Voyage { target: world, heading_bias: None, hops: 0 });
        let at = *sim.world.position.get(world).unwrap();
        sim.park(picket, at);
        sim.picket.insert(world.0, (0, vec![picket], sim.clock));
        sim.picket_count[0] += 1;
        picket
    }

    fn course_changes(sim: &Simulation, ship: Entity) -> Vec<crate::log::CourseReason> {
        sim.log()
            .iter()
            .filter_map(|r| match r.event {
                LogEvent::CourseChanged { vehicle, reason, .. } if vehicle == ship => Some(reason),
                _ => None,
            })
            .collect()
    }

    /// **The news of an armed picket turns a colony ship away before a shot;
    /// an unarmed picket is not a veto** (T-112, T-115, T-133, belief event A).
    ///
    /// The picket takes station as the ship leaves, so the light of it reaches
    /// the ship long before the ship reaches its fire distance: the ship seeks
    /// another world and is never fired on. With nothing mounted the picket is
    /// no threat, nothing reaches the ship, and it founds under the picket.
    #[test]
    fn an_armed_picket_turns_a_colony_ship_away_and_an_unarmed_one_does_not() {
        let (mut sim, ship, world) = colony_ship_under_way(2024);
        let arrive = sim.world.motion.get(ship).unwrap().arrive;
        let gun = design_loadout(HullType::LimitedContactVehicle, Class::Cairn, &sim.config, &sim.combat);
        picket_on(&mut sim, world, gun);
        while sim.clock < arrive + 1.0 && sim.step() {}
        let changes = course_changes(&sim, ship);
        assert_eq!(changes.first(), Some(&crate::log::CourseReason::Retarget), "it turned away: {changes:?}");
        assert_eq!(sim.world.hull_damage.get(ship), None, "on the news, before a shot");
        assert_ne!(sim.world.owner.get(world).copied(), Some(PlayerId(1)), "and did not found under the gun");

        let (mut sim, ship, world) = colony_ship_under_way(2024);
        let arrive = sim.world.motion.get(ship).unwrap().arrive;
        picket_on(&mut sim, world, crate::combat::Loadout::UNARMED);
        while sim.clock < arrive + 1.0 && sim.step() {}
        assert!(course_changes(&sim, ship).is_empty(), "an unarmed picket threatens nobody");
        assert_eq!(sim.world.owner.get(world).copied(), Some(PlayerId(1)), "the ship founds under it");
    }

    /// **A colony ship fired on is wrecked or leaves; it never founds**
    /// (T-133, warfare §8.19.5, the author's ruling). An armed picket takes the
    /// world once the ship is past turnover: the ship still hears of it and
    /// seeks another world, but past turnover it stops where it was going, so
    /// it brakes into the picket's fire. With the Cairn's gun it is wrecked;
    /// with a thousandth of its power it is hit, survives within its
    /// structure, and flies on to its new world carrying the damage.
    #[test]
    fn a_colony_ship_fired_on_at_its_world_is_wrecked_or_leaves() {
        let arrive_under = |power_fraction: f64| {
            let (mut sim, ship, world) = colony_ship_under_way(2024);
            let leg = *sim.world.motion.get(ship).unwrap();
            let mut gun = design_loadout(HullType::LimitedContactVehicle, Class::Cairn, &sim.config, &sim.combat);
            gun.beam_power_kj_per_year *= power_fraction;
            while sim.clock < leg.depart + 0.75 * (leg.arrive - leg.depart) && sim.step() {}
            picket_on(&mut sim, world, gun);
            while sim.clock < leg.arrive + 1.0 && sim.step() {}
            let hit = sim.world.hull_damage.get(ship).is_some() || sim.world.role.get(ship) == Some(&Role::Scrapped);
            assert!(hit, "power {power_fraction}: the picket must have fired on the approach");
            assert_ne!(sim.world.owner.get(world).copied(), Some(PlayerId(1)), "a ship fired on never founds");
            (sim, ship)
        };

        let (sim, ship) = arrive_under(1.0);
        assert_eq!(sim.world.role.get(ship).copied(), Some(Role::Scrapped), "the Cairn's gun wrecks it");
        let wrecked =
            sim.log().iter().any(|r| matches!(r.event, LogEvent::HullWrecked { vehicle, .. } if vehicle == ship));
        assert!(wrecked, "and the wreck is logged");

        let (sim, ship) = arrive_under(1e-3);
        assert_eq!(sim.world.role.get(ship).copied(), Some(Role::Colonizer), "a thousandth of it does not wreck it");
        let carried = sim.world.hull_damage.get(ship).copied().unwrap_or(0.0);
        let structure =
            crate::combat::hull_structure_kj(HullType::MediumSystems, Class::Unnamed, &sim.config, &sim.combat);
        assert!(carried > 0.0 && carried < structure, "it carries damage within its structure: {carried}");
        assert!(
            course_changes(&sim, ship).contains(&crate::log::CourseReason::Retarget),
            "and has sought another world"
        );
    }

    #[test]
    fn a_logged_vehicle_entity_resolves_back_to_a_position() {
        // The point of logging Entity (not just PlanetId) on vehicle events is
        // that a consumer can correlate a log line with the continuous-position
        // seam. Confirm that round trip actually works.
        let galaxy = test_galaxy(2, 5);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(5));
        sim.set_log_filter(crate::log::LogFilter::none().with(crate::log::LogCategory::Vehicles));
        sim.run();

        let spawn = sim
            .log()
            .by_category(crate::log::LogCategory::Vehicles)
            .find_map(|r| match r.event {
                crate::log::LogEvent::VehicleSpawned { vehicle, .. } => Some(vehicle),
                _ => None,
            })
            .expect("expected at least one VehicleSpawned record");
        assert!(sim.position_at(spawn, 0.0).is_some(), "logged entity should resolve to a position");
    }

    #[test]
    fn cargo_derates_acceleration() {
        // A laden vehicle accelerates more slowly than an empty one — and since
        // T-96 an empty hull's rate is **no longer size-independent.**
        //
        // ~~R-O58: thrust and dry mass both scale with area, so `a_empty` is
        // size-independent.~~ That was true while thrust *was* dry mass. Thrust
        // is now the drive a Design mounts, and drive volume scales with the
        // hold (`r³`) against a shell that scales with area (`r²`), so a bigger
        // hull is a faster one empty: **1.00 / 2.37 / 5.06 g** across
        // Limited / Medium / General. That is the ocean-liner statement the
        // ladder was missing, and it is the same `r³`-over-`r²` that gives
        // design law #3 its cost advantage, now reaching acceleration.
        let galaxy = test_galaxy(2, 1);
        let mut sim = Simulation::with_baseline(galaxy, SimConfig::new(1));

        // fabricate a throwaway entity id with no cargo component → empty
        let empty = Entity(u64::MAX); // no cargo store entry ⇒ 0 cargo
        assert!(sim.laden_accel(empty) > 0.0, "an entity with no hull still flies on the default hull");

        let mut last = 0.0;
        for hull in [HullType::LimitedSystems, HullType::MediumSystems, HullType::GeneralSystems] {
            let e = sim.world.spawn();
            sim.world.hull_type.insert(e, hull);
            let a = sim.laden_accel(e);
            assert!(a > last, "{hull:?} empty should out-accelerate the size below it: {a} vs {last}");
            last = a;
        }
        // **The small end is where the anchor is, and it is the reason the
        // change is landable**: `drive_specific_thrust` is solved so an empty
        // Limited Systems hull still flies at 1 g, so scouts and miners — which
        // fly small hulls mostly empty — are where they were.
        for (hull, want) in [(HullType::LimitedSystems, 1.0), (HullType::LimitedContactVehicle, 0.911)] {
            let e = sim.world.spawn();
            sim.world.hull_type.insert(e, hull);
            let a = sim.laden_accel(e) / G;
            assert!((a - want).abs() < 0.01, "{hull:?} empty flies at {a} g, anchor says {want}");
        }

        // an entity carrying cargo should accelerate strictly less
        let mut sim2 = Simulation::with_baseline(test_galaxy(2, 1), SimConfig::new(1));
        let bare = sim2.world.spawn();
        sim2.world.hull_type.insert(bare, HullType::MediumSystems);
        let a_empty = sim2.laden_accel(bare);
        let laden = sim2.world.spawn();
        let m = Minerals { cyan: 5.0, ..Minerals::default() };
        sim2.world.cargo.insert(laden, m);
        sim2.world.hull_type.insert(laden, HullType::MediumSystems);
        let a_laden = sim2.laden_accel(laden);
        assert!(a_laden < a_empty, "laden accel {a_laden} should be < empty {a_empty}");

        // R-O57: one mass unit, so the derate is exactly thrust/(dry+cargo) with
        // no conversion coefficient in between — the numerator is what the hull
        // mounts (T-96) and the denominator is everything it has to push.
        let dry = hull_dry_mass(HullType::MediumSystems, &sim2.config).kilotons();
        let thrust = sim2.config.drive_specific_thrust * HullType::MediumSystems.drive_mass(&sim2.config).kilotons();
        assert!((a_laden - G * thrust / (dry + 5.0)).abs() < 1e-12);

        // The same load on a bigger hull derates *less* — dry mass is in the
        // denominator, so the spread is a statement about how full the hold is.
        let big = sim2.world.spawn();
        sim2.world.cargo.insert(big, m);
        sim2.world.hull_type.insert(big, HullType::GeneralSystems);
        assert!(sim2.laden_accel(big) > a_laden);
    }

    /// **Production's objective must be able to express design law #3, and in
    /// mass it provably cannot** (R-PROD5).
    ///
    /// The law says consolidation wins under geometry alone: cost is surface
    /// area, value is volume. Since R-O57 dry mass *is* mineral cost, so
    /// fleet-years in mass is "minerals committed to hulls, integrated" — and
    /// that is **exactly indifferent** between one General hull and the fleet of
    /// Mediums its minerals would buy. This pins both halves: mass scores the
    /// comparison at 1.0 to within rounding, and volume does not.
    ///
    /// The mass half is the one that matters. It is not a property anybody would
    /// think to check, and without it a future change back to mass would lose
    /// law #3 silently — which is exactly how the law came to be false in the
    /// engine the first time (R-O58: cost and capacity were each individually
    /// ratified, and nothing asserted the ratio).
    #[test]
    fn fleet_years_in_volume_expresses_consolidation_and_in_mass_cannot() {
        let cfg = SimConfig::new(1);
        use HullType::*;

        // `r³` decomposes exactly into what was bought and what it encloses.
        for hull in [LimitedSystems, MediumSystems, GeneralSystems, LimitedOffensive, GeneralOffensive] {
            let whole = hull.hull_volume(&cfg).hull_units_cubed();
            let parts = hull.shell_volume(&cfg).hull_units_cubed() + hull.hold_volume(&cfg).hull_units_cubed();
            assert!((whole - parts).abs() < 1e-12, "{hull:?}: r³ {whole} != shell + hold {parts}");
        }

        // Volume bought per kilotonne spent rises strictly with size, within
        // every family. This is the whole content of the objective change.
        for family in
            [[LimitedSystems, MediumSystems, GeneralSystems], [LimitedOffensive, RapidOffensive, GeneralOffensive]]
        {
            let per_kt = |h: HullType| h.hull_volume(&cfg).hull_units_cubed() / hull_dry_mass(h, &cfg).kilotons();
            assert!(per_kt(family[0]) < per_kt(family[1]), "{:?} -> {:?}", family[0], family[1]);
            assert!(per_kt(family[1]) < per_kt(family[2]), "{:?} -> {:?}", family[1], family[2]);
        }

        // At **equal mineral spend**, the larger hull encloses strictly more —
        // and masses exactly the same, by construction.
        for (big, small) in [(GeneralSystems, MediumSystems), (GeneralOffensive, RapidOffensive)] {
            let (cb, cs) = (hull_dry_mass(big, &cfg).kilotons(), hull_dry_mass(small, &cfg).kilotons());
            let n = cb / cs; // small hulls the big one's minerals buy

            let vol_ratio = big.hull_volume(&cfg).hull_units_cubed() / (n * small.hull_volume(&cfg).hull_units_cubed());
            assert!(vol_ratio > 1.5, "{big:?} vs {small:?}: volume ratio {vol_ratio} — consolidation not expressed");

            // The mass arm. `n · cs` *is* `cb`, so this is 1.0 by construction
            // and the assertion is the point: mass cannot see the law.
            let mass_ratio = cb / (n * cs);
            assert!(
                (mass_ratio - 1.0).abs() < 1e-12,
                "{big:?} vs {small:?}: mass ratio {mass_ratio} — if this is no longer 1, re-read R-PROD5"
            );
        }
    }

    #[test]
    fn shell_model_ladders_are_derived_not_tuned() {
        // R-O58. The radius ladder falls out of the cost ladder (cost ∝ area),
        // and capacity falls out of the radius ladder (contents ∝ usable
        // volume). Neither adds a tunable.
        //
        // Pins the **reference** cost ladder (1:3:9) explicitly rather than
        // reading `medium_fleet_size` off the shipped defaults — this is a
        // structural invariant of the shell model, not a statement about
        // whatever value MC ratification has currently landed on
        // (`hull_type_cost_derives_from_the_fleet_size_config` covers that).
        let mut cfg = SimConfig::new(1);
        cfg.medium_fleet_size = 3.0;
        cfg.limited_fleet_size = 9.0;
        let (l, m, g) = (HullType::LimitedSystems, HullType::MediumSystems, HullType::GeneralSystems);

        // **Radius is solved from the price, not square-rooted from it.**
        // `r = sqrt(cost / cost_Limited)` was the constant-`τ` special case
        // (T-56 stage 3c); the law is `cost·η = r³ − (r − τ)³`. Assert the
        // inversion, which holds for every ladder, rather than the three
        // magnitudes one ladder happens to produce.
        for hull in [l, m, g] {
            let recovered = hull.shell_volume(&cfg).hull_units_cubed() / hull.geometry().shape_efficiency;
            let paid = hull.cost_fraction(&cfg) * cfg.general_vehicle_cost;
            assert!((recovered - paid).abs() < 1e-9, "{hull:?}: shell/η = {recovered}, paid {paid}");
        }
        assert!(l.hull_radius(&cfg) < m.hull_radius(&cfg));
        assert!(m.hull_radius(&cfg) < g.hull_radius(&cfg));

        // R-O57: dry mass *is* the cost, in one unit — and since T-96 both
        // include the drive the Design mounted. The **shell** is what the
        // `1 : 1/10 : 1/50` ladder names and what `hull_radius` is solved from;
        // the dry mass is that plus the engine in the hold. Keeping the two
        // apart is what stops the geometry going circular.
        for hull in [l, m, g] {
            let shell = hull.cost_fraction(&cfg) * cfg.general_vehicle_cost;
            assert!((hull_shell_mass(hull, &cfg).kilotons() - shell).abs() < 1e-12, "{hull:?} shell");
            let mounted = hull.drive_volume(&cfg).hull_units_cubed() * cfg.cargo_unit_size;
            assert!((hull_dry_mass(hull, &cfg).kilotons() - shell - mounted).abs() < 1e-12, "{hull:?} dry");
            // Cost is still exactly dry mass, which is the half of R-O57 that
            // must not drift: a faster hull is a dearer one, by its own mass.
            assert!(
                (hull_cost(hull, &cfg).kilotons() - hull_dry_mass(hull, &cfg).kilotons()).abs() < 1e-12,
                "{hull:?} cost must be dry mass"
            );
        }

        // What survives of roles §6's 0/1/2: the *ordinal* content. Each larger
        // hull carries strictly more, and the magnitudes are geometry rather
        // than a unit count (R-O64). The Limited hull's hold is no longer
        // identically zero — §2.3 gives a Limited *Systems* hull a token load
        // and reserves the zero for the roles whose payload fills the hull.
        assert!(l.cargo_capacity(&cfg) < m.cargo_capacity(&cfg));
        assert!(m.cargo_capacity(&cfg) < g.cargo_capacity(&cfg));
        assert_eq!(HullType::LimitedOffensive.cargo_capacity(&cfg), Kilotons::ZERO);

        // Design law #3: consolidation must win under geometry alone. The
        // pre-shell model failed this — a General hull cost 9× a Limited and
        // hauled 2 units where a Medium cost 3× and hauled 1, i.e. 0.100 vs
        // 0.067 cost per unit hauled, so *fragmenting* was cheaper.
        let per_kt = |h: HullType| h.cost_fraction(&cfg) * cfg.general_vehicle_cost / h.cargo_capacity(&cfg).kilotons();
        assert!(per_kt(g) < per_kt(m), "bigger hull must be cheaper per kt hauled");
    }

    /// **The empty-to-laden acceleration swing *is* the hull's cargo efficiency
    /// (R-O95).**
    ///
    /// Since T-96 thrust is a property of the mounted drive and does not depend
    /// on the load, and since R-O57 a hull's cost *is* its dry mass. So
    ///
    /// ```text
    /// a_dry / a_laden = (T / M_dry) / (T / (M_dry + C)) = 1 + C / M_dry
    /// ```
    ///
    /// and `C / M_dry` is cargo capacity per kilotonne of price — the quantity
    /// design law #3 is a claim about. The two readings are the same number.
    ///
    /// **What it forbids is worth more than what it states.**
    /// `Hyades_standing_layer_and_observation.md` §9.2 reads the swing as the
    /// load-state broadcast: a large hull announces whether it is laden and a
    /// small one does not. This says the broadcast's *width* cannot be designed
    /// separately from the hold — a hull made worse at freight is thereby made
    /// quieter, and no Design write can lower laden acceleration while raising
    /// empty acceleration and cutting cargo efficiency at the same time. That
    /// triple is over-determined by one constraint (`Hyades_warfare_tree.md` §7.3).
    ///
    /// Asserted across a 10x span of `drive_volume_fraction` so it is a property
    /// of the law rather than of the shipped magnitude.
    #[test]
    fn the_acceleration_swing_is_the_cargo_efficiency() {
        for phi in [0.01, 0.02, 0.05, 0.1] {
            let mut cfg = SimConfig::new(1);
            cfg.drive_volume_fraction = phi;
            for hull in [
                HullType::LimitedSystems,
                HullType::MediumSystems,
                HullType::GeneralSystems,
                HullType::GeneralContactVehicle,
                HullType::GeneralOffensive,
            ] {
                let dry = hull_dry_mass(hull, &cfg).kilotons();
                let cargo = hull.cargo_capacity(&cfg).kilotons();
                let thrust = cfg.drive_specific_thrust * hull.drive_mass(&cfg).kilotons();
                let swing = (thrust / dry) / (thrust / (dry + cargo));
                assert!(
                    (swing - (1.0 + cargo / dry)).abs() < 1e-12,
                    "{hull:?} at phi={phi}: swing {swing} != 1 + {}",
                    cargo / dry
                );
            }
        }
    }

    /// **R-O71 closed: the hold ladder *is* the mass ladder, tied to the cost
    /// ladder by `F_mass = F_cost^(3/2)`.**
    ///
    /// This test replaces `the_cargo_ladder_is_geometric_not_banded`, which
    /// pinned a disagreement between two ratified specs — §2.6 demanded one
    /// step factor in `[4, 8]` for every Band-laddered quantity, cargo capacity
    /// named among them, while the shell model stepped Medium → General by
    /// ~106×. R-MC15 resolved it in the geometry's favor: the `[4, 8]` window
    /// is withdrawn, capacity sits on the **mass** ladder rather than the cost
    /// one, and the `3/2` exponent is what makes those one geometry instead of
    /// two scales. The old test's failure message asked for exactly this
    /// replacement, and T-56 stage 3c is what triggered it.
    ///
    /// The whole Band is the **hold**, not the usable cargo: `V_reserved` is a role
    /// deduction applied after the ladder, so cargo steps a little wide of the
    /// factor (34.3 against 31.6) while the hold hits it.
    #[test]
    fn the_hold_ladder_is_the_mass_ladder() {
        let cfg = SimConfig::new(1);
        let (l, m, g) = (HullType::LimitedSystems, HullType::MediumSystems, HullType::GeneralSystems);

        // The `3/2` tie, asserted against the cost ladder that produced it
        // rather than against a copied constant. **The steps are the hull cost
        // steps, not `MASS_LADDER` entries** — those two agreed at the top of
        // the ladder and used to agree at the bottom as well, and the bottom
        // agreement was a coincidence of where the ladder's floor sat. Widening
        // `Band Empty` to one tonne (`units::KILOTONS_AT_BAND_EMPTY`) ended it:
        // `MASS_LADDER[0]` is the floor's width, 1000, while the Limited →
        // Medium hull step is and remains `5^1.5`. Asserting the geometry
        // against the geometry is the claim that was always meant.
        for (cost_step, hold_step) in [
            (cfg.limited_fleet_size / cfg.medium_fleet_size, m.hold_volume(&cfg) / l.hold_volume(&cfg)),
            (cfg.medium_fleet_size, g.hold_volume(&cfg) / m.hold_volume(&cfg)),
        ] {
            // Tolerances are loose because `η` varies across the three sizes by
            // design (§2.2) — the steps are hit to within a couple of percent,
            // not to the bit.
            let want = transcendental::pow(cost_step, 1.5);
            assert!((hold_step / want - 1.0).abs() < 0.05, "hold step {hold_step} vs {cost_step}^1.5 = {want}");
        }

        // **Medium and General holds still land on `Band I` and `Band II`.**
        // That is the part of the T-56 story the floor change does *not* touch,
        // because both whole Bands are above it. What it does touch is the Limited
        // hull, whose 0.089 kt hold used to sit exactly on `Band Empty` and now
        // reads ~`Band 0.65` — recorded here rather than asserted, because it
        // is a consequence of the floor and not a property of the geometry.
        for (hull, whole_band) in [(m, 1.0), (g, 2.0)] {
            let hold = Kilotons::new(hull.hold_volume(&cfg).hull_units_cubed() * cfg.cargo_unit_size);
            assert!((hold.in_bands().bands() - whole_band).abs() < 0.05, "{hull:?} hold reads {:?}", hold.in_bands());
        }

        // **R-V9 is satisfied by geometry rather than contradicted by it.** A
        // Colonizer carries `colony_seed_pop` of settlers, and before T-56 that
        // mass (1.0 kt) *exceeded* the hold of the Medium hull R-V9 names as the
        // smallest able to carry them (0.959 kt) — an inconsistency nothing
        // caught, because capacity gates mineral loading only. The Medium hull's
        // hold is now `Band I` by construction, which is the whole Band the colony
        // seed is defined at, so the rule and the geometry finally agree.
        let seed_mass = units::population_mass(cfg.colony_seed_pop.band()).kilotons();
        let hold = m.hold_volume(&cfg).hull_units_cubed() * cfg.cargo_unit_size;
        assert!(
            seed_mass <= hold,
            "the colony seed ({seed_mass:.3} kt) must fit a Medium hold ({hold:.3} kt) — R-V9 says a \
             Medium hull is the smallest that can found a colony, and a hold too small to carry the \
             seed makes that rule unsatisfiable"
        );
    }

    /// **T-56: hull geometry carries its units in the type, and the ladder is
    /// the ratified one.**
    ///
    /// The shell model was always three quantities — a radius, a thickness and
    /// the volumes they bound — but only one of them had a name and none had a
    /// type, so `(r − 1)` was a subtraction whose second operand was a literal.
    /// Stage 2 named and typed them; stage 3c gave `τ` its ratified per-hull
    /// values, which is what finally separates cost from capacity.
    #[test]
    fn hull_geometry_is_dimensioned_and_the_shell_closes() {
        let cfg = SimConfig::new(1);
        let (l, m, g) = (HullType::LimitedSystems, HullType::MediumSystems, HullType::GeneralSystems);

        for hull in HullType::ALL {
            // Shell + hold is the whole hull, with nothing unaccounted for.
            // This is the identity that makes cost and capacity two halves of
            // one body rather than two ladders that happen to share a symbol.
            let closed = hull.shell_volume(&cfg) + hull.hold_volume(&cfg);
            let whole = hull.hull_radius(&cfg).cubed();
            assert!(
                (closed - whole).hull_units_cubed().abs() < 1e-12,
                "{hull:?}: shell + hold = {closed} but the hull is {whole}"
            );

            // r − τ, floored. The floor is a statement, not a guard: a hull
            // whose skin is as thick as it is wide has no interior.
            let expect = (hull.hull_radius(&cfg) - hull.shell_thickness()).max(Length::ZERO);
            assert_eq!(hull.hold_radius(&cfg), expect, "{hull:?}");

            // **The radius solve inverts the price.** `hull_radius` solves
            // `cost·η = r³ − (r − τ)³`, so running it backwards must return the
            // cost that went in. If these ever drift apart, the shell has
            // stopped being what is bought.
            let recovered = hull.shell_volume(&cfg).hull_units_cubed() / hull.geometry().shape_efficiency;
            let paid = hull.cost_fraction(&cfg) * cfg.general_vehicle_cost;
            assert!((recovered - paid).abs() < 1e-9, "{hull:?}: shell/η = {recovered} but it cost {paid}");
        }

        // **Shell thickness rises with size**, which is the design arc's
        // requirement, and it is *derived* — §2.3 solves it from the cost and
        // hold the whole Bands fix, and `η` rising toward the sphere is what
        // pays for it. This is also the tripwire stage 2 left behind: it used
        // to assert one unit for every hull.
        assert!(l.shell_thickness() < m.shell_thickness());
        assert!(m.shell_thickness() < g.shell_thickness());

        // **And with armor**, at every size: Offensive > Contact > Systems.
        // The armor statement as geometry rather than as a combat constant,
        // which is what keeps design law #2 intact.
        assert!(l.shell_thickness() < HullType::LimitedContactVehicle.shell_thickness());
        assert!(HullType::LimitedContactVehicle.shell_thickness() < HullType::LimitedOffensive.shell_thickness());
        assert!(g.shell_thickness() < HullType::GeneralContactVehicle.shell_thickness());
        assert!(HullType::GeneralContactVehicle.shell_thickness() < HullType::GeneralOffensive.shell_thickness());

        // **The Systems row lands on the whole Bands**, which is the whole point
        // of the ratified ladder: the hold is the quantity that sits on a whole Band,
        // and its steps are the mass ladder's own factors.
        // The factors are the *cost* ladder's, raised to `3/2` — see
        // `the_hold_ladder_is_the_mass_ladder` for why that is no longer the
        // same thing as `MASS_LADDER` at the bottom whole Band.
        let step_lo = m.hold_volume(&cfg) / l.hold_volume(&cfg);
        let step_hi = g.hold_volume(&cfg) / m.hold_volume(&cfg);
        assert!(
            (step_lo - transcendental::pow(cfg.limited_fleet_size / cfg.medium_fleet_size, 1.5)).abs() < 0.2,
            "Limited→Medium hold step {step_lo}"
        );
        assert!(
            (step_hi - transcendental::pow(cfg.medium_fleet_size, 1.5)).abs() < 0.5,
            "Medium→General hold step {step_hi}"
        );

        // **Capability, not competence** (roles §4, R-O44). A Limited Contact
        // or Offensive hull and a Rapid Offensive one reserve more than their
        // whole hold, so they carry exactly nothing — reached through
        // `max(0, ·)`, not clamped. A Limited *Systems* hull carries a scout's
        // sample locker, and a General Offensive one carries real tonnage.
        for hull in [HullType::LimitedContactVehicle, HullType::LimitedOffensive, HullType::RapidOffensive] {
            assert_eq!(hull.cargo_capacity(&cfg), Kilotons::ZERO, "{hull:?} must have no hold");
        }
        let lsv = l.cargo_capacity(&cfg).kilotons();
        assert!((0.001..0.1).contains(&lsv), "a Limited Systems hull carries a token load, got {lsv}");
        assert!(HullType::GeneralOffensive.cargo_capacity(&cfg) > Kilotons::new(1.0));

        // Design law #3, in every role: carry efficiency must rise with size,
        // so consolidation wins under geometry alone.
        let e = |h: HullType| h.cargo_capacity(&cfg).kilotons() / (h.cost_fraction(&cfg) * cfg.general_vehicle_cost);
        assert!(e(l) < e(m) && e(m) < e(g), "Systems: {} {} {}", e(l), e(m), e(g));
        assert!(e(HullType::LimitedContactVehicle) < e(HullType::GeneralContactVehicle));
        assert!(e(HullType::RapidOffensive) < e(HullType::GeneralOffensive));
    }

    /// **T-56 stage 4a: the hull that was ordered is the hull that is built.**
    ///
    /// R-O29 moved the hull choice into `BuildOrder::Hull`, but `apply_build`
    /// kept pricing and spawning from `role_hull_type(role)` — which agreed
    /// only because that map happened to invert `assign_role`. Nothing asserted
    /// the round trip, so the disagreement would have arrived silently the
    /// first time Doctrine ordered a hull the role map does not name.
    #[test]
    fn the_ordered_hull_is_the_hull_that_is_priced_and_flown() {
        let cfg = SimConfig::new(1);

        // The round trip that used to hold by luck, asserted: every hull the
        // baseline autopilot can order must come back to itself through the
        // role it is assigned.
        for (hull, role) in [
            (HullType::MediumSystems, Role::Colonizer),
            (HullType::LimitedSystems, Role::Miner),
            (HullType::LimitedSystems, Role::Scout),
        ] {
            assert_eq!(role_hull_type(role), hull, "{role:?} still maps back to {hull:?}");
            assert!((role_cost(role, &cfg) - hull_cost(hull, &cfg)).abs() < Price::new(1e-12));
        }

        // And the thing the round trip was standing in for: a heavier hull
        // costs more, so pricing off the role rather than the order would have
        // bought a General hull at a Medium hull's price.
        assert!(hull_cost(HullType::GeneralSystems, &cfg) > hull_cost(HullType::MediumSystems, &cfg) * 5.0);
    }

    /// **T-56 stage 4: carry up to the target's carrying capacity, and no
    /// more — and the capacity now depends on the hull that founds it (R-O76).**
    ///
    /// Two ladders meet here. The **hold** ladder gives each hull a colonist
    /// capacity (`Band Empty` / `I` / `II`), and the **infrastructure** ladder
    /// converts the recycled hull into the colony's founding `K`. Before R-O76
    /// only the first varied and the second was a constant, which capped every
    /// new colony at one Band and made a heavier colony ship pointless by
    /// construction.
    #[test]
    fn a_colony_ship_carries_up_to_the_targets_capacity_and_no_more() {
        let mut sim = Simulation::with_baseline(test_galaxy(3, 1), test_cfg(1));
        // **A third cap joined the two this test is about** (R-O74): settlers
        // come out of the origin's population. Give this center people to
        // spare so the hold-vs-world question stays readable;
        // `settlers_are_drawn_from_a_real_population` pins the origin case.
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        sim.world.population.insert(home, Kilotons::at_tier(BandTier::IV));

        // Colonist capacity is the hold's whole Band, and the whole Bands are the mass
        // ladder's.
        let (m_cap, g_cap) = (
            HullType::MediumSystems.colony_seed_capacity(&sim.config),
            HullType::GeneralSystems.colony_seed_capacity(&sim.config),
        );
        assert!((m_cap.band().bands() - 1.0).abs() < 1e-9, "a Medium hold is Band I, got {m_cap}");
        assert!((g_cap.band().bands() - 2.0).abs() < 1e-6, "a General hold is Band II, got {g_cap}");
        assert!(
            HullType::LimitedSystems.colony_seed_capacity(&sim.config)
                < units::population_mass(sim.config.colony_seed_pop.band())
        );

        // **Founding infrastructure is the recycled hull's minerals, read on
        // the infrastructure ladder — which is the mineral ladder (R-O80).**
        // The whole Bands *are* the hull costs, so a recycled hull buys exactly the
        // infrastructure its minerals would have bought, and every anchor lands
        // on a whole Band with no rate and no subsidy in between.
        // (to a tolerance: `band_of` is a log round trip, so a whole Band comes
        // back as 2.0 minus a couple of ulps)
        for (hull, whole_band) in [
            (HullType::LimitedSystems, BandTier::Empty),
            (HullType::MediumSystems, BandTier::I),
            (HullType::GeneralSystems, BandTier::II),
        ] {
            let got = sim.founding_infra(hull);
            let got_band = sim.founding_infra_band(hull);
            // **Near the whole Band, not on it, since T-96.** `founding_infra` is the
            // recycled hull's minerals, and a hull now masses its drive as well
            // as its shell — so a scrapped ship delivers its engine into the new
            // colony's stock too, which is conservation and not a rounding. The
            // whole Band coincidence was never designed: it fell out of
            // `founding_infra == hull_cost` while hull cost *was* the cost
            // ladder exactly. The drift is +0.003 / +0.038 / +0.119 Bands.
            //
            // **R-O87's identity is untouched** and that is the load-bearing
            // part: deepening and founding still buy the same works per mineral,
            // because both sides moved together —
            // `a_mineral_buys_the_same_works_whether_it_deepens_or_founds`.
            assert!(
                (got_band.bands() - whole_band.band().bands()).abs() < 0.15,
                "{hull:?} founds at {got_band} ({got}), want within 0.15 Bands of {whole_band}"
            );
            assert!(
                got_band.bands() >= whole_band.band().bands(),
                "{hull:?} founds at or above its whole Band, never below"
            );
        }
        let m_infra = sim.founding_infra(HullType::MediumSystems);
        let g_infra = sim.founding_infra(HullType::GeneralSystems);

        // And the prices those whole Bands correspond to: `Infra I costs minerals I`
        // (R-O80). **The hull now lands *on or above* its whole Band rather than
        // exactly on it** (T-96): `founding_infra` is the recycled hull's
        // minerals and a hull masses its drive as well as its shell, so the
        // excess is the engine going into the melt. R-O80's claim is about the
        // two *ladders* being one ladder and is untouched; what broke is a
        // coincidence between the hull ladder and the whole Bands, which nobody chose.
        for hull in [HullType::LimitedSystems, HullType::MediumSystems, HullType::GeneralSystems] {
            let cost = hull_cost(hull, &sim.config);
            let whole_band = infra_band_of(sim.founding_infra(hull), &sim.config);
            let priced = infra_price_at_band(whole_band, &sim.config);
            assert!(
                priced <= cost + Price::new(1e-12),
                "{hull:?}: whole Band {whole_band} prices at {priced}, hull costs {cost}"
            );
            assert!(
                infra_price_at_band(whole_band + 1, &sim.config) > cost,
                "{hull:?} must not reach the whole Band above: costs {cost}, whole Band {} prices at {}",
                whole_band + 1,
                infra_price_at_band(whole_band + 1, &sim.config)
            );
            // The shell alone is still exactly the whole Band, which is the half of
            // R-O80 that is a statement about the ladders.
            assert!(
                (priced - hull_shell_mass(hull, &sim.config).on_scale::<units::Cost>()).abs() < Price::new(1e-12),
                "{hull:?}: the shell must still price at its whole Band"
            );
        }

        // A target far better than either hull can fill: `k_potential` of 4.
        let target = sim.planet_entity[11];
        sim.world.factors.insert(
            target,
            Factors::new(Band::new(4.0), Band::new(4.0).in_kilotons(), Band::new(4.0).in_kilotons(), Price::ZERO),
        );

        // **The founding capacity is the world's, and the hull has nothing to
        // do with it** (T-67). Infrastructure left `K`, so this is
        // `population_mass(k_potential)` — a `Band IV` ceiling on this target —
        // for every hull alike. `founding_infra` still lands as industrial
        // stock; it just no longer gates who may live there.
        assert_eq!(sim.founding_capacity(target), units::population_mass(Band::new(4.0)));
        let medium = sim.colony_seed_for(HullType::MediumSystems, home, target).expect("a Medium hull can found");
        let general = sim.colony_seed_for(HullType::GeneralSystems, home, target).expect("a General hull can found");
        let close = |a: Kilotons, b: Kilotons| (a.band().bands() - b.band().bands()).abs() < 1e-9;

        // **Both hulls are hold-limited now, not `K`-limited** — the exact
        // reverse of the pre-T-67 case. On a world this good neither hull can
        // fill the ceiling, so each lands precisely what it carried.
        assert!(close(medium, m_cap), "a Medium lands its hold: {m_cap} vs {medium}");
        assert!(close(general, g_cap), "and a General lands its: {g_cap} vs {general}");
        assert!(general > medium, "the hold is the only thing separating them now");

        // And the cap still binds the other way round: on a poor world the
        // *world* is the limit, and a General hull cannot force more people
        // onto it than it can hold. This is what stops founding from being able
        // to trigger the overshoot at all.
        let poor = sim.planet_entity[12];
        sim.world.factors.insert(
            poor,
            Factors::new(Band::new(1.0), Band::new(4.0).in_kilotons(), Band::new(4.0).in_kilotons(), Price::ZERO),
        );
        let capped = sim.colony_seed_for(HullType::GeneralSystems, home, poor).expect("a General hull can found");
        assert!(
            close(capped, units::population_mass(Band::new(1.0))),
            "a General hull on a Band I world lands Band I, not its hold: {capped}"
        );

        // **R-V9 is physics, through the hold** — and since T-67 it is enforced
        // there rather than falling out of the infrastructure coupling. A
        // Limited hull's hold is below `colony_seed_pop`, so it founds nothing
        // however good the world is.
        assert_eq!(sim.colony_seed_for(HullType::LimitedSystems, home, target), None);
        assert_eq!(sim.colony_seed_for(HullType::LimitedSystems, home, poor), None);
        let _ = (m_infra, g_infra);
    }

    /// **T-84: the books fill with real two-sided depth, and nothing clears.**
    ///
    /// The third and last inert stage. Two claims, and the first is what stops
    /// the second being vacuous — an Exchange with empty books would also be
    /// bit-identical.
    ///
    /// The interesting assertion is **two-sidedness**. §10.8 says the guard for
    /// Exchange work is a census rather than colony-years, and this is that
    /// census at its smallest: if every empire were short the same colors, the
    /// books would be all bids and no asks and there would be no trade to make.
    /// T-73 measured why they are not — 1,494 of 1,515 banks are
    /// single-colored, so nearly every center is simultaneously **long one
    /// color and short the other two**, which is precisely the condition that
    /// makes a color market worth having.
    #[test]
    fn the_exchange_books_fill_on_both_sides() {
        let run = |post: bool| {
            let mut gcfg = GalaxyConfig::new(3, 33);
            // **Two barriers on a small galaxy** (T-147): every color is
            // posted on both sides from the first barrier at 200 yr, and
            // nothing before it (150 yr posts nothing). The 400-planet,
            // 900-yr bed this replaced cost 32 s once freight was planned at
            // every stop.
            gcfg.planet_count = 200;
            let galaxy = Galaxy::generate(gcfg).unwrap();
            let mut cfg = test_cfg(33);
            cfg.horizon_years = 400.0;
            let mut sim = Simulation::with_baseline(galaxy, cfg);
            sim.exchange_posting = post;
            // Posting and *pricing* are what this stage is about; settlement is
            // T-77 and moves ore, which would make the inertness claim false.
            sim.exchange_settlement = false;
            let report = sim.run();
            let pops: Vec<u64> = report.players.iter().map(|x| x.total_population.kilotons().to_bits()).collect();
            (report.events_processed, report.planets_scanned_total, pops, sim.exchange_posted())
        };

        let (ev_off, scan_off, pop_off, depth_off) = run(false);
        let (ev_on, scan_on, pop_on, depth_on) = run(true);

        assert_eq!(depth_off, [(0, 0); MATERIALS], "posting disabled must post nothing");

        // **Both sides, on at least one color.** A one-sided book is a market
        // with nothing to match.
        let (bids, asks): (u64, u64) = depth_on.iter().fold((0, 0), |(b, a), &(x, y)| (b + x, a + y));
        assert!(bids > 0, "no center bid for anything it was short of: {depth_on:?}");
        assert!(asks > 0, "no center offered anything it was long of: {depth_on:?}");
        assert!(
            depth_on.iter().any(|&(b, a)| b > 0 && a > 0),
            "no single color has both sides, so nothing could ever match: {depth_on:?}"
        );

        // **Nothing clears.** Same seed, same run, to the bit.
        assert_eq!(ev_off, ev_on, "posting moved the event count");
        assert_eq!(scan_off, scan_on, "posting moved survey");
        assert_eq!(pop_off, pop_on, "posting moved population");
    }

    /// **T-85: contracts are struck and escrowed, and the world does not move.**
    ///
    /// **§10.7 predicted this stage would change the bed and it does not, which
    /// is the outpost amendment's doing** (§10.6). The build order was written
    /// when a cleared match was a cross-empire *delivery*, so clearing and
    /// moving goods were one step. Settlement now happens at a shared rock, so
    /// stage 4 strikes contracts and locks `$` — and `$` reaches nothing else —
    /// while every kilotonne stays exactly where it was until T-77.
    ///
    /// So the stage that was expected to be the risky one is inert, and the
    /// risk moved to T-77 with the goods. Worth having as a test rather than a
    /// note, because "this stage is neutral" is a claim about code and §6.7's
    /// version of it was wrong twice.
    #[test]
    fn clearing_strikes_escrowed_contracts_without_moving_the_world() {
        let run = |clear: bool| {
            let mut gcfg = GalaxyConfig::new(3, 51);
            // **Two barriers on a small galaxy** (T-147): contracts are struck
            // from the first barrier at 200 yr — 55 of them here — and none
            // before it (150 yr strikes 0). The 500-planet, 1,600-yr bed this
            // replaced cost 89 s once freight was planned at every stop.
            gcfg.planet_count = 200;
            let galaxy = Galaxy::generate(gcfg).unwrap();
            let mut cfg = test_cfg(51);
            cfg.horizon_years = 400.0;
            let mut sim = Simulation::with_baseline(galaxy, cfg);
            // **The one channel clearing has into the world is a forge's
            // holding** (T-147): a forge that sold supers keeps them back from
            // apex, so it holds more, and its price reads what it holds. A
            // premium of zero prices a forge at nothing whatever it holds,
            // which closes that channel and leaves the claim this test makes.
            for &pe in &sim.player_entity {
                sim.world.doctrine.get_mut(pe).unwrap().forge_premium = 0.0;
            }
            sim.exchange_posting = clear;
            // **Stage 4 only.** T-77 schedules settlement, which does move ore;
            // holding it off is what keeps this a test of clearing alone.
            sim.exchange_settlement = false;
            let report = sim.run();
            let pops: Vec<u64> = report.players.iter().map(|x| x.total_population.kilotons().to_bits()).collect();
            let purses: Vec<f64> = (0..3).map(|p| sim.purse_of(PlayerId(p))).collect();
            (report.events_processed, report.planets_scanned_total, pops, sim.exchange_state(), purses)
        };

        let (ev_off, scan_off, pop_off, st_off, _) = run(false);
        let (ev_on, scan_on, pop_on, st_on, purses_on) = run(true);

        // **Trade happened.** Without this every assertion below is vacuous —
        // an Exchange that matches nothing is also bit-identical.
        assert_eq!(st_off.0, 0, "posting disabled must strike no contracts");
        assert!(
            st_on.0 > 0,
            "no contract was struck: either no color had both sides, or no two empires shared an outpost"
        );
        assert_eq!(st_on.1, 0, "settlement was disabled, so nothing may have settled");

        // **Escrow was locked.** `$` left the buyers' purses and is owed rather
        // than spent — the first thing in the engine that is owed (§10.2).
        assert!(purses_on.iter().all(|&p| p.is_finite()), "a purse went non-finite: {purses_on:?}");

        // **And the world did not move.** Same seed, same run, to the bit.
        assert_eq!(ev_off, ev_on, "clearing moved the event count");
        assert_eq!(scan_off, scan_on, "clearing moved survey");
        assert_eq!(pop_off, pop_on, "clearing moved population");
    }

    /// **T-77: settlement moves ore between empires and conserves it.**
    ///
    /// The first Exchange stage that moves a kilotonne, so the thing to assert
    /// is **design law #11**: mass is conserved with no exclusions. The `$`
    /// burn is not a counterexample — `$` was never in the mass ledger (R-P1),
    /// which is the entire reason a faucet and a sink are legal at all.
    ///
    /// Also pins the destination, because it is the amendment's whole claim:
    /// the ore lands in the **buyer's pile at the shared rock**, not at the
    /// buyer's world. The buyer's holdings at that rock are already what a
    /// laden freighter loads from, so the collection leg needed no new code.
    #[test]
    fn settlement_moves_ore_to_the_buyers_pile_and_conserves_mass() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 71), test_cfg(71));
        let seller_center = sim.world.player_info.get(sim.player_entity[1]).unwrap().home;
        let rock = sim.planet_entity[30];
        for p in 0..2u32 {
            sim.mine_crew.insert((p, rock.0), vec![sim.world.spawn()]);
        }
        sim.held_at_mut(seller_center).unwrap().yellow = 100.0;
        sim.credit(sim.player_entity[0], 500.0);

        // Holdings at a yard and on a rock are one map (T-134), so one sum.
        let total_yellow = |s: &Simulation| -> f64 {
            s.holdings.owned.items.iter().flatten().chain(s.holdings.elsewhere.values()).map(|m| m.yellow).sum()
        };
        let before = total_yellow(&sim);

        let id = sim.exchange.next_id;
        sim.exchange.next_id += 1;
        sim.exchange.contracts.insert(
            id,
            Contract {
                buyer: PlayerId(0),
                seller: PlayerId(1),
                seller_center,
                color: Material::Yellow,
                qty: 40.0,
                escrow: 80.0,
                seller_drop: rock,
                buyer_drop: None,
                struck: sim.clock,
            },
        );
        sim.credit(sim.player_entity[0], -80.0);
        let purse_before = sim.purse_of(PlayerId(1));

        sim.sys_contract_due(id);

        assert_eq!(sim.exchange_state().1, 1, "the contract must have settled");
        assert_eq!(sim.exchange_defaults(), 0);
        assert!((sim.held_at(seller_center).unwrap().yellow - 60.0).abs() < 1e-9, "the seller's bank must be debited");
        assert!(
            (sim.holding(0, rock).map_or(0.0, |m| m.yellow) - 40.0).abs() < 1e-9,
            "the ore must land in the *buyer's* pile at the shared rock"
        );
        assert!((total_yellow(&sim) - before).abs() < 1e-9, "mass was not conserved across the trade");
        assert!(sim.purse_of(PlayerId(1)) > purse_before, "the seller must be paid");
    }

    /// **A seller that cannot deliver defaults, and the loss is shared**
    /// (§3.3, R-IND10, T-77).
    ///
    /// The buyer gets its escrow back **minus the burn** and the seller gets
    /// nothing — so default is not a free option: it forfeits the sale. That
    /// asymmetry is what makes escorting worth paying for, which is the reason
    /// §3.3 chose shared loss over returning the escrow whole.
    #[test]
    fn a_seller_that_cannot_deliver_defaults_and_both_sides_pay() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 73), test_cfg(73));
        let seller_center = sim.world.player_info.get(sim.player_entity[1]).unwrap().home;
        let rock = sim.planet_entity[30];
        // The bank is short the color it owes — rich in Cyan, owing Yellow.
        {
            let b = sim.held_at_mut(seller_center).unwrap();
            b.yellow = 1.0;
            b.cyan = 9_999.0;
        }
        let id = sim.exchange.next_id;
        sim.exchange.next_id += 1;
        sim.exchange.contracts.insert(
            id,
            Contract {
                buyer: PlayerId(0),
                seller: PlayerId(1),
                seller_center,
                color: Material::Yellow,
                qty: 40.0,
                escrow: 80.0,
                seller_drop: rock,
                buyer_drop: None,
                struck: sim.clock - 50.0, // far enough back that the burn bites
            },
        );
        let (buyer_before, seller_before) = (sim.purse_of(PlayerId(0)), sim.purse_of(PlayerId(1)));

        sim.sys_contract_due(id);

        assert_eq!(sim.exchange_defaults(), 1, "a bank short the named color must default");
        assert_eq!(sim.exchange_state().1, 0, "a default is not a settlement");
        let refunded = sim.purse_of(PlayerId(0)) - buyer_before;
        assert!(refunded > 0.0 && refunded < 80.0, "the buyer is refunded minus the burn, got {refunded}");
        assert_eq!(sim.purse_of(PlayerId(1)), seller_before, "the seller gains nothing by defaulting");
        assert!(sim.exchange_state().2 > 0.0, "the burn is the sink (§2.3)");
        // **A rich bank in the wrong color does not help**, which is what the
        // color axis is for.
        assert!(sim.held_at(seller_center).unwrap().cyan > 9_000.0, "the wrong color was never touched");
    }

    /// **A trade needs a rock both parties work** (§10.6, T-85).
    ///
    /// Geography is the trade constraint, and this pins it as a *mechanic*
    /// rather than an implementation detail: two empires that share nothing
    /// cannot settle, and **each drop is chosen by the party shipping to it**
    /// (R-P17, as revised — a contract has two locations, and a shipper pays for
    /// its own leg).
    /// **An empire can take delivery of what its haulers can move on** (T-134).
    ///
    /// The census that found this: ore delivered to a buyer beyond what its
    /// haulers based at the venue can carry away before the next barrier sits
    /// there, and the Exchange that ignored it lost 19% of work-years while
    /// moving the same tonnage (appendix §D.20). Pinned three ways: a rock with
    /// no hauler of the buyer's has no room; a rock with one has its round's
    /// carrying less what already waits; a planet the buyer owns has no limit.
    #[test]
    fn delivery_room_is_what_the_buyers_haulers_move_less_what_waits() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 72), test_cfg(72));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let rock = sim.planet_entity[30];
        sim.exchange.haul = sim.haul_per_round();
        assert_eq!(sim.delivery_room(0, rock, Material::Cyan), 0.0, "no hauler based there, no room");
        assert!(sim.delivery_room(0, home, Material::Cyan).is_infinite(), "a yard takes any delivery");

        let from = *sim.world.position.get(home).unwrap();
        sim.spawn_freighter(0, home, from, rock, HullType::MediumSystems, 0.0);
        sim.exchange.haul = sim.haul_per_round();
        let per_round = sim.exchange.haul[&(0, rock.0)];
        assert!(per_round > 0.0);
        assert!((sim.delivery_room(0, rock, Material::Cyan) - per_round).abs() < 1e-9);
        assert_eq!(sim.delivery_room(1, rock, Material::Cyan), 0.0, "the room is the buyer's own haulers'");

        sim.holding_mut(0, rock).cyan = per_round * 0.25;
        assert!((sim.delivery_room(0, rock, Material::Cyan) - per_round * 0.75).abs() < 1e-9, "what waits uses room");
        sim.holding_mut(0, rock).cyan = per_round * 2.0;
        assert_eq!(sim.delivery_room(0, rock, Material::Cyan), 0.0);
        assert!((sim.delivery_room(0, rock, Material::Yellow) - per_round).abs() < 1e-9, "per color");
    }

    /// **A holding where its owner has no yard is on the market** (T-134, the
    /// author's ruling that a bank, a pile and arrived cargo are one quantity).
    /// It offers what its owner's haulers cannot move this round, in its own
    /// color mix, and asks nothing for it.
    #[test]
    fn a_holding_away_from_a_yard_asks_for_what_its_owner_cannot_move() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 73), test_cfg(73));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let rock = sim.planet_entity[30];
        sim.holdings.elsewhere.insert((0, rock.0), Minerals { cyan: 90.0, yellow: 30.0, ..Default::default() });
        sim.post_exchange_offers();
        let asked = |sim: &Simulation, i: usize| -> f64 {
            sim.exchange.markets[i].asks.iter().filter(|a| a.entity == rock.0).map(|a| a.qty).sum()
        };
        assert!((asked(&sim, 0) - 90.0).abs() < 1e-9 && (asked(&sim, 2) - 30.0).abs() < 1e-9);
        assert!(sim.exchange.markets[0].asks.iter().filter(|a| a.entity == rock.0).all(|a| a.price == 0.0));

        let from = *sim.world.position.get(home).unwrap();
        sim.spawn_freighter(0, home, from, rock, HullType::MediumSystems, 0.0);
        sim.exchange.haul = sim.haul_per_round(); // what the barrier measures before posting
        sim.post_exchange_offers();
        let moved = sim.exchange.haul[&(0, rock.0)];
        let spare = (120.0 - moved).max(0.0);
        assert!((asked(&sim, 0) - spare * 0.75).abs() < 1e-9, "what its haulers move is not for sale");
    }

    #[test]
    fn two_empires_can_only_trade_where_they_both_have_crew() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 61), test_cfg(61));
        let (a, b) = (PlayerId(0), PlayerId(1));
        let origin = Vec3::ZERO;
        let venue = |sim: &Simulation, a: PlayerId, b: PlayerId, at: Vec3| {
            let common = Simulation::common_rocks(&sim.worked_outposts(a), &sim.worked_outposts(b));
            sim.nearest_first(&common, at).first().map(|&(_, o)| Entity(o))
        };

        assert_eq!(venue(&sim, a, b, origin), None, "no crews anywhere, no venue");

        // One rock each, different rocks: still nothing in common.
        let (r1, r2) = (sim.planet_entity[20], sim.planet_entity[21]);
        sim.mine_crew.insert((0, r1.0), vec![sim.world.spawn()]);
        sim.mine_crew.insert((1, r2.0), vec![sim.world.spawn()]);
        assert_eq!(venue(&sim, a, b, origin), None, "different rocks are not a venue");

        // Now share two, and each shipper gets the one nearest *itself*.
        let (r3, r4) = (sim.planet_entity[22], sim.planet_entity[23]);
        for &r in &[r3, r4] {
            sim.mine_crew.insert((0, r.0), vec![sim.world.spawn()]);
            sim.mine_crew.insert((1, r.0), vec![sim.world.spawn()]);
        }
        let (p3, p4) = (*sim.world.position.get(r3).unwrap(), *sim.world.position.get(r4).unwrap());
        assert_eq!(venue(&sim, a, b, p3), Some(r3), "a shipper standing on a shared rock drops there");
        assert_eq!(venue(&sim, a, b, p4), Some(r4));

        // **The venue set is symmetric even though the choice is not.** Which
        // rocks are *available* cannot depend on which party is named first;
        // which one is *picked* depends only on where the shipper is.
        assert_eq!(venue(&sim, a, b, p3), venue(&sim, b, a, p3));
        assert_ne!(
            venue(&sim, a, b, p3),
            venue(&sim, a, b, p4),
            "two shippers in different places must not be forced to one compromise rock"
        );
    }

    /// **T-82: the `$` ledger fills and nothing reads it.**
    ///
    /// §10.7 stages 1–3 land the Exchange **inert**, for the reason
    /// `Hyades_industry.md` §6.7's stages 3–5 did: a system that lands neutral
    /// can be verified against a bit-identical bed before anything switches on,
    /// so the first stage that *does* change behavior is measured against a
    /// known baseline instead of against a moving one. That plan was not met at
    /// industry stage 5, and the stage that broke it was the one that changed
    /// what a purchase costs — which is stage 4 here.
    ///
    /// Two claims, and the second is the one that can rot silently:
    ///
    /// - **The faucet runs.** An empire that fabricates accrues `$`, so the
    ///   ledger is not merely present and empty.
    /// - **Nothing spends it.** The purse was write-only when this was written;
    ///   **T-85 made it readable**, so the test now runs with the Exchange
    ///   disabled and the claim narrows to what it always meant: the *faucet*
    ///   alone moves nothing. That is a retarget rather than a weakening — with
    ///   trade on, a zero rate stops trade and moves the world through that
    ///   instead, which is a different claim.
    #[test]
    fn the_dollar_ledger_fills_and_changes_nothing() {
        let run = |rate: f64| {
            let mut gcfg = GalaxyConfig::new(3, 21);
            gcfg.planet_count = 300;
            let galaxy = Galaxy::generate(gcfg).unwrap();
            let mut cfg = test_cfg(21);
            // The trio homeworld opens on freight, and the three seats' purses
            // part only once their industries do: identical at 100 yr, apart at
            // 120 (probed). 160 ships.
            cfg.horizon_years = 160.0;
            cfg.dollar_per_fabrication = rate;
            let mut sim = Simulation::with_baseline(galaxy, cfg);
            // **Isolate the faucet.** Since T-85 the purse *is* read — clearing
            // checks what a buyer can afford — so a zero rate would stop trade
            // and move the world through that, which is a different claim than
            // the one this test makes. The Exchange off, the faucet is again the
            // only variable.
            sim.set_exchange_enabled(false);
            let report = sim.run();
            let purses: Vec<u64> = (0..3).map(|p| sim.purse_of(PlayerId(p)).to_bits()).collect();
            let pops: Vec<u64> = report.players.iter().map(|x| x.total_population.kilotons().to_bits()).collect();
            (report.events_processed, report.planets_scanned_total, pops, purses)
        };

        let (ev_off, scan_off, pop_off, purse_off) = run(0.0);
        let (ev_on, scan_on, pop_on, purse_on) = run(1.0);

        // The faucet is doing something — otherwise everything below is
        // vacuously true and the test would still pass with `credit` deleted.
        assert!(purse_off.iter().all(|&b| f64::from_bits(b) == 0.0), "a zero rate must mint nothing");
        assert!(
            purse_on.iter().all(|&b| f64::from_bits(b) > 0.0),
            "every empire fabricates, so every purse must fill: {:?}",
            purse_on.iter().map(|&b| f64::from_bits(b)).collect::<Vec<_>>()
        );

        // And it is reading *production*, not merely counting ticks: an empire
        // that has built more infrastructure fabricates faster and must be
        // richer. Sorting the two orderings together is what makes this a claim
        // about the faucet's input rather than about a constant.
        assert!(
            purse_on.iter().map(|&b| f64::from_bits(b)).any(|v| v != f64::from_bits(purse_on[0])),
            "three empires with different industry must not hold identical purses"
        );

        // **Nothing reads it.** Same seed, same run, to the bit.
        assert_eq!(ev_off, ev_on, "the faucet moved the event count");
        assert_eq!(scan_off, scan_on, "the faucet moved survey");
        assert_eq!(pop_off, pop_on, "the faucet moved population");
    }

    /// **A non-finite credit is refused at the write** (T-82, design law #16).
    ///
    /// The purse is replicated state, and §6 H3 is explicit that core WASM picks
    /// NaN payloads nondeterministically — so a NaN reaching the hashed state is
    /// an intermittent desync with no reproducer to hand a bug report. Guarding
    /// at the single writer is cheaper than guarding at the digest and cannot be
    /// bypassed by a new call site.
    #[test]
    fn a_non_finite_credit_never_reaches_the_ledger() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 9), test_cfg(9));
        let pe = sim.player_entity[0];
        sim.credit(pe, 10.0);
        assert_eq!(sim.purse_of(PlayerId(0)), 10.0);

        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            sim.credit(pe, bad);
            assert!(sim.purse_of(PlayerId(0)).is_finite(), "{bad} reached the ledger");
            assert_eq!(sim.purse_of(PlayerId(0)), 10.0, "{bad} moved the balance");
        }

        // Debt is legal — `$` is a claim, and an obligation can be negative.
        // Only *not a number* is refused.
        sim.credit(pe, -25.0);
        assert_eq!(sim.purse_of(PlayerId(0)), -15.0, "a negative balance is a legal claim");
    }

    /// **Crew falls out of demand, and the sign is inverted from both retired
    /// policies** (T-87).
    ///
    /// The properties, not the numbers — the numbers are `ε`, `β` and
    /// `veins_per_band`, all placeholders (R-IND18). What has to hold whatever
    /// they become:
    ///
    /// - **No unmet demand, one hull.** A center that can already afford what it
    ///   wants does not buy a mine, it buys a mine's minimum.
    /// - **A richer rock wants a *smaller* crew.** This is the inversion. Both
    ///   retired policies made crew rise with richness — a flat count was
    ///   richness-blind and a vein fraction rose with `N` — and §6.15 measured
    ///   both as losses. A rich body meets the same demand with fewer hands.
    /// - **More demand, more crew**, monotonically, up to the body's veins.
    #[test]
    fn a_mining_crew_is_derived_from_demand_and_shrinks_on_richer_rock() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), test_cfg(3));
        let center = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let rock = sim.planet_entity[10];

        let set_ore = |sim: &mut Simulation, band: f64| {
            let each = units::Kilotons::at_band(Band::new(band)).kilotons() / 3.0;
            let d = sim.world.density.get_mut(rock).unwrap();
            for b in Basic::ALL {
                d.set(b, units::Kilotons::new(each));
            }
        };

        // **A comfortable center has no unmet demand.** `mineral_pressure` is
        // zero while the bank covers the next whole Band, so `D = 0` whatever the
        // yard could fabricate.
        {
            let bank = sim.held_at_mut(center).unwrap();
            bank.cyan = 10_000.0;
            bank.magenta = 10_000.0;
            bank.yellow = 10_000.0;
        }
        set_ore(&mut sim, 3.0);
        assert_eq!(sim.mining_crew_for(center, rock), 1, "a center that can afford its whole Band wants one hull");

        // Starve it: pressure goes to 1 and the crew is whatever meets the
        // yard's throughput.
        {
            let bank = sim.held_at_mut(center).unwrap();
            bank.cyan = 0.0;
            bank.magenta = 0.0;
            bank.yellow = 0.0;
        }
        {
            let f = sim.world.factors.get_mut(center).unwrap();
            f.infra = infra_price_at_band(1, &sim.config);
        }
        assert!(sim.mineral_pressure_of(center) > 0.99, "a broke center must read full pressure");

        // **The crew never exceeds the body's veins**, at any richness. This is
        // the constraint that binds at the bottom of the ladder and it is why
        // the inversion below is stated over the range above it: a `Band I`
        // pebble has one vein, so it gets one hull because there is nowhere to
        // put a second — not because demand said so.
        for band in [0.0, 1.0, 2.0, 3.0, 4.0] {
            set_ore(&mut sim, band);
            let stock = sim.world.density.get(rock).unwrap().total_mass();
            let crew = sim.mining_crew_for(center, rock);
            assert!(crew >= 1, "a crew is at least one hull");
            assert!(
                crew as f64 <= veins(stock, &sim.config) + 0.5,
                "Band {band} has {} veins and asked for {crew}",
                veins(stock, &sim.config)
            );
        }

        // **The inversion**: same demand, richer rock, smaller crew — over the
        // range where *demand* is what binds. Both retired policies had this
        // sign backwards, and §6.15 measured both as losses.
        let mut last = usize::MAX;
        for band in [2.0, 3.0, 4.0] {
            set_ore(&mut sim, band);
            let crew = sim.mining_crew_for(center, rock);
            assert!(
                crew <= last,
                "a richer rock must not want a larger crew: Band {band} asked for {crew} after {last}"
            );
            last = crew;
        }
        assert!(last < 2, "a Band IV seam meets a whole Band-I yard's demand with a single hull, got {last}");

        // **Monotone in demand.** Raising what the yard can absorb cannot lower
        // the crew, on a body poor enough that the veins are not the binding
        // constraint.
        set_ore(&mut sim, 1.0);
        let lean = sim.mining_crew_for(center, rock);
        {
            let f = sim.world.factors.get_mut(center).unwrap();
            f.infra = infra_price_at_band(4, &sim.config);
        }
        assert!(sim.mining_crew_for(center, rock) >= lean, "a hungrier yard must not want fewer miners: {lean}",);
    }

    /// **§4.2's vein table and §4.3's worked ratios, pinned** (T-71).
    ///
    /// The design's numbers, not the implementation's: a decade of veins per
    /// Band, and on `Band IV` a thousand miners lift **31.6x** what one does.
    /// That second figure is the one §4.3 uses to argue a large crew on a rich
    /// rock is rational, and it is the figure `crowding_factor`'s normalization
    /// had to preserve (R-IND19) — so it is asserted through the normalized
    /// form, which is what the engine actually multiplies by.
    #[test]
    fn veins_are_a_decade_per_band_and_crowding_pays_at_scale() {
        let cfg = SimConfig::new(1);
        for (whole_band, want) in [(1.0, 1.0), (2.0, 10.0), (3.0, 100.0), (4.0, 1000.0)] {
            let mass = units::Kilotons::at_band(Band::new(whole_band));
            let got = veins(mass, &cfg);
            // Within `pow_fast`'s bound at `y ≤ 3`: 7.5e-5 + 6.1e-5·3 (T-130).
            assert!(
                (got / want - 1.0).abs() < 2.6e-4,
                "Band {whole_band} holds {mass:?} and should have {want} veins, got {got}"
            );
        }

        // §4.3, verbatim: "on `Band IV`, one miner does `W = 31.6` and a
        // thousand do `W = 1000` — 31.6x the ore for 1000x the hulls".
        let rich = units::Kilotons::at_band(Band::new(4.0));
        let lone = crowding_factor(1.0, rich, &cfg);
        let full = crowding_factor(1000.0, rich, &cfg);
        assert!((full / lone - 31.6).abs() < 0.1, "1000 miners should lift 31.6x one, got {}", full / lone);

        // **Richness is worth going to.** A lone miner on `Band IV` works a
        // smaller *share* of the body than one on `Band I` — that is crowding —
        // and lifts vastly more ore, because the body is vastly larger. Both
        // halves are the design; only the second makes an outpost worth siting.
        let poor = units::Kilotons::at_band(Band::new(1.0));
        assert!(crowding_factor(1.0, rich, &cfg) < crowding_factor(1.0, poor, &cfg), "share must fall with richness");
        assert!(
            crowding_factor(1.0, rich, &cfg) * rich.kilotons() > crowding_factor(1.0, poor, &cfg) * poor.kilotons(),
            "absolute yield must rise with richness"
        );

        // A full crew takes the same share of any body, which is the
        // normalization that stops output going as richness squared.
        for whole_band in [1.0, 2.0, 3.0, 4.0] {
            let mass = units::Kilotons::at_band(Band::new(whole_band));
            let n = veins(mass, &cfg);
            assert!(
                (crowding_factor(n, mass, &cfg) - 1.0).abs() < 1e-9,
                "a full crew works the whole body at {whole_band}"
            );
        }
    }

    /// **T-71: extraction is per miner and sublinear, and the deposit sets where
    /// the crowding bites.**
    ///
    /// Two prior laws, both superseded, and the shape of the correction is the
    /// interesting part. Before T-57 `outpost_mining_fraction` was the fraction
    /// a *rock* yielded per tick, with the hull standing on it contributing
    /// nothing but the schedule — so "how many miners per outpost" had no term
    /// to tune. T-57 made it linear in crew, which gave it one. T-71 makes it
    /// **sublinear and relative to the body**: `(n/N(S))^β`.
    ///
    /// **This test used to assert exact linearity and §4.5 says that does not
    /// survive** — T-57's ratified `miners_per_outpost = 3` was measured under a
    /// law with no deposit term at all, and the right crew is now a property of
    /// the rock rather than a constant. It asserts the new law's *properties*
    /// rather than three numbers: sublinear, monotone, saturating at `N`.
    #[test]
    fn a_mining_crew_extracts_in_proportion_to_its_size() {
        let extracted = |crew: usize| {
            let mut sim = Simulation::with_baseline(test_galaxy(2, 3), test_cfg(3));
            let outpost = sim.planet_entity[10];
            // **Pin the ore rather than inherit it.** This test is about the
            // *proportionality* of the crew, so which rock the generator put at
            // index 10 is a confound: T-62's log-normal field plus a widened
            // `Band Empty` floor made that particular world barren, and the test
            // failed on "a single miner must extract something" — a true
            // statement about a dead rock and nothing at all about crews.
            {
                let d = sim.world.density.get_mut(outpost).unwrap();
                for b in Basic::ALL {
                    d.set(b, Kilotons::new(1.0));
                }
            }
            let before = sim.world.density.get(outpost).unwrap().total_mass().kilotons();
            // A crew is just entities on the books; what they extract is what
            // this test is about, so they need no voyage.
            let hulls: Vec<Entity> = (0..crew).map(|_| sim.world.spawn()).collect();
            sim.mine_crew.insert((0, outpost.0), hulls);
            sim.sys_mining_tick(outpost);
            before - sim.world.density.get(outpost).unwrap().total_mass().kilotons()
        };

        let cfg = SimConfig::new(3);
        let one = extracted(1);
        assert!(one > 0.0, "a single miner must extract something");

        // **More crew is more ore, and each one is worth less than the last.**
        // Both halves matter: monotone is what makes a crew worth sending,
        // sublinear is what stops the answer being "always send more".
        let (two, three) = (extracted(2), extracted(3));
        assert!(two > one && three > two, "crew must be monotone: {one} {two} {three}");
        assert!(two < 2.0 * one, "two miners must be worth less than twice one: {}", two / one);
        assert!(three - two < two - one, "the marginal miner must be worth less than the last");

        // The exponent is exactly what β says, on a body with veins to spare.
        // 3 kt of ore reads well above `Band I`, so `N` is not the binding
        // constraint at these crew sizes and the pure `n^β` shows through.
        let want = transcendental::pow(2.0, cfg.crowding_beta);
        assert!((two / one - want).abs() < 1e-9, "two miners: {} want {want}", two / one);

        // **And a body saturates at its own vein count, not at a crew size.**
        // That is the whole of §4.2: a bare `n^β` would crowd every rock
        // identically and nobody would ever put a large crew anywhere.
        let deposit = Kilotons::new(3.0);
        let n_veins = veins(deposit, &cfg);
        let full = n_veins.ceil() as usize;
        assert!(
            (extracted(full) - extracted(full * 4)).abs() < 1e-9,
            "past `N` the rock binds, not the crew: {} vs {}",
            extracted(full),
            extracted(full * 4)
        );
        // **A degenerate config must produce an absurd number, not a divergent
        // one** (design law #16). `veins_per_band < 1` makes `powf` of a
        // negative exponent blow up, and the result is divided by — so an
        // infinity here is a NaN one subtraction later, in replicated state,
        // with no reproducer.
        let mut bad = SimConfig::new(3);
        bad.veins_per_band = 0.0;
        for whole_band in [0.0, 1.0, 4.0] {
            let mass = units::Kilotons::at_band(Band::new(whole_band));
            let n = veins(mass, &bad);
            assert!(n.is_finite() && n >= 1.0, "degenerate veins_per_band gave {n} at Band {whole_band}");
            assert!(crowding_factor(3.0, mass, &bad).is_finite(), "crowding diverged at Band {whole_band}");
        }

        // A full crew takes exactly `ε` of the body — the normalization that
        // keeps a rich seam finite (`crowding_factor`, R-IND19).
        // Three colors at 1 kt each — the same body `deposit` names above.
        let before = deposit.kilotons();
        assert!(
            (extracted(full) / before - cfg.outpost_mining_fraction).abs() < 1e-9,
            "a full crew must take ε of the body, took {}",
            extracted(full) / before
        );
    }

    #[test]
    fn combat_acceleration_is_untouched_by_the_dry_mass_rebasing() {
        // `Combatant::max_accel` divides thrust by dry mass, and thrust is
        // defined as thrust-to-mass × dry mass, so the re-basing cancels
        // exactly. This is why R-O57/R-O58 need no combat re-certification —
        // pinned so a future change to `hull_base_thrust` cannot quietly break
        // the laser-vs-missile balance.
        let mut cfg = SimConfig::new(1);
        for hull in
            [HullType::LimitedSystems, HullType::MediumSystems, HullType::GeneralSystems, HullType::RapidOffensive]
        {
            let a = hull_base_thrust(hull, &cfg) / hull_dry_mass(hull, &cfg).kilotons();
            cfg.general_vehicle_cost = 17.0; // any scale at all
            let b = hull_base_thrust(hull, &cfg) / hull_dry_mass(hull, &cfg).kilotons();
            cfg.general_vehicle_cost = 1.0;
            assert!((a - b).abs() < 1e-12, "{hull:?}: empty accel must not depend on the mass scale");
        }
    }

    #[test]
    fn roster_unlocks_are_idempotent_and_deterministically_ordered() {
        let mut r = Roster::default();
        assert!(r.is_empty());
        r.unlock(HullType::MediumSystems, Class::Unnamed);
        r.unlock(HullType::LimitedSystems, Class::Meadow);
        r.unlock(HullType::LimitedSystems, Class::Meadow); // repeat is a no-op
        assert_eq!(r.len(), 2, "unlocking twice must not duplicate");
        assert!(r.has(HullType::LimitedSystems, Class::Meadow));
        assert!(r.has_hull(HullType::MediumSystems));
        assert!(!r.has_hull(HullType::GeneralOffensive));
        assert_eq!(r.class_for(HullType::LimitedSystems), Some(Class::Meadow));
        assert_eq!(r.class_for(HullType::GeneralSystems), None);
        // Sorted, so iteration is stable across runs — Design is per-player
        // state the balancer compares, and an unstable order would break that.
        let mut sorted = r.designs().to_vec();
        sorted.sort();
        assert_eq!(r.designs(), &sorted[..]);
    }

    #[test]
    fn seats_start_with_one_unarmed_design() {
        // **T-121 — and this contradicts R-O42 / standing-layer §7.1**, which
        // ratified LSV(Meadow) + LCV(Tor). The Contact family is the armed
        // family now and `TIER0[15]` is its only key, so seeding an LCV would
        // hand every seat the thing that card is meant to sell.
        //
        // §7.1's own argument survives the change and is better served by it:
        // the opening roster exists to make every empire's fleet look
        // identical at range, so that inscrutability early is structural
        // rather than bought. One design does that more completely than two.
        let galaxy = test_galaxy(3, 1);
        let sim = Simulation::with_baseline(galaxy, test_cfg(1));
        for p in 0..3 {
            let r = sim.world.roster.get(sim.player_entity[p]).expect("every seat has a roster");
            assert_eq!(r.len(), 1, "seat {p} roster should hold exactly the one seeded design");
            assert!(r.has(HullType::LimitedSystems, Class::Meadow));
            assert!(!r.has_hull(HullType::MediumSystems), "MSV must not be unlocked at start");
            assert!(!r.has_hull(HullType::LimitedContactVehicle), "the armed family is the Warfare card's to open");
        }
    }

    #[test]
    fn the_warfare_card_is_the_only_key_to_the_contact_family() {
        // **T-121, and it supersedes T-120's `..._is_a_price_and_not_yet_an_effect`.**
        // The default standing layer is unarmed at every role, so a seat that
        // never plays `TIER0[15]` never flies a Contact hull: survey rides
        // `LimitedSystems`, colonization rides `MediumSystems`, and the
        // colonizer ladder's upper whole Band is `GeneralSystems`.
        //
        // The card is what changes that, and this asserts both halves — that
        // the default is closed, and that the card opens it. A test asserting
        // only the second would still pass if the default were armed too,
        // which is exactly the state this landing corrected.
        let galaxy = test_galaxy(3, 1);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(1));
        let c = cards::card(cards::CardId(15)).expect("the Warfare Inscrutable slot is published");
        assert_eq!(c.tree, cards::Tree::Warfare);

        let unarmed = Doctrine::default();
        let st = crate::autopilot::Standing::of(&unarmed);
        for role in [Role::Scout, Role::Colonizer, Role::Miner] {
            let (hull, _) = st.design_for(role);
            assert!(!is_contact_hull(hull), "{role:?} rides {hull:?} by default, which is a Contact hull");
        }
        assert!(
            !st.colonizer_ladder().iter().copied().any(is_contact_hull),
            "the default colonizer ladder must be all Systems hulls"
        );

        // And the seeded roster carries no Contact design either, so the lock
        // is real the moment `enforce_roster` can be switched on (T-25).
        let r = sim.world.roster.get(sim.player_entity[0]).unwrap();
        assert!(!HullType::ALL.iter().copied().filter(|&h| is_contact_hull(h)).any(|h| r.has_hull(h)));

        // Play it: the Doctrine write moves survey and the colonizer ladder
        // onto the Contact family, and the two Design writes unlock what they
        // now ride.
        sim.apply_orders(0, &[Order { seat: PlayerId(0), card: Some(cards::CardId(15)), target: Target::None }]);
        let armed = *sim.world.doctrine.get(sim.player_entity[0]).unwrap();
        // The blockade is the card's reach into `W` (T-123), and the default
        // must not blockade — the other half of the lock.
        assert!(armed.picket_blockades && armed.picket_claims_target, "the card must write the blockade");
        assert!(armed.picket_reserve >= cards::ARMED_FRONTIER_BLOCKADERS, "and supply it");
        assert!(!Doctrine::default().picket_blockades && Doctrine::default().picket_reserve == 0);
        let st = crate::autopilot::Standing::of(&armed);
        assert_eq!(st.design_for(Role::Scout).0, HullType::LimitedContactVehicle);
        assert!(st.colonizer_ladder().contains(&HullType::GeneralContactVehicle));
        let r = sim.world.roster.get(sim.player_entity[0]).unwrap();
        assert!(r.has(HullType::LimitedContactVehicle, Class::Tor));
        assert!(r.has(HullType::GeneralContactVehicle, Class::Scarp));
        assert!(r.has(HullType::LimitedContactVehicle, Class::Cairn));

        // Every hull the armed layer now mounts must be one the card unlocked,
        // or the Design half does not cover the Doctrine half — which is the
        // failure mode `launch_survey` hit at T-116, paid for and discarded.
        for role in [Role::Scout, Role::Colonizer, Role::Miner, Role::Picket] {
            let (hull, class) = st.design_for(role);
            if is_contact_hull(hull) {
                assert!(r.has(hull, class), "{role:?} rides {hull:?}/{class:?}, which the card did not unlock");
            }
        }
    }

    fn is_contact_hull(h: HullType) -> bool {
        matches!(
            h,
            HullType::LimitedContactVehicle
                | HullType::LimitedContactUnit
                | HullType::GeneralContactVehicle
                | HullType::GeneralContactUnit
        )
    }

    #[test]
    fn enforcing_the_starting_roster_forbids_the_medium_hull_which_is_why_it_is_off() {
        // The reason `enforce_roster` defaults to false, pinned so the tradeoff
        // is not rediscovered by surprise. The colonizer and freighter ride on
        // MSV, which §7.1's starting roster does not include, and the engine has
        // no card system to unlock it — so enforcement forbids every expansion
        // build permanently. Measured over a full 4,000-year run that is 3
        // colonies and 18 vehicles against 1,183 and 4,778.
        let galaxy = test_galaxy(2, 3);
        let mut cfg = test_cfg(3);
        cfg.enforce_roster = true;
        let mut sim = Simulation::with_baseline(galaxy, cfg);

        // Seeded roster: the one Limited Systems design is buildable, and
        // nothing else is — the Medium hull the colonizer rides, and the
        // Contact hull the Warfare card opens, are both forbidden (T-121).
        assert!(sim.roster_permits(0, HullType::LimitedSystems));
        assert!(!sim.roster_permits(0, HullType::LimitedContactVehicle), "the armed family needs its card");
        assert!(!sim.roster_permits(0, HullType::MediumSystems), "MSV must be forbidden by the seeded roster");

        // Unlocking it is the only thing that changes the answer, so the gate is
        // demonstrably the roster and not something incidental.
        sim.world.roster.get_mut(sim.player_entity[0]).unwrap().unlock(HullType::MediumSystems, Class::Unnamed);
        assert!(sim.roster_permits(0, HullType::MediumSystems));

        // And with enforcement off — the shipped default — nothing is gated.
        let galaxy2 = test_galaxy(2, 3);
        let sim2 = Simulation::with_baseline(galaxy2, test_cfg(3));
        assert!(sim2.roster_permits(0, HullType::MediumSystems), "default config must not gate anything");
    }

    /// **T-74: the rate curve saturates, is monotone, and its two knobs mean
    /// what §6.3 says they mean.**
    ///
    /// `Hyades_industry.md` §6.7's test 4. Cheap, and it pins the two
    /// parameters to their stated roles so a later retune cannot quietly swap
    /// them — which matters because the tall/wide axis *is* those two knobs:
    /// Production raises `cap`, Growth and Expansion lower `half`.
    #[test]
    fn the_rate_curve_saturates_and_is_monotone() {
        let cfg = SimConfig::new(1);
        let w = cards::Works::default();
        let e = cards::Employment::Fabrication;
        let (cap, half) = (cfg.fab_cap, works_knee(&cfg));
        let rate = |infra_kt: f64| employment_rate(Price::new(infra_kt), &w, e, cap, half);

        // Zero stock, zero rate — the curve passes through the origin, so a
        // razed world fabricates nothing rather than falling back to a floor.
        assert_eq!(rate(0.0), 0.0);

        // Monotone increasing, and never past the ceiling.
        let mut prev = 0.0;
        for i in 1..400 {
            let r = rate(i as f64 * 0.01);
            assert!(r > prev, "rate must rise with the stock at {i}");
            assert!(r < cap, "rate must never reach the ceiling: {r} vs {cap}");
            prev = r;
        }

        // **`half` is the knee**: `u = half` gives exactly `cap/2`. `u` is the
        // employment's *share*, so at even allocation that is three knees of
        // total stock.
        let at_knee = rate(half * 3.0);
        assert!((at_knee - cap / 2.0).abs() < 1e-12, "u = half must give cap/2, got {at_knee}");

        // **Production raises the ceiling; Growth lowers the knee.** Both make a
        // planet faster, and they do it differently — which is the whole reason
        // one curve carries the tall/wide distinction.
        let tall = cards::Works { cap: [1.0, 3.0, 1.0], ..cards::Works::default() };
        let wide = cards::Works { half: [1.0, 0.25, 1.0], ..cards::Works::default() };
        let stock = Price::new(half * 3.0);
        let base = employment_rate(stock, &w, e, cap, half);
        let t = employment_rate(stock, &tall, e, cap, half);
        let d = employment_rate(stock, &wide, e, cap, half);
        assert!(t > base && d > base, "both routes must beat the base at the knee");

        // And they diverge where the design says: far up the stock the tall
        // route wins outright, because it moved the asymptote and the wide one
        // only got there sooner.
        let far = Price::new(half * 300.0);
        assert!(
            employment_rate(far, &tall, e, cap, half) > employment_rate(far, &wide, e, cap, half),
            "a raised ceiling must beat a lowered knee once the stock is large"
        );
    }

    /// **T-70: infrastructure is a stock of minerals; the whole Band is a reading.**
    ///
    /// It was a `Band` — a position on a ladder, stored — which is the thing
    /// `AGENTS.md` §4 says never to do: *a Band is a reading, not a second thing
    /// to store*. `Hyades_industry.md` §1.3 states the same rule for this
    /// quantity specifically, because infrastructure is **built out of
    /// minerals** and minerals are masses (L6/R-O57).
    ///
    /// Three things are pinned, and the third is the one that would have been a
    /// silent disaster:
    ///
    /// 1. standing at whole Band `n` means holding exactly what whole Band `n` costs;
    /// 2. buying a whole Band moves the stock by exactly `infra_step_price`, so the
    ///    ladder is the single source of the number rather than an increment
    ///    that happens to agree with it;
    /// 3. **the reading is taken on the *Cost* ladder, not the mass ladder.**
    ///    `Price` is kilotons, so `in_bands()` compiles and returns a completely
    ///    different whole Band — the two ladders are `^1.5` apart (R-MC15). Reading
    ///    infrastructure on the wrong one would move every development gate at
    ///    once and typecheck while doing it, which is precisely the shape of the
    ///    `K = min(hab, bio, infra)` unit error this project already paid for.
    #[test]
    fn infrastructure_is_a_stock_and_the_band_is_a_reading() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 5), test_cfg(5));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        for whole_band in 1..=4usize {
            let stock = infra_price_at_band(whole_band, &sim.config);
            let f = sim.world.factors.get_mut(home).unwrap();
            f.infra = stock;
            assert_eq!(
                infra_band_of(stock, &sim.config),
                whole_band,
                "standing at whole Band {whole_band} must read back as {whole_band}"
            );

            // Buying the next whole Band moves the stock by exactly the step price.
            let step = infra_step_price(stock, &sim.config);
            let next = infra_price_at_band(whole_band + 1, &sim.config);
            assert!(
                ((stock + step) - next).kilotons().abs() < 1e-12,
                "whole Band {whole_band} + step must land on whole Band {}: {} vs {next}",
                whole_band + 1,
                stock + step
            );
        }

        // **The two ladders are different, and the type is what keeps them
        // apart.** This is an assertion that the wrong reading is *available*
        // and wrong — the compile-time guard is the `Scale` marker, and this is
        // the runtime evidence that it is load-bearing rather than decorative.
        let stock = infra_price_at_band(2, &sim.config);
        let on_cost = stock.band_from(cost_anchor(&sim.config));
        let on_mass = stock.on_scale::<units::Mass>().in_bands();
        assert!(
            (on_cost.bands() - on_mass.bands()).abs() > 0.1,
            "the same kilotons must read a different whole Band on each ladder: {on_cost} vs {on_mass}"
        );
    }

    /// **Why T-70 came out bit-identical, which was not the prediction.**
    ///
    /// `Hyades_industry.md` §6.7 predicted stage 3 would be neutral; §6.8 then
    /// argued it could not be, because storing the stock moves the rounding out
    /// of exact Band-space addition (`infra.up(1.0)`) and into a `ln` round trip
    /// (`band_from(infra_price_at_band(n))`), and those differ in the last bits. The
    /// arithmetic half of that is true. The conclusion was wrong, and the guard
    /// run said so: colony-years came back **identical to the decimal** on both
    /// seeds.
    ///
    /// The mechanism is that **infrastructure reaches every live decision
    /// through an integer**, so a difference of ~1e-12 in the Band reading is
    /// washed out before it can change anything:
    ///
    /// - `infra_band_of` **rounds**, and it is what `infra_step_price` and
    ///   `mineral_pressure_of` are built on — every pricing path.
    /// - `BaselineAutopilot::rank` does not read infrastructure at all. It
    ///   scores `k_potential`, minerals and position.
    /// - The one continuous reader is `deepen_headroom = k_potential − infra`,
    ///   and that branch is **cold at the shipped `reinvest_bias = 0.5`** —
    ///   R-O68 first measured it dead on a units fault, and closing that fault
    ///   left it cold for a *price* reason instead (R-O85): the crossover sits
    ///   at `b` between 0.96 and 0.98, so the reader is live in principle and
    ///   never consulted in practice.
    ///
    /// So this test pins the actual invariant rather than the lucky number: the
    /// two representations disagree in the Band, agree in the whole Band, and
    /// therefore agree in the price. It survived R-O68's fix — `deepen_census`
    /// reports the whole run bit-identical below `b = 0.96` — and it is the
    /// thing that will fail if R-O85 ever prices the whole Bands low enough for that
    /// continuous reader to start deciding.
    #[test]
    fn infrastructure_reaches_every_decision_through_an_integer() {
        let sim = Simulation::with_baseline(test_galaxy(2, 5), test_cfg(5));
        let cfg = &sim.config;

        for hull in [HullType::MediumSystems, HullType::GeneralSystems] {
            // What the old code stored after founding: the Band of the hull's
            // minerals. What the new code stores: those minerals.
            let old_band = hull_cost(hull, cfg).band_from(cost_anchor(cfg));
            let new_stock = sim.founding_infra(hull);
            let new_band = new_stock.band_from(cost_anchor(cfg));
            assert_eq!(old_band.bands().to_bits(), new_band.bands().to_bits(), "founding reads identically");

            // Now climb. The old code added 1.0 in Band space; the new code
            // buys the next whole Band. These are *not* the same f64 …
            let top = BandTier::MAX_PLAYABLE.band().bands() as usize;
            let mut old = old_band;
            let mut stock = new_stock;
            while infra_band_of(stock, cfg) < top {
                old = old.up(1.0);
                stock = infra_price_at_band(infra_band_of(stock, cfg) + 1, cfg);
                let new = stock.band_from(cost_anchor(cfg));

                // … and the whole Band they round to is, which is the only thing any
                // live path reads.
                assert_eq!(
                    old.round().bands() as usize,
                    infra_band_of(stock, cfg),
                    "{hull:?}: the whole Band must agree even when the Band does not (old {old}, new {new})"
                );
                assert_eq!(
                    infra_step_price(stock, cfg).kilotons().to_bits(),
                    (infra_price_at_band(infra_band_of(stock, cfg) + 1, cfg)
                        - infra_price_at_band(infra_band_of(stock, cfg), cfg))
                    .kilotons()
                    .to_bits(),
                    "and the price follows the whole Band, not the Band"
                );
            }

            // **The one place the two representations genuinely differ, stated
            // rather than glossed.** The old Band climbed without limit — an
            // `up(1.0)` on a position has no ceiling — while the stock
            // saturates at the top playable whole Band, because the ladder does. It
            // is invisible in play, and for a reason that is checked rather
            // than assumed: deepening is gated on `infra < k_potential`, and
            // `k_potential = min(hab, bio_max)` cannot exceed the top whole Band. So
            // nothing in a shipped run ever reaches the difference.
            //
            // This is the better behavior of the two — an unbounded
            // infrastructure Band was a quantity with no meaning past `Band IV`
            // — but it is a change, and it is the reason to keep the gate.
            let over = infra_price_at_band(top + 3, cfg);
            assert_eq!(infra_band_of(over, cfg), top, "the stock saturates at the top playable whole Band");
            // The old Band had no such ceiling — `up(1.0)` on a position climbs
            // forever — which is the difference this comment exists to record.
            // It is not asserted, because an assertion about deleted code would
            // be an assertion that cannot fail.
        }
    }

    /// **T-73/§6.4: a mix card moves the color mix and never lowers the total.**
    ///
    /// `eta_works` is multiplicative on the total; `mix_w` is a *share* of that
    /// total. So the two are orthogonal **by construction**, which is what makes
    /// §5.4's rule — *move the mix, never lower the total* — enforceable in a
    /// type rather than in review. Without it the card list becomes a discount
    /// race and "shift the mix away from pure Yellow" degrades into a worse way
    /// of saying "make it cheaper".
    #[test]
    fn a_mix_card_cannot_change_the_total() {
        let sim = Simulation::with_baseline(test_galaxy(2, 5), test_cfg(5));
        let step = infra_step_price(infra_price_at_band(1, &sim.config), &sim.config);

        // Every mix a card could reach, including the sole-color `1:0:0` that
        // §5.1 allows works and forbids card costs, and degenerate weights.
        let mixes: [[f64; 3]; 6] =
            [[1.0, 1.0, 1.0], [4.0, 2.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [5.0, 4.0, 3.0], [1e-6, 1.0, 1e6]];
        for m in mixes {
            let w = cards::Works { mix_w: m, ..cards::Works::default() };
            let bill = works_bill(step, &w);
            let total: Price = bill.iter().fold(Price::ZERO, |a, &b| a + b);
            assert!(
                (total - step).kilotons().abs() < 1e-12,
                "mix {m:?} changed the bill: {total} against a step of {step}"
            );
            for b in bill {
                assert!(b >= Price::ZERO, "mix {m:?} produced a negative color share");
            }
        }

        // And efficiency is the *other* axis: `eta_works` moves the total and
        // leaves the split alone.
        let base = works_bill(step, &cards::Works::default());
        let eff = cards::Works { eta_works: 2.0, ..cards::Works::default() };
        let bill = works_bill(step, &eff);
        let total: Price = bill.iter().fold(Price::ZERO, |a, &b| a + b);
        assert!((total - step * 0.5).kilotons().abs() < 1e-12, "eta_works must halve the bill, got {total}");
        // **The split is unchanged** — asserted as *shares*, not as three equal
        // numbers. The identity mix is `3:2:1` Y:C:M and never was even, so an
        // equality test here would have been checking the old placeholder
        // rather than the invariant.
        for i in 0..3 {
            let (a, b) = (bill[i] / total, base[i] / (base.iter().fold(Price::ZERO, |a, &b| a + b)));
            assert!((a - b).abs() < 1e-12, "an efficiency card must not move the mix: share {i} went {b} -> {a}");
        }
    }

    /// **T-73: a color-poor center cannot buy the whole Band, however rich it is.**
    ///
    /// This is the whole point of the stage, and the thing no total-based
    /// affordability test can express. `Minerals::try_spend_total` debits
    /// *proportional to holdings*, so before this a bank of pure Cyan could buy
    /// anything; now a bill naming Yellow needs Yellow. That is §5.1's *"the
    /// mechanism that makes the galaxy's mineral distribution bite on
    /// development"* — and T-62 made the field log-normal, so which colors a
    /// homeworld sits near is an enormous fact that until now went almost
    /// entirely unexpressed.
    ///
    /// Both halves are asserted, because only the pair is meaningful: the poor
    /// center is refused, and a center with the *same total* spread across the
    /// colors the bill names is not.
    #[test]
    fn a_color_poor_center_cannot_buy_the_whole_band() {
        let step = Price::new(9.0);
        let works = cards::Works::default(); // even thirds: 3.0 of each
        let bill = works_bill(step, &works);

        // A hundred times the bill, and all the wrong color.
        let hoard = Minerals { cyan: 900.0, ..Default::default() };
        assert!(!can_pay_bill(&hoard, &bill), "a pure-Cyan hoard must not buy a bill that names Magenta and Yellow");

        // Exactly the bill, in the proportions the bill actually names — which
        // is `3:2:1` Y:C:M since the default mix was ratified, not even thirds.
        let mut spread = Minerals {
            cyan: bill[0].kilotons(),
            magenta: bill[1].kilotons(),
            yellow: bill[2].kilotons(),
            ..Default::default()
        };
        assert!(can_pay_bill(&spread, &bill), "exactly the bill, in the right colors, must pay");
        assert!(spread.basic_total() < hoard.basic_total(), "and it is the *poorer* bank that can afford it");

        // Paying takes each color's share and nothing else.
        pay_bill(&mut spread, &bill);
        assert!(spread.basic_total().kilotons().abs() < 1e-9, "the bill should have emptied it exactly");

        // A sole-color work — `1:0:0`, which §5.1 allows works and forbids card
        // costs — is payable only by an empire that has that color.
        let yellow_only = cards::Works { mix_w: [0.0, 0.0, 1.0], ..cards::Works::default() };
        let y_bill = works_bill(step, &yellow_only);
        assert!(!can_pay_bill(&hoard, &y_bill), "Production's route is closed to a Yellow-poor empire");
        let yellow = Minerals { yellow: 9.0, ..Default::default() };
        assert!(can_pay_bill(&yellow, &y_bill), "and open to one that has Yellow");
    }

    /// **T-68: build time tracks mass, and the two ladders are one ladder.**
    ///
    /// `build_years` was flat at 10.0, so a Limited hull and a General hull took
    /// the same ten years across a **50x** mass ratio — which made the yard
    /// blind to what it was making and gave a General hull no temporal cost at
    /// all. `t_build = t_lead + m / F_slip` (`Hyades_industry.md` §3.2), and
    /// because dry mass *is* mineral cost (R-O57) there is no second ladder to
    /// keep in step.
    ///
    /// Pins the **approved starting schedule** of §3.3 — 2.2 / 3.0 / 12.0 yr —
    /// which is where the design wants it: a scout is a season's work, a
    /// colonizer is quick enough to spam, and a General hull is a twelve-year
    /// commitment an opponent has time to notice and answer. These are approved
    /// values, **not MC-ratified**; the name says placeholder and so does §3.3.
    ///
    /// **Since T-69 the schedule is a floor rather than a reading.** Slips
    /// divide a yard's throughput, so those three numbers are `t_lead +
    /// m/F_slip` — the limit an arbitrarily industrialised yard descends
    /// toward and never reaches. What T-74 pins here instead is the *anchor*:
    /// a whole Band-I center with default doctrine fabricates at exactly the flat
    /// rate T-68 and the mining model shipped, so the rate curve pivots about
    /// a configuration that was already ratified.
    #[test]
    fn build_time_is_lead_plus_mass_over_throughput() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 5), test_cfg(5));
        // **T-74 made `t_build` a property of the yard, so the schedule needs a
        // yard to be read at — and the one it holds at is the anchor.** A center
        // standing at whole Band I with default doctrine sits exactly on the knee of
        // the rate curve, where a berth runs at `fab_cap / 2`. Since R-O88 that
        // is a *per-berth* statement and `fab_cap` is the per-berth ceiling, so
        // §3.3's approved schedule reads off this one constant directly.
        let yard = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        {
            let f = sim.world.factors.get_mut(yard).unwrap();
            f.infra = infra_price_at_band(1, &sim.config);
        }
        assert!(
            (sim.berth_rate(yard) - sim.config.fab_cap / 2.0).abs() < 1e-12,
            "a whole Band-I center sits on the knee, so a berth runs at half the ceiling; got {}",
            sim.berth_rate(yard)
        );
        // **§3.3's schedule is the limit, not a value any yard reaches** — T-69
        // is what made that distinction real. Before slips, `t_build` was
        // `t_lead + m/F` and a whole Band-I center hit 2.2 / 3.0 / 12.0 on the nose.
        // Slips divide the throughput, so the table is now the **asymptote**
        // the curve descends toward and every real yard sits above it. Assert
        // the schedule as what it is — the two constants, composed — and assert
        // separately that a yard approaches it without arriving.
        for (hull, want) in
            // **Moved by T-96**, and correctly: `t_build` tracks hull mass, and a
            // hull now masses its drive as well as its shell. ~~2.2 / 3.0 /
            // 12.0~~ — a bigger engine is more to fabricate, and the General
            // hull's is the biggest because drive scales with the hold.
            [
                (HullType::LimitedSystems, 2.2010),
                (HullType::MediumSystems, 3.0921),
                (HullType::GeneralSystems, 15.1544),
            ]
        {
            let m = hull_cost(hull, &sim.config).on_scale::<units::Mass>().kilotons();
            let limit = sim.config.build_lead_years + m / sim.config.fab_cap;
            assert!((limit - want).abs() < 1e-3, "{hull:?} floor is {limit} yr, schedule says {want}");
            let got = sim.build_time(yard, hull_cost(hull, &sim.config));
            assert!(got > want, "{hull:?} builds in {got} yr, under its own floor {want}");
        }

        // **The lead time is a floor and the mass term is strictly monotone.**
        // Asserted as properties rather than as three more numbers, so a
        // ratification of either constant cannot quietly invert the ordering the
        // observation model leans on — a big hull must stay a long, visible
        // commitment (§3.2).
        assert!((sim.build_time(yard, Price::ZERO) - sim.config.build_lead_years).abs() < 1e-12);
        let (l, m, g) = (
            sim.build_time(yard, hull_cost(HullType::LimitedSystems, &sim.config)),
            sim.build_time(yard, hull_cost(HullType::MediumSystems, &sim.config)),
            sim.build_time(yard, hull_cost(HullType::GeneralSystems, &sim.config)),
        );
        assert!(l < m && m < g, "time must order like mass: {l} {m} {g}");

        // And it is one expression over every order, not a hull table: an
        // infrastructure whole Band costs minerals, minerals are mass, so a whole Band has a
        // build time by the same rule. `Infra I` is priced as a Medium hull
        // (R-O80), so it takes a Medium hull's time.
        // **Against the shell, since T-96**: a Medium *hull* now masses its drive
        // too, so it takes longer than the whole Band its shell prices at. The rule
        // being pinned is that `build_time` is a pure function of mass with no
        // hull table in it, and that is what equal masses giving equal times
        // says.
        let shell = hull_shell_mass(HullType::MediumSystems, &sim.config).on_scale::<units::Cost>();
        assert!(
            (sim.build_time(yard, infra_price_at_band(1, &sim.config)) - sim.build_time(yard, shell)).abs() < 1e-9,
            "equal masses must take equal time, whatever the order is for"
        );
        assert!(m > sim.build_time(yard, shell), "a hull with a drive in it takes longer than its bare shell");
    }

    /// **The soft floor is the whole point of §3.2, so pin the floor and not the
    /// formula** (T-69).
    ///
    /// `slips` exists so that industry buys *concurrency* and never a faster
    /// single hull. That claim is exactly `t_build ≥ t_lead + m / F_slip` for
    /// every yard, however rich — equivalently, per-berth throughput stays
    /// strictly *under* `F_slip` and climbs toward it. The reciprocal is what
    /// makes it easy to get backwards, and getting it backwards is not a
    /// cosmetic error: dropping the `1 +` from `slips` lets a whole Band-II center
    /// build a Medium hull in 2.55 yr against a 3.0 yr floor, which deletes the
    /// design property while still passing any number-by-number schedule test.
    /// So this asserts the inequality, and the schedule test below asserts the
    /// limit it approaches.
    #[test]
    fn industry_buys_concurrency_and_never_undercuts_the_turnaround_floor() {
        let cfg = test_cfg(3);
        let works = cards::Works::default();
        let per_slip = infra_per_slip(&cfg);
        let mass = Price::new(0.1);
        let floor = cfg.build_lead_years + mass.on_scale::<units::Mass>().kilotons() / cfg.fab_cap;

        // Sweep across many multiples *and* straddle each one, because a
        // boundary is where an off-by-one in `floor` would hide.
        let mut last_slips = 0usize;
        for step in 0..400 {
            let u = per_slip * (step as f64) * 0.125;
            let n = slips(u, &cfg);
            assert!(n >= 1, "a center always has a berth, u={u} gave {n}");
            assert!(n >= last_slips, "concurrency must not fall as the stock rises at u={u}");
            last_slips = n;
        }
        // **Concurrency is unbounded in the stock — that is the "build wide"
        // axis, and until R-O88 it was closed at two berths** because `slips`
        // read a rate the MM curve bounds. Asserted across six orders of
        // magnitude, which is the span the old form was flat over.
        let s_of =
            |stock: f64| slips(employment_stock(Price::new(stock), &works, cards::Employment::Fabrication), &cfg);
        assert!(s_of(1.0e3) > s_of(1.0), "the axis must open with the stock");
        assert!(s_of(1.0e6) > s_of(1.0e3), "and keep opening — R-O88");

        // **The turnaround floor is the other half and it still holds.** A
        // berth's rate saturates at `fab_cap` without reaching it, so a hull
        // never builds faster than `t_lead + m / fab_cap` however rich the yard.
        for step in 1..400 {
            let stock = Price::new(per_slip * (step as f64) * 0.5);
            let r = employment_rate(stock, &works, cards::Employment::Fabrication, cfg.fab_cap, works_knee(&cfg));
            assert!(r < cfg.fab_cap, "a berth reaches its ceiling at stock {stock:?}: {r}");
            let t = cfg.build_lead_years + mass.on_scale::<units::Mass>().kilotons() / r;
            assert!(t > floor, "a hull built in {t} yr undercuts the {floor} yr floor at stock {stock:?}");
        }

        // Read through `build_time`, since that is what the rest of the engine
        // sees: strictly above the floor at every whole Band, and monotonically
        // approaching it as the yard grows.
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), test_cfg(3));
        let yard = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let mut prev = f64::INFINITY;
        for whole_band in 1..=4 {
            {
                let f = sim.world.factors.get_mut(yard).unwrap();
                f.infra = infra_price_at_band(whole_band, &sim.config);
            }
            // **Staffed for the whole Band it stands at** (T-125: staffing is on by
            // default). The claim is about the stock-to-rate curve of a worked
            // yard; a richer yard with the same people is an understaffed one,
            // which is `u`'s question and not this test's.
            let band = sim.world.factors.get(yard).unwrap().infra_band(&sim.config);
            sim.world.population.insert(yard, Kilotons::at_band(band));
            assert!(
                (sim.staffing(yard) - 1.0).abs() < 1e-9,
                "the yard must be fully staffed at whole Band {whole_band}"
            );
            let t = sim.build_time(yard, mass);
            assert!(t > floor, "whole Band {whole_band} builds in {t} yr, under the floor {floor}");
            assert!(t < prev, "a richer yard must not turn a hull around more slowly: {prev} -> {t}");
            prev = t;
        }
        assert!(prev < floor * 1.35, "four whole Bands should be well down the curve, got {prev} against {floor}");
    }

    /// **A yard with slips uses them** (T-69).
    ///
    /// Concurrency that is bought and not spent is worse than no concurrency at
    /// all: `slips` divides a yard's throughput among its berths, so a decision
    /// that commits one build and returns leaves the extra berths idle *and*
    /// the occupied one running at a fraction of the rate. That is all of the
    /// cost and none of the benefit, and it would have measured as a clean
    /// regression with a completely wrong mechanism attached.
    ///
    /// Asserted against [`Simulation::free_berths`] rather than against the
    /// number 2, so it keeps meaning the same thing if `fab_cap` or the berth
    /// anchor is ratified — and it caught R-O88's own landing, where reading the
    /// berth count off the *rate* instead of the stock gave 6 where the yard had
    /// 2.
    #[test]
    fn a_rich_yard_fills_every_berth_it_has_in_one_decision() {
        let galaxy = test_galaxy(2, 13);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(13));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        {
            let f = sim.world.factors.get_mut(home).unwrap();
            f.infra = infra_price_at_band(1, &sim.config);
        }
        let berths = sim.free_berths(home);
        assert!(berths >= 2, "the anchor must give a whole Band-I yard more than one berth, got {berths}");

        // Enough minerals that affordability cannot be what stops it.
        {
            let bank = sim.held_at_mut(home).unwrap();
            bank.cyan = 5_000.0;
            bank.magenta = 5_000.0;
            bank.yellow = 5_000.0;
        }
        sim.sys_build_decision(home);
        let filled = sim.world.berths.get(home).map(|b| b.len()).unwrap_or(0);
        assert_eq!(filled, berths, "a yard with {berths} berths and money committed {filled} builds");

        // And it stops there rather than looping past its capacity.
        let t0 = sim.clock;
        sim.sys_build_decision(home);
        assert_eq!(sim.world.berths.get(home).map(|b| b.len()).unwrap_or(0), berths, "a full yard must commit nothing");
        assert_eq!(sim.clock, t0, "the decision must not advance the clock");
    }

    /// **The decision cadence is the build cadence, not the economy's (R-O69).**
    ///
    /// A center that commits a build occupies its yard for the **order's own**
    /// `t_build` and decides again the moment it clears — not at the next
    /// `cycle_years` economy tick. That was the largest single throttle on the
    /// expansion loop: measured beforehand, the median funded build fired at
    /// 5.5x the price of what it bought.
    ///
    /// Since T-68 the occupancy is `t_lead + m / F_slip` rather than a flat
    /// constant, so this asserts the **relation** — the yard is held for
    /// exactly as long as the mass that was committed takes — which is what
    /// keeps it honest when the two constants are eventually ratified.
    ///
    /// This pins the structural property rather than a number, so it survives
    /// retuning either constant: **a busy yard is skipped by the economy tick,
    /// and a decision is pending for when it clears.**
    #[test]
    fn a_committed_build_occupies_the_yard_and_schedules_its_own_next_decision() {
        let galaxy = test_galaxy(2, 11);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(11));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        // A homeworld with minerals to burn will commit something. The log is
        // on so the assertion can read *what it spent* rather than assume which
        // order a rich homeworld picks (`logging_does_not_affect_outcomes`).
        sim.set_log_filter(LogFilter::none().with(crate::log::LogCategory::Production));
        sim.held_at_mut(home).unwrap().cyan = 500.0;
        assert_eq!(sim.world.berths.get(home).map(|b| b.len()).unwrap_or(0), 0, "yard starts free");

        sim.sys_build_decision(home);
        let Some(&done) = sim.world.berths.get(home).and_then(|b| b.first()) else {
            panic!("a center with 500 minerals and a live frontier must commit something");
        };
        // Whatever it chose, the yard is held for that order's build time — and
        // the mass is readable from the log rather than assumed, so this does
        // not quietly re-encode which order a rich homeworld picks.
        let committed = sim
            .log()
            .iter()
            .filter_map(|r| match r.event {
                LogEvent::BuildApplied { cost, .. } => Some(Price::new(cost)),
                _ => None,
            })
            .last()
            .expect("a committed build logs what it spent");
        assert!(
            (done - (sim.clock + sim.build_time(home, committed))).abs() < 1e-9,
            "the yard is held for t_build({committed}), got {done} at clock {}",
            sim.clock
        );
        assert!(done > sim.clock + sim.config.build_lead_years, "and never less than the lead time");

        // The economy tick must not decide over a busy yard — that would be the
        // cadence sneaking back in through the other door.
        let before = sim.held_at(home).unwrap().basic_total();
        sim.sys_production_tick(home);
        let after = sim.held_at(home).unwrap().basic_total();
        assert!(after >= before, "an occupied yard must not have spent again: {before} -> {after}");
        assert!(
            sim.world.berths.get(home).map(|b| !b.is_empty()).unwrap_or(false),
            "the economy tick must not clear the yard"
        );

        // And the decision that clears it is scheduled, not waited for.
        assert!(
            sim.queue.iter().any(|e| matches!(e.0.kind, EventKind::BuildDecision { center } if center == home)),
            "no BuildDecision pending for the busy center"
        );
    }

    #[test]
    fn population_growth_is_paid_for_out_of_biosphere() {
        // L6, amended: population is no longer an exception to mass
        // conservation. Every kiloton of people is a kiloton of biosphere that
        // stopped being biosphere, so **population mass + biomass** is
        // invariant across a growth step once regrowth is switched off.
        //
        // Note what is conserved and what is not: the invariant is over
        // *masses*, `KT(pop) + biomass`. `pop + biomass` — the old assertion —
        // is a Band added to a mass and was only ever "conserved" because the
        // engine drew a Band increment out of a kiloton stock.
        let galaxy = test_galaxy(2, 5);
        let mut cfg = test_cfg(5);
        cfg.biosphere_regen_rate = 0.0; // isolate the exchange from the regrowth
        let mut sim = Simulation::with_baseline(galaxy, cfg);
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let bio_max = Band::new(4.0).in_kilotons();
        let pop0 = Kilotons::at_band(Band::new(1.0));
        let biomass = bio_max;
        sim.world
            .factors
            .insert(home, Factors::new(Band::new(4.0), biomass, bio_max, infra_price_at_band(4, &sim.config)));
        *sim.world.population.get_mut(home).unwrap() = pop0;

        let before = pop0 + sim.world.factors.get(home).unwrap().biomass;
        sim.sys_production_tick(home);
        let f = sim.world.factors.get(home).unwrap();
        let pop = *sim.world.population.get(home).unwrap();

        assert!(pop > pop0, "population should have grown, got {pop:?}");
        assert!(f.biomass < biomass, "biosphere should have been drawn down, got {}", f.biomass);
        let after = pop + f.biomass;
        assert!((after.kilotons() - before.kilotons()).abs() < 1e-9, "mass not conserved: {before:?} -> {after:?}");
    }

    /// **T-67: razing infrastructure must not move `K`.** This is what the
    /// amendment bought, so it is asserted rather than assumed — and it is the
    /// precondition for every card that attacks industry, because while
    /// infrastructure sat inside `K` an industrial strike drove the population
    /// below its ceiling and T-64's logistic answered with a crash.
    #[test]
    fn razing_infrastructure_does_not_move_the_ceiling() {
        let bio_max = Band::new(3.0).in_kilotons();
        let developed = Factors::new(Band::new(4.0), bio_max, bio_max, Price::new(10.0));
        let mut razed = developed;
        razed.infra = Price::ZERO;

        assert_eq!(developed.k(), razed.k(), "K must not depend on infrastructure");
        assert_eq!(developed.k(), Band::new(3.0), "and it is min(hab, bio_max) — here the biosphere");

        // The ceiling still moves for the two factors that *are* a world's
        // capacity to hold people, which is where the crash is wanted.
        let mut cratered = developed;
        cratered.set_bio_max(Band::new(1.0).in_kilotons());
        assert_eq!(cratered.k(), Band::new(1.0), "a biosphere strike still lowers K");
        let mut poisoned = developed;
        poisoned.set_hab(Band::new(0.5));
        assert_eq!(poisoned.k(), Band::new(0.5), "and so does a habitability strike");
    }

    /// The unit fix, stated as behavior: eating the biosphere must not lower
    /// the world's ceiling. Under `K = min(hab, bio, infra)` a drawn-down
    /// standing stock cut `K` directly — a mass compared against two levels —
    /// and the population it could hold fell with it.
    #[test]
    fn drawing_the_biosphere_down_does_not_lower_the_ceiling() {
        let bio_max = Band::new(4.0).in_kilotons();
        let full = Factors::new(Band::new(4.0), bio_max, bio_max, Price::new(10.0));
        let mut razed = full;
        razed.biomass = bio_max * 0.01; // ecology in ruins, ceiling untouched

        assert_eq!(full.k(), razed.k(), "K must not depend on the standing stock");
        assert_eq!(full.k(), Band::new(4.0));

        // The *ceiling* moves only when the pristine biosphere does — which is
        // what makes an ecological strike durable rather than momentary.
        // Through the setter, which is the only sanctioned write: `k_potential`
        // reads a cached Band reading of `bio_max` (R-O70), and a card that
        // craters an ecology by assigning the field directly would leave the
        // ceiling reading the old world.
        let mut cratered = full;
        cratered.set_bio_max(Band::new(1.5).in_kilotons());
        // Within the reading's bound (T-129: the Band reading is approximate,
        // 3e-7 Band), and the mass the ceiling admits is the new pristine mass
        // exactly.
        assert!((cratered.k().bands() - 1.5).abs() < 3e-7, "K reads {}", cratered.k());
        assert_eq!(cratered.k_mass(), Band::new(1.5).in_kilotons());
    }

    #[test]
    fn biosphere_regrows_toward_its_pristine_ceiling_but_never_past_it() {
        let galaxy = test_galaxy(2, 6);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(6));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        // A cratered ecology: standing mass far below the pristine ceiling.
        //
        // Infrastructure is held at zero so `K == 0` and nothing grows. That
        // isolates the question the test is asking — *does a razed biosphere
        // come back* — from the one it is not: with a live `K` the population
        // simply outruns the regrowth and eats the recovery as it happens,
        // which is correct behavior and a different test.
        let bio_max = Band::new(4.0).in_kilotons();
        let start = bio_max * 0.125;
        sim.world.factors.insert(home, Factors::new(Band::new(4.0), start, bio_max, Price::ZERO));
        *sim.world.population.get_mut(home).unwrap() = units::POPULATION_SEED_FLOOR;

        let mut last = start;
        for _ in 0..40 {
            sim.sys_production_tick(home);
            let bio = sim.world.factors.get(home).unwrap().biomass;
            assert!(bio.kilotons() <= bio_max.kilotons() + 1e-9, "biosphere exceeded its ceiling: {bio:?}");
            last = bio;
        }
        assert!(last > start, "a razed biosphere should recover over time, got {last:?}");
    }

    #[test]
    fn a_dead_biosphere_stays_dead_when_doctrine_zeroes_regrowth() {
        // The hostile-card case: reducing regen to zero makes the wound durable
        // rather than momentary.
        let galaxy = test_galaxy(2, 7);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(7));
        let pe = sim.player_entity[0];
        sim.world.doctrine.get_mut(pe).unwrap().biosphere_regen_bonus = 0.0;
        let home = sim.world.player_info.get(pe).unwrap().home;
        sim.world
            .factors
            .insert(home, Factors::new(Band::new(4.0), Kilotons::ZERO, Band::new(4.0).in_kilotons(), Price::new(10.0)));
        *sim.world.population.get_mut(home).unwrap() = units::POPULATION_SEED_FLOOR;

        for _ in 0..20 {
            sim.sys_production_tick(home);
        }
        assert_eq!(
            sim.world.factors.get(home).unwrap().biomass,
            Kilotons::ZERO,
            "regen_bonus=0 must leave the biosphere dead"
        );
    }

    /// A population with no biomass to eat stalls; it does not go negative, and
    /// it does not conjure people. This is the constraint that used to be
    /// expressed as `K` collapsing.
    #[test]
    fn growth_stalls_when_the_biosphere_cannot_pay_for_it() {
        let galaxy = test_galaxy(2, 7);
        let mut cfg = test_cfg(7);
        cfg.biosphere_regen_rate = 0.0;
        let mut sim = Simulation::with_baseline(galaxy, cfg);
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        sim.world
            .factors
            .insert(home, Factors::new(Band::new(4.0), Kilotons::ZERO, Band::new(4.0).in_kilotons(), Price::new(10.0)));
        *sim.world.population.get_mut(home).unwrap() = Kilotons::at_band(Band::new(2.0));

        for _ in 0..10 {
            sim.sys_production_tick(home);
        }
        let pop = *sim.world.population.get(home).unwrap();
        let f = sim.world.factors.get(home).unwrap();
        assert!(pop.band().bands() <= 2.0 + 1e-9, "grew on an empty biosphere: {pop:?}");
        assert!(f.biomass >= Kilotons::ZERO, "biomass went negative: {:?}", f.biomass);
        // `K` is untouched by the starvation — the ceiling is a Band, the
        // shortfall is a rate.
        assert_eq!(f.k(), Band::new(4.0));
    }

    /// **T-56 stage 4: a colony seeded above its carrying capacity crashes
    /// *below* it, and that is why a bigger colony ship does not pay.**
    ///
    /// Stage 4b made a colony ship's seed the Band its hold masses, so a
    /// General hull founds at `Band II` where a Medium founds at `Band I`. On
    /// the four-seed bed that is **−5.9%** colony-years with the colony *count*
    /// identical on every seed, and the ablation that isolates it — a `Band II`
    /// seed at a Medium hull's price — is **−2.6%**. Seed depth is not merely
    /// worthless; it is harmful even when nearly free, so the General hull's
    /// price is not what killed it.
    ///
    /// The mechanism is here, and it is not the `clamp` that first looked
    /// guilty. `sys_production_tick` grows population by the **discrete**
    /// logistic `s + r·s·(1 − s/K)`, whose growth term goes strongly negative
    /// above `K` — at `r = 0.873` a population at `2K` does not settle back to
    /// `K`, it overshoots to `0.25K` in one step. The `clamp` bounds the top
    /// only.
    ///
    /// And the `K` that matters is **1.0, not the mature 1.43**: a founding
    /// colony gets `infra = Band I`, and `K = min(hab, bio_max, infra)`. So
    /// every Band of seed above the first is not just wasted, it is a
    /// population crash on the colony's first tick.
    ///
    /// **R-O75 (new, open):** whether the discrete logistic should be replaced
    /// by one that cannot overshoot downward (a saturating step, or the
    /// closed-form solution over the interval). It is a real modeling artifact
    /// — nothing in the design says an overfull world should lose three
    /// quarters of its people in fifty years — but it is on the hottest path in
    /// the engine and every ratified growth number was measured with it, so it
    /// is recorded rather than changed here.
    #[test]
    fn a_colony_seeded_above_its_capacity_crashes_below_it() {
        let galaxy = test_galaxy(2, 7);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(7));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        // A world whose *habitability* is `Band I` — so `K` is `Band I`
        // however much biomass it carries. **Set through habitability, not
        // infrastructure** (T-67): infrastructure left `K`, so the engine can
        // no longer put a population above its ceiling by founding, and the
        // overshoot is reachable only the way the design intends — by an attack
        // on habitability or biosphere. That is the whole point of the
        // amendment, and pinning the crash on a hab-limited world is what keeps
        // this test measuring the logistic rather than the old coupling.
        //
        // Plenty of biomass, so nothing here is about the mass budget.
        let founding = |sim: &mut Simulation, seed: Kilotons| {
            sim.world.factors.insert(
                home,
                Factors::new(
                    Band::new(1.0),
                    Band::new(4.0).in_kilotons(),
                    Band::new(4.0).in_kilotons(),
                    Price::new(10.0),
                ),
            );
            *sim.world.population.get_mut(home).unwrap() = seed;
            sim.sys_production_tick(home);
            *sim.world.population.get(home).unwrap()
        };
        let from_band_i = founding(&mut sim, Kilotons::at_tier(BandTier::I));
        let from_band_ii = founding(&mut sim, Kilotons::at_tier(BandTier::II));

        // A `Band I` seed sits exactly at `K` and stays there.
        assert!(
            (from_band_i.band().bands() - 1.0).abs() < 1e-9,
            "a Band I seed should rest at K = Band I, got {from_band_i}"
        );
        // A `Band II` seed is **31.6x** its world's ceiling and sheds most of
        // that in one tick: 31.62 kt -> 8.88 kt, a 72% die-off in five years.
        let excess_before = Kilotons::at_tier(BandTier::II) - from_band_i;
        let excess_after = from_band_ii - from_band_i;
        assert!(
            excess_after < excess_before * 0.35,
            "a population far above its ceiling must collapse toward it, not drift: {from_band_ii} against a \
             ceiling of {from_band_i}, from {}",
            Kilotons::at_tier(BandTier::II)
        );
        // **And it must not go below.** This is the half T-94 changed, and it
        // is the assertion worth having: the old Euler step overshot to *zero*
        // here, which is not the model — `dx/dt = r·x·(1 − x/K)` has a fixed
        // point at `K` and approaches it from above monotonically. The
        // undershoot was truncation error, and its severity was a function of
        // `cycle_years`, so the outcome of an attack on a world's habitability
        // was being set by a performance knob.
        assert!(
            from_band_ii > from_band_i,
            "the approach to K is monotone from above — no undershoot: {from_band_ii} against K = {from_band_i}"
        );
    }

    /// **The `r < 2` ceiling was a property of the Euler step, not of the
    /// model** (T-94, amending design law #11).
    ///
    /// T-64 derived the bound from the conjugacy to the logistic map with
    /// `μ = 1 + r`, which period-doubles at `r = 2` — true of `x + r·x·(1 −
    /// x/K)` and of nothing else. The closed form has `e^(−rΔ) ∈ (0, 1)` for
    /// every positive `r`, so it is monotone at any rate, and the `clamp` that
    /// `AGENTS.md` §2 records as *hiding* a too-large `r` can no longer be doing
    /// any work.
    ///
    /// Asserted well past the retired bound, from both directions, because the
    /// failure it guards against is a future Euler step returning — which would
    /// oscillate on the first line and go negative on the second.
    #[test]
    fn the_logistic_is_monotone_at_any_growth_rate() {
        let k = 100.0;
        for &r in &[0.1, 0.873, 1.9, 2.0, 2.5, 10.0, 1e3] {
            // From below: rises toward K, never past it.
            let mut x = 1.0;
            for _ in 0..400 {
                let next = logistic_step(x, k, r);
                assert!(next >= x - 1e-12 && next <= k + 1e-9, "r = {r}: {x} -> {next} left [x, K] with K = {k}");
                x = next;
            }
            assert!((x - k).abs() < 1e-6, "r = {r}: should have converged to K = {k}, got {x}");
            // From above: falls toward K, never past it. This is the arm the
            // Euler step drove negative.
            let mut y = 40.0 * k;
            for _ in 0..400 {
                let next = logistic_step(y, k, r);
                assert!(next <= y + 1e-12 && next >= k - 1e-9, "r = {r}: {y} -> {next} left [K, y] with K = {k}");
                y = next;
            }
            assert!((y - k).abs() < 1e-6, "r = {r}: should have converged to K = {k} from above, got {y}");
        }
        // The fixed points are exact, at every rate.
        assert_eq!(logistic_step(0.0, k, 0.873), 0.0, "zero is a fixed point");
        assert_eq!(logistic_step(k, k, 0.873), k, "K is a fixed point");
    }

    /// **The exact step composes, so the answer stops depending on the tick**
    /// (T-94) — the property that lets `cycle_years` be chosen for cost.
    ///
    /// The map is a Möbius transform in `x`, so `n` steps of `Δ/n` equal one
    /// step of `Δ`. Measured on the shipped bed at 300 yr, a homeworld's
    /// population under the Euler step ran 1,154 / 2,289 / 3,532 / 4,333 as the
    /// tick went 50 / 25 / 10 / 5 and converged at **5,491**; under this form it
    /// is 5,288 / 5,646 / 5,371 / 5,395, flat to within the expansion loop's own
    /// seed noise.
    #[test]
    fn refining_the_logistic_step_changes_nothing() {
        // Two of the engine's own ticks (`r·Δ = 0.0873` each), so every step
        // stays inside the range `exp_in_minus_0_2_to_0` is fitted on (T-130).
        // The step's relative sensitivity to `e^(−rΔ)` is below one, so `n`
        // steps compose to within `n` times the fit's 5.2e-9.
        let (k, r_total) = (1_000.0, 0.0873 * 2.0);
        let once = logistic_step(3.0, k, r_total);
        for splits in [2, 5, 10, 100, 1_000] {
            let mut x = 3.0;
            for _ in 0..splits {
                x = logistic_step(x, k, r_total / splits as f64);
            }
            assert!(
                (x / once - 1.0).abs() < (splits + 1) as f64 * 5.3e-9,
                "{splits} steps of dt/{splits} gave {x}, one step of dt gave {once} — the closed form must compose"
            );
        }
    }

    #[test]
    fn exhausted_scouts_scrap_and_recover_minerals() {
        // "An LCV should scrap itself at the nearest friendly colony after
        // there's no unknown planets" — confirmed this conversation.
        // Constructed directly rather than run organically: at hex-derived
        // scale, individual hops take long enough (hundreds of years) that
        // a scout genuinely exhausting a few-hundred-planet galaxy can take
        // tens of thousands of years — real, and flagged separately as a
        // pacing question, but this test only needs to demonstrate the
        // mechanism, not depend on emergent full-galaxy exploration timing.
        let galaxy = test_galaxy(2, 3);
        let mut sim = Simulation::with_baseline(galaxy, SimConfig::new(3));
        sim.set_log_filter(crate::log::LogFilter::all());

        let target = sim.planet_entity[10];
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        // Mark every planet already visited by player 0 except the one this
        // scout is about to "arrive" at — so survey_candidates() is empty
        // the moment it lands, exactly the exhausted-mission condition.
        {
            let knowledge = sim.world.knowledge.get_mut(sim.player_entity[0]).unwrap();
            for &pid in &sim.planet_entity.iter().map(|&e| *sim.world.planet_id.get(e).unwrap()).collect::<Vec<_>>() {
                knowledge.visited.insert(pid);
            }
        }

        let v = sim.world.spawn();
        sim.world.owner.insert(v, PlayerId(0));
        sim.world.role.insert(v, Role::Scout);
        sim.world.hull_type.insert(v, HullType::LimitedContactVehicle);
        sim.world.voyage.insert(v, Voyage { target, heading_bias: None, hops: 0 });
        sim.world.cargo.insert(v, Minerals::default());
        let here = *sim.world.position.get(target).unwrap();
        sim.park(v, here);

        sim.sys_contact_arrive(v); // should find no candidates, head for scrap

        // Confirmed it's now traveling, not parked — motion should lead
        // toward its nearest owned planet (the homeworld here).
        let motion_dest = sim.world.motion.get(v).unwrap().dest;
        let home_pos = *sim.world.position.get(home).unwrap();
        assert!((motion_dest.x - home_pos.x).abs() < 1e-9 && (motion_dest.y - home_pos.y).abs() < 1e-9);

        // Run the sim forward to let the scheduled ScrapArrive actually fire.
        for _ in 0..10_000 {
            if !sim.step() {
                break;
            }
        }

        assert_eq!(sim.world.role.get(v).copied(), Some(Role::Scrapped));

        let recovered_events: Vec<_> = sim
            .log()
            .by_category(crate::log::LogCategory::Vehicles)
            .filter_map(|r| match r.event {
                crate::log::LogEvent::VehicleScrapped { recovered, vehicle, .. } if vehicle == v => Some(recovered),
                _ => None,
            })
            .collect();
        assert_eq!(recovered_events.len(), 1);
        assert!(recovered_events[0] > 0.0, "scrap should recover a positive amount");
    }

    #[test]
    fn an_exhausted_mining_pair_goes_to_reserve_and_is_re_tasked_not_stranded() {
        // The strategic content of R-AC19: a rock runs dry after a mean of 808
        // years (`examples/mining_probe -- census`) and the pair built for it
        // used to stop working for the rest of the match. Reserve is the roles
        // §4.6 state for a standing mission that ended, and a later mining
        // order takes the hull back rather than buying another.
        let galaxy = test_galaxy(2, 5);
        let mut cfg = test_cfg(5);
        cfg.recycle_mining_pairs = true;
        // **This test is about recycling, not about how many miners open an
        // outpost**, and a large crew would make the mineral assertion below a
        // test of *that* instead — the same way three hull-ladder tests silently
        // became tests of `limited_fleet_size` at stage 3b.
        //
        // Since T-87 there is no crew knob to pin: the crew is derived from the
        // founding center's unmet demand, and a fresh homeworld with a full
        // starting bank has none, so it opens an outpost with one hull. The
        // assertion below states that rather than assuming it.
        let doctrine = Doctrine::default();
        let autopilots: Vec<Box<dyn Autopilot>> =
            (0..2).map(|_| Box::new(BaselineAutopilot::new(doctrine)) as Box<_>).collect();
        let mut sim = Simulation::new(galaxy, cfg, autopilots);

        let outpost = sim.planet_entity[11];
        let next_rock = sim.planet_entity[12];
        let center = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        // A miner on station, exactly as `sys_mining_arrive` leaves one.
        let miner = sim.world.spawn();
        sim.world.owner.insert(miner, PlayerId(0));
        sim.world.role.insert(miner, Role::Miner);
        sim.world.hull_type.insert(miner, HullType::LimitedSystems);
        sim.world.voyage.insert(miner, Voyage { target: outpost, heading_bias: None, hops: 0 });
        sim.world.cargo.insert(miner, Minerals::default());
        sim.world.home_center.insert(miner, center);
        sim.sys_mining_arrive(miner);
        assert_eq!(sim.mine_crew.get(&(0, outpost.0)), Some(&vec![miner]), "the crew must be recorded on station");

        // Mine it out, then tick: the rock is done.
        *sim.world.density.get_mut(outpost).unwrap() = MineralField::default();
        sim.sys_mining_tick(outpost);

        assert_eq!(
            sim.world.role.get(miner),
            Some(&Role::Reserve),
            "an exhausted miner stands down, it does not scrap"
        );
        assert_eq!(sim.reserve_miners[0], vec![miner], "and it joins its owner's pool");
        assert!(!sim.mine_crew.contains_key(&(0, outpost.0)), "the dead rock has no crew");

        // Now a center orders a mining pair. The reserved hull is taken back at
        // no mineral cost; only the un-recycled half is paid for.
        let stock_before = Price::new(1000.0);
        {
            let st = sim.held_at_mut(center).unwrap();
            let each = stock_before.kilotons() / 3.0;
            st.cyan = each;
            st.magenta = each;
            st.yellow = each;
        }
        let pid = *sim.world.planet_id.get(next_rock).unwrap();
        let view = sim.view_of(next_rock);
        let candidates = vec![Candidate {
            view,
            ranked: Ranked { id: pid, score: 9.0, class: PlanetClass::MiningOutpost },
            settlers_by_hull: [Kilotons::ZERO; 2],
            mining_crew: 1,
            held_by_me: false,
            claim_inbound: false,
        }];
        let center_pos = *sim.world.position.get(center).unwrap();
        sim.apply_build_with(
            0,
            center,
            center_pos,
            BuildOrder::Hull { hull_type: HullType::LimitedSystems, class: Class::Meadow },
            &candidates,
        );

        assert_eq!(sim.world.role.get(miner), Some(&Role::Miner), "the reserved hull is back on a mining mission");
        assert!(sim.reserve_miners[0].is_empty(), "and out of the pool");
        assert_eq!(
            sim.world.voyage.get(miner).map(|v| v.target),
            Some(next_rock),
            "re-tasked to the new rock, flying from where the old one left it"
        );
        let spent = stock_before - sim.held_at(center).unwrap().basic_total();
        // **The hauler's hull is derived from the pair now** (T-98), so this
        // reads the decision rather than the role — and on this rock it comes
        // out a Limited hull, which is the crossover doing its job: a thin
        // deposit cannot fill a Medium hold between visits, so the cheapest hull
        // wins on cost alone.
        let hauler = sim.freighter_hull(0, center, next_rock, 1);
        let freighter_only = hull_cost(hauler, &sim.config);
        assert!(
            (spent - freighter_only).abs() < Price::new(1e-9),
            "only the freighter is bought: spent {spent}, a {hauler:?} costs {freighter_only}"
        );
    }

    /// **The hauler's hull is a forecast, and the forecast has a crossover**
    /// (T-98).
    ///
    /// `role_hull_type(Role::Freighter)` was a constant whose doc comment read
    /// *"spec: MSV/GSV, picking the cheaper"* — correct under the pre-R-O58
    /// ladder, where fragmenting really was cheaper per unit hauled, and
    /// backwards since (0.109 kt of hull per kt hauled for a Medium against
    /// 0.032 for a General). It survived because the General hull's turnaround
    /// made it a bad idea anyway, and T-96 removed that.
    ///
    /// What this pins is not *which* hull — that is a measured default and will
    /// move — but that **the decision reads the world**: the same center picks
    /// differently for a thin rock and a rich one, and it stops scaling up when
    /// the destination cannot fabricate what arrives. A constant passes neither
    /// half.
    #[test]
    fn the_hauler_is_sized_to_the_bottleneck_not_to_the_role() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 5), test_cfg(5));
        let center = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let rock = sim.planet_entity[11];

        let with_deposit = |sim: &mut Simulation, kt: f64| {
            let each = Kilotons::new(kt / 3.0);
            let d = sim.world.density.get_mut(rock).unwrap();
            for b in Basic::ALL {
                d.set(b, each);
            }
            sim.freighter_hull(0, center, rock, 1)
        };

        // A deposit that yields a trickle cannot fill a big hold between visits,
        // so every hull carries `flow · round_trip` and only cost separates them.
        let thin = with_deposit(&mut sim, 1e-3);
        assert_eq!(thin, HullType::LimitedSystems, "a trickle buys the cheapest hull, got {thin:?}");

        // A deposit that yields faster than any hold can lift saturates the
        // capacity term, and the General hull's mass efficiency takes over.
        let rich = with_deposit(&mut sim, 1e9);
        assert_eq!(rich, HullType::GeneralSystems, "a seam buys the largest hull, got {rich:?}");

        // **And the demand side is what stops it there.** Same rich rock, a
        // destination that can fabricate almost nothing: the ore would sit in a
        // bank, so the big hull is not worth its price. This is the half a
        // supply-only rule would get wrong, and the half that makes the
        // `min` in the forecast load-bearing rather than decorative.
        let starved = sim.planet_entity[12];
        sim.world.factors.insert(
            starved,
            Factors::new(Band::new(1.0), Band::new(1.0).in_kilotons(), Band::new(1.0).in_kilotons(), Price::new(1e-9)),
        );
        let throttled = sim.freighter_hull(0, starved, rock, 1);
        assert!(throttled < rich, "a destination that cannot fabricate must not buy a {rich:?}, got {throttled:?}");
    }

    /// **A hauler sizes for its share of the center, not the whole of it**
    /// (T-99). The same rich rock that buys a General hull for a center no
    /// hauler serves buys a smaller one once the center has haulers bound for
    /// it, because the fabrication rate is now split `n + 1` ways. Built
    /// through the engine's own role and destination writes, so the census
    /// the decision reads is the one the run maintains.
    #[test]
    fn a_well_served_center_buys_a_smaller_hauler() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 5), test_cfg(5));
        let center = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let rock = sim.planet_entity[11];
        let d = sim.world.density.get_mut(rock).unwrap();
        for b in Basic::ALL {
            d.set(b, Kilotons::new(1e9 / 3.0));
        }
        let alone = sim.freighter_hull(0, center, rock, 1);
        assert_eq!(alone, HullType::GeneralSystems, "an unserved center takes the whole rate, got {alone:?}");

        let fab = sim.fabrication_rate(center);
        let mut served = alone;
        for _ in 0..100_000 {
            let f = sim.world.spawn();
            sim.world.owner.insert(f, PlayerId(0));
            sim.world
                .shuttle
                .insert(f, Shuttle { base: rock, outpost: rock, destination: rock, outbound: true, stops: 0 });
            sim.set_role(f, Role::Freighter);
            sim.set_destination(f, center);
            served = sim.freighter_hull(0, center, rock, 1);
            if served < alone {
                break;
            }
        }
        let n = sim.haulers_bound.get(&center.0).copied().unwrap_or(0);
        assert!(served < alone, "{n} haulers bound for a center fabricating {fab} kt/yr still buy a {served:?}");

        // Leaving the role takes the hull out of the count.
        let last = Entity(*sim.hauler_post.keys().next_back().unwrap());
        sim.set_role(last, Role::Reserve);
        assert_eq!(sim.haulers_bound.get(&center.0).copied().unwrap_or(0), n - 1, "a parked hauler serves nothing");
    }

    /// **The census is a running count, so it is checked against a scan.**
    /// After a run long enough to build, park and re-route haulers, the count
    /// of `Freighter`s bound for each center equals a recount over every
    /// vehicle. A role or destination write that bypassed
    /// [`Simulation::set_role`] / [`Simulation::set_destination`] would show
    /// here as a mismatch.
    #[test]
    fn the_hauler_census_matches_a_full_scan() {
        let mut cfg = test_cfg(7);
        cfg.horizon_years = 200.0;
        let mut sim = Simulation::with_baseline(test_galaxy(3, 7), cfg);
        sim.run();
        let mut scan: BTreeMap<u64, u32> = BTreeMap::new();
        for (i, s) in sim.world.shuttle.items.iter().enumerate() {
            let (Some(s), Some(Some(Role::Freighter))) = (s, sim.world.role.items.get(i)) else { continue };
            *scan.entry(s.destination.0).or_default() += 1;
        }
        let bound: u32 = scan.values().sum();
        assert!(bound >= 20, "non-vacuous: {bound} haulers bound at the horizon");
        let parked: usize = sim.reserve_freighters.iter().map(|v| v.len()).sum();
        assert!(parked > 0, "non-vacuous: some hauler has left the role and must be out of the count");
        assert_eq!(sim.haulers_bound, scan, "the maintained census drifted from the vehicles");
    }

    #[test]
    fn the_freighter_calls_a_rock_dead_at_the_same_point_the_miner_does() {
        // The two used to disagree: `sys_mining_tick` stops when the *yield*
        // hits the floor (metallicity 0.042 at the shipped values) while the
        // freighter waited for metallicity < 0.01. In that band the mine was
        // dead and the hauler was not told, so it flew empty round trips for
        // the rest of the match — measured on seed 1, not one freighter of
        // 2,655 ever reached its stand-down branch.
        let galaxy = test_galaxy(2, 5);
        let mut cfg = test_cfg(5);
        cfg.recycle_mining_pairs = true;
        let autopilots: Vec<Box<dyn Autopilot>> =
            (0..2).map(|_| Box::new(BaselineAutopilot::default()) as Box<_>).collect();
        let mut sim = Simulation::new(galaxy, cfg, autopilots);

        let outpost = sim.planet_entity[11];
        let center = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        // Metallicity inside the dead band: above `density_floor`, but its
        // yield is at or below it, which is exactly when mining stops.
        let dead_band = cfg.density_floor / cfg.outpost_mining_fraction * 0.9;
        assert!(dead_band > cfg.density_floor, "the test needs a value the old predicate would have called alive");
        {
            // The field's colors are Bands since T-62, so a target *mass* is
            // set by reading it back onto the ladder rather than assigned.
            let each = Kilotons::new(dead_band / 3.0);
            let d = sim.world.density.get_mut(outpost).unwrap();
            for b in Basic::ALL {
                d.set(b, each);
            }
        }
        sim.holdings.elsewhere.remove(&(0, outpost.0));

        let freighter = sim.world.spawn();
        sim.world.owner.insert(freighter, PlayerId(0));
        sim.world.role.insert(freighter, Role::Freighter);
        sim.world.hull_type.insert(freighter, HullType::MediumSystems);
        sim.world.cargo.insert(freighter, Minerals::default());
        sim.world.home_center.insert(freighter, center);
        sim.world
            .shuttle
            .insert(freighter, Shuttle { base: outpost, outpost, destination: center, outbound: true, stops: 0 });
        let here = *sim.world.position.get(outpost).unwrap();
        sim.park(freighter, here);

        sim.sys_freighter_arrive(freighter);

        assert_eq!(
            sim.world.role.get(freighter),
            Some(&Role::Reserve),
            "an empty hauler at a rock that has stopped producing stands down"
        );
        assert_eq!(sim.reserve_freighters[0], vec![freighter], "and becomes available to re-task");
    }

    /// **A hold that no single rock could have filled** (T-91).
    ///
    /// This is the atomicity, removed and then asserted. A hold is filled from
    /// `stock[(player, rock)]` — one map entry — and a rock is one
    /// color (mean dominant share 0.789 over 6,725 sources), so before this
    /// every delivery in the engine was mono-colored *by construction* and a
    /// works bill is a conjunction over three colors (T-73). Two piles, two
    /// colors, one voyage.
    ///
    /// The same setup at `max_pickup_stops = 1` is the second half of the test:
    /// one stop delivers what the first pile holds.
    #[test]
    fn a_milk_run_lands_a_hold_no_single_rock_could_have_filled() {
        let bed = |stops: usize, cyan_at_a: f64| {
            let galaxy = test_galaxy(2, 5);
            let mut cfg = test_cfg(5);
            cfg.max_pickup_stops = stops;
            let autopilots: Vec<Box<dyn Autopilot>> =
                (0..2).map(|_| Box::new(BaselineAutopilot::default()) as Box<_>).collect();
            let mut sim = Simulation::new(galaxy, cfg, autopilots);
            let center = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
            // The second pile is the unowned world nearest the first, so the
            // detour is short against the voyage it adds to.
            let a = sim.planet_entity[11];
            let at = *sim.world.position.get(a).unwrap();
            let b = sim
                .planet_entity
                .iter()
                .copied()
                .filter(|&e| e != a && sim.world.owner.get(e).is_none())
                .min_by(|&x, &y| {
                    let dx = sim.world.position.get(x).unwrap().distance(at);
                    let dy = sim.world.position.get(y).unwrap().distance(at);
                    dx.total_cmp(&dy).then(x.0.cmp(&y.0))
                })
                .unwrap();

            // An empty bank makes the center short of the whole Band, which is
            // what `color_deficit` reads. The piles are each one color, which
            // is the galaxy's own condition made exact.
            *sim.held_at_mut(center).unwrap() = Minerals::default();
            sim.holdings.elsewhere.insert((0, a.0), Minerals { cyan: cyan_at_a, ..Default::default() });
            sim.holdings.elsewhere.insert((0, b.0), Minerals { magenta: 50.0, ..Default::default() });

            let f = sim.world.spawn();
            sim.world.owner.insert(f, PlayerId(0));
            sim.world.role.insert(f, Role::Freighter);
            sim.world.hull_type.insert(f, HullType::MediumSystems);
            sim.world.cargo.insert(f, Minerals::default());
            sim.world.home_center.insert(f, center);
            sim.world.shuttle.insert(f, Shuttle { base: a, outpost: a, destination: center, outbound: true, stops: 0 });
            let here = *sim.world.position.get(a).unwrap();
            sim.park(f, here);
            (sim, f, b)
        };

        // At the shipped stop count the hauler is priced at every stop. The
        // first pile holds less Cyan than one stop takes, so once it is empty
        // the next leg is priced at the pile holding the Magenta the center
        // also lacks, before it turns for the center. (A pile with more left
        // can win the next stop itself: each stop takes a color only up to
        // its share of the room, and staying costs no transit.)
        let (mut sim, f, b) = bed(SimConfig::new(5).max_pickup_stops, 0.05);
        sim.shipping[0].at = None;
        let mut visited_b = false;
        for _ in 0..64 {
            sim.sys_freighter_arrive(f);
            let sh = *sim.world.shuttle.get(f).unwrap();
            if !sh.outbound {
                break;
            }
            visited_b |= sh.outpost == b;
            let there = *sim.world.position.get(sh.outpost).unwrap();
            sim.park(f, there);
        }
        let sh = *sim.world.shuttle.get(f).unwrap();
        assert!(!sh.outbound, "laden and heading for a center");
        assert!(visited_b, "the run reached the pile holding the missing color");
        let laden = *sim.world.cargo.get(f).unwrap();
        assert!(laden.cyan > 0.0 && laden.magenta > 0.0, "a two-colored hold: {laden:?}");

        // One stop is the engine before T-91: the same hauler on the same
        // pile delivers a single color.
        let (mut sim, f, _) = bed(1, 50.0);
        sim.sys_freighter_arrive(f);
        let sh = *sim.world.shuttle.get(f).unwrap();
        assert!(!sh.outbound, "no detour at one stop");
        assert_eq!(sh.stops, 0, "and nothing to count");
        let laden = *sim.world.cargo.get(f).unwrap();
        assert!(laden.cyan > 0.0 && laden.magenta == 0.0 && laden.yellow == 0.0, "mono-colored: {laden:?}");
    }

    #[test]
    fn recycling_off_leaves_the_pair_where_the_rock_died() {
        // The flag's default has to be honest about what it changes: with it
        // off, exhaustion strands the hull exactly as before.
        let galaxy = test_galaxy(2, 5);
        let mut cfg = test_cfg(5);
        cfg.recycle_mining_pairs = false;
        let autopilots: Vec<Box<dyn Autopilot>> =
            (0..2).map(|_| Box::new(BaselineAutopilot::default()) as Box<_>).collect();
        let mut sim = Simulation::new(galaxy, cfg, autopilots);

        let outpost = sim.planet_entity[11];
        let center = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let miner = sim.world.spawn();
        sim.world.owner.insert(miner, PlayerId(0));
        sim.world.role.insert(miner, Role::Miner);
        sim.world.hull_type.insert(miner, HullType::LimitedSystems);
        sim.world.voyage.insert(miner, Voyage { target: outpost, heading_bias: None, hops: 0 });
        sim.world.cargo.insert(miner, Minerals::default());
        sim.world.home_center.insert(miner, center);
        sim.sys_mining_arrive(miner);

        *sim.world.density.get_mut(outpost).unwrap() = MineralField::default();
        sim.sys_mining_tick(outpost);

        assert_eq!(sim.world.role.get(miner), Some(&Role::Miner), "still nominally mining a dead rock");
        assert!(sim.reserve_miners[0].is_empty(), "nothing is pooled when recycling is off");
    }

    #[test]
    fn mining_is_non_exclusive_between_owners() {
        // "mining is non-exclusive by default" — confirmed this conversation.
        // Two different owners' miners can both station at the same outpost.
        let galaxy = test_galaxy(2, 3);
        let mut sim = Simulation::with_baseline(galaxy, SimConfig::new(3));
        let outpost = sim.planet_entity[10];

        for p in 0..2u32 {
            let v = sim.world.spawn();
            sim.world.owner.insert(v, PlayerId(p));
            sim.world.role.insert(v, Role::Miner);
            sim.world.voyage.insert(v, Voyage { target: outpost, heading_bias: None, hops: 0 });
            sim.world.cargo.insert(v, Minerals::default());
            sim.sys_mining_arrive(v); // must not reject the second owner
        }

        let pid = *sim.world.planet_id.get(outpost).unwrap();
        for p in 0..2usize {
            let pe = sim.player_entity[p];
            assert!(
                sim.world.knowledge.get(pe).unwrap().exploited.contains(&pid),
                "player {p} should have registered the outpost as exploited"
            );
        }
    }

    #[test]
    fn most_needed_center_picks_highest_pressure_not_nearest_or_first() {
        // Confirmed this conversation: "autopilot must haul minerals to
        // where they are needed" — the query itself, in isolation.
        let galaxy = test_galaxy(2, 3);
        let mut sim = Simulation::with_baseline(galaxy, SimConfig::new(3));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        // A second owned "colony" — same owner, but starved (0 stockpile,
        // infra 1) vs. the homeworld, which we give a full stockpile so its
        // pressure reads ~0.
        let colony = sim.planet_entity[15];
        sim.claim_planet(colony, PlayerId(0));
        sim.world.factors.insert(
            colony,
            Factors::new(Band::new(3.0), Band::new(3.0).in_kilotons(), Band::new(3.0).in_kilotons(), Price::new(1.0)),
        );
        *sim.held_at_mut(colony).unwrap() = Minerals::default();

        {
            let s = sim.held_at_mut(home).unwrap();
            s.cyan = 10.0;
            s.magenta = 10.0;
            s.yellow = 10.0;
        }

        let home_pressure = sim.mineral_pressure_of(home);
        let colony_pressure = sim.mineral_pressure_of(colony);
        assert!(colony_pressure > home_pressure, "test setup should make colony strictly needier");

        let picked = sim.most_needed_center(PlayerId(0));
        assert_eq!(picked, Some(colony), "should route to the needier colony, not the funded homeworld");
    }

    /// **T-81: a hauler goes where its cargo is what is missing.**
    ///
    /// Routing scored need on a *total* — how broke a center was overall — and
    /// carried no color term at all. T-73 made that binding: a works bill is
    /// payable in named colors, T-62 made the field log-normal per color, and
    /// together they left banks holding one color and traces of the others,
    /// with deepening down 94.5%.
    ///
    /// Two centers, equally broke, needing opposite colors. A Yellow-laden
    /// hauler must pick the Yellow-short one — and the same hauler carrying
    /// Magenta must pick the other. Asserting *both* directions is the point: a
    /// routing rule that always picked the same center would pass a one-sided
    /// test whatever it was keying on.
    #[test]
    fn a_hauler_routes_to_the_color_that_is_missing() {
        let galaxy = test_galaxy(2, 3);
        let mut sim = Simulation::with_baseline(galaxy, SimConfig::new(3));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let here = *sim.world.position.get(home).unwrap();

        // Two colonies, co-located with home so the λ discount cannot decide
        // this — the color term has to.
        let (a, b) = (sim.planet_entity[15], sim.planet_entity[16]);
        for &e in &[a, b] {
            sim.claim_planet(e, PlayerId(0));
            sim.world.factors.insert(
                e,
                Factors::new(
                    Band::new(3.0),
                    Band::new(3.0).in_kilotons(),
                    Band::new(3.0).in_kilotons(),
                    infra_price_at_band(1, &sim.config),
                ),
            );
            sim.world.position.insert(e, here);
        }
        // Home can pay for everything, so it is never the needy one.
        *sim.held_at_mut(home).unwrap() = Minerals { cyan: 1e6, magenta: 1e6, yellow: 1e6, ..Default::default() };

        let step = infra_step_price(infra_price_at_band(1, &sim.config), &sim.config);
        let bill = works_bill(step, &cards::Works::default());
        // `a` has everything except Yellow; `b` has everything except Magenta.
        *sim.held_at_mut(a).unwrap() =
            Minerals { cyan: bill[0].kilotons(), magenta: bill[1].kilotons(), yellow: 0.0, ..Default::default() };
        *sim.held_at_mut(b).unwrap() =
            Minerals { cyan: bill[0].kilotons(), magenta: 0.0, yellow: bill[2].kilotons(), ..Default::default() };

        let yellow = Minerals { yellow: 10.0, ..Default::default() };
        let magenta = Minerals { magenta: 10.0, ..Default::default() };
        let accel = G * sim.thrust_to_mass(HullType::MediumSystems, Kilotons::new(10.0));
        assert_eq!(
            sim.best_delivery_center(PlayerId(0), here, &yellow, accel),
            Some(a),
            "a Yellow-laden hauler must go to the Yellow-short center"
        );
        assert_eq!(
            sim.best_delivery_center(PlayerId(0), here, &magenta, accel),
            Some(b),
            "and the same route with Magenta aboard must go the other way"
        );

        // **Priced by demand** (the author's ruling; supersedes R-IND17's
        // completion score), **one color at a time, rising as the bill nears
        // completion** (T-147, `Doctrine::completion_exponent`). A third
        // center needing *everything* holds no Yellow toward its bill, and
        // neither does the center short only Yellow — but Yellow is all the
        // second one lacks, so it pays more for it; at `completion_exponent =
        // 0` the two pay the same. And a hold nobody wants is routed nowhere:
        // the caller sends it to its own home center, not to a tie-break.
        let empty = sim.planet_entity[17];
        sim.claim_planet(empty, PlayerId(0));
        sim.world.factors.insert(
            empty,
            Factors::new(
                Band::new(3.0),
                Band::new(3.0).in_kilotons(),
                Band::new(3.0).in_kilotons(),
                infra_price_at_band(1, &sim.config),
            ),
        );
        sim.world.position.insert(empty, here);
        *sim.held_at_mut(empty).unwrap() = Minerals::default();

        let doctrine = sim.doctrine_of(0);
        let at_a = sim.demand_value(a, PlayerId(0), &yellow, &doctrine, false);
        let at_empty = sim.demand_value(empty, PlayerId(0), &yellow, &doctrine, false);
        assert!(at_a > at_empty, "Yellow completes the bill at `a`: {at_a} against {at_empty}");
        let flat = Doctrine { completion_exponent: 0.0, ..doctrine };
        assert_eq!(
            sim.demand_value(empty, PlayerId(0), &yellow, &flat, false),
            sim.demand_value(a, PlayerId(0), &yellow, &flat, false),
            "both hold no Yellow toward a Yellow bill"
        );
        assert_eq!(
            sim.demand_value(a, PlayerId(0), &magenta, &doctrine, false),
            0.0,
            "a color nobody lacks is worth nothing"
        );
        assert_eq!(sim.best_delivery_center(PlayerId(0), here, &yellow, accel), Some(a), "the center it completes");
        assert_eq!(sim.best_delivery_center(PlayerId(0), here, &Minerals::default(), accel), None, "an empty hold");
    }

    #[test]
    fn freighter_delivers_to_need_not_its_original_pairing() {
        // The end-to-end version: a freighter built for one center still
        // delivers to a *different*, needier center once loaded.
        let galaxy = test_galaxy(2, 3);
        let mut sim = Simulation::with_baseline(galaxy, SimConfig::new(3));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        let colony = sim.planet_entity[15];
        sim.claim_planet(colony, PlayerId(0));
        sim.world.factors.insert(
            colony,
            Factors::new(Band::new(3.0), Band::new(3.0).in_kilotons(), Band::new(3.0).in_kilotons(), Price::new(1.0)),
        );
        *sim.held_at_mut(colony).unwrap() = Minerals::default();
        {
            let s = sim.held_at_mut(home).unwrap();
            s.cyan = 10.0;
            s.magenta = 10.0;
            s.yellow = 10.0;
        }

        let outpost = sim.planet_entity[40];
        {
            let mut field = MineralField::default();
            for b in Basic::ALL {
                field.set(b, Band::new(5.0).in_kilotons());
            }
            sim.world.density.insert(outpost, field);
        }

        // Build a freighter "paired" with the homeworld (its home_center),
        // as apply_build would, but the homeworld is the *less* needy side.
        let from = *sim.world.position.get(home).unwrap();
        sim.spawn_freighter(0, home, from, outpost, HullType::MediumSystems, 0.0);
        let freighter = Entity(sim.world.entity_count() as u64 - 1);

        // Give the empire's pile at the outpost something to load, then run
        // the load leg.
        sim.holdings
            .elsewhere
            .insert((0, outpost.0), Minerals { cyan: 5.0, magenta: 5.0, yellow: 5.0, ..Default::default() });
        sim.sys_freighter_arrive(freighter); // loads, routes to most-needed

        let sh = *sim.world.shuttle.get(freighter).unwrap();
        assert_eq!(sh.destination, colony, "freighter should re-route to the needier colony");
        assert_ne!(sh.destination, home, "not back to its original pairing, which is well-funded");
    }

    /// **R-O74: settlers are people who were somewhere else first, and the
    /// rest of the hold is minerals that were in someone's bank.**
    ///
    /// This is design law #11 reaching the one quantity that was exempt from
    /// it. `spawn_courier` used to write `pop_cargo` and debit nothing, so
    /// every colonizer launched created mass — and it was not a rounding
    /// error: the policy that shipped the biggest seed measured **+13.97%
    /// colony-years** on an identical colony count, which was a measurement of
    /// the violation rather than of the policy (`Hyades_industry.md` §1.6).
    ///
    /// Asserted as a **balance**, not as two magnitudes. The founding center
    /// loses exactly what the ship carries, the new world gains exactly what
    /// the ship carried, and the ship lands empty — which is the only form of
    /// the claim that a later change cannot half-satisfy.
    #[test]
    fn settlers_are_drawn_from_a_real_population() {
        let mut sim = Simulation::with_baseline(test_galaxy(3, 1), test_cfg(1));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        // **A modest world and a big hull**, which is the case the mixed hold
        // exists for: the ceiling caps the settlers well below the hold, so the
        // rest of the volume goes as minerals. A General hull to a `Band IV`
        // world would carry people the whole way and leave no room, which is
        // correct and would test only half the rule.
        let target = sim.planet_entity[11];
        sim.world.factors.insert(
            target,
            Factors::new(Band::new(1.0), Band::new(4.0).in_kilotons(), Band::new(4.0).in_kilotons(), Price::ZERO),
        );
        // A deposit worth building out, so the destination wants minerals.
        sim.world
            .density
            .insert(target, MineralField { cyan: Band::new(4.0).in_kilotons().kilotons(), ..Default::default() });
        sim.world.population.insert(home, Kilotons::at_tier(BandTier::III));
        {
            let s = sim.held_at_mut(home).unwrap();
            s.cyan = 30.0;
            s.magenta = 30.0;
            s.yellow = 30.0;
        }

        let pop_before = *sim.world.population.get(home).unwrap();
        let bank_before = sim.held_at(home).unwrap().basic_total();
        let there_before = *sim.world.population.get(target).unwrap();

        sim.spawn_courier(0, Role::Colonizer, BuiltHull::unpaid(HullType::GeneralSystems), home, target, 0.0);
        let ship = Entity(sim.world.entity_count() as u64 - 1);

        let settlers = *sim.world.pop_cargo.get(ship).unwrap();
        let endowment = sim.world.cargo.get(ship).unwrap().basic_total();
        assert!(settlers > Kilotons::ZERO, "a General hull should have crewed this");
        assert!(endowment > Price::ZERO, "and filled the rest of its hold out of the bank");

        // **The hold is one budget.** Settlers and minerals mass the same
        // (R-O32), so what left the center is exactly what the hull can hold —
        // no more, and not two independent allowances.
        let hold = HullType::GeneralSystems.colony_seed_capacity(&sim.config);
        let carried = settlers + endowment.on_scale::<units::Mass>();
        assert!(carried <= hold + Kilotons::new(1e-9), "carried {carried} in a {hold} hold");

        // The debit, both halves.
        let pop_after = *sim.world.population.get(home).unwrap();
        let bank_after = sim.held_at(home).unwrap().basic_total();
        assert!(
            ((pop_before - pop_after) - settlers).kilotons().abs() < 1e-9,
            "the center lost {} people for a seed of {settlers}",
            pop_before - pop_after
        );
        assert!(
            ((bank_before - bank_after) - endowment).kilotons().abs() < 1e-9,
            "the center lost {} minerals for an endowment of {endowment}",
            bank_before - bank_after
        );

        // And the credit, on arrival — the ship lands empty.
        sim.sys_colony_arrive(ship);
        let there_after = *sim.world.population.get(target).unwrap();
        assert!(
            ((there_after - there_before) - settlers).kilotons().abs() < 1e-9,
            "the world gained {} people from a seed of {settlers}",
            there_after - there_before
        );
        assert!(
            (sim.held_at(target).unwrap().basic_total() - endowment).kilotons().abs() < 1e-9,
            "the new colony should start on the endowment it was sent with"
        );
        assert_eq!(*sim.world.pop_cargo.get(ship).unwrap(), Kilotons::ZERO);
        assert_eq!(sim.world.cargo.get(ship).unwrap().basic_total(), Price::ZERO);
    }

    /// **R-IND12: the seed is priced in time — what it saves the child against
    /// what it costs the origin to replace.**
    ///
    /// Not a fraction of anything. `sim::settler_target` carries the objective,
    /// the symbol table, the two rival formulations that were measured and
    /// rejected, and why the optimum is gridded rather than solved. This pins
    /// the properties a retuning must not break, because the two rejected
    /// formulations each failed exactly one of them:
    ///
    /// - **something always ships** — the rate formulation sent nothing from an
    ///   origin below `K_p/2` to a distant world, i.e. nothing in the early game;
    /// - **distance reduces it** — that is the whole content of the discount;
    /// - **a small origin is not stripped** — the fill-time formulation took 99%;
    /// - **a poorer destination takes less**, since the seed is capped by what
    ///   that world can hold.
    #[test]
    fn the_seed_is_priced_in_time_not_as_a_share() {
        let mut sim = Simulation::with_baseline(test_galaxy(3, 1), test_cfg(1));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let target = sim.planet_entity[11];
        let cap = Band::new(3.0);
        let factors = |b: Band| Factors::new(b, b.in_kilotons(), b.in_kilotons(), Price::ZERO);
        sim.world.factors.insert(home, factors(cap));
        sim.world.factors.insert(target, factors(cap));
        let here = *sim.world.position.get(home).unwrap();
        sim.world.position.insert(target, here);
        let k = units::population_mass(cap);
        let hold = Kilotons::new(f64::MAX / 4.0); // ask the policy, not the hull's hold
        let accel = sim.colony_ship_accel(HullType::MediumSystems); // whose drive prices the voyage

        // **Something always ships**, at every fill level — including the one
        // that broke the marginal-rate formulation, an origin well below its own
        // growth peak.
        for fill in [0.05, 0.2, 0.5, 0.9, 1.0] {
            sim.world.population.insert(home, k * fill);
            let got = sim.settler_target(home, target, hold, accel);
            assert!(got > Kilotons::ZERO, "an origin at {fill} of its ceiling must still colonize, got {got}");
            assert!(got <= k * fill * 0.5 + Kilotons::new(1e-9), "and must not be stripped: {got} of {}", k * fill);
        }

        // **Distance reduces it.** Same origin, same destination, further away.
        sim.world.population.insert(home, k);
        let near = sim.settler_target(home, target, hold, accel);
        sim.world.position.insert(target, Vec3::new(here.x + 3000.0, here.y, here.z));
        let far = sim.settler_target(home, target, hold, accel);
        assert!(sim.travel_discount(home, target, accel) < 0.05, "3,000 ly should be heavily discounted");
        assert!(far < near, "a distant world is worth less to seed: {far} vs {near}");

        // **A poorer destination takes less**, because the seed cannot exceed
        // what that world can hold.
        sim.world.position.insert(target, here);
        sim.world.factors.insert(target, factors(Band::new(1.0)));
        let poor = sim.settler_target(home, target, hold, accel);
        assert!(poor <= units::population_mass(Band::new(1.0)), "capped by the destination: {poor}");
        assert!(poor < near, "and it is less than a rich destination takes: {poor} vs {near}");
    }

    /// **The hull is chosen against what will actually be loaded.**
    ///
    /// The colonizer hull decision reads `Candidate::settlers_by_hull`; the
    /// launch reads `colony_seed_for`. Those are two call sites of one rule, and
    /// this asserts they agree for every hull and every candidate — because the
    /// failure mode if they drift is silent and expensive: a General hull bought
    /// on settlers that never board.
    ///
    /// This repo has the scar. `mining_pair_cost` carries a comment explaining
    /// that it must match what `apply_build_with` will spend, and it must,
    /// because nothing checks it. This one is checked.
    #[test]
    fn the_hull_choice_sees_what_the_launch_will_load() {
        let mut sim = Simulation::with_baseline(test_galaxy(3, 1), test_cfg(1));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let here = *sim.world.position.get(home).unwrap();
        let factors = |b: Band| Factors::new(b, b.in_kilotons(), b.in_kilotons(), Price::ZERO);
        let hulls = [HullType::MediumSystems, HullType::GeneralSystems];

        for kp in [1.0, 2.5, 4.0] {
            for kc in [0.5, 1.0, 2.5, 4.0] {
                for fill in [0.05, 0.5, 1.0] {
                    for dist in [0.0, 20.0, 400.0] {
                        let target = sim.planet_entity[11];
                        sim.world.factors.insert(home, factors(Band::new(kp)));
                        sim.world.factors.insert(target, factors(Band::new(kc)));
                        sim.world.position.insert(target, Vec3::new(here.x + dist, here.y, here.z));
                        sim.world.population.insert(home, units::population_mass(Band::new(kp)) * fill);
                        for (i, hull) in hulls.iter().enumerate() {
                            let hold = hull.colony_seed_capacity(&sim.config);
                            let advertised = sim.settler_target(home, target, hold, sim.colony_ship_accel(*hull));
                            let loaded = sim.colony_seed_for(*hull, home, target).unwrap_or(Kilotons::ZERO);
                            assert!(
                                (advertised - loaded).kilotons().abs() < 1e-12,
                                "hull {i} K_p={kp} K_c={kc} fill={fill} d={dist}: \
                                 the decision saw {advertised}, the launch loaded {loaded}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// **A center cannot crew a hull it has no people for.**    /// **A center cannot crew a hull it has no people for.**    /// **A center cannot crew a hull it has no people for.**
    ///
    /// Whatever the policy says is worth sending, the hold is still a ceiling and
    /// the origin is still a floor — so the same General hull delivers a full
    /// hold from a big center and a fraction of one from a small center. This is
    /// what makes the hull choice a real question again: before conservation a
    /// hold was a promise, and "settlers per mineral" could always be paid.
    #[test]
    fn a_hold_is_an_upper_bound_not_a_promise() {
        let mut sim = Simulation::with_baseline(test_galaxy(3, 1), test_cfg(1));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let target = sim.planet_entity[11];
        sim.world.factors.insert(
            target,
            Factors::new(Band::new(4.0), Band::new(4.0).in_kilotons(), Band::new(4.0).in_kilotons(), Price::ZERO),
        );
        let hold = HullType::GeneralSystems.colony_seed_capacity(&sim.config);

        // Rich enough that the policy would happily send more than fits: the
        // hold binds, and the hull lands full.
        sim.world.factors.insert(
            home,
            Factors::new(Band::new(4.0), Band::new(4.0).in_kilotons(), Band::new(4.0).in_kilotons(), Price::ZERO),
        );
        sim.world.population.insert(home, units::population_mass(Band::new(4.0)));
        let full = sim.colony_seed_for(HullType::GeneralSystems, home, target).unwrap();
        assert!((full - hold).kilotons().abs() < 1e-9, "a rich center fills the hold: {full} vs {hold}");

        // Poor: the origin binds, and the hull flies part-laden.
        sim.world.population.insert(home, hold * 2.0);
        let got = sim.colony_seed_for(HullType::GeneralSystems, home, target).unwrap();
        assert!(got < hold, "a small center cannot fill a General hold: {got} vs {hold}");

        // **The floor is absolute.** A center with nothing to spare ships
        // nobody — a world emptied of people has no logistic left to regrow on.
        sim.world.population.insert(home, units::POPULATION_SEED_FLOOR);
        assert_eq!(sim.colony_seed_for(HullType::GeneralSystems, home, target), Some(Kilotons::ZERO));
    }

    #[test]
    fn colonizing_is_exclusive_second_claimant_is_contested() {
        // "colonizing is exclusive by default" — confirmed this conversation.
        // A second Colonizer arriving at an already-founded world bounces
        // rather than founding a duplicate claim.
        let galaxy = test_galaxy(2, 4);
        let mut sim = Simulation::with_baseline(galaxy, SimConfig::new(4));
        let target = sim.planet_entity[20];
        let home0 = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let home1 = sim.world.player_info.get(sim.player_entity[1]).unwrap().home;

        let mk = |sim: &mut Simulation, p: u32, home: Entity| {
            let v = sim.world.spawn();
            sim.world.owner.insert(v, PlayerId(p));
            sim.world.role.insert(v, Role::Colonizer);
            sim.world.voyage.insert(v, Voyage { target, heading_bias: None, hops: 0 });
            sim.world.cargo.insert(v, Minerals::default());
            sim.world.pop_cargo.insert(v, units::population_mass(sim.config.colony_seed_pop.band()));
            sim.world.home_center.insert(v, home);
            v
        };
        let first = mk(&mut sim, 0, home0);
        let second = mk(&mut sim, 1, home1);

        sim.sys_colony_arrive(first);
        assert_eq!(sim.world.owner.get(target).copied(), Some(PlayerId(0)));

        sim.sys_colony_arrive(second);
        // still owned by player 0 — the second claimant did not overwrite it
        assert_eq!(sim.world.owner.get(target).copied(), Some(PlayerId(0)));
        // and the second vehicle is on its way home, not recycled into infra
        assert_ne!(sim.world.role.get(second).copied(), Some(Role::Scrapped));
    }

    #[test]
    fn colonizer_consumes_its_pop_cargo_on_founding() {
        let galaxy = test_galaxy(2, 4);
        let mut sim = Simulation::with_baseline(galaxy, SimConfig::new(4));
        let target = sim.planet_entity[20];
        let home0 = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        let v = sim.world.spawn();
        sim.world.owner.insert(v, PlayerId(0));
        sim.world.role.insert(v, Role::Colonizer);
        sim.world.voyage.insert(v, Voyage { target, heading_bias: None, hops: 0 });
        sim.world.cargo.insert(v, Minerals::default());
        sim.world.pop_cargo.insert(v, Kilotons::at_band(Band::new(1.0)));
        sim.world.home_center.insert(v, home0);

        sim.sys_colony_arrive(v);
        let pop = *sim.world.population.get(target).unwrap();
        assert!((pop.band().bands() - 1.0).abs() < 1e-9, "colony should be seeded with the carried 1.0 pop, got {pop}");
    }

    #[test]
    fn colony_founding_seeds_no_minerals_only_pop() {
        // Corrected this conversation: "No mineral seed for colonies.
        // Mineral seed is only for homeworld." A freshly founded colony
        // with zero local density must start with exactly zero stockpile —
        // whatever it gets from here on comes from its own mining and/or
        // hauled-in freighter deliveries, never a founding windfall.
        let galaxy = test_galaxy(2, 4);
        let mut sim = Simulation::with_baseline(galaxy, SimConfig::new(4));
        let target = sim.planet_entity[20];
        let home0 = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;

        sim.world.density.insert(target, MineralField::default());

        let v = sim.world.spawn();
        sim.world.owner.insert(v, PlayerId(0));
        sim.world.role.insert(v, Role::Colonizer);
        sim.world.voyage.insert(v, Voyage { target, heading_bias: None, hops: 0 });
        sim.world.cargo.insert(v, Minerals::default());
        sim.world.pop_cargo.insert(v, Kilotons::at_band(Band::new(1.0)));
        sim.world.home_center.insert(v, home0);

        sim.sys_colony_arrive(v);
        let stock = sim.held_at(target).unwrap().basic_total();
        assert!(stock.abs() < Price::new(1e-9), "colony should start with zero minerals, got {stock}");
    }

    #[test]
    fn hull_type_cost_derives_from_the_fleet_size_config() {
        // Design law #6: 1:3:9 was explicit scaffolding, not a target, and it
        // has since been superseded on one leg by the gradient-step
        // ratification (medium_fleet_size: 3 -> 4.45). This asserts the
        // *derivation* — cost_fraction reads straight off the config fields —
        // rather than pinning a magnitude that MC ratification is expected to
        // keep moving. Structural invariants belong in
        // `shell_model_ladders_are_derived_not_tuned`, which uses an explicit
        // reference config rather than the shipped defaults.
        let mut cfg = SimConfig::new(1);
        for mfs in [3.0, 4.45, 6.0] {
            cfg.medium_fleet_size = mfs;
            let general = HullType::GeneralSystems.cost_fraction(&cfg) * cfg.general_vehicle_cost;
            let medium = HullType::MediumSystems.cost_fraction(&cfg) * cfg.general_vehicle_cost;
            let limited = HullType::LimitedSystems.cost_fraction(&cfg) * cfg.general_vehicle_cost;
            assert!((general - 1.0).abs() < 1e-9);
            assert!((medium - 1.0 / mfs).abs() < 1e-9);
            assert!((limited - 1.0 / cfg.limited_fleet_size).abs() < 1e-9);
            // 1 mineral buys exactly `mfs` mediums or `limited_fleet_size` limiteds.
            assert!((medium * mfs - general).abs() < 1e-9);
            assert!((limited * cfg.limited_fleet_size - general).abs() < 1e-9);
        }
    }

    #[test]
    fn fleets_group_by_owner_role_and_theater() {
        let galaxy = test_galaxy(3, 9);
        let mut sim = Simulation::with_baseline(galaxy, test_cfg(9));
        sim.run();

        let fleets = sim.fleets_at(sim.clock());
        assert!(!fleets.is_empty(), "expected at least one fleet grouping");
        for fl in &fleets {
            assert!(!fl.ships.is_empty());
            // every ship in a fleet really does share owner + role.
            for &ship in &fl.ships {
                assert_eq!(sim.world.owner.get(ship).map(|o| o.0), Some(fl.owner));
                assert_eq!(sim.world.role.get(ship).copied(), Some(fl.role));
            }
        }
        // no ship appears in two different fleets.
        let mut seen = std::collections::BTreeSet::new();
        for fl in &fleets {
            for &ship in &fl.ships {
                assert!(seen.insert(ship), "ship {ship:?} appeared in more than one fleet");
            }
        }
    }

    /// A two-seat field with fleets generated at each seat's home port, the
    /// baseline on both seats, and the vehicle log on.
    fn fleet_bed(seed: u64, radius: f64, spend: f64, fleets: &[(usize, HullType, Class, Role)]) -> Simulation {
        use crate::galaxy::{FleetSeeding, SeedFleet};
        let mut g = GalaxyConfig::new(2, seed);
        g.planet_count = 400;
        let probe = Galaxy::generate(g).unwrap();
        let fleets = fleets
            .iter()
            .map(|&(seat, hull, class, role)| SeedFleet {
                seat,
                hull,
                class,
                role,
                position: probe.planets[probe.homeworlds[seat].0 as usize].position,
                velocity: Vec3::ZERO,
            })
            .collect();
        let galaxy = Galaxy::generate_with(
            g,
            FleetSeeding { spend_kt: spend, known_radius_ly: radius, fleets, twin_bill: None },
        )
        .unwrap();
        let aps: Vec<Box<dyn Autopilot>> =
            (0..2).map(|_| Box::new(BaselineAutopilot::default()) as Box<dyn Autopilot>).collect();
        Simulation::new_logged(galaxy, test_cfg(seed), aps, LogFilter::none().with(crate::log::LogCategory::Vehicles))
    }

    /// Where each generated hull of `role` was first sent, by seat.
    fn generated_targets(sim: &Simulation, role: Role) -> [Vec<u32>; 2] {
        let ours: BTreeSet<Entity> = sim
            .log()
            .iter()
            .filter_map(|r| match r.event {
                LogEvent::FleetGenerated { vehicle, role: r, .. } if r == role => Some(vehicle),
                _ => None,
            })
            .collect();
        let mut to = [Vec::new(), Vec::new()];
        for r in sim.log().iter() {
            if let LogEvent::VehicleSpawned { player, vehicle, role: r, to: at, .. } = r.event {
                if r == role && ours.contains(&vehicle) {
                    to[player as usize].push(at.0);
                }
            }
        }
        to
    }

    /// **Generated mission fleets are tasked by the engine's own launchers**
    /// (Technology §4.4's role beds). A seat starts with every world inside the
    /// known radius scanned; each fleet is its spend's worth of hulls; miners
    /// go one to a rock, nearest first, and only to worlds the seat's own
    /// autopilot ranks as mining outposts; freighters go to those rocks;
    /// colony ships go to distinct worlds; and survey craft launch.
    #[test]
    fn generated_mission_fleets_are_tasked_like_built_hulls() {
        let radius = 25.0;
        let spend = 0.5;
        let mut sim = fleet_bed(
            5,
            radius,
            spend,
            &[
                (0, HullType::LimitedSystems, Class::Meadow, Role::Miner),
                (0, HullType::MediumSystems, Class::Delta, Role::Freighter),
                (1, HullType::MediumSystems, Class::Delta, Role::Colonizer),
                (1, HullType::LimitedSystems, Class::Spur, Role::Scout),
            ],
        );
        let cfg = sim.config;
        let count = |hull| (spend / hull_dry_mass(hull, &cfg).kilotons()).round() as usize;
        for p in 0..2 {
            let home = sim.world.player_info.get(sim.player_entity[p]).unwrap().home;
            let at = *sim.world.position.get(home).unwrap();
            let k = sim.world.knowledge.get(sim.player_entity[p]).unwrap();
            let scanned: BTreeSet<PlanetId> = k.scanned.iter().copied().collect();
            let unscanned = sim
                .planet_entity
                .iter()
                .filter(|&&w| sim.world.position.get(w).unwrap().distance(at) <= radius)
                .filter(|&&w| !scanned.contains(sim.world.planet_id.get(w).unwrap()))
                .count();
            assert_eq!(unscanned, 0, "seat {p} starts surveyed to {radius} ly");
        }
        let miners = generated_targets(&sim, Role::Miner);
        let home0 = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let rocks: Vec<u32> =
            sim.known_rocks(0, home0).iter().map(|&w| sim.world.planet_id.get(w).unwrap().0).collect();
        assert!(!rocks.is_empty(), "the bed has rocks to mine");
        assert_eq!(miners[0].len(), count(HullType::LimitedSystems), "every generated miner launches");
        let sites: BTreeSet<u32> = miners[0].iter().copied().collect();
        assert_eq!(sites.len(), rocks.len().min(miners[0].len()), "one to a rock before any rock takes two");
        assert!(sites.iter().all(|w| rocks.contains(w)), "only to worlds the seat ranks as outposts");
        let freighters = generated_targets(&sim, Role::Freighter);
        assert_eq!(freighters[0].len(), count(HullType::MediumSystems));
        assert!(freighters[0].iter().all(|w| sites.contains(w)), "freight serves the generated rocks");
        let colonists = generated_targets(&sim, Role::Colonizer);
        let distinct: BTreeSet<u32> = colonists[1].iter().copied().collect();
        assert!(!colonists[1].is_empty(), "colony ships launch");
        assert_eq!(distinct.len(), colonists[1].len(), "each colony ship to its own world");
        assert_eq!(generated_targets(&sim, Role::Scout)[1].len(), count(HullType::LimitedSystems));
    }

    /// **A hauler whose rock its own empire settles stands down.** Before the
    /// guard it kept shuttling, and whenever the delivery router picked the
    /// center it was standing on, the leg had zero length and rescheduled at
    /// one clock reading forever (the freighter bed, seed 1, at 40.2 yr). This
    /// fixture's router picks another center, so the ablated engine fails the
    /// Reserve assertion rather than the step budget. A seat's miners and its
    /// colony ships share any world that is settleable and ranked an outpost,
    /// which is how the state is reached here.
    #[test]
    fn a_hauler_whose_rock_is_settled_stands_down() {
        let mut sim = fleet_bed(
            1,
            20.0,
            2.0,
            &[
                (0, HullType::LimitedSystems, Class::Meadow, Role::Miner),
                (0, HullType::MediumSystems, Class::Delta, Role::Freighter),
                (0, HullType::MediumSystems, Class::Delta, Role::Colonizer),
            ],
        );
        let sites: BTreeSet<u32> = generated_targets(&sim, Role::Miner)[0].iter().copied().collect();
        let shared: BTreeSet<u32> =
            generated_targets(&sim, Role::Colonizer)[0].iter().copied().filter(|w| sites.contains(w)).collect();
        assert!(!shared.is_empty(), "the bed must settle a mined rock, or it tests nothing");
        let mut steps = 0u64;
        while sim.step() {
            steps += 1;
            assert!(steps < 5_000_000, "stalled at {} yr", sim.clock());
        }
        let settled: BTreeSet<u32> = sim
            .log()
            .iter()
            .filter_map(|r| match r.event {
                LogEvent::ColonyFounded { player: 0, planet, .. } if shared.contains(&planet.0) => Some(planet.0),
                _ => None,
            })
            .collect();
        assert!(!settled.is_empty(), "a mined rock is settled inside the horizon");
        let stood_down = sim.log().iter().any(|r| {
            matches!(r.event, LogEvent::VehicleParked { player: 0, role: Role::Reserve, at, .. } if settled.contains(&at.0))
        });
        assert!(stood_down, "its hauler goes to Reserve there");
    }

    /// Two owned centers for the R-MX8 tests: `origin` holds Yellow above its
    /// next bill and nothing else, so it is long Yellow and still under
    /// pressure; `dest` holds nothing, so it wants every color at full
    /// pressure. Both at whole Band I, co-located with the homeworld.
    fn two_centers(sim: &mut Simulation, abundance: f64) -> (Entity, Entity, [Price; 3]) {
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let here = *sim.world.position.get(home).unwrap();
        let (origin, dest) = (sim.planet_entity[15], sim.planet_entity[16]);
        for &e in &[origin, dest] {
            sim.claim_planet(e, PlayerId(0));
            sim.world.factors.insert(
                e,
                Factors::new(
                    Band::new(3.0),
                    Band::new(3.0).in_kilotons(),
                    Band::new(3.0).in_kilotons(),
                    infra_price_at_band(1, &sim.config),
                ),
            );
            sim.world.position.insert(e, here);
        }
        let bill = sim.next_bill(origin, PlayerId(0)).unwrap();
        *sim.held_at_mut(origin).unwrap() = Minerals { yellow: bill[2].kilotons() + abundance, ..Default::default() };
        *sim.held_at_mut(dest).unwrap() = Minerals::default();
        (origin, dest, bill)
    }

    /// **R-MX8, the author's ruling: a hauler may haul from a center with an
    /// abundance to a center with demand, under the Exchange's journey
    /// discount.** The offer is the abundance in the color the buyer wants and
    /// nothing the origin's own bill claims. A center long a color holds it
    /// above its bill, so its own price for that color is zero (T-147,
    /// [`Simulation::color_pressure_of`]) and the offer stands at any distance:
    /// the discount ranks the centers a hauler could carry to, it does not
    /// withhold the color. The test still binds at a forge, whose price for
    /// every color is full, so a forge keeps its basics from an ordinary
    /// center.
    #[test]
    fn a_center_offers_its_abundance_only_where_the_discounted_price_wins() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
        let (origin, dest, _) = two_centers(&mut sim, 0.05);
        let want = sim.wanted_here(dest, PlayerId(0), &Minerals::default());
        assert!(want.iter().all(|w| *w > Price::ZERO), "the empty center wants every color");
        assert_eq!(sim.color_pressure_of(origin, &Doctrine::default())[2], 0.0, "origin is long Yellow");
        assert!(sim.color_pressure_of(origin, &Doctrine::default())[0] > 0.0, "and bids for the Cyan it lacks");
        assert_eq!(sim.color_pressure_of(dest, &Doctrine::default())[2], 1.0);

        let accel = G * sim.thrust_to_mass(HullType::MediumSystems, Kilotons::new(10.0));
        let none = [Price::ZERO; 4];
        let near = sim.center_offer(PlayerId(0), origin, dest, &Amounts { basic: want, refined: none }, accel).basic;
        assert_eq!(near[0], Price::ZERO, "no Cyan above the bill");
        assert_eq!(near[1], Price::ZERO, "no Magenta above the bill");
        let expect = Price::new(0.05).min(want[2]);
        assert!((near[2] - expect).kilotons().abs() < 1e-12, "the Yellow abundance, capped at the want: {near:?}");

        // The same buyer 200 ly away is offered the same Yellow.
        let at = *sim.world.position.get(dest).unwrap();
        let far = sim.world.position.get(origin).unwrap().add(Vec3::new(200.0, 0.0, 0.0));
        sim.world.position.insert(dest, far);
        let offer = sim.center_offer(PlayerId(0), origin, dest, &Amounts { basic: want, refined: none }, accel).basic;
        assert_eq!(offer, near);
        sim.world.position.insert(dest, at);

        // A forge's price is full on every color, above any discounted bid
        // from a center that is not one.
        sim.world.population.insert(origin, Kilotons::at_tier(BandTier::IV));
        assert!(sim.is_forge(origin));
        assert_eq!(
            sim.center_offer(PlayerId(0), origin, dest, &Amounts { basic: want, refined: none }, accel).basic,
            [Price::ZERO; 3]
        );

        // Nothing moves from a center to itself, and nothing moves unwanted.
        assert_eq!(
            sim.center_offer(PlayerId(0), origin, origin, &Amounts { basic: want, refined: none }, accel),
            Amounts::default()
        );
        assert_eq!(sim.center_offer(PlayerId(0), origin, dest, &Amounts::default(), accel), Amounts::default());
    }

    /// **A center long two colors and short the third prices the third**
    /// (T-147). Its bank holds twice its next bill in Magenta and Yellow and
    /// no Cyan, so its total passes the bill's and the whole-bank pressure
    /// reads zero. Cyan is still bid for, and a hold of Cyan is worth a
    /// voyage to it, while the colors it is long are not.
    #[test]
    fn a_center_short_one_color_bids_for_it_whatever_its_total() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
        let (_, dest, _) = two_centers(&mut sim, 0.0);
        let bill = sim.next_bill(dest, PlayerId(0)).unwrap();
        *sim.held_at_mut(dest).unwrap() =
            Minerals { magenta: 2.0 * bill[1].kilotons(), yellow: 2.0 * bill[2].kilotons(), ..Default::default() };
        assert_eq!(sim.mineral_pressure_of(dest), 0.0, "the total passes the bill");
        let doctrine = sim.doctrine_of(0);
        assert!(sim.willingness_to_pay(dest, &doctrine)[0] > 0.0);
        assert_eq!(sim.willingness_to_pay(dest, &doctrine)[2], 0.0);
        let cyan = Minerals { cyan: 1.0, ..Default::default() };
        let yellow = Minerals { yellow: 1.0, ..Default::default() };
        assert!(sim.demand_value(dest, PlayerId(0), &cyan, &doctrine, false) > 0.0);
        assert_eq!(sim.demand_value(dest, PlayerId(0), &yellow, &doctrine, false), 0.0);
    }

    /// **A center one color short of its bill outbids a center that holds
    /// nothing, under the completion term** (T-147, R-P19): at
    /// `completion_exponent = 1` a color's price is `Σ bill / bill_c` times
    /// its full price when it is all the center lacks, an empty bank pays
    /// what it did, and `0` leaves the per-color price unchanged.
    #[test]
    fn a_center_one_color_short_outbids_an_empty_one_under_the_completion_term() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
        let (origin, dest, _) = two_centers(&mut sim, 0.0);
        let bill = sim.next_bill(dest, PlayerId(0)).unwrap();
        let total: f64 = bill.iter().map(|b| b.kilotons()).sum();
        // `dest` holds all but a tenth of its Cyan; `origin` holds nothing.
        *sim.held_at_mut(dest).unwrap() = Minerals {
            cyan: 0.9 * bill[0].kilotons(),
            magenta: bill[1].kilotons(),
            yellow: bill[2].kilotons(),
            ..Default::default()
        };
        *sim.held_at_mut(origin).unwrap() = Minerals::default();
        let base = sim.doctrine_of(0);
        let flat = Doctrine { completion_exponent: 0.0, ..base };
        let full = Doctrine { completion_exponent: 1.0, ..base };
        assert!((sim.color_pressure_of(dest, &flat)[0] - 0.1).abs() < 1e-12, "the per-color price alone");
        let short = sim.color_pressure_of(dest, &full)[0];
        let want = total / bill[0].kilotons();
        assert!((short - want).abs() < 1e-3 * want, "{short} against {want}");
        assert_eq!(sim.color_pressure_of(dest, &full)[2], 0.0, "a color held in full stays unpriced");
        let empty = sim.color_pressure_of(origin, &full);
        let flat_empty = sim.color_pressure_of(origin, &flat);
        for i in 0..3 {
            assert!((empty[i] - flat_empty[i]).abs() < 1e-3, "an empty bank pays what it did");
        }
        assert!(short > empty[0]);
    }

    /// **A hauler's next leg is priced at every stop, and a claim holds a pile
    /// for it** (T-147). An empty hold detours to the pile of a color its
    /// empire wants, claiming what the buyer wants of it; once one hauler has
    /// claimed all of a small pile, a second is not sent there, and releasing
    /// the claim frees it. A hold already carrying what a center wants, with
    /// no detour allowed, delivers.
    #[test]
    fn a_hauler_prices_its_next_leg_and_claims_the_pile() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let here = *sim.world.position.get(home).unwrap();
        *sim.held_at_mut(home).unwrap() = Minerals::default();
        let (empty, full) = (sim.planet_entity[20], sim.planet_entity[21]);
        assert!(sim.world.owner.get(empty).is_none() && sim.world.owner.get(full).is_none());
        *sim.holding_mut(0, empty) = Minerals::default();
        let small = 0.01 * sim.next_bill(home, PlayerId(0)).unwrap()[0].kilotons();
        *sim.holding_mut(0, full) = Minerals { cyan: small, ..Default::default() };
        sim.shipping[0].at = None;
        sim.refresh_shipping(0);
        assert!(sim.shipping[0].price[0] > 0.0, "an empty bank wants Cyan");
        let hull = HullType::MediumSystems;
        let room = hull.cargo_capacity(&sim.config).kilotons();
        let none = Minerals::default();
        let Some(Next::Pickup(pile, claim, _)) = sim.plan_next(0, hull, here, &none, room, None) else {
            panic!("an empty hold detours to the pile");
        };
        assert_eq!(pile, full);
        assert_eq!(claim[0], small.min(room), "what the pile holds, inside the room");
        let v = Entity(u64::MAX - 1);
        sim.claim_route(v, 0, full, claim);
        assert_eq!(sim.plan_next(0, hull, here, &none, room, None), None, "the pile is claimed");
        sim.release_route(v);
        assert!(matches!(sim.plan_next(0, hull, here, &none, room, None), Some(Next::Pickup(p, _, _)) if p == full));
        assert!(sim.route_reserved.is_empty() && sim.route_claims.is_empty());
        let aboard = Minerals { cyan: small, ..Default::default() };
        assert!(matches!(sim.plan_next(0, hull, here, &aboard, 0.0, None), Some(Next::Deliver(_))));
    }

    /// **A committed delivery is netted against the buyer in a kept price
    /// table, and a seat that reads fresh keeps none** (T-147, appendix §D.56).
    /// Without the netting every hauler deciding before the next read prices
    /// the same shortfall.
    #[test]
    fn a_committed_delivery_nets_against_the_buyer_in_the_price_table() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        *sim.held_at_mut(home).unwrap() = Minerals::default();
        let doctrine = sim.doctrine_of(0);
        assert!(doctrine.freight_price_age_years > 0.0, "the shipped doctrine keeps a table");
        let want = |sim: &Simulation| {
            let rows = sim.shared_demand_rows(PlayerId(0), &sim.doctrine_of(0), false);
            rows.iter().find(|r| r.center == home).unwrap().want
        };
        let before = want(&sim);
        assert!(before[0] > 1.0, "an empty bank is short of Cyan: {before:?}");
        sim.net_committed_delivery(0, home, &Minerals { cyan: 1.0, ..Default::default() });
        let after = want(&sim);
        assert!((before[0] - after[0] - 1.0).abs() < 1e-9, "{before:?} -> {after:?}");
        assert_eq!(before[1], after[1], "only the color carried");

        // Read fresh: no table, nothing to net.
        sim.world.doctrine.get_mut(sim.player_entity[0]).unwrap().freight_price_age_years = 0.0;
        sim.demand_cache.borrow_mut()[0] = None;
        let fresh = want(&sim);
        sim.net_committed_delivery(0, home, &Minerals { cyan: 1.0, ..Default::default() });
        assert!(sim.demand_cache.borrow()[0].is_none());
        assert_eq!(want(&sim), fresh);
    }

    /// **An empty bank pays a rounding crumb with nothing, never NaN** (T-147).
    /// An order paid wholly in supers leaves `price − owed` as a residue near
    /// 1e-18; a forge that has synthesized its last basic holds exactly zero,
    /// and the tolerance admitted the crumb and divided by the empty total.
    #[test]
    fn an_empty_bank_pays_a_crumb_with_nothing() {
        let mut bank = Minerals { red: 1.0, ..Default::default() };
        let taken = bank.try_take_total(Price::new(1e-12)).unwrap();
        for c in Basic::ALL {
            assert_eq!(taken.get_basic(c), 0.0);
            assert_eq!(bank.get_basic(c), 0.0);
        }
        assert_eq!(bank.red, 1.0, "supers are not drawn by a basic payment");
        assert!(bank.try_take_total(Price::new(1e-6)).is_none(), "more than the tolerance is refused");
    }

    /// **A forge's price falls with what it holds** (T-147, the author's
    /// ruling): the full premium on an empty bank, half of it at one Band IV
    /// works stock held, and an ordinary center's full price at
    /// `premium − 1` of them.
    #[test]
    fn a_forges_price_falls_with_what_it_holds() {
        let (mut sim, home) = forge(BandTier::IV, Minerals::default());
        assert!(sim.is_forge(home));
        let doctrine = sim.doctrine_of(0);
        // A premium above an ordinary center's, so the crossing is reached.
        let doctrine = Doctrine { forge_premium: 10.0, ..doctrine };
        let premium = doctrine.forge_premium;
        let b = infra_price_at_band(BandTier::MAX_PLAYABLE.band().bands() as usize, &sim.config).kilotons();
        let at = |sim: &Simulation| sim.demand_of(home, &doctrine)[0];
        assert!((at(&sim) - premium).abs() < 1e-12);
        *sim.held_at_mut(home).unwrap() = Minerals { yellow: b, ..Default::default() };
        assert!((at(&sim) - premium / 2.0).abs() < 1e-12);
        *sim.held_at_mut(home).unwrap() = Minerals { yellow: (premium - 1.0) * b, ..Default::default() };
        assert!((at(&sim) - 1.0).abs() < 1e-12);
        // And with a floor, toward the floor rather than zero.
        let floored = Doctrine { forge_price_floor: 1.0, ..doctrine };
        *sim.held_at_mut(home).unwrap() = Minerals { yellow: 1e9 * b, ..Default::default() };
        assert!((sim.demand_of(home, &floored)[0] - 1.0).abs() < 1e-6);
    }

    /// **A hauler is priced against the shipping backlog** (T-147, R-P19).
    /// Wanted ore waiting at a rock beyond the holds based there is a backlog,
    /// one trip of a new hauler is worth that ore at the price the short center
    /// posts, and a hauler based at the rock takes its hold off the backlog.
    #[test]
    fn a_haulers_price_rises_with_the_ore_waiting_for_one() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let (_, dest, _) = two_centers(&mut sim, 0.0);
        // A center saving for whole Band IV, holding nothing toward it.
        sim.world.factors.get_mut(dest).unwrap().infra = infra_price_at_band(3, &sim.config);
        *sim.held_at_mut(dest).unwrap() = Minerals::default();
        // What the empire's centers want of Yellow, summed.
        let want = sim.unmet_color_demand(PlayerId(0))[2].kilotons();
        let hold = HullType::MediumSystems.cargo_capacity(&sim.config).kilotons();
        assert!(want > 2.0 * hold, "the fixture wants more Yellow than two holds: {want} vs {hold}");
        // Its Yellow waits at a rock no hauler serves.
        let rock =
            (0..sim.planet_entity.len()).map(|k| sim.planet_entity[k]).find(|&e| !sim.world.owner.contains(e)).unwrap();
        *sim.holding_mut(0, rock) = Minerals { yellow: 10.0 * want, ..Default::default() };
        sim.refresh_shipping(0);
        let s = &sim.shipping[0];
        let (r, b, _) = s.backlog[s.best.unwrap()];
        assert_eq!(r, rock.0);
        assert!((b[2] - want).abs() < 1e-9, "the wanted part, none of it lifted yet: {b:?}");
        let (hull, _, value, _) = sim.hauler_quote(0, home);
        assert!(hull.is_some() && value > 0.0, "one trip is worth something: {value}");
        // A hauler based there lifts one hold of it.
        let from = *sim.world.position.get(home).unwrap();
        sim.spawn_freighter(0, home, from, rock, HullType::MediumSystems, 0.0);
        sim.shipping[0].at = None;
        sim.refresh_shipping(0);
        let s = &sim.shipping[0];
        let (_, b, _) = s.backlog[s.best.unwrap()];
        assert!((b[2] - (want - hold)).abs() < 1e-9, "one hold lifted: {b:?}");
        let (_, _, less, _) = sim.hauler_quote(0, home);
        assert!(less <= value);
    }

    /// **The end-to-end form, with the ledger.** A hauler standing on a
    /// settled center with an abundance loads what the offer names, from that
    /// holding and nowhere else, and flies it to the center it was priced
    /// against — and the same hauler at a center with nothing above its bill
    /// stands down as before (R-MX8 leaves that guard as it was).
    #[test]
    fn a_hauler_carries_a_centers_abundance_to_the_center_it_was_priced_against() {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        let (origin, dest, _) = two_centers(&mut sim, 0.05);
        let from = *sim.world.position.get(home).unwrap();
        sim.spawn_freighter(0, home, from, origin, HullType::MediumSystems, 0.0);
        let hauler = Entity(sim.world.entity_count() as u64 - 1);
        sim.world.shuttle.get_mut(hauler).unwrap().destination = dest;

        let want = sim.wanted_here(dest, PlayerId(0), &Minerals::default());
        let accel =
            G * sim.thrust_to_mass(HullType::MediumSystems, HullType::MediumSystems.cargo_capacity(&sim.config));
        let offer = sim
            .center_offer(PlayerId(0), origin, dest, &Amounts { basic: want, refined: [Price::ZERO; 4] }, accel)
            .basic;
        assert!(offer[2] > Price::ZERO, "the fixture offers Yellow");
        let before = sim.held_at(origin).unwrap().basic_total();

        sim.sys_freighter_arrive(hauler);
        let aboard = *sim.world.cargo.get(hauler).unwrap();
        assert!((aboard.yellow - offer[2].kilotons()).abs() < 1e-12, "loads the offer: {aboard:?}");
        assert_eq!(aboard.cyan + aboard.magenta, 0.0);
        let after = sim.held_at(origin).unwrap().basic_total();
        assert!(((before - after).kilotons() - aboard.yellow).abs() < 1e-12, "out of that holding, and conserved");
        let sh = *sim.world.shuttle.get(hauler).unwrap();
        assert_eq!(sh.destination, dest, "to the center the offer was priced against");
        assert!(!sh.outbound);
        assert_eq!(sim.world.role.get(hauler).copied(), Some(Role::Freighter));

        // No abundance: nothing loads and the hauler stands down.
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
        let (origin, dest, _) = two_centers(&mut sim, 0.0);
        sim.spawn_freighter(0, home, from, origin, HullType::MediumSystems, 0.0);
        let hauler = Entity(sim.world.entity_count() as u64 - 1);
        sim.world.shuttle.get_mut(hauler).unwrap().destination = dest;
        sim.sys_freighter_arrive(hauler);
        assert_eq!(sim.world.cargo.get(hauler).unwrap().basic_total(), Price::ZERO);
        assert_ne!(sim.world.role.get(hauler).copied(), Some(Role::Freighter), "stands down");
    }
    /// A homeworld at the population Band synthesis needs, holding `bank`.
    fn forge(pop: BandTier, bank: Minerals) -> (Simulation, Entity) {
        let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
        let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
        sim.world.population.insert(home, Kilotons::at_tier(pop));
        *sim.held_at_mut(home).unwrap() = bank;
        (sim, home)
    }

    /// **A super is made from its own recipe, at Band IV, and the rest is slag**
    /// (galaxy §4.2 and §5.2). Blue is Cyan and Magenta in equal parts at
    /// `Y_super = 2/3`, Yellow is untouched, and nothing leaves the ledger —
    /// the slag standing at the center is exactly what the yield lost. Both
    /// directions: the same order at Band III synthesizes nothing and records
    /// the need instead.
    #[test]
    fn a_super_is_synthesized_from_its_recipe_at_band_iv_and_the_loss_is_slag() {
        let bank = Minerals { cyan: 10.0, magenta: 10.0, yellow: 10.0, ..Default::default() };
        let (mut sim, home) = forge(BandTier::IV, bank);
        let before = sim.mass_ledger();
        let owed = [Price::ZERO, Price::ZERO, Price::new(2.0), Price::ZERO]; // 2 kt of Blue
        sim.synthesize_for(0, home, &owed, Price::new(1.0));
        let after = *sim.held_at(home).unwrap();
        assert!((after.blue - 2.0).abs() < 1e-12, "made what was owed: {after:?}");
        assert!((after.cyan - 8.5).abs() < 1e-12 && (after.magenta - 8.5).abs() < 1e-12, "C+M, half each: {after:?}");
        assert_eq!(after.yellow, 10.0, "Yellow is not in Blue's recipe");
        assert!((sim.world.slag.get(home).unwrap().kilotons() - 1.0).abs() < 1e-12, "3 kt in, 2 out, 1 slag");
        assert!((sim.mass_ledger().total() - before.total()).abs() < 1e-9, "synthesis conserves mass");

        let (mut sim, home) = forge(BandTier::III, bank);
        assert!(sim.take_order(0, home, Price::new(3.0), &owed, None).is_none(), "no forge below Band IV");
        assert_eq!(*sim.held_at(home).unwrap(), bank, "and the holding is untouched");
        assert_eq!(
            sim.standing.get(&home.0).map(|o| o.refined),
            Some(owed),
            "the need is recorded for freight and the book"
        );
    }

    /// **Apex is Red, Green and Blue in equal parts** (the author's ruling) at
    /// `Y_apex = 1/2`, and a forge holding only basics makes all three supers on
    /// the way: 1 kt of apex costs 2 kt of supers, which cost 3 kt of basics,
    /// one kilotonne of each color.
    #[test]
    fn apex_is_made_from_all_three_supers_and_they_from_their_recipes() {
        let bank = Minerals { cyan: 5.0, magenta: 5.0, yellow: 5.0, ..Default::default() };
        let (mut sim, home) = forge(BandTier::IV, bank);
        let before = sim.mass_ledger();
        let owed = [Price::ZERO, Price::ZERO, Price::ZERO, Price::new(1.0)];
        sim.synthesize_for(0, home, &owed, Price::ZERO);
        let after = *sim.held_at(home).unwrap();
        assert!((after.apex - 1.0).abs() < 1e-12, "{after:?}");
        for (got, color) in [(after.cyan, "Cyan"), (after.magenta, "Magenta"), (after.yellow, "Yellow")] {
            assert!((got - 4.0).abs() < 1e-12, "{color}: one kilotonne each went in, {after:?}");
        }
        assert!(after.red.abs() < 1e-12 && after.green.abs() < 1e-12 && after.blue.abs() < 1e-12, "{after:?}");
        assert!((sim.world.slag.get(home).unwrap().kilotons() - 2.0).abs() < 1e-12, "3 kt in, 1 out");
        assert!((sim.mass_ledger().total() - before.total()).abs() < 1e-9);
    }

    /// **A Design bill is paid in what it names** — the refined part exactly,
    /// the rest in basics — and a basics-only Design pays exactly what it
    /// always did. The hull carries the mix (R-IND21), so its salvage returns
    /// the supers it was made of.
    #[test]
    fn a_design_bill_is_paid_in_what_it_names() {
        let bank = Minerals { cyan: 10.0, magenta: 10.0, yellow: 10.0, red: 1.0, ..Default::default() };
        let (mut sim, home) = forge(BandTier::I, bank);
        let bill = DesignBill::coerced([0.8, 0.0, 0.0, 0.0]);
        let (refined, basic) = bill.split(Price::new(1.0));
        assert!((refined[0].kilotons() - 0.8).abs() < 1e-12 && (basic.kilotons() - 0.2).abs() < 1e-12);
        let taken = sim.take_order(0, home, Price::new(1.0), &refined, None).expect("payable from the holding");
        assert!((taken.red - 0.8).abs() < 1e-12 && (taken.basic_total().kilotons() - 0.2).abs() < 1e-12);
        let left = *sim.held_at(home).unwrap();
        assert!((left.red - 0.2).abs() < 1e-12 && (left.basic_total().kilotons() - 29.8).abs() < 1e-12);
        assert!(sim.standing.is_empty());

        assert_eq!(DesignBill::BASICS.split(Price::new(1.0)), ([Price::ZERO; 4], Price::new(1.0)));
        assert_eq!(DesignBill::coerced([-1.0, 0.0, f64::NAN, 0.0]), DesignBill::BASICS, "coerced, not rejected");
        let over = DesignBill::coerced([1.0, 1.0, 0.0, 0.0]);
        assert!((over.refined[0] - 0.5).abs() < 1e-12 && (over.refined[1] - 0.5).abs() < 1e-12);

        let mut roster = Roster::default();
        roster.set_bill(HullType::LimitedContactVehicle, Class::Cairn, bill);
        assert_eq!(roster.bill_for(HullType::LimitedContactVehicle, Class::Cairn), bill);
        assert_eq!(roster.bill_for(HullType::LimitedSystems, Class::Meadow), DesignBill::BASICS);
        roster.set_bill(HullType::LimitedContactVehicle, Class::Cairn, DesignBill::BASICS);
        assert_eq!(roster.bill_for(HullType::LimitedContactVehicle, Class::Cairn), DesignBill::BASICS);
    }

    /// **A hauler fetches the supers an order is waiting for, ahead of ore.**
    /// The center it serves declined a build for want of Red; a pile holding
    /// Red and ore gives up the Red first, only as much as is wanted, and the
    /// delivery lands every tier in the bank. Both directions: with no refined
    /// need, the same pile gives up no Red.
    #[test]
    fn a_hauler_carries_the_supers_a_center_is_waiting_for() {
        for waiting in [true, false] {
            let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
            let home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
            let rock = sim.planet_entity[40];
            let from = *sim.world.position.get(home).unwrap();
            sim.spawn_freighter(0, home, from, rock, HullType::MediumSystems, 0.0);
            let hauler = Entity(sim.world.entity_count() as u64 - 1);
            sim.world.shuttle.get_mut(hauler).unwrap().destination = home;
            sim.holdings
                .elsewhere
                .insert((0, rock.0), Minerals { cyan: 1.0, yellow: 1.0, red: 2.0, ..Default::default() });
            if waiting {
                let need = [Price::new(0.5), Price::ZERO, Price::ZERO, Price::ZERO];
                sim.standing.insert(home.0, StandingOrder::refined(need));
            }
            sim.sys_freighter_arrive(hauler);
            let aboard = *sim.world.cargo.get(hauler).unwrap();
            if waiting {
                assert!((aboard.red - 0.5).abs() < 1e-12, "the Red the order lacks, no more: {aboard:?}");
                assert_eq!(sim.world.shuttle.get(hauler).unwrap().destination, home, "to the center waiting on it");
            } else {
                assert_eq!(aboard.red, 0.0, "no order waits on Red, so none is fetched: {aboard:?}");
            }
            let ledger = sim.mass_ledger().total();
            sim.world.shuttle.get_mut(hauler).unwrap().outbound = false;
            sim.world.shuttle.get_mut(hauler).unwrap().destination = home;
            let bank_red = sim.held_at(home).unwrap().red;
            sim.sys_freighter_arrive(hauler);
            assert!((sim.held_at(home).unwrap().red - bank_red - aboard.red).abs() < 1e-12, "Red lands in the bank");
            assert_eq!(sim.world.cargo.get(hauler).unwrap().total(), Price::ZERO, "the hold is emptied");
            assert!((sim.mass_ledger().total() - ledger).abs() < 1e-9);
        }
    }

    /// **A forge sells what it has forged, and keeps it until delivery.**
    /// Seat 1's homeworld is a Band IV forge holding Magenta and Yellow —
    /// Red's precursors — and seat 0 has a center waiting on Red. The forge's
    /// tick makes Red; the book carries seat 0's bid and seat 1's ask, clears a
    /// contract, and settlement leaves the Red in seat 0's pile at the rock
    /// they share, conserving mass. A forge tick between clearing and delivery
    /// does not turn the sold Red into apex. Below Band IV nothing is forged
    /// and nothing offered.
    #[test]
    fn a_forge_sells_what_it_has_forged_and_keeps_it_until_delivery() {
        let setup = |pop: BandTier| {
            let mut sim = Simulation::with_baseline(test_galaxy(2, 71), test_cfg(71));
            let buyer_home = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
            let forge = sim.world.player_info.get(sim.player_entity[1]).unwrap().home;
            let rock = sim.planet_entity[30];
            for p in 0..2u32 {
                sim.mine_crew.insert((p, rock.0), vec![sim.world.spawn()]);
            }
            let from = *sim.world.position.get(buyer_home).unwrap();
            sim.spawn_freighter(0, buyer_home, from, rock, HullType::MediumSystems, 0.0);
            sim.exchange.haul = sim.haul_per_round();
            sim.world.population.insert(forge, Kilotons::at_tier(pop));
            *sim.held_at_mut(forge).unwrap() = Minerals { magenta: 50.0, yellow: 50.0, ..Default::default() };
            *sim.held_at_mut(buyer_home).unwrap() = Minerals::default();
            let need = [Price::new(0.3), Price::ZERO, Price::ZERO, Price::ZERO];
            sim.standing.insert(buyer_home.0, StandingOrder::refined(need));
            sim.credit(sim.player_entity[0], 500.0);
            sim.forge(1, forge);
            (sim, forge, rock)
        };

        let (mut sim, forge, rock) = setup(BandTier::IV);
        let ys = sim.config.super_yield;
        assert!((sim.held_at(forge).unwrap().red - ys * 100.0).abs() < 1e-9, "the pair is forged into Red");
        sim.post_exchange_offers();
        let red = 3; // Material::Red in Material::ALL
        assert!(sim.exchange.markets[red].bids.iter().any(|b| b.owner == PlayerId(0)), "the waiting center bids");
        assert!(
            sim.exchange.markets[red].asks.iter().any(|a| a.owner == PlayerId(1) && a.entity == forge.0),
            "the forge offers what it forged"
        );
        sim.clear_exchange();
        let deals: Vec<_> = sim.exchange.contracts.iter().map(|(&id, c)| (id, *c)).collect();
        let (id, c) = *deals.iter().find(|(_, c)| c.color == Material::Red).expect("a contract for Red");
        assert_eq!((c.buyer, c.seller, c.seller_center), (PlayerId(0), PlayerId(1), forge));
        // Green and Blue arrive: a balanced set beside the sold Red becomes
        // apex, and the sold Red stays.
        let held_red = sim.held_at(forge).unwrap().red;
        sim.held_at_mut(forge).unwrap().add(Material::Green, held_red);
        sim.held_at_mut(forge).unwrap().add(Material::Blue, held_red);
        sim.forge(1, forge);
        assert!((sim.held_at(forge).unwrap().red - c.qty).abs() < 1e-9, "the sold Red is kept back from apex");
        let before = sim.mass_ledger().total();
        sim.sys_contract_due(id);
        assert_eq!(sim.exchange_defaults(), 0, "the forge delivered");
        assert!((sim.holding(0, rock).map_or(0.0, |m| m.red) - c.qty).abs() < 1e-9, "in the buyer's pile");
        let after = sim.mass_ledger().total();
        assert!((after - before).abs() < 1e-12 * before, "settlement conserves mass: {before} -> {after}");

        let (mut sim, forge, _) = setup(BandTier::III);
        assert_eq!(sim.held_at(forge).unwrap().red, 0.0, "no forge below Band IV");
        sim.post_exchange_offers();
        assert!(sim.exchange.markets[red].asks.is_empty(), "nothing forged, nothing offered");
    }

    /// **Supply runs** (T-146, the author's rulings): a yard waiting on a
    /// super is sent it by an idle hauler from a forge of its own empire, free;
    /// with that Doctrine off, a hauler buys it at a rival's forge at the
    /// floor price, purse to purse. Mass is conserved on both runs.
    #[test]
    fn a_supply_run_brings_a_yard_its_supers_from_its_own_forge_or_a_rivals() {
        let run = |own_forge: bool| {
            let mut sim = Simulation::with_baseline(test_galaxy(2, 71), test_cfg(71));
            let yard = sim.world.player_info.get(sim.player_entity[0]).unwrap().home;
            let forge = if own_forge {
                let f = sim.planet_entity[40];
                sim.claim_planet(f, PlayerId(0));
                f
            } else {
                sim.world.doctrine.get_mut(sim.player_entity[0]).unwrap().forge_supply_runs = false;
                sim.world.player_info.get(sim.player_entity[1]).unwrap().home
            };
            let seller = sim.world.owner.get(forge).unwrap().0;
            sim.world.population.insert(forge, Kilotons::at_tier(BandTier::IV));
            *sim.held_at_mut(forge).unwrap() = Minerals { red: 1.0, ..Default::default() };
            sim.note_forge(seller as usize, forge);
            let need = [Price::new(0.3), Price::ZERO, Price::ZERO, Price::ZERO];
            sim.standing.insert(yard.0, StandingOrder::refined(need));
            let from = *sim.world.position.get(yard).unwrap();
            let rock = sim.planet_entity[30];
            sim.spawn_freighter(0, yard, from, rock, HullType::MediumSystems, 0.0);
            let h = Entity(sim.world.next - 1);
            sim.world.shuttle.remove(h);
            sim.release_to_reserve(h, Role::Freighter, *sim.world.planet_id.get(yard).unwrap());
            sim.credit(sim.player_entity[0], 500.0);
            let purses = (sim.purse_of(PlayerId(0)), sim.purse_of(PlayerId(1)));
            let before = sim.mass_ledger().total();
            sim.seek_supers(0, yard);
            let leg = sim.side_runs.remove(&h.0).expect("a run starts");
            assert!(matches!(leg, SideRun::SuperPickup { source, .. } if source == forge));
            sim.super_leg(h, leg);
            let leg = sim.side_runs.remove(&h.0).expect("it flies to the yard");
            sim.super_leg(h, leg);
            assert!((sim.held_at(yard).unwrap().red - 0.3).abs() < 1e-12, "the yard has its Red");
            assert!((sim.held_at(forge).unwrap().red - 0.7).abs() < 1e-12, "out of the forge");
            assert!(sim.reserve_freighters[0].contains(&h), "the hauler stands down");
            let after = sim.mass_ledger().total();
            assert!((after - before).abs() < 1e-12 * before, "mass conserved: {before} -> {after}");
            (sim, purses)
        };
        let (sim, (b0, b1)) = run(true);
        assert_eq!((sim.purse_of(PlayerId(0)), sim.purse_of(PlayerId(1))), (b0, b1), "one empire pays itself nothing");
        assert_eq!(sim.supply_stats().runs_own, 1);
        let (sim, (b0, b1)) = run(false);
        let cost = 0.3 * sim.refined_floor(&sim.doctrine_of(1), 0);
        assert!(cost > 0.0);
        assert!((sim.purse_of(PlayerId(0)) - (b0 - cost)).abs() < 1e-9, "the buyer pays the floor price");
        assert!((sim.purse_of(PlayerId(1)) - (b1 + cost)).abs() < 1e-9, "the seller is paid it");
        assert_eq!(sim.supply_stats().runs_rival, 1);
    }

    /// **A forge forges** (galaxy §4.5, the author's ruling). With `9 / 9 / 3`
    /// kt of Cyan / Magenta / Yellow, the balanced `3` of each makes `Y_super ·
    /// 3` of every super, the Cyan and Magenta left over make Blue, and the
    /// balanced part of the supers becomes apex — leaving Blue and no basic.
    /// Mass is conserved, the yield's loss is slag, and none of the forge's
    /// basics are available to any other draw.
    #[test]
    fn a_forge_forges_pairs_into_supers_and_balanced_supers_into_apex() {
        let bank = Minerals { cyan: 9.0, magenta: 9.0, yellow: 3.0, ..Default::default() };
        let (mut sim, home) = forge(BandTier::IV, bank);
        assert_eq!(sim.available_at(home).basic_total(), Price::ZERO, "a forge's basics are its synthesis's");
        let (ys, ya) = (sim.config.super_yield, sim.config.apex_yield);
        let before = sim.mass_ledger().total();
        sim.forge(0, home);
        let h = *sim.held_at(home).unwrap();
        let each = ys * 3.0;
        assert!(h.basic_total().kilotons() < 1e-12, "every basic is paired: {h:?}");
        assert!(h.red.abs() < 1e-12 && h.green.abs() < 1e-12, "Red and Green went into apex: {h:?}");
        assert!((h.blue - ys * 12.0).abs() < 1e-9, "the leftover Cyan and Magenta make Blue: {h:?}");
        assert!((h.apex - ya * 3.0 * each).abs() < 1e-9, "the balanced supers make apex: {h:?}");
        assert!(sim.world.slag.get(home).is_some_and(|s| s.kilotons() > 0.0), "the yield's loss is slag");
        assert!((sim.mass_ledger().total() - before).abs() < 1e-9, "forging conserves mass");

        // Below Band IV a center forges nothing and its basics are its own.
        let (mut sim, home) = forge(BandTier::III, bank);
        assert_eq!(sim.available_at(home), bank);
        sim.forge(0, home);
        assert_eq!(*sim.held_at(home).unwrap(), bank);
    }

    /// **A declined decision waits on the events that can change it** (the
    /// author's rulings: no decision has a cadence of its own, and a decision
    /// is conditioned on an event). A center too poor for anything declines;
    /// on later ticks it is not asked again until its bank reaches the
    /// cheapest price it could not pay, or its population crosses a band.
    #[test]
    fn a_declined_decision_waits_on_its_events() {
        let (mut sim, home) = forge(BandTier::II, Minerals::default());
        assert!(!sim.commit_one_build(home), "an empty bank buys nothing");
        assert!(sim.still_declined(home), "nothing it waits on has moved");
        let above = sim.declined[&home.0].above;
        sim.held_at_mut(home).unwrap().add_basic(Basic::Cyan, above.kilotons() * 0.5);
        assert!(sim.still_declined(home), "half the price is still short of it");
        sim.held_at_mut(home).unwrap().add_basic(Basic::Cyan, above.kilotons());
        assert!(!sim.still_declined(home), "the bank reached the price: ask again");

        let (mut sim, home) = forge(BandTier::II, Minerals::default());
        assert!(!sim.commit_one_build(home));
        sim.world.population.insert(home, Kilotons::at_tier(BandTier::III));
        assert!(!sim.still_declined(home), "a population band crossed: ask again");
    }

    /// **A forge builds for its survival and nothing else, and its survival
    /// is kept back from the forge** (the author's ruling: forging outweighs
    /// almost anything but immediate survival). Under the missile card's
    /// sentry ratio a forge orders the sentries it lacks and keeps their price
    /// in basics; without it the yard is idle, however rich.
    #[test]
    fn a_forge_builds_only_for_its_survival() {
        let bank = Minerals { cyan: 30.0, magenta: 30.0, yellow: 30.0, ..Default::default() };
        let (mut sim, home) = forge(BandTier::IV, bank);
        assert!(!sim.commit_one_build(home), "no sentry is wanted, so the forge builds nothing");
        let pe = sim.player_entity[0];
        sim.world.doctrine.get_mut(pe).unwrap().sentry_ratio = crate::cards::MISSILE_SENTRY_RATIO;
        let reserve = sim.survival_reserve(home);
        assert!(reserve > Price::ZERO, "the sentries it lacks are priced");
        sim.forge(0, home);
        let left = sim.held_at(home).unwrap().basic_total();
        assert!((left - reserve).kilotons().abs() < 1e-9, "the forge keeps back exactly its survival: {left:?}");
        assert!(sim.commit_one_build(home), "the forge builds a sentry");
        assert_eq!(sim.sentries.get(&home.0).map_or(0, |s| s.len()), 1);
    }

    /// **A run under a super-billed Design: forged, built, and conserved.**
    /// Every seat's colonizer and miner Designs are written 25% Red — the
    /// state a tier-3 card's Design write leaves — and the run must forge Red,
    /// build hulls out of it, and weigh the same at the end as at the start.
    /// A forge builds them itself: a Design paid in supers is priced higher
    /// than forging (R-MX17, the author's ruling).
    #[test]
    fn a_super_billed_design_is_forged_and_built_with_mass_conserved() {
        let mut cfg = test_cfg(11);
        cfg.horizon_years = SUPER_BED_HORIZON;
        cfg.biosphere_regen_rate = 0.0;
        let mut sim = Simulation::with_baseline(test_galaxy(3, 11), cfg);
        sim.set_log_filter(LogFilter::none().with(crate::log::LogCategory::Production));
        for p in 0..3 {
            let pe = sim.player_entity[p];
            let roster = sim.world.roster.get_mut(pe).unwrap();
            let bill = DesignBill::coerced([0.25, 0.0, 0.0, 0.0]);
            roster.set_bill(HullType::MediumSystems, Class::Delta, bill);
            roster.set_bill(HullType::LimitedSystems, Class::Meadow, bill);
        }
        let before = sim.mass_ledger();
        sim.run();
        let made: f64 = sim
            .log()
            .iter()
            .filter_map(|r| match r.event {
                LogEvent::Synthesized { material: Material::Red, made, .. } => Some(made),
                _ => None,
            })
            .sum();
        let red_hulls = (0..sim.world.next)
            .filter(|&i| sim.world.hull_minerals.get(Entity(i)).is_some_and(|m| m.red > 0.0))
            .count();
        assert!(made > 0.0, "no forge made Red: the bed must reach population Band IV");
        assert!(red_hulls > 0, "no hull was built out of Red");
        let after = sim.mass_ledger();
        let drift = (after.total() - before.total()).abs() / before.total();
        assert!(drift < 1e-9, "mass is not conserved: {:#?}", before.delta(&after));
    }

    /// **A twin is built from supers where the yard can pay it, and wanted
    /// where it cannot** (`FleetSeeding::twin_bill`, appendix §D.35). The
    /// Design is built on its own bill meanwhile, so the yard is never blocked.
    #[test]
    fn a_twin_is_paid_in_supers_where_it_can_be_and_wanted_where_not() {
        let twin = DesignBill::coerced([1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0, 0.0]);
        let price = Price::new(0.3);
        let (h, c) = (HullType::MediumSystems, Class::Delta);

        // Holding the supers: the twin.
        let bank =
            Minerals { cyan: 1.0, magenta: 1.0, yellow: 1.0, red: 0.2, green: 0.2, blue: 0.2, ..Default::default() };
        let (mut sim, home) = forge(BandTier::I, bank);
        sim.world.roster.get_mut(sim.player_entity[0]).unwrap().set_twin(Some(twin));
        assert_eq!(sim.bill_at(0, home, h, c, price), twin);
        let doctrine = sim.doctrine_of(0);
        sim.want_twin(0, home, &doctrine, BuildOrder::Hull { hull_type: h, class: c });
        assert!(!sim.standing.contains_key(&home.0), "a payable twin is built, not wanted");

        // Not holding them, and no forge to make them: the Design's own bill,
        // and the twin's supers are the center's standing want.
        let bank = Minerals { cyan: 1.0, magenta: 1.0, yellow: 1.0, ..Default::default() };
        let (mut sim, home) = forge(BandTier::I, bank);
        sim.world.roster.get_mut(sim.player_entity[0]).unwrap().set_twin(Some(twin));
        assert_eq!(sim.bill_at(0, home, h, c, price), DesignBill::BASICS);
        let doctrine = sim.doctrine_of(0);
        sim.want_twin(0, home, &doctrine, BuildOrder::Hull { hull_type: h, class: c });
        let want = sim.standing.get(&home.0).expect("the twin is wanted").refined;
        let each = sim.design_price(&doctrine, h, c).kilotons() / 3.0;
        for (i, w) in want.iter().take(3).enumerate() {
            assert!((w.kilotons() - each).abs() < 1e-12, "super {i}: {w:?}");
        }
        assert_eq!(sim.refined_short(home)[0], want[0], "the want is what the refined book bids for");
    }

    /// **A bed seeded with twins builds hulls out of supers, bids for them,
    /// and conserves mass.**
    #[test]
    fn a_twin_bed_builds_from_supers_with_mass_conserved() {
        let twin = DesignBill::coerced([1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0, 0.0]);
        let mut g = GalaxyConfig::new(3, 11);
        g.planet_count = 200;
        let seeding = crate::galaxy::FleetSeeding { twin_bill: Some(twin), ..Default::default() };
        let galaxy = Galaxy::generate_with(g, seeding).unwrap();
        let mut cfg = test_cfg(11);
        cfg.horizon_years = SUPER_BED_HORIZON;
        cfg.biosphere_regen_rate = 0.0;
        let mut sim = Simulation::with_baseline(galaxy, cfg);
        sim.set_log_filter(LogFilter::none().with(crate::log::LogCategory::Production));
        for p in 0..3 {
            assert_eq!(sim.world.roster.get(sim.player_entity[p]).unwrap().twin(), Some(twin));
        }
        let before = sim.mass_ledger();
        sim.run();
        // A colonizer's hull becomes its colony's infrastructure, so the
        // builds are counted where they are paid, not where the hulls stand.
        let paid: f64 = sim
            .log()
            .iter()
            .filter_map(|r| match r.event {
                LogEvent::BuildApplied { refined_paid, .. } => Some(refined_paid),
                _ => None,
            })
            .sum();
        assert!(paid > 0.0, "no hull was paid for in supers");
        let bids: u64 = (3..6).map(|i| sim.exchange.posted[i].0).sum();
        assert!(bids > 0, "no center bid for a super");
        // A hull in Reserve carries nothing: a side run that takes one writes
        // its hold (appendix §D.53).
        for p in 0..3 {
            for &e in &sim.reserve_freighters[p] {
                assert!(sim.world.cargo.get(e).is_none_or(|c| c.total() <= Price::new(1e-9)), "laden in Reserve");
            }
        }
        let after = sim.mass_ledger();
        let drift = (after.total() - before.total()).abs() / before.total();
        assert!(drift < 1e-9, "mass is not conserved: {:#?}", before.delta(&after));
    }

    /// **Priced production: what a standing order owes is reserved** (the
    /// author's ruling, matching §10.4). A center waiting on Red for a Design
    /// reserves the Red it holds and the order's basic share; another order
    /// draws only on the rest, and fails where it would have eaten into the
    /// reservation. The standing order itself pays from the whole holding. At a
    /// forge the precursors it would draw to make the missing Red are reserved
    /// too.
    #[test]
    fn a_standing_order_reserves_what_it_owes_from_cheaper_orders() {
        let bank = Minerals { cyan: 0.5, magenta: 0.25, yellow: 0.25, red: 0.3, ..Default::default() };
        let (mut sim, home) = forge(BandTier::I, bank);
        let design = (HullType::MediumSystems, Class::Delta);
        let owed = [Price::new(0.5), Price::ZERO, Price::ZERO, Price::ZERO];
        sim.standing.insert(home.0, StandingOrder { design: Some(design), refined: owed, basic: Price::new(0.2) });
        let avail = sim.available_at(home);
        assert_eq!(avail.red, 0.0, "the Red held is the standing order's");
        assert!((avail.basic_total().kilotons() - 0.8).abs() < 1e-12, "its basic share is out: {avail:?}");
        assert!(sim.take_order(0, home, Price::new(0.9), &[Price::ZERO; 4], None).is_none(), "0.9 > 0.8 free");
        let taken = sim.take_order(0, home, Price::new(0.7), &[Price::ZERO; 4], None).expect("0.7 fits");
        assert!((taken.basic_total().kilotons() - 0.7).abs() < 1e-12);
        let left = *sim.held_at(home).unwrap();
        assert!(left.basic_total().kilotons() + 1e-12 >= 0.2 && left.red == 0.3, "the reservation stands: {left:?}");

        // A forge: the Red it lacks would be made from Magenta and Yellow, so
        // those are reserved before anything else may spend them.
        let bank = Minerals { cyan: 1.0, magenta: 1.0, yellow: 1.0, ..Default::default() };
        let (mut sim, home) = forge(BandTier::IV, bank);
        sim.standing.insert(home.0, StandingOrder { design: Some(design), refined: owed, basic: Price::ZERO });
        assert_eq!(sim.available_at(home).basic_total(), Price::ZERO, "a forge's basics are its synthesis's");
        let avail = sim.free_of_order(home);
        assert!((avail.magenta - 0.625).abs() < 1e-12 && (avail.yellow - 0.625).abs() < 1e-12, "{avail:?}");
        assert_eq!(avail.cyan, 1.0, "Cyan is not in Red's recipe");
        // And with no standing order the holding is free of any order, exactly.
        sim.standing.clear();
        assert_eq!(sim.free_of_order(home), bank);
    }

    /// **The refined book sells only what no center of yours is waiting on**
    /// (matching §10.4). Two centers of one empire: one holds 1 kt of Red
    /// spare, the other waits on 0.4 kt. The ask is 0.6 kt; with nobody
    /// waiting it is the whole kilotonne.
    #[test]
    fn an_empire_does_not_sell_what_its_own_centers_wait_on() {
        for waiting in [true, false] {
            let mut sim = Simulation::with_baseline(test_galaxy(2, 3), SimConfig::new(3));
            let (origin, dest, _) = two_centers(&mut sim, 0.0);
            sim.held_at_mut(origin).unwrap().red = 1.0;
            if waiting {
                let need = [Price::new(0.4), Price::ZERO, Price::ZERO, Price::ZERO];
                sim.standing.insert(dest.0, StandingOrder::refined(need));
            }
            sim.post_exchange_offers();
            let asked: f64 = sim.exchange.markets[3]
                .asks
                .iter()
                .filter(|a| a.owner == PlayerId(0) && a.entity == origin.0)
                .map(|a| a.qty)
                .sum();
            let expect = if waiting { 0.6 } else { 1.0 };
            assert!((asked - expect).abs() < 1e-12, "waiting {waiting}: asked {asked}");
        }
    }
}
