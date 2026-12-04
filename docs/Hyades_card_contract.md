# Hyades — Card Design Contract & Balancing
*The normative spec for what a Hyades card **is**, how its effect realizes in the simulation theater, and how the whole list is balanced by Monte Carlo without a live playerbase. Governs every card (round-1 and beyond) in `hyades_opening_actions_r1.json` and successors. Companion to `Hyades_simulation_model.md` (sim §), `Hyades_command_cards.md` (cmd §), `Hyades_galaxy_and_autopilot.md` (world model), and `Hyades_autopilot_colonization_growth.md` (the first detailed autopilot). Calls flagged **R-Cn**. **Rev 2:** cards issue **instant global orders** executed at light-speed via relativistic event-scheduling (§2, correcting the earlier "no instant" framing); the always-false `arbitrary_input` flag is dropped (the rule in §1 stands). **§11** adds timing attacks: cards whose value accrues for each round the target has not answered (the author's ruling), with R-C8–R-C11 ratified.*

---

## 1. The cardinal rule — no arbitrary input

**A card is `(costs, target)`. Playing it is: meet the costs, place it on a target. Nothing else.** Strategic play must stay this simple. Cards that demand **arbitrary input are verboten.**

- **Forbidden:** free-numeric input ("send *how many* ships?"), freeform coordinates, "choose any N of M," sliders, or any choice whose option set is not small, finite, and enumerable from the theater state.
This is not only ergonomic; it is the precondition for §6–§7 (deterministic value, Monte-Carlo balance).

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

What is built: `cards::Target` implements **null** (`Target::None`) and **empire** (`Target::Player`). The other six kinds have no engine representation yet, and the wire widths for all eight are **R-NET4**'s to set (netcode §4.2).

---

## 2. What a card does — an instant global order, executed at light-speed

A properly designed card **issues an instant, global order**: the moment it resolves, that directive is your empire's standing intent everywhere at once. What is **not** instant is the order's *consequences in the theater* — because the simulation is **relativistic**.

- **The outcome is an autopilot order**, set instantly. Named order families: **production, expansion, trade, research**, plus **combat/posture, synthesis, fortification** (§5).
- **Effects propagate at light-speed via event-based scheduling.** When an observation at one place must produce a response at another **N light-years away, the response is queued N years in the future** — nothing outruns light. A scan result must *reach* a production center before it can build; a reaction to a detected fleet is scheduled by the distance to the responder. The simulation is a **discrete-event schedule whose every causal edge carries a light-travel delay.**
- **The lag is the counterplay window.** Because consequences ripple outward at *c*, an opponent who sees the order land has the light-cone gap to respond before its value matures. This — not a slow progress bar — is where counterplay lives.
- **Realization modes** (`realization`): `standing` (bites once the order's light reaches the actors, then each round), `over_time` (value accrues as the light-cone widens), `on_new_production` (future builds only). **R-C2:** the realization/lag curve per order family.

**Information model.** The **command view is omniscient** — the player sees the true theater state, for planning. The **simulation runs on fog of war**: units act only on what they have **scanned**, **stealth** hides the rest, and the light-lag above delays every reaction. The strategic space is exactly that gap — the player sees sooner than the empire can react, and spends cards to close it (still bounded by *c*). Full detail in `Hyades_autopilot_colonization_growth.md` §1.

---

## 3. Replay & scaling

Some cards are **singletons** (played once, ever); others may be **played again — at most once per round — for additional effect.** The marginal effect is **diminishing, snowballing, or constant**, and which one depends on the **tree, the whole-game strategy, the node depth, and the theater state** (so the same scaling tag can behave differently in different games).

- `replay` ∈ {`singleton`, `once_per_round`}; `scaling` ∈ {`diminishing`, `snowballing`, `constant`, `contextual`, `n/a`}.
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

**R-C5:** the precedence algebra — when two orders touch the same state (e.g., two expansion biases, or a card vs. The Compass), how do they compose (override / sum / most-recent / weighted)? This is load-bearing for determinism.

---

## 6. Deterministic value & the computable best target

Every card has a **deterministic value function** `V(card, target, theater_state)` over its finite legal targets, and the engine can compute the **argmax target** — *where the card's value is largest.* The player may pick a different target for whole-game-strategy reasons, but the value itself is **deterministic**.

- **`value_model`** (per card) names the quantity `V` measures (e.g., Δ projected output, Δ expected combat losses avoided, Δ counter-coverage) and how the best target is found (argmax over the finite set).
- **Determinism coexists with yomi.** Determinism is in **resolution**, not **information**: orders are still **hidden and simultaneous** (cmd's meso layer), so you are betting on the opponent's concealed order. The engine's argmax assumes a *believed* opponent state; the real game is choosing well under that uncertainty. So `V` being deterministic does **not** collapse the bluff. **R-C6:** the theater-state vector `V` reads from, and whether `V` is exact or an estimator.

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
4. **Autopilot order semantics + precedence** (R-C5) and **realization curves** (R-C2) per family.
5. **Trade / diplomacy resolution** — how lanes, partner-K lift, and pacts resolve each round (R-A3).
6. **The `V` inputs** — the theater-state vector, and the **MC autopilot policy** (R-C6, R-C7).
7. **Synthesis logistics** — supply-chain transit vs. abstract adjacency (R-M5), wastage handling.

Until 1–4 exist, cards beyond round 1 can be *named and slotted* (saga beats) but not given final outcomes, magnitudes, or costs. Round 1 is authorable now because its cards set **standing/posture orders** that need only the order families, not the hull/combat numbers.

---

## 9. Ratification points
- ~~**[R-C1](https://github.com/dwindlehop-pixel/hyades-4x/issues/148)** closed list of legal `target_rule` kinds~~ — **resolved (§1.1)** · **[R-C2](https://github.com/dwindlehop-pixel/hyades-4x/issues/149)** realization curves per order family · **[R-C3](https://github.com/dwindlehop-pixel/hyades-4x/issues/150)** scaling house-rules per tree · **[R-C4](https://github.com/dwindlehop-pixel/hyades-4x/issues/151)** lock the engine-efficiency example (magnitude/class/singleton) once hulls exist · **[R-C5](https://github.com/dwindlehop-pixel/hyades-4x/issues/152)** order precedence algebra · **[R-C6](https://github.com/dwindlehop-pixel/hyades-4x/issues/153)** `V` state-vector + exact-vs-estimator · **[R-C7](https://github.com/dwindlehop-pixel/hyades-4x/issues/154)** balance metrics + thresholds · ~~**[R-C8](https://github.com/dwindlehop-pixel/hyades-4x/issues/372)** what counts as answering a timing attack~~ — **resolved (§11.3): the answer's effect in the simulation** · ~~**[R-C9](https://github.com/dwindlehop-pixel/hyades-4x/issues/373)** a timing attack's value per unanswered round, and when it is measured~~ — **resolved (§11.4): rising per round, total ∝ n²; measured at the moment of play** · ~~**[R-C10](https://github.com/dwindlehop-pixel/hyades-4x/issues/374)** when the answer moves from tier 0 to tier 1~~ — **resolved (§11.5): answer tier equals attack tier** · ~~**[R-C11](https://github.com/dwindlehop-pixel/hyades-4x/issues/375)** the allocation of timing attacks across Proactive and Reactive trees~~ — **resolved (§11.6): the tree design of cmd §4 places them**

To-do: [#376](https://github.com/dwindlehop-pixel/hyades-4x/issues/376), the timing-attack measurement bed (§11.7).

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

---

## 11. Timing attacks — value that accrues while the target has not answered

A **timing attack** is the author's term, taken from StarCraft 2, for a card
whose value to its player accrues for each round its target has not played an
answer. This section states what the author ratified, what the rest of this
contract already implies about it, and what is open.

### 11.1 `RATIFIED` · The category (the author's ruling)

> *"The card design space needs to establish 'timing attacks' like StarCraft 2.
> Namely, some cards get a lot of value if the target doesn't play a tier 0
> counter (or tier 1 late game) and the value is proportional to the number of
> turns without an answer. This needs to be appropriately distributed between
> reactive and proactive trees."*

Read against this contract's terms ("turn" is a **round**, the interval between
two barriers, netcode §1):

1. **Some cards are timing attacks.** Not every card; the category sits beside
   the rest of the card list.
2. **An answer is a card.** A timing attack is answered by a **tier-0** card, or
   by a **tier-1** card in the late game. "Late game" is the attack's own tier
   (R-C10, ratified, §11.5).
3. **Value grows with the rounds left unanswered,** in proportion to their
   count. "Proportional" is the per-round payout, so the total grows as `n²`
   (R-C9, ratified, §11.4).
4. **Both Identities carry them.** Timing attacks and their answers are
   distributed across the Proactive trees (Warfare, Production, Growth) and the
   Reactive trees (Expansion, Technology, Politics), by the tree design of
   cmd §4 (R-C11, ratified, §11.6).

| symbol | name | unit | where it is set |
|---|---|---|---|
| `k` | the barrier at which the attack is played | round index | the attacker's order |
| `n` | rounds unanswered: barriers from `k` to the barrier whose answer closes the attack | rounds | the target's order, and R-C8 |
| `Δ` | the length of a round | yr | `SimConfig::years_per_round`, 400 (placeholder) |
| `v_r` | the value the attack accrues in the `r`-th unanswered round | the attacker's tree metric (trees §4.2) | the card |
| `V(n)` | the attack's total value, `Σ_{r=1..n} v_r` | as `v_r` | — |

### 11.2 What the existing contract already implies

These follow from ratified rules and are stated so they are not re-derived.
They are not new decisions.

- **`n ≥ 1` for every attack that was not answered in advance.** Orders are
  hidden and simultaneous (§6, netcode §1), so a target cannot answer at the
  barrier the attack is played. Its earliest response is barrier `k + 1`, and
  `V(1)` is the value every timing attack collects unless the answer was
  already in play. **Playing the answer before the attack is seen** costs an
  action that is wasted if no attack comes; that bet is the yomi (reading the
  opponent's concealed choice) a timing attack adds.
- **The target answers what it has observed, not what was played.** The
  observable is the fleet and the mineral drawdown, delayed by light-lag and
  scoped by scanning (std §6, std §6.5). A Doctrine write is readable once
  trajectories resolve; a Design write must be approached to be read (std §2).
  An attack whose signature reaches the target after barrier `k + 1` adds
  rounds to `n` that the target could not have avoided. Whether that happens on
  the standard bed is unmeasured: it needs a census of detection time against
  `Δ` per attack.
- **L5 is the same quantity read from the answering side** (std §10: a hard
  counter committed earlier is strictly better). Under a timing attack, an
  answer that lands one round earlier removes one `v_r` from the attacker's
  total. So for an answer that is a Design write (R-O37 scopes L5 to Design
  writes), L5's decay `f(r)`, which R-O11 has not yet written into §5, can be
  derived from `v_r` instead of tuned on its own. That is a recommendation for
  R-O11, `OPEN`.
- **An attack's value is conditional on the target not answering,** which is
  std §2's definition of a high-σ card (the less-guarded slant or a tier-1
  reach). A loud attack is seen early and collects about `V(1)`; a quiet one
  collects more rounds and, by R-O19's convexity condition, must pay for the
  concealment with a lower `v_r`. The slant triad therefore applies inside the
  set of timing attacks as it does across the whole list.
- **Only Warfare attacks may lower the target's population** (§10). A timing
  attack in any other tree accrues on its own player's stock, or on a stock of
  the target's that is not population.

### 11.3 `RATIFIED` · R-C8 — an answer is its effect in the simulation (the author's ruling)

**A timing attack stops accruing when the answer card's writes close the
attack's mechanism in the simulation,** so the answer's effect reaches the
attack at light speed, like every other consequence (§2). Playing the answer
card is not by itself the answer. Each timing attack card names the cards that
answer it, and a test asserts that each named answer closes the mechanism: the
attack's per-year effect, read over the round after the answer lands, falls to
a stated fraction of its unanswered rate (the fraction is a placeholder until
measured, §11.7). This adds no replicated state and no inbound channel (design
law #15).

*Superseded alternative, recorded so it is not re-proposed:* the engine checks
at each barrier whether the target has played a card on the attack's answer
list and stops the attack's writes at that barrier with no light-lag —
rejected, it needs a per-attack record in replicated state (netcode B3) and a
rule outside the simulation.

### 11.4 `RATIFIED` · R-C9 — how value grows per round, and when it is measured (the author's rulings)

**`RATIFIED` (the author's ruling): the per-round value rises with each
unanswered round.** `v_r = r · v`, where `v` is the attack's first-round value,
so `V(n) = v · n(n + 1)/2`: the payout in a round is proportional to the
rounds the attack has gone unanswered, and the total grows as `n²` for large
`n`. Concretely, `V(1) = v`, `V(2) = 3v`, `V(3) = 6v`. The linear form
`v_r = r · v` is a placeholder; the ruling fixes that the rate rises, not its
exponent.

**What this needs in the engine, given R-C8.** The escalation reads the number
of barriers since the attack was played, not whether it was answered: the
answer still acts only through the simulation (§11.3). So the state an attack
adds is the barrier index at which it was played, per attack, which is a
fact of the order transcript every client already holds (netcode §1), and its
writes scale by `r` at each barrier. No "answered" flag enters replicated
state. A card with this behavior is a new write shape: `CardEffect` has no
variant whose magnitude changes at later barriers today.

**The one pair built today does not meet the ruling.** The armed frontier's
blockade (`TIER0[15]`) is a standing write with no escalation. Its coverage
rose from 10.8% of rival launches in the century after play to 28.6% in the
century after that (warfare §8.17.6, appendix §D.4; estimates, one bed), but
that is blockaders arriving on station inside the first round, not a rate that
rises per round, and the target's launch rate it reads rises and falls over the
game. Making it a timing attack in the ratified sense needs an escalating write
(for example the blockade reserve `ARMED_FRONTIER_BLOCKADERS` scaled by `r`,
which is an inference about a candidate write, not a design).

**`RATIFIED` (the author's ruling): the value target is measured at the moment
the card is played, not after the answer is refused.** *"When to measure is
after the card is played, not after answer is refused. The yomi engine requires
anticipating your opponent's moves before they are committed."* A timing
attack is costed like every other card, by trees §4: at earliest legal play
(§4.4), against the same seat passing, 1.5x–2.0x its own tree's metric at P92
(the 92nd percentile over seats, §4.2). The target's response is whatever its
policy commits *without* having seen the attack, so whether the answer is
already in play, lands one round later or never is part of the distribution
the percentile is read over, not a condition the measurement fixes. `V(n)` for
a fixed `n` is a diagnostic of the card's shape (§11.7), not its balance point.

*Superseded recommendation, recorded so it is not re-proposed:* reading the
band at `n = 1` (the target answering at the first barrier after the attack)
— rejected, it conditions the value on the target's response after the attack
is committed, where the yomi engine prices the attack against the opponent's
moves before either side commits.

### 11.5 `RATIFIED` · R-C10 — the answer's tier equals the attack's tier (the author's ruling)

**A tier-0 timing attack is answered by a tier-0 card; a tier-1 attack by a
tier-1 card.** "Late game" in §11.1 is the point at which attackers have
descended a node: a tier-1 reach is legal in round 1 (std §0), but it costs
`base + 1` (cmd §5), so tier-1 attacks are the later ones in practice. The rule
is a property of card data, so a test can enumerate it, and it adds no
constant.

*Superseded alternatives, recorded so they are not re-proposed:* (a) from a
fixed round onward, tier-0 answers stop closing tier-0 attacks — rejected, it
adds a round constant to tune; (b) a tier-0 answer of fixed magnitude stops
sufficing once the attacker's economy grows — rejected, whether it holds
depends on the run and cannot be enumerated from card data.

### 11.6 `RATIFIED` · R-C11 — the allocation follows the tree design (the author's ruling)

**No allocation rule is added for timing attacks.** The tree design already
places them: a timing attack is a card on a node, and cmd §4 decides what a
node carries. Read against cmd §4:

- **A Proactive tree "generates its own threats and wins by acting"** (cmd §0
  rev 9); its deep nodes, pure Proactive at the win-object, carry attacks.
- **A Reactive tree "wins by outlasting, punishing, or redirecting what the
  board state already contains"**; its deep nodes carry answers, and attacks
  that punish a position the target left open.
- **Identity trends with depth.** Near any tree's mouth, cheap nodes may carry
  a proactive-flavored pull regardless of the tree's Identity, so tier-0
  attacks can sit in any tree; a deep proactive-flavored node in a Reactive
  tree buys its tempo with less total value (cmd §4).
- **Counters live in other trees** (politics §4.5, design law #7's combo
  requirement), so an attack's answers are placed by the cross-tree workflow,
  not inside the attack's own tree.

**Candidate pairs** — a register of candidates, not a rule. One is built; the
rest are drawn from mechanisms other specs already name, and every row except
the first is a placeholder.

| attack tree (Identity) | attack mechanism | answer tree (Identity) | answer mechanism | status |
|---|---|---|---|---|
| Warfare (Proactive) | the armed frontier's blockade at rival ports, `TIER0[15]` (warfare §8.17) | Technology (Reactive) | missile sentries at every center, `TIER0[13]` (technology §9) | both cards built; **that the sentries close the blockade is not measured** (§11.7) |
| Politics (Reactive) | cornering a color on the Exchange (politics §4.5) | Growth (Proactive); Production (Proactive) | autarky lowers the demand that makes the target biddable; substitution routes around the cornered color (politics §4.5) | named, not built |
| Technology (Reactive) | a Design that out-counters the target's roster on its per-player ladder (std §8) | Production (Proactive) | numbers: under Lanchester's square law (fighting strength grows with the square of fleet size) `N` hulls offset a Design advantage, std §8.2 (R-O49) | named, not built |
| Expansion (Reactive) | settling worlds near a rival that the rival has not picketed | Warfare (Proactive) | the armed frontier's pickets on held ground (warfare §8.8) | not designed |
| Production (Proactive) | `OPEN` — cmd §5 routes "seize value" to Production; one reading is taking a rival's ore at a rock both mine (mining is non-exclusive) | `OPEN` | — | not designed |
| Growth (Proactive) | `OPEN` — §10 forbids a Growth write that lowers population, so the attack accrues on Growth's own work-years from the target's unanswered position | `OPEN` | — | not designed |

Each pair is a counter-graph edge, placed through the cross-tree workflow (the
card workflow places no edge).

### 11.7 `OPEN` · Measurement — the bed is not built

A timing attack is balanced by trees §4.2's card-against-pass ratio at the
moment of play (§11.4). Its shape is a function of `n`, which that ratio does
not show, so the bed also reads `V(n)` as a diagnostic. The bed needs, on the standard
twelve-seat bed with common random numbers (the same galaxies in every arm):

- the attack played at the first barrier (200 yr) and the answer at barrier
  `k + n`, for each `n` the bed allows. At `Δ = 400` yr on the 3,000-yr bed
  (trees §3.1) there are 7 barriers (200, 600, …, 2,600 yr), so `n ≤ 6` is an
  upper bound set by the bed's length;
- `V(n)` as the attacker's tree-metric ratio against the same seat passing,
  with the target's ratio beside it (trees §5.4, R-TREE12, for a Warfare
  attack);
- a fit of `V(n)` to `n(n + 1)/2` with residuals, which tests R-C9's shape on the
  card that exists;
- the card-against-pass ratio at earliest legal play with the target's own
  policy deciding whether to answer, which is the balance measurement (§11.4);
- **a reach audit for the answer** (card workflow Stage 4): count the attack's
  per-year effect in the round after the answer lands, against the same round
  with no answer. For the built pair this has not been read. What is recorded
  is that the sentry card's seat founded **−28.8 ± 6.9** colonies (SE over 4
  seeds, 3 seats, 800 yr, appendix §D.24) against the Warfare-only arm, and
  that blockade stacks wrecked sentries faster than centers replaced them until
  R-WAR47 priced the loss (`AGENTS.md` §2, T-139). Neither says whether the
  sentries close the blockade.

No harness carries special sim code for this (`AGENTS.md` §6): both cards are
played through `apply_orders` at their barriers.

### 11.8 Register

R-C8 ([#372](https://github.com/dwindlehop-pixel/hyades-4x/issues/372)), R-C9 ([#373](https://github.com/dwindlehop-pixel/hyades-4x/issues/373)), R-C10 ([#374](https://github.com/dwindlehop-pixel/hyades-4x/issues/374)) and
R-C11 ([#375](https://github.com/dwindlehop-pixel/hyades-4x/issues/375)) are ratified (§11.3–§11.6). Open: the measurement bed
[#376](https://github.com/dwindlehop-pixel/hyades-4x/issues/376) (§11.7), and the escalating write the first card built to
R-C9's ruling needs (§11.4). They are also listed in §9.
