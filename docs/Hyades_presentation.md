# Hyades: Presentation for Players and Spectators (Rev 6)

*The author's spec, Rev 6, 2026-12-29. Companion to `Hyades_simulation_model.md`
(sim §), `Hyades_command_cards.md` (cmd §), `Hyades_card_contract.md`
(contract §), `Hyades_netcode.md` (net §), `Hyades_interface.md` (interface §)
and `Hyades_sessions_discovery_and_security.md` (sessions §). Open decisions are
flagged **R-PSn**.*

**This spec carries ratified and open decisions only** (`AGENTS.md` §6). The
reference games, the evidence and citations behind the qualities, the playtest
arithmetic, the cancel-option model and the change history from Rev 1 to Rev 6
are in `docs/experiments/` §D.71. Revs 1–5 were drafted outside the repository;
Rev 6 is the first revision in `docs/`, so no earlier file is superseded here.

Status key: **RATIFIED** — the author's ruling; **OPEN** — a decision not yet
made, with a recommendation where one is attached; **GOAL** — a quality the
author names as a design target, with no further ruling. Every number marked
*placeholder* is unsettled; every other number says whether it is a bound or an
estimate.

**Premise (RATIFIED).** Playing Hyades and watching Hyades give much of the
same pleasure. StarCraft II asks its player for mechanical skill that a
spectator does not exercise. Hyades does not. It is closer to Hearthstone with
the whole board visible: the cards a player has chosen are secret, and
everything else is public. One presentation therefore serves both audiences.

**Problem.** That presentation does not yet hold a viewer's attention. This gap
must be fixed.

**Definitions**

- **Viewer:** anyone looking at a match, whether player or spectator. Every rule
  below applies to both unless it names one.
- **Hidden new cards:** cards a player has locked that have not yet been
  transmitted. They are the only secret in Hyades. Choices not yet locked exist
  only on that player's own client.
- **Transmission:** the moment a client sends its locked cards in readable form.
  This is the reveal. From then on the cards are public to every viewer.
- **Card step:** one of the three presentation steps in a round (§5, WP5). It
  shows a card taking effect. It does not reveal the card.

---

## 0. How an agent uses this document

1. Read §1 before changing anything that is displayed, logged or revealed.
2. Name the quality (Q1–Q10, §3) that a proposed change serves.
3. Take work from §5 in the order listed. Each package has an acceptance test
   that an agent can run.
4. Do not attempt §6. It requires human viewers.
5. Treat every number marked *placeholder* as unsettled.
6. Read §10 before building on §5 or §7: it lists where this spec and a
   ratified decision in another spec disagree.

---

## 1. Rules (RATIFIED)

### 1.1 For all viewers

- **S1. Do not show a result before it is presented.** Each client can compute
  a card step before drawing it. No display, sound, ping or layout change may
  depend on state that has not been presented. This rule covers results, not
  cards: a transmitted card may be shown at once. A viewer's own playback
  controls (WP5) decide what has been presented to that viewer.
- **S2. Keep three things on screen:** the current standing, any win-object
  under construction, and what happens next (planning time left, or the current
  card step and the cards queued for the next one).
- **S3. Describe every card in one sentence:** player, card, target. The
  contract restricts a card to `(costs, target)` (contract §1).
- **S6. Do not add execution demands** such as aiming, timing or rapid input.
- **S7. Do not add shop randomness or random draws** (sim §0).
- **S8. Do not change Monte Carlo–tuned parameters to improve a visual.** Change
  the presentation, or raise an R-code.
- **S9. Do not create unequal information.** Everything the simulation has done
  so far is available to every viewer, including events that light has not yet
  carried to an empire and every transmitted card. The light-speed limit and the
  belief system govern what an empire's **Doctrine** acts on. They do not govern
  what a person sees.
- **S10. The viewer controls the camera.** The presentation may indicate
  activity. It must not move the view unless the viewer has turned on a follow
  option.

### 1.2 For spectators only

- **S4. Zero input.** A spectator client is the player client with order entry
  removed. It never submits an order and never alters a simulation result.
- **S5. No hidden new cards.** A spectator can choose to see anything a player
  can see, except hidden new cards. A spectator receives those on transmission,
  as every opponent does.
- **S11. Audience effects are presentation effects, by consent.** Spectators
  never influence game state. They may influence a player's presentation if that
  player opts in.

---

## 2. Reference games

Hearthstone, Marvel Snap, Teamfight Tactics, Dota Auto Chess and StarCraft II
(as a contrast case), with what each does for a viewer and what Hyades should
not copy: appendix §D.71.1.

---

## 3. Qualities to build for

Evidence grades and citations for each: appendix §D.71.2. Q1–Q7, Q9 and Q10 are
**GOAL**s; Q8 is **RATIFIED** under S11.

- **Q1. The result stays open, and its state visibly changes.** Hyades needs
  more suspense than it now has. This document does not define or measure
  suspense; the definition belongs to the author (**R-PS1**, OPEN).
- **Q2. Each card's effect gets its own moment.** This applies to presentation,
  not to simulation. The card is public already; the card step gives its effect
  a separate place in time.
- **Q3. A newcomer can read the state quickly.**
- **Q4. The next important event is visible in advance.** In Hyades, win-objects
  under construction, approaching light fronts, and the queue of transmitted
  cards do this.
- **Q5. Unpredictable events occur, and a decision follows.** Hyades' sources are
  simultaneous hidden cards and the wreck point (`Hyades_warfare_tree.md`
  §8.19.5).
- **Q6. Decision and consequence alternate, and consequence needs no input.**
  During consequence, the player and the spectator are doing the same thing.
  This is the main reason one presentation can serve both.
- **Q7. There is a plan to follow.** A player follows their own plan. A spectator
  chooses whose plan to follow. The display must show a plan's progress for any
  selected empire.
- **Q8. Spectators can take part in the presentation, by consent** (RATIFIED
  under S11). Default off.
- **Q9. A single moment makes sense outside the match.** Players use the same
  feature to review their own matches.
- **Q10. Watching and playing are one step apart.** In Hyades both modes use the
  same client.

---

## 4. Gap analysis

Checked against the repository at `b1d6387`.

| ID | Gap | Status |
|---|---|---|
| **G1** | `src/log.rs` has no event for card steps, elimination or win-object progress. Fire is logged (`EncounterBegan`, `HullWrecked`, `CourseChanged { Withdraw }`, `MissileResolved`, `PicketIntercept`), and `CardPlayed` records a card, its round and its target. | Open. WP1. |
| **G2** | `src/snapshot.rs` has no win-object progress, elimination state or played cards. Armed hulls are present (`VehicleSnapshot` carries beams, tubes, damage, `wrecked_at`, `withdrawing`). | Open. WP1. |
| **G3** | No standing indicator exists. | Open. WP2. |
| **G4** | What may a spectator see? | **Defined:** anything a player can see, by choice, except hidden new cards (S5). |
| **G5** | Up to 18 empires act in each card step, and nothing helps a viewer find the activity. | Open. WP6. |
| **G6** | A target of ~120 cards (ceiling 360, cmd §4) is too many for a newcomer to know. | Open. WP4. |
| **G7** | An eliminated player has no match left. | **Closed, not a problem.** The player starts another match, as in Fortnite. |
| **G8** | Planning and highlight times are unset (cmd R-5). The engine has a placeholder cadence today — the first barrier at 200 yr and one every 400 yr (`SimConfig::years_to_first_round`, `years_per_round`), so 10 barriers in 4,000 yr (exact count). | Phase lengths ratified in WP5 (R-PS18); planning and highlight are R-PS2. |

---

## 5. Work packages

### WP1. One presentation event stream *(G1, G2)* — RATIFIED

Add one typed event stream. Player and spectator clients consume the same
events. The spectator client has zero input.

`PlanningOpened` · `SeatLocked` · `CardsTransmitted { seat, cards }` ·
`CardStepOpened { step }` · `CardPresented { seat, card, target, step }` ·
`CardFailed { seat, card, step, reason }` · `CardStepRunStarted` ·
`CardStepRunEnded` · `EncounterBegan` · `EncounterEnded` · `HullWrecked` ·
`HullWithdrew` · `WinObjectStarted` · `WinObjectProgress` ·
`WinObjectCompleted` · `WinObjectDestroyed` · `DoctrineInformed { empire,
subject }` · `SeatEliminated { manner }`

The author's Rev 6 named the fire events `EngagementStarted`,
`EngagementResolved`, `ShipWrecked` and `ShipEscaped`. They are renamed to the
terms the warfare spec defines (`AGENTS.md` §6, "engine identifiers use the
docs' terms"): T-133 retired engagements (warfare §8.19), a hull is wrecked at
its wreck point, and a hull that leaves reach withdraws (`CourseChanged {
reason: Withdraw }` in `src/log.rs`). The four events are otherwise as the
author specified.

`DoctrineInformed` marks the moment light reaches an empire and its Doctrine
can act. It is public.

Every event carries its simulation time and can be read in either direction, so
that playback can run at any speed, forward or backward.

**Accept when:** simulation output is bit-identical with the stream on and off
across the determinism seeds, and the player and spectator streams for one
match differ in nothing except the local player's own hidden new cards.

### WP5. Three card steps in a four-phase round *(Q1, Q2, Q5, Q6)*

This is a game-design element, not a visual effect.

**Round structure (RATIFIED)**

1. **Planning.** Each player chooses cards whose costs total exactly three
   actions (one, two or three cards) **and their order**, then locks them all
   together.
2. **Transmission.** Once every seat has locked, all cards are transmitted and
   become public.
3. **Card step 1.** Every player's first card, whatever it costs, is
   highlighted at once. The simulation then runs, and the board changes.
4. **Card step 2.** The same, for second cards.
5. **Card step 3.** The same, for third cards.
6. **Phase 4.** The simulation runs on with no new card.
7. Planning opens again.

**Requirements (RATIFIED)**

- **Card order is the chronological order of effect on the simulation state.**
  The player sets it. The engine must not reorder it.
- All cards in one step take effect at the same simulation time. No seat acts
  first (sim §4, no initiative).
- **Two cards in one step that write the same state combine by a rule stated per
  order family** (R-PS9, RATIFIED, the author's ruling of 2026-12-30). Every card
  in the step reads the state as it stood before the step, and the family's rule
  (sum, override and so on) combines their writes. The rule never reads seat
  index, so permuting the seats does not change the outcome. The rules are in
  contract §5.1 (R-C5, RATIFIED); a card that changes another empire's value
  changes it by a factor or an addition, never by setting it.
- All cards in a step are highlighted **at once**, each at its own target, with
  a list the viewer can select from. A step in which a player has no card is
  shown as such: a player whose one card costs three actions has a card in step
  1 and none in steps 2 and 3 (R-PS23).
- After transmission, the cards for all three steps are visible as a queue. What
  stays open is their effect: how the cards interact, and the wreck points.
- At the default speed, the simulation run must be long enough to show a change
  caused by that step. An effect that light-lag delays past the step shows its
  light front and arrival time.

**Actions per round (RATIFIED, the author's ruling of 2026-12-29).** A player spends **exactly three actions** a round. Most cards have a base cost of **1 action**; a card may cost **2 or 3** for balance, or have a base cost that depends on the simulation state or the tree. Reaching a node not yet unlocked adds 1 (cmd §0, base + 1). A round therefore holds one, two or three cards, whose costs sum to three. Three rulings complete this (RATIFIED, 2026-12-29):

- **A card step is a card position (R-PS23).** Step *k* applies each player's
  *k*-th card, whatever that card or the cards before it cost. A costlier card
  does not take effect later.
- **Tree design guarantees three actions (R-PS24).** Every state a player can
  reach must offer legal, affordable cards that total exactly three actions, so
  there is no voluntary pass and no unspent action. This is a requirement on
  card and tree design, and a card list that breaks it is defective.
- **An action cost is fixed at lock (R-PS25).** A cost that depends on the
  simulation state or the tree is read once, at lock, and later changes do not
  alter it.

**Four phases per round (RATIFIED, R-PS18, the author's ruling of 2026-12-30).**
The card steps stand at the start of the round, and lengths are in simulated
years from the round barrier:

| Phase | Starts at | Then the simulation runs |
|---|---|---|
| 1. Every player's first card | 0 yr | 100 yr |
| 2. Every player's second card | 100 yr | 100 yr |
| 3. Every player's third card | 200 yr | 100 yr |
| 4. No card | 300 yr | 100 yr, then planning opens |

- A round is 400 simulated years, the engine's `years_per_round`. The phase
  lengths are pinned in the genesis ruleset (net §5 P2) and never derived from
  wall time or playback speed.
- **Why (the author):** predicting an opponent should matter at the level of one
  step. A player sure of a strong first card counters it early, at the expense of
  their own plan. A player who expects the simulation state to blunt that card
  delays the counter by a step, or by as many as three, to pursue their win
  condition.
- These are starting values. They are tuned by a Monte Carlo sweep after the
  first draft of the trees
  ([#457](https://github.com/dwindlehop-pixel/hyades-4x/issues/457)).
- The engine does not have card steps yet
  ([#432](https://github.com/dwindlehop-pixel/hyades-4x/issues/432)).
- *Built in the viewer (interface §4.1):* the round and the years to the next
  barrier in the status line, skip to end, the round's cards as a list with a
  seat that played none shown as such, and a card's sentence of player, card
  and target. Rounds only: one card per seat per barrier until #432.

**Durations at the default speed.** 100 simulated years are 40 s (exact, at
2.5 yr/s). Planning and highlight are *placeholders* (**R-PS2**, OPEN), so every
row that contains them is an estimate.

| Part | Duration |
|---|---|
| Planning | 45 s |
| Highlight, per card step | 6–10 s |
| Simulation run, per phase | 40 s |
| One card step | 46–50 s |
| Three card steps | 138–150 s |
| Phase 4 | 40 s |
| The round's presentation, all four phases | 178–190 s |
| Whole round | 223–235 s |
| Rounds in a 30–45 min match | 7–12 |

Ten rounds take 37–39 min (estimate). A win-object is 4–10 nodes deep at about
one node per round (cmd §5), so a match needs at least 4–10 rounds (bound). The
earlier working values are in appendix §D.71.8.

**Playback speed is the viewer's choice (RATIFIED)**

The default playback speed is **2.5 simulated years per second** (the author's
ruling, R-PS4, Rev 4 → 5). Rev 6 attributed the figure to `galaxy.rs`; it is not
there. 2.5 yr/s is the engine's throughput floor (`AGENTS.md` §7, T-24), a lower
bound on how fast the engine must simulate, and the ruling stands on its own. At
the default, each phase of a round covers 100 years in 40 s (exact). All
durations in this document assume the default. **A live match, a replay and a
demo all open at it** (the author's ruling of 2026-12-30, §10 C-2), except the
two 3-year fight demos, which open at ×1/64 of it (interface §4).

**Fast forward is how an advanced player buys planning time, and the default is
for a first-time player (RATIFIED, the author's ruling of 2026-12-30).**
*Consequence, not a ruling:* a client can play forward no faster than its engine
simulates, so an engine at the 2.5 yr/s floor leaves no fast forward in a live
match. The engine's rate in the browser is not measured (sessions §6).

| Control | Effect |
|---|---|
| Skip to end | Jump to the end of the current round's presentation |
| Fast forward | Play forward faster than the default |
| Slow | Play forward slower than the default |
| Fast reverse | Play backward faster than the default |
| Slow reverse | Play backward slower than the default |

- Players and spectators have the same controls. Each control affects that
  viewer's client alone.
- **There is no shared playback clock.** Netcode limits rule it out. Clients
  agree on round boundaries and on nothing finer.
- Playback changes presentation. It never changes the simulation or any other
  client.
- **Slow playback reaches 0.03 simulated years per second** (RATIFIED, the
  author's ruling of 2026-12-30, part of R-PS2), 83 times slower than the
  default. A fight lasting 0.1 year takes about 2 frames at the default speed and
  60 frames per second, and 3.3 s at 0.03 yr/s (estimates). The replay records a
  fight's frames 0.02 yr apart (interface §3), so at 0.03 yr/s the viewer draws
  40 frames for each recorded one (exact), interpolated by interface §4's curve.
- **A slow viewer costs nothing extra (RATIFIED).** Slow or reverse playback
  sends no extra packets and uses no extra CPU time for simulation.
- **Playback reads stored states.** The simulation never runs backward
  (`Simulation::step` moves forward only) and is not re-run to serve playback.
  Report the memory used (interface R-UI6).
- **The game progresses without regard to spectators (RATIFIED).** No
  spectator's playback affects round timing. Round timing considers the players'
  experience alone.
- A player who finishes early can start planning the next round at once. Cards
  for that round are still transmitted only when every seat has locked or timed
  out.
- **Players' time allowance is a fixed limit set per lobby** (R-PS16, RATIFIED,
  the author's ruling of 2026-12-30). The host picks the limit before the match,
  every client uses it, and it does not change during the match. No client votes
  to time out a seat before the limit has passed. It applies to seated players,
  never to spectators. The limit may be shorter than the default presentation
  plus planning, 223–235 s (estimate); such a lobby requires its players to skip
  or fast forward. Slow or reverse viewing does not extend it. Show the time left
  and how many seats have locked. The transport has the setting, `patience_s` in
  the room link (netcode §5.2).

**Legality is checked twice (RATIFIED)**

| Check | Against | If it fails |
|---|---|---|
| **At lock** | The state when planning ends | An unmodified client refuses to lock the card. |
| **At step start** | The state when that card's step opens | The card fails visibly (`CardFailed`). Its actions are spent, and nothing else changes. This is ordinary play. |

Both are needed. With a step-start check alone, a modified client could lock a
card that is illegal now and might become legal, which the normal client does
not allow. With a lock check alone, a card could act on a state that no longer
exists.

**A player's own cards may build on each other (RATIFIED).** A player can reach
a node with card 1 and play from it with card 2 in the same round.

- The lock check takes the cards in order and assumes the player's own earlier
  cards succeed. It counts their costs and node unlocks. It assumes nothing
  about opponents or the simulation.
- All locked cards must be affordable together at lock.
- The step-start check uses the actual state. If card 1 fails, its node stays
  locked, and a card 2 that depends on it fails too.

**A card that fails at its step spends its actions but not its minerals
(RATIFIED).** This includes the extra action for reaching a node. It leaves no
free probe (cmd §5). Minerals are therefore deducted when a card takes effect,
not at lock.

**Doctrine can hold minerals for future use, including for new cards
(RATIFIED).** Between lock and step 3 the simulation runs for two card steps,
200 simulated years (exact, from the phase table), and the player's own
autopilot builds from the same stockpiles.

- The minerals of locked cards are held against the player's own autopilot, and
  released if the card fails.
- Game state may change and cause a reservation to fail. The card then follows
  the step-start check.
- Reservations must degrade gracefully. **Out of scope here:** what that means
  and how it is tested belong in the Doctrine specification
  (`Hyades_standing_layer_and_observation.md`, which has no reservation concept
  yet). Agents must not define it from this document.

**Accept when:** a scripted match with 3, 6, 12 and 18 seats produces three
steps per round in player-chosen order, permuting seat indices does not change
the outcome when wreck points are held fixed, forward playback presents no
result from step *k*+1 before step *k* ends, no card that is illegal at lock can
be locked, a card that becomes illegal spends its actions and changes nothing
else, a card that depends on a failed card also fails, every playback control
leaves the state digest unchanged, and the state shown at a given simulation
time is the same whichever way playback reached it.

### WP4. Three layers, matched to the card step *(G6, Q3, Q4)* — RATIFIED

Each layer covers the same two phases, so a viewer can change layers mid-step
without losing the thread.

| Layer | During the highlight | During the simulation run |
|---|---|---|
| **1. Always on** | Owner, tree icon and color, target location | What changed on the board, current standing, next event |
| **2. Tree level** | One sentence: player, verb, target | Which empires are affected, light front and arrival times |
| **3. Full detail** | Card text, cost, node reached, Doctrine or Design change | Hull, mineral, fire and wreck-point values |

- The six trees are the first-time viewer's vocabulary, not the 120+ cards.
- Pair every color with a shape.
- A win-object under construction stays visible until completed or destroyed.
- The light front shows when each empire's **Doctrine** will respond. It hides
  nothing from the viewer.

**Accept when:** every card in the list renders at all three layers in both
phases, every state change attributed to a card has a visible mark, and layer 1
text meets a set minimum height at 360p and at phone size (**R-PS6**, OPEN).

### WP2. Standing indicator *(G3)*

**Requirement (RATIFIED):** show which empires are ahead and which are close to
elimination, at a cost that does not affect the frame budget. Win-chance
estimates are not required. Do not label the indicator as a probability.

**Measure (RATIFIED, the author's formula).** An empire's raw value in a tree is
its progress on that tree's objective. For empire *i* and tree *t*, the ratio is
that value divided by the maximum across all empires:

`r(i,t) = objective(i,t) / max objective(t)`

- Every ratio is in the range [0.0, 1.0].
- If every empire has zero for an objective, that objective is left out of the
  mean.

| Empire | Score |
|---|---|
| Has played no cards | The geometric mean of its ratios (for six ratios, the sixth root of their product) |
| Has played cards | The weighted geometric mean of its ratios. Card count and depth in each tree set the weights. |

**Working form of the weights** *(placeholder, **R-PS7**, OPEN)*:

`weight(t) = 1 + a · cards(t) + b · depth(t)`, and
`score = exp( Σ weight(t) · ln r(t) / Σ weight(t) )`

The sums cover the objectives that are not left out. With no cards, all weights
are equal and this becomes the unweighted form, so one function covers both
cases. Return 0 when any included ratio is 0, before taking a logarithm.

**Objectives.** The raw value of each tree is its stock as defined in
`Hyades_trees_and_card_value.md` §2.3, which defines all six (cmd §6 states
them in words):

| Tree | Stock (trees §2.3) | Built in the engine? |
|---|---|---|
| Expansion | colony-years | yes |
| Warfare | own colony-years less the neighbor-weighted colony-years of rivals; **can be negative** | yes, as an integral |
| Growth | work-years | interim (R-TREE3) |
| Production | fleet-years in volume | yes |
| Technology | capability-years | not measurable yet (R-TECH1, R-TECH12, R-TECH18) |
| Politics | own stock plus earned share | equal to Expansion until `φ_ij` is instrumented |

**R-PS14 (OPEN)**, narrowed by that citation: how Warfare's possibly negative
stock enters a score whose ratios must lie in [0, 1] and whose logarithm is
taken (trees R-TREE9 already notes that a stock that can go negative has no
log), and what the score reads for Technology and Politics until their stocks
are built.

**Known behavior**

- **A zero ratio gives a score of zero.** If one empire has any value in an
  objective and another has none, the second empire's score is 0, whatever its
  other ratios are. For example, the first empire to gain Politics value moves
  every empire without any to 0.
- **Several empires can tie at zero.** The formula does not order them.
  **R-PS17 (OPEN):** decide how the display orders empires that score 0.
  *Recommendation:* fewest zero ratios first, then the geometric mean of the
  ratios that are not zero. This orders the display and does not change any
  score.
- **An accumulated metric does not fall when an empire collapses.** All six
  stocks in trees §2.3 are integrals over time, so an empire that has lost its
  planets keeps its past value in every tree. *Inference:* the score may then
  understate how close that empire is to elimination. Test this case
  separately.
- **Playing a card moves the score before the board changes.** With `a = b = 1`
  and ratios 1, 0.5, 0.5, 0.5, 0.5, 0.5, a first card in the leading tree raises
  the score from 0.56 to 0.65. A first card in a trailing tree lowers it to
  0.55. Check whether viewers find this misleading (§6).
- **Without cards, dividing by the leader does not affect rank.** It changes
  every nonzero score by the same factor. Weighted scores do not have this
  property.

**Work**

1. Compute the score at each card-step boundary and store it with its
   simulation time, so it can be shown during reverse playback.
2. Offline, on self-play matches, measure how well the ranking at fixed points
   agrees with final placement. Use Kendall's tau (a rank-agreement score from
   −1 to 1), with a 95% confidence interval (the range of values compatible with
   the sample).
3. Compare the unweighted form with the weighted form at several values of `a`
   and `b`.
4. Report how often an empire scores 0, by round.

**Accept when:** agreement, its interval and compute time are reported for each
form at each player count, and an empire with no cards scores the same under
both forms.

### WP6. Activity pings and opt-in audience presentation *(G5, Q8)* — RATIFIED

- **Pings.** Mark activity on the board and at the screen edge. Selecting a ping
  moves the view there. Nothing else does, unless the viewer has turned on a
  follow option.
- Pings are available to players and spectators alike.
- A ping appears when its event is presented, never earlier (S1).
- A fight ping stays until the round ends. Selecting it moves the view there and
  offers slow playback from the start of the encounter. At the default speed a
  viewer could otherwise miss it.
- With many simultaneous pings, group by location and show a count.
- **Audience layer.** Off by default. If a player opts in, spectators may add
  reactions or markers from a fixed set to that player's presentation. No free
  text. The player can turn it off at any time. Its transport and rate limits
  are **R-PS20** (OPEN).
- The audience layer has no path to order entry.

**Accept when:** the camera never moves without viewer action in an automated
run, and simulation output is bit-identical with the audience layer on and off.

### WP7. Replay and clips *(Q9, Q10)* — RATIFIED

Clip length follows from card-step length:

| Clip | Contents | Length *(estimate from WP5 values)* |
|---|---|---|
| One card | 5 s of lead-in, highlight, simulation run | 51–55 s |
| One round | All three card steps, without phase 4 | 138–150 s |
| Elimination or win-object | Selected steps from several rounds | Set per event, up to 180 s (bound) |

The 180 s bound is the upload limit of the short-video platforms clips are made
for (appendix §D.71.1).

- Clip lengths assume the default speed. The person making or watching a clip
  can use any playback control.
- Store a match as engine version, seeds and signed frames. With one commit, one
  reveal and one checkpoint per seat per round, 18 seats over 7–12 rounds need
  54–93 kB (estimate, `144 × N × 3 × R` bytes, the sessions §5.4 formula;
  excluding the share frames in §7).
- A clip link opens the client at that moment, in spectator mode.

**Accept when:** a clip replays to a bit-identical state, and at the default
speed its duration equals the sum of its presented parts.

---

## 6. Human playtest *(not agent work)*

An agent can build the clip and tabulate answers. People must watch and answer.

- Show the same clip to people who play and people who have never seen Hyades.
- Ask each: who is ahead, what did that card do, what happens next, and would
  you keep watching?
- A session of 20 people is weak evidence (interval arithmetic: appendix
  §D.71.3).

The author sets the schedule, sample and pass mark.

---

## 7. Netcode requirements for hidden cards

The card step depends on nobody reading an opponent's cards early. This section
states what the presentation needs. `Hyades_netcode.md` remains the authority;
each item below is a **proposed amendment** to it, listed in its header.

### 7.1 The delayed-response cheat

*A modified client waits for opponents' cards, computes the best answer, sends
it, and blames lag.* This is a lookahead cheat, and the established defense —
commit to a hidden value first and reveal it after all commitments arrive — is
net §5's design (citation: appendix §D.71.4).

| What the client does | Result in the current design |
|---|---|
| Delays its commit to see other cards | It sees none. No seat reveals until every live seat has committed. A quorum of timeout votes then turns its order into a pass. Its gain is extra thinking time, up to the timeout. |
| Sends a second, different commit | Two signed, conflicting frames are proof of cheating. |
| Guesses cards from the commitment | Prevented by the 128-bit random salt. |
| Commits, sees the others' reveals, then withholds its own | **Partly open.** It cannot change its cards, but it can cancel them (§7.2, item 1). |
| Locks a card that is illegal | Every client repeats the lock check on transmission. The card becomes a pass, and the signed frames show that the client was modified (§7.2, item 6). |
| Computes a best play before committing, from public state | **Cannot be prevented.** The resulting order is legal. It still does not know the hidden cards. |

Lag and cheating need no separate diagnosis for the first row, because both
have the same result.

### 7.2 Gaps to close

1. **Withholding is a cancel option.** Net §5.2 says this is not an exploit,
   because a pass is nearly always worse. That is too weak for Hyades: a client
   holding all other reveals can simulate both outcomes exactly, and cancel only
   when cancelling is better. Under a normal model of the value of playing over
   passing, the option is worth about 8% of the mean and is used about 16% of
   the time (model estimates, appendix §D.71.5).
   - **Fix (R-PS8, OPEN):** make every commitment openable without its owner. At
     commit time, each seat sends every other seat an encrypted share of its
     cards and salt. A quorum of shares opens the cards. The 31-byte reveal in
     item 2 plus a one-byte index fits the 32-byte payload. A seat that is
     lagging has its cards played as chosen. A seat that is withholding gains
     nothing. Signed shares that do not match the commitment are evidence of
     cheating.
   - **Limit:** a colluding quorum could open cards early. With 3 seats, that is
     the two opponents. This is a design sketch and needs cryptographic review.
     It adds N − 1 frames per seat per round (17 at 18 seats, exact), which
     conflicts with sessions §4.3.1 rule 1 (§10 C-3) and with net §4.3's one
     frame per `(seat, round, kind)`.
   - **Until then (recommendation under R-NET6, which is OPEN):** a withheld
     reveal costs all three actions, and repeated cases hand the seat to
     autopilot. This does not charge the cards' minerals, because no other
     client knows which cards they were.
2. **Three cards do not fit one reveal.** Three cards and a salt need 37 bytes
   (exact). The payload holds 32, and one frame is allowed per seat, round and
   kind. **Fix (R-NET4, RATIFIED 2026-12-29):** bit-pack each card as
   `card_id` 10 bits, `target_kind` 3 bits and `target_ref` 29 bits. Three
   cards need 126 bits (exact), and with the 16-byte salt they fit one 32-byte
   frame (net §4.2). An 18-seat set of empires (an 18-bit mask) fits in 29
   bits, so §10 C-4 is settled. Rev 6's 16-bit `target_ref` is not adopted.
   The commit is one hash over all three cards in order, so cards and order
   lock together (RATIFIED).
3. **A modified client can finish the round early.** All cards are public on
   transmission, so a client can compute the round's end at once and plan during
   the 178–190 s that others spend watching. With 45 s of planning, that is
   5.0–5.2 times as long to plan (estimate). It learns no hidden card.
   **Resolved by the playback controls (WP5, RATIFIED).** The same lead is open
   to everyone, and using it is a choice.
4. **The wreck point is predictable.** `sim_seed` is public from the start of
   the match, so a client can compute future wreck points while planning.
   **Fix (OPEN):** derive each round's random seed from `sim_seed` and all salts
   transmitted that round. The draws are then unknown until every seat has
   locked. A withheld salt can still bias such a seed, so this also depends on
   item 1. A wreck point is drawn once per hull (warfare §8.19.5), so the seed a
   hull's draw uses must be named (**R-PS22**, OPEN); a hull already built is
   computable from the moment it exists.
5. **Seat order gives priority.** Net §5 applies orders in seat-index order.
   WP5 requires that all cards in a step apply together with no seat first.
   **Resolved (R-PS9, RATIFIED):** cards in a step read the same pre-step state
   and combine by a rule per order family, which does not use seat index (WP5).
   The rules are in contract §5.1 (R-C5, RATIFIED).
6. **The two legality failures need different handling.** Net §5.1 turns every
   illegal order into a pass. A card that is illegal at lock cannot come from an
   unmodified client, so the first one ejects the seat, which goes to the
   autopilot (**R-PS19**, RATIFIED, net §5.1). A card that becomes illegal by its
   step is ordinary play and does not. Opponents cannot see a card at lock, so each client runs
   the lock check on transmission, against the stored lock-time state. It must
   use the same own-earlier-cards rule as the lock check in WP5. Otherwise it
   would flag legal sequences as cheating.

### 7.3 Effects on spectators

- Commit frames reveal nothing about the cards. Spectators and opponents both
  receive the cards on transmission. S5 needs no extra mechanism.
- All other state is public, so a spectator delay is not needed. Netcode already
  closed R-NET12 (Rev 2) without one; S5 is a second reason. The genesis field
  `observer_policy.delay_rounds` therefore has no use.
- A streamer's own screen shows their hidden new cards. Offer an option that
  hides them from the captured window (the same requirement as sessions §4.5
  rule 6).

---

## 8. Checklist for a new card (RATIFIED)

1. Can a viewer who does not know the card see what changed? *(Q3)*
2. Can it be stated as player, verb, target? *(S3)*
3. Does a visible change begin within its own card step? *(WP5)*
4. Does playing it first, second or third matter? *(WP5)*
5. Can an opponent respond in a later round? *(Q5)*
6. Would its card-step clip make sense alone? *(Q9)*

Two or more "no" answers require a redesign or an R-code.

---

## 9. Open decisions

Each code is a GitHub issue labeled `decision: needs ratification` and `spec: presentation`; `docs/hyades_decisions.md` lists them.

| Code | Issue | Decision | Blocks |
|---|---|---|---|
| R-PS1 | [#418](https://github.com/dwindlehop-pixel/hyades-4x/issues/418) | The author's definition of suspense | Q1 |
| R-PS2 | [#419](https://github.com/dwindlehop-pixel/hyades-4x/issues/419) | Planning and highlight durations (the run per phase is set by R-PS18; slow playback reaches 0.03 yr/s, WP5) | WP5, WP7, cmd R-5 |
| R-PS6 | [#420](https://github.com/dwindlehop-pixel/hyades-4x/issues/420) | Minimum text size | WP4 |
| R-PS7 | [#421](https://github.com/dwindlehop-pixel/hyades-4x/issues/421) | Standing indicator: weights, acceptable agreement and compute cost | WP2 |
| R-PS8 | [#422](https://github.com/dwindlehop-pixel/hyades-4x/issues/422) | Commitments that a quorum can open | §7.2 items 1, 4 |
| R-PS9 | [#423](https://github.com/dwindlehop-pixel/hyades-4x/issues/423) | ~~Conflict rule for cards in the same step~~ — resolved: combine per order family from the same pre-step state (WP5); the rules are in contract §5.1 (R-C5) | — |
| R-PS14 | [#424](https://github.com/dwindlehop-pixel/hyades-4x/issues/424) | Warfare's negative stock in the score; Technology and Politics until built | WP2 |
| R-PS16 | [#425](https://github.com/dwindlehop-pixel/hyades-4x/issues/425) | ~~Players' time allowance before a timeout vote~~ — resolved: a fixed limit the host sets per lobby (WP5) | — |
| R-PS17 | [#426](https://github.com/dwindlehop-pixel/hyades-4x/issues/426) | Display order of empires that score 0 | WP2 |
| R-PS18 | [#427](https://github.com/dwindlehop-pixel/hyades-4x/issues/427) | ~~The simulated length of a card step, pinned in simulation years in the genesis ruleset, and its relation to `years_per_round`~~ — resolved: four phases of 100 yr, a card at the start of the first three (WP5); tuned later by #457 | — |
| R-PS19 | [#428](https://github.com/dwindlehop-pixel/hyades-4x/issues/428) | ~~What the verification policy does with a card illegal at lock~~ — resolved: the first one ejects the seat to the autopilot (net §5.1) | — |
| R-PS20 | [#429](https://github.com/dwindlehop-pixel/hyades-4x/issues/429) | Transport and rate limits for the audience layer | WP6 |
| R-PS21 | [#430](https://github.com/dwindlehop-pixel/hyades-4x/issues/430) | ~~May one `once_per_round` card be played twice in a round?~~ — resolved: each card sets its limit, once by default (contract §3) | — |
| R-PS23 | [#453](https://github.com/dwindlehop-pixel/hyades-4x/issues/453) | ~~How card steps map to a card that costs two or three actions~~ — resolved: a step is a card position (WP5) | — |
| R-PS24 | [#454](https://github.com/dwindlehop-pixel/hyades-4x/issues/454) | ~~What fills actions that no legal card fills~~ — resolved: tree design guarantees three actions are always available (WP5) | — |
| R-PS25 | [#455](https://github.com/dwindlehop-pixel/hyades-4x/issues/455) | ~~When a state- or tree-dependent card cost is read~~ — resolved: fixed at lock (WP5) | — |
| R-PS22 | [#431](https://github.com/dwindlehop-pixel/hyades-4x/issues/431) | Which seed a hull's wreck point is drawn from under a per-round seed | §7.2 item 4 |

R-PS20 and R-PS22 were found while adding Rev 6 to `docs/`; the author has not
yet confirmed them as codes.

---

## 10. Conflicts with ratified decisions in other specs (OPEN)

Each conflict is a ratified statement here against a ratified statement
elsewhere. Neither side is edited to match the other until the author rules.

| # | This spec | Other spec | Settled by |
|---|---|---|---|
| ~~C-1~~ | ~~Rounds of 123–195 s, 9–22 per match; card steps of 50–100 simulated years~~ | ~~Sessions §4.3.1: a 180 s floor per round and 10 barriers; the engine's 400-year round~~ | **Resolved by the author (R-PS18, 2026-12-30):** four phases of 100 yr keep the 400-year round and 10 barriers; a round is 223–235 s (estimate), above the 180 s floor |
| ~~C-2~~ | ~~Default playback 2.5 yr/s for every viewer (R-PS4)~~ | ~~Interface §4: a replay opens at a rate that plays it through in 60 s or slower (*placeholder*), bounded by `OPENING_SCREEN_SPEED` (*proposed*)~~ | **Resolved by the author (2026-12-30):** 2.5 yr/s everywhere; interface §4's opening rule is retired. Built (#458). The author's exception of the same day: the 3-year demos `beams` and `sentries` open with the rate menu at ×1/64 |
| C-3 | R-PS8 shares: N − 1 frames per seat per round | Sessions §4.3.1 rule 1: two events per seat per round (ruling 10) | R-PS8 (e.g. shares ride inside the `COMMIT` event) |
| ~~C-4~~ | ~~R-NET4 fix: `target_ref` 16 bits~~ | ~~Net §4.2: an 18-seat empire set is an 18-bit mask~~ | **Resolved by the author (R-NET4, 2026-12-29):** 10 + 3 + 29 bits per card; the 18-bit mask fits (net §4.2) |
| ~~C-5~~ | ~~Up to three cards per round~~ | ~~Cmd §1: three actions per round~~ | **Resolved by the author (2026-12-29):** exactly three actions per round; a card costs 1 action at base, some 2 or 3, some state- or tree-dependent; one to three cards a round (WP5). The engine still plays one card per seat per round |
