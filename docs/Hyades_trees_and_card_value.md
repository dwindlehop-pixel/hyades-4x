# Hyades — The Trees: Tone, Objectives, and Card Value

*The normative spec for **what the six trees are about, what each one is trying to
maximize, and how a card's power is measured and compared.** Companion to
`Hyades_galaxy_and_autopilot.md` §7 (the sagas and the color spine, which §1
here **amends**), `Hyades_card_contract.md` (the card data model),
`Hyades_standing_layer_and_observation.md` §5 (Doctrine and Design as state),
`Hyades_industry.md` §5 (works) and §8.1 (refined mass traverses real space), and
`Hyades_politics_trade_and_intelligence.md` (the Exchange). Calls flagged
**R-TREE\<n\>**.*

*Rev 1. **Nothing here is Monte-Carlo ratified.** §2 settles what each tree is
measured on and §4 settles how a card's value is defined; every magnitude,
threshold and coefficient is a **placeholder** and says so. What is being agreed
is shape, because that is the part a later measurement cannot fix.*

---

## 0. What this settles

Three things, and the first is a correction rather than an addition.

1. **The tone.** Every winning game is a story about how love wins — told by the
   winner, about themselves, and the player can see what actually happened. It is
   **satire**, and §1 says what the satirical target is and what that forbids.
2. **Six objectives, not one.** Every measurement in this project so far has run
   against a single global objective (colony count, with colony-years as the
   guard). That cannot balance six trees, because five of them are not trying to
   do that. §2 defines one objective per tree, **per player**.
3. **What a card is worth.** Not an average. Card value is a *distribution* over
   galaxies, opponents and moments, and the design target is its **92nd
   percentile**, with the median and 98th as secondary reads. §4 states the
   contract and the tier constraints.

---

## 1. The story is satire, and the empire is the unreliable narrator

### 1.1 The frame

**Every winning game in Hyades is Paul Atreides' jihad, or The Mule's empire.** A
charismatic power sweeps a known universe, and the civilisation that did it
tells itself — sincerely, at length, in its own official voice — that this was
love: that it reached, nurtured, provided, bound, understood, and parted only
with what could not love. The mechanics record conquest, extraction and
progressive elimination. Both are true statements about the same game.

**The load-bearing comparison is Helldivers.** Super Earth's satire works because
Super Earth is *never winking*: the Eagle Sweat commercial is a real commercial,
Managed Democracy is described with pride, and the player supplies the irony. The
game does not tell you the joke; it performs the thing straight and trusts you.

So: **love-winning is in-game mythmaking by the player's own empire**, and the
player registers the gap.

### 1.2 The gap is the design, and it must be legible

A satire the player cannot see is just propaganda. The gap only exists if both
halves reach them:

- **The empire's voice is sincere, warm, and everywhere it belongs** — card
  names, flavour, tree sagas, victory text, UI chrome. It believes itself.
- **The simulation's readouts are plain and unvarnished, and are never laundered
  through that voice.** A biosphere reduced from `Band III` to `Band Empty` reads
  as a biosphere reduced from `Band III` to `Band Empty`. Numbers do not get
  euphemisms.

**The chronicle is the mechanism** (R-TREE1). At the end of a game the winner's
empire writes its own history, generated from what actually happened, in its own
register — and the euphemism is *derived from* the atrocity rather than replacing
it. An orbital bombardment that removed eight Bands of living mass is filed as an
**Ecological Simplification Initiative**, with the expected-value arithmetic that
justified it, next to the number. The player did the thing, and reads what their
civilisation says it did.

That is the whole joke, and it is the only place the design is allowed to make
it. Everywhere else, straight.

### 1.3 The satirical target

**Tech founders planning a multiplanetary civilisation, and the use of effective
altruism to justify atrocity.** Specifically the register in which:

- expansion is framed as a moral obligation to unborn trillions, so that anything
  standing on the land is an *obstacle to the light cone*;
- harm is netted out in expectation, at a scale where the arithmetic stops being
  checkable and starts being a license;
- the language of care — flourishing, stewardship, the long term, the garden — is
  the working vocabulary of an extraction operation;
- and the people running it are **sincere**, which is what makes it worth
  satirising rather than merely condemning.

The target is an ideology and its powerful adherents. It is not the players, and
it is not any real person by name.

### 1.4 Register rules for card and flavour text

Concrete, so this is checkable rather than a vibe:

1. **Never wink.** No card may signal that it knows it is in a satire. The
   moment one does, the player stops supplying the irony and the gap closes.
2. **Bureaucratic and founder registers, both sincere.** Program names, launch
   language, mission statements, initiative titles. Warm hard SF, never imperial
   or naval — `Hyades_galaxy_and_autopilot.md` §7's rule survives intact and is
   in fact what makes the satire land.
3. **Expected-value language is the empire's native idiom** and is used most
   heavily where the act is worst. Bathos is the tool: the same careful moral
   arithmetic applied to a shipping schedule and to a sterilised world.
4. **The `role` subtitle stays.** Every card names its mechanic plainly, so the
   fiction cannot drift free of what the card does — the gap is between the
   empire's *framing* and the outcome, never between the card's text and its
   rules.
5. **Flavour text is the author's own** (`AGENTS.md` §6). This section constrains
   register; it does not license anyone to rewrite the author's lines.

### 1.4b A card's name and flavor read the game it is played in

**`RATIFIED` (the author's direction):** a card's flavor text, and potentially
its name, change with what this empire and the card's target have played.
Privateers against a peaceful empire read differently from Privateers against
an empire that has already declared you an enemy; a Growth card is biological
by default and reads differently if Production reached an android workforce
first. So each card carries a **voice table** — a default reading and one row
per context that changes it — authored in its tree spec
(`.claude/skills/card-workflow`, Stage 9).

- A context is a condition over state the command layer shows every player:
  cards played by this empire and by the target, the relation between them,
  which tree reached a milestone first.
- A context changes the name, the flavor, or both. **It never changes the
  `role` subtitle or the rules** (§1.4 rule 4).
- The choice is made in presentation from `Snapshot` and nothing flows back
  (design law #15).
- Every row is the author's to approve (§1.4 rule 5); drafts are labeled.

**`OPEN` — R-TREE13: `Snapshot` does not carry which cards each seat has
played, or the relation between seats**, so no voice table can be resolved
yet. **What would settle it:** a `PlayerSnapshot` field listing played cards by
round (the `CardPlayed` log already records them), and the relation once
diplomacy exists (T-11).

### 1.5 What this amends

`Hyades_galaxy_and_autopilot.md` §7 says the game "carries hope (a young people
*setting out*)", and leaves Warfare's Beloved Republic deliberately open —
*"whether the belief is true or is Unforgiven's self-told lie is the story each
unique game decides."*

**That ambiguity is now settled, and in one direction: it is the self-told lie,
and the game is on the player's side of knowing it.** The hope is real *as the
empire's sincere belief about itself*; the satire is the distance between that
belief and the board. §7's six sagas, six modes of love, and the Western register
for The Hard Mercy all stand unchanged — they are the empire's voice, which is
exactly what this section says they should be. What changes is that they are no
longer the game's own claim about what happened.

### 1.6 What this forbids

- **Mechanically rewarding cruelty while narratively condemning it.** That is the
  ordinary grimdark move and it is not this. Here cruelty is narratively
  *celebrated*, as altruism, by the people who did it.
- **A neutral or omniscient narrator anywhere in the shipped fiction.** There is
  no voice above the empires telling the player what to think. The simulation's
  numbers are the only unaligned witness, which is why §1.2 forbids dressing
  them.
- **Winking, in any card, ever.** Stated twice on purpose.

---

## 2. Six objectives, one per tree

### 2.1 Why one global objective was wrong

Every ratification in this project has been measured against **absolute colony
count at a fixed horizon**, with colony-years as the guard. That is the right
objective for exactly one tree — Expansion — and it is actively misleading for
the other five. A Warfare card that ends a neighbor's colony *lowers* the global
count. A Production card that converts minerals into hulls does not move it at
all. Measured on the shipped objective, half the design scores zero or negative.

Worse, it is a **single-player** objective in a table game. Ending a rival's
expansion is worth as much as growing your own, and no aggregate over all seats
can express that.

So: **one objective per tree, evaluated per player.**

### 2.2 Terms

Defined before use (`AGENTS.md` §6), because §3 and §4 both index on them.

| symbol | name | unit | where it comes from |
|---|---|---|---|
| `i`, `j` | player (seat) indices | — | `PlayerId` |
| `T` | measurement horizon | yr | §3.1, **3,000** (was 8,000; revised by the author) |
| `C_i(t)` | colonies owned by `i` at time `t` | count | `SimReport::players[i].colonies` |
| `V_i(t)` | works owned by `i` | kt of works | `Hyades_industry.md` §5 — **not yet built** |
| `F_i(t)` | fleet **enclosed volume** owned by `i` | hull units³ | `HullType::hull_volume` summed over owned hulls (R-PROD5) |
| `Q_i(t)` | capability of `i` | kt of anchor-equivalent capability | §2.3.5; Technology spec §4 |
| `w_ij` | Warfare's neighbor weight of `j` from `i`'s view | dimensionless, `Σ_j w_ij = 1` | §2.3.2, fixed at game start |
| `φ_ij(t)` | share of `j`'s output accruing to `i` | dimensionless, `Σ_i φ_ij ≤ 1` | §2.3.6, from delivered freight |
| `κ` | Politics coupling constant | dimensionless, `0 < κ < 1` | §2.3.6, placeholder |
| `X_i` | a tree's stock for player `i` | tree-specific | one of `C`, `V`, `F`, `Q` |
| `g` | exponential growth rate of a stock | 1/yr | §2.4 |
| `t₂` | doubling time of a stock, `ln 2 / g` | yr | §2.4 — **the numeraire** |

**Every objective is an integral of a stock over the horizon** — an
"`X`-years" — which is the form colony-years already has and the reason it is
the guard the project trusts (`AGENTS.md` §7: count at a horizon is a weak
invariant; the integral falls the moment anything slows down).

**The standing indicator reads these six stocks** (`Hyades_presentation.md` WP2, RATIFIED
formula): per player, at each card-step boundary, each stock divided by the
largest across the table, combined by a weighted geometric mean. Two
consequences for this section: every stock here is an integral, so none falls
when an empire collapses; and Warfare's `W_i` can be negative, which the
indicator's ratio and logarithm do not accept (R-PS14, OPEN).

### 2.3 The six

#### 2.3.1 Expansion — colony-years, absolute

```text
E_i = ∫₀^T C_i(t) dt
```

The shipped objective, unchanged, now correctly scoped to one tree.

#### 2.3.2 Warfare — colony-years relative to the table, neighbor-weighted

```text
W_i = ∫₀^T [ C_i(t) − Σ_{j≠i} w_ij · C_j(t) ] dt
```

**Ending a neighbor's colony is worth exactly what founding your own is**, and
slowing or reversing a neighbor's expansion scores continuously rather than only
on kills. `w_ij` weights near neighbors heavily — a rival across the theatre is
someone else's problem.

Proposed form, reusing the hyperbolic shape R-IND12 already uses and a quantity
the engine already computes:

```text
w_ij ∝ 1 / (1 + d_ij / λ_w)        normalized so Σ_{j≠i} w_ij = 1
```

with `d_ij` the distance between the two empires' holdings centroids and `λ_w` a
placeholder length scale (**R-TREE2**).

**`d_ij` is measured once, at game start, from homeworld positions — and this is
an anti-farm rule, not an optimization.** A live `d_ij` would be a term the
Warfare player can move without fighting: expand *away* from a strong rival and
their weight falls, scoring the same as having beaten them. `AGENTS.md` §2's
invariance rule in its exact form — *what could a card do to move this without
moving the world?* Freezing `w_ij` at setup answers "nothing".

> **Warfare's objective is relative, and that is not a violation of the
> invariance rule.** The rule forbids a metric the optimized thing can move
> *without moving the world*. Destroying a rival's colony moves the world. The
> distinction is the whole reason `w_ij` is frozen and `C_j` is not.

**Measured, and it cannot be read on the standard bed at all — for a reason that
is about the galaxy generator, not about the metric** (`examples/tree_gradient`,
R-TREE8). Summed over seats, `Σ_i W_i` reports `−0.0000 ± 0.0000` on all four
seeds. That is not a noisy small number, it is an algebraic zero: at 3 seats the
homeworlds sit on a hex ring at pairwise distance **77.942 ly, spread 0.000%, on
every seed** — an equilateral triangle. So every `w_ij = 1/2`, the weight matrix
is doubly stochastic, and

```text
Σ_i W_i = Σ_i C_i − Σ_j C_j · (Σ_{i≠j} w_ij) = Σ_i C_i − Σ_j C_j = 0
```

identically, for any colony distribution, at any horizon, under any
configuration. No number of seeds or years rescues it.

Wider tables are not symmetric — the same measurement gives pairwise spread
**100.0% at 6 seats and 286.4% at 12** — so `w_ij` is non-uniform there and the
seat sum is no longer identically zero. But it remains a contrast between
near-identical players, which is the deeper point: **Warfare is a per-seat
objective and needs an asymmetric bed**, one seat carrying the card or the knob
and the rest at the default. That is a different experiment from the symmetric
CRN bed every other measurement in this project uses, and it has to be built
rather than assumed (**R-TREE8**).

#### 2.3.3 Growth — work-years

```text
G_i = ∫₀^T V_i(t) dt
```

**Blocked on the works pipeline** (`Hyades_industry.md` §5, T-73/T-74): works do
not exist in the engine yet. Until they do, the honest interim stock is
**infrastructure in kilotons** once T-70 lands — infrastructure is the industrial
stock works are bought with, so it is a leading indicator of the real quantity
rather than a different one. Flagged so the substitution is not forgotten
(**R-TREE3**).

#### 2.3.4 Production — fleet-years, in volume

```text
P_i = ∫₀^T F_i(t) dt
```

`F_i(t)` is the **enclosed volume `r³`** of every hull `i` owns, summed —
shell plus interior, in hull units cubed.

**Volume, never hull count and never mass**, and the two exclusions are
different arguments.

**Counting hulls rewards fragmentation outright**, which contradicts design
law #3 in one step.

**Counting mass is the subtler error, and it stood for two revisions.** Since
R-O57 dry mass *is* mineral cost, so fleet-years in mass is "minerals committed
to hulls, integrated" — which scores one General hull and the fleet of Mediums
its minerals would buy **exactly equally, by construction**. Design law #3 is a
claim about precisely that ratio: cost is surface area, value is volume, and the
isoperimetric inequality makes bigger more efficient. **A metric that is
identically indifferent to a ratio cannot express a law about it.** Mass-years
was not scoring consolidation wrong; it was silent on it.

Volume is the law's own value basis, and on the shipped ladder it says what the
law says — measured, not asserted (`examples/volume_ladder`, appendix §A.14):
an equal-cost General fleet encloses **2.47×** a Medium one (Systems), **3.49×**
(Offensive), and a Medium fleet **1.90×** an equal-cost Limited one. All three
are **1.000** under mass.

**Why the whole hull and not the hold.** The interior `(r − τ)³` also works
directionally and scores consolidation higher still (2.63 / 5.19 / 2.06). It is
the wrong reading for a *fleet*: a Limited Offensive hull's interior is 0.0066
against a reserved core of 0.194, so its hold is entirely spoken for and its
cargo is zero. **Scoring a warship by its hold scores it by the one thing a
warship does not have.** The shell is armor, not waste. The decomposition is
exact — `r³ = η · shell_mass + hold` — so volume-years is mass-years' basis plus
the interior, and the interior is the term that grows as `cost^(3/2)`.

Measurable today. `VehicleSnapshot` carries both `dry_mass` and `volume`,
because they answer different questions — conservation and acceleration for the
first, capability for the second. Before either existed, the only harness
computing fleet-years (`examples/founding_tree`) summed `vehicles.len()`, which
is the hull count this section forbids, and nothing in the snapshot could have
told it so.

**Two figures are stale and are not silently re-denominated.** R-O88's ratified
"+26–34% fleet-years" was taken on the **count**; `data/tree_gradient.tsv`'s
Production column and composite geomean (T-50) were taken on the **mass**.
Re-denominating either without re-running the comparison would invalidate the
number while keeping its authority. **R-PROD5** carries the re-measurement.

#### 2.3.5 Technology — capability-years

```text
T_i = ∫₀^T Q_i(t) dt        Q_i(t) = Σ_{h owned by i}  m_h · c(d_h)
```

**Specified by the author (T-131); the full decision and its open parts are
`Hyades_technology_tree.md` §4.** Capability is rated **statically**: every
possible Design plays every other, at equal mineral spend, head-to-head in one
competitive test bed per role — colonizers colonize, miners mine and refine,
pickets intercept less heavily armed targets, offensive fleets fight a pitched
battle starting at a distance (long range) or point blank (short range) — and
the outcomes are fitted to an **Elo** rating. `c(d)` is that rating turned into
a strength and normalized across roles; `m_h` is the hull's dry mass, because
the rating was earned at equal spend.

Capability is *not* fleet mass — that is Production — and the rating is what
separates them: `Q_i` is fleet mass times a mass-weighted mean strength, and
Technology moves the second factor.

**Not measurable today**, for three reasons that are each an `OPEN` item in the
Technology spec: the table has not been computed (R-TECH1); the long-range bed
needs fleets that close (R-TECH12); and no build decision reads the roster, so a
Technology card builds nothing new (R-TECH18). The combat beds' tie (R-TECH14)
was resolved by the damage model at T-132.

The power-mean proposal this section used to carry — three axes aggregated with
an exponent `ρ` (R-TREE4) — was never ratified and is superseded; appendix §D.9
says what it was and why it is replaced.

#### 2.3.6 Politics — own colony-years plus an earned share of others'

```text
Pol_i = ∫₀^T [ C_i(t) + κ · Σ_{j≠i} φ_ij(t) · C_j(t) ] dt
```

*If a Politics player's allies and trading partners are growing, that improves
the Politics player's position.*

**`φ_ij` must be earned, not declared** — this is the objective most obviously
farmable, and the naive form fails immediately: if `φ` keys on "has a pact", a
Politics player signs with everyone and scores the whole table for free.

The resolution comes from a rule that already exists and is not about Politics at
all. **`Hyades_industry.md` §8.1: refined mass traverses real space.** So define
`φ_ij(t)` as **the share of `j`'s exported output that actually reached `i`** —
freight delivered, on hulls, under light-lag. Three properties fall out and none
of them had to be legislated:

- **`Σ_i φ_ij ≤ 1` automatically.** `j` cannot ship more than it produces, so the
  metric is self-limiting without an arbitrary cap.
- **It is rivalrous.** Two Politics players courting the same partner compete for
  the same finite export stream.
- **A blockaded pact scores nothing**, because nothing arrived. Piracy, theft and
  interdiction bite on the Politics objective directly rather than by analogy.

`κ` bounds how much of a partner's success is *yours* and is a placeholder
(**R-TREE5**). The author's note that Politics' objective may need Monte-Carlo
clarification stands: this is a concrete proposal to measure, not a settled
answer.

**Today it is Expansion exactly.** The engine has no inter-player freight
accounting, so `φ_ij ≡ 0` and `Pol_i ≡ E_i` to the last bit —
`examples/tree_gradient` prints the ratio as `1.000000000` and **excludes**
Politics from its composite for that reason, since including it would silently
double Expansion's weight. Instrumenting `φ_ij` is the prerequisite for this tree
having an objective at all, and it is the same accounting T-77's freight-leg
Exchange needs.

### 2.4 Commensurability — the doubling time is the numeraire

**The six objectives are in six different units, and §4 requires tier-1 cards to
be worth "about the same" across trees.** Colony-years cannot be compared to
hull-unit-cubed fleet-years. Something has to make them commensurable, and the author
named it: the **gradient**, *e.g. years to double*.

That is the right answer, and it is worth stating why it works. While a stock is
compounding, `X(t) ≈ X₀·e^{g·t}`, and its doubling time is `t₂ = ln 2 / g` — **in
years, for every tree.** So:

> **Card value is the fractional reduction in the doubling time of its tree's own
> stock.** Dimensionless, comparable across all six trees, and independent of the
> units of the stock it acts on.

Two consequences follow immediately and both are load-bearing:

- **A doubling time only exists while the stock compounds.** Once a stock
  saturates — and colony count now saturates by ~1,500 yr (`examples/horizon_cost`)
  — `g → 0`, `t₂ → ∞`, and the measure stops meaning anything. So the value of a
  card must be read in the **exponential regime**, not at the horizon.
- **Which is the same requirement as "balance at earliest possible play"**
  (§4.4). The author's two rules are not two rules: measuring on a gradient
  *forces* early evaluation, because that is the only window where a gradient is
  defined.

> **"Earliest legal play" is the round-0 barrier, not `t = 0` (T-122).** The
> opening is card-free by protocol (`Hyades_netcode.md` §1), and the first
> barrier fires at `SimConfig::years_to_first_round` — 200 yr by default. A
> harness that plays at `t = 0` charges the card's price to the bootstrap bank,
> which no game can do, and on the asymmetric bed that price alone was the
> largest effect measured for either first card (appendix §D.1). This is a
> clarification of the rule, not a change to it.

**There is a second, cheaper route to commensurability, and it does not replace
this one.** For *tuning* rather than card costing, what is wanted is one number
per configuration rather than one per card, and the ratio to the shipped default
supplies it: divide each tree's stock integral by its value at the default and
take the **geometric mean**. The default scores exactly `1.0` on every tree by
construction, units cancel before the average so no tree's scale sets its weight,
and — the property that makes it worth having — `ln S` is the *arithmetic* mean
of the per-tree log-ratios, so a composite elasticity `∂ln S/∂ln x` is exactly
the mean of the per-tree elasticities and decomposes for free.

That is dimensionless in both directions: knobs are comparable to each other and
trees are comparable to each other, with no regression to fit and no compounding
window to choose. What it does **not** give is card value — a geomean over a
horizon is not a doubling time, and §4's percentile contract is written against
`t₂`. Use the geomean to decide what to investigate; use the doubling time to
cost a card. `examples/tree_gradient` implements the first (**R-TREE9**).

**Estimate `g` by regression on `ln X_i(t)` over the compounding window, not from
two endpoints.** Endpoint estimates are dominated by whichever end is noisier and
they hide saturation instead of revealing it; a fit exposes curvature, which is
the signal that the window has been chosen wrong.

### 2.5 The invariance audit

`AGENTS.md`'s rule — *what could a card do to move this metric without moving the
world?* — applied to all six before any of them is used:

| objective | farmable? | the answer |
|---|---|---|
| Expansion | no | absolute count of a thing that must be founded |
| Warfare | **only if `w_ij` is live** | frozen at setup (§2.3.2) |
| Growth | no, once works exist | works must be bought with minerals |
| Production | **yes, if counted in hulls** | counted in mass (§2.3.4) |
| Technology | **yes, if a hull carries its current role's rating** | its Design's best role (Technology §4.7.3); the full audit is Technology §4.8 |
| Politics | **yes, if `φ` keys on pacts** | `φ` is delivered freight (§2.3.6) |

Four of the six had a live farm in their obvious formulation. That ratio is the
argument for doing this audit as part of defining a metric rather than after
something scores suspiciously well.

---

## 3. The measurement bed

### 3.1 The horizon is 3,000 years, not 8,000 (author's revision)

**Superseded.** The bed was specified at **8,000 years** on the reasoning that
colony count saturates early but the other five stocks plausibly do not, so a
short horizon would bias every comparison toward Expansion. The reasoning stands;
the number does not. **The author's revision: every colonizable world is taken by
~2,500 years, so 8 kyr buys nothing that 3 kyr does not** — and the engine's own
measurements agree from the other side (`AGENTS.md` §2: colony count reaches
97.9% of its 4,000-year total by 1,500 yr and 99.9% by 2,000).

**The bed is 3,000 years.** That is ~500 years of margin past the point
colonization completes, which is where the other five stocks are still
compounding and therefore where a doubling-time regression has something to fit.

**This is a 5.8x reduction in the cost of the entire card program**, and the
program was the binding constraint on the schedule rather than the other way
round. What follows about cost is now a smaller problem, not a different one:
4,000 yr costs ~400 s post-T-68 (`examples/horizon_cost`, seed 1, 3 seats), and
degradation is superlinear in duration, so 3 kyr is well under half that.

**§3.2 is still the first measurement and it now costs a fifth of what it did.**
Per-metric saturation decides which trees need even 3,000 years; nothing here
assumes they all do.

> **The general lesson, and it is §2's in a new place: shrink the scenario before
> the horizon, and check what the horizon was bought for.** The 8-kyr figure was
> reasoning about *stocks that compound*, applied by extending the clock — when
> the thing that actually sets the floor is the point colonization completes,
> which is a property of the galaxy and the expansion loop, not of the trees.

A single card's value distribution needs enough samples for a stable **92nd
percentile** — realistically dozens, not a handful. Six trees × the card set ×
tiers × timings × that sample count puts the full program in the range of
**years of single-machine compute**. It is not a scheduling problem to be
absorbed; it is a blocker.

**So T-66 (throughput) is a prerequisite for this program, not a parallel
nicety** — and it now has a second, larger reason to happen than the T-24 floor.
Three things soften the cost and none of them removes it:

- **Common random numbers**, already the project's practice: the same galaxies
  for every card, compared card-by-card within seed. This is free and it is worth
  more here than anywhere else, because the quantity being estimated is a *tail*.
- **Screen on a truncated horizon, ratify on the objective** (`AGENTS.md` §2),
  with the screen **re-calibrated** — the ρ figures in that file predate three
  landings and must not be assumed to carry.
- **Measure where each stock actually saturates first** (§3.2). If fleet-years
  saturates at 2,000 yr, even the 3-kyr bed is longer than that tree needs.

### 3.2 Per-metric saturation is the first measurement, and it is cheap

Before any card is measured: **one 3-kyr run per seed, instrumented for all six
stocks, plotting each against time.** That single run answers, for each tree:

- where its stock leaves the exponential regime (which sets the window §2.4's
  regression is fitted over);
- where it saturates (which sets the horizon that tree actually needs);
- and whether it saturates at all inside 3 kyr — a tree whose stock is still
  in its exponential regime at the horizon needs the regression fitted, not the
  horizon extended (§3.1).

This is a handful of runs to potentially cut the whole program's horizon for
four or five of the six trees. It is the highest-leverage measurement available
and it should be done first (**T-78**).

### 3.3 Instrumentation

All six stocks are **per player, sampled on a fixed cadence**, so the integrals
and the log-regressions are computed from one time series per seat per tree.
Sampling on a fixed grid rather than on events is deliberate: event-driven
sampling would weight the series by activity, which is exactly what the metric is
trying to measure.

Three of the six are measurable today (`C`, `F`, and the freight flows `φ` needs);
`V` waits on works (T-73/T-74) and `Q` on the capability definition (R-TREE4, superseded by T-131).

**Updated: `V` has landed and `φ` has not.** Works exist since T-73/T-75, so
Growth is measured directly rather than through R-TREE3's infrastructure proxy.
`F` needs `VehicleSnapshot::dry_mass`, added for §2.3.4. What is *not* available
is the one this section claimed was — **inter-player delivered freight is not
accounted anywhere**, so `φ_ij` cannot be read and Politics has no objective
distinct from Expansion (§2.3.6). So the count today is **three measurable**
(`E`, `G`, `P`), one algebraically dead on the standard bed (`W`, R-TREE8), one
blocked on freight accounting (`Pol`), and one specified and not built (`Q`, T-131).

---

## 4. Card value

### 4.1 Value is a distribution, and the design does not target its mean

A card's value depends on the galaxy, the opponents, the board state, and above
all *when* it is played. It is a random variable, and:

> **Card value = the fractional reduction in the doubling time of its tree's
> stock, for the player who played it, against a counterfactual run in which it
> was not played** — same seed, same everything else (CRN).

### 4.2 The percentile contract

**Design to the 92nd percentile.** The median and the 98th are secondary reads.

The reasoning, stated because it is a real design position rather than a
convention: a card is chosen by a player who thinks the moment is right, so the
realized distribution is not the unconditional one — it is *conditioned on
someone choosing to play it*. Balancing on the mean balances a card as though it
were played at random, which no card ever is. P92 asks *"how good is this when it
is working?"*, which is the case that decides whether a card warps the game. P98
is the blow-out check; the median is the floor check.

**Decided — the magnitude (author, T-125): every card moves its own tree's
metric by 1.5x to 2.0x at P92 on the standard twelve-seat bed.** Read as a
ratio, card against the same seat passing, one sample per card seat, P92 over
seats with its interval bootstrapped over galaxies (`examples/card_table`).
*"2.8% growth rate is insufficient. Every card must have a significant effect
on gameplay."* Two readings the ratio needs, both the author's:

| tree | metric the ratio is taken on |
|---|---|
| Growth | work-years, `∫ infra dt` (R-TREE3's interim) |
| Warfare | `S_i = ∫ C_i / mean_{j≠i} C_j dt` — the seat's colonies over the rival mean, because `W_i` is a difference and has no ratio |

This supersedes the doubling-time reading above for the purpose of setting a
card's magnitude; §4.1's definition stays the analytic one. Where each card
stands is `Hyades_warfare_tree.md` §8.17.6 and appendix §D.4.

### 4.3 Tier equality, and the dispersion constraint

Two requirements, and they are not the same requirement:

1. **Tier-1 cards have similar P92 to each other**, across all six trees — made
   possible by §2.4's common numeraire.
2. **Tier-1 cards have lower dispersion than any other tier.** Higher tiers may
   and should swing more.

**Use a robust dispersion measure, not the variance** (**R-TREE6**). The value
distribution is skewed by construction — that is why P92 rather than the mean —
and variance on a skewed distribution is dominated by the same tail the design is
already reading separately. **Median absolute deviation** is the robust analogue
and is what "median variance" should be operationalised as; the P92−median gap is
a second, directional read of the same thing.

Both requirements are evaluated **at earliest legal play** (§4.4). Dispersion is
expected to be an increasing function of how late a card is played — the board
has more state to interact with — so a dispersion bound stated without a timing
is not a bound at all.

### 4.4 Balance at earliest legal play

**The measurement point is the earliest turn on which a card can legally be
played.** Three reasons, and the third is the one that makes it non-negotiable:

- It is the moment the card's effect has the longest time to compound, so it is
  where a mispriced card does the most damage.
- It is the least state-dependent moment available, which is what makes the
  tier-1 dispersion bound achievable at all.
- **It is the only moment where the gradient exists** (§2.4). Play a card late
  enough and its tree's stock has saturated, `g → 0`, and the measure is
  undefined. Balancing at earliest play is not a simplifying choice; it is forced
  by the numeraire.

**Timing swing is explicitly not a balance problem.** A card played at the right
or wrong moment should swing hard — that is the meso layer the design is built
on. What is being controlled is the value of the *correct* play, not the spread
between a good play and a bad one.

### 4.6 `RATIFIED` — what a card's tier is paid in (the author's ruling)

> *"Tier 1 and 2 must be CMY minerals only. Tier 3 has to be super dominated,
> if not required. Every win condition is conditioned on apex minerals."* And:
> *"When I say 'card costs supers' I mean whatever its Design and Doctrine
> changes should change to production orders. These are interchangeable."*

- **Tiers 1 and 2 cost basics only**, and their writes leave every Design paid
  in basics.
- **A tier-3 card's cost in supers is its Design writes.** It writes a Design
  bill (`CardEffect::WriteDesignBill`, `sim::DesignBill`): the share of a
  Design's hull price paid in Red, Green, Blue and apex, the rest in basics. The
  card is not debited a stock of supers when played; every yard that builds the
  Design pays in them from then on (galaxy §4.5). Super-dominated means the
  refined shares outweigh the basic one.
- **Every win condition is conditioned on apex.** No win condition exists in
  the engine yet; when one does, its Design or its condition is paid in apex
  (`Material::Apex`, made from Red, Green and Blue in equal parts).

Consequence for measurement: a card-free game synthesizes and trades no
refined material, so every card-free bed is unchanged by this layer, and a
tier-3 card's measured value includes the supply problem its bill creates.

### 4.5 What this method cannot do

Stated so it is not discovered as a surprise:

- **A tail quantile is expensive.** P92 has far higher sampling variance than a
  mean at the same sample count. Every tier-1 equality claim needs an error bar,
  and `AGENTS.md` §2's rule — *anything inside 2 SE of zero is not a finding* —
  applies to differences between cards exactly as it does to knobs.
- **Counterfactual value is not additive.** Two cards each worth +5% at P92 are
  not worth +10% together; the project has already measured this once, where
  `growth_rate` and mining-pair recycling combined to +2.53 rather than +3.50
  because they competed for headroom that was not economic. Combo cards
  (design law #7) are precisely where this bites, and they must be measured
  *jointly*, never summed.
- **It says nothing about whether a card is interesting.** It is a power
  measurement. Legibility (design law #9), flavour, and whether a card places a
  behavior-rich object on the board are design judgments this method does not
  make.

---

## 5. R-code register

| Code | Question | Where |
|---|---|---|
| **[R-TREE1](https://github.com/dwindlehop-pixel/hyades-4x/issues/260)** | The end-of-game chronicle: generated from real events, in the empire's register, with the euphemism derived from the act. Scope and surface. | §1.2 |
| **[R-TREE2](https://github.com/dwindlehop-pixel/hyades-4x/issues/261)** | `λ_w`, Warfare's neighbor length scale — and whether centroid distance at setup is the right proximity measure. | §2.3.2 |
| **[R-TREE3](https://github.com/dwindlehop-pixel/hyades-4x/issues/262)** | Growth's interim stock until works exist. Infrastructure in kilotons is proposed; confirm or replace when T-73/T-74 land. | §2.3.3 |
| ~~**R-TREE4**~~ | ~~Capability: the axis set, the reference scales `q_ref,a`, the weights `s_a`, and above all `ρ`.~~ **Superseded (T-131)** by the author's static per-role rating; the open parts moved to R-TECH5–R-TECH18 in the Technology spec. | §2.3.5 |
| **[R-TREE5](https://github.com/dwindlehop-pixel/hyades-4x/issues/263)** | Politics' coupling `κ`, and whether delivered freight is the whole of `φ_ij` or only its economic half (shared intelligence is the other candidate). | §2.3.6 |
| **[R-TREE6](https://github.com/dwindlehop-pixel/hyades-4x/issues/264)** | Dispersion measure for the tier-1 constraint. MAD proposed over variance; and the numeric bound for "similar P92". | §4.3 |
| **[R-TREE7](https://github.com/dwindlehop-pixel/hyades-4x/issues/265)** | Whether all six trees need the full horizon, or only those whose stock has not saturated. Answered by T-78. The horizon itself is settled at **3,000 yr** (§3.1). | §3.2 |
| **[R-TREE8](https://github.com/dwindlehop-pixel/hyades-4x/issues/266)** | **Warfare needs an asymmetric bed.** Its seat sum is an *algebraic* zero at 3 seats (equilateral homeworlds ⇒ doubly stochastic `w_ij`), and a noise-dominated contrast at 6 and 12. Specify the perturbed-seat experiment: which seat, how the others are held, and how the result is paired across seeds. | §2.3.2 |
| **[R-TREE10](https://github.com/dwindlehop-pixel/hyades-4x/issues/268)** | **Re-measure the composite on volume.** `data/tree_gradient.tsv` (T-50, 32 knobs, 4 seeds) was taken with Production in **mass**; §2.3.4 now reads volume. Spot-checked on the three hull-ladder knobs at seed 1 / 600 yr, the Production elasticity moves by 0.1–0.6 and no sign changes (appendix §A.14), but one seed with no error bar is a sanity check and not a result. The full bed wants re-running before anything cites that column again. | §2.3.4 |
| **[R-TREE9](https://github.com/dwindlehop-pixel/hyades-4x/issues/267)** | **The composite objective.** `examples/tree_gradient` scores the geomean of the ratio-to-default of the measurable trees, which makes `∂ln S/∂ln x` the plain mean of the per-tree elasticities and everything dimensionless. Two things are unratified: the equal weighting across trees, and whether a geomean is the right aggregator once Warfare and Technology join (a tree that can go negative has no log). | §2.4 |
| **[R-TREE11](https://github.com/dwindlehop-pixel/hyades-4x/issues/269)** | **The write-capability partition** (card contract §10). Whether "population-lethal" is a *sign* test on the write's argument or a declared per-card flag, and whether the partition is exclusive (only Warfare) or a floor (Warfare must carry some, others may not). | card contract §10.4 |
| **[R-TREE13](https://github.com/dwindlehop-pixel/hyades-4x/issues/271)** | **The voice table needs state `Snapshot` does not carry** — each seat's played cards and the relation between seats (§1.4b). | §1.4b |
| R-CARD0 ([#467](https://github.com/dwindlehop-pixel/hyades-4x/issues/467)) *(defined in `Hyades_provisional_cards.md`)* | **The card cost model.** Actions, upfront and per-use price; Design changes mostly per use, reactive cards mostly upfront; how a tier-3 card with no Design write pays its supers (§4.6). | §4.6 |
| R-PS14 ([#424](https://github.com/dwindlehop-pixel/hyades-4x/issues/424)) *(defined in `Hyades_presentation.md`)* | **What the standing indicator reads per tree.** Answered in part by §2.3: Expansion `E_i` and Production `F_i` are built; Growth `V_i` is interim (R-TREE3); Technology `Q_i` is not measurable (R-TECH1, R-TECH12, R-TECH18); Politics equals Expansion until `φ_ij` is instrumented. Open: how Warfare's possibly negative `W_i` enters a log-based score (the same gap as R-TREE9), and what the score reads for Technology and Politics until built. | §2.3 |
| **[R-TREE12](https://github.com/dwindlehop-pixel/hyades-4x/issues/270)** | **Warfare card value has no doubling time of its own.** Decided here: cost a Warfare card as the fractional *increase* it causes in the **target's** doubling time, on the target's own tree stock, against a CRN counterfactual. Open: whether the target is the single highest-`w_ij` neighbor or the `w`-weighted mean over all of them, and how that composes with §4.2's P92 when the target set is itself a random variable. | §5.4 |

---

## References

- Herbert, F. (1965). *Dune.* — the winning game's shape: a jihad the winner
  experiences as deliverance.
- Asimov, I. (1952). *Foundation and Empire.* — The Mule: empire forged from the
  ruins of a fall, by someone the galaxy loves.
- Forster, E. M. (1939). *What I Believe.* — "Only Love the Beloved Republic
  deserves that", which `Hyades_galaxy_and_autopilot.md` §7 takes Warfare's
  win-state from, and which §1.5 here re-reads as the empire's own claim.
- Arrowhead Game Studios (2015, 2024). *Helldivers*, *Helldivers 2.* — the
  never-winking satirical register §1.4 rule 1 is taken from.
