# Hyades — Provisional Cards and Trees (Rev 1)

**Every card in this document is Provisional: an open decision, subject to the
author's ratification under its own R-code.** That covers the 18 tier-0 cards
the engine carries today (§2) and the drafted trees for all six trees
(§4–§9). Nothing here is ratified except where a line quotes a ruling made
elsewhere, and every magnitude is a placeholder.

The author's request this document answers:

> *"Let's mark all existing cards as Provisional, subject to ratification and
> give them their own R code. Let's draft Provisional cards and tech trees for
> all 6 trees. Costs should be weighted towards pay-per-use in the case of
> Design changes, but upfront costs are desirable, especially for reactive
> cards."*

**How a card is ratified.** The author closes its R-code issue with the ruling,
the card's row here is marked `RATIFIED`, and, for an engine card, its
`cards::Status` becomes `Ratified`. A card ratified with changes carries the
changes in its row. A drafted card has a reserved R-code and no issue yet; its
issue is opened once the draft has been reviewed.

**Rules this document is bound by** (ratified elsewhere, not reopened here):
three actions a round with no voluntary pass, card costs of 1, 2, 3 or a
variable number of actions fixed at lock, and a reach costing base + 1 per node
(`Hyades_presentation.md` §5 WP5, R-PS23–R-PS25; cmd §5); tier-0 cards need no
reach (std §1); the slant triad (std §2); tiers 1 and 2 paid in basics, tier 3
super-dominated through its Design bills, every win condition conditioned on
apex (trees §4.6); only Warfare may carry a write that can lower a player's
population (card contract §10); no retroactive refits (design law #12); mass is
conserved (design law #11); the tree table, groups and Identities (cmd §4, §6);
the saga names (galaxy §7).

---

## 1. `OPEN` — the cost model ([R-CARD0](https://github.com/dwindlehop-pixel/hyades-4x/issues/467))

**R-CARD0** is the cost model as a whole. The cards in §4–§9 are priced to it,
so ratifying it first lets each card's ratification be about the card.

### 1.1 Three parts to every price

| symbol | name | unit | paid |
|---|---|---|---|
| `a` | action cost | actions (1, 2, 3, or `X`) | at lock, fixed then (R-PS25); +1 the first time a node is reached |
| `U` | upfront price | kt of basics at tiers 0–2 | debited from the bank at the card's step |
| `P` | per-use price | kt per use, with a bill (basics, supers, apex) | each time the card's write is used: each hull built on its Design, each works purchase under it, each strike it fires |
| `u` | the upfront unit | kt of basics | a placeholder scale for `U`, set by the mineral cost curve (R-7/R-9) |

A card's expected cost over a game is `U + n · P`, with `n` the number of uses,
which the player does not know at lock.

### 1.2 Design changes are priced per use

**Recommendation: a card whose write is a Design change takes at least
two-thirds of its expected cost at P92 as `P`, and at most one-third as `U`.**
The two-thirds is a placeholder.

Motivation:

- **A Design's value is proportional to its use.** Design is permanent and
  reaches only hulls built after the play (design law #12), so its value is the
  number of hulls built on it times what each is worth. A per-hull price makes
  the cost track the value, so the same card is neither a bargain for the empire
  that builds a thousand nor a loss for the one that builds ten.
- **It keeps Design early-is-better without making it first-is-best.** Design
  is strictly earlier-is-better (std §5). A large upfront price would let
  whoever banks first take it; a per-use price lets a poor empire adopt a
  Design it can use and pay for it as it builds.
- **The price is the tell.** A bill paid by every yard shows as a mineral
  drawdown in the colors the bill names (std §6.5), so a rival reads the
  adoption from the fleet and the bank at light speed rather than from the
  card, which no rival sees.
- **It is what tier 3 already is.** A tier-3 card's super cost *is* its Design
  bill, paid by every yard that builds the Design (trees §4.6). This rule
  extends the same shape down to tiers 0–2, with the bill in basics.

### 1.3 Reactive cards are priced upfront

**Recommendation: a reactive card takes at least two-thirds of its expected cost
as `U`.** A card is **reactive** when its value is conditional on something a
rival has already done or is doing: an answer in the sense of card contract §11
(PR 377, open), or a card that punishes a position the rival left open. The
Reactive Identity trees (Expansion, Technology, Politics) carry most of them at
depth (cmd §4), but the rule follows the card, not the tree.

Motivation:

- **A per-use answer is insurance with no premium.** If a reactive card cost
  only when it fired, a player could hold every answer against every threat and
  pay only for the threats that came. Guessing wrong about what a rival will do
  would cost nothing, and the yomi layer would carry nothing.
- **Upfront makes an answer a bet.** The player pays at lock for a threat it
  believes is coming. If the threat never comes, the price is lost. That loss
  is what makes reading the rival worth doing.
- **The price is known at lock.** R-PS25 fixes action costs at lock; an
  upfront mineral price is fixed the same way, so a player locking an answer
  knows what it gives up.

### 1.4 A reactive Design card is priced half upfront, half per use

**Recommendation: when both rules apply, the card takes half its expected cost
as `U` and half as `P`** (placeholder split). Per use alone would make it free
insurance (§1.3); upfront alone would charge an answer that reaches only new
hulls as if it reached the whole fleet (§1.2). R-CARD63, R-CARD68, R-CARD70 and
R-CARD71 are priced this way, and so are the three Reactive win-objects.

### 1.5 Everything else is priced upfront, except where mass is spent

**Recommendation: a proactive Doctrine, Works, Knowledge or board-object card is
priced upfront.** Its `P` is zero except where the effect itself spends mass
each time it fires (ordnance, a terraforming step, a transfer). That `P` is
conservation (design law #11), not pricing, and it is stated on the card so it
is visible at lock.

### 1.6 The three-action guarantee is carried by each tree's Inscrutable slot

R-PS24 requires that in every reachable state, legal and affordable cards
totaling exactly three actions are available. **Recommendation: each tree's
Inscrutable tier-0 card is a stacking Design card with `a = 1`, `U = 0` and a
per-use price.** Each play adds one step of the same Design change, and each
step raises the per-use price of every hull built after it.

- It is always legal (tier 0 needs no reach, std §1) and always affordable
  (`U = 0`), so three plays of it always fill a round.
- It is never a pass in disguise: every play changes every hull built after it.
- It matches std §2's observation that the Inscrutable slant sits most
  naturally on Design, where concealment is spatial.
- The rising per-use price bounds the stack: the tenth step makes every hull
  dearer by the sum of ten steps.

Politics carries no hulls, so its guarantee is the tier-0 market verb **Offer**
(politics §4.2), which commits stock at a reserve price and debits nothing
until it clears (§9).

Four trees' Inscrutable slots are not stacking Design cards today. §2 lists the
existing card under its own R-code, and the tree's section lists the
recommended replacement under a new code, so the author can ratify either.

### 1.7 Tiers by depth

| depth | tier | paid in (trees §4.6) |
|---|---|---|
| mouth | 0 | basics |
| 1 | 1 | basics |
| 2–3 | 2 | basics |
| 4 and deeper | 3 | super-dominated Design bills |
| the win-object leaf | 3 | apex, per use |

Which super dominates which tree is R-TECH25 and is not chosen here; a tier-3
bill below says "super-dominated" and leaves the color open.

**Open inside R-CARD0: a tier-3 card with no Design write has no bill to carry
its supers.** Six drafted cards are such cards (R-CARD29, R-CARD41, R-CARD65,
R-CARD76, R-CARD88, R-CARD89). The draft prices their `U` in supers, written
`3u, supers` below. The alternative is to attach a Design write to each, so
that the supers are paid per use; for the two reactive ones (R-CARD29,
R-CARD89) that would move the cost away from upfront, against §1.3.

---

## 2. The 18 tier-0 cards the engine carries, each Provisional

`TIER0[i]` is **R-CARD`i+1`**. The engine records the status on each card
(`cards::Status`), and `every_card_is_provisional_under_its_own_r_code` asserts
that every card is Provisional and that no two share a code.

| R-code | `TIER0` | tree | slant | writes |
|---|---|---|---|---|
| [R-CARD1](https://github.com/dwindlehop-pixel/hyades-4x/issues/468) | 0 | Politics | Inscrutable | publish own scan data |
| [R-CARD2](https://github.com/dwindlehop-pixel/hyades-4x/issues/469) | 1 | Politics | Balanced | publish a named empire's scan data |
| [R-CARD3](https://github.com/dwindlehop-pixel/hyades-4x/issues/470) | 2 | Politics | Less guarded | publish a named empire's scan data |
| [R-CARD4](https://github.com/dwindlehop-pixel/hyades-4x/issues/471) | 3 | Growth | Inscrutable | `growth_rate` ×1.6 |
| [R-CARD5](https://github.com/dwindlehop-pixel/hyades-4x/issues/472) | 4 | Growth | Balanced | `growth_rate` ×1.35 |
| [R-CARD6](https://github.com/dwindlehop-pixel/hyades-4x/issues/473) | 5 | Growth | Less guarded | biosphere regrowth ×1.5 |
| [R-CARD7](https://github.com/dwindlehop-pixel/hyades-4x/issues/474) | 6 | Expansion | Inscrutable | survey vehicles +2 |
| [R-CARD8](https://github.com/dwindlehop-pixel/hyades-4x/issues/475) | 7 | Expansion | Balanced | survey vehicles +4 |
| [R-CARD9](https://github.com/dwindlehop-pixel/hyades-4x/issues/476) | 8 | Expansion | Less guarded | survey vehicles +8 |
| [R-CARD10](https://github.com/dwindlehop-pixel/hyades-4x/issues/477) | 9 | Production | Inscrutable | `reinvest_bias` 0.5 |
| [R-CARD11](https://github.com/dwindlehop-pixel/hyades-4x/issues/478) | 10 | Production | Balanced | `reinvest_bias` 0.9 |
| [R-CARD12](https://github.com/dwindlehop-pixel/hyades-4x/issues/479) | 11 | Production | Less guarded | `reinvest_bias` 0.97 |
| [R-CARD13](https://github.com/dwindlehop-pixel/hyades-4x/issues/480) | 12 | Technology | Inscrutable | unlock Medium Systems (Delta) |
| [R-CARD14](https://github.com/dwindlehop-pixel/hyades-4x/issues/481) | 13 | Technology | Balanced | the basic deep-space missile: unlock Limited Offensive (Butte), post missile sentries (technology §9) |
| [R-CARD15](https://github.com/dwindlehop-pixel/hyades-4x/issues/482) | 14 | Technology | Less guarded | unlock General Contact (Scarp) |
| [R-CARD16](https://github.com/dwindlehop-pixel/hyades-4x/issues/483) | 15 | Warfare | Inscrutable | the armed frontier: unlock the Contact family, arm survey and the colonizer ladder, blockade (warfare §8) |
| [R-CARD17](https://github.com/dwindlehop-pixel/hyades-4x/issues/484) | 16 | Warfare | Balanced | no effect built |
| [R-CARD18](https://github.com/dwindlehop-pixel/hyades-4x/issues/485) | 17 | Warfare | Less guarded | no effect built |

**What would settle each:** the author's ruling on the card as it stands, or
on the replacement the tree's section recommends for that slot. Two slots have
a reason on record to replace them, stated so the ruling can use it:

- **R-CARD2 and R-CARD3 sit at tier 0, and politics §4.3 ratifies publishing
  someone else's data as tier 2.** §9 moves them to tier 2 and recommends Offer
  and Bid for the two slots.
- **R-CARD17 and R-CARD18 have no effect**, so §5 recommends effects for them.

---

## 3. How to read a tree

Each tree below is drawn as its nodes, then listed as its cards. Node names
from galaxy §7's sagas are the author's; every other name is a **working
title**, in plain words, to be replaced by the author's name and flavor text
(trees §1.4 governs those, and none is written here).

Card table columns:

| column | meaning |
|---|---|
| R-code | reserved; the issue is opened after review |
| node | where the card sits, with its depth |
| card | working title |
| writes | the layer — **D** Design, **O** Doctrine, **W** Works, **K** knowledge, **X** an Exchange act, **B** a placed board object — and the change |
| `a` | base actions |
| `U` | upfront, in `u` |
| `P` | per use |
| P/R | proactive, or reactive with what it answers |
| engine | **built**, or the write or system the card needs first |

A front-loaded tree (Warfare, Growth, Expansion) forks a shallow cash-out
branch from a deep investment branch at depth 1. A back-loaded tree
(Technology, Politics, Production) runs a trunk and forks at depth 3 into two
late games (cmd §4). Each tree's objective and metric are trees §2.3's.

---

## 4. Expansion — The Far Shore

Kinetic · front-loaded · Reactive. Metric: colony-years. Win-objective: control
too much of the galaxy (*Beacon Lattice*, placeholder object).

```
The Long Voyage (mouth)
└── Landfall (1)
    ├── Land Rush (2) ─────────── shallow cash-out
    └── Holdfast (2)
        └── A Thousand Shores (3)
            └── The Far Range (4)
                └── Beacon Lattice (5, win-object)
```

| R-code | node | card | writes | `a` | `U` | `P` | P/R | engine |
|---|---|---|---|---|---|---|---|---|
| R-CARD19 | The Long Voyage (0) | Long-legged scouts — *recommended for R-CARD7's slot* | D: the scout Design's drive mass +1 step per play | 1 | 0 | each scout pays its added drive mass, basics | P | drive factor write (technology §8) |
| R-CARD20 | Landfall (1) | Claim ahead | O: every center saving for a world claims it before survey closes | 1 | 1 | — | P | claim branch (built for the armed frontier) |
| R-CARD21 | Landfall (1) | Settle the near side | O: colonization rank weights distance to own holdings | 1 | 1 | — | R: interception from a rival's far-side station (warfare §8.9.5) | rank weight |
| R-CARD22 | Land Rush (2) | Colonizer surge | O: founding bias up for three rounds, then back | 2 | 2 | — | P | expiring Doctrine write |
| R-CARD23 | Land Rush (2) | Light colonizer | D: a Medium colonizer with half the hold, faster and cheaper | 1 | 0 | its bill, basics | P | Design resolver (R-TECH18) |
| R-CARD24 | Holdfast (2) | Reroute on warning | O: a colony ship that sees a picket on its bearing before turnover retargets | 1 | 2 | — | R: the armed frontier's interception (R-CARD16) | turnover gate (built) |
| R-CARD25 | Holdfast (2) | Dispersed launch | O: colonizer builds spread across every center, not the busiest ports | 1 | 2 | — | R: the armed frontier's port blockade (R-CARD16) | build-site rule |
| R-CARD26 | A Thousand Shores (3) | Sector survey | K: target a set of hexes; scouts are sent to every world in it | 2 | 2 | — | P | hex-set target (R-C1) |
| R-CARD27 | A Thousand Shores (3) | Crowd the border | O: rank bonus for worlds near a rival's holdings it has not picketed; grows each round unanswered | 1 | 2 | — | R: a rival's unguarded frontier; a timing attack (card contract §11) | escalating write (card contract §11.4) |
| R-CARD28 | The Far Range (4) | Long-haul colonizer | D: a General Systems colonizer for long hops | 2 | 0 | its bill, super-dominated | P | Design resolver |
| R-CARD29 | The Far Range (4) | Beacon | B: a beacon at a held world; contested claims in its hex resolve toward the holder | 1 | 3u, supers | — | R: a rival contesting held ground | contest resolution (R-AC8) |
| R-CARD30 | Beacon Lattice (5) | Beacon Lattice | B + win condition: beacons at held worlds; wins when they span more than a share of the admitted worlds for `k` rounds | 3 | 3 | each beacon, apex | R (holding) | win conditions |

---

## 5. Warfare — The Hard Mercy

Kinetic · front-loaded · Proactive. Metric: `S_i`. Win-objective: destroy the
enemy in a decisive fleet battle (*War Sun*). The only tree that may lower a
player's population (card contract §10).

```
Those Who Stand (mouth)
└── The Long Ride (1)
    ├── Raiders (2) ─────────── shallow cash-out
    └── The Range Wars (2)
        └── Blockade (3)
            └── Bombard (4)
                └── War Sun (5, win-object)
```

| R-code | node | card | writes | `a` | `U` | `P` | P/R | engine |
|---|---|---|---|---|---|---|---|---|
| R-CARD31 | Those Who Stand (0) | Name the enemy — *recommended for R-CARD17's slot* | O: stance toward a named empire set hostile; its unobserved fleets are assumed armed | 1 | 1 | — | P | `Conduct::engage` (built) |
| R-CARD32 | Those Who Stand (0) | Mobilize — *recommended for R-CARD18's slot* | O: build mix toward Offensive hulls, against a named empire | 1 | 2 | — | P | build-mix write |
| R-CARD33 | The Long Ride (1) | Line Design | D: a Medium Offensive beam Design | 1 | 0 | its bill, basics | P | Design resolver |
| R-CARD34 | The Long Ride (1) | Throttle down | O: warfleets fly below peak, so observed acceleration understates the maximum (design law #10) | 1 | 1 | — | P | throttle fraction (T-09) |
| R-CARD35 | Raiders (2) | Raider Design | D: a Limited Offensive Design for harassment (design law #8) | 1 | 0 | its bill, basics | P | Design resolver |
| R-CARD36 | Raiders (2) | Strike the resting | O: raiders engage only hulls believed slower than a threshold (laden freight, refits) | 1 | 2 | — | P; a timing attack on freight | belief predicate (built) |
| R-CARD37 | Raiders (2) | Interdict | O: raiders seize a named empire's goods in transit | 2 | 2 | — | R: a Politics corner (warfare §6.3) | freight seizure, mass-conserving |
| R-CARD38 | The Range Wars (2) | Advance | B: a standing force committed to a hex a named empire holds | 2 | 2 | — | P | hex target, force placement |
| R-CARD39 | Blockade (3) | Blockade | B: freight legs through a target hex are struck while the force holds it | 2 | 2 | — | P; a timing attack | hex target |
| R-CARD40 | Bombard (4) | Heavy line | D: a General Offensive Design | 2 | 0 | its bill, super-dominated | P | Design resolver |
| R-CARD41 | Bombard (4) | Bombard | O: a force at a held world lowers its habitability; population-lethal | 2 | 3u, supers | each strike, its ordnance mass | P | habitability write; card contract §10 |
| R-CARD42 | War Sun (5) | War Sun | D + win condition: the capital-killer; wins on destroying a rival's main fleet | 3 | 3 | its bill, apex | P | win conditions |

---

## 6. Growth — The Greening

Latent · front-loaded · Proactive. Metric: work-years. Win-objective: the most
productive planets at unmatched pace (*cumulative Bloom*). Growth may not lower
a player's population (card contract §10), so its attacks accrue on its own
work-years.

```
First Furrow (mouth)
└── The Flourishing (1)
    ├── Boom (2) ───────────── shallow cash-out
    └── Terraform (2)
        └── Autarky (3)
            └── The Myriad (4)
                └── Bloom (5, win-object)
```

| R-code | node | card | writes | `a` | `U` | `P` | P/R | engine |
|---|---|---|---|---|---|---|---|---|
| R-CARD43 | First Furrow (0) | Efficient settlements — *recommended for R-CARD4's slot* | W: the Extraction knee ×0.9 per play | 1 | 0 | each works purchase pays the step's share in basics | P | `WorksWrite::Half` (built) |
| R-CARD44 | The Flourishing (1) | Growth rate | O: `growth_rate` ×1.6 — R-CARD4's write, moved here if R-CARD43 takes its slot | 1 | 1 | — | P | built |
| R-CARD45 | The Flourishing (1) | Seeded colonies | O: colonizers carry more settlers and fewer minerals | 1 | 1 | — | P | hold mix (R-O74) |
| R-CARD46 | Boom (2) | Baby boom | O: `growth_rate` ×2 for three rounds, then back | 2 | 2 | — | P | expiring Doctrine write |
| R-CARD47 | Boom (2) | Harvest the wild | O: growth draws biosphere faster; the ecology regrows slower after | 1 | 1 | — | P | biomass draw rate |
| R-CARD48 | Terraform (2) | Terraform | O: target a held world; raise its habitability one step | 2 | 2 | each step, its mass | P | habitability write |
| R-CARD49 | Terraform (2) | Rewild | O: a world whose biosphere was drawn down or struck regrows toward `bio_max` faster | 1 | 2 | — | R: a Warfare strike on biosphere (design law #11) | regrowth write |
| R-CARD50 | Autarky (3) | Autarky | O: centers demand less of what they cannot mine | 1 | 2 | — | R: a Politics corner (politics §4.5) | `doctrine_demand` write |
| R-CARD51 | Autarky (3) | Outgrow | O: work-years gain where own worlds border a named rival's under-developed worlds; grows each round unanswered | 1 | 2 | — | R: a rival's thin frontier; a timing attack | escalating write |
| R-CARD52 | The Myriad (4) | Climate engine | D: a terraforming Design that lifts `bio_max` at held worlds | 2 | 0 | each lift, super-dominated | P | `bio_max` write |
| R-CARD53 | The Myriad (4) | Dense worlds | W: the Fabrication knee ×0.7 | 1 | 0 | each works purchase, super-dominated share | P | built |
| R-CARD54 | Bloom (5) | Bloom | win condition: wins when work-years exceed every rival's by a factor for `k` rounds | 3 | 3 | each Bloom world, apex | P | win conditions |

---

## 7. Production — The Hearth

Potential · back-loaded · Proactive. Metric: fleet-years in volume.
Win-objective: build something no rival can afford (*Orbital / Ringworld*).
Production buys fast berths; Expansion buys many slow ones (production §0).

```
The First Hearth (mouth)
└── The Great Works (1)
    └── Supply (2)
        └── Cornucopia (3)
            ├── Mass (4) ──────── late game: numbers
            │   └── Ringworld (5, win-object)
            └── Capitals (4) ──── late game: concentration
                └── Ringworld (5, win-object)
```

| R-code | node | card | writes | `a` | `U` | `P` | P/R | engine |
|---|---|---|---|---|---|---|---|---|
| R-CARD55 | The First Hearth (0) | Shop practice — *recommended for R-CARD10's slot* | W: the Fabrication cap ×1.1 per play | 1 | 0 | each works purchase pays the step's share in basics | P | `WorksWrite::Cap` (built) |
| R-CARD56 | The Great Works (1) | Fast berths | W: the Fabrication cap ×1.5 | 1 | 1 | — | P | built |
| R-CARD57 | The Great Works (1) | Miniaturization | W: `eta_works` ×1.25 | 1 | 2 | — | P | built |
| R-CARD58 | The Great Works (1) | Refine slag | W: slag is refinable back to basics (T-185) | 1 | 1 | — | P | slag refining |
| R-CARD59 | Supply (2) | Own forges | O: yards send supply runs to this empire's forges for supers | 1 | 1 | — | P | `SuperSupply { own }` (built, no card writes it) |
| R-CARD60 | Supply (2) | Substitution | O: a yard short of one color builds a variant billed in the colors it holds | 1 | 2 | — | R: a Politics corner (politics §4.5) | bill variant |
| R-CARD61 | Cornucopia (3) | Buy from rival forges | O: yards buy supers from rival forges | 1 | 2 | — | P | `SuperSupply { rival }` (built) |
| R-CARD62 | Cornucopia (3) | Seize the rock | O: at rocks a named empire also mines, this empire's miners take first; grows each round unanswered | 1 | 2 | — | P; a timing attack (card contract §11.6's open Production row) | shared-rock priority |
| R-CARD63 | Mass (4) | Standard hull | D: a cheap Medium Offensive Design for numbers (R-O49) | 1 | 2 | its bill, super-dominated | R: a Technology counter-design | Design resolver |
| R-CARD64 | Capitals (4) | Capital yards | D: capitals at pop-Band IV centers (R-PROD4) | 2 | 0 | its bill, super-dominated | P | capitals |
| R-CARD65 | Capitals (4) | Absorb intact | O: captured infrastructure is kept whole (R-IND8) | 1 | 3u, supers | — | P | capture |
| R-CARD66 | Ringworld (5) | Ringworld | D + win condition: a structure whose bill exceeds every rival's bank; wins on completion | 3 | 3 | its bill, apex | P | win conditions |

---

## 8. Technology — The Long Dawn

Potential · back-loaded · Reactive. Metric: capability-years. Win-objective:
a late stage of unmatched supremacy (*Ascension Engine*). Card tiers are ordered
by the counter-graph, not by a civilization scale (R-TECH21).

```
First Light (mouth)
└── The Breakthrough (1)
    └── Counter-design (2)
        └── Refit (3)
            ├── Inward (4) ───── late game: precision
            │   └── Transcendence (5, win-object)
            └── Exotic (4) ───── late game: exotic matter
                └── Transcendence (5, win-object)
```

| R-code | node | card | writes | `a` | `U` | `P` | P/R | engine |
|---|---|---|---|---|---|---|---|---|
| R-CARD67 | First Light (0) | The drive — *recommended for R-CARD13's slot* (technology §8) | D: this empire's drive factor +1 step per play | 1 | 0 | each hull pays its added drive mass | P | drive factor (technology §8, designed) |
| R-CARD68 | The Breakthrough (1) | Fire control | D: beam fire-control accuracy +1 step, so engagement range grows | 1 | 2 | each beam mount, basics | R: a rival line Design | accuracy write |
| R-CARD69 | The Breakthrough (1) | Point defense | O: beam hulls escort freight and colony ships as point defense | 1 | 2 | — | R: missile salvos and raiders | point defense (built) |
| R-CARD70 | Counter-design (2) | Counter-design | D: target a hull class; a Design tuned against it on the ladder (std §8) | 2 | 2 | its bill, basics | R: a named rival Design | ladder write (R-O47) |
| R-CARD71 | Counter-design (2) | Sensor reach | D: detection range +1 step | 1 | 2 | each hull, basics | R: raiders and throttled fleets | detection query |
| R-CARD72 | Refit (3) | Refit wave | O: recall the fleet to refit onto the latest Designs | 2 | 3 | each refit, the Design's bill | R: a rival Design newer than this fleet | `on_refit` (T-08) |
| R-CARD73 | Inward (4) | Miniaturized mounts | D: mount mass per unit effect down | 1 | 0 | its bill, super-dominated | P | component tables |
| R-CARD74 | Inward (4) | Magnetar matter | D: a hull material from magnetar matter (R-TECH20) | 2 | 0 | its bill, super-dominated | P | R-TECH20 |
| R-CARD75 | Exotic (4) | Negative-mass ballast | D: pair-produced exotic matter lowers a hull's effective mass (R-O62) | 2 | 0 | its bill, super-dominated plus apex | P | exotic matter |
| R-CARD76 | Exotic (4) | Neutron-star tap | O: a center at a neutron-star system draws energy from it (R-TECH26) | 2 | 3u, supers | — | P | R-G7 |
| R-CARD77 | Transcendence (5) | Ascension Engine | D + win condition: wins when this empire's capability exceeds every rival's by a factor for `k` rounds | 3 | 3 | its bill, apex | R (outlasting) | win conditions; a capability harness (T-131) |

---

## 9. Politics — The Commonwealth

Latent · back-loaded · Reactive. Metric: own colony-years plus an earned share
of others'. Win-objective: forge a winning alliance (*Concord*). Every verb is
unilateral and none is opt-in (politics §4.1, §6). The verbs and their tiers are
ratified (politics §4.2–§4.4); what is provisional is which node holds which
verb, and every price.

```
Hands Across the Dark (mouth)
└── Common Cause (1)
    └── Leverage (2)
        └── Standing (3)
            ├── Market Power (4) ─── late game: the market
            │   └── The Concord (5, win-object)
            └── Bloc (4) ─────────── late game: the alliance
                └── The Concord (5, win-object)
```

| R-code | node | card | writes | `a` | `U` | `P` | P/R | engine |
|---|---|---|---|---|---|---|---|---|
| R-CARD78 | Hands Across the Dark (0) | Offer — *recommended for R-CARD2's slot; carries the three-action guarantee (§1.6)* | X: post an ask, committing stock at a reserve price | 1 | 0 | the stock, when it clears | P | the Exchange (built) |
| R-CARD79 | Hands Across the Dark (0) | Bid — *recommended for R-CARD3's slot* | X: post a bid at the derived willingness to pay | 1 | 1 | — | P | the Exchange |
| R-CARD80 | Common Cause (1) | Consign | X: ship before a buyer exists; clears on arrival | 1 | 1 | the transit | P | freight leg |
| R-CARD81 | Common Cause (1) | Underwrite | X: lower a named empire's escrow requirement | 1 | 2 | — | P | escrow |
| R-CARD82 | Common Cause (1) | Solicit | K: open a timed window on an event (politics §2.13) | 1 | 1 | — | R: an event a rival is staging | windows |
| R-CARD83 | Leverage (2) | Disclose a rival — R-CARD2 and R-CARD3's write, moved here (politics §4.3) | K: publish a named empire's scans, Design or Doctrine | 1 | 2 | — | R: a rival hiding a build | Design and Doctrine disclosure |
| R-CARD84 | Leverage (2) | Embargo | X: raise the distance cost on a named empire's trades | 2 | 2 | — | R: a rival's supply line | effective `λ` per counterparty |
| R-CARD85 | Leverage (2) | Broker | X: trade through a third party with an empire this one is at war with | 1 | 2 | — | R: a war that cuts supply | broker clearing |
| R-CARD86 | Standing (3) | Recognize or denounce | X: move a named empire's risk premium | 1 | 2 | — | R: a rival's reputation | risk premium |
| R-CARD87 | Standing (3) | Audit | X: this empire prices reputation per observer | 1 | 2 | — | R | per-observer pricing |
| R-CARD88 | Market Power (4) | Corner | X: bid across a whole mineral class; grows each round unanswered | 2 | 3u, supers | — | P; a timing attack (card contract §11.6) | class bids |
| R-CARD89 | Bloc (4) | Direct trade with an enemy | X: outbid an empire at war with this one, in the open (politics §4.4) | 1 | 3u, supers | — | R | war-aware books |
| R-CARD90 | The Concord (5) | Concord | win condition: wins when an alliance this empire leads holds a winning share | 3 | 3 | its condition, apex | R (redirecting) | win conditions; alliance state |

---

## 10. What the drafts add up to, and what would settle them

**Shape.** Each tree has 11–13 drafted cards over 7 nodes, with a depth of 5 to the
win-object. cmd §4's budget is 7–20 nodes, about 3 cards a node and depth 4–10
(R-2, R-5), so these trees are at the shallow, lean end: room is left for combo
cards, which run between trees and are placed by the cross-tree workflow.

**Costs by kind**, across the 72 drafted cards: every proactive Design card
other than a win-object has `U = 0` and a per-use bill (§1.2); every reactive
card other than a Design has `U ≥ 1` and `P = 0`, apart from R-CARD72, which
pays each refit's bill because refitting builds hull mass (§1.5); the four
reactive Design cards are priced half and half (§1.4); every win-object is 3
actions, `3u` upfront, and apex per use.

**What would settle the draft as a whole:**

1. R-CARD0 ratified, or replaced: the two-thirds splits in §1.2 and §1.3, the
   reactive definition, §1.4's split, and §1.6's three-action guarantee.
2. For each tree, the node structure ratified before its cards, because a card's
   depth sets its tier and its tier sets what it is paid in.
3. For each card, its R-code issue opened and ratified, then the card taken
   through `.claude/skills/card-workflow` (reach audit, measurement against its
   own tree's metric at 1.5x–2.0x P92, name and voice).

**Tests that hold the draft to its rules once cards become engine data:** every
card carries a status and a unique R-code (built:
`every_card_is_provisional_under_its_own_r_code`). Recommended next, as each
tree enters the table: a card whose effects include a Design write has
`U ≤ P92 expected cost / 3`; a reactive card has `P` zero except for mass it
spends; each tree's Inscrutable card has `a = 1` and `U = 0`; no card outside
Warfare carries a population-lowering write (T-109).
