# Hyades — Card Design Contract & Balancing
*The normative spec for what a Hyades card **is**, how its effect realizes in the simulation theater, and how the whole list is balanced by Monte Carlo without a live playerbase. Governs every card (round-1 and beyond) in `hyades_opening_actions_r1.json` and successors. Companion to `Hyades_simulation_model.md` (sim §), `Hyades_command_cards.md` (cmd §), `Hyades_galaxy_and_autopilot.md` (world model), and `Hyades_autopilot_colonization_growth.md` (the first detailed autopilot). Calls flagged **R-Cn**. **Rev 2:** cards issue **instant global orders** executed at light-speed via relativistic event-scheduling (§2, correcting the earlier "no instant" framing); the always-false `arbitrary_input` flag is dropped (the rule in §1 stands).*

---

## 1. The cardinal rule — no arbitrary input

**A card is `(costs, target)`. Playing it is: meet the costs, place it on a target. Nothing else.** The costs include an **action cost**: 1 action at base for most cards, 2 or 3 for some, or a base that depends on the simulation state or the tree, plus 1 for a reach; a player spends exactly three actions a round (the author's ruling, 2026-12-29; `Hyades_presentation.md` §5 WP5; a variable action cost is fixed at lock, R-PS25). Strategic play must stay this simple. Cards that demand **arbitrary input are verboten.**

- **Forbidden:** free-numeric input ("send *how many* ships?"), freeform coordinates, "choose any N of M," sliders, or any choice whose option set is not small, finite, and enumerable from the theater state.
This is not only ergonomic; it is the precondition for §6–§7 (deterministic value, Monte-Carlo balance).

**Every card is describable in one sentence: player, verb, target** (`Hyades_presentation.md` rule S3, RATIFIED). A card whose effect cannot be stated that way fails this contract as well as the presentation's.

### 1.1 `RATIFIED` · The closed list of target kinds (R-C1, the author's ruling)

**Every card requires exactly one target, and the target is one item of exactly one of these kinds:**

| # | `target_rule` kind | The referent |
|---|---|---|
| 1 | **hex** | one command-view hex |
| 2 | **set of hexes** | a contiguous area of effect, optionally constrained by **adjacent sides** (its shape), by **count**, or by both |
| 3 | **empire** | one empire |
| 4 | **set of empires** | several empires |
| 5 | **hull class** | one of the ten hull types (`sim::HullType`): size {Limited, Medium, General} × family {Systems, Contact, Offensive}, with Contact Vehicle and Contact Unit distinct |
| 6 | **ship role** | one role of ships |
| 7 | **mineral tier** | basic, super or apex |
| 8 | **null** | no referent — the card acts on its player or globally |

Three consequences, stated so they are not re-argued:

- **One target per card, never two.** A card cannot take a recipient *and* a subject as two referents; the only multi-referent kinds are the two *sets*, and a set is one target. This is what R-P15 (politics §5.5) asked, and it now has an answer to work from.
- **The list replaces the Rev 2 examples.** `self/global` and `none` are both **null**; "one held hex" and "one frontier hex" are **hex** — held and frontier are concepts of whole-game strategy, not conditions on a card's legality (the author's ruling), so any hex is a legal hex target; "all future production (self)" is **null**, since its referent is the card's own player. **The old *finite menu* target (a bias vector ∈ {high-K, a hue, a heading, open space, mines}) is not a separate kind**: the author's ruling is that hex, empire and mineral tier cover it.
- **A hex target is a third exception to "the simulation reads no hex"** (`AGENTS.md` §4, beside homeworld placement and `GalaxyConfig::kept_hexes`). The order carries a hex; the engine resolves it to the worlds and space inside it at the order's barrier, through `apply_orders`, the one inbound channel (design law #15).

**The author's clarifications** (`RATIFIED`):

- **A set of hexes is a contiguous area of effect.** "Adjacent sides" constrains its *shape*; whose hexes they are does not enter — the player's own occupancy is not a factor. Shapes named so far: a **line** of three to five hexes, and a **circle** of three hexes (a tri-hex), or of seven (a hex and its ring) in the late game. Shape and size are the card's; the player places it.
- **The card fixes the count**, never the player — a player-chosen count is the free-numeric input §1 forbids.
- **A hull class is one hull type, and the canonical referent is `sim::HullType`.** Size × family (Limited/Medium/General × Systems/Contact/Offensive), with **Contact Vehicle and Contact Unit distinct**, so the list is the ten types of `Hyades_vehicle_roles.md` §3: LSV, MSV, GSV; LCV, LCU, GCV, GCU; LOU, ROU, GOU. There is no Medium Contact hull, and the Medium Offensive hull is the Rapid (ROU). A target names one type, never a family or a size. **A ship role is a `Role`** (`sim::Role`).

What is built: `cards::Target` implements **null** (`Target::None`) and **empire** (`Target::Player`). The other six kinds have no engine representation yet, and the wire widths for all eight are set by **R-NET4** (ratified 2026-12-29): `target_kind` 3 bits and `target_ref` 29 bits per card (netcode §4.2).

### 1.2 `RATIFIED` · Legality is checked twice (`Hyades_presentation.md` §5 WP5)

| Check | Against | If it fails |
|---|---|---|
| **At lock** | the state when planning ends | an unmodified client refuses to lock the card; a seat that sends one is ejected (R-PS19, netcode §5.1) |
| **At step start** | the state when that card's card step opens | the card fails visibly (`CardFailed`): its actions are spent, its minerals are not, and nothing else changes — ordinary play |

- The lock check reads each card's action cost, which is then fixed (R-PS25), and confirms the costs total exactly three. Tree design guarantees that a set totaling three is always available (R-PS24), and a balance or card test may assert it. It takes a player's cards in order and assumes the player's own earlier cards succeed (their costs and node unlocks), and nothing about opponents or the simulation. All locked cards must be affordable together at lock.
- **Minerals are deducted when a card takes effect, not at lock.** Between lock and effect, Doctrine holds the minerals of locked cards against the player's own autopilot and releases them if the card fails; how a reservation degrades is the Doctrine spec's to define (`Hyades_standing_layer_and_observation.md`).
- *Engine today:* one card per seat per round, applied in seat order, affordability checked once and deducted at play (`src/sim.rs`, `apply_orders`). The two checks and the deduction at effect are not built.

---

## 2. What a card does — an instant global order, executed at light-speed

A properly designed card **issues an instant, global order**: the moment it resolves — the simulation time at which its card step opens (`Hyades_presentation.md` §5 WP5) — that directive is your empire's standing intent everywhere at once. What is **not** instant is the order's *consequences in the theater* — because the simulation is **relativistic**.

- **The outcome is an autopilot order**, set instantly. Named order families: **production, expansion, trade, research**, plus **combat/posture, synthesis, fortification** (§5).
- **Effects propagate at light-speed via event-based scheduling.** When an observation at one place must produce a response at another **N light-years away, the response is queued N years in the future** — nothing outruns light. A scan result must *reach* a production center before it can build; a reaction to a detected fleet is scheduled by the distance to the responder. The simulation is a **discrete-event schedule whose every causal edge carries a light-travel delay.**
- **The lag is the counterplay window.** Because consequences ripple outward at *c*, an opponent who sees the order land has the light-cone gap to respond before its value matures. This — not a slow progress bar — is where counterplay lives.
- **Realization modes** (`realization`): `standing` (bites once the order's light reaches the actors, then each round), `over_time` (value accrues as the light-cone widens), `on_new_production` (future builds only). **R-C2:** the realization/lag curve per order family.

**Information model.** The **command view is omniscient** — the player sees the true theater state, for planning. The **simulation runs on fog of war**: units act only on what they have **scanned**, **stealth** hides the rest, and the light-lag above delays every reaction. The strategic space is exactly that gap — the player sees sooner than the empire can react, and spends cards to close it (still bounded by *c*). Full detail in `Hyades_autopilot_colonization_growth.md` §1.

---

## 3. Replay & scaling

Some cards are **singletons** (played once, ever); others may be **played again — once per round unless the card states a higher limit — for additional effect.** The marginal effect is **diminishing, snowballing, or constant**, and which one depends on the **tree, the whole-game strategy, the node depth, and the theater state** (so the same scaling tag can behave differently in different games).

- **Each card sets how many times it may be played in one round** (R-PS21, RATIFIED, the author's ruling of 2026-12-30). The default is once; a higher limit is a balance choice stated on the card. Each play takes its own card position and pays its own cost, and three actions a round cap any card at three plays. The lock check (§1.2) counts them.
- `replay` ∈ {`singleton`, `per_round(n)`}, `n` ∈ {1, 2, 3}, default 1 (this replaces `once_per_round`); `scaling` ∈ {`diminishing`, `snowballing`, `constant`, `contextual`, `n/a`}.
- Pattern (per the example, §4): a shallow card may be a **singleton**, with its **repeatable / escalating** versions appearing **deeper in the tree** ("additional acceleration upgrades in deeper trees"). **R-C3:** the house rules for which trees default to which scaling.

---

## 4. Worked example (for extrapolation)

**Fusion-Torch Efficiency** *(Technology / The Long Dawn, hard-SF engine tech — placeholder name)*
- **Outcome:** new hulls built from now on accelerate faster (an `on_new_production` order on the production autopilot).
- **Open tuning knobs (flagged, not yet set):** the **magnitude** (the illustrative ×2 is probably too large), a possible **class restriction** (limit the thrust gain to certain hull classes), and **replay** — likely a **singleton**, with further acceleration upgrades living **deeper** in the tree rather than re-playing this one.
- **Why it obeys the contract:** target is `self/global` (no arbitrary input); value realizes over time (you must build the hulls); the best target is computable (§6). **R-C4:** lock the magnitude, class scope, and singleton/upgrade structure once the hull model (§8) exists.

---

## 5. The autopilot order model

Cards set **orders**; the theater **executes** them in real time. Each order family has: a **state it edits**, an **execution loop** (how the sim carries it out per tick/round), a **precedence rule** (how it combines with standing defaults and other orders), and a **realization curve**.

| Order family | Edits | Realizes as |
|---|---|---|
| **Production** | build-mix, hull pattern, foundry priority | future builds change over `on_new_production` |
| **Expansion** | settle/claim/explore bias vector, headings | fleets re-route and settle `over_time` |
| **Trade** | standing lanes, partners, commodity flow | flow each round once the lane is `standing` |
| **Research** | which class/aspect the ramp redraws next | counter-graph shifts `over_time` (the slow bomb) |
| **Combat/posture** | hold↔ready, formation, engagement rule | posture changes `standing`; effects on contact |
| **Synthesis** | pop-Band-IV conversion targets, wastage handling | output each round once a pop-Band-IV forge exists |
| **Fortification** | per-hex hardening | builds up `over_time` |

### 5.1 `RATIFIED` · How writes to the same state combine (R-C5, the author's ruling of 2026-12-30)

The rule attaches to the **kind of write** a card makes, and an order family inherits it from its writes. All cards in one card step read the same pre-step state (R-PS9, `Hyades_presentation.md` §5 WP5) and combine by this table:

| Kind of write | Rule | In the engine today |
|---|---|---|
| Scale a rate | multiply the factors | `GrowthRate`, `BiosphereRegen`, `WriteWorks` |
| Add to a count | sum, then apply the limit once | `SurveyVehicles` |
| Raise a floor | take the largest | `MissileSentries`, the `ArmedFrontier` reserve |
| Shares of a total | add weights, then normalize (`Hyades_industry.md` §6.1) | the works allocation and color mix |
| Unlock, reveal or switch on | union | `UnlockDesign`, `DiscloseScans`, the `ArmedFrontier` switches |
| Set a value outright | the player's later card replaces the earlier one | `ReinvestBias`, `SuperSupply`, `WriteDesignBill` |

- **A card sets a value outright only for its own player.** A player has at most one card in a step, so two set writes never meet in one step.
- **A card may change another empire's value, as an exception, and that change is always relative**: a factor or an addition, never a set value. Relative changes from several seats combine without canceling one another out, and without reading seat index.
- **Different kinds of write on one value** (*proposed*; it follows from the two rules above but the author has not ruled on it): start from the last value set, or the base value if none was; multiply by every factor; add every addition; then apply floors and limits. The factors and additions are stored apart from the set value, so a player who later sets the value again does not erase a rival's relative change.
- Floating-point products and sums accumulate in `CardId` order, never play order, so the last bits do not depend on the seats (`Hyades_industry.md` §6.5).
- *Not built:* the engine applies cards one after another in seat order (#442). `DiscloseScans` must publish the scans as they stood before the step; applied in sequence, one disclosure can pass on what another delivered in the same step.

---

## 6. Deterministic value & the computable best target

Every card has a **deterministic value function** `V(card, target, theater_state)` over its finite legal targets, and the engine can compute the **argmax target** — *where the card's value is largest.* The player may pick a different target for whole-game-strategy reasons, but the value itself is **deterministic**.

- **`value_model`** (per card) names the quantity `V` measures (e.g., Δ projected output, Δ expected combat losses avoided, Δ counter-coverage) and how the best target is found (argmax over the finite set).
- **Determinism coexists with yomi.** Determinism is in **resolution**, not **information**: orders are still **hidden and simultaneous** until transmission (cmd's meso layer; after transmission every card is public, `Hyades_presentation.md` S5), so you are betting on the opponent's concealed order. The engine's argmax assumes a *believed* opponent state; the real game is choosing well under that uncertainty. So `V` being deterministic does **not** collapse the bluff. **R-C6:** the theater-state vector `V` reads from, and whether `V` is exact or an estimator.

---

## 7. Monte-Carlo balancing — no live players for the first pass

Because there is **no arbitrary input** and the **best-target value is statically determinable**, full games can be **simulated**: give each seat an **autopilot policy** (baseline: greedy-`V` — play the affordable card whose argmax value is highest; later, parameterized or tree-biased policies), run many **seeds × matchups × archetype/color assignments**, and read **outcome distributions**.

- **Balance targets (to define):** win-rate parity across the six sagas, the three homeworld archetypes, and node depths; no dominant single-tree line (cmd's combo-cost principle); a healthy elimination-clock distribution. **The autopilot's behavior is judged quantitatively** — a tree that wins too often under greedy-`V` is over-tuned.
- This makes balance a **measured** property of the card list + autopilot, re-runnable on every revision (and every content-hash bump). **R-C7:** the balance metric set and pass/fail thresholds.

---

## 8. What the sim & autopilot docs still need (authoring agenda)

To author the full list and run §7, these must be specified — most belong in `Hyades_simulation_model.md` and `Hyades_galaxy_and_autopilot.md`:

1. **Hull / class taxonomy + stats** — so "all new hulls," class restrictions, and acceleration are well-defined (Banks-style naming still open). *(blocks R-C4 and most Technology/Warfare/Production cards.)*
2. **Production model** — build rates, the pop→class gating table (R-P2), foundry output, the mobile-dock exception.
3. **Counter-graph numbers** — the weapon/defense/acceleration interaction matrix, so combat resolves deterministically and `V` for combat cards is computable (sim §5).
4. **Autopilot order semantics** (precedence is settled, §5.1) and **realization curves** (R-C2) per family.
5. **Trade / diplomacy resolution** — how lanes, partner-K lift, and pacts resolve each round (R-A3).
6. **The `V` inputs** — the theater-state vector, and the **MC autopilot policy** (R-C6, R-C7).
7. **Synthesis logistics** — supply-chain transit vs. abstract adjacency (R-M5), wastage handling.

Until 1–4 exist, cards beyond round 1 can be *named and slotted* (saga beats) but not given final outcomes, magnitudes, or costs. Round 1 is authorable now because its cards set **standing/posture orders** that need only the order families, not the hull/combat numbers.

---

## 9. Ratification points
- ~~**[R-C1](https://github.com/dwindlehop-pixel/hyades-4x/issues/148)** closed list of legal `target_rule` kinds~~ — **resolved (§1.1)** · **[R-C2](https://github.com/dwindlehop-pixel/hyades-4x/issues/149)** realization curves per order family · **[R-C3](https://github.com/dwindlehop-pixel/hyades-4x/issues/150)** scaling house-rules per tree · **[R-C4](https://github.com/dwindlehop-pixel/hyades-4x/issues/151)** lock the engine-efficiency example (magnitude/class/singleton) once hulls exist · ~~**[R-C5](https://github.com/dwindlehop-pixel/hyades-4x/issues/152)** order precedence algebra~~ — **resolved (§5.1)** · **[R-C6](https://github.com/dwindlehop-pixel/hyades-4x/issues/153)** `V` state-vector + exact-vs-estimator · **[R-C7](https://github.com/dwindlehop-pixel/hyades-4x/issues/154)** balance metrics + thresholds

---

## 10. Write capability is partitioned by tree, and the partition is enforced in the engine

**Author's ruling: only Warfare cards may carry Doctrine that kills population,
and this is enforced at the simulation level.** That is a constraint on the
*card layer's data*, not on card text, so it belongs here with the rest of the
contract.

### 10.1 The rule

> **A standing-layer write whose realization can reduce a player's population
> may appear only on a card whose `tree` is `Warfare`.** Every other tree's
> cards are population-safe by construction.

Three reasons it is a contract clause rather than an authoring convention:

- **It is what makes the trees mean anything.** Trees §2 gives each tree its own
  objective; §2.3.2 makes Warfare's the only one that scores by *lowering*
  someone else's stock. If a Growth card can crater a biosphere, five trees have
  a Warfare mouth and Warfare has no distinguishing act.
- **Its absence is silent.** Nothing in `CardEffect` or `DoctrineWrite`
  distinguishes a write that raises a ceiling from one that lowers it — both are
  an `f64` — so a mis-slotted card compiles, runs, and reports a plausible
  number. This is `AGENTS.md` §4's *"a quantity carries its unit in the type"*
  applied to a capability instead of a unit.
- **`Hyades_standing_layer_and_observation.md` §5 already says Doctrine and
  Design are written *only* by tree cards.** This says *which* tree, which is
  the half that was missing.

### 10.2 The predicate is on the write's value, not on its variant

The obvious implementation — a list of population-lethal `DoctrineWrite`
variants — is wrong, and the shipped card list shows why. `TIER0` card 5 is
**Growth / LessGuarded**, carrying `WriteDoctrine(BiosphereRegen(1.5))`. The
variant is population-lethal: `biosphere_regen_bonus` scales the rate the
biosphere regrows toward `bio_max`, and since T-94 an over-capacity world decays
*toward* its ceiling rather than overshooting to zero, so a factor below `1.0`
starves growth and, sustained, lowers the standing stock population is drawn
out of (design law #11). At `1.5` it does the opposite and is harmless.

So the predicate reads the **argument**:

```text
lethal(WriteDoctrine(GrowthRate(f)))     =  f < 1.0
lethal(WriteDoctrine(BiosphereRegen(f))) =  f < 1.0
lethal(WriteDoctrine(SurveyVehicles(_))) =  false
lethal(WriteDoctrine(ReinvestBias(_)))   =  false
lethal(UnlockDesign(..))                 =  false      // Design adds a roster entry
lethal(DiscloseScans)                    =  false
lethal(WriteWorks(..))                   =  false      // works are industrial, §1.1
```

`lethal` is **total over `CardEffect`**, so a new variant must state its answer
rather than defaulting to permitted. That is the property worth having: the check
fails closed when the card layer grows.

### 10.3 Where it is enforced, and why there are two places

Two enforcement points, for two different failure modes, and both are cheap:

1. **At the card list** — a `const` assertion over `TIER0` that no non-Warfare
   card carries a lethal effect. This is a **static** property of shipped data,
   so it costs nothing at runtime and fails the build rather than a match. It is
   the same shape as the `compile_fail` doctest that stops a whole Band being written
   as a bare number (`AGENTS.md` §4).
2. **In `Order::coerce`** — a play of a lethal card from a non-Warfare tree
   coerces to `Order::pass`, like any other illegality. Redundant while the list
   is static, and **not** redundant once cards are data: §7's Monte-Carlo
   balancing revises the list every run, and netcode §5.1 requires every client
   to reach the same verdict from state it already holds. Legality here is a
   pure function of `(card.tree, card.effect)`, both of which every client has,
   so the coercion is free of message exchange and cannot desync.

**Coerce, never reject** (§1, netcode §5.1). A lethal card in the wrong tree is
not an error to surface; it is an illegal order, and an illegal order becomes a
pass.

### 10.4 What the rule does *not* say

Stated so the boundary is not re-argued later:

- **It does not make Warfare cards population-lethal.** It licenses them. The
  first Warfare card specified (`Hyades_warfare_tree.md` §7) carries no lethal
  write at all — its
  lethality is to hulls — and it is still a Warfare card for reasons of its own.
- **It does not cover Design.** A roster entry adds a hull; hulls kill people
  by being used, which is combat, not a standing-layer write. Gating Design by
  tree would forbid Technology from unlocking an Offensive hull, which §8.3's
  cross-tree ladder disruption requires it to be able to do.
- **It does not cover indirect economic harm.** A Politics card that publishes a
  rival's holdings gets their colonies attacked; that is the design working
  (politics §5.3). The rule is about a *write* whose own realization reduces
  population, not about consequences downstream of other players' choices.
- **It is not a claim that population loss is currently costly.** It is not:
  `Hyades_industry.md` §1.8 records that no output function in the engine reads
  population, so a population kill costs its target nothing per year. The gate
  and the thing it gates are separate work items (T-109 and T-107).

**R-TREE11** carries the two calls this leaves open: whether `lethal` should be
a *sign* test as above or a declared capability flag per card, and whether the
partition is exclusive (only Warfare) or a floor (Warfare must carry some,
others may not) — the same shape as R-O33's lean-as-a-ratio rule, which this
deliberately does not follow, because a ratio cannot express a prohibition.
