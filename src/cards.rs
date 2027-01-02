//! **The card layer — tier-0 placeholders and the one inbound channel.**
//!
//! `Hyades_standing_layer_and_observation.md` §0 makes every card a *tree
//! card*, and makes Doctrine and Design **state written only by tree cards**.
//! That is the shape here: a card's whole job is to write standing-layer state,
//! and the three things it can write are exactly the three the engine already
//! stores — [`Doctrine`], the [`Roster`](crate::sim::Roster), and per-player
//! knowledge.
//!
//! ## What is real and what is a placeholder
//!
//! **Real:** card identity, the six trees, the three slants, mineral cost,
//! targets, legality, the coercion rule, and three effect families that write
//! live engine state ([`CardEffect::DiscloseScans`],
//! [`CardEffect::WriteDoctrine`], [`CardEffect::UnlockDesign`]).
//!
//! **Placeholder:** the *flavour names, costs, and the specific effect assigned
//! to each of the 18 tier-0 slots.* Card text is the author's own and none of
//! it is written yet; `TIER0` is scaffolding that makes the layer testable, not
//! a proposal about what the cards should be. Effects that need systems the
//! engine does not have — combat, the Exchange, `$` — are
//! [`CardEffect::NotYetImplemented`] rather than silently doing nothing, so a
//! run can *count* how many plays were inert.
//!
//! ## The coercion rule (net §5.1)
//!
//! An illegal order is **replaced by the default order, never rejected**.
//! Legality is a pure function of state every client already has, so every
//! client coerces identically with no message exchanged. Rejecting instead of
//! coercing is how a lockstep system desyncs. [`Order::coerce`] is that rule,
//! and it is the only place it lives.
//!
//! ## Write capability is partitioned by tree — specified, not yet enforced
//!
//! `Hyades_card_contract.md` §10: **a standing-layer write whose realization can
//! reduce a player's population may appear only on a `Tree::Warfare` card.**
//! Nothing below enforces that yet (**T-109**), and the gap is not cosmetic —
//! nothing in [`CardEffect`] or [`DoctrineWrite`] distinguishes a write that
//! raises a ceiling from one that lowers it, because both are an `f64`. So a
//! mis-slotted card compiles, runs, and reports a plausible number.
//!
//! The predicate reads the write's **argument**, not its variant, and
//! [`TIER0`]'s own card 5 is why: it is `Growth` carrying
//! `BiosphereRegen(1.5)`, and that variant is population-lethal at any factor
//! below `1.0` while `1.5` is harmless. Two enforcement points are specified —
//! a `const` assertion over [`TIER0`] (static, fails the build) and a coercion
//! in [`Order::coerce`] (for when the list becomes data). Legality is a pure
//! function of `(card.tree, card.effect)`, which every client holds, so the
//! coercion needs no message and cannot desync.
//!
//! **The license is currently worth nothing to its holder**, which is a separate
//! work item: no output function in the engine reads population
//! (`Hyades_industry.md` §1.8, **T-107**), so a population kill costs its target
//! nothing per year.
//!
//! ## Politics cards are not opt-in
//!
//! `Hyades_politics_trade_and_intelligence.md` §6: an opponent may initiate
//! trade or shared intelligence **without your consent**. [`Target::Player`]
//! therefore names a *subject*, not a partner, and no handshake exists anywhere
//! in this module. That is deliberate — a consent channel would be a second
//! inbound path across the presentation seam (design law #15), and the whole
//! anti-collusion thesis (§0 of that spec) depends on these effects being
//! purchasable alone.

use crate::autopilot::Doctrine;
use crate::galaxy::PlayerId;
use crate::resources::Basic;
use crate::sim::{Class, HullType};

/// The six trees (`Hyades_command_cards.md` §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tree {
    Warfare,
    Production,
    Politics,
    Growth,
    Expansion,
    Technology,
}

impl Tree {
    pub const ALL: [Tree; 6] =
        [Tree::Warfare, Tree::Production, Tree::Politics, Tree::Growth, Tree::Expansion, Tree::Technology];
}

/// Where a tier-0 card sits on the slant axis (std §2).
///
/// Slant is **σ read from the other side of the table** (design law #9), so
/// this is not a power level — it is how much the play tells a watcher about
/// whether you meant it. The σ→value curve must stay **convex** or everyone
/// opens inscrutable and the yomi channel carries nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slant {
    /// Useful whether or not you descend this tree. Low σ.
    Inscrutable,
    /// Partly conditional. Mid σ.
    Balanced,
    /// Strongly conditional — playing it and not continuing is a real loss.
    LessGuarded,
}

/// A card's identity: its index into [`TIER0`]. Stable, and the value the
/// netcode's 144-byte frame carries as `card_id` (net §4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CardId(pub u16);

/// What a card does. Every variant either writes standing-layer state the
/// engine actually has, or says out loud that it cannot yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardEffect {
    /// **Politics tier 0 — publish planetary scan data.**
    ///
    /// The one tier-0 card whose value is *game-phase dependent by
    /// construction* (politics §5.2): decisive while the galaxy is dark, waste
    /// paper once coverage is near-total. No balance scaffolding is needed to
    /// stop it dominating, because the phase does the balancing.
    ///
    /// `subject` is whose knowledge is published, and it need not be the
    /// player playing the card — publishing *someone else's* holdings is the
    /// attack (politics §5.3), and it is not opt-in.
    DiscloseScans,
    /// Write a field of the player's own [`Doctrine`] — the standing layer's
    /// policy half. Doctrine dies on retasking, so this leaks temporally
    /// (std §2).
    WriteDoctrine(DoctrineWrite),
    /// Unlock a `(hull, class)` design — the standing layer's Design half.
    /// Design is permanent and strictly earlier-is-better, so this leaks
    /// spatially and never goes stale (std §5).
    UnlockDesign(HullType, Class),
    /// **Say what a Design is paid in** — the share of its hull's price in
    /// Red, Green, Blue and apex, the rest in basics (`sim::DesignBill`).
    ///
    /// The author's ruling: a card's cost in supers is what its Design writes
    /// do to production orders. Tiers 1 and 2 write none of this; a tier-3
    /// card's Designs are super-dominated; a win condition's are paid in apex.
    /// Coerced, never rejected: negative shares floor at zero and a set summing
    /// past one is scaled to one.
    WriteDesignBill(HullType, Class, [f64; 4]),
    /// Write one field of the empire's **works** state — the industrial half of
    /// the standing layer (`Hyades_industry.md` §6.2, T-75b).
    ///
    /// **The write is recorded, not applied.** The engine stores the
    /// `(CardId, WorksWrite)` pair and re-derives [`Works`] with
    /// [`Works::fold`], which accumulates in `CardId` order. Applying the
    /// factor to a running product at play time would accumulate in *play*
    /// order, and float multiplication is not associative — two players who
    /// played the same cards in different orders would hold state differing in
    /// its last bits, which is a desync (§6.5, and the same lesson as
    /// `holdings_centroid`).
    WriteWorks(WorksWrite),
    /// The effect needs a system the engine does not have yet — combat, the
    /// Exchange, `$`, the counter-graph. Counted rather than hidden, so a run
    /// can report how much of the card layer is still scaffolding.
    NotYetImplemented,
}

/// The Doctrine fields a tier-0 card may move. Deliberately a closed set: a
/// card that could write *any* field would make Doctrine a free-form inbound
/// channel rather than standing-layer state with a card-shaped write surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DoctrineWrite {
    /// Scale `growth_rate` — Growth's mouth.
    GrowthRate(f64),
    /// Scale `survey_vehicles` — Expansion's mouth.
    SurveyVehicles(i32),
    /// Scale `biosphere_regen_bonus` — the Greening/Growth ecology lever (L6).
    BiosphereRegen(f64),
    /// Set `reinvest_bias` — Production's deepen-vs-expand dial.
    ReinvestBias(f64),
    /// **Arm the frontier — Warfare's mouth, and the tree's only Doctrine
    /// write** (`Hyades_warfare_tree.md` §8.2).
    ///
    /// Moves survey onto the Contact family and opens the General Contact whole Band
    /// of the colonizer ladder, together. They are one write because they are
    /// one decision: an empire that arms what it sends out has armed what it
    /// sends out, and splitting them would let a player buy the cheap half of
    /// a slant (design law #9 — a card's slant *is* how much it would only be
    /// worth playing if you meant it).
    ///
    /// **And it blockades** (T-123, R-WAR16): pickets stand at the rival
    /// ports this empire has seen launch the most and strike the colony ships
    /// leaving them. That is the fight the armed family exists for — the one
    /// place a colony ship can be met with nothing to guess — and the card
    /// reached `W` through no other path (T-122). It carries its own supply:
    /// a reserve of [`ARMED_FRONTIER_BLOCKADERS`] hulls, and the claim branch
    /// that lets a center saving for a world build one ahead of survey.
    ///
    /// **And an armed colonizer holds the frontier after it founds** (T-125,
    /// author's specification): `picket_after_founding`, §8.2's third write. It
    /// reaches only hulls whose Design mounts weapons — the General Contact
    /// colonizer — so a Medium Systems colonizer still becomes its colony's
    /// stock. T-116 measured this write at −287.8 `W_0` on a bed where every
    /// colonizer kept its hull and nothing could be struck; that measurement
    /// is superseded rather than answered (warfare §8.17).
    ArmedFrontier,
    /// **Post missile sentries at every center** — the Technology missile
    /// card's Doctrine half (T-139, `Hyades_technology_tree.md` §9).
    ///
    /// A floor of [`MISSILE_SENTRY_RATIO`] on `Doctrine::sentry_ratio` — sentry
    /// mass per kilotonne a center holds and houses — so a later write that
    /// asks for more is not undone. It moves no role onto the missile Design but the sentry —
    /// the author's ruling that a missile belongs on a hull that serves near a
    /// center, where its magazine is refilled without a supply line.
    MissileSentries,
    /// **How this empire's yards get supers** (T-146): `own` sets
    /// `Doctrine::forge_supply_runs`, `rival` sets
    /// `Doctrine::buy_from_rival_forges`. No card in the table writes it yet.
    SuperSupply { own: bool, rival: bool },
}

/// **Sentry mass per kilotonne defended that the missile card writes**
/// (T-139) — **placeholder magnitude** (R-TECH24). At the shipped ladder a
/// sentry is 0.03 kt, so a center orders one per 3,000 kt it holds and
/// houses: about one at a homeworld at 300 yr and about 660 at 800 yr on the
/// 3-seat bed, where the median center holds 371 kt and orders none.
pub const MISSILE_SENTRY_RATIO: f64 = 1e-5;

/// **How many hulls the armed frontier keeps on blockade** (T-123) —
/// **placeholder magnitude** (R-WAR19). A floor on `picket_reserve`, not a
/// set, so a later write that asks for more is not undone. 128 since T-125:
/// the card's effect rose from 8 to 128 and stopped (appendix §D.4).
pub const ARMED_FRONTIER_BLOCKADERS: usize = 128;

/// A card's target. The closed set card §1 requires, and the reason the wire
/// protocol can be fixed-width (net §0).
///
/// R-C1 ratified the set (card §1.1): every card takes exactly one target, of
/// eight kinds — hex, set of hexes, empire, set of empires, hull class, ship
/// role, mineral tier, or null. Two are built here: null and empire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Self or global — no referent needed.
    None,
    /// Another empire. **Not a partner — a subject.** No consent is sought.
    Player(PlayerId),
}

/// **Whether a card's design is ratified** (`Hyades_provisional_cards.md` §0).
///
/// Every card in the table is `Provisional` until the author ratifies it, and
/// each carries its own R-code so the ratification has one place to happen.
/// The status is bookkeeping for readers of the table: nothing in the
/// simulation reads it, so ratifying a card changes no run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Subject to ratification under the named R-code (`R-CARD<n>`).
    Provisional { r_code: &'static str },
    /// Ratified under the named R-code, which is closed.
    Ratified { r_code: &'static str },
}

impl Status {
    /// The R-code the card's ratification is tracked under.
    pub const fn r_code(&self) -> &'static str {
        match self {
            Status::Provisional { r_code } | Status::Ratified { r_code } => r_code,
        }
    }
}

/// One tier-0 card.
#[derive(Clone, Copy, Debug)]
pub struct Card {
    pub id: CardId,
    pub tree: Tree,
    pub slant: Slant,
    /// Mineral cost, in the same unit as everything else (design law #11).
    /// **Placeholder magnitudes** — the slant triad's cost *ratios* (std §2:
    /// Floor 5:4:3, Default 3:2:1, Peak 4:2:1) are the ratified shape, and
    /// these numbers do not yet implement them. R-P11.
    pub cost: f64,
    /// **The writes this card lays down, applied in order.**
    ///
    /// A list rather than one effect because
    /// `Hyades_warfare_tree.md` §8.2 specifies its first card as *"one Design
    /// write, three Doctrine writes"* — a card is a bundle of writes, and the
    /// pairing is the design position rather than an implementation detail.
    /// Design is permanent and earlier-is-better while Doctrine is revisable
    /// and best played informed (std §5, R-O37), so a card carrying both has
    /// the **narrower** of the two value distributions, not the wider. That is
    /// the reason to ship them as one card and it is a prediction §4's method
    /// can check.
    ///
    /// Applied in slice order, which is fixed at compile time and therefore
    /// identical on every client — the same requirement
    /// [`CardEffect::WriteWorks`] meets by folding in `CardId` order.
    pub effects: &'static [CardEffect],
    /// Whether the card needs a `Target::Player`. Checked in coercion.
    pub needs_subject: bool,
    /// Provisional or ratified, and the R-code that decides it.
    pub status: Status,
}

impl Card {
    /// The card's single effect, for the fourteen cards that have exactly one.
    /// `None` for a card carrying a bundle — a caller that needs to summarize
    /// one of those must say so rather than silently reading the first write.
    pub fn sole_effect(&self) -> Option<CardEffect> {
        match self.effects {
            [one] => Some(*one),
            _ => None,
        }
    }

    /// Does this card lay down `effect` anywhere in its bundle?
    pub fn writes(&self, effect: CardEffect) -> bool {
        self.effects.contains(&effect)
    }
}

/// **Each tier-0 card's R-code**, by index: `TIER0[i]` is `R_CODES[i]`
/// (`Hyades_provisional_cards.md` §2).
const R_CODES: [&str; 18] = [
    "R-CARD1", "R-CARD2", "R-CARD3", "R-CARD4", "R-CARD5", "R-CARD6", "R-CARD7", "R-CARD8", "R-CARD9", "R-CARD10",
    "R-CARD11", "R-CARD12", "R-CARD13", "R-CARD14", "R-CARD15", "R-CARD16", "R-CARD17", "R-CARD18",
];

/// **The 18 tier-0 cards — 3 slants × 6 trees (std §1).**
///
/// **Every card is Provisional** ([`Status`]): each is an open decision under
/// its own R-code (`Hyades_provisional_cards.md` §2), and the drafted trees
/// they are the mouths of are in the same document.
///
/// **Scaffolding, not a proposal.** The count and the tree/slant grid are
/// ratified; the flavour names, the costs, and which effect sits in which slot
/// are placeholders. Flavour text is the author's own (AGENTS.md §6) and none
/// has been written — these carry no names at all rather than inventing them.
pub const TIER0: [Card; 18] = {
    const fn c(
        i: u16,
        tree: Tree,
        slant: Slant,
        cost: f64,
        effects: &'static [CardEffect],
        needs_subject: bool,
    ) -> Card {
        Card {
            id: CardId(i),
            tree,
            slant,
            cost,
            effects,
            needs_subject,
            status: Status::Provisional { r_code: R_CODES[i as usize] },
        }
    }
    use CardEffect::*;
    use Slant::*;
    use Tree::*;
    [
        // Politics — the only tree with all three slots implementable today,
        // because scan data is state the engine already keeps per player.
        c(0, Politics, Inscrutable, 0.5, &[DiscloseScans], false),
        c(1, Politics, Balanced, 0.8, &[DiscloseScans], true),
        c(2, Politics, LessGuarded, 1.2, &[DiscloseScans], true),
        // Growth — writes the population and ecology levers.
        // **×1.6 is tuned, not ratified** (T-125): the author's target is
        // 1.5–2.0x work-years at P92 on the twelve-seat bed, and ×1.6 reads
        // P92 1.753 [1.583, 1.932] over 11 galaxies (appendix §D.4). ×1.15 was
        // flat once staffing was on and the whole Band bill conserved mass.
        c(3, Growth, Inscrutable, 0.5, &[WriteDoctrine(DoctrineWrite::GrowthRate(1.6))], false),
        c(4, Growth, Balanced, 0.8, &[WriteDoctrine(DoctrineWrite::GrowthRate(1.35))], false),
        c(5, Growth, LessGuarded, 1.2, &[WriteDoctrine(DoctrineWrite::BiosphereRegen(1.5))], false),
        // Expansion — writes the survey levers.
        c(6, Expansion, Inscrutable, 0.5, &[WriteDoctrine(DoctrineWrite::SurveyVehicles(2))], false),
        c(7, Expansion, Balanced, 0.8, &[WriteDoctrine(DoctrineWrite::SurveyVehicles(4))], false),
        c(8, Expansion, LessGuarded, 1.2, &[WriteDoctrine(DoctrineWrite::SurveyVehicles(8))], false),
        // Production — the deepen/expand dial.
        c(9, Production, Inscrutable, 0.5, &[WriteDoctrine(DoctrineWrite::ReinvestBias(0.5))], false),
        c(10, Production, Balanced, 0.8, &[WriteDoctrine(DoctrineWrite::ReinvestBias(0.9))], false),
        c(11, Production, LessGuarded, 1.2, &[WriteDoctrine(DoctrineWrite::ReinvestBias(0.97))], false),
        // Technology — Design writes. These are the ones that unblock roster
        // enforcement (T-25): the Medium hull has no unlock path without them.
        c(12, Technology, Inscrutable, 0.5, &[UnlockDesign(HullType::MediumSystems, Class::Delta)], false),
        // **The basic deep-space missile** (T-139, `Hyades_technology_tree.md`
        // §9): the sentry Design and the write that posts it at every center.
        // It replaces `UnlockDesign(GeneralSystems, Range)`, an unlock that
        // reached no build (R-TECH18). The slot is a recommendation (R-TECH24).
        c(
            13,
            Technology,
            Balanced,
            0.8,
            &[UnlockDesign(HullType::LimitedOffensive, Class::Butte), WriteDoctrine(DoctrineWrite::MissileSentries)],
            false,
        ),
        c(14, Technology, LessGuarded, 1.2, &[UnlockDesign(HullType::GeneralContactVehicle, Class::Scarp)], false),
        // Warfare — **the Inscrutable slot is the whole of §8.2's card that is
        // buildable today**: two Design writes opening the Contact family, and
        // the one Doctrine write that puts survey and the colonizer ladder onto
        // it. It is the *key* to an otherwise locked Design — the default
        // standing layer is unarmed at every role (T-121), so without this card
        // no seat ever flies a Contact hull.
        //
        // It is the *inscrutable* slot on its merits: opening the Contact
        // family says nothing about what you mean to do with it, since design
        // law #8 makes the same hull chaff in a line battle and the whole point
        // of an insurgency.
        //
        // §8.2's third Doctrine write — a colonizer that patrols instead of
        // recycling — is deliberately **absent**: T-116 measured it at −287.8
        // `W_0`, so it is R-WAR6's design question and not this card's.
        c(
            15,
            Warfare,
            Inscrutable,
            0.5,
            &[
                UnlockDesign(HullType::LimitedContactVehicle, Class::Tor),
                UnlockDesign(HullType::LimitedContactVehicle, Class::Cairn),
                UnlockDesign(HullType::GeneralContactVehicle, Class::Scarp),
                WriteDoctrine(DoctrineWrite::ArmedFrontier),
            ],
            false,
        ),
        c(16, Warfare, Balanced, 0.8, &[NotYetImplemented], true),
        c(17, Warfare, LessGuarded, 1.2, &[NotYetImplemented], true),
    ]
};

/// Look a card up by id. `None` for an id outside the published list — which is
/// a legality failure, not a panic (net §4.3 drops before it interprets).
pub fn card(id: CardId) -> Option<&'static Card> {
    TIER0.get(id.0 as usize)
}

/// One seat's play for one round. The **entire** network→sim game surface
/// (net §11): a seat, a card, a target, and nothing else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    pub seat: PlayerId,
    pub card: Option<CardId>,
    pub target: Target,
}

impl Order {
    /// The deterministic default order: pass, target none (net §5.1).
    pub fn pass(seat: PlayerId) -> Self {
        Order { seat, card: None, target: Target::None }
    }

    /// **Coerce to legality — never reject.**
    ///
    /// Returns the order unchanged if legal, or [`Order::pass`] if not. Every
    /// client runs this over the same state and reaches the same answer with no
    /// message exchanged, which is what keeps the barrier from desyncing.
    ///
    /// `affordable` is passed in rather than read here because legality is a
    /// question about *sim* state and this module deliberately cannot reach it.
    pub fn coerce(self, affordable: bool) -> Self {
        let Some(id) = self.card else { return Order::pass(self.seat) };
        let Some(c) = card(id) else { return Order::pass(self.seat) };
        if !affordable {
            return Order::pass(self.seat);
        }
        match (c.needs_subject, self.target) {
            // A card needing a subject must have one, and it may not be you:
            // "not opt-in" is about the *subject's* consent, not about being
            // able to name yourself as a victim.
            (true, Target::Player(p)) if p != self.seat => self,
            (true, _) => Order::pass(self.seat),
            (false, _) => self,
        }
    }
}

/// Apply a [`DoctrineWrite`] to a doctrine. Separated from the sim so the write
/// surface is one small, testable function rather than a match arm buried in an
/// event handler.
pub fn apply_doctrine_write(d: &mut Doctrine, w: DoctrineWrite) {
    match w {
        DoctrineWrite::GrowthRate(f) => d.growth_rate *= f,
        DoctrineWrite::SurveyVehicles(n) => {
            d.survey_vehicles = (d.survey_vehicles as i64 + n as i64).clamp(0, 64) as usize;
        }
        DoctrineWrite::BiosphereRegen(f) => d.biosphere_regen_bonus *= f,
        DoctrineWrite::ReinvestBias(v) => d.reinvest_bias = v,
        DoctrineWrite::ArmedFrontier => {
            d.scout_hull_offensive = true;
            d.colonizer_general_contact = true;
            d.picket_blockades = true;
            d.picket_first = true;
            d.picket_after_founding = true;
            d.picket_claims_target = true;
            d.picket_reserve = d.picket_reserve.max(ARMED_FRONTIER_BLOCKADERS);
        }
        DoctrineWrite::MissileSentries => {
            d.sentry_ratio = d.sentry_ratio.max(MISSILE_SENTRY_RATIO);
        }
        DoctrineWrite::SuperSupply { own, rival } => {
            d.forge_supply_runs = own;
            d.buy_from_rival_forges = rival;
        }
    }
}

/// **What a planet's Infrastructure is *doing*** (`Hyades_industry.md` §2).
///
/// One stock, three employments — you cannot decline to build the thing that
/// mines while building the thing that fabricates, because they are the same
/// thing pointed differently. That is the whole answer to *Stars!*'s
/// factoryless hyperexpander: three independently-priced stocks means three
/// independent opt-outs, and the strongest builds opt out of two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Employment {
    /// Ore out of the ground, kt/yr (§4).
    Extraction,
    /// Hull mass per year, and slips (§3).
    Fabrication,
    /// Resistance to having Infrastructure razed. **R-IND2 open** — whether
    /// this is a third share at all, or a Design hardness coefficient on the
    /// stock, which is cheaper to reason about and does not force every empire
    /// to hold defensive capacity it is not using.
    Warding,
}

impl Employment {
    pub const ALL: [Employment; 3] = [Employment::Extraction, Employment::Fabrication, Employment::Warding];
    #[inline]
    pub fn index(self) -> usize {
        self as usize
    }
}

/// The works fields a card may move. A closed set, for the same reason
/// [`DoctrineWrite`] is one: a card that could write *any* field would make the
/// standing layer a free-form inbound channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WorksWrite {
    /// Scale `eta_works` — Infrastructure gained per kilotonne spent. Design.
    EtaWorks(f64),
    /// Scale an employment's rate **ceiling** — the asymptote. Production's
    /// signature: *the highest peak per planet* (§5.2). Design.
    Cap(Employment, f64),
    /// Scale an employment's **knee** — the Infrastructure at half the ceiling,
    /// so the initial slope is `cap/half`. Growth and Expansion lower it, which
    /// is what "better efficiency per kilotonne" means (§6.3). Design.
    Half(Employment, f64),
    /// Add weight to an employment's allocation share. Doctrine — revisable,
    /// free, and therefore *weak early and strong late* (R-O37).
    AllocWeight(Employment, f64),
    /// Add weight to a color's share of the works bill. Either layer.
    ///
    /// **This can never lower the total** (§5.4/§6.4): `mix_w` is a share of a
    /// bill `eta_works` alone sets, so a mix card moves *which colors* the bill
    /// lands in and nothing else. The orthogonality is structural rather than a
    /// rule someone has to remember in review.
    MixWeight(Basic, f64),
}

/// **The folded works state of one empire** (`Hyades_industry.md` §6.2).
///
/// Every field is at **identity** by default — coefficients `1.0`, weights
/// `(1,1,1)` — so an empire that has played no works card is indistinguishable
/// from one with no works layer at all. That is deliberate: a layering system
/// that lands inert can be verified against a bit-identical bed before anything
/// switches on (§6.7 stages 3–5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Works {
    /// Infrastructure gained per kilotonne spent — multiplicative, base `1.0`.
    pub eta_works: f64,
    /// Per-employment rate ceiling — multiplicative, base `1.0`.
    pub cap: [f64; 3],
    /// Per-employment knee — multiplicative, base `1.0`.
    pub half: [f64; 3],
    /// Employment weights → `(w_ext, w_fab, w_ward)` — additive, base `(1,1,1)`.
    pub alloc_w: [f64; 3],
    /// Color weights → the works price split, in `Basic` order
    /// (Cyan, Magenta, Yellow) — additive, base [`WORKS_MIX_DEFAULT`].
    pub mix_w: [f64; 3],
}

/// **The default works mix: `3:2:1` in Yellow : Cyan : Magenta** (ratified by
/// the author; `Hyades_industry.md` §5.1's *Default* point).
///
/// Stored in `Basic` order — Cyan, Magenta, Yellow — so the ratio reads
/// `[2, 1, 3]` here and normalizes to `C 0.333 / M 0.167 / Y 0.500`.
///
/// **Yellow-primary because Production is Yellow** (`Hyades_galaxy_and_autopilot.md`
/// §4.8), so the ordinary cost of developing a world already leans toward the
/// color Production's tree is about, and every empire feels the pull of a
/// color it may not have. It is deliberately **not** `1:1:1`: §5.1 says a works
/// ratio is "never a true 1:1:1", and an even split was the placeholder the
/// first implementation shipped rather than a ratified point.
///
/// **Why `1:0:0` cannot be a starting point, and why it needs no mechanism to
/// prevent.** The author's ruling is that Sole is reachable only through deep
/// Production cards, several layers in — and that falls straight out of `mix_w`
/// being an **additive weight**. A card that adds `k` to Yellow moves the share
/// to `(3 + k) / (6 + k)`, so Sole is an **asymptote**:
///
/// | added Yellow weight | Yellow share |
/// |---|---|
/// | 0 (default) | 0.500 |
/// | +3 | 0.667 |
/// | +9 | 0.800 |
/// | +24 | 0.900 |
/// | +54 | 0.950 |
///
/// Diminishing returns are steep and `1:0:0` is never exactly reached. **So
/// "Sole" is the deep end of a ladder rather than a discrete state**, which is
/// the behavior the ruling asks for without a special case anywhere. How much
/// weight a deep Production card adds — and therefore how many layers "deep"
/// is — is **R-IND16**, open.
pub const WORKS_MIX_DEFAULT: [f64; 3] = [2.0, 1.0, 3.0];

impl Default for Works {
    fn default() -> Self {
        Works { eta_works: 1.0, cap: [1.0; 3], half: [1.0; 3], alloc_w: [1.0; 3], mix_w: WORKS_MIX_DEFAULT }
    }
}

impl Works {
    /// **Recompute from the played multiset, in `CardId` order.** Never
    /// accumulate at play time.
    ///
    /// This is the one trap `Hyades_industry.md` §6.7 singles out, and the repo
    /// has already paid for it once: `holdings_centroid` (`AGENTS.md` §4) walked
    /// planets in id order while a running total would have accumulated in claim
    /// order, and **float addition is not associative**, so the two answers
    /// differ in their last bits. Multiplication is no better. A running product
    /// updated as cards resolve therefore makes "A then B" differ from "B then
    /// A" — which is a **desync** the moment two clients disagree about the
    /// order two simultaneous cards resolved in, and design law #16 says a
    /// desync with no reproducer is the worst kind of bug this engine can have.
    ///
    /// So the fold sorts. Cost is `O(n log n)` on a list that reaches a few
    /// dozen entries per empire per game and runs on a round barrier rather than
    /// in an entity loop, so the price is nothing and the reproducibility is the
    /// entire point.
    ///
    /// `writes` is `(CardId, WorksWrite)` rather than a card list so the fold
    /// can be property-tested **before any works card exists** — §6.7 puts the
    /// acceptance test at stage 4 and the first industrial card after it.
    pub fn fold(writes: &[(CardId, WorksWrite)]) -> Works {
        let mut sorted: Vec<(CardId, WorksWrite)> = writes.to_vec();
        // `CardId` is the canonical order. Duplicates are identical writes, so
        // a stable sort on the id alone is a total order over the multiset.
        sorted.sort_by_key(|(id, _)| id.0);
        let mut w = Works::default();
        for (_, write) in sorted {
            match write {
                WorksWrite::EtaWorks(f) => w.eta_works *= f,
                WorksWrite::Cap(e, f) => w.cap[e.index()] *= f,
                WorksWrite::Half(e, f) => w.half[e.index()] *= f,
                WorksWrite::AllocWeight(e, v) => w.alloc_w[e.index()] += v,
                WorksWrite::MixWeight(c, v) => w.mix_w[c as usize] += v,
            }
        }
        w
    }

    /// An employment's share of the stock — `alloc_w[e] / Σ alloc_w` (§6.3).
    ///
    /// **Normalization is the bound**, which is why no allocation can exceed the
    /// stock and why no clamp is needed: shares sum to one by construction, so
    /// no combination of Doctrine cards can conjure capacity (§2).
    #[inline]
    pub fn alloc_share(&self, e: Employment) -> f64 {
        let total: f64 = self.alloc_w.iter().sum();
        if total > 0.0 {
            self.alloc_w[e.index()] / total
        } else {
            0.0
        }
    }

    /// A color's share of the works bill — `mix_w[c] / Σ mix_w` (§6.3).
    #[inline]
    pub fn mix_share(&self, c: Basic) -> f64 {
        let total: f64 = self.mix_w.iter().sum();
        if total > 0.0 {
            self.mix_w[c as usize] / total
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A works multiset chosen to make order **matter** if the fold did not
    /// sort: values that are not exactly representable, so their products and
    /// sums genuinely differ across permutations in the last bits.
    fn works_multiset() -> Vec<(CardId, WorksWrite)> {
        vec![
            (CardId(9), WorksWrite::EtaWorks(1.1)),
            (CardId(2), WorksWrite::EtaWorks(1.05)),
            (CardId(7), WorksWrite::EtaWorks(1.15)),
            (CardId(4), WorksWrite::Cap(Employment::Fabrication, 1.3)),
            (CardId(1), WorksWrite::Cap(Employment::Fabrication, 0.7)),
            (CardId(8), WorksWrite::Half(Employment::Extraction, 0.9)),
            (CardId(3), WorksWrite::Half(Employment::Extraction, 3.1)),
            (CardId(6), WorksWrite::AllocWeight(Employment::Extraction, 0.1)),
            (CardId(5), WorksWrite::AllocWeight(Employment::Extraction, 0.2)),
            (CardId(11), WorksWrite::AllocWeight(Employment::Extraction, 1.3)),
            (CardId(0), WorksWrite::MixWeight(Basic::Yellow, 1.7)),
            (CardId(10), WorksWrite::MixWeight(Basic::Cyan, 0.9)),
        ]
    }

    /// **R-IND4, the acceptance test for the whole layering section**
    /// (`Hyades_industry.md` §6.5/§6.7): every permutation of a played multiset
    /// folds to **bit-identical** `Works`.
    ///
    /// Written at stage 4, before any card exists that could make it fail —
    /// which is the point. Float multiplication is not associative, so a fold
    /// that accumulated at play time would make "A then B" differ from "B then
    /// A" in the last bits, and two clients that disagree about the order two
    /// simultaneous cards resolved in would then disagree about hashed state.
    /// That is a desync with no reproducer (design law #16), and it would be
    /// found by a player, in a real game, months later.
    ///
    /// Asserted with `to_bits()` rather than an epsilon: "close enough" is
    /// exactly the standard that does not prevent a desync.
    #[test]
    fn works_fold_is_order_independent() {
        let base = works_multiset();
        let want = Works::fold(&base);

        // Every rotation, plus reverse, plus a deterministic shuffle — enough
        // distinct permutations that an unsorted fold cannot survive by luck.
        let n = base.len();
        let mut perms: Vec<Vec<(CardId, WorksWrite)>> = Vec::new();
        for k in 0..n {
            perms.push((0..n).map(|i| base[(i + k) % n]).collect());
        }
        let mut rev = base.clone();
        rev.reverse();
        perms.push(rev);
        // A fixed odd-stride walk: coprime with the length, so it visits every
        // element exactly once and is a genuine permutation, not a rotation.
        perms.push((0..n).map(|i| base[(i * 7) % n]).collect());

        for (k, p) in perms.iter().enumerate() {
            let got = Works::fold(p);
            assert_eq!(got.eta_works.to_bits(), want.eta_works.to_bits(), "permutation {k}: eta_works drifted");
            for e in 0..3 {
                assert_eq!(got.cap[e].to_bits(), want.cap[e].to_bits(), "permutation {k}: cap[{e}] drifted");
                assert_eq!(got.half[e].to_bits(), want.half[e].to_bits(), "permutation {k}: half[{e}] drifted");
                assert_eq!(got.alloc_w[e].to_bits(), want.alloc_w[e].to_bits(), "permutation {k}: alloc_w[{e}]");
                assert_eq!(got.mix_w[e].to_bits(), want.mix_w[e].to_bits(), "permutation {k}: mix_w[{e}]");
            }
        }

        // **Guard on the guard.** A fold that never sorted would pass this test
        // trivially if the fixture's arithmetic happened to be associative, and
        // the first draft's was — `1.1 * 0.3 * 7.7` is bit-identical in either
        // direction, so the test proved nothing and said so. These values do
        // differ, on both the multiplicative and the additive field, so a
        // play-order accumulator is genuinely caught.
        assert_ne!(
            (1.0f64 * 1.05 * 1.15 * 1.1).to_bits(),
            (1.0f64 * 1.15 * 1.1 * 1.05).to_bits(),
            "the multiplicative fixture must be order-sensitive or it proves nothing"
        );
        assert_ne!(
            (1.0f64 + 0.1 + 0.2 + 1.3).to_bits(),
            (1.0f64 + 0.1 + 1.3 + 0.2).to_bits(),
            "the additive fixture must be order-sensitive or it proves nothing"
        );
    }

    /// **An empire that has played no works card is at identity**, which is what
    /// makes stages 3–5 verifiable against a bit-identical bed (§6.7).
    #[test]
    fn an_unplayed_works_layer_is_the_identity() {
        let w = Works::fold(&[]);
        assert_eq!(w, Works::default());
        assert_eq!(w.eta_works, 1.0);
        for e in Employment::ALL {
            assert_eq!(w.cap[e.index()], 1.0);
            assert_eq!(w.half[e.index()], 1.0);
            // Employment allocation *is* even by default — three equal weights.
            assert!((w.alloc_share(e) - 1.0 / 3.0).abs() < 1e-15);
        }
        // The color mix is **not**: `3:2:1` Y:C:M, because §5.1 says a works
        // ratio is never a true 1:1:1 and Production is Yellow.
        let total: f64 = Basic::ALL.iter().map(|&c| w.mix_share(c)).sum();
        assert!((total - 1.0).abs() < 1e-15, "color shares must sum to one, got {total}");
        assert!((w.mix_share(Basic::Yellow) - 0.5).abs() < 1e-15, "Yellow is the 3 of 3:2:1");
        assert!((w.mix_share(Basic::Cyan) - 1.0 / 3.0).abs() < 1e-15, "Cyan is the 2");
        assert!((w.mix_share(Basic::Magenta) - 1.0 / 6.0).abs() < 1e-15, "Magenta is the 1");
        assert!(
            w.mix_share(Basic::Yellow) > w.mix_share(Basic::Cyan)
                && w.mix_share(Basic::Cyan) > w.mix_share(Basic::Magenta),
            "the ordering is the ratio, and it must not be permuted silently"
        );

        // **Sole is an asymptote, not a state.** Stacking Yellow weight — deep
        // Production cards — approaches `1:0:0` and never reaches it, which is
        // what makes the author's "only by multiple layers" ruling structural
        // rather than a rule someone has to enforce.
        let stacked = |k: f64| {
            let mut w = Works::default();
            w.mix_w[Basic::Yellow as usize] += k;
            w.mix_share(Basic::Yellow)
        };
        assert!((stacked(9.0) - 0.8).abs() < 1e-12, "+9 weight is 80% Yellow");
        assert!((stacked(54.0) - 0.95).abs() < 1e-12, "+54 weight is 95% Yellow");
        assert!(stacked(1e6) < 1.0, "and Sole is never exactly reached");
    }

    /// **An allocation cannot exceed the stock** (§6.7's test 5): normalization
    /// is the bound, so this holds for *every* weight vector including
    /// degenerate ones — and the degenerate cases are what would tempt someone
    /// to add a clamp that quietly changes the model.
    #[test]
    fn an_allocation_cannot_exceed_the_stock() {
        let vectors: [[f64; 3]; 5] =
            [[1.0, 1.0, 1.0], [5.0, 0.0, 0.0], [0.0, 0.0, 1e12], [1e-9, 1.0, 1e9], [0.0, 0.0, 0.0]];
        for v in vectors {
            let w = Works { alloc_w: v, ..Works::default() };
            let sum: f64 = Employment::ALL.iter().map(|&e| w.alloc_share(e)).sum();
            // The all-zero vector is the one legitimate exception: no weights
            // means no allocation, which is zero rather than one.
            let want = if v.iter().all(|&x| x == 0.0) { 0.0 } else { 1.0 };
            assert!((sum - want).abs() < 1e-12, "shares for {v:?} summed to {sum}, want {want}");
            for &e in &Employment::ALL {
                assert!(w.alloc_share(e) <= 1.0 + 1e-12, "a single share exceeded the stock: {v:?}");
            }
        }
    }

    #[test]
    fn the_tier0_grid_is_three_slants_by_six_trees() {
        // std §1: 18 tier-0 cards, 3 slants × 6 trees, and nothing else.
        assert_eq!(TIER0.len(), 18);
        for tree in Tree::ALL {
            for slant in [Slant::Inscrutable, Slant::Balanced, Slant::LessGuarded] {
                let n = TIER0.iter().filter(|c| c.tree == tree && c.slant == slant).count();
                assert_eq!(n, 1, "{tree:?}/{slant:?} should have exactly one card, found {n}");
            }
        }
    }

    #[test]
    fn every_card_is_provisional_under_its_own_r_code() {
        // The author's ruling: no card is ratified until its own R-code is
        // closed, so a card that shares a code, or arrives ratified, is a
        // ratification nobody made.
        let mut codes: Vec<&str> = TIER0.iter().map(|c| c.status.r_code()).collect();
        for c in &TIER0 {
            assert!(matches!(c.status, Status::Provisional { .. }), "{:?} is not provisional", c.id);
            assert!(c.status.r_code().starts_with("R-CARD"), "{:?}", c.id);
        }
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), TIER0.len(), "two cards share an R-code");
    }

    #[test]
    fn card_ids_are_their_own_index() {
        // The netcode frame carries `card_id` as a bare u16 into a pinned list
        // (net §4.2), so the id must *be* the index or lookup is a scan.
        for (i, c) in TIER0.iter().enumerate() {
            assert_eq!(c.id, CardId(i as u16));
            assert_eq!(card(CardId(i as u16)).unwrap().id, c.id);
        }
        assert!(card(CardId(18)).is_none());
    }

    #[test]
    fn slant_cost_is_monotone_within_a_tree() {
        // Placeholder magnitudes, but the *ordering* is the ratified part: a
        // less-guarded card is more conditional and must cost more than the
        // inscrutable one, or the convexity design law #9 needs cannot hold.
        for tree in Tree::ALL {
            let get = |s: Slant| TIER0.iter().find(|c| c.tree == tree && c.slant == s).unwrap().cost;
            assert!(get(Slant::Inscrutable) < get(Slant::Balanced), "{tree:?}");
            assert!(get(Slant::Balanced) < get(Slant::LessGuarded), "{tree:?}");
        }
    }

    #[test]
    fn illegal_orders_coerce_to_pass_and_are_never_rejected() {
        let me = PlayerId(0);
        let you = PlayerId(1);

        // Unknown card id.
        assert_eq!(Order { seat: me, card: Some(CardId(999)), target: Target::None }.coerce(true), Order::pass(me));
        // Unaffordable.
        assert_eq!(Order { seat: me, card: Some(CardId(0)), target: Target::None }.coerce(false), Order::pass(me));
        // Needs a subject, none given.
        assert_eq!(Order { seat: me, card: Some(CardId(1)), target: Target::None }.coerce(true), Order::pass(me));
        // Needs a subject, named self.
        assert_eq!(Order { seat: me, card: Some(CardId(1)), target: Target::Player(me) }.coerce(true), Order::pass(me));

        // Legal cases survive unchanged.
        let legal_global = Order { seat: me, card: Some(CardId(0)), target: Target::None };
        assert_eq!(legal_global.coerce(true), legal_global);
        let legal_subject = Order { seat: me, card: Some(CardId(1)), target: Target::Player(you) };
        assert_eq!(legal_subject.coerce(true), legal_subject);
    }

    #[test]
    fn a_politics_card_needs_no_consent_from_its_subject() {
        // politics §6. There is no handshake anywhere in this module, and the
        // coercion rule asks only that the subject not be the player.
        let attacker = PlayerId(2);
        let victim = PlayerId(5);
        let o = Order { seat: attacker, card: Some(CardId(2)), target: Target::Player(victim) };
        assert_eq!(o.coerce(true), o, "the victim is never asked");
    }

    #[test]
    fn doctrine_writes_move_the_field_they_name_and_nothing_else() {
        let base = Doctrine::default();

        let mut d = base;
        apply_doctrine_write(&mut d, DoctrineWrite::GrowthRate(2.0));
        assert_eq!(d.growth_rate, base.growth_rate * 2.0);
        assert_eq!(d.survey_vehicles, base.survey_vehicles);
        assert_eq!(d.reinvest_bias, base.reinvest_bias);

        let mut d = base;
        apply_doctrine_write(&mut d, DoctrineWrite::SurveyVehicles(3));
        assert_eq!(d.survey_vehicles, base.survey_vehicles + 3);

        // Clamped, so a stack of cards cannot drive it negative or unbounded.
        let mut d = base;
        for _ in 0..100 {
            apply_doctrine_write(&mut d, DoctrineWrite::SurveyVehicles(-5));
        }
        assert_eq!(d.survey_vehicles, 0);
    }

    #[test]
    fn every_unimplemented_effect_says_so_rather_than_doing_nothing_quietly() {
        // The point of the variant: a run can count inert plays.
        //
        // **Warfare's three became two at T-113.** `sim` now calls
        // `combat::resolve_engagement`, and the Inscrutable slot carries a real
        // Design write — the `LimitedOffensive` roster entry the denial card is
        // built on. The remaining two need effects the engine still lacks.
        // This number is meant to fall; it is asserted so that it falls
        // *deliberately* rather than because a variant was reassigned by
        // accident.
        let inert: Vec<_> = TIER0.iter().filter(|c| c.writes(CardEffect::NotYetImplemented)).collect();
        assert_eq!(inert.len(), 2, "an inert card changed — say which effect it gained and why");
        assert!(inert.iter().all(|c| c.tree == Tree::Warfare));
    }

    /// **The works write path exists and no tier-0 card uses it yet** (T-75b).
    ///
    /// Stated as a test rather than left implicit, because "unused variant" and
    /// "variant a card was supposed to carry" look identical in the source. The
    /// tier-0 eighteen are the *balance* scaffolding — reassigning one to a
    /// works effect changes what every measurement so far was measuring — so
    /// the write path lands first and the card that uses it is a separate,
    /// deliberate change that has to edit this number.
    #[test]
    fn no_tier0_card_writes_works_yet_and_that_is_on_purpose() {
        let works_cards =
            TIER0.iter().filter(|c| c.effects.iter().any(|e| matches!(e, CardEffect::WriteWorks(_)))).count();
        assert_eq!(works_cards, 0, "a tier-0 card gained a works effect — re-measure the bed before landing it");
    }
}
