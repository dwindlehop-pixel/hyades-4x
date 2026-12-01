# Hyades — Industry: Infrastructure, the Mining Ramp, and the Production Ramp

*The normative spec for **what a planet's built capacity is, what it produces, and
how a player invests in it.** Companion to `Hyades_simulation_model.md` §2a (the
planet model, which this document amends), `Hyades_mineral_cost_curve.md` §1 and
§2.6 (card costs and the Band ladder), `Hyades_standing_layer_and_observation.md`
§5 (Doctrine and Design as state), `Hyades_politics_trade_and_intelligence.md`
(the Exchange), and `Hyades_galaxy_and_autopilot.md` §4.8 (the color → tree
spine). Calls flagged **R-IND\<n\>**.*

*Rev 1. Nothing here has been Monte-Carlo ratified. Every magnitude is a
**placeholder** and says so. What is being agreed is **shape** — the algebra, the
invariants, and what each quantity means — because those are the parts a later
measurement cannot fix.*

---

## 0. What this settles

Three gaps, named plainly:

1. **Infrastructure is not differentiated in minerals.** `infra_step_price`
   returns a single total drawn proportionally from whatever colors a stockpile
   happens to hold. The mineral distribution the galaxy spends so much effort
   creating (§4.3–4.4, and T-62's log-normal field) therefore **does not bite on
   development at all** — only on card costs.
2. **Mining rate and production rate are not investable.** They are `SimConfig`
   constants. A planet cannot get better at either, no card can move them, and
   the autopilot has nothing to buy. There is no ramp.
3. **A production center cannot develop a colony it did not just found.** The
   only path from one world's industry to another's Infrastructure is recycling
   the colonizer's hull on arrival (R-O76). After that the colony is on its own.

And it takes the decision that unblocks all three: **Infrastructure leaves the
carrying-capacity minimum entirely** (§1).

**One rule in here outranks the rest, and it is not about industry at all:
refined mass traverses real space** (§8.1). Minerals, supers and apex cross the
theater on hulls, under light-lag, where they can be attacked, diverted, stolen
and blockaded. Every price gradient in §5 and every market in §7 is downstream of
it — take traversal away and piracy, theft, blockade and conquest stop being
alternatives to trade and become flavour text.

---

## 1. Infrastructure is capacity, and *only* capacity

### 1.1 The amendment — `K = min(habitability, bio_max)`

**Ratified this conversation, amending `Hyades_simulation_model.md` §2a:
infrastructure is removed from the carrying-capacity minimum.** The planet model
becomes **two** ceiling factors and one industrial stock:

| Factor | Role | Attackable? |
|---|---|---|
| **Habitability** | ceiling — gravity / radiation / thermal | yes; a hab strike crashing population is **intended** |
| **Biosphere (`bio_max`)** | ceiling — pristine living capacity | yes; a bio strike crashing population is **intended** |
| **Infrastructure** | **industrial stock** — mines and fabricates (§2) | yes, and it **must not touch population** |

So `K = min(hab, bio_max)`, and Infrastructure caps nothing.

**Why.** Infrastructure is the thing this design wants to be attackable *without*
killing people — that is the whole reason it is the primary war target (§1.2).
While it sat inside `K`, it could not be: T-64's discrete logistic
`x + r·x·(1 − x/K)` goes strongly negative above `K`, so a population whose
ceiling is cut does not settle down to the new one, it **overshoots below it**.
Measured and pinned: `a_colony_seeded_above_its_capacity_crashes_below_it` has a
population at `2K` landing at `0.25K` in a single step. An Infrastructure strike
deep enough to matter was a population strike with extra steps.

Removing the term is the clean fix rather than softening the logistic, and it is
cleaner than the alternative in two ways. The crash **stays** where it is wanted:
a habitability or biosphere strike still collapses a population, because those
genuinely are the world's capacity to hold people, and a weapon that poisons a
biosphere *should* be terrible. And nothing has to be tuned — no decline rate, no
second time constant, no clamp. **A clamp that turns a broken model into a
high-scoring one is exactly the failure T-64 records**; this removes the need for
one rather than adding another.

### 1.2 Why Infrastructure is the war target

Design pillar: *love/cooperation wins over deep time* (Traulsen & Nowak, PNAS
2006). A game whose thesis is cooperation cannot have genocide as its only
military verb. *Stars!* bombing does not distinguish — population, defenses,
mines and factories die together — so the only way to reduce an enemy's output is
to reduce its enemy.

With §1.1 in place, Hyades has the other verb. An Infrastructure strike degrades
what a world **makes** and leaves who lives there **untouched**: it is a tempo
weapon, cheap to inflict and cheap to repair, and it makes both branches of
`sim §2a`'s "take it intact or crater it" real choices rather than one choice and
one euphemism. Genocide remains available — through habitability and biosphere —
and is now a *distinct, more terrible decision* rather than a side effect of
attacking a factory.

### 1.3 One stock, one price, three employments

The instinct to bundle rather than split is right, and it is worth saying why
rather than leaving it as taste. *Stars!* prices mines, factories and defenses
separately, and the consequence is a known degenerate archetype: the
**factoryless hyperexpander** (`-f`), who declines one of the three cost curves
and is rewarded for it. Three independently-priced stocks means three
independent opt-outs, and the strongest builds opt out of two.

**So: one stock, one price, three employments.** A planet buys *Infrastructure*;
what it is *doing* is a Doctrine allocation (§2), revisable and free of charge.
You cannot decline to build the thing that mines while building the thing that
fabricates, because they are the same thing pointed differently. One strike
degrades all three at once — the *Stars!* bombing feel, without the *Stars!*
population kill.

**Infrastructure is stored as a mass in kilotons.** It is built out of minerals
and minerals are masses (L6/R-O57); a Band is a *reading* of it for display and
for thresholds, never a second thing to store (T-64, `AGENTS.md` §4).

### 1.4 What the amendment costs, in engine terms

> **Landed (T-67).** Measured on the standard bed: **+4.4% / +4.7% colony-years**
> (seed 1 9,139,231 → 9,542,958; seed 7 9,060,095 → 9,483,962) with the colony
> **count identical** on both seeds. The same worlds, taken earlier — colonies
> now grow to `min(hab, bio_max)` instead of being pinned at whatever
> infrastructure their founding hull happened to leave, so they cross the
> `PopBands` production gates sooner and the expansion loop compounds faster.
>
> **It also cost a rule, and finding out how was the useful part — see §1.5.**


`Factors::k()` is `k_potential().min(infra)` and `k_potential()` is
`hab.min(bio_max_band)`, so the change is **deleting one `.min()`** — after which
`k()` and `k_potential()` are the same function. Three real consequences, none of
them cosmetic:

- **`founding_infra` (R-O76) stops capping the founding seed — confirmed
  intended.** A colonizer's recycled hull currently sets the new colony's `K`, so
  a Medium founds at `Band I` and a General at `Band II`. With Infrastructure out
  of `K`, **hulls seed to the world's own ceiling** and the hull no longer gates
  the colony's opening population at all. The recycled hull still lands as
  **industrial stock**, which is now its whole job.

  This is a substantial buff to founding and it deletes the question R-O76 was
  asked to answer. R-O76 measured that *seed depth does not pay* — a `Band II`
  seed on a `Band I` colony crashing to `0.25` Bands in its first tick — and that
  finding was entirely about the mismatch between what a hull carried and what
  the colony could hold. Both hulls now deliver to the same ceiling, so there is
  no mismatch and **the old number describes a mechanism that no longer exists.**
  Do not carry it forward; the hull-choice question is now purely one of price
  and hold size.
- **The deepen/expand trade changes meaning.** `deepen_headroom` is
  `k_potential − infra` (R-O68), which under the amendment is not a headroom at
  all. Deepening no longer raises a ceiling; it raises **rates**. *(Updated at
  §6.18: R-O68's units fault is closed — the trade is now a return per kilotonne
  on both sides — and the branch is still cold at the shipped `reinvest_bias`,
  now for the price reason R-O85 carries. `k_potential` remains what gates the
  staircase, so this bullet's point stands: the quantity gating deepening is a
  population ceiling, and what deepening buys is a rate.)*
- **`medium_min_level` and the production gates are untouched** — they read
  population level, not infrastructure.

### 1.5 R-V9 was being enforced by accident, and the amendment exposed it

**"A Colonizer must be Medium or larger" was not implemented anywhere.** It fell
out of two unrelated rules meeting: `founding_capacity` was
`k_potential.min(infra.max(founding_infra(hull)))`, a Limited hull's
`founding_infra` is `Band Empty`, and `population_mass` maps `Band Empty` to
**exactly zero** — so a Limited hull's seed was zero and the hull was refused.

Nothing named that. Take infrastructure out of `K` and the coincidence
dissolves: a Limited hull founds a colony of 0.089 kt, quietly, in a build
nobody changed on purpose. It was caught by a test that asserted the *outcome*
(`colony_seed_for(Limited, …) == None`) rather than the mechanism — which is
the argument for writing tests at that level, since a test of the mechanism
would have been deleted along with it.

**The rule is now stated where roles §4 says it lives** — as *capability, not
competence*: a hull founds nothing unless its **hold** can carry a full
`colony_seed_pop`. A Medium hull's hold is `Band I` exactly and a Limited hull's
is `Band Empty`, so the ratified rule and the geometry agree without either
propping up the other.

**The general lesson, which is not about colonization.** An invariant that holds
because two unrelated expressions happen to intersect is not an invariant, it is
a coincidence with good luck. This one survived a units migration, a ladder
ratification and a cost-model rewrite before the amendment finally broke it.
Where a design document states a rule, the engine should contain that rule —
searchable by the words the document uses — and not a derivation that produces
the same answer for now.

### 1.6 R-IND11 measured — the gain is the seed, not the hull, and it is conjured

**The measurement.** `examples/colonizer_policy`, CRN over seeds
`[1, 7, 42, 31337]`, 3 seats, 4,000 yr. `SettlersPerMineral` against
`CheapestViable`:

| | colonies | colony-years | mean founding | mean flight | General share |
|---|---|---|---|---|---|
| `CheapestViable` | 3,365.5 | 9,609,694 | 1,145.0 yr | 113.5 yr | 0.0% |
| `SettlersPerMineral` | 3,365.5 | **10,951,730 (+13.97%)** | **746.2 yr (−398.8)** | 109.5 yr (−4.0) | 90.4% |

Colony **count is bit-identical on every seed** — 3,337 / 3,346 / 3,333 / 3,446
in both arms — so on the stated objective the policy is worth nothing. The whole
effect is in the guard: the same worlds, taken ~400 years earlier.

**The proposed mechanism was transit, and it is refuted.** The case for a
General colonizer was that a deep seed becomes a forward base sooner and so
shortens every later colonizing voyage. Mean flight time (colonizer spawn →
founding) is **107.6–116.7 yr in all twenty-four measured rows** and moves −4.0
yr between the arms. A −4 yr change in flight cannot produce a −399 yr change in
founding. Forward bases are not what is happening.

**Two ablations name the cause, and they close from both sides.** Each is a
one-line change to `colony_seed_for`, run on the same bed:

| ablation | `CheapestViable` | `SettlersPerMineral` | gap |
|---|---|---|---|
| — (shipped) | 9,609,694 | 10,951,730 | +13.97% |
| **A**: every seed forced to the *General's* hold, prices untouched | **10,988,611 (+14.35%)** | 10,958,812 | −0.27% |
| **B**: every seed forced to the *Medium's* hold, prices untouched | 9,609,694 | **9,601,637** | −0.08% |

Under **A** the entire gain reproduces on a policy that **never builds a single
General hull** — cheap Medium hulls, General-sized seeds. Under **B** the policy
still buys General hulls for 91.9% of its colonizers, pays 10× each, and lands
back at the baseline. So the cause is **the seed mass alone**: not the hull, not
its price, not transit.

**A side result worth keeping.** Ablation B is a controlled 10× overpayment on
every colonizer hull for no benefit whatsoever, and it costs **−0.08%**. Minerals
are not the binding constraint at the shipped defaults — which is
`examples/reach_limit`'s finding (`k_high` binds, not the economy) arriving from
an unrelated direction.

**The dwell metric moved the wrong way, and the reason is a mix.** Time from a
colony's founding to its own first applied build *rose* 253.5 → 335.8 yr under
the faster policy. Decomposed by what that first build was, **both components
fell**: infrastructure-first 72.4 → 66.3 yr, hull-first 401.4 → 342.9 yr. A
weighted mean can only rise while both group means fall if the weights move, and
they do: the hull-first share is **55.0% → 97.4%**, measured (`hull1st`), and
per-seed monotone — 54.2/54.1/55.0/56.6 against 96.9/98.3/97.5/97.0. Solving the
two-group mean for the weight independently gives 55.05% and 97.43%, so the
decomposition accounts for the aggregate exactly rather than approximately.
Deep-seeded colonies **skip the pre-`medium_min_level` staircase** and go
straight for a hull they must save for. That is the pathway from seed mass to
earlier founding, and the aggregate was hiding it.

> **A new artifact shape for `AGENTS.md` §2's table: an aggregate that moves
> against every one of its parts.** Nothing was wrong with the dwell
> measurement; it was a correct mean over a population whose composition the
> treatment changes. Any metric averaged over a set the intervention re-selects
> needs its mix reported beside it, or it will report the opposite of the
> mechanism — which is exactly what it did here.

**Why this does not ratify anything: the settlers are conjured (R-O74).**
Nothing debits the founding center's population or biosphere for the people put
aboard a colonizer. So "deliver a bigger seed" is not a strategy the economy
pays for — it is **free mass**, and the +13.97% is a measurement of how much a
policy can extract from an open design-law-#11 violation. It scales with the
hold because the hold sets how much is created from nothing. Ratifying
`SettlersPerMineral` on this number would be ratifying the exploit.

**Decision.** `Doctrine::colonizer_policy` stays **`CheapestViable`**. R-IND11 is
not resolved by this measurement; it is **reframed and blocked on R-O74** — the
hull-choice question is unanswerable while founding mass is free, because any
policy that delivers more free mass wins by precisely the amount it conjures.
Draw the seed from the origin first, then re-run this harness.

> **R-O74 is now closed (§1.7), and the re-measurement is below.** The numbers
> above are kept because the *method* is what the section is for — two ablations
> refuting two plausible mechanisms — and because the +13.97% is the best
> available measurement of how large the violation was.

#### Re-measured under conservation — about 30% of it was the conjuring

Same harness, same CRN bed, settlers now drawn from the origin:

| | conjured | conserved |
|---|---|---|
| colony count | +0.00% | +0.00% |
| colony-years | +13.97% | **+9.79%** |
| mean founding | −398.8 yr | −279.8 yr |
| General share of colonizers | 90.4% | **63.3%** |
| mean flight (transit) | −4.0 yr | −0.9 yr |
| mean dwell | **+82.3 yr** | **−67.2 yr** |
| hull-first share | 55.0% → 97.4% | 55.0% → 79.4% |

Three things to take from it. **Transit stays refuted** — flight is flat in every
arm measured, conjured or not, so the forward-base story was never the mechanism.
**Seven tenths of the effect is real**: moving people from a mature center sitting
at its `K` to a new world far below one is worth something on its own, because
`x + r·x·(1 − x/K)` is near zero at the top and fastest at `K/2`. Population
wants to be on the frontier, and that is a genuine strategy rather than an
exploit. And **the dwell metric stopped inverting**: with the mix shift smaller
(55% → 79% rather than → 97%) gate-skipping now shows in the aggregate as well
as in the decomposition, which is the §1.6 artifact box arriving at its own
prediction from the other side.

**Still not ratified.** T-68 makes a General hull a twelve-year yard commitment
against a Medium's three (§3.3), and unlike before, the hull *is* now part of the
mechanism — a General hold is what makes a large transfer possible at all. So
this is the measurement to repeat after the ramp lands, not a default to move
before it.

**And it puts a question on T-67's own number.** The amendment let hulls seed to
the world's ceiling instead of to `founding_infra`, which is the same channel —
so some part of T-67's +4.4%/+4.7% may be the same conjured mass rather than the
faster gate-crossing §1.4 attributes it to. That is a hypothesis, not a finding:
the test is ablation A run against the pre-T-67 seed rule, and it has not been
run.

**T-68 is second-order here.** The approved schedule makes a General hull a
twelve-year yard commitment against a Medium's three (§3.3), which would blunt a
General colonizer — but the hull is not what is producing the effect, so the
schedule change cannot decide R-IND11 either.

---

### 1.7 Settlers are drawn from a real population, and the hold carries a mix (R-O74, resolved)

**Ruled by the author, and it closes the block §1.6 opened:** *"Do not conjure
settlers from nothing. They must be taken from the population of some other
world. The cargo hold needn't be filled with space or pop. It can hold a
combination of pop and minerals to jumpstart production."*

#### What was wrong

`spawn_courier` wrote `pop_cargo` and debited nothing. A colonizer's founding
population was created at launch, so **design law #11 had exactly one
exemption and it was the one the expansion loop runs on.** The size of it was
measured before it was fixed, which is the useful part: the policy that shipped
the biggest seed scored **+13.97% colony-years** on a bit-identical colony
count, and two ablations put the whole effect on the seed mass rather than on
the hull, the price or transit (§1.6). It scaled with the hold because the hold
set how much was invented.

#### Terms

Defined before use, because the previous revision of this section did not and
one of its two load-bearing lines was unreadable as a result (`AGENTS.md` §6):

| symbol | name | unit | where it comes from |
|---|---|---|---|
| `x_p` | origin's current population | kt | `World::population` |
| `K_p` | origin's carrying capacity | kt | `population_mass(k())`, and `k = min(hab, bio_max)` since T-67 |
| `K_c` | destination's carrying capacity | kt | same function, at the target |
| `x_0` | floor a colony starts from | kt | `units::POPULATION_SEED_FLOOR`, one tonne |
| `H` | the hull's hold | kt | geometry, `HullType::colony_seed_capacity` |
| `S` | settlers put aboard | kt | derived below |
| `E` | mineral endowment put aboard | kt (as `Price`) | derived below |
| `tau` | one-way transit, origin → destination | yr | `math::ship_travel_years` at the colony ship's own laden drive (`colony_ship_accel`: its Design's thrust over dry mass plus a full hold) |
| `delta` | discount on a gain arriving `tau` late | — | `1 / (1 + tau / cycle_years)` |
| `r` | logistic growth rate per cycle | 1/cycle | `Doctrine::growth_rate` |
| `g(x, K)` | logistic rate, `r·x·(1 − x/K)` | kt/cycle | the engine's own growth step |
| `I_0` | founding infrastructure (the recycled hull) | Band | `founding_infra(hull)` |
| `I*` | build-out the site is worth developing to | Band | §5 works value; placeholder below |
| `D` | destination's mineral abundance | Band | `MineralField::abundance()` |

#### The rule

A colonizer is **loaded out of its origin**, and the load is one kiloton budget
because both halves mass the same (R-O32). Population is debited at launch and
credited at founding; the minerals leave the origin's stockpile and land in the
new colony's. A **contested** colonizer unloads both halves back into its home
center when it bounces — §4.2's "nothing is lost" was a reassurance and is now
an entry, because a hull parked while laden would hold that mass out of the
economy permanently.

**The sizing is demand-side.** An earlier revision shipped a *fraction of the
parent* and the author's ruling retired it: *a fraction of hold is irrelevant.*
What decides the amount is `K` against the hold, the build-out the destination
will actually pay for, and the growth of the **combined** origin-plus-colony
system under a travel discount.

##### Settlers — priced in time

**Total growth is not what varies; timing is.** Both worlds reach their own
ceiling eventually whatever is shipped, so "the total growth of the combined
system" is a statement about *when* — which is exactly what the colony-years
guard measures. So the seed is priced in time:

```text
value(S) = T_c(S) = ln[ (S / (K_c − S)) · ((K_c − x_0) / x_0) ] / r
           the time the seed saves the destination, floor -> S

cost(S)  = T_p(S) = S / g(x_p − S, K_p)
           the time the origin needs to regrow what it gave away

choose S maximizing   delta · T_c(S) − T_p(S)
```

**`r` cancels** — both terms carry `1/r` — so the split does not move when
`growth_rate` is retuned. That matters: `growth_rate` is separately ratified
(R-O84), and a policy coupled to it would tie together two things that were
measured apart.

**Two rival formulations were tried and rejected on measurement**, which is why
this one is written out rather than asserted:

| formulation | closed form? | why it was rejected |
|---|---|---|
| marginal next-cycle rate, `g(x_p − S) + delta·g(S)` | yes | ships **nothing** whenever the origin is below `K_p/2` and the destination is far — i.e. nothing in the early game, when colonizing matters most |
| sum of fill times | no | strips a full origin to **99%** of itself at zero distance, *and* ships nothing from one at its ceiling when the destination is far — wrong in both directions at one operating point |

**The optimum is gridded, not solved.** Sampled over 4,000 random
configurations the objective has more than one turning point in **~4.6%** of
them, so it is not unimodal and a bisection or golden-section search would
return a local optimum in those — deterministically and invisibly, which is the
worst kind of wrong. `ENDOWMENT_GRID = 32` evaluations per launch is a few
thousand per run against a growth step that runs per planet per cycle.

**A destination-limited seed fills the world**, taken as an explicit case rather
than left to the grid: `T_c` diverges as `S → K_c`, because a colony landed at
its own ceiling has no growth left to wait through.

**The discount is `delta = 1 / (1 + tau / cycle_years)`** — a gain landing `n`
production cycles late is worth `1/(1+n)` of one landing now. Hyperbolic rather
than exponential, and chosen because it needs **no new constant**: `cycle_years`
already exists and is the natural clock for a per-cycle quantity. Whether the
form should be exponential is **R-IND14**, open.

##### Minerals — sized by the build-out, and this is where works value enters

```text
E = min( H − S , C(I_0 → I*) , bank(origin) )
```

where `C(I_0 → I*)` is the cumulative infrastructure whole Band price over that range.
Sending more than the destination will spend is freight for ore that then sits
in a stockpile; sending less means it waits on a freighter for something the
colonizer had room for.

**`I*` is where works value enters, and works are superadditive in `K` and `D`**
— the author's ruling: *works have higher value on a high-`K` world and on a
high mineral-density world, and the highest on the combination.* "Highest on the
combination" is a positive cross partial, and the simplest function with one is
a **product**. A product of masses is a **sum on the Band ladder**, so the
placeholder is the midpoint

```text
I* = (K_c + D) / 2          (Bands — i.e. the geometric mean of the two masses)
```

**Placeholder, flagged: R-IND13.** The real works-value function is §5's and
needs T-73/T-74. This is the cheapest form with the right cross partial, not a
claim about magnitudes. *Built on the destination* — the engine priced `I*` on
the founding center by mistake until the trio homeworld exposed it (its own
deposit had kept the number positive); appendix §D.26.

**The mix is not a second decision.** The settlers are capped by `K_c`, so a
low-ceiling world takes few people and therefore leaves with a mineral-heavy
endowment — founded to be worked rather than to be lived on. Both halves mass
the same, so the split is invisible from outside, which is the point:
acceleration must not read out cargo *type* (design law #10).

#### Measured — and the model is inert at the shipped colonizer policy

**Colony-years is bit-identical to the supply-side model it replaces**, on both
seeds where a like-for-like baseline exists: seed 1 **10,558,680** and seed 7
**10,474,865**, against 10,558,680 and 10,474,864.5 before. Seeds 42 and 31337
have no pre-R-IND12 baseline at that operating point; their absolutes are
10,555,813 and 11,113,014, mean 10,675,593 over the four.

**That is a symptom, and the mechanism is measured rather than inferred**
(`examples/endowment --census`, all four seeds, 2,000 yr, **20,622 colonizer
launches**):

| seed | launches | hold filled to capacity | settlers only, no ore | carried minerals |
|---|---|---|---|---|
| 1 | 5,187 | **100.0%** | 99.7% | 0.3% |
| 7 | 5,000 | **100.0%** | 99.9% | 0.1% |
| 42 | 5,124 | **100.0%** | 99.8% | 0.2% |
| 31337 | 5,311 | **100.0%** | 99.9% | 0.1% |

Mean settlers **0.998–0.999 kt against a Medium hold of exactly 1.0000 kt**, and
**not one General hull flies.** So of the three caps, the **hold** binds on
essentially every launch: `hi = min(H, K_c, spare)` is `H`, the objective is
still climbing at the top of the feasible range, and the model returns *fill the
hold*. That is the same answer the retired fraction gave, so the identity is
arithmetic rather than luck.

Three things follow, and the third is the one that matters:

- **The mixed hold is implemented and exercised, just rare** — 0.1–0.3% of
  launches carry minerals, which are exactly the destinations whose `K_c` sits
  below a Medium hull's hold. The mechanism is live, not dormant code.
- **Conservation is still free.** R-O74 cost nothing at the shipped policy for
  the same reason (§1.6): a 1.0 kt hold against a center that needs ≈14.2 kt of
  people before it may build one.
- **R-IND12 and R-IND11 are one question from two sides, and neither is
  ratifiable alone.** The endowment model only has a gradient where the hold is
  large enough for `K_c` or the origin to bind first, and that is the General
  hull — which is precisely what R-IND11 is about. A sweep of either while the
  other sits at its default is measuring a plateau.

**What this invalidates on purpose.** Every colony-years figure taken before it
— including §1.6's own +13.97% and §1.4's +4.4%/+4.7% for T-67 — was measured
on an economy that created population. They are not wrong as records of what
that engine did; they are not comparable to anything measured after. §1.6's
open question about how much of T-67's gain ran through the conjured-mass
channel is answered by re-measuring rather than by ablation now, since the
channel is closed.

### 1.8 Development is a profitability test, and it has three terms (R-IND22, T-108)

**Author's ruling: a production center should develop a colony when it is
profitable to do so — read off population, minerals and infrastructure.** That
is a change of *kind*, not of magnitude: today the deepen side of
`production_choice` is a **preference**, and this makes it a **return**.

#### What the decision compares today

§6.18 put both sides of the deepen-vs-expand test in one unit, `rank` score per
kilotonne committed:

```text
expand = score / outward_cost                 // this candidate, at its price
deepen = w_k · min(1, headroom) / infra_cost  // one whole Band, at its price
```

`w_k` is a **ranking weight** — how much `rank` likes a Band of `k_potential`.
It is a coefficient chosen to order candidate worlds, and §6.18 adopted it as
the converter because the two moves trade in one commodity. That was the right
fix for the units defect it closed, and it is not a profit: nothing in
`w_k · min(1, headroom) / infra_cost` is denominated in kilotons per year, so
the comparison cannot say whether the whole Band pays for itself, only whether the
autopilot prefers it.

#### The three terms, and why each is load-bearing

| symbol | name | unit | where it comes from |
|---|---|---|---|
| `I` | the center's infrastructure stock | kt | `Factors::infra` |
| `ΔI` | the next whole Band's step — **what the stock is short of the next whole Band** (T-124), which is the whole Band's width only for a stock standing on a whole Band | kt | `infra_step_price`, geometric in `I` (§6.19c) |
| `b_c` | the whole Band's bill in color `c` | kt | `ProductionContext::infra_bill`, a **conjunction** over C/M/Y |
| `P` | the center's population | kt | `World::population` (`src/sim.rs:1429`) — **not read by any production path today** |
| `Y(I, P)` | the center's output at that stock and that population | kt/yr | §4.3 extraction plus §3.2 fabrication |
| `P_f` | the population the step is scored at: `K`, the population the world converges to (`Doctrine::develop_forecast_cycles = ∞`) | kt | **ratified** (R-IND22, 2026-11-03) |
| `W(I, P)` | the worked stock, `I · u(P / P_req(I))` | kt | `Sim::step_return` |

**Ratified (R-IND22, the author's rulings of 2026-11-01 to 2026-11-03), landed
at T-108:**

```text
develop  iff   W(I + ΔI, P_f) − W(I, P_f)  ≥  0,      P_f = K
          and  b_c ≤ bank_c   for every color c
```

- **The step is scored at the population the world will reach, not the one it
  has.** The author ruled that the test reads forecast population; the horizon
  is `K`, so a step is refused only if the world could never work it.
- **There is no payback threshold above zero.** The ruling was to sweep one
  first: a tolerance `k` (develop when the step's worked share is at least
  `1/k`) lost worked output at every finite `k`, with or without a forecast.
  Appendix §D.66 has the sweep.
- **The test reads worked stock, not output.** Extraction and fabrication are
  both monotone in `W`, so the sign of `ΔW` is the sign of `ΔY`.
- **Within a Band segment `P_req ∝ I^1.5`**, so `W` falls as `P / √I` once a
  world is understaffed: past that point a step lowers output. On the
  1,500-yr bed 58–60% of the steps the test sees are Band III to IV on worlds
  whose `K` can never fully staff them (appendix §D.66).

- **Minerals are the bill, and the bill is per color.** §6.19c counted it: of
  all declined deepen decisions, **0%** are gated at the ceiling, **0.7–0.9%**
  are outbid, and **98.3%** simply cannot pay — of which **43.8–46.6% of all
  decisions hold the total and lack a color.** A profitability test written
  against `stockpile_total` would reproduce the defect that census exists to
  name, so the affordability half stays a conjunction and is not folded into
  the ratio.
- **Infrastructure sets both sides.** The ladder is geometric in the stock, and
  §6.19c measured the consequence: cost and output are both geometric, so a whole Band
  pays for itself in **1.8 years at every whole Band** — scale-free. Read alone, that
  makes the payback test a constant `true` and the rule vacuous.
- **Population is what makes it non-vacuous**, and it is the term that does not
  exist yet.

#### Population is not a factor of production today, and that is the blocker (T-107)

> **Implemented as a switch at T-122; on by default since T-125 — the
> author's decision (R-IND23 resolved).**
> `SimConfig::population_staffs_industry` routes every output path — extraction,
> per-berth throughput, berth count — through one `worked_infra`, `I · u`, with
> `u = min(1, P / P_req(I))`.
>
> - **`P_req` is decided, as a placeholder with a reason:** the people mass at
>   the stock's own Band reading — one Band of people staffs one Band of
>   infrastructure. That is the relation galaxy generation already writes into
>   every homeworld (population and infrastructure both at Band 2), so a
>   homeworld at `t = 0` is exactly staffed and nothing moves at the reference
>   state; `a_homeworld_starts_exactly_staffed_and_losing_people_unstaffs_it`
>   pins it. **`u`'s shape is ratified linear and clamped** (R-IND22, the
>   author's ruling of 2026-11-01).
> - **Why on (T-125):** off, population is not a factor of production and no
>   Growth card can reach its own tree's stock. It moves every baseline —
>   stock-weighted `u` averages 0.63–0.68 on the bed — and every measurement
>   before T-125 was taken with it off.
> - **What it did at T-124, with it off** (kept for the record): ~~T-122's reading, "+0.133 ± 0.032 without, +0.126 ±
>   0.028 with"~~, **is retracted (T-124)**: both figures were carried by a whole Band
>   bill that destroyed mass (appendix §D.3). On the conserving engine the card
>   reads **−0.014 ± 0.023** unstaffed and **+0.056 ± 0.062** staffed; staffed
>   **with the color conjunction ablated** it reads **+0.121 ± 0.015 (t 8.2)**.
>   That framed R-IND23, now resolved: the author turned staffing on and kept
>   the per-color bill, and the Growth card's multiplier carries the rest.
> - **§1.8's profitability test landed at T-108**, on by default. Before it the
>   autopilot deepened without regard to staffing, and at 600 yr 70% of
>   standing stock was idle.

`Sim::extraction_rate` (`src/sim.rs:4157`) and `Sim::berth_rate`
(`src/sim.rs:4055`) each read exactly two things: `Factors::infra` and the
owner's `Works`. `Sim::fabrication_rate` is `slips × berth_rate`. **No output
function in the engine takes population as an argument.** That is a statement
about the call signatures, not an estimate from a run: a colony whose population
is zero mines and fabricates at the same rate as one at its carrying capacity.

Three things follow, and they are the reason this section is a prerequisite
rather than a refinement:

- **The profitability test cannot be written without it.** With `Y` independent
  of `P`, the population column of the author's ruling has nothing to multiply,
  and the test collapses back to the scale-free 1.8-year payback above.
- **It is the same question `AGENTS.md` §2 asks of any knob** — *measure whether
  the resource the change buys is even binding.* A whole Band of infrastructure with
  nobody to work it is capacity bought and not staffed. T-88 found the same
  shape one level up: build rate governs ~19% of a center's timeline, so +29%
  of it is +5.5% at best.
- **It is what makes §1.1's war target real in both directions.** §1.1 removed
  infrastructure from `K` so an industrial strike would not be a population
  strike. The converse was never checked: with population outside the output
  law, a *population* strike is not an industrial strike either, so killing a
  world's people costs its owner **nothing per year** and Warfare's most
  distinctive act is mechanically inert. Trees §6.1 is the rule that depends on
  this; it has nothing to gate until `Y` reads `P`.

**The shape, ratified (R-IND22).** §4.3's law already has the
right slot: `n` is *"miner hulls on station plus units of Infrastructure
allocated to extraction"*, and staffing belongs beside it as a **utilization
factor on the stock** rather than as a fourth additive capacity —

```text
I_worked = I · u(P / P_req(I)),     u monotone, u(0) = 0, u(x ≥ 1) = 1
```

with `P_req(I)` the population one unit of stock needs. Written this way the
change is bounded above by the current behavior (`u ≤ 1`), so it can only
remove output, which makes the first measurement a clean ablation against a
known baseline. **`u` is linear and clamped, and `P_req` is the people mass at
the stock's own Band reading** (a placeholder with a reason, above). Note that §4.3's `β` crowding exponent is *not* this: crowding is
sublinearity in the number of workers on a fixed deposit, and this is whether
there are workers at all.

#### What this contradicts, named

- **§6.18's deepen expression is superseded in kind**, not corrected. Its units
  fix stands and its measurement — bit-identical below `reinvest_bias = 0.96`,
  crossover between 0.96 and 0.98 — remains a true record of the engine that
  produced it. It is **not comparable** to anything measured after `Y` reads
  `P`, for the reason §1.7 gives about the conjured-population figures.
- **R-O87's works identity is the thing to re-test first.** *"A mineral buys the
  same works whether it deepens or founds"* is exact at `eta_works = 1` and is
  why `reinvest_bias` is flat (+0.32% ± 1.42 over eight seeds, a pooled estimate
  with 8 runs behind it). It is an identity over **stock**, and a profitability
  test is about **flow** — so it does not forbid this change, and
  `a_mineral_buys_the_same_works_whether_it_deepens_or_founds` should still
  pass. What breaks the flatness is that founding brings its own population and
  deepening does not: under a staffing term the two stop being interchangeable.
  If that test fails, the change has gone further than this section claims.
- **§6.16's demand-derived crew reads `fabrication_rate`**, so a staffing factor
  reaches crew sizing as well as output. Expect `n*` to fall on under-populated
  centers; that is the mechanism, not a regression.


---

---

## 2. The three employments, and where the allocation lives

| Employment | Produces |
|---|---|
| **Extraction** | ore out of the ground, kt/yr (§4) |
| **Fabrication** | hull mass per year, and slips (§3) |
| **Warding** | resistance to having Infrastructure razed — **not specified here** |

**The allocation is Doctrine**: a share vector `(w_ext, w_fab, w_ward)` on the
simplex, per empire, written only by tree cards
(`Hyades_standing_layer_and_observation.md` §5). It is **revisable** and costs no
minerals to change, which is the point of fusing the stock: you choose what your
industry is *for* continuously, and pay once for how much of it there is.

Three properties fall straight out of the standing-layer model:

- **It leaks through output, and the leak dies on retasking** (§5). A world
  out-producing its ore is fabricating; one hauling more than it builds is
  extracting. The allocation is inferable from behavior at range — this layer's
  contribution to the yomi channel.
- **It is revisable, so committing it early is *weak* and committing it late is
  strong** — the opposite timing profile to a Design write (R-O37).
- **It cannot run away.** Shares renormalize, so no combination of Doctrine cards
  exceeds the stock (§6).

**R-IND2 (open):** whether `w_ward` is a third share at all, or whether warding
is a *Design* hardness coefficient on the stock. The second is cheaper to reason
about and does not force every empire to hold defensive capacity it is not using.

---

## 3. The production ramp

### 3.1 What is wrong today, measured

`SimConfig::build_years = 10.0`, flat, and a center holds **one** build at a time
(R-O69's yard occupancy). So:

- **A Limited hull and a General hull take the same ten years**, though the
  General costs and masses **50×** as much (`limited_fleet_size = 50`). Hull size
  is free in time, which leaves the cost ladder as the only thing discouraging
  large hulls and quietly undercuts design law #3 — geometry is supposed to make
  consolidation *efficient*, not *instantaneous*.
- **An empire's industrial output is independent of its industry.** A homeworld
  at `Band II` and a fresh colony build at exactly the same rate. Nothing a
  player does moves it.

### 3.2 The model — linear slips, and a soft floor that emerges

Let `F` be a center's **fabrication throughput** in kt/yr (§5 says how it is
bought).

**Concurrency is linear.**

```
slips(F) = 1 + floor(F / F_slip)
```

Every `F_slip` of throughput buys another berth; a center always has at least
one. This is the "build wide" axis and it scales without limit, as asked.

> **It was false in the engine for two landings, and is true again (R-O88).**
> `slips` read the *rate* `F`, and T-74 made `F` a Michaelis–Menten hyperbola
> bounded by `fab_cap`, so the axis was `fab_cap / F_slip = 2` berths — closed,
> not short: a yard on 10¹² kt of infrastructure still had two, and homeworlds
> are *generated* at whole Band II, already past the only step it had. **`slips` now
> reads the fabrication share of the infrastructure *stock*** and is unbounded,
> so `F` in the formula above is a stock and `F_slip` is the stock one berth
> occupies. The per-berth *rate* is where `fab_cap` lives now — §6.19b.

**Turnaround has a soft floor, and it is not a second tuned curve — it falls out
of the first.** Throughput divides among the active slips, so a hull of dry mass
`m` occupies its berth for

```
t_build(m, F) = t_lead + m / (F / slips(F))
```

As `F` grows, `slips` grows with it, `F / slips → F_slip` **from below**, and so

```
t_build → t_lead + m / F_slip        (approached from above, never reached)
```

> **Corrected at T-69.** This paragraph previously read "`F / slips → F_slip`
> from above", which is the reciprocal of what the `1 +` in `slips` actually
> does and the opposite of the floor claim in the next paragraph. Per-berth
> throughput is `F / (1 + floor(F/F_slip))`, which is *strictly less* than
> `F_slip` for every finite `F`; time is its reciprocal, so `t_build` sits
> strictly **above** the floor and descends toward it. The `1 +` is therefore
> load-bearing, not a boundary convenience: **dropping it inverts the design
> property.** Measured while implementing T-69 — with `slips = max(1, floor(·))`
> a whole Band-II center turns a Medium hull around in **2.55 yr against a 3.0 yr
> floor**, so a rich empire buys faster single hulls, which §3.2 exists to
> forbid. `industry_buys_concurrency_and_never_undercuts_the_turnaround_floor`
> pins the inequality rather than any number, because a number-by-number
> schedule test passes under both forms.

**The soft limit is emergent, not imposed.** No amount of industry rushes one
hull below `t_lead + m/F_slip`; industry buys *more ships at once*, never
*faster ships*. Two consequences worth having on purpose:

- **Big hulls are slow for everybody.** A General hull is a long, visible
  commitment — a yard tied up for years — which is exactly the signal the
  observation model trades in. A rich empire cannot buy its way out of
  telegraphing it.
- **`m` is dry mass, which under R-O57 *is* mineral cost.** The time ladder and
  the price ladder are one ladder, with no second constant to tune and no way for
  them to drift apart.

### 3.3 The starting schedule — approved

**Approved as the schedule to start from.** Not Monte-Carlo ratified — these are
the values the first engine change ships with and measures against, not values
any sweep has confirmed.

| Constant | Value | Meaning |
|---|---|---|
| `t_lead` | **2.0 yr** | irreducible per-hull lead time — tooling and crew, the part that does not scale |
| `F_slip` | **0.1 kt/yr** | one slip's throughput |

| Hull | dry mass | `t_build` floor = `t_lead + m/F_slip` | before T-68 |
|---|---|---|---|
| Limited Systems | 0.02 kt | **2.2 yr** | 10 yr |
| Medium Systems | 0.10 kt | **3.0 yr** | 10 yr |
| General Systems | 1.00 kt | **12.0 yr** | 10 yr |

> **What this column means changed at T-69.** T-68 shipped `t_build = t_lead +
> m/F` with no slips, and a whole Band-I center hit these three numbers exactly. Once
> slips divide the throughput they become the **asymptote** — the limit an
> arbitrarily industrialised yard descends toward and never reaches (§3.2). At
> the T-74 anchor a whole Band-I center sits at `F = F_slip` with two berths, so it
> turns a Limited hull around in 2.4 yr rather than 2.2, and buys a second
> concurrent build for the difference. The schedule is still the design target;
> it is now a floor rather than a reading.

The schedule reads the way the design wants it to: a scout is a season's work, a
colonizer is quick enough to spam, and a General hull is a **twelve-year
commitment** that an opponent has time to notice and answer.

**This will move the bed.** Scouts and colonizers get dramatically cheaper in
time while General hulls get slightly dearer — a direct accelerant on the
expansion loop whose time constant T-51/R-O68 identified as the binding limiter.
*(T-51 closed at §6.18; the limiter's mechanism resolved to the infra price
ladder rather than to the comparison — R-O85.)*
Guard is `examples/colony_years`; the prediction is *up*, and if it is not, find
the mechanism before tuning the value (`AGENTS.md` §2).

> **Landed (T-68, stage 2).** `SimConfig::build_years = 10.0` is gone, replaced
> by `build_lead_years` and `slip_throughput`; `Simulation::build_time(mass)` is
> the single expression, and it reproduces the table above exactly.
>
> **It takes the mass actually committed, not a hull table**, which is what lets
> one expression cover a hull, an infrastructure whole Band and a whole mining pair.
> Under R-O57 dry mass *is* mineral cost, so "what this build spent" and "how
> much stuff it is" are one number — and a mining pair drawn partly from Reserve
> is cheaper *and* quicker, because there is genuinely less to fabricate. To get
> that, `apply_build_with` now returns the committed `Price` rather than a
> `bool`: the real price is only known inside it, and re-deriving it outside
> would have been a second copy of the recycling rule.
>
> **The whole order launches as one unit.** The delay every hull in an order
> waits out is the order's own `t_build`, which is also exactly how long the yard
> is held — one number, computed once, rather than a per-ship time that could
> drift from the occupancy. Hulls taken from Reserve are already built and leave
> at once, and bootstrap survey craft are *seeded* rather than built, so they
> still launch instantly.
>
> **Measured on the guard, and the prediction held.** `examples/colony_years`,
> 3 seats, 4,000 yr: seed 1 **9,542,958 → 10,558,680 (+10.64%)**, seed 7
> **9,483,962 → 10,474,864 (+10.45%)**, with colony **count identical** on both
> (3,337 and 3,346). The same worlds, taken sooner — which is what a saturated
> bed has left to give (T-20).
>
> **And it cost an order of magnitude of throughput, which is the real result.**
> The same runs came in at **11 and 10 simulated-years per real second**, against
> the 183–217 yr/s the bed did after R-O70. T-24's floor is 2.5 yr/s, so the
> margin at 3 seats / 4 kyr is **~4x**, down from ~79x — and T-24 already records
> that degradation is *superlinear in duration*, so the 12-seat / 8-kyr corner is
> now under the floor rather than near it. The mechanism is not mysterious and
> should not be assumed either: a Medium hull went 10 yr → 3.0, so yards decide
> three to four times as often and entity count follows. **Measure the corner
> before optimizing it** — that is T-66's first step and it now has a second
> reason to happen.
>
> **What it cost in test time, and why that is a finding rather than a chore.**
> The unit target went **87 s → 507 s**, and `AGENTS.md` §2's rule applied
> exactly as written: *when a test target moves, look at what the simulation
> started doing, not at what the tests are asking.* A Medium hull dropped from 10
> yr to 3.0, so centers decide three times as often and the entity count follows.
> Four tests were paying for that in horizon they did not need — one cadence test
> was **437 s of the 507 on its own**, buying extra round barriers with a 1,400
> yr run. Shortening the *cadence* instead of the horizon gives it ten barriers
> where it had four, and the target is back to **≈55 s**. Nothing that was proven
> stopped being proven.

---

## 4. The mining ramp — crowding, scaled to the deposit

### 4.1 Mining is sublinear in crew, and the reason is physical

**Two miners cannot work the same vein.** Capacity beyond the first must open
another one, and the best veins are opened first — so the marginal miner is
always working ore poorer than the last. Aggregate output is **not** the sum of
individual outputs.

This is Lanchester's intuition with the sign reversed. Lanchester's square law
makes concentrated force *superlinear* (`N²`) because fire concentrates;
extraction is *sublinear* because sites are **exclusive**. Same lesson — an
aggregate is not `n ×` an individual — opposite direction, different cause.

### 4.2 The correction that matters: the vein count scales with the deposit

**A crowding exponent alone is wrong, and wrong in a way that would have killed
the thing this ramp is for.** Applying a bare `n^β` makes crowding identical on
every rock: with `β = 1/2` the third miner is worth `√3 − √2 = 0.32` of the
first whether the body holds one kilotonne or seven hundred thousand. Nobody
would ever put a large crew anywhere, and **the design wants hundreds or
thousands of miners working a high-value outpost.**

The missing term is that **a bigger deposit has more veins.** Lasky's law is a
statement about grade *and tonnage* together — cumulative tonnage rises roughly
exponentially as average grade falls arithmetically (Lasky 1950) — and the
relation is scale-invariant, so a large body and a small one have the same grade
*profile* over a different number of workable sites. Crowding is therefore
relative: `n` miners crowd a small rock and rattle around a large one.

**Vein count is a decade per Band**, which is the design's own language for
"an order of magnitude more of something":

```
N(S) = VEINS_PER_BAND ^ (band(S) − 1)          VEINS_PER_BAND = 10 (placeholder)
```

| deposit | mass | workable veins `N` |
|---|---|---|
| `Band I` | 1 kt | **1** |
| `Band II` | 31.6 kt | **10** |
| `Band III` | 2,828 kt | **100** |
| `Band IV` | 715,500 kt | **1,000** |

### 4.3 The law

```
extraction(kt/yr) = ε · S · W(n, S)

W(n, S) = N(S)^(1−β) · n^β          for n ≤ N(S)
```

- `S` — remaining ore, kt. Output tracks the stock, so a body depletes
  asymptotically rather than cliff-edging.
- `n` — extraction capacity at the site: **miner hulls on station plus units of
  Infrastructure allocated to extraction**, one law for both.
- `N(S)` — workable veins, §4.2.
- `β` — the crowding exponent. **Placeholder `1/2`.**
- `ε` — the per-unit rate constant.

Three properties, and they are the reason this shape was chosen:

- **A full crew pays linearly in the deposit's richness.** `W(N, S) = N`, so
  working a `Band IV` body with its full thousand miners yields a thousand
  units of work against a `Band I` body's one. Richness is worth going to, at
  scale, which is what §4.2 says was missing.
- **A large crew on a rich rock is rational.** On `Band IV`, one miner does
  `W = 31.6` and a thousand do `W = 1000` — 31.6× the ore for 1000× the hulls,
  against a body worth 715,500 kt and hulls costing 0.02 kt each. Twenty
  kilotonnes of miners to work seven hundred thousand of ore is an easy trade,
  and it stays easy for hundreds of hulls.
- **A poor rock saturates immediately.** On `Band I`, `N = 1`: the second miner
  adds nothing. Sending three hulls to a marginal rock is simply waste, and the
  autopilot should be able to see that.

**Beyond `N` the marginal miner gets the floor grade, not zero.** There is always
more poor ore (Lasky again), so the cap is a knee rather than a wall. **R-IND9:**
the exact tail past `N` — flat, or a shallow linear seam at floor grade. It
matters only for absurd crews and should be settled by what reads better in a
log, not by a sweep.

### 4.3a Extraction saturates once — here, not in §6.3 (R-IND18, decided)

**§4.3 and §6.3 both claim to set the extraction rate, and applying both would
be wrong.** §6.3's Michaelis–Menten curve `rate_e = cap_e · u_e/(u_e + half_e)`
saturates in capacity; §4.3's `W(n, S) = N(S)^(1−β) · n^β` also saturates in
capacity. Composing them saturates twice.

**Decision: extraction saturates through §4.3, and §6.3's curve governs
fabrication and warding.** Two reasons, and the first is the one that matters:

- **MM has no deposit term.** `half_ext` is a per-planet constant, so an MM
  extraction curve makes the crowding knee identical on a `Band I` rock and a
  `Band IV` seam — which is *precisely* the fault §4.2 exists to correct, and it
  would kill the "hundreds or thousands of miners at a high-value outpost" the
  ramp is for. `N(S)` is not an optional refinement of the shape; it is the
  shape.
- **Double saturation makes a Production card inert.** Under both curves,
  `cap_ext` is a ceiling above a function that already cannot reach it, so
  raising it moves nothing measurable — the same dead-branch shape R-O68 found
  in `reinvest_bias`, arrived at from a different direction. *(§6.18 measured
  the same saturation on the fabrication side: `fab_cap = 0.2` puts the whole
  infra ladder inside one knee, which is R-O85.)*

**Both knobs survive with their tree meanings intact**, mapped onto §4.3's two
parameters instead of MM's:

| §6.2 field | Where it lands in §4.3 | Tree meaning, unchanged |
|---|---|---|
| `cap[Extraction]` | scales `ε`, the per-unit rate constant | Production's **asymptote** — more ore per vein-year, the highest peak |
| `half[Extraction]` | divides `n`, the effective capacity on station | Growth/Expansion's **knee** — more work per kilotonne invested |

So `extraction = ε · cap_ext · S · W(n / half_ext, S)`, and the tall/wide axis
reads the same as it does for fabrication.

**§6.3's text is amended by this section**, and the amendment is narrow: `rate_e`
is the rate law for **fabrication and warding**; extraction's is here. The two
employments are not obliged to share a functional form — fabrication works a
stock the empire built and can always add to, extraction works a body that is
finite, heterogeneous and shared with rivals.

**R-IND18** is what remains open: `ε`, `β` and `VEINS_PER_BAND` are all
placeholders, and the composite above has never been measured. The guard is
Growth's work-years with colony-years alongside (§6.12), and the prediction is
**concentration** — fewer, larger, closer outposts (§4.5) — which is a claim about
site count and must be read from a census, not inferred from the objective.

### 4.3b The law is normalized by `N`, because §4.3 double-counts the deposit (R-IND19)

§4.3 writes `extraction = ε · S · W(n, S)`. **`W` rises with `N`, `N` rises with
`S`, and `S` is already there — so output goes as richness squared**, and the
section's own guarantee that "output tracks the stock, so a body depletes
asymptotically rather than cliff-edging" fails. It is not a marginal effect: at
`ε = 0.238` a full crew on a `Band III` body computes **307% of everything
present** in one tick, and only a clamp stops it.

**The engine multiplies the stock by `W(n,S) / N(S)`, which reduces to
`(n/N)^β`** — the share of the body's veins a crew effectively works.

**Every claim §4.3 makes survives**, because dividing by `N` is a change of
scale and `ε` absorbs it, while §4.3's assertions are all ratios:

| §4.3 says | under `ε·S·W` | under `ε·S·(n/N)^β` |
|---|---|---|
| 1000 miners on `Band IV` lift **31.6x** what one does | 1000 / 31.6 = 31.6x | 1 / 0.0316 = **31.6x** |
| a full crew pays **linearly** in richness | `ε·S·N` — quadratic | `ε·S` — **linear** |
| a poor rock **saturates immediately** | `N = 1`, yes | `N = 1`, **yes** |
| richness is worth going to | yes | **yes** — a lone miner works a smaller *share* of a rich body and lifts far more ore |

So the disagreement is confined to the **absolute scale**, which no measurement
has ever fixed either way (R-IND18), and the engine takes the reading that keeps
a body finite. `ε` is `outpost_mining_fraction = 0.238` unchanged, which anchors
the change: **a lone miner on a `Band I` body extracts exactly what it did
before T-71**, since `N = 1` there and the factor is 1.

`veins_are_a_decade_per_band_and_crowding_pays_at_scale` asserts the table and
the 31.6x through the normalized form, so the design's numbers are pinned to the
thing the engine multiplies by rather than to an intermediate.

### 4.4 One law, two ways to buy capacity

Outposts and colonies mine by the same physics and differ only in how they buy
`n`. Keeping one law for both is deliberate: an asymmetry — outposts flat,
colonies improvable — would make "outpost or colony?" a question about *rate
shape*, when it should be a question about **commitment**.

| | Outpost | Colony |
|---|---|---|
| Buys capacity with | miner hulls | Infrastructure |
| Cost to establish | a Limited hull and a crew | a colonizer, and a habitable world |
| Improvable? | yes — add hulls | yes — add works |
| Vulnerable to | losing hulls | losing Infrastructure |
| Good for | a rich rock you do not intend to hold | a world you are building on |

### 4.5 What this changes that is already ratified

**T-57 ratified `miners_per_outpost = 3` under a law with no deposit term at
all** — extraction was `crew × outpost_mining_fraction`, linear in crew and
identical on every rock, measured at **+2.74% colony-years** with every seed
positive. Under §4.3 the right crew is **a property of the rock, not a constant**:
one miner on a `Band I` body, a thousand on a `Band IV`. So `miners_per_outpost`
does not survive as a scalar — it becomes a *policy* over `N(S)`, and the natural
Doctrine knob is a **target fraction of the deposit's veins** rather than a hull
count.

> **Landed (T-71 + T-72, then superseded by T-87).** `miners_per_outpost` is
> **removed**, not retained at its ratified value; `Doctrine::miner_vein_fraction`
> replaced it with `max(1, round(f · N(S)))` and was itself removed at T-87, when
> crew stopped being a policy at all (§6.16). A knob nothing reads is worse than no knob — a
> sweep moves it, measures nothing and reports a flat gradient, which is exactly
> how `cargo_unit_size` came to look inert (design law #14). The ratified figures
> survive as the record in the retired field's doc comment, and as the reason
> `f`'s default has to be re-ratified rather than inherited.
>
> **Measuring T-71 without T-72 measures a half-built mechanism.** With crowding
> in and crews still a flat 3, every crew is under-sized against a vein count
> spanning 1 to 1,000 — three miners on a `Band III` body work 17% of a full
> crew's share where they used to work three times one miner's. The engine's
> response is to open *more sites*, which is the exact opposite of this
> section's prediction and is entirely an artifact of the missing half. The
> measured signature of that half-built state is in §6.14.
>
> **`f` is gone too (T-87).** It shipped at 0.07 and was replaced within the
> session by a model rather than a value: crew is derived from the founding
> center's unmet mineral demand, §4.3's law inverted, with **no parameter at
> all**. The sign inverts with it — a richer rock wants a *smaller* crew,
> because it meets the same demand with fewer hands. §6.16 has the law and the
> measurement; it beats `f = 0.07` on both metrics on both seeds while carrying
> 34% fewer vehicles.

**It also gives T-66 its lever, in the opposite direction to the one I first
expected.** T-66 records hauling as the engine's largest single cost. Sublinear
crowding does not spread the fleet thin — it **concentrates** it, because a rich
body now genuinely rewards a thousand hulls. What that buys is fewer *sites* for
the same ore, and freight cost scales with sites and distance, not with crew. The
prediction is fewer, larger, closer outposts; it is a prediction and it must be
measured, not assumed.

## 5. Works — buying a rate with minerals, and where the colors bite

A **work** is a purchase that raises a planet's Infrastructure. It is the only
way `F` and `M` go up.

### 5.1 The works ratio — the mineral differentiation

Card costs split across a tree's color ranking in a ratio
(`Hyades_mineral_cost_curve.md` §1.1: peak `4:2:1`, default `3:2:1`, floor
`5:4:3`, "never a true 1:1:1"). **Works get a parallel ratio system that is
allowed to go where card costs may not: all the way to a single color.**

| Point | Ratio | Reads as |
|---|---|---|
| **Sole** | **1:0:0** | one color only — unavailable to card costs; the Production signature |
| **Peak** | 4:2:1 | leans hard into one color |
| **Default** | 3:2:1 | the typical case |
| **Floor** | 5:4:3 | flattest — payable by almost any homeworld |

**Why works may reach `1:0:0` and cards may not.** A card is a choice made once,
so a color-locked card is simply *unavailable* to an archetype poor in that
color — which design law #13 forbids. A work is a repeated purchase **with
alternatives**, so a sole-color route is a *specialisation*: the Yellow-poor
empire cannot take the Production route efficiently, but §5.3 guarantees it has
another. The law is satisfied by the existence of the alternative, not by
flattening every price.

**This is the mechanism that makes the galaxy's mineral distribution bite on
development.** Today it bites only on card costs — and T-62 made the field
log-normal, so which colors a homeworld sits near is an enormous, almost
unexpressed fact about a game. Works are where it gets expressed.

### 5.2 Production's signature — the highest peak per planet, not the best efficiency

`Hyades_galaxy_and_autopilot.md` §4.8 puts **Production ↔ Yellow**.

**The Production tree's fabrication works are `1:0:0` in Yellow and reach the
highest `F` any single planet can attain. They are *not* the most
mineral-efficient route — they are the least.** The tree's identity is a
**ceiling**, bought at a premium and payable in one color.

This is the tall/wide axis, and putting Production on *tall* is what makes it a
strategy rather than a discount:

- **Production is tall.** A few monstrous forges, each far past what any other
  route can reach, each expensive per kilotonne and payable only in Yellow. A
  General hull every few years from *one* world.
- **Everything else is wide.** Better rate per kilotonne, lower ceiling — so the
  same total industry costs less but needs more planets to hold it, and each one
  is a place that must be defended, supplied and held.

The premium is exactly the pressure the economic engine wants (§8): an empire
that insists on the highest ceiling is buying Yellow from someone, or taking it.

### 5.3 Growth and Expansion — efficient, capped, and payable anywhere

Both are **Cyan** (§4.8). They offer the genuine alternative design law #13
requires, along the axes named: efficiency and mix.

| Route | Mix | Rate per kt | Peak per planet |
|---|---|---|---|
| **Production** | `1:0:0` Yellow | **worst** | **highest** |
| **Growth** | `4:2:1` Cyan-primary | better | middling |
| **Expansion** | `5:4:3`, flattest | **best** | **lowest** |

Read as archetypes: **Production** builds few, enormous industrial worlds and
must source Yellow. **Growth** builds solid industry cheaply and hits a ceiling
that only cross-tree play lifts. **Expansion** gets the most industry per
kilotonne of anyone and can pay for it from any ground at all — but must hold
many worlds to use it, which is what Expansion is already for.

**R-IND3 (open):** the coefficients — how much better Expansion's per-kt is, how
much lower its ceiling, and where the crossovers sit. A Monte-Carlo question with
`colony_years` as the objective on the standard bed; not to be guessed here.

### 5.4 The rule that keeps costs honest

**A cost-modifying card moves the color mix. It never lowers the total.**

Efficiency — more Infrastructure per kilotonne — is a *Design* write on a named
coefficient (§6.2). The mix is a **share vector**: a card adds weight to a
color, and the split is the normalized weights, so it cannot change what the
bill sums to. Keeping the two orthogonal is what stops the card list becoming a
discount race, and it is what makes "shift the mix away from pure Yellow" a real
strategic move rather than a worse version of "make it cheaper".

---

## 6. The layering algebra — how work improvements compose

Cards accumulate all game. This section says exactly what a planet reads when an
empire has played a dozen of them, and it is written to be implementable rather
than evocative.

### 6.1 The correction: there are two algebras, not three, and "rotation" was wrong

An earlier draft of this section listed three: products for Design, a simplex for
Doctrine, and **rotation** for the color mix. **The third is a defect, and it
falsifies the very property the section claims.** Rotations in three dimensions
do not commute — `R_x R_y ≠ R_y R_x` — so two mix cards played in opposite orders
would have produced different prices, in a document whose acceptance test is that
order does not matter.

The fix is that a color mix is not an orientation, it is a **share vector**, and
it composes exactly the way the allocation does:

> **Both simplex-valued quantities — the employment allocation and the color
> mix — are stored as non-negative *weights* and read as normalized shares.**
> Cards add weight. Addition commutes; normalization bounds. Magnitude is
> preserved because a share is a share of a total set elsewhere.

So the whole layer is **two** algebras:

| Algebra | Applies to | Composition | Bounded by |
|---|---|---|---|
| **Multiplicative** | scalar coefficients — `η_works`, `F_cap`, `M_cap`, `u_half`, `ε` | `x = x_base · Π f_i` | nothing intrinsic; priced per tier |
| **Additive-weight** | simplex quantities — employment allocation, color mix | `share_j = w_j / Σ w` | normalization, with no clamp |

Both commute, which is the point. And the second has a property worth naming:
**there is no clamp anywhere in it.** Normalization *is* the bound. That matters
because a clamp is exactly what let T-64's broken population logistic keep
scoring well — a bound that hides a fault rather than preventing one.

### 6.2 The state, and where it lives

Per **empire**, written only by tree cards (`Hyades_standing_layer_and_observation.md` §5):

| Field | Kind | Written by | Meaning |
|---|---|---|---|
| `eta_works` | multiplicative | Design | Infrastructure gained per kilotonne spent — *acquisition* efficiency |
| `cap_fab`, `cap_ext` | multiplicative | Design | per-planet **rate ceilings** — the asymptote |
| `half_fab`, `half_ext` | multiplicative | Design | Infrastructure at half the ceiling — the *knee* |
| `alloc_w[3]` | additive-weight | Doctrine | employment weights → `(w_ext, w_fab, w_ward)` |
| `mix_w[3]` | additive-weight | either | color weights → the works price split |

Per **planet**: one number, `infra` in kilotonnes (§1.3). Everything else is
derived. That is deliberate — per-planet standing state is per-planet
serialisation, per-planet desync surface and per-planet card scope, and none of
those is wanted yet.

### 6.3 The pipeline — base to price, base to rate

**Buying a work:**

```
price_kt   = infra_step_price(stock)            // cost ladder, T-61
           / eta_works                          // Design, multiplicative
price[c]   = price_kt · mix_w[c] / Σ mix_w      // color split, additive-weight
```

**Running the stock:**

```
u_e        = infra · alloc_w[e] / Σ alloc_w     // employment share of the stock
rate_e     = cap_e · u_e / (u_e + half_e)       // saturating, per planet
```

The rate curve is a Michaelis–Menten hyperbola, chosen because **its two
parameters are exactly the two axes the trees are meant to differ on**:

- `cap_e` is the **asymptote** — the highest rate this planet can ever reach.
  **Production raises it.** That is "the highest peak per planet".
- `half_e` is the **knee** — the investment at which you are halfway there, so
  the initial slope is `cap_e / half_e`. **Growth and Expansion lower it.** That
  is "better efficiency per kilotonne invested".

One curve, two knobs, and the tall/wide axis falls out rather than being imposed.
A Production world climbs slowly toward a distant ceiling; an Expansion world
reaches most of a nearer ceiling almost at once.

> **Amended by §4.3a: `rate_e` here is fabrication and warding.** Extraction
> saturates through §4.3's crowding law instead, because that law carries the
> deposit term `N(S)` and this one does not — an MM extraction curve would make
> crowding identical on every rock, which is the fault §4.2 exists to correct.
> `cap_ext` and `half_ext` keep their tree meanings; §4.3a says where they land.
> The engine ships the MM form for extraction today (T-74) and §4.3a is T-71.

**The ceiling is per *planet*, and the empire total is not capped.** An empire
scales by holding more worlds, which is why Expansion's cheap, low-ceiling works
are a strategy and not a handicap.

> ~~"and why `slips` (§3.2) growing linearly in `F` does not contradict a bounded
> `F`: the bound is per yard, and an empire has many yards."~~ **Withdrawn — it
> is a non-sequitur (R-O88).** §3.2's claim is about **one center's berth
> count**; "an empire has many yards" is about the **empire total**. The two
> sentences are not about the same quantity, and the reconciliation they
> appeared to perform did not happen.
>
> **Resolved by denomination instead.** `cap_e` for fabrication is now the
> ceiling **one berth** can reach, not one planet: `berth_rate = cap · u/(u +
> half)`, and a planet's total is `slips × berth_rate`, unbounded in the stock.
> Every word of this section's reading of `cap` and `half` survives — Production
> raises the ceiling, Growth and Expansion lower the knee — it is simply a
> statement about a berth. §5.3's table then reads directly: **Production buys
> fast berths, Expansion buys many slow ones.** See §6.19b.

### 6.4 Why a card cannot be a discount

`eta_works` is multiplicative on the **total**; `mix_w` is a **share** of that
total. So a mix card moves which colors the bill lands in and cannot change what
it sums to, and an efficiency card changes the bill without touching its
composition. **The two are orthogonal by construction rather than by discipline**,
which is what makes §5.4's rule ("move the mix, never lower the total")
enforceable in a type rather than in review.

### 6.5 The acceptance test

**Commutativity, as a property test in the engine, not a claim in this document.**
For any set of cards and any permutation of it, the resulting
`(eta_works, cap_*, half_*, alloc_w, mix_w)` must be **bit-identical** — not
approximately equal. Floating-point multiplication and addition are *not*
associative, so this is a real constraint on implementation and not a formality:

- **accumulate weights and factors in a canonical order** — by `CardId`, not by
  play order — so the arithmetic itself is order-independent, not merely the
  algebra;
- which means the state is a **multiset of played cards folded in card order**,
  and never a running product mutated at play time.

That is the same lesson as `holdings_centroid` (`AGENTS.md` §4): a running total
accumulates in event order, a recomputed fold accumulates in a canonical order,
and only the second is reproducible. **R-IND4** is this test; it is cheap, and it
must exist before the second industrial card does.

### 6.6 Worked example — three cards, six orders, one answer

An empire plays a Production Design card (`cap_fab ×2`, `mix_w` +3 Yellow), a
Growth Design card (`half_fab ×0.5`, `mix_w` +2 Cyan), and a Doctrine card
(`alloc_w` +4 fabrication). Base `cap_fab = 1.0 kt/yr`, `half_fab = 2.0 kt`,
`mix_w = (1,1,1)`, `alloc_w = (1,1,1)`.

Folded in `CardId` order, whatever order they were *played*:

```
cap_fab   = 1.0 × 2      = 2.0 kt/yr
half_fab  = 2.0 × 0.5    = 1.0 kt
mix_w     = (1+2, 1, 1+3) = (3, 1, 4)  → C 37.5%, M 12.5%, Y 50%
alloc_w   = (1, 1+4, 1)   = (1, 5, 1)  → ext 14.3%, fab 71.4%, ward 14.3%
```

A planet holding `infra = 3.0 kt` fabricates at
`u_fab = 3.0 × 0.714 = 2.14 kt`, so `rate = 2.0 × 2.14/(2.14+1.0) = 1.36 kt/yr` —
enough for **14 slips** at `F_slip = 0.1`, and a General hull in
`2.0 + 1.0/(1.36/14) = 12.3 yr`. Note the last number: fourteen berths and the
big hull is *still* a twelve-year commitment (§3.2). Industry bought width, not
speed, exactly as intended.

### 6.7 The build order — a plan for landing the layering

Seven stages. **Each one is measurable on its own**, and the order is chosen so
that every stage before the last is either behavior-neutral or has a predicted
sign with a known guard. The guard throughout is `examples/colony_years`, held to
the decimal where a stage claims to be neutral.

| # | Stage | Behavior | Guard | T-code |
|---|---|---|---|---|
| 1 | **`K` loses its infra term** | changes; hulls seed to the world's ceiling | measure, do not predict | T-67 |
| 2 | **`t_build` tracks hull mass** | changes; predicted **up** | colony-years | T-68 |
| 3 | **Infrastructure stored as kilotonnes** | **neutral — measured, bit-identical** (§6.8) | colony-years | T-70 |
| 4 | **`Works` struct + the fold** | **neutral** — nothing reads it yet | bit-identical | T-75a |
| 5 | **Price reads `eta_works` and `mix_w`** | **changes — deepening −94.5%** (§6.9) | colony-years | T-73 |
| 6 | **Rates read the allocation and the curve** | changes; the ramp switches on | colony-years | T-71, T-74 |
| 7 | **Slips** | changes; predicted **up** | colony-years | T-69 |

Stages 3–5 are the layering proper, and they are deliberately **inert**: the
`Works` state exists, the fold runs, the pipeline reads it — and with no cards
played the coefficients are `1.0` and the weights are `(1,1,1)`, so every number
comes out where it was. **That is the whole trick.** A layering system that lands
neutral can be verified against a bit-identical bed, and only then switched on.

**Stage 4 in detail, because it is the one with a trap.**

```rust
/// Folded from the played-card multiset in *CardId* order — never mutated at
/// play time. Float multiplication is not associative, so a running product
/// accumulated in play order is a desync waiting for two clients to differ on
/// the order two simultaneous cards resolved in.
struct Works {
    eta_works: f64,          // multiplicative, base 1.0
    cap: [f64; 3],           // per employment, multiplicative, base 1.0
    half: [f64; 3],          // per employment, multiplicative, base 1.0
    alloc_w: [f64; 3],       // additive weights, base (1,1,1)
    mix_w: [f64; 3],         // additive weights, base (1,1,1)
}
```

The trap is the one `holdings_centroid` already taught (`AGENTS.md` §4): **a
running total accumulates in event order and a recomputed fold accumulates in a
canonical order, and only the second is reproducible.** Playing cards A then B
must give bit-identical state to B then A, which for floats means the fold has to
*sort* — it cannot simply apply each card as it resolves. Recomputing on each
card play is `O(cards played)` on a list that reaches maybe a few dozen entries
per empire per game, and it runs on a round barrier rather than in an entity
loop, so the cost is irrelevant and the reproducibility is not.

**What to test, in the order the stages land:**

1. `works_fold_is_order_independent` — the R-IND4 property test. Every
   permutation of a card multiset gives **bit-identical** `Works`. This is the
   acceptance test for the whole section and it is written at stage 4, before any
   card exists that would make it fail.
2. `identity_works_reproduces_the_bed` — with no cards played, colony-years is
   unchanged to the decimal. Guards stages 3–5.
3. `a_mix_card_cannot_change_the_total` — for any `mix_w`, `Σ price[c]` equals
   `price_kt`. This is §6.4 as an assertion rather than a promise.
4. `the_rate_curve_saturates_and_is_monotone` — `rate(u)` rises with `u`, never
   exceeds `cap`, and reaches `cap/2` at `u = half`. Cheap, and it pins the two
   knobs to their stated meanings so a later retune cannot quietly swap them.
5. `an_allocation_cannot_exceed_the_stock` — `Σ u_e == infra` for every weight
   vector, including degenerate ones. Normalization is the bound (§6.1); this is
   what proves no clamp crept in.

**Two things deliberately *not* in the plan.** No card content — the stages build
the surface cards will write to, and the first industrial card comes after the
property test, not before. And no coefficient tuning: **R-IND3's numbers are a
Monte-Carlo question and every value in §6.2 ships at identity**, so stage 6 is
measuring whether the *shape* behaves before anyone argues about magnitudes.

### 6.8 Two of the three "inert" stages are not inert, and the reason is in the code

§6.7 predicted stages 3 and 5 would be **bit-identical** against the shipped bed.
Reading the engine before building on that prediction says otherwise, in both
cases for a reason that is structural rather than a bug to be fixed.

**Stage 3 (T-70) was predicted non-neutral, and it came out bit-identical. The
prediction was wrong and the reason is worth more than the number.**

The arithmetic half of the argument was right: infrastructure was a `Band` and an
upgrade was `infra.up(1.0)`, exact addition in Band space; stored as the minerals
standing in it, an upgrade becomes `infra = infra_price_at_band(n + 1)` and the whole Band
comes back through a `ln`. Those two really do disagree in the last bits.

The conclusion did not follow, because it assumed `BaselineAutopilot::rank` reads
infrastructure. **It does not** — `rank` scores `k_potential`, minerals and
position. Checking that took one grep and was skipped.

**Infrastructure reaches every live decision through an integer**, so a `1e-12`
difference is washed out before it can move anything:

- `infra_band_of` **rounds**, and every pricing path is built on it —
  `infra_step_price`, `mineral_pressure_of`.
- The one continuous reader is `deepen_headroom = k_potential − infra`, and
  that branch is **cold at the shipped `reinvest_bias = 0.5`** — R-O68 first
  measured it dead on a units fault, and closing that fault (§6.18) left it cold
  for a *price* reason instead (R-O85). The crossover sits at `b` between 0.96
  and 0.98, so the reader is live in principle and never consulted in practice.

Measured on the guard (`examples/colony_years`, 3 seats, 4,000 yr): seed 1
**10,558,680.0 → 10,558,680.0** and seed 7 **10,474,864.5 → 10,474,864.5**,
colonies and first-founding identical. Pinned by
`infrastructure_reaches_every_decision_through_an_integer`, which asserts the two
representations disagree in the Band and agree in the whole Band — so if a future
change makes a *continuous* reader of infrastructure live, the test fails and
points at the reason. It survived R-O68's own fix — `examples/deepen_census`
reports the whole run bit-identical below `b = 0.96` — and it is what will fail
if R-O85 ever prices the whole Bands low enough for that reader to start deciding.

**One real difference, found by that test rather than by reasoning.** Past the
top playable whole Band the old Band climbed without limit — `up(1.0)` on a position
has no ceiling — while the stock saturates, because the ladder does. It is
invisible in play because deepening is gated on `infra < k_potential` and
`k_potential = min(hab, bio_max)` cannot exceed the top whole Band. It is also the
better behavior: an infrastructure Band above `Band IV` was a number with no
meaning.

### 6.9 T-73 measured — the constraint landed before its relief valve

**Colony-years went up** — seed 1 `10,558,680 → 10,606,309` (+0.451%), seed 7
`10,474,864.5 → 10,583,150.3` (+1.034%), colonies and first-founding identical.
A new *constraint* improving the bed is not a result to bank, so it was ablated.

**Keeping the per-color gate and restoring proportional payment reproduces the
whole run bit-identically**, on both seeds. So the payment scheme contributes
nothing, and the entire effect is the **gate**. Instrumented (`examples/bank_mix`,
seed 1, 800 yr):

| | infrastructure builds | hull builds |
|---|---|---|
| pre-T-73 | 1,032 | 13,639 |
| T-73 | **57** | **21,098** |

**Deepening fell 94.5%.** The +1% is not color billing paying off; it is a
deepen→expand reallocation on a bed where `k_high` binds the total, so minerals
denied to infrastructure buy hulls and worlds are taken earlier.

**The mechanism is the field, not the bill.** T-62 made the mineral field
log-normal **per color**, so a center's bank is dominated by one color with
traces of the others — measured at t=800, **1,494 of 1,515 non-empty banks are
skewed**, one holding `C 477.2 / M 0.0095 / Y 1.04`. A bill that names all three
colors is unpayable there whatever the ratio: `1:1:1`, Floor `5:4:3` and Peak
`4:2:1` all demand every color, and only a Sole `1:0:0` work matching the
dominant color is affordable.

**So the constraint is right and it arrived before the thing that answers it.**
§5.3 promises every archetype an alternative route, and design law #13 requires
one — but *all four* ratio points in §5.1 need all three colors, so on this
field the promise is not kept by the ratios. What keeps it is **getting the
colors you lack**, and that is §8.1's whole subject: refined mass traverses real
space, on hulls. The engine has freight — `most_needed_center` routes ore by
mineral *pressure* — and **no color term at all**.

That is the same shape as λ, the largest single ratification in this project's
history: freighter routing had no distance component, and adding the missing term
took coverage 14.4% → 38.3%. **Before tuning R-IND3's coefficients, add the
missing term** (**T-81**): route freight by what a center's *bill* needs, not by
how broke it is overall.

### 6.10 The default mix is `3:2:1` Y:C:M, and Sole is an asymptote (R-IND15 resolved)

**Ratified by the author.** The works default is the §5.1 *Default* point
`3:2:1`, assigned **Yellow : Cyan : Magenta** — `WORKS_MIX_DEFAULT`, stored in
`Basic` order as `[2, 1, 3]`, normalizing to `C 0.333 / M 0.167 / Y 0.500`.

Yellow-primary because **Production is Yellow** (`Hyades_galaxy_and_autopilot.md`
§4.8), so the ordinary cost of developing any world already leans toward the
color one tree is about, and every empire feels the pull of a color it may not
hold. The `(1,1,1)` the first implementation shipped was a placeholder and was
wrong on the spec's own terms: §5.1 says a works ratio is *"never a true
1:1:1"*.

**`1:0:0` is reachable only by deep Production cards, and that needs no
mechanism.** The author's ruling is that Sole sits several layers into the
Production tree — and it falls straight out of `mix_w` being an **additive
weight**. A card adding `k` to Yellow moves the share to `(3 + k) / (6 + k)`:

| added Yellow weight | Yellow share |
|---|---|
| 0 (default) | 0.500 |
| +3 | 0.667 |
| +9 | 0.800 |
| +24 | 0.900 |
| +54 | 0.950 |

Diminishing returns are steep and the limit is never attained. **So "Sole" is
the deep end of a ladder rather than a discrete state**, which is exactly the
behavior the ruling asks for, with no gate, no special case and nothing to
enforce. How much weight one deep Production card adds — and therefore how many
layers "deep" means — is **R-IND16**, open.

### 6.11 T-81 — freight routes by color

`most_needed_center` scored need on a **total**: how far a center was from
affording its next whole Band, with no color term at all. §6.9 measured what that
cost once bills became color-payable. The routing score is now

```text
deficit[c] = max(0, works_bill[c] − bank[c])
relief     = Σ_c min(cargo[c], deficit[c]) / Σ_c cargo[c]
score      = relief · exp(−λ · t_transit)
```

so a hauler carrying Yellow goes where Yellow is what is missing.

**It replaces `mineral_pressure_of` in the score rather than multiplying it.**
The two ask the same question at different resolutions — *how far is this center
from affording its next whole Band*, on a total versus per color — and multiplying
would double-count. `mineral_pressure_of` survives for the deepen/expand
decision, where a total is what a center weighs.

Both terms are dimensionless fractions in `[0, 1]`, deliberately: R-O68 is this
project's standing lesson on what a mixed-unit comparison does to a branch — a
Band difference against an unbounded score, a constant absorbing the mismatch,
and a path that could never fire. *(Closed at §6.18; the lesson stands, and its
sequel is that fixing the units revealed the branch was cold on its merits.)*

**Degenerate case, stated rather than discovered:** a center that can already pay
every color of its next bill scores `0`, and if every center can, the choice
falls to the entity-id tie-break. That is what the pressure formula already did
when nothing was short, so it is not new behavior.

#### T-81 measured — it does not work, and it is counterproductive

| | infrastructure builds | banks skewed |
|---|---|---|
| pre-T-73 | 1,032 | — |
| T-73 | 57 | 1,494 / 1,515 |
| **T-73 + T-81 + `3:2:1`** | **31** | **1,533 / 1,551** |

Bank composition did not move, and deepening fell further. **Two mechanisms,
both measured.**

**The supply is single-colored.** `examples/bank_mix` measures every mineral
source: **6,725 sources, mean dominant-color share 0.789**, with **38% of
sources ≥95% one color** and 57% ≥80%.

| dominant share | sources |
|---|---|
| <40% | 427 |
| 40–60% | 1,160 |
| 60–80% | 1,315 |
| 80–95% | 1,267 |
| **≥95%** | **2,556** |

That is T-62 being taken seriously — each color is an independent Gaussian over
Bands, so in kilotons one dominates a rock by orders of magnitude — and
`MineralField::extract` takes proportionally, so a **freighter's cargo inherits
the skew**. No routing rule over single-colored cargoes can assemble a
three-colored bank.

**And routing by color-need anti-concentrates, which is why it made things
worse.** Paying a three-color bill requires ore to **converge** on one center.
`relief` sends each color to wherever *that color* is scarcest — by
construction a different center for each color. Before T-81 every hauler went to
the neediest center by total, so ore accumulated somewhere it could eventually
hold all three. Scattering it by color is the opposite of what the bill needs.

**The corrected formulation, and the denominator is the whole of it.** Score the
*completion of the bill*, not the relief of one color:

```text
short_before = Σ_c max(0, bill[c] − bank[c])
short_after  = Σ_c max(0, short_before[c] − cargo[c])
completion   = (short_before − short_after) / short_before   · exp(−λ·t)
```

**Divide by what is left to find, not by the bill.** The first written form of
R-IND17 used `Σ bill` and it does not concentrate — worked on paper before
implementing, per `AGENTS.md`'s rule about probing a scaling relationship first:

| destination, given a Yellow cargo | `÷ Σ bill` | `÷ short_before` |
|---|---|---|
| needs only Yellow | 0.500 | **1.000** |
| needs Yellow and Magenta | 0.500 | 0.750 |
| needs everything | 0.500 | 0.500 |
| needs only Magenta | 0.000 | 0.000 |

`÷ Σ bill` ties the nearly-payable center with the empty one — both absorb the
same absolute shortfall — so it reproduces exactly the scattering it was written
to fix. `÷ short_before` puts the center that this cargo *finishes* at `1.0`, so
ore concentrates where it can actually be spent. **R-IND17** (landed, then
**superseded** — see below).

**`RATIFIED` (the author's ruling) — freight is routed by demand price.** A
hauler takes what it carries to the center where it is worth most at that
center's demand prices, discounted by the voyage: `exp(−λ·t) · Σ_c
min(cargo_c, want_c) · wtp_c` (and the same for supers and apex), `want` the
color deficit against the next bill and `wtp` the Exchange bid price
(`willingness_to_pay`). At a pile the buyer is priced **before** the load, on
the pile, and the hold is loaded for it; a cargo worth nothing anywhere goes to
the hauler's home center. *Superseded:* R-IND17's completion score, under
which an empty hold closed nothing anywhere, a tie-break by entity id sent it to
a colony (homeworlds are generated last), and loading for that colony left it
empty again — a loop that left a homeworld with no income for 150 years and was
the main cause of the spread between empires (appendix §D.38).
`a_hauler_routes_to_the_color_that_is_missing` asserts the demand rule.

> **A note on the guard, which is about method rather than industry.**
> Colony-years tracks deepening **inversely, on both seeds**, across four
> landings:
>
> | | infra builds | seed 1 | seed 7 |
> |---|---|---|---|
> | pre-works | 1,032 | 10,558,680 | 10,474,865 |
> | T-73 | 57 | 10,606,309 | 10,583,150 |
> | T-81 | 31 | **10,633,441** | **10,599,130** |
> | R-IND17 | 66 | 10,582,211 | 10,546,759 |
>
> It peaks exactly where development is most broken, and **falls when R-IND17
> restores some** — which was predicted before the run and is what makes this an
> account rather than a pattern.
> It rose *because* development was being switched off: minerals denied to
> infrastructure buy hulls, and on a `k_high`-bound bed that takes worlds
> earlier. **The guard was rewarding the breakage.**
>
> `Hyades_trees_and_card_value.md` §2 says why: colony-years is **Expansion's**
> objective. The objective for an industry change is Growth's **work-years**,
> which would have flagged T-73 on the day it landed instead of three commits
> later through a build-mix census. The six-objective work is not only for card
> balance — it is what engine changes should be guarded against too.

#### R-IND17 measured — real, partial, and it settles the design question

| | infrastructure builds | banks skewed |
|---|---|---|
| pre-T-73 | **1,032** | — |
| T-73 | 57 | 1,494 / 1,515 (98.6%) |
| T-73 + T-81 (relief) | 31 | 1,533 / 1,551 (98.8%) |
| T-73 + **R-IND17** (completion) | **66** | 1,366 / 1,391 (98.2%) |

**The concentration argument is validated directionally**: 31 → 66 against T-81's
relief term, and 57 → 66 against no color routing at all. Scoring the delivery
that *finishes* a bill really does assemble more payable bills than scoring the
delivery that relieves the scarcest color.

**And it recovers about 6% of what T-73 cost.** 66 against 1,032. Bank
composition barely moved — 98.8% → 98.2% skewed — which is the expected shape:
R-IND17 routes the same single-colored cargoes *better*, it does not make them
diverse. The supply constraint dominates and no routing rule can lift it.

**So the design question is settled by measurement rather than argument: a
color-payable works bill cannot be made to work by freight alone on this
field.** It needs the relief valves the spec already names and the engine does
not have — the **Exchange** (§8.1, T-77) for buying colors from empires that
have them, and design law #1's **counter-graph**, where each tree's dominant super is the
general key (Red only in Red-dominant trees; technology §3.1), for substituting. Until one exists, T-73 is a constraint with no answer, and
§6.7's plan for stages 3–5 to land **inert** is not being met by stage 5.

**Recommendation, not yet actioned:** gate the color bill behind a `SimConfig`
flag defaulting **off**, so the works layer lands inert as §6.7 intended and
switches on with T-77. The mechanism, its tests and this measurement all stay;
only the default changes.

**What this does not fix, and should not be asked to.** Even perfect internal
routing cannot give an empire a color its own ground does not hold. That is
`§8.1`'s subject and the Exchange's job (T-77), and design law #1's counter-graph
— the dominant super of each tree as its general key — is the other half. **T-81's premise was that freight
could answer the color constraint on its own; that premise is now measured
false.**

---

**Stage 5 (T-73) changes a mechanic at identity, and that mechanic is the
point.** `Minerals::try_spend_total` debits an empire's bank **proportional to
holdings**. A works bill split by `mix_w` demands *specific colors*, and at
identity `(1,1,1)` that is equal thirds — which is not proportional-to-holdings
for any bank that is not already even. So there is no coefficient setting at
which the color split reproduces the current behavior, because the current
behavior has no color split at all.

That is not a defect in the plan; it is §5.1 arriving. *"This is the mechanism
that makes the galaxy's mineral distribution bite on development"* — the bite is
precisely the difference between "spend from the bank in proportion to what is
in it" and "pay this bill in these colors". A Yellow-poor empire noticing that
it cannot afford the Production route **is the feature**, and it cannot be
delivered by a change that leaves spending untouched.

**What to carry forward, and it is not about works.** A stage plan that labels
work "neutral" is making a claim about code, and the claim is checkable *before*
the work starts. Two of three were wrong here, and both were visible in ten
minutes of reading — one in an arithmetic identity, one in a single function.
**Check a neutrality claim against the code that would have to be neutral, not
against the description of the change.**

### 6.12 T-74 measured — the curve landed, and the two seeds disagree

`fabrication_rate` and `extraction_rate` now read the infrastructure stock
through §2's Michaelis–Menten curve instead of a flat constant:

```
rate(u) = cap · u / (u + half),     u = infra · alloc_share(employment)
```

with `cap` the asymptote a Production card raises and `half` the knee a
Growth or Expansion card lowers. **The anchor is what makes it a pivot rather
than a retune**: `fab_cap` and `ext_cap` are set to exactly twice the flat
constants they replace, and `works_knee` is one whole Band's price split three ways,
so a **whole Band-I center under default doctrine sits exactly on the knee and
fabricates and mines at precisely the rates that shipped**. Nothing below or
above whole Band I did before; everything does now.

Measured on `examples/work_years`, 3 seats, 4,000 yr, against the immediately
preceding commit:

| | work-years | colony-years | final works | colonies |
|---|---|---|---|---|
| seed 1, before | 1,366,140.0 | 10,593,850 | 426.80 | 3,340 |
| seed 1, after | **1,385,302.5** (+1.40%) | 10,717,850 (+1.17%) | 429.50 | 3,340 |
| seed 7, before | 1,596,222.5 | 10,558,625 | 502.70 | 3,349 |
| seed 7, after | **1,446,100.0** (−9.41%) | 10,688,675 (+1.23%) | 449.40 | 3,349 |

**The seeds disagree on Growth's objective and agree on everybody else's**, and
that is the finding rather than the mean of the two. Colony count is identical
on both seeds — the bed is `k_high`-bound, so it would be — and colony-years
rises ~1.2% on both. Work-years is the only metric that splits, and it splits
hard.

**This is not ratified and no number here should be quoted as a result.** Two
seeds cannot separate a −9.41% treatment effect from seed noise on a bed whose
four-seed spread is routinely wider than that (`AGENTS.md` §2), and the standard
CRN bed is four seeds for exactly this reason. What the pair does establish is
the *sign structure*: the change is a **reallocation, not a gain** — the same
deepen-versus-expand trade R-O66 and §6.9 both landed on, now visible as one
metric falling while the other rises on the same run. `final works` moving
502.7 → 449.4 on seed 7 with colony-years up says the industry that was not
built became colonies.

**Open, and it is T-78's job**: run the four-seed bed and decide whether the
curve costs Growth anything real. Until then `fab_cap = 0.2` and
`ext_cap = 0.30` are **placeholders anchored to the flat constants**, not tuned
values — the anchor is the ratified part, the asymptote is not.

### 6.12a T-69 — concurrency has to be *spent*, not merely bought

`slips(F)` gives a yard more berths as its fabrication throughput rises, and
`build_time` divides that throughput among them. The first implementation did
exactly that and **committed one build per decision anyway.**

That combination is strictly worse than having no slips at all, and the way it
is worse is instructive: the extra berths sat idle while the one in use ran at
`F/slips` instead of `F`. All of concurrency's cost, none of its benefit. It
would have measured as a clean regression, on the correct guard, with a
completely wrong mechanism available to explain it — "slips slow a yard down"
is true of that code and false of the design.

`sys_build_decision` now **fills every free berth** before returning, and
`a_rich_yard_fills_every_berth_it_has_in_one_decision` pins it against `slips`
rather than against the number two, so the assertion survives a ratification of
`fab_cap` or `slip_throughput`.

**Measured** (`examples/work_years`, 3 seats, 4,000 yr, against T-74):

| | work-years | colony-years | final works | colonies |
|---|---|---|---|---|
| seed 1, before | 1,385,302.5 | 10,717,850 | 429.50 | 3,340 |
| seed 1, after | **1,450,642.5** (+4.72%) | 10,921,700 (+1.90%) | 441.30 | 3,340 |
| seed 7, before | 1,446,100.0 | 10,688,675 | 449.40 | 3,349 |
| seed 7, after | **1,620,105.0** (+12.03%) | 10,925,525 (+2.21%) | 494.60 | 3,349 |

**Both seeds up on both metrics**, which is what §6.7 stage 7 predicted, and the
two metrics agreeing is the part worth noting — §6.12's T-74 pair disagreed, and
the guard-inversion §6.9 documented is precisely a case of one rising while the
other falls. Colony *count* is identical on both seeds because the bed is
`k_high`-bound; the gain is entirely in *when*, which is what work-years and
colony-years are for on a saturated bed.

Two seeds is still not a ratification. What is solid here is the direction and
the mechanism, both of which were stated before the run.

**The delta is slips and nothing else, by ablation.** Forcing `slips ≡ 1` with
everything else in the commit in place reproduces the pre-T-69 numbers
**bit-for-bit** — 1,385,302.5 and 1,446,100.0 work-years, 10,717,850 and
10,688,675 colony-years — so the berth bookkeeping, the `Vec` of completion
times and the fill loop are all inert at one berth, and the gain is not some
other line in the change. `AGENTS.md` §2 puts ablation first among the three
kinds of proof; this is the cheap version of it, and it also rules out the
awkward possibility that a refactor moved the bed by accident.

**It costs ~25% of throughput, and for once that is not entity count.**

| | vehicles | yr/s | margin vs T-24's floor |
|---|---|---|---|
| `slips ≡ 1`, seed 1 | 24,470 | 9.7 | 3.9x |
| T-69, seed 1 | 25,523 | **7.3** | 2.9x |
| `slips ≡ 1`, seed 7 | 25,984 | 9.0 | 3.6x |
| T-69, seed 7 | **25,200** | **6.6** | 2.6x |

Seed 7 carries **fewer** vehicles under T-69 and is 27% slower, which forecloses
the usual explanation. Entity count is the first-order cost in this engine and
it did not move; what moved is **decision count** — every commit now schedules
its own `BuildDecision`, so a yard running `k` berths raises `k` events where it
raised one, and the fill loop re-runs the candidate scan per berth. That the
vehicle count *fell* while work-years rose is the same trade the table above
shows from the other side: a yard with spare berths buys the infrastructure it
could not previously fit in.

At 3 seats / 4 kyr the margin is **2.6x**, and T-24's degradation is superlinear
in duration, so the 12-seat x 8-kyr corner is now firmly under the floor on any
extrapolation. That corner has still never been measured and extrapolating it
again would be the fourth time that table was wrong about a number nobody ran:
**T-66 is the next engine job**, and its first step is the measurement.

**Where the gain actually comes from is `t_lead`, not `F`.** Aggregate
throughput is unchanged by construction — `slips · (F/slips) = F` — so if the
mass term were the whole story, slips would be exactly neutral. It is not,
because the **lead time is per-build and is not divided**. At the T-74 anchor a
whole Band-I yard runs two berths at `F_slip/2`:

| | one build at a time | two berths |
|---|---|---|
| `t_build`, Limited hull | 2.2 yr | 2.4 yr |
| hulls per year | 0.455 | **0.833** |

So a yard turns each hull around *slightly slower* and produces them **1.8x
faster**, and the whole of that is `t_lead` being amortized across berths rather
than paid serially. That is the mechanism, it is arithmetic rather than a
hypothesis, and it predicts the effect vanishes for large hulls — where the mass
term dominates the lead time — which is the design's "a General hull stays a
twelve-year commitment" (§3.2) arriving for free.

### 6.14 T-71 + T-72 measured — two of §4.5's three predictions, and the third was never crowding's to keep

§4.5 predicted **fewer, larger, closer** outposts. `examples/crew_census`,
3 seats, 4,000 yr, three configurations — the middle one is T-71 with crews
still a flat 3, i.e. the half-built state, kept deliberately because it is what
separates the law from the policy:

| seed 1 | sites worked | mean crew | max crew | ore/site | mean distance |
|---|---|---|---|---|---|
| T-69 (no crowding) | 2,494 | 5.97 | 9 | 6,491.4 kt | 66.74 ly |
| T-71 only (flat crews) | 2,494 | 8.03 | 9 | 6,424.5 kt | 71.75 ly |
| **T-71 + T-72** | **2,494** | **26.22** | **900** | **6,491.4 kt** | **59.95 ly** |

| seed 7 | sites worked | mean crew | max crew | ore/site | mean distance |
|---|---|---|---|---|---|
| T-69 (no crowding) | 2,516 | 5.50 | 9 | 4,680.5 kt | 61.12 ly |
| T-71 only (flat crews) | 2,516 | 7.73 | 9 | 4,646.2 kt | 69.28 ly |
| **T-71 + T-72** | **2,516** | **24.00** | **851** | **4,680.5 kt** | **58.38 ly** |

**Larger: yes.** Mean crew 4.4x, and the maximum goes 9 → 900 — the design's
"hundreds or thousands of miners at a high-value mining outpost", arriving for
the first time. The share of sites with more than one miner falls from 100% to
~89%, which is the *other* half of §4.3 showing up: a `Band I` pebble has one
vein, so it now correctly gets one hull.

**Closer: yes.** Mean distance from the working empire's homeworld falls 10.2%
and 4.5%. Concentration is what §4.5 said would give T-66 its lever.

**Fewer: no, and the reason is that it was never crowding's to deliver.** Site
count is **identical to the digit** in all three configurations, on both seeds.
Which rocks get worked is decided by `rank`, and neither the crowding law nor
the crew policy is an input to it — so §4.5's first prediction was about a
function neither change touches. **Amend §4.5 to "larger and closer"**; making
it *fewer* is a ranking change and belongs with T-66 rather than here.

**And ore per site returns to the baseline exactly** — 6,491.4 and 4,680.5 kt,
the same digits as T-69. That is not a coincidence and it is the best available
check on the whole change: a rock is a **finite stock** mined to
`density_floor`, so the total it yields cannot depend on how it was crewed.
§4.5 says this in words — "a bigger crew does not raise what a field yields in
total, it brings that total forward" — and the census confirms the arithmetic
held through both changes. Mass conservation (design law #11) has no exception
for mining.

**What T-71 alone bought was nothing, and it is worth keeping the row.** With
the law in and crews still flat, site count and ore/site are unmoved while mean
crew rises 35% and cross-player contention rises 33% (1,671 → 2,214 on seed 1).
Every crew is under-sized against a vein count spanning 1 to 1,000, so each one
works its rock more slowly, rocks stay unexhausted longer, and more hulls pile
onto the same sites for longer. **A pure cost with no compensating gain**, which
is exactly what §6.7's stage order predicts for a stage measured without its
successor — and why the two landed as one change. The first hypothesis for that
row was "the empire compensates by opening more sites"; the census refuted it in
one column, which is what a census is for.

### 6.15 The crew fraction cannot be ratified on this bed, and that is the finding

`miner_vein_fraction` shipped first at **0.3** — the value that gives a `Band II`
body T-57's ratified crew of three and a `Band IV` seam three hundred, i.e. the
design's "hundreds or thousands of miners at a high-value mining outpost". It
loses, decisively, on both objectives:

| | work-years | colony-years | vehicles |
|---|---|---|---|
| seed 1, T-69 | 1,450,642.5 | 10,921,700 | 25,523 |
| seed 1, `f = 0.3` | 1,295,800.0 (**−10.67%**) | 10,569,400 (−3.23%) | **83,826** (×3.28) |
| seed 7, T-69 | 1,620,105.0 | 10,925,525 | 25,200 |
| seed 7, `f = 0.3` | 1,250,405.0 (**−22.82%**) | 10,319,975 (−5.54%) | **74,998** (×2.98) |

**Both seeds, both metrics, and the mechanism is not in doubt** — §6.14's census
shows ore per site returning to the baseline *exactly*. A deposit is a finite
stock mined to `density_floor`, so a crew cannot raise what it yields; it can
only bring that yield **forward**. Crew is therefore bought at a cost linear in
hulls to buy a benefit that is purely a time shift, and crowding makes the trade
strictly worse than the law T-57 ratified under: three miners on a `Band III`
body now return `(3/100)^½ / (1/100)^½ = 1.73x` one miner's share, where the old
linear law returned `3x`.

**So the honest reading is not "mining is overpriced", it is "this bed cannot
value mining at all."** `examples/reach_limit` established that the binding
constraint on the standard bed is **`k_high`**, not the economy, and R-AC17
ruled minerals out specifically. Bringing ore forward is worth something only
where minerals are what you run out of. On a bed where they are not, the
objective-optimal crew is **one hull everywhere**, and ratifying `f` here would
ratify *"do not mine"* — a statement about the test bed, not about the design.
`AGENTS.md` §7 already says this in general form: **before tuning another
economic knob, check whether the thing being optimized is what is actually
scarce.**

**The sweep is monotone**, which is what settles it — every crew size tested is
worse than the one below, on both seeds and both metrics:

| `f` | max crew | vehicles (s1) | work-years s1 | work-years s7 | colony-years s1 | colony-years s7 |
|---|---|---|---|---|---|---|
| — (flat 3, T-69) | 9 | 25,523 | — | — | — | — |
| **0.07 (shipped)** | **204** | 37,706 | −1.00% | −6.26% | −0.97% | −2.30% |
| 0.3 | 900 | 83,826 | −10.67% | −22.82% | −3.23% | −5.54% |

There is no interior optimum to find: the objective's preferred crew is **one
hull on every rock**, because on this bed a crew buys only a time shift of a
resource the empire is not short of.

**Decision: `f = 0.07`, and it is a design call made against the metric, not
with it.** It gives a `Band IV` seam **204 miners where it had 9** — the
order-of-magnitude, richness-scaled crew this stage exists to make possible — at
a measured mean cost of **−3.6% work-years and −1.6% colony-years** on a bed that
provably cannot price the benefit. `f = 0.3` delivers the literal "hundreds or
thousands" and costs 10–23%; that is a larger bill than should be paid on
evidence this weak, and it is a decision for the author rather than for a
measurement that cannot see the other side of the ledger.

What is *not* a judgment call, and is the reason shipping anything here is
defensible: **ore per site is invariant to the digit** across the whole sweep
(§6.14). The crew redistributes when ore arrives; it cannot change how much
there is. So the worst case for a wrong `f` is a fleet sized wrong, not an
economy sized wrong.

**R-IND18 is narrowed, not answered.** What it needs is not more seeds but a
**different bed**: one where minerals bind. Two candidates, neither built — a
mineral-scarce galaxy configuration, or the 8-kyr multi-metric bed of
`Hyades_trees_and_card_value.md` §3, where Production's fleet-years objective
values hulls directly and would price a crew the way colony-years cannot.

### 6.16 T-87 — crew stops being a parameter, and the sign inverts

**Author's ruling: "miner crew count should not be a parameter but should fall
out of mineral demand. As the simulation shows, building mining outposts without
regard to mineral demand slows each tree's objectives."** §6.15 had already
measured that from the inside — the crew sweep was monotone in the wrong
direction and there was no interior optimum — and had shipped a compromise
value. The ruling replaces the value with a model.

**Both retired knobs were the same mistake twice.** `miners_per_outpost` (T-57,
a flat hull count) and `miner_vein_fraction` (T-72, a share of the rock) were
each a number someone had to choose against an objective that could not price
it. Neither had a term for the only thing that decides whether a mine is worth
opening: **whether anyone can spend what it produces.**

**The law.** Demand, in kilotons per year, is what the founding center can
consume and currently cannot get:

```
D = fabrication_rate(center) · mineral_pressure(center)
```

Both terms already existed and both already ran on this decision path.
`fabrication_rate` is the rate the yard turns minerals into mass — the only
sink that consumes ore — and `mineral_pressure` is `1.0` when the center is
broke for its next whole Band and `0.0` when it is comfortable. Supply is §4.3's law
read forwards, so the crew is that law inverted:

```
supply(n) = ε · S · (n/N)^β / T          kt/yr,  T = mining_tick_years
n*        = N · (D · T / (ε · S))^(1/β)   clamped to [1, N]
```

**The sign inverts, and that is the whole finding.** Deposit mass grows as
`N^{3/2}` while the demand target does not grow at all, so `n*` **falls** as the
body gets richer — a rich rock meets the same demand with fewer hands. Under a
flat count the crew was richness-blind; under a vein fraction it *rose* with
richness. Both were backwards, and §6.15's monotone loss is what that costs.

**Measured** (3 seats, 4,000 yr), against the value T-87 replaces and against
the flat-3 bed before crowding landed:

| | work-years s1 | work-years s7 | colony-years s1 | colony-years s7 | vehicles s1 |
|---|---|---|---|---|---|
| T-69, flat crew of 3 | 1,450,642.5 | 1,620,105.0 | 10,921,700 | 10,925,525 | 25,523 |
| `f = 0.07` (T-72, shipped) | 1,436,087.5 | 1,518,692.5 | 10,816,000 | 10,673,925 | 37,706 |
| `f = 0.3` | 1,295,800.0 | 1,250,405.0 | 10,569,400 | 10,319,975 | 83,826 |
| **T-87, demand-derived** | **1,495,212.5** | **1,540,712.5** | **10,888,100** | **10,983,925** | **24,801** |

**It beats the value it replaces on every metric and every seed** — +4.12% and
+1.45% work-years, +0.67% and +2.90% colony-years — while carrying **34% fewer
vehicles**. Against the pre-crowding flat-3 bed it is a wash on work-years
(+3.07% / −4.90%, seeds disagreeing as they have throughout) and slightly ahead
on colony-years, with a smaller fleet on both seeds. **A parameter was deleted
and nothing got worse**, which is the outcome that justifies a model change over
a retuning.

**The census says why, and one column changed character.**

| seed 1 | sites | mean crew | max crew | ore/site | distance |
|---|---|---|---|---|---|
| T-69, flat 3 | 2,494 | 5.97 | 9 | 6,491.4 kt | 66.74 ly |
| `f = 0.07` | 2,494 | 7.46 | 204 | 6,491.4 kt | 63.20 ly |
| **T-87** | 2,494 | **2.95** | **12** | **5,818.9 kt** | 70.78 ly |

Mean crew is now **below the flat 3 it replaced**, and the maximum is 12 rather
than 204: demand-driven sizing says almost every rock wants one or two hulls,
because one miner on a rich seam already lifts orders of magnitude more than a
whole Band-I yard can absorb.

**And ore per site stops being invariant.** It was 6,491.4 kt to the digit
across T-69, T-71 and T-72 — every worked rock was mined to `density_floor`, so
the total could not depend on crewing. At 5,818.9 it is not: **the empire now
leaves ore in the ground it has no use for.** That is not a leak, it is the
mechanism working. A finite stock mined by a crew sized to demand is a stock
that stops being mined when demand stops.

**R-IND20, open: demand is read at the founding center, not empire-wide.** An
outpost feeds the whole empire through freight, so the correct demand is the
empire's unmet total. That is an `O(planets)` scan on a decision path
(`AGENTS.md` §4) and would need the `holdings_centroid` memo treatment. The
center that pays for the pair is the defensible local proxy; the difference is
what R-IND20 is for.

**R-IND18 is closed as a crew question and survives as a rate question.** There
is no crew magnitude left to ratify. `ε`, `β` and `veins_per_band` are still
placeholders, and §6.15's point stands about which bed could price them — but
they now set *how fast a given crew works*, not *how many hulls to buy*, which
is a much smaller blast radius.

### 6.13 T-75b — the write path, and why it lands before any card uses it

`CardEffect::WriteWorks(WorksWrite)` is the card layer's entry into §6.2's state.
Two components per empire:

| Component | What it holds |
|---|---|
| `works_writes` | the multiset — every `(CardId, WorksWrite)` this empire has played |
| `works` | the **fold** of that multiset, in `CardId` order |

A play appends to the first and re-derives the second. It never multiplies a
coefficient into the live state, and the reason is §6.5's: a running product
accumulates in **play** order, and float multiplication is not associative, so
two empires holding the same cards would hold state differing in its last bits.
That is a desync, not a rounding difference — and it is invisible to a test of
the fold alone, because a broken `apply_card_effect` can bypass the fold
entirely while every fold test still passes. So the property is asserted on the
state *the simulation reads*:
`playing_works_cards_in_any_order_leaves_the_same_empire_state` plays six cards
in five permutations and compares `to_bits()`.

**No tier-0 card carries the effect yet, deliberately.** The eighteen tier-0
cards are the balance scaffolding every measurement so far has run against;
reassigning one to a works effect changes what those measurements measured.
`no_tier0_card_writes_works_yet_and_that_is_on_purpose` pins the count at zero,
so the first works card is a change that has to edit a number rather than one
that slips in. That also keeps the layering **inert** in §6.7's sense: the state
exists, the fold runs, the pipeline reads it, and with nothing played every
coefficient is `1.0`.

**R-IND4 is now satisfied at both levels** — `cards::works_fold_is_order_independent`
on the algebra, and the engine test above on the state — and §6.5's requirement
that it exist *before the second industrial card* is met with room to spare,
since the first one does not exist either.

---

---

### 6.17 The ore is idle because Doctrine never asks for it — not because nothing wants it

**This section replaces a wrong conclusion, and the correction is the useful
part.** The first version measured that 91–98% of held ore sits idle while unmet
demand is ~1/1000 of the pile, and concluded *the mineral economy has no demand
side*. **The author rejected that and was right:** "there's uses for minerals but
the Doctrine needs to shift to demand them."

**Measured** (`examples/infra_ceiling`, 600 planets / 1,500 yr):

| | seed 1 | seed 7 |
|---|---|---|
| mean infrastructure | **Band 1.051** | **Band 1.047** |
| mean ceiling `k` | **Band 3.595** | **Band 3.611** |
| colonies **at** their ceiling | **0 (0.0%)** | **0 (0.0%)** |
| unbuilt headroom across the empire | **756 Bands** | **769 Bands** |
| banked ore available to build it | 19,619 kt | 57,464 kt |
| survey coverage | 100% per player | 100% per player |

**Colonies sit at 29% of their own ceiling and not one is capped.** The sink is
not missing; it is 756 Bands wide and the empire is standing next to it holding
the money. Survey is saturated, so scouts are not a sink either — both of the
obvious uses are checked, and one of them is wide open.

**Why the first measurement missed it, and it is the artifact list's oldest
shape.** `unmet_color_demand` sums `color_deficit`, which is the shortfall
against a center's **next whole Band only**. A center that can afford its next whole Band
reports **zero demand** — even with three more Bands of headroom above it. So the
metric measured *demand the policy had already decided to express*, and the
policy expresses almost none. **A metric that reads a decision's output cannot
tell you what the decision declined to ask for.**

#### The mechanism, and both sides of it are now measured (R-O68 closed)

`production_choice` preferred depth when `b · deepen_headroom ≥ (1 − b) · score`.
At the shipped `reinvest_bias = 0.5` that reduced to **`headroom ≥ score`** — and
the two sides were in different units, which is the fault R-O68 named:

| side | what it is | measured |
|---|---|---|
| `deepen_headroom` | a **Band difference**, bounded by 4 | mean **2.55** (3.60 − 1.05) |
| `score` | `rank`'s **unbounded weighted score** | p05 4.40 / median **6.17** / max 12.16 |

**Headroom loses every comparison it is ever in.** 2.55 against a median 6.17 is
not a close call: the deepen branch was *arithmetically unreachable* at any bias
below ~0.8, which is what `examples/score_scale` measured and what the ceiling
census confirms from the other end. **70 infrastructure builds against 18,373
hull builds** on the standard bed (`examples/bank_mix`) is the same fact counted
a third way.

### 6.18 R-O68 resolved — the comparison is a return per kilotonne, and the branch is still cold (R-O85 opened)

**The fix.** Both sides of the deepen-vs-expand test are now `rank` score per
kilotonne committed, and neither half introduces a constant:

```text
expand = score / outward_cost                 // this candidate, at its price
deepen = w_k · min(1, headroom) / infra_cost  // one whole Band, at its price
```

`w_k` is the weight `rank` already puts on one Band of `k_potential` (§3 of
`Hyades_autopilot_colonization_growth.md`), and it is the right converter because
the two moves trade in one commodity: expansion **acquires** a world's Bands of
ceiling, deepening **realizes** a Band of them here. `min(1, ·)` is what a whole Band
actually delivers, since `apply_build` steps to the next whole Band whatever the
headroom is — a last partial step pays a full price for less than a Band.

The comparison is then an odds ratio: depth wins when `b/(1 − b) ≥ expand/deepen`.
That crossover is **state-dependent**, which is the graded region the old form had
nowhere — a center facing a cheap next whole Band and a mediocre candidate deepens where
one facing an expensive whole Band and a hub does not.

**Measured** (`examples/deepen_census`, 600 planets / 1,500 yr, 3 seats):

| `reinvest_bias` | infra builds | hull builds | colonies | mean infra | colony-years |
|---|---|---|---|---|---|
| **seed 1** | | | | | |
| 0.00 / 0.50 / 0.90 / 0.95 / 0.96 | 88 | 484,136 | 3,309 | 1.028 | 2,540,752.7 |
| 0.97 | 88 | 477,697 | 3,311 | 1.027 | 2,541,959.0 |
| 0.98 | **326** | 484,686 | 3,308 | **1.099** | 2,534,733.4 |
| 0.99 | 216 | 317,278 | 3,323 | 1.066 | **1,846,450.9** |
| 1.00 | 0 | 564 | **3** | 2.000 | 0.0 |
| **seed 7** | | | | | |
| 0.50 / 0.95 | 83 | 512,499 | 3,334 | 1.026 | 2,608,344.6 |
| 0.99 | 248 | 393,004 | 3,343 | 1.075 | **1,934,059.8** |

Three things it says, and the first is the guard:

- **The run is bit-identical to the old form everywhere below `b = 0.96`** —
  same build mix, same colony count, same colony-years to the decimal, on both
  seeds. This is a units fix and not a behavior change, which is exactly the
  property a units fix should have.
- **The usable range of the dial grew, and that is the whole behavioral
  payoff.** Under the old form the cliff sat between 0.5 and 0.9 with *nothing
  working past it*: seed 1 at `b = 0.9` reached 70 colonies, seed 7 at `b = 0.95`
  reached **3** — the homeworlds alone. Under the new form 0.97 and 0.98 are
  working empires that genuinely deepen (326 infra builds against 88, mean infra
  Band 1.028 → 1.099) at a cost of −0.24% colony-years, and the collapse moves to
  `b = 1.0`, where `w_expand` is identically zero by definition.
- **The branch is still cold at the shipped `0.5`, and the reason is now a
  price.** The empirical crossover between 0.96 and 0.98 is an odds ratio of
  **24–49**, which is the infra ladder's own ratio read from the other side: the
  whole Band above the founding one costs **0.9 kt** where a Medium colonizer costs
  **0.1 kt**, and the colonizer brings a whole world with its own ceiling, its own
  ore and its own yard. Expansion *ought* to win. **The dead branch was the right
  answer reached for a wrong reason.**

#### R-O85 — infrastructure is priced as if it were the scarce thing

What the fix exposes is not a tuning question, and it is the reason §6.17's sink
stays unspent:

At the shipped constants, printed off the engine's own functions:

| whole Band | stock to stand there | step to the next | `fabrication_rate` | `slips` |
|---|---|---|---|---|
| 0 | 0.02 kt | 0.08 | 0.0333 kt/yr | 1 |
| **I** | **0.10 kt** | **0.90** | 0.1000 | 2 |
| II | 1.00 kt | **19.0** | 0.1818 | 2 |
| III | 20.0 kt | **780** | 0.1990 | 2 |
| IV | 800 kt | — | 0.2000 | 2 |

For scale: a Limited hull is 0.02 kt, a **Medium colonizer 0.10 kt**, a General
hull 1.00 kt, a mining pair 0.12 kt.

- **The step above the founding whole Band costs nine colonizers**, and every colony is
  founded at whole Band I (`founding_infra`), so that is the step every colony in the
  empire is looking at.
- **`fabrication_rate` saturates by whole Band II.** `fab_cap = 0.2` with
  `works_knee = whole Band(1)/3` and an even three-way `alloc_w` puts the whole ladder
  inside one hyperbola's knee: the 19-kt step buys **+0.017 kt/yr** and the 780-kt
  step buys **+0.001**.
- **`slips` is pinned at 2 from whole Band I onward**, for the same reason.
  `slips(F) = 1 + ⌊F / slip_throughput⌋` with `slip_throughput = 0.1` and
  `F < fab_cap = 0.2`, so **no amount of infrastructure ever buys a third berth.**
  T-69's "industry buys more ships at once" is bounded at two by the ratio of two
  constants, and nothing in the engine says so out loud.
- So whole Bands III and IV are, today, almost pure cost. The only thing that keeps
  scaling past whole Band II is `extraction_rate`, which is linear in the stock — and
  extraction is not what binds on a bed holding 19,619 kt of unspent ore.

That is the sink's real shape: it is 756 Bands wide and priced at a ladder whose
top half buys nothing the empire is short of. Fixing it means moving MC-tuned
surfaces — `fab_cap` and the knee, the infra ladder's anchor, or giving
infrastructure a consumer that does not saturate — and every one of those needs
ratification (`AGENTS.md` §6), so none is taken here.

### 6.19 R-O87 — `reinvest_bias` cannot move work-years, and that is an identity

**The obvious next move after R-O68 was to tune the bias against Growth's own
objective rather than Expansion's.** `examples/work_years` already argues that
colony-years scores anything mineral-allocating with the sign reversed, and
`reinvest_bias` is *the* mineral-allocating knob. So: sweep it against
work-years, `∫ Σ_p infra_p dt`.

**It does not move.** And before the measurement, the reason it cannot:

| route | what it bills | works it adds | works per mineral |
|---|---|---|---|
| **deepen** | `infra_step_price / eta_works` | `infra_step_price` (the stock moves to the next whole Band) — **exactly, since T-124**; before it the bill was the rounded whole Band's width, so a stock founded above its whole Band paid 0.0292 kt per purchase that was never erected | `eta_works` |
| **found** | `hull_cost(colonizer)` | `founding_infra = hull_cost` | **1** |

The second row is design law #11 arriving somewhere nobody was looking for it.
A recycled hull's minerals *are* the new colony's works stock (T-70) because a
hull's mass is its cost (R-O57) — so at the card-free `eta_works = 1` the two
routes are worth the same to the metric, **to the last bit**, at every whole Band a
center can stand on. `a_mineral_buys_the_same_works_whether_it_deepens_or_founds`
pins it. The bias is choosing between equals, and everything downstream breaks
the tie *for expansion*: a colony mines, grows and builds, while a whole Band past II
buys almost no fabrication and no extra berth at all (§6.18's R-O85 table).

**Measured** (`examples/work_years`, 4,000 yr, 3 seats, paired per seed under
CRN). A 1,500-year screen put the best point at `b = 0.972`, on a narrow ridge:
flat and bit-identical below 0.965, and off a cliff above 0.98 (−6.8% at 0.98,
−35% at 0.99, and at 1.0 the empire never expands at all — 3 colonies).
Confirmed at the objective horizon:

| bed | mean | SE | verdict | seeds positive |
|---|---|---|---|---|
| standard four (1, 7, 42, 31337) | **+2.33%** | 0.96 | 2.4 SE — clears the bar | **4/4** |
| four it was not chosen against (2, 3, 5, 11) | **−1.70%** | 2.42 | 0.7 SE | 1/4 |
| **pooled, eight seeds** | **+0.32%** | **1.42** | **0.22 SE — flat** | 5/8 |

**The first row is a coin landing on its edge, and the second row is what
proved it.** `AGENTS.md` §2 already carried that warning from `survey_reserve`
— "a 2.4-SE reading on four seeds is not a finding" — and this is the first time
the project has *refuted* one rather than merely doubted it. The refutation cost
four runs and is far stronger than more seeds on the same bed would have been:
a replication set cannot inherit whatever made the original four agree.

The neighborhood says the same thing from another direction. On the standard
bed at 4,000 yr, `0.968` scores **−0.20% ± 0.76** and `0.975` scores **+2.24% ±
2.08** — adjacent values swinging the full magnitude of the "effect" in both
directions. That is a chaotic reordering of a compounding run, not a gradient,
and no value on it is a place to stand.

**So `reinvest_bias` stays at 0.5** — held rather than defaulted. Colony-years
and colony count are unmoved across the whole comparison too (+0.009% and
identical per seed), so this is not a trade being declined; there is no trade.

**What would make it worth sweeping again**, and it is the useful half of the
result: `eta_works`. It divides the deepening bill and nothing else, so a
Production card genuinely does make a mineral buy more works, and it is the
tie-break the baseline policy has no access to. The identity test fails the day
that lands, which is exactly when someone should re-read this section.

### 6.19a The identity was half an argument — the other half favors deepening, and something else is eating it

**Objection, and it was right:** a colony is founded with a recycled hull and
*cannot keep improving that way*, so §6.19's identity — which says the two routes
buy the same immediate works — says nothing about what they buy afterwards.
Deepening delays the first ship and buys build rate forever, and over 1,500 years
an integral should reward that.

**Priced off the engine's own functions** (`t_lead = 2.0`, a Medium colonizer is
0.10 kt):

| whole Band | stock | `F` kt/yr | slips | `t_build` | hull/yr | next step costs |
|---|---|---|---|---|---|---|
| I | 0.10 kt | 0.1000 | 2 | 4.000 yr | 0.500 | 0.90 kt = **9 colonizers** |
| **II** | 1.00 kt | 0.1818 | 2 | 3.100 yr | **0.645 (+29.0%)** | 19 kt = 190 colonizers |
| III | 20.0 kt | 0.1990 | 2 | 3.005 yr | 0.666 (+3.2%) | 780 kt = 7,800 colonizers |
| IV | 800 kt | 0.2000 | 2 | 3.000 yr | 0.667 (+0.2%) | — |

So the objection is arithmetically right about the whole Band that matters: **+29% for
nine colonizers pays back in 62 years** and should be worth ~200 extra hulls over
the horizon. §6.19's "everything downstream breaks the tie for expansion" was
asserted, not measured, and it is wrong.

It is wrong about slips, and that is the engine's fault rather than the
argument's: `slips(F) = 1 + ⌊F / slip_throughput⌋` with `F < fab_cap = 0.2` and
`slip_throughput = 0.1` gives **two berths at every whole Band, forever** (R-O85).

**Three facts eat the +29%, and none of them is the identity**
(`examples/founding_tree`, 3 seats, 1,500 yr):

| | shipped `b = 0.5` | deepening **ablated entirely** | `b = 0.99` |
|---|---|---|---|
| colonies the homeworld founds **itself** | **33.3** | **32.3** | **35.7** |
| year its first one lands | **61.6** | **61.6** | **61.6** |
| hulls the homeworld built | 176 | 178 | 213 |
| the homeworld's final whole Band | **2.000** | **2.000** | **2.000** |
| infrastructure builds, empire-wide | 620 | **0** | 469 |
| work-years | 976,147 | 258,752 | 617,858 |
| **fleet-years** `∫ vehicles dt` | **21,802,650** | 20,584,525 | **17,506,750** |

> **These rows are a hull *count*** (`∫ vehicles dt`), not Production's
> objective. That objective was fleet-years in **mass** when these were taken and
> is fleet-years in **volume** since R-PROD5 (`Hyades_trees_and_card_value.md`
> §2.3.4). The figures are kept as measured rather than re-denominated, because
> re-denominating without re-running keeps a number's authority and destroys its
> meaning. **R-TREE10** carries the re-measurement.


1. **A homeworld never deepens, in any arm.** `galaxy.rs` generates homeworlds at
   `Band::new(2.0)` — whole Band II, exactly where fabrication saturates — so the whole Band
   worth +29% is one they are *born with*, and the next costs 190 colonizers for
   +3.2%. The ablated arm has **zero** infrastructure builds and still reports
   whole Band 2.000. This is also why the first founding lands at **61.6 yr in all
   three arms**: there is no delayed-first-ship trade to make.
2. **The yard is not the constraint.** Homeworld utilization is **18.8%** — it
   builds 176 hulls where whole Band II could have built ~930 over the same span.
3. **A declined build costs thirty years of yard time.** Mean gap from one
   production decision to the next at a homeworld: **1.5 yr after a committed
   build, 29.6 yr after an `Idle`** (seed 7: 1.6 and 31.8). `commit_one_build`
   returning `None` leaves the yard free and *schedules nothing* — the next
   attempt is the economy tick, `cycle_years = 50`. With 18% of decisions
   idling, **81% of the homeworld's production timeline is spent waiting out
   that cadence**, which reconciles exactly with the 18.8% utilization.

**So build rate governs about a fifth of a center's timeline, and deepening is
the only thing this knob can buy.** +29% on 19% of the timeline is +5.5% at the
absolute best, available only to a center below whole Band II, against a 50-year retry
that has nothing to do with infrastructure. That is the bottleneck, and it is
**T-88** — already open, and now quantified.

**Was work-years the wrong metric?** Not wrong, but not the informative one, and
**no objective would have been**: the knob's only mechanism is throttled to a
fifth of the timeline before it reaches any metric. Fleet-years — the objection's
own suggestion — is the better-shaped instrument for this question and it is
carried above; it agrees, and more sharply than work-years does (deepening at
`b = 0.99` costs **−20%** of fleet-years where it costs −37% of work-years and
−0.3% of colonies).

**What this changes.** §6.19's conclusion stands — `reinvest_bias` is held at 0.5
and no measurement supports moving it — but its *reasoning* was half an argument,
and the half it was missing pointed the other way. **The order to fix things in
is now T-88 first, then R-O85** (`fab_cap`, the knee, or a berth count that
actually grows), and only then re-sweep this knob. Sweeping it before the retry
cadence is fixed measures the cadence.

### 6.19b R-O88 — there is no build-wide axis, and a yard cannot use the rate it is allowed

**Author's objection: "we made slips and latency part of the building, so there's
no saturation on Infra."** That is what §3.2 says and it is not what the engine
does. Two ratified sections disagree and the engine implements the intersection
of them rather than either.

| | claim |
|---|---|
| **§3.2** (T-69) | `slips(F) = 1 + ⌊F / F_slip⌋` — "the *build wide* axis, and **it scales without limit, as asked**" |
| **§6.3** (T-74) | `F = cap · u/(u + half)` — Michaelis–Menten, so `F < fab_cap` at **every** finite infrastructure |

`slips` reads `F`. So the second bounds the first, and the bound is the ratio of
two constants chosen independently in different landings:

> **`fab_cap / slip_throughput = 0.2 / 0.1 = 2` is the entire build-wide axis.**

**Closed, not short.** A yard standing on **10¹² kt** of infrastructure still has
two berths, because the asymptote is never reached. And homeworlds are
*generated* at `Band::new(2.0)` — whole Band II — so every homeworld is **born past the
only step the axis has**. Pinned by
`the_build_wide_axis_is_two_berths_wide_and_closed`.

**§6.3's reconciliation does not reconcile anything.** It reads: *"`slips` (§3.2)
growing linearly in `F` does not contradict a bounded `F`: the bound is per yard,
and an empire has many yards."* §3.2's claim is about **one center's berth
count**; "an empire has many yards" is about the **empire total**. Those are
different quantities, so the sentence answers a question nobody asked. Withdrawn
above.

#### The second defect is independent of the cap: `slips` ignores `t_lead`

A berth's cycle is `t_lead + m/per_berth` and **only the second term
fabricates**, so provisioning berths from a rate alone leaves most of each cycle
idle. Against the `F` the same whole Band *allows* (whole Band II, `F = 0.1818 kt/yr`):

| hull | dry mass | `t_build` | sustained output | **as % of `F`** | berths to saturate `F` | lead as % of cycle |
|---|---|---|---|---|---|---|
| Limited | 0.02 kt | 2.22 yr | 0.0180 kt/yr | **10%** | 20.2 | 90% |
| Medium | 0.10 kt | 3.10 yr | 0.0645 kt/yr | **35%** | 5.6 | 65% |
| General | 1.00 kt | 13.00 yr | 0.1538 kt/yr | 85% | 2.4 | 15% |

**A whole Band-II yard building Medium hulls emits a third of the throughput it is
allowed**, and building Limited hulls, a tenth. This survives whatever happens to
the cap: even with `F` unbounded, `1 + ⌊F/F_slip⌋` under-provisions by
`1 + t_lead · F_slip / m` — a factor of **11 for a Limited hull, 3 for a
Medium**. The small hulls are worst hit, which is precisely backwards for a
design whose expansion loop runs on Limited and Medium hulls.

#### Decided: option C — split `F`'s two roles

**Author's call.** `fab_cap` now bounds the rate **per berth** — the *quality*
axis — and `slips` scales with the fabrication share of the infrastructure
**stock** — the *quantity* axis. Neither tree is capped on the axis the other is
strong in, and §5.3's table reads off the engine directly.

```text
u          = infra · alloc_w[Fabrication] / Σ alloc_w     // the stock both axes buy from
slips(u)   = 1 + ⌊u / infra_per_slip⌋                     // quantity — unbounded
berth_rate = fab_cap · u / (u + half)                     // quality  — saturating
t_build    = t_lead + m / berth_rate                      // one hull sits in one berth
fabrication_rate = slips × berth_rate                     // the planet's total, for demand
```

**`fab_cap` went 0.2 → 0.1, and that is a re-denomination rather than a retune.**
The old code divided a planet-wide rate by a `slips` that was *always exactly 2*
at every whole Band a center can occupy, so halving the ceiling reproduces the old
per-berth rate **bit-for-bit** —
`turnaround_is_unchanged_and_only_the_berth_count_opened` asserts it at every
playable whole Band. Two things follow for free: §3.3's approved schedule now reads off
one constant (`t_lead + m / fab_cap` is 2.2 / 3.0 / 12.0 yr, the table as
approved), and **turnaround did not move at all** — the only thing that changed
is how many hulls a yard can have in the water.

**`slip_throughput` is deleted.** Its meaning ("one slip's throughput, kt/yr") is
what `fab_cap` bounds now, and the berth *size* is derived rather than stored:
one berth occupies one Limited hull's worth of stock, so a slipway is sized like
the smallest thing it can lay down. That anchor is a **placeholder** — the form
is what R-O88 settles, not the unit — and it is chosen so a whole Band-I yard keeps
exactly the two berths it already had:

| whole Band | fabrication stock | berths, before | **berths, after** |
|---|---|---|---|
| I | 0.033 kt | 2 | **2** |
| II | 0.333 kt | 2 | **17** |
| III | 6.67 kt | 2 | **334** |
| IV | 267 kt | 2 | **13,334** |

**Measured** (`examples/founding_tree`, 3 seats, 1,500 yr, `b = 0.5`):

| | seed 1 before | seed 1 after | seed 7 before | seed 7 after |
|---|---|---|---|---|
| **fleet-years** `∫ vehicles dt` | 21,802,650 | **27,503,725 (+26.1%)** | 20,913,800 | **27,962,225 (+33.7%)** |

> **These rows are a hull *count*** (`∫ vehicles dt`), not Production's
> objective. That objective was fleet-years in **mass** when these were taken and
> is fleet-years in **volume** since R-PROD5 (`Hyades_trees_and_card_value.md`
> §2.3.4). The figures are kept as measured rather than re-denominated, because
> re-denominating without re-running keeps a number's authority and destroys its
> meaning. **R-TREE10** carries the re-measurement.

| work-years | 976,147 | 1,112,797 (+14.0%) | 875,395 | 824,095 (−5.9%) |
| colonies | 3,308 | 3,296 | 3,331 | 3,325 |
| homeworld's first founding | 61.6 yr | **58.5 yr** | 57.4 | 57.4 |
| throughput | 88.7 yr/s | **110.7 yr/s** | 86.5 | 113.5 |
| ns/event | 69,355 | **52,278** | 70,952 | 54,066 |

**The fleet is a quarter to a third larger and the engine got *faster*** — 88.7 →
110.7 yr/s with 23% more vehicles, because a quarter of the events it used to
process were decisions that declined and stalled. Colony count and colony-years
barely move, which is the expected answer on a bed `k_high` already saturates
(§6.17): more yard cannot buy worlds that the classifier does not admit.

**And it largely dissolves T-88 as a side effect, which nothing predicted.** The
retry cadence bit because a declined build left the yard with nothing scheduled;
with berths instead of two, some *other* berth clears and re-triggers the center
long before the economy tick does. Measured at a homeworld:

| | before | after |
|---|---|---|
| gap after a committed build | 1.5 yr | **0.1 yr** |
| **gap after an `Idle`** | **29.6 yr** | **7.6 yr** |
| decisions taken | 216 | 388 |
| share that idled | 18% | 47% |

T-88 is still worth doing for the reason it was opened — economic *granularity*,
a 50-year Euler step on a logistic — but it is no longer the dominant throttle,
and the 81%-of-timeline figure in its register entry is superseded.

**Cost, and where it landed.** Not throughput, which improved; the **test
targets**, which is where entity count always lands first (`AGENTS.md` §2). Unit
went 19 → 54 s and determinism 30 → 58 s, both fixed in the same commit and both
by the lever that section prescribes — `paired_cfg` 250 → 120 yr with an
`events_processed` floor guarding the trim, and `full_run_reports_are_bit_identical`
given a **per-seat-count** horizon instead of a uniform one, which is cheaper
*and* covers more (the 2-seat arm went from 812 events to ~2,800). Final: unit
27.6 s, determinism 36.6 s, smoke 23.1 s.

**What is still open.** The berth anchor is a placeholder (R-IND3's family).
R-O85's price ladder was the obvious next question — whole Bands III and IV now buy
enormous concurrency but still cost 19 kt and 780 kt — and **§6.19c answers it:
the ladder is scale-free and correctly priced.** The constraint is freight.

### 6.19c R-O85 resolved — the ladder is fine; nearly half of all decisions hold the ore and lack the color

**R-O85 said infrastructure was priced as if it were the scarce thing.** R-O88
refuted two of the three facts that rested on — `slips` is unbounded now, and the
saturation is per berth and intended. Re-pricing the third against what a whole Band
actually *buys* leaves nothing of it either:

| whole Band | stock | berths | output | step cost | **payback** |
|---|---|---|---|---|---|
| I | 0.10 kt | 2 | 0.0500 kt/yr | 0.90 kt | — |
| II | 1.00 kt | 17 | 0.5484 kt/yr | 19.0 kt | **1.8 yr** |
| III | 20.0 kt | 334 | 11.11 kt/yr | 780 kt | **1.8 yr** |
| IV | 800 kt | 13,334 | 444.4 kt/yr | — | **1.8 yr** |

**Cost and output are both geometric in the stock, so the return is constant at
every whole Band** — 0.555 kt/yr of hull production per kilotonne of infrastructure,
a **1.8-year payback at any scale.** The ladder is scale-free, which is a
property worth having on purpose: an empire deepens until its *ore supply*
saturates its yard, and the price never decides that for it.

Meanwhile the bed banks **1,714,697 kt** and sits at mean Band **1.442** against
a ceiling of 3.612, with **none** at cap and 7,248 Bands unbuilt. A whole Band III step
costs 19 kt. The money is there a hundred thousand times over, the return is
enormous, and it is not being spent. So the question stopped being *what does it
cost* and became **which line declines it**.

#### Counted, per decision (`examples/deepen_blockers`, 3 seats, 1,500 yr)

| | seed 1 | seed 7 |
|---|---|---|
| production decisions | 75,471 | 77,573 |
| bought a whole Band | 617 (0.82%) | 570 (0.73%) |
| **gated at the ceiling** | **0 (0.00%)** | **0 (0.00%)** |
| **could not pay the bill** | **74,166 (98.27%)** | **76,465 (98.57%)** |
| — of which **color-short only** | **33,069 (43.82% of all)** | **36,178 (46.64% of all)** |
| genuinely outbid | 688 (0.91%) | 538 (0.69%) |

Three things, and the third is the finding:

1. **Nothing is capped.** Not one decision in 153,044 was refused because the
   world would allow no more infrastructure. `k_potential` is not the constraint
   and never was.
2. **The policy is not the constraint either.** The deepen-vs-expand comparison
   declines an affordable whole Band in **0.7–0.9%** of decisions. R-O68's crossover,
   which three sections of this document have circled, is very nearly irrelevant
   — it almost never gets to choose. *(This is also why R-O87 found the bias
   flat: a knob that is consulted in one decision in a hundred cannot move an
   objective.)*
3. **Nearly half of all production decisions are made by a center that holds
   enough ore and the wrong ore.** 43.8% and 46.6% of *every* decision are
   color-short with the total in hand.

**That is T-73's prediction and §8.1's subject, measured.** A works bill is
payable in *named colors*; the galaxy's supply is single-colored (mean
dominant-color share **0.789**, 38% of sources ≥95% one color); and refined
mass has to **traverse real space** to reach the center that needs it. The
remaining ~54% are short on the total as well, which is the same problem one step
earlier — §6.17's census found **98.3% of everything mined sitting idle at
outposts**, never hauled.

#### What this redirects

**The mineral economy's binding constraint is freight, not price, not policy and
not ceiling.** Getting the right color to the right center is the whole of it,
and it is what every flat mineral-side result in this document has actually been
measuring:

- **R-O85 is resolved** — the ladder is correctly priced and scale-free. Nothing
  to ratify.
- **T-76 (development freight) is the next work**, and it is now the *first*
  work rather than one option among several. `develop_bias` demands minerals for
  development, and it reaches the world through routing — the path the
  measurement says is blocked.
- **The Exchange is the other half** (politics §10.6a). It settles ~0.2% of
  volume today, and §8.1's freight leg is exactly the mechanism a color-short
  center needs. Its flat measurement was taken against this same wall.
- **Do not re-sweep `reinvest_bias`, `outpost_mining_fraction`, crew size or
  anything else mineral-side until freight moves color.** They have each been
  measured flat, three times now, against a constraint none of them can touch.
  **Freight now moves color (R-O89, §6.20), so this block is lifted** — each of
  those is re-measurable, and each is its own ratification.

#### What follows

- **R-IND21 stays withdrawn.** There is no need to invent a sink.
- **R-O86 landed alongside this and moved mean infrastructure 1.027 → 1.462**
  (`Hyades_autopilot_colonization_growth.md` §6b) by unblocking the
  `outward == None` deepen fallback, which a survey pre-emption had been
  swallowing. It does **not** change R-O85's crossover or reach the ceiling —
  1.462 against 3.612, zero colonies at cap — so the price argument below stands
  exactly as measured.
- **R-O68 is closed**, and closing it did *not* recover the flat mineral-side
  results. `outpost_mining_fraction`, both crew policies (§6.15) and the Exchange
  (politics §10.6a) were measured on a bed that cannot spend minerals, and they
  still are — the cause has moved from the comparison to the price ladder, not
  gone away. Re-measuring them is blocked on R-O85, not on T-51.
- **T-76 (development freight) is the author's own answer to the same
  diagnosis** — `develop_bias` is a Doctrine knob that demands minerals for
  development, and it reaches the world through a different path than either the
  comparison or the ladder. It is next.


### 6.20 R-O89 — the *pickup* leg had no color term either, and that is +8.4%

§6.19c ended with the constraint named: **43.8–46.6% of every production decision
is a center holding the total of its next whole Band and lacking a color.** The ore
exists — `examples/freight_gap` puts empire supply at **171x to 2,356x** the
empire's own color deficit, on every color for every player — so it is not a
geology problem and not a price problem. It is a **freight** problem, and freight
has two legs.

**T-81/R-IND17 gave the delivery leg a color term** (§6.11): a laden hauler goes
where its cargo is what is missing. **Nothing ever gave the load leg one.**
`take_basics` splits a hold across colors in whatever ratio the *pile* happens
to hold, and T-62 made the field log-normal per color, so a rock's ore is
single-colored (mean dominant share **0.789**, 38% of sources at ≥95% one
color). A hauler standing on a rock that holds the Magenta its center needs
loaded 79% Yellow and closed nothing, and the Magenta stayed in the dirt.

**That is the term, and it is the third one this project has found missing rather
than mistuned** — after λ (freighter routing had no distance component at all;
14.4% → 38.3% coverage) and T-81's delivery color term.

#### The change

`take_for_deficit` replaces `take_basics` on the load leg. The destination is the
center the hauler delivered to last, so the pairing is a standing relationship
and the deficit read is `O(1)` — reading the empire's aggregate would be
`O(owned planets)` on one of the hottest paths in the engine (`AGENTS.md` §4).

The split is **along the deficit vector**, not down it. A works bill is a
*conjunction* — the whole Band pays only when every color clears — so what matters is
`min_c bank[c] / bill[c]`, not the sum of anything. The hold fills in the
destination's own ratio and overshoots the shortfall rather than flying home
light, because the next whole Band is already queued behind this one. Only when the
pile *cannot* supply that direction does the remainder load proportionally.

#### The ablation

Two candidate changes, both plausible, run as a 2×2. Standard four-seed CRN bed,
3 seats, 1,500 yr, `reinvest_bias = 0.5`, objective **work-years**:

| variant | pickup site | load rule | work-years | vs baseline |
|---|---|---|---|---|
| baseline | welded to own miner | proportional | 1,022,773.7 | — |
| **L — shipped** | **welded to own miner** | **deficit** | **1,101,264.4** | **+8.21%** |
| P | need-routed | proportional | 487,453.1 | −52.3% |
| both | need-routed | deficit | 601,663.8 | −41.2% |

**Replicated on seeds the candidate was not chosen against** — the step that
refuted R-O87's candidate (`AGENTS.md` §2). Seeds 2, 3, 5, 11: **+8.60% ± 2.61,
4/4 positive.** Pooled over all eight:

> **+8.40% ± 1.86 work-years, 8/8 seeds positive, 4.5 SE.**

#### The mechanism for L — the same tonnage, the right color

`examples/freight_gap` reads the fleet's own work off `FreighterTransfer` rather
than reconstructing it (seed 1, 1,500 yr):

| | baseline | L | P |
|---|---|---|---|
| trips | 26,800 | 26,746 | 13,651 |
| delivered | 20,259 kt | 20,292 kt | 12,335 kt |
| kt/trip | 0.756 | 0.759 | 0.904 |
| laden leg | 68.76 yr | 68.83 yr | 59.06 yr |
| empty pickup leg | 55.02 yr | 55.01 yr | 50.19 yr |

**L moves 0.2% more mass and produces 8.4% more works.** Nothing about the
hauling changed — same trips, same tonnage, same round trip to two decimal
places. The entire gain is *which colors are in the hold*, which is exactly what
§6.19c predicted the constraint was and is the strongest confirmation of that
diagnosis available: a change that touches only color composition, holding
tonnage fixed, moves the objective by the amount the census said was on the table.

#### The loading rule is a real choice, and the sum is the wrong objective

Neediest-color-first is the obvious alternative and it is worse. It maximizes
tonnage against the largest single shortfall, which lands mono-colored loads —
and `try_spend_total` drains a bank **proportionally** for every hull, so the one
color a hauler carefully accumulated is diluted away before the other two
arrive. Head-to-head on the standard bed:

| loading rule | work-years | vs baseline |
|---|---|---|
| deficit-proportional | 1,101,264.4 | +8.21% ± 3.06 |
| neediest-color-first | 1,060,653.1 | +4.20% ± 2.86, **3/4** |
| **paired difference** | — | **+3.84% ± 0.20, 4/4** |

Note the error bars. Either rule against baseline carries ±3; the two rules
against *each other* on the same seeds carry **±0.20**. That is CRN pairing doing
its job, and it is why the direct comparison is the one to run.
`a_hold_is_filled_along_the_deficit_and_topped_up_with_bulk` pins it.

#### P is refuted, and three explanations are refuted with it

**Superseded at T-147** (appendix §D.54–§D.55): the pickup leg is now priced
at every stop by what the hold is worth at its buyer
(`Simulation::plan_next`), over outpost piles **and** centers' abundance, and
`Shuttle::base` moves with it. Pricing piles alone reproduced a loss of this
size (−41.5%) and the census named the cause: it drops center-to-center
freight. The record below is R-O89's bed.

The pickup leg is **not** need-routed, and that is a measured decision rather
than an omission. `best_pickup_outpost` — score a pile by `Σ_c min(deficit_c,
pile_c)` capped at the hold, discounted `exp(−λt)` — costs **−52.3%**.

The interesting part is that every obvious story for *why* is false:

- **Not transit.** The round trip got **shorter**, 123.77 → 109.24 yr. The router
  did what it was designed to do.
- **Not per-hull throughput.** Trips per active hauler are unchanged in every
  window (1.84 → 1.87 at 500–750 yr, 1.83 → 1.78 at 750–1,000).
- **Not recycling.** Retirements to Reserve are equal (14,828 against 14,520), so
  the welded pairing is not load-bearing for hull reuse.

What actually happens is that **the in-service fleet halves**, and only from
year 500 — which is the point at which a player first works enough rocks for the
router to have a choice at all:

| years | active haulers (base) | active haulers (P) | trips/hull (base) | trips/hull (P) |
|---|---|---|---|---|
| 0–250 | 48 | 57 | 2.33 | 2.25 |
| 250–500 | 226 | 243 | 2.47 | 2.36 |
| **500–750** | **1,946** | **988** | 1.84 | 1.87 |
| 750–1,000 | 4,890 | 2,250 | 1.83 | 1.78 |
| 1,000–1,250 | 5,022 | 2,715 | 1.58 | 1.43 |
| 1,250–1,500 | 3,596 | 1,530 | 1.58 | 2.08 |

**Why the fleet stops growing is not established, and is left open rather than
guessed at.** The candidate cause is that a need-routed pickup breaks the 1:1
miner↔hauler pairing, so extraction and haulage stop being matched rock by rock —
but that is a story that fits the sign, which is the exact shape of all seven
measurement artifacts in `AGENTS.md` §2. Carried under **T-76**; the arm is not
shipped and nothing depends on it.

#### What this does and does not fix

It does **not** give an empire a color its own ground does not hold — that
remains §8.1 and the Exchange (T-77), with design law #1's counter-graph as the
other half. What it fixes is the empire's inability to move a color it already
has: supply/need was 171x–2,356x before this landed, and the ore was in the
wrong holds.

**The mineral-side results this unblocks re-measuring** — `outpost_mining_fraction`,
both retired crew policies (§6.15), `reinvest_bias` (§6.19) and the Exchange
(politics §10.6a) were each measured flat against a constraint none of them could
touch. §6.19c's instruction not to re-sweep them stands only until this lands; it
has landed, and they are now re-measurable. None is re-measured here — that is a
separate ratification each, and this landing moves one default.


### 6.21 R-O90 — one freighter hold buys exactly one whole Band, and the default sits 2.3% above the cliff

**Found by looking for something else.** `examples/tree_gradient` ranks every
continuous knob in the engine against a composite of the tree objectives
(`Hyades_trees_and_card_value.md` §2.4). The top three by |elasticity| are
`general_vehicle_cost` (+4.07), `medium_fleet_size` (−3.93) and `cargo_unit_size`
(+3.60) — an order of magnitude clear of the fourth — and all three move the same
quantity: **the size of a Medium freighter's hold.** The first two are the two
legs of the cost ladder and are near-perfectly antisymmetric, which is R-O58's
"the cost ladder is one quantity" arriving from a new direction.

**They share a cliff and they do not share an upside**, which is a distinction
|elasticity| cannot make and which took re-ranking the table by *available gain*
to see (`AGENTS.md` §2, trap 1). Ranked by `max(S(+10%), S(−10%)) − 1`,
`general_vehicle_cost` is **+7.79%** and `medium_fleet_size` **+7.21%** — both
4/4 seeds, both replicated on four more (pooled **+7.80% ± 1.27** and
**+7.88% ± 0.75**, 8/8) — while `cargo_unit_size` falls to **22nd of 32 at
−0.34%**, below six knobs that are bit-identically inert. It is pure hazard: 52%
to lose and nothing to win. What follows is the cliff, which all three share.

**But they are not gradients.** Every one is a ~50% collapse on one side and
nothing on the other:

| knob | S(+10%) | S(−10%) |
|---|---|---|
| `general_vehicle_cost` | 1.0779 | **0.4767** |
| `medium_fleet_size` | **0.4868** | 1.0721 |
| `cargo_unit_size` | 0.9966 | **0.4842** |

A central difference across a step reports a large number that is not a slope.
The first check ruled out the obvious cause: hull *capacity* is smooth and
monotone in all three over ±15%, with no normalizer going to zero — so this is
not §2's artifact table repeating itself.

#### The mechanism, and it is a coincidence between two ladders

Sweeping `cargo_unit_size`, which scales holds and nothing else (1,500 yr, seeds
1 and 7):

| `cargo_unit_size` | Medium hold | colony-years | work-years | colonies |
|---|---|---|---|---|
| 0.90 | 0.829 | 1,336,875 | 401,796 | 3,119 |
| 0.95 | 0.875 | 1,333,212 | 413,473 | 3,050 |
| 0.98 | 0.903 | 1,294,462 | 436,873 | 2,990 |
| **1.00 (shipped)** | **0.921** | **2,564,425** | **1,055,511** | **3,315** |
| 1.05 | 0.967 | 2,550,150 | 1,028,645 | 3,316 |
| 1.25 | 1.151 | 2,597,512 | 1,158,315 | 3,318 |

**A 2% change doubles the game.** Above the default the response is *not* flat
either — it dips and then recovers, which is why a ±10% central difference reads
"no upside" here. Geomean against the default: **0.987** at +5%, **0.983** at
+10%, **1.047** at +25%. So the ladder is a staircase in both directions and only
a sweep prices it. The threshold below the default:

| | kt |
|---|---|
| Medium freighter hold | **0.921** |
| infra whole Band 1 → 2, the step above founding | **0.900** |
| trips per whole Band | **0.977** |

A colony is founded standing on **whole Band 1 exactly** — its stock *is* the recycled
hull's 0.100 kt (T-70, R-O57) — so the 0.900 kt step is the one every colony in
the galaxy faces first, and the round trip that pays it is **~124 years**
(§6.20). One trip or two is a factor of two on the entire development schedule,
and that is precisely the factor the sweep shows.

Note that this is *why* the step is nearly invisible from just above: past the
threshold a bigger hold delivers a whole Band the colony cannot use faster, because the
next whole Band costs **19 kt** — 20.6 trips — and no hold change within ±10% reaches
that. The +4.7% at +25% is therefore **not** the same mechanism and has not been
identified; it is carried under R-O90 rather than explained.

#### What is and is not claimed

**Nobody chose this.** The hull cost ladder and the infrastructure cost ladder
were ratified separately, against different objectives, years apart. That they
meet at 0.977 is a coincidence, and the engine's development rate is standing on
it with a 2.3% margin. Three independently MC-tuned constants
(`general_vehicle_cost`, `medium_fleet_size`, `cargo_unit_size`) can each walk
off that edge on their own, and nothing else would fail.

`one_freighter_hold_covers_one_infrastructure_band` pins it. The test asserts the
margin exists, **not that it is correct** — that is R-O90 and it is open. Two
readings are available and they want opposite fixes:

- **It is good design.** "A freighter delivers a development step" is a legible
  unit and the game is built on freight round trips (§8.1). Then the coincidence
  should be made *deliberate* — derive one ladder's anchor from the other, and
  the margin becomes a stated constant rather than an accident.
- **It is a latent fault.** A discontinuity of this size next to the operating
  point makes every measurement in its neighborhood untrustworthy, and a card
  that shrinks holds or raises whole Band prices would fall off it with no warning.
  Then the fix is to make development rate continuous in hold size — part-paying
  a whole Band across trips, which the bank already supports.

**This does not move a default.** The shipped value is on the good side and the
sweep says nothing above it is worth taking.


### 6.22 T-88 — the economy tick is an integration step again, and it was under-integrating by 4x

`cycle_years = 50` was one symbol doing two unrelated jobs, and they wanted
opposite values. The **economic integration step** — mine, grow, regrow, mint —
is a rate over an interval and wants to be *small* for fidelity. The **retry
cadence** for a saving center's build decision wants to be large, or better, not
a cadence at all (`AGENTS.md` §4: entities evaluate on their own arrival events,
never on a sweep). They were the same number because `sys_production_tick` called
`sys_build_decision` inline, so lowering the tick multiplied the decisions with
it — and a decision is two orders of magnitude dearer than a tick, because it
runs T-52's candidate scan.

**Severed.** A saving center now decides when *minerals arrive*
(`wake_on_minerals`, on the freight deposit), with a per-center
`decision_retry_years` floor as the catch-all beneath it (*superseded*: the
floor is deleted and a declined decision waits on its events,
`Hyades_autopilot_colonization_growth.md` §6.1a). At `cycle_years = 1`,
economy ticks go **48,707 → 3,602,083 (74x)** while decisions go **97,197 →
128,726 (1.32x)**. The wake path is *cheaper* than the cadence it replaces —
~26,800 deposits against ~99,000 ticks over 1,500 yr — so responsiveness rose
and decision count fell. On its own it is **+6.81% ± 2.36 work-years, 7/8
seeds**.

#### The sweep found a units defect before it found an answer

`growth_rate` is documented `1/cycle` and the logistic stepped it once per tick
**irrespective of the tick's length** — as did `biosphere_regen_rate` and the
center's own `outpost_mining_fraction`. So the first sweep reported **+58.6%** at
`cycle_years = 1`, which measured a fifty-times-faster economy rather than a
better-integrated one. (The `$` faucet in the same function was already written
`rate × cycle_years` and was correct, which is what made the omission visible.)

`tick_scale` multiplies every per-cycle rate by
`cycle_years / rate_reference_years`. That is exactly `1.0` at the cadence those
rates were ratified at, so **no Monte-Carlo-tuned magnitude moves** and the
re-denomination is bit-identical on the shipped bed — the R-O88 precedent, and
the only reason a correction touching three ratified knobs is landable at all.

#### What survives is a genuine Euler result

The logistic advances by `r·dt` per tick and `r·dt = 0.873` at the shipped
values: stable under design law #11's `r < 2` ceiling, and nowhere near
accurate. A homeworld's population at 300 yr, everything else fixed:

| `cycle_years` | 50 | 25 | 10 | 5 |
|---|---|---|---|---|
| homeworld population | 1,143 | 2,275 | 3,516 | 4,297 |
| ratio to the next coarser | — | 1.99 | 1.55 | 1.22 |

**The 50-year step under-integrates by ~4x.** Refining it:

| `cycle_years` | work-years | vs 50 | colony-years | yr/s |
|---|---|---|---|---|
| 50 | 1,186,662 | — | 2,611,444 | 93.3 |
| 25 | 1,314,608 | +10.96% ± 2.92, 4/4 | 2,854,106 | 81.9 |
| **5** | **1,424,309** | **+20.34% ± 7.96, 4/4** | 3,048,875 | 71.1 |
| 1 | 1,419,961 | +20.34% ± 5.44, 4/4 | 3,131,525 | 64.0 |

**Ratified at 5**, replicated on seeds 2/3/5/11 (+21.67% ± 4.25, 4/4; pooled
**+21.00% ± 4.19, 8/8**). Five rather than one because the answer **saturates**
there — 1/yr scores the same on the original bed for another 10% of throughput,
and the per-refinement change is already down to 1.22x at 5.

**Every gradient measured before this is consumed**, `data/tree_gradient.tsv`
included. The operating point moved 20%.

### 6.23 Why freight is not providing serious upside — the decision census

R-O89 fixed the freight *load* leg and was worth +8.4%. That is real and it is
not the step-change §6.19c's diagnosis implied was available, and the decision
census built for T-88 says why in one line.

On the standard bed at 1,500 yr, **79.8% of all production decisions return
`Idle`**, and broken down by the decision's own logged inputs:

> **100% of them are "wants to deepen, cannot pay the bill", with a mean bank of
> 561 kt.**

Not one idle decision in the run had `can_afford_infra == true`. The bank holds
the total — 561 kt against a 19 kt whole Band — and lacks a **color**. That is R-O85's
conjunction arriving from a third direction, after the per-decision census
(§6.19c) and the supply/deficit ratio (§6.20), and it says the load-leg fix
moved the right quantity and did not move enough of it.

Two things follow, and the second is the open work:

- **The candidate scan is the engine's largest loop and 80% of it produces
  nothing** (10.3 M steps, 106 per decision). The obvious guard — skip the scan
  when nothing is affordable — is **behavior-identical and buys −3.3%**, which
  refutes its own premise: those centers can afford *something*, just not in the
  colors the bill names. A guard that would actually work has to test the
  color conjunction, which is the policy's business and not the engine's.
- **The remaining freight lever is not numeric.** Every knob in the freight path
  has been swept and the binding constraint is *which rock a hauler is standing
  on* — a selection, not a magnitude. §7.4 locates it.

#### How much banked ore is dead, measured

`examples/bank_mix` reports two statistics per center and pools them. On the
standard bed, **3,032 non-empty banks**:

| | p10 | median | p90 |
|---|---|---|---|
| dominant color share | 0.491 | **0.871** | 0.999 |
| payable fraction `3·min_c / total` | 0.001 | **0.043** | 0.623 |

> **360,517 kt banked, of which 359,359 kt — 99.7% — cannot pay a balanced whole Band
> at any price.**

And the median bank is **more** mono-colored than the sources it came from:
**0.871 against the field's 0.789** (T-81). So freight is not merely inheriting
the geology, it is **concentrating** it — which is T-81's anti-concentration
finding measured from the other side, and it survived R-IND17's bill-completion
routing.

A single example makes the shape plain. Planet 111 holds
**C 0.59 / M 275.74 / Y 0.54**: a 277 kt bank that cannot buy a 6 kt whole Band.

> ~~No loading rule and no delivery rule reaches that, because both act on ore
> that has already been mined from the wrong rocks.~~ **Half wrong, and corrected
> by §6.24.** The ore *is* already mined, and a loading rule reaches it anyway —
> what could not reach it was a loading rule confined to **one pile per voyage**.
> Letting a leg visit two is **+55.13% ± 4.65 work-years, 8/8 seeds** (R-O92).
> The sentence assumed the voyage shape it was written under and read that
> assumption back as a law.

---

### 6.24 R-O92 / T-91 — the milk run: one voyage, two piles, and +55%

**The atomicity, removed.** A hold was filled from `outpost_stock[(player,
rock)]` — one map entry — and a rock is one color (mean dominant share **0.789**
over 6,725 sources). So every delivery in the engine was mono-colored *by
construction*, a bank was a sum of mono-colored lumps, and a works bill is a
conjunction over three colors (T-73). Three routing and selection fixes failed
against that and the reason was structural rather than statistical:

> **If every unit of delivery is atomic in the dimension you need to mix, mixing
> is not a routing problem.**

An outbound leg may now visit `SimConfig::max_pickup_stops` piles before turning
for its destination. **Ratified at 2 (R-O92); re-chosen at 6 with
`trade_decay_lambda = 0.04` by Monte Carlo on the tree composite (T-147,
appendix §D.53)** — the operating point moved under per-color works bills, and
stops and the voyage discount interact. The table below is R-O92's bed; a
hauler retires only with an empty hold, since a leg of three or more stops can
return to its own base laden (appendix §D.53).

| | work-years, standard bed | work-years, replication bed |
|---|---|---|
| `1` — the pre-T-91 engine | 184,338 | 176,909 |
| **`2` — shipped** | **284,199** | **271,930** |
| `3` | 261,395 | 256,455 |
| `4` | 235,971 | — |
| `6` | 190,465 | — |

Pooled over all eight seeds, `2` against `1` is **+55.13% ± 4.65 work-years,
8/8 seeds positive** — 11.9 SE — with colony-years **+2.1%** and **+3.8%** on the
two beds, so it is not works bought out of expansion. Throughput costs ~12%
(3 seats, 800 yr: 74 → 66 yr/s at 41,906 → 43,911 ns/event), which is both more
events and a dearer event; the dearer half is `next_pickup`'s scan, below.

**Two is a peak and not a direction**, which is the whole reason for probing past
the value one intends to ship: every extra stop is a detour paid in transit the
hold is not earning, and past two the hauler is shopping for colors the
destination is no longer short of. By `6` the gain is gone.

#### The rule, and the cap that carries it

~~The final stop of a leg fills the hold exactly as R-O89 does — overshoot along
the destination's deficit ratio, then top up with bulk.~~ **Superseded at
T-147:** no stop tops up; whether to stop again is priced at every stop
(appendix §D.55). **An intermediate stop does neither.** It takes each color capped twice: at what is still wanted, and
at that color's **proportional share of the hold**.

The share cap is not belt-and-braces, and it is worth **+10.2%** over the obvious
`min(want, room)` rule on the standard bed (284,199 against 257,986 at two
stops). The reason is the ladder: `infra_step_price` is geometric, so past the
whole Band where a bill outgrows a hold, `min(want, room)` *is* `room` — the first pile
takes everything and the milk run switches itself off in exactly the regime where
development happens. `an_intermediate_stop_takes_its_share_and_leaves_the_rest`
pins all three cases.

~~Two things are deliberately left alone. The **base rock stays welded** to the
hauler's own miner: `Shuttle::base` is immutable, every leg starts and ends
there, and re-pointing *it* is R-O89's rejected arm at −52.3% (§6.20).~~
**Superseded at T-147:** `Shuttle::base` is the pile or center the hauler last
set out to load at, chosen by `plan_next` (appendix §D.55). And the
`want` each stop reads is **net of the cargo already aboard**, so a run does not
fetch the same color twice and land short in the third.

**Cost, stated rather than discovered later.** `next_pickup` is
`O(piles this player works)` on one of the engine's hotter paths, which
`AGENTS.md` §4 would otherwise forbid. It runs only when a leg has a stop left,
so it is one scan per outbound leg rather than per arrival, and it is measured at
the ~5% of `ns/event` above. Carried as **T-93**.
**Resolved at T-93** for `plan_next`, its successor: the piles are kept in a
grid of 24-ly cells, and a cell whose upper bound cannot enter the shortlist is
not read. The choice is unchanged to the bit (appendix §D.71).

#### The mechanism check moved — for the first time in four interventions

`bank_mix`'s payable fraction was the stated acceptance criterion, written down
before the measurement, and it had sat at **0.043** through T-81, R-O89's pickup
arm and T-90:

| | stops = 1 | stops = 2 | stops = 3 |
|---|---|---|---|
| payable fraction, median | 0.043 | **0.052** | 0.053 |
| infrastructure builds | 268 | **335** | 340 |
| dominant color share, median | 0.871 | 0.866 | 0.866 |
| banked kt that cannot pay a whole Band | 99.7% | 99.5% | 99.5% |

#### Why 99.5% of the bank is still dead — freight is 1.73% of it

The payable fraction moved by a fifth and the dead share by two tenths of a
point, against a **+55%** objective. Both are true, and the census that
reconciles them is new (`examples/bank_mix`, provenance block):

| into a center's bank, seed 1, 800 yr | kt |
|---|---|
| **local mining** — `sys_production_tick` step 1, the center working its *own* planet | 359,417 |
| **hauled in** — every freighter delivery in the run | 6,321 |
| | **freight is 1.73%** |

and on the other side, **outposts dug 2,999,421 kt of which 0.21% was ever
collected.**

So the atomicity has a second floor one level below hauling: **a center's bank is
98.3% its own single-colored planet**, and no freight rule can reach that ore
because it never passes through a hull. Carried as **T-92**.

**The lesson is not "the channel was too small to matter" — it is the opposite,
and it is the transferable part.** Mass was never the binding resource: the
empire banks 360,000 kt it cannot spend. A **conjunction** makes the *minority*
color the whole constraint, so a channel carrying 1.7% of the mass carried 100%
of the scarcity, and fixing its composition was worth +55%. `AGENTS.md` §2's rule
is to check whether the resource a change buys is binding; T-91 says to check
**which** resource, because an aggregate that is plainly slack can contain a
component that is not.

### 6.25 T-94 — the population logistic is solved, not stepped

**`dx/dt = r·x·(1 − x/K)` has a closed form and the engine was not using it.**

```text
x(t+Δ) = K·x / (x + (K − x)·e^(−rΔ))
```

The ceiling is constant across a tick — `K = min(hab, bio_max)` and `bio_max` is
the *pristine* biosphere (R-O66), not the standing stock — so the population step
is an **autonomous** logistic over the interval. Biomass enters afterwards, as a
throttle on the draw, so it never couples into the integration. `settler_target`
has been pricing colonization off the exact solution's inverse
(`t = ln(S/(K−S) · (K−x₀)/x₀) / r`) since R-IND11, so the engine already held
both: a policy reasoning about the true curve, and an economy walking a crude
approximation of it.

**How crude.** Homeworld population at 300 yr, seed 1, 3 seats
(`examples/pop_trace`):

| `cycle_years` | 50 | 25 | 10 | 5 | 1 | 0.25 |
|---|---|---|---|---|---|---|
| Euler | 1,154 | 2,289 | 3,532 | **4,333** | 5,325 | 5,491 |
| **closed form** | 5,288 | 5,646 | 5,371 | **5,395** | 5,573 | 5,555 |

T-88 refined the tick from 50 to 5 and bought +21% work-years; that was buying
back truncation error ten times a year. **At the refined tick the Euler step is
still 21% short**, and the closed form is flat across a 200× range of step sizes
— the residual spread is the expansion loop's own seed noise, not the
integrator.

**Measured on the standard bed, 800 yr, at the shipped `cycle_years = 5`:**

| | work-years | colony-years | yr/s | ns/event |
|---|---|---|---|---|
| Euler | 284,199 | 761,631 | 49.9 | 52,879 |
| closed form | 293,919 | **811,581** | 50.4 | 50,637 |

Pooled over eight seeds including four the change was not chosen against:
**+6.57% ± 1.14 colony-years, 8/8 seeds (5.7 SE)**, work-years **+6.30% ± 6.30,
5/8 — noise**. Throughput is **unchanged**: one `exp` per center per tick is
below the run-to-run variance, and `ns/event` if anything falls. Netcode §6 H4
settles the portability question — transcendentals ship inside the WASM module.

**Three things it retires.**

- **Design law #11's `r < 2` ceiling was a property of the Euler step.** T-64
  derived it from the conjugacy to the logistic map with `μ = 1 + r`, which is
  true of `x + r·x·(1 − x/K)` and of nothing else. `e^(−rΔ) ∈ (0, 1)` for every
  positive `r`, so the closed form is monotone at any rate.
  `the_logistic_is_monotone_at_any_growth_rate` asserts it from both directions
  out to `r = 1000`.
- **The clamp at `K` stops being load-bearing.** `AGENTS.md` §2 records it as
  *hiding* a too-large `r` — collapsing the logistic into a step function that
  filled a world in one cycle and scored well doing it. It can now only fire on a
  last-bit rounding, and is written as the interval the mathematics already
  guarantees.
- **The overshoot *below* `K` is gone, and it was truncation error.** A `Band II`
  population on a `Band I` world went to **zero** in one tick under Euler
  (`x + r·x·(1 − x/K)` at `x = 31.6·K` is `−52.9·K`, clamped); it now decays
  **31.62 → 8.88 kt**, a 72% die-off in five years, converging on the ceiling
  from above. **The collapse survives, the undershoot does not** — which matters
  because its severity was a function of `cycle_years`, so the outcome of an
  attack on a world's habitability was being set by a performance knob.

**What it does not do is buy the tick back.** At `cycle_years = 50` the closed
form scores **+33% work-years and +28% colony-years against Euler at the same
cost** — so if the tick must be coarse, this is a large free gain. But exact @ 50
is still 29% below exact @ 5 (207,351 against 293,919, colonies 2,378 against
3,086), so `cycle_years` is doing a **second job** beyond integration: it
quantises when a center mines, crosses a `PopBands` edge, and re-decides.
Separating that job from the integration step is **T-95**.

| config | work-years | colony-years | colonies | yr/s | events |
|---|---|---|---|---|---|
| Euler @ 50 (pre-T-88) | 155,985 | 472,888 | 2,306 | 110.4 | 116k |
| exact @ 50 | 207,351 | 603,719 | 2,378 | 103.8 | 140k |
| exact @ 25 | 261,616 | 717,331 | 2,800 | 73.3 | 171k |
| exact @ 10 | 294,495 | 784,731 | 3,066 | 52.6 | 227k |
| **exact @ 5 (shipped)** | **293,919** | **811,581** | **3,086** | 49.6 | 283k |

`cycle_years = 10` is now within noise of 5 on work-years and colonies for **20%
fewer events** — a cheaper operating point that did not exist under Euler, and
the first thing T-95 should re-examine.

**What it consumes.** `growth_rate = 0.873` was ratified (R-O84) against the
Euler trajectory, and `AGENTS.md`'s rule applies: the operating point has moved,
so every gradient measured on it is spent. The value is **carried, not
re-ratified** — re-measuring it is part of T-95, and the plateau map R-O84 warns
about has to be redrawn anyway because its step structure came from counting
50-year cycles to a band edge.

### 6.26 R-O94 / T-98 — the hauler's hull is a forecast, not a constant

**`role_hull_type(Role::Freighter) => MediumSystems`**, with the doc comment
*"spec: MSV/GSV, picking the cheaper."* Correct under the pre-R-O58 ladder, where
fragmenting genuinely was cheaper per unit hauled; backwards since. Cost per
kilotonne hauled is **0.109** for a Medium against **0.032** for a General. It
survived because the General hull's turnaround made it a bad idea anyway, and
§6.24 removed that.

**The rule is throughput per mineral — design law #3's own quantity:**

```text
flow  = min(supply_rate, demand_rate)       kt/yr, the binding side
load  = min(capacity, flow · round_trip)    what the hold actually carries
score = load / round_trip / hull_cost       kt delivered per year, per kt of hull
```

| term | what it reads | cost |
|---|---|---|
| **supply** | this rock's yield into this player's pile — deposit, crowding factor at the crew being built, mining cadence. The expression `sys_mining_tick` runs, read forward | `O(1)` |
| **demand** | what the destination can turn into objects: `slips × berth_rate` | `O(1)` |
| **round trip** | solved, not assumed — the load depends on it and it on the load. Two fixed-point passes from a full hold | 12 √ per build |

**`min` is the point.** A thin rock cannot fill a big hold however hungry the
center; a center at one berth cannot spend a rich rock however fast it yields. So
the hull is sized to the *bottleneck* and the decision says "small hull here,
large hull there" rather than picking a global winner. On the standard bed at
800 yr it builds **4,750 Medium, 1,452 General and 211 Limited** haulers.

#### The liquidity term is most of the value, and the ablation is why it is known

The score is a **rate**: what a hull returns per mineral once flying. It says
nothing about the years spent saving for it. A General hauler returns 2.86× a
Medium's and costs **12×**, so a thin-banked center buys one big hull instead of
twelve cheap ones and stops expanding while it saves. That is design law #3's own
named counterweight — *indivisibility as a liability* — and a steady-state rule
cannot see it.

The fix needs no constant: the candidate set is what the center could pay for
**now**, alongside the crew it is buying. Early, banks are thin and the cheap hull
wins because it is the only one there; late, the forecast decides on merit.

| pooled over 8 seeds, vs §6.24 | forecast alone | **forecast + liquidity** |
|---|---|---|
| work-years | +51%, 5/8 | **+170.1% ± 16.2, 8/8 (10.5 SE)** |
| colony-years | **−17%, 1/8** | **+9.54% ± 4.19, 7/8 (2.3 SE)** |
| throughput | +53% | **+73%**, `ns/event` −46% |
| `all_fair_counts_run_and_expand` | **founds nothing in 40 yr** | passes |

Landed as one change, the whole thing looks like a development gain bought out of
the expansion loop, and the honest response would have been to revert it. **Two
changes addressing one diagnosis, ablated apart** — R-O89's standing lesson,
applied before there was anything to explain.

#### The mechanism check: freight is 1.73% of a bank no longer

T-92 measured freight at **1.73%** of everything that ever entered a bank and
named it the ceiling on every further freight fix. This is that ceiling moving,
and it is the direct reading rather than the objective:

| seed 1, 800 yr | T-91 | **T-98** |
|---|---|---|
| freight share of bank inflow | 1.73% | **14.70%** |
| hauled into banks | 6,321 kt | **90,563 kt** |
| outpost ore ever collected | 0.21% | **2.30%** |
| payable fraction, median | 0.052 | **0.083** |
| banked kt that cannot pay a whole Band | 99.5% | **97.5%** |
| infrastructure builds | 335 | **601** |

Bigger haulers on rich rocks move **14× the tonnage**, and because the milk run
(§6.24) mixes colors *within* a hold, that tonnage is payable rather than piling
up mono-colored. The two changes compose; neither would do this alone.

**T-92 is advanced, not closed.** 85% of bank inflow is still the center mining
its own single-colored ground, and 97.5% of the bank still cannot pay a whole Band.

#### What it costs, and it is not nothing

**Colony count falls 6.1%** (3,100 → 2,912, mean over eight seeds) while
colony-*years* rise 9.5%. Worlds are taken markedly earlier and the tail is
shorter: minerals that used to buy the last few hundred colonizers now buy
haulers and whole Bands. On a `k_high`-saturated bed that is a deepen-versus-expand
reallocation made on better information, and it is the same shape as R-O66's
−178 colonies — a policy question for `expand_bias` and T-20, not a defect. It is
recorded here rather than left for the next reader to find in a table.

## 7. Trade, development freight, and what needs a pact

The third gap in §0, and the answer turns out to be the same mechanism as
inter-empire trade with a different owner at the far end.

### 7.1 The default transaction — balanced in value, no pact required

**An exchange between two empires whose trade balance is even *in value* requires
no pact and no card.** It is the default, always-available transaction, and it is
what makes the Exchange a market rather than a diplomacy minigame.

**Value is not kilotons.** They start equal — at first a kilotonne of Cyan is
worth a kilotonne of Yellow — and they diverge as the game develops, because
**value is set by demand, and demand is Doctrine.** An empire whose Doctrine is
pushing fabrication wants Yellow; one pushing extraction wants what its works
cost. The sole-Yellow Production route (§5.2) is therefore not just a price on a
tree — it is a **standing bid** that moves the market price of Yellow for
everybody.

That is the property worth protecting: the Exchange prices minerals off what
empires are actually *doing*, so §5's color differentiation and
`Hyades_politics_trade_and_intelligence.md`'s market are the same system seen
from two ends.

### 7.2 What requires a card

| Transaction | Needs | Why |
|---|---|---|
| **Balanced exchange** (even value) | nothing | the default |
| **Deficit** — giving more value than you get | a card | a gift is a commitment, and commitments are what the standing layer prices |
| **Forging a pact** | a card | |
| **Breaking a pact** | a card | |
| **Smuggling** — trade that evades an embargo or a pact | a card | supported, deliberately |

The shape: **the market is free, and everything that bends it is a card.** A
player may always trade at par with anyone; running a deliberate deficit — the
classic entanglement move — is a play, not a transaction.

> **Amended: inter-empire settlement happens at a shared outpost**
> (`Hyades_politics_trade_and_intelligence.md` §10.6, author's ruling). Goods
> change hands at a worked rock both parties already call at — caravan trade —
> and the buyer's own freighter carries them home on the leg it was already
> flying. **A foreign hull near a colony is a card, not the default.** §8.1 is
> untouched: the mass still crosses real space and is still attackable; the
> voyage is the existing haulage leg rather than a new cross-empire one.

### 7.3 Development freight

Within an empire, the same machinery closes gap 3. Minerals are already hauled
between worlds by need (`most_needed_center`, design law #5). A **development
route** is that freight with its destination spending on *works* rather than
hulls:

- the **route** is a freighter leg, with the same distance discount and the same
  light-lag as any other;
- the **decision** is Doctrine — a `develop_bias` share of a center's output
  aimed at raising other worlds rather than building at home;
- the **spend** happens at the destination, on its works ladder, in its colors.

Two things this gets right by construction: **it is neither instant nor free**,
so a distant colony is genuinely harder to develop than a near one — the geography
the engine is built on applies to development automatically; and **it is the same
mechanism as §7.1**, so `sim §2a`'s existing claim that "commerce can raise a
partner's infrastructure… and embargo a way to let it decay" is implemented
rather than merely asserted.

**Status.** The route and its discount landed at R-MX8 (`Hyades_matching.md`
§8.5, `RATIFIED`) for a center's **abundance**, meaning its holding above its own
next works bill. `develop_bias`, which ships part of what a center could spend
at home, is `OPEN` and not built (T-76).

---


### 7.4 ~~R-O91 — the ranking has a color term and it reads a constant (T-90)~~ — **implemented and refuted**

**Three times now the answer has been a missing term rather than a mistuned
one.** λ: freighter routing had no distance component at all (coverage
14.4% → 38.3%). R-O89: the freight *load* leg had no color component at all
(+8.4% work-years). This is the third, and it is one step further back — the
decision that puts a mining pair on a rock in the first place.

> **Superseded (T-147):** the weight is now the empire's color price read from
> its holdings (`RankContext::color_price`, autopilot spec §3.9, the author's
> ruling); the archetype weight below is retired. Kept as the record of R-O91.

`BaselineAutopilot::rank` scored a world's mineral worth as

```text
base_mineral = Σ_c  scarcity_c · Band(m_c)
mineral_value = base_mineral · (1 + mineral_pressure_gain · mineral_pressure)
```

so there **is** a per-color weighting, and it is the wrong one:

| term | what it is | what it should be |
|---|---|---|
| `scarcity_c` | set **once at game start** from the homeworld's archetype — `2.0` on the archetype's poor color, `1.0` on the others — and never written again | the empire's *live* per-color shortfall |
| `mineral_pressure` | live, but a **scalar** | per color |

So the empire can say *"mine more"* and can never say *"mine **Cyan**"*. A center
whose pairs happen to sit on Magenta rocks accumulates Magenta forever, and
§6.23's 99.7% follows directly.

**Why this and not pickup re-routing.** Need-routing the pickup leg was measured
at R-O89 and costs **−52.3%**, with three explanations refuted and the cause
still open — it breaks the 1:1 miner↔hauler pairing every trip. Outpost
*selection* is a different intervention: it is made once, at build time, it
leaves the pairing intact, and it is where `AGENTS.md` §4 says a decision of this
kind belongs (evaluated when a center actually orders a pair, on data it already
reads).

**R-O91 is the shape of the live term**, and it has to answer two things the
static one did not:

- **Whose shortfall?** The *center's* own bill is the thing that fails, but a
  center orders pairs for rocks it will haul from, so a purely local reading
  makes every center chase the same color at once. The empire's aggregate is
  the other extreme and is what the `freight_gap` census shows is already
  balanced (171x–2,356x supply on every color), so it would say nothing.
- **Is it farmable?** `AGENTS.md`'s invariance rule applies: a term that reads
  live holdings can in principle be moved by a card that changes holdings without
  changing the world. Scarcity read from *bills outstanding* rather than from ore
  on hand is the candidate that is not.

**T-90 is the work.** It is a selection change and the objective to measure it on
is work-years, with `bank_mix`'s payable fraction as the mechanism check — a fix
that does not move **0.043** has not done what it claims, whatever the objective
says.

> **Outcome: refuted, and the criterion was right.** T-90 moved the payable
> fraction 0.043 → 0.043 at every gain from 0 to 16 and cost −3.30% colony-years;
> the term is a real defect and is not the cause. What moved it was **T-91's milk
> run** (§6.24, R-O92) — the unit of delivery, not the selection over units.

#### Implemented, and the mechanism check refused it

`local_scarcity(base, bill, bank, gain)` computed the weight from the deciding
center's own shortfall — `scarcity_c = base_c + gain · short_c / max_c short_c`,
reducing exactly to the old constant when nothing is short. The diagnosis above
is correct about the code and **wrong about the consequence**:

| | payable fraction (median) | dead share | colony-years |
|---|---|---|---|
| before | 0.043 | 99.7% | — |
| T-90, `gain = 1` | **0.043** | **99.7%** | **−3.30% ± 0.49, 0/4** |

Work-years moved +1.12% ± 4.31, 2/4 — noise. The acceptance criterion written
*before* the measurement is the one that fired.

**And it is not a gain that is too small**, which is the other thing that number
could have meant. Swept across a 16x range (`BM_GAIN`):

| `local_scarcity_gain` | 0 | 1 | 4 | 16 |
|---|---|---|---|---|
| payable fraction (median) | 0.043 | 0.043 | 0.057 | 0.045 |
| dead share | 99.7% | 99.7% | 99.7% | 99.7% |

The axis is inert **for this purpose**, at any gain. Reverted.

#### Why, and it is provable rather than inferred

Three facts, and the third is a property of the code rather than a statistic:

1. **The empire already mines a balanced mix.** Player 0's outpost holdings are
   957,501 / 905,242 / 626,097 kt across Cyan / Magenta / Yellow — and T-90 moved
   them to 1,071,637 / 898,554 / 629,321, which is neither a large change nor a
   needed one. *Selection was never the shortage.*
2. **A rock is one color** — mean dominant share **0.789** over 6,725 sources
   (T-81).
3. **A hold is loaded from exactly one rock.** `sys_freighter_arrive` fills from
   `self.outpost_stock.get_mut(&(p, sh.outpost.0))` — a single map entry, the
   pile at the one rock this hauler is standing on.

So **every delivery in the engine is mono-colored by construction**, and a bank
is a sum of mono-colored lumps. No rule that chooses *which* rock, or *which
center a lump goes to*, can change that: selection and routing both operate on an
indivisible single-source load. This is also why R-O89's pickup-routing arm
failed — it re-chose the rock and still delivered one color per trip.

> **If every unit of delivery is atomic in the dimension you need to mix, mixing
> is not a routing problem.**

That is the general form, and it says what the successor has to be: a hold
assembled from **more than one source** — a milk run — or a transfer between
centers that lets a 275 kt Magenta hoard pay for someone else's Cyan. **T-91.**

**R-O91 is answered rather than open.** The ranking's color term *is* a
constant, that *is* a defect in its own terms, and correcting it does not reach
the banks. Making it live again is only worth revisiting once a delivery can
carry more than one color — at which point local scarcity has something to
select *for*.

## 8. Why the engine needs all six minerals

The economic thesis: **the best war machine requires all three basics and all
three supers, and no single empire's territory supplies all six at scale.**
Trading partners, piracy, theft or conquest are the only ways to close the gap —
and that is the hard choice the game is about.

This document contributes three pressures, and **none of them is a rule
forbidding self-sufficiency** — each is a gradient that makes it expensive:

- **Works are color-differentiated (§5).** Your development ramp is priced in
  colors your ground may not hold, so *growth itself* is a reason to trade, not
  only armament.
- **The highest ceiling is sole-colored (§5.2).** The tallest industrial route
  is payable in one color, so the empire that wants it and lacks the color has
  a standing demand — the thing an Exchange needs to price.
- **Development is transferable (§7.3).** Because industry can be shipped, that
  demand has a supply. Without §7 the color pressure would be a tax; with it, it
  is a market.

### 8.1 Refined mass traverses real space (R-IND7, resolved)

**Minerals, supers and apex must physically cross the theater, so they can be
attacked, diverted, stolen and blockaded.** Nothing teleports. This is the
addition that turns §8 from a set of price gradients into a *military* problem,
and it is the load-bearing half of the economic thesis.

Everything follows from taking it literally:

- **A trade is a voyage.** §7.1's balanced exchange is not a ledger entry; it is
  freight, on a leg, under light-lag, with a hull that can be intercepted. The
  Exchange prices the *contract*; the freighter carries the *goods*, and the gap
  between the two is where piracy lives.
- **A supply line is a target, and it is the softest one an empire has.**
  `Hyades_politics_trade_and_intelligence.md` §3.3 already needs escrow,
  settlement, default and theft; this is why. Blockade is not a special rule — it
  is the ordinary consequence of a fleet sitting on a route that must be flown.
- **Refining has a location.** The `3 basics → 2 supers → 1 apex` ladder
  (`Hyades_galaxy_and_autopilot.md` §4.2, cost curve §5.0) consumes precursors
  *somewhere*, so the precursors must be hauled to that somewhere. Concentrating
  synthesis is efficient and makes one place worth attacking; dispersing it is
  safe and slow. **That is a real strategic choice and it exists only because
  mass moves.**
- **The scarcity becomes positional, not just geological.** An empire can sit on
  all six colors and still be unable to *use* them, because the routes between
  the deposits and the forge run through somebody else's reach. Conversely a poor
  empire astride a corridor has something to sell that is not ore.

**Why this is what makes the thesis work.** §8's three pressures — color-priced
works, a sole-colored tall route, transferable development — establish that
empires *need* to trade. Traversal is what makes trading *risky*, and therefore
what makes the alternatives real: piracy, theft, blockade and conquest are all
just interventions on a route, and they are available precisely because the goods
are on a ship rather than in a spreadsheet. **Take traversal away and the
alternatives to trade collapse into flavour text**, because there would be
nothing physical to interdict.

It also disciplines this document's own proposals. Development freight (§7.3) is
attackable, so *developing a distant colony is a military exposure* and not only
a logistical cost. And T-66's hauling bill stops being pure overhead: freight is
the surface the whole war economy acts on, so the fix there must make hauling
*cheaper*, never *abstract*.

**Engine consequence:** the Exchange (T-01, `matching.rs`) must settle into a
**freight leg**, not a transfer. Matching decides *who trades what at what price*;
delivery is an ordinary voyage that can fail. **R-IND10:** what happens to a
matched contract whose carrier is destroyed — does the loss fall on buyer,
seller, or an escrow the politics spec already sketches?

### 8.2 What is deferred

Supers and apex *as a works input* — the mid- and late-game boosts that raise the
ceiling — are **R-IND6**, deliberately deferred: they should not be designed until
the basic ramp is measured, because their whole job is to bend a curve that does
not exist yet. §8.1 is not deferred with them; it is a property of how *all*
refined mass moves, and it applies from the first freighter.

**Since the author's ruling on tiers** (`Hyades_trees_and_card_value.md` §4.6),
supers and apex are consumed by **tier-3 Design writes and win conditions**,
not by works. R-IND6 stays `OPEN` and is not the path refined material takes
into the economy; it would be a second consumer if ever designed. Refined mass
traverses space as §8.1 requires: haulers carry supers and apex toward a
center's refined need, and Exchange contracts deliver them to a shared rock
(`Hyades_matching.md` §8.7).

---

## 9. Captured Infrastructure — R-IND8

**Open, and to be resolved in this spec rather than in code.** When an empire
takes a developed world, what does it inherit?

The two halves come apart, and the asymmetry is the interesting part:

- **Improvement costs shift trivially.** Future works on that world are priced in
  the *captor's* tree colors and Doctrine (§5), because the price is a property
  of who is building, not of what is built. This part is easy and almost
  certainly right.
- **Current production may not shift at all.** The standing stock was built by
  someone else, to someone else's Design, and the argument for it carrying on
  unchanged is that a fabricator is a fabricator. The argument against is that
  Design coefficients are the captor's, so an inherited work would silently
  perform at rates the captor never paid for — in either direction.

Three candidate resolutions, none chosen:

1. **Inherit the stock, apply the captor's coefficients.** Simplest; means
   capturing a Production world hands a Growth empire a forge it could not have
   built and cannot fully use.
2. **Inherit the stock at the *builder's* coefficients until re-worked.** Richest:
   captured industry is a distinct, decaying asset, and there is a real decision
   about whether to re-tool it.
3. **Inherit a fraction and re-tool from there.** The conquest analogue of R-O59
   slag.

The question interacts with R-IND2 (warding) and with whatever answers R-O47b's
no-retroactive-refits rule implies for installations rather than hulls — a
captured work is the same shape of problem as a Design write reaching a hull
already in the field.

---

## 10. Engine work items

Dependency order. Each is small; the order matters more than the size.

| # | Item | Blocked on | T-code |
|---|---|---|---|
| 1 | `K = min(hab, bio_max)` — drop infrastructure from the minimum (§1.1) | — | **T-67** |
| 2 | `t_build` from hull mass — replace flat `build_years` (§3.2) | — | **T-68** |
| 3 | Slips: concurrency linear in `F` (§3.2) | 2 | ~~**T-69**~~ — **done**, §6.12a |
| 4 | Infrastructure stored as kilotons; the Band is a reading (§1.3) | 1 | **T-70** |
| 5 | Extraction law: `N(S)` veins per deposit, `W = N^(1−β)·n^β`, one law for crews and works (§4.3) | — | ~~**T-71**~~ — **done**, normalized per §4.3b |
| 6 | `miners_per_outpost` becomes a target *fraction of `N(S)`*, not a hull count (§4.5) | 5 | ~~**T-72**~~ — **done**; the old knob is removed, not retained |
| 7 | Works: color-differentiated infrastructure price (§5.1) | 4 | **T-73** |
| 8 | Extraction and fabrication rates from Infrastructure × allocation (§2) | 4 | ~~**T-74**~~ — **done**, §6.12; extraction's half superseded by §4.3a |
| 9a | `Works` struct + the CardId-ordered fold + the commutativity property test (§6.7) | 4 | **T-75a** |
| 9b | `Doctrine` allocation vector wired to the fold (§6.2) | 9a | ~~**T-75b**~~ — **done**, §6.13 |
| 10 | Development freight and the balanced-exchange default (§7) | 7 | **T-76** |
| 11 | Exchange settles into a **freight leg**, not a transfer — refined mass traverses real space (§8.1) | T-01 | **T-77** |

**Item 1 first, and alone.** It is one deleted `.min()`, it unblocks every card
that attacks Infrastructure, and it invalidates R-O76's measured result — so it
wants its own measurement rather than being folded into a larger change.

**§6.7 is the sequenced version of this table and takes precedence over it.** It
orders the same work so the layering lands **inert** — the state exists, the fold
runs, the pipeline reads it, and with no cards played every coefficient is `1.0`
and every weight vector is `(1,1,1)`, so the bed is bit-identical. Only then does
anything switch on.

**Item 2 is the other one worth doing early**, because it is a behavior change
with a known guard and a predicted sign, and because leaving the flat-time
artifact in place contaminates every later measurement.

---

## 11. Open R-code register

| Code | Question | Where |
|---|---|---|
| ~~R-IND1~~ | ~~Population above `K` must decline rather than crash~~ — **resolved: infrastructure leaves `K` entirely**, so the crash cannot be triggered by an industrial strike. Habitability and biosphere strikes still crash population, intentionally. | §1.1 |
| **[R-IND2](https://github.com/dwindlehop-pixel/hyades-4x/issues/192)** | Is warding a third allocation share, or a Design hardness coefficient? | §2 |
| **[R-IND3](https://github.com/dwindlehop-pixel/hyades-4x/issues/193)** | Works coefficients — Expansion's per-kt advantage, Production's ceiling, the crossovers. MC question. | §5.3 |
| ~~**R-IND4**~~ | ~~Commutativity as a property test over the card list~~ — **resolved (T-75a/T-75b).** Two tests: the fold's algebra (`cards`) and the empire state the simulation reads (`sim`). The second is the load-bearing one — a broken `apply_card_effect` passes every test of the first. | §6, §6.13 |
| ~~R-IND5~~ | ~~May a development route target a rival's world?~~ — **resolved: balanced-value exchange needs no pact; deficits, pacts, pact-breaking and smuggling are cards.** | §7 |
| **[R-IND6](https://github.com/dwindlehop-pixel/hyades-4x/issues/194)** | Supers and apex raising the works ceiling — deferred until the basic ramp is measured. | §8 |
| ~~R-IND7~~ | ~~The economic-thesis addition~~ — **resolved: minerals, supers and apex traverse real space**, so they can be attacked, diverted, stolen and blockaded. Nothing teleports; a trade is a voyage. | §8.1 |
| **[R-IND8](https://github.com/dwindlehop-pixel/hyades-4x/issues/195)** | What an empire inherits when it captures developed Infrastructure. | §9 |
| **[R-IND9](https://github.com/dwindlehop-pixel/hyades-4x/issues/196)** | The extraction tail past `N(S)` — flat, or a shallow seam at floor grade. | §4.3 |
| **[R-IND19](https://github.com/dwindlehop-pixel/hyades-4x/issues/197)** | §4.3's `ε·S·W` double-counts the deposit — output goes as richness squared and a rich body is stripped in one tick. **Decided: the engine uses `W/N`, i.e. `(n/N)^β`,** which preserves every ratio §4.3 asserts and differs only in an absolute scale `ε` absorbs. Open only in whether the spec's own formula should be rewritten or annotated. | §4.3b |
| ~~**R-O68**~~ | ~~The deepen/expand comparison is between incommensurable quantities~~ — **resolved (T-51).** Both sides are now `rank` score per kilotonne committed: `score / outward_cost` against `w_k · min(1, headroom) / infra_cost`. `reinvest_bias` is an odds ratio with a state-dependent crossover. Bit-identical below `b = 0.96`; the old form's cliff at 0.9 moved to 1.0. | §6.18 |
| **R-O86** | ~~Both survey tests read the wrong quantity~~ — **resolved.** `candidate_count` has median **0** and max **164** against a ratified `survey_reserve` of 1024, so the reserve test is a constant `true`; and `candidates.is_empty()` pre-empted the only live deepen path. Worse, `apply_build_with` spent the minerals *before* `launch_survey` declined to spawn anything: **1,779,509 hull builds against 18,093 hulls** at the 4,000-yr horizon, i.e. 99.0% of production was mass destroyed (design law #11). Fixed with `survey_frontier`; colony count identical, colony-years +0.007%, **5.6x throughput**. | autopilot §6b |
| ~~**R-O87**~~ | ~~Tune `reinvest_bias` against work-years rather than colony-years~~ — **resolved: there is nothing to tune.** Deepening and founding buy **exactly the same works per mineral** at `eta_works = 1` (design law #11 via R-O57/T-70), so the knob is works-neutral by identity. The best screen point scored +2.33% ± 0.96 on the standard four seeds (4/4 positive) and **−1.70% ± 2.42 on four it was not chosen against**; pooled over eight, **+0.32% ± 1.42**. Held at **0.5**. `eta_works` is the lever this is not. **§6.19a corrects the reasoning**: the identity is about stock, the *flow* argument favors deepening (+29% hull/yr for 9 colonizers), and what eats it is a homeworld already at whole Band II, `slips` pinned at 2, and a declined build costing **29.6 yr** of yard time against 1.5 yr after a build (T-88). | §6.19, §6.19a |
| ~~**R-O88**~~ | ~~There is no build-wide axis~~ — **resolved, option C.** `fab_cap` bounds the rate **per berth** (quality); `slips` reads the fabrication share of the **stock** (quantity, unbounded). `fab_cap` 0.2 → 0.1 is a re-denomination: per-berth turnaround is **bit-identical** at every playable whole Band, and §3.3's schedule now reads off one constant. `slip_throughput` deleted; berth size derived from the Limited hull (**placeholder anchor**). Berths at whole Band II: 2 → **17**. Fleet-years **+26–34%**, throughput 88.7 → 110.7 yr/s, colony count flat. Also drops the `t_lead` defect — there is no per-planet rate left to fail to reach — and takes T-88's after-idle gap 29.6 → 7.6 yr. | §3.2, §6.3, §6.19b |
| ~~**R-O94**~~ | ~~The hauler's hull is a constant, and the constant is backwards~~ — **resolved: it is a forecast.** `freighter_hull` sizes the hull to `min(supply_rate, demand_rate) × round_trip` and ranks on delivered kt per year per kilotonne of hull — supply is the rock's own yield, demand is the destination's fabrication throughput, both `O(1)`, and the round trip is solved rather than assumed. **+170.1% ± 16.2 work-years, 8/8 (10.5 SE)**, colony-years +9.54% ± 4.19 (7/8), throughput **+73%** with `ns/event` −46%. **The liquidity term is most of it**: without capping candidates at what the center can pay now, the same rule scores +51% work-years and **−17% colony-years on 1/8 seeds** and founds nothing in forty years — design law #3's *indivisibility as a liability*, which a steady-state rate cannot see. Mechanism check: freight's share of bank inflow **1.73% → 14.70%**, ore collected 0.21% → 2.30%, payable fraction 0.052 → 0.083, infrastructure builds 335 → 601 — so **T-92 is advanced**, with 85% of inflow still the center's own ground. Cost: **colony count −6.1%**, a deepen-versus-expand reallocation on a `k_high`-saturated bed. Demand was a *ceiling*, not this hauler's share; **T-99 made it the share**, `fabrication_rate / (n + 1)` (growth spec §5.9a, appendix §D.69). | §6.26 |
| ~~**R-O93**~~ | ~~The population logistic is integrated with a forward Euler step at `r·Δ = 0.873`~~ — **resolved: it has a closed form.** `x(t+Δ) = K·x / (x + (K − x)·e^(−rΔ))`; the ceiling is constant across a tick so the step is autonomous, and `settler_target` was already pricing colonization off this solution's inverse. The Euler form was **79% low** at `cycle_years = 50` and still **21% low** at T-88's refined 5. **+6.57% ± 1.14 colony-years, 8/8 seeds (5.7 SE)** replicated on four seeds it was not chosen against, work-years noise, **throughput unchanged** (one `exp` per center per tick is under the run-to-run variance). Retires three things: **design law #11's `r < 2` ceiling** (a property of the Euler map, not the model), the load-bearing **clamp at `K`**, and the **undershoot below `K`** on an over-capacity world — the collapse survives (31.62 → 8.88 kt in one tick), the overshoot does not. Consumes R-O84's ratification of `growth_rate = 0.873`, which is carried rather than re-measured. It does **not** buy the tick back: exact @ 50 beats Euler @ 50 by +33% work-years at the same cost but is still 29% below exact @ 5, so `cycle_years` has a second job — **T-95**. | §6.25 |
| ~~**R-O92**~~ | ~~Every delivery is mono-colored because a hold is filled from exactly one rock~~ — **resolved: the milk run (T-91).** An outbound leg may visit `max_pickup_stops` piles before turning for its destination; the final stop fills the hold as R-O89 does and every earlier one takes each color capped at what is still wanted **and** at its proportional share of the hold. **Ratified at 2: +55.13% ± 4.65 work-years, 8/8 seeds (11.9 SE)**, replicated on four seeds it was not chosen against, colony-years +2.1%/+3.8% on the two beds, ~12% throughput. Two is a **peak** — 1/2/3/4/6 score 184k/**284k**/261k/236k/190k — and the share cap is worth +10.2% over `min(want, room)` because a geometric bill outgrows a hold. The stated acceptance criterion moved for the first time in four interventions: payable fraction **0.043 → 0.052**, infrastructure builds 268 → 335. ~~`base` stays welded to the hauler's own miner (re-pointing it is −52.3%).~~ Superseded at T-147: every stop is priced and `base` moves (appendix §D.55). **What it does not reach** is carried as T-92: freight is **1.73%** of everything that ever enters a bank, the other 98.3% being `sys_production_tick`'s local mining of the center's own single-colored planet. Scan cost is T-93. | §6.24 |
| ~~**R-O91**~~ | ~~**The ranking's color term reads a constant.**~~ **Implemented and refuted — the term is a real defect and not the cause.** Live local scarcity moves the payable fraction from 0.043 to 0.043 and the dead share stays at 99.7% **at every gain from 0 to 16**, while costing **−3.30% ± 0.49 colony-years, 0/4 seeds**. Reverted. The reason is provable from the code: the empire already mines a balanced mix (957k/905k/626k kt), a rock is one color (0.789), and **a hold is filled from exactly one rock** — so every delivery is mono-colored and no *selection* over single-source trips can assemble a payable mixture. The successor is **T-91**. Original text: `scarcity_c` is written once at game start from the homeworld archetype and never again, and `mineral_pressure` is live but scalar — so outpost selection can say *mine more* and never *mine Cyan*. Measured consequence: median bank dominant share **0.871** against the field's 0.789, and **99.7% of 360,517 banked kt cannot pay a balanced whole Band at any price**. Open question is the *shape* of the live term — whose shortfall it reads, and whether reading ore on hand makes it farmable. The work is **T-90**. | §7.4, §6.23 |
| **[R-O90](https://github.com/dwindlehop-pixel/hyades-4x/issues/198)** | **One freighter hold buys exactly one infrastructure whole Band** — 0.921 kt against a 0.900 kt step, **0.977 trips**, and the shipped defaults sit 2.3% above a cliff that halves colony-years and work-years. Nobody chose it: the hull ladder and the infra ladder were ratified separately and happen to meet there. Open question is *which* way to resolve it — make the coincidence deliberate (derive one anchor from the other) or remove the discontinuity (let a whole Band be part-paid across trips). Pinned by `one_freighter_hold_covers_one_infrastructure_band`, which asserts the margin exists and **not** that it is right. | §6.21 |
| ~~**R-O89**~~ | ~~Freight loads in proportion to the pile, not to what the destination is short of~~ — **resolved: the load leg had no color term.** T-81/R-IND17 gave the *delivery* leg one; nothing ever gave the *load* one, so with a single-colored field (mean dominant share 0.789) what went into a hold was decided by geology. `take_for_deficit` fills **along the destination's deficit vector**, topping up proportionally only when the pile cannot supply it. **+8.40% ± 1.86 work-years, 8/8 seeds, 4.5 SE**, replicated on four seeds it was not chosen against — on **the same tonnage** (20,259 → 20,292 kt over 26,800 → 26,746 trips), which is what makes it a color result rather than a hauling one. Deficit-proportional beats neediest-color-first by **+3.84% ± 0.20, 4/4**. ~~The **pickup site stays welded** to the hauler's own miner: need-routing it as well is **−52.3%**, and transit, per-hull throughput and hull recycling are each measured *not* to be the reason — the residual is open under T-76.~~ Superseded at T-147: the pickup is priced at every stop over piles and centers' abundance (appendix §D.55). The top-up past the deficit is retired with it. | §6.20 |
| ~~**R-O85**~~ | ~~Infrastructure is priced as if it were the scarce thing~~ — **resolved: it is not.** Post-R-O88 the ladder is **scale-free** — 0.555 kt/yr of output per kt of stock, a **1.8-year payback at every whole Band**. The bed banks 1,714,697 kt against a 19 kt whole Band and still sits at Band 1.442 with **none** at cap. Counted per decision: **0%** gated, **0.7–0.9%** outbid, **98.3%** cannot pay the bill — and **43.8–46.6% of all decisions hold the total and lack a color**. The constraint is **freight**, not price. See §6.19c; the work is T-76. | §6.19c |
| ~~R-O85, as originally framed~~ | ~~Infrastructure is priced as if it were the scarce thing.~~ The step above the founding whole Band costs nine colonizers (0.9 kt vs 0.10 kt); `fabrication_rate` saturates by whole Band II so the 19-kt and 780-kt steps buy +0.017 and +0.001 kt/yr; and `slips` is pinned at **2** from whole Band I onward because `fab_cap / slip_throughput = 2`. So the 756-Band sink is real and priced out of reach. Every candidate fix moves an MC-tuned surface and needs ratification. | §6.18 |
| ~~**R-IND21**~~ | ~~The mineral economy has no demand side~~ — **withdrawn, and it was the wrong diagnosis.** Colonies sit at Band 1.05 against a ceiling of 3.60 with **zero** at cap and 756 Bands unbuilt: the sink is enormous and Doctrine never asks for it. The cause was read as R-O68's dead deepen branch; §6.18 refined it — the branch is cold on its merits and the ladder is what prices the sink out (R-O85). | §6.17 |
| ~~**[R-IND22](https://github.com/dwindlehop-pixel/hyades-4x/issues/199)**~~ | ~~The development profitability test's three unknowns~~ — **resolved** (T-108): `u` linear and clamped; the step is scored at `K`; a step is refused only if it lowers worked stock, with no threshold above zero. Appendix §D.66. | §1.8 |
| ~~**R-IND23**~~ | ~~Does population reach work-years, and through which gate?~~ **Resolved by the author (T-125): staffing is on by default.** The per-color conjunction stays as ratified (T-73). With staffing on, the first Growth card reaches work-years through its multiplier; tuned to the author's 1.5–2.0x P92 target on the twelve-seat bed (appendix §D.4). The T-124 2x2 that framed the decision is appendix §D.3 | — | §1.8 |
| **[R-IND18](https://github.com/dwindlehop-pixel/hyades-4x/issues/200)** | Magnitudes for the composed extraction law — `ε`, `β`, `VEINS_PER_BAND`, and how `cap_ext`/`half_ext` land on it. The *form* is decided (§4.3a); nothing about its size is measured. | §4.3a |
| ~~**R-O74**~~ | ~~Founding settlers are conjured~~ — **resolved.** Settlers are debited from the founding center's population and the rest of the hold is loaded from its bank; a contested colonizer unloads both halves back home. | §1.7 |
| **[R-IND12](https://github.com/dwindlehop-pixel/hyades-4x/issues/201)** | How much a colonizer carries. **Model settled, magnitudes open.** Settlers are priced in time — what the seed saves the destination against what it costs the origin to regrow — discounted by transit; minerals are sized by the destination's intended build-out. The supply-side `endowment_fraction` is retired. | §1.7 |
| **[R-IND13](https://github.com/dwindlehop-pixel/hyades-4x/issues/202)** | The works-value whole Band `I*`. Placeholder is the Band midpoint of capacity and abundance, i.e. the geometric mean of the two masses — the cheapest form with the required positive cross partial. The real function is §5's and needs T-73/T-74. | §1.7, §5 |
| ~~**R-IND15**~~ | ~~The identity works mix~~ — **resolved.** `3:2:1` Yellow : Cyan : Magenta, the §5.1 *Default* point, Yellow-primary because Production is Yellow. The `(1,1,1)` first shipped was a placeholder and contradicted §5.1's "never a true 1:1:1". | §6.10 |
| ~~**R-IND17**~~ | ~~Score freight by *completion of the bill* rather than relief of one color~~ — **superseded (the author's ruling): freight is routed by demand price** (§6.11, appendix §D.38). | §6.11 |
| **[R-IND16](https://github.com/dwindlehop-pixel/hyades-4x/issues/203)** | How much color weight one deep Production card adds — and therefore how many layers "deep" is, given that Sole is an asymptote approached at `(3+k)/(6+k)`. | §6.10 |
| **[R-IND14](https://github.com/dwindlehop-pixel/hyades-4x/issues/204)** | Whether the travel discount should be hyperbolic (`1/(1+n)`, current, no new constant) or exponential (needs a time constant). | §1.7 |
| ~~**R-IND10**~~ | ~~Who bears the loss when a carrier is destroyed?~~ **resolved — the register was stale, `Hyades_politics_trade_and_intelligence.md` §3.3 already answered it.** Escrow returns to the buyer minus the burn: the buyer loses the burn, the seller loses the cargo, the loss is shared. That is what makes escorting worth paying for. | §8.1, politics §3.3 |
| **[R-IND11](https://github.com/dwindlehop-pixel/hyades-4x/issues/205)** | Is a General colonizer ever worth it, now that the hold is the only thing separating the hulls? **Measured and reframed — blocked on R-O74.** `SettlersPerMineral` scores +13.97% colony-years on identical colony counts, but two ablations put the whole effect on the *seed mass* rather than the hull, and founding settlers are conjured. Unanswerable until the seed is drawn from the origin. Default stays `CheapestViable`. | §1.6 |

---

## References

- Traulsen, A. & Nowak, M. A. (2006). Evolution of cooperation by multilevel
  selection. *PNAS* 103(29):10952–10955. — the narrative thesis §1.2 leans on.
- Lasky, S. G. (1950). How tonnage and grade relations help predict ore reserves.
  *Engineering and Mining Journal* 151(4):81–85. — the grade-tonnage relation
  §4.1 derives the crowding exponent from, and §4.2 the scale-invariance that
  makes the vein count track the deposit.
- Lanchester, F. W. (1916). *Aircraft in Warfare: The Dawn of the Fourth Arm.* —
  the square law §4.1 mirrors.
- May, R. M. (1976). Simple mathematical models with very complicated dynamics.
  *Nature* 261:459–467. — the discrete logistic above `K`, §1.1.
- *Stars!* (1995), Mare Crisium. — the three-installation model §1.3 departs
  from, and the `-f` archetype that is the reason why.
