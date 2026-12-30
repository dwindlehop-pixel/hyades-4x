# Hyades — visual design: the hull design bible (Rev 1)

How Hyades draws and colors ships: the surfaces a hull carries, the materials
and liveries painted on them, one design language per hull type with a named
variant per Design, the weapons and drives a Design shows, and the zoom levels
that abstract the close-up model. It is written for an implementing agent and
for the author's review.

**This spec carries ratified and open decisions only** (`AGENTS.md` §6). The
measurements behind it — the values the author's draft reported and this
revision's checks against the engine — are in `docs/experiments/` §D.72.

**This spec is the source of every value the implementation needs.** The
author's draft was made with a visual lab (a data file, an editor and
analysis scripts) that is **not** coming into the repository (the author,
2026-12-01). Nothing here depends on it: every color, shape, rule and
placeholder magnitude is written in this document, and §9.1 lists what the
implementation creates fresh in the repository to hold them.

Status key: **RATIFIED** — the author's ruling; **BUILT** — implemented to a
ratified decision; **OPEN** — a decision not yet made, with a recommendation
where one is attached. Every magnitude marked *placeholder* is unratified.
**Nothing in this spec is built yet.** Its decision codes are the `R-VD`
family, listed in §11; each links its issue.

**Where it sits.** It is the content of juicy mode's style
(`Hyades_interface.md` §7.2, R-UI2), which the interface spec left "to be
found rather than specified" (ruling 4). It does not change the tactical mode
(interface §6). Everything an interface ruling already decides binds this
spec; §1.2 lists the rulings it builds on and how each one constrains it.
**What is displayed, and when, is governed by `Hyades_presentation.md`**
(interface ruling 41): this spec decides how a thing looks, never whether or
when a viewer sees it. §1.3 lists the presentation rules that bind it, and
§13 the presentation's marks that still need a look.

**The goal it serves.** A playable prototype soon, so that the fun of the
design and the visual feedback of a fight can be judged and iterated on by
players and by observers. The author's report that opened this revision:
the current viewer does not show what is happening. §10 orders the
implementation so the first thing built is the view of one fight (zoom 1,
§12.2).

---

## 0. Reconciliation with the repository (this revision)

The author's draft was not
yet checked against `docs/` or the engine. This table lists every conflict
found and how this revision resolves it. A resolution that changes the
author's design goal is not made here; it is an open decision with a
recommendation (§11).

| draft said | repository says | resolution |
|---|---|---|
| values live in the author's lab (a data file, an editor and analysis scripts) | the lab is not in the repository | **RATIFIED (the author, 2026-12-01): the lab files stay outside the repository.** This spec states every value; the implementation writes them fresh into the viewer crate (§9.1). A dotted name such as `ships.scale` names a field of that new data module. The numbers the lab measured are reported in §D.72 and are re-measured by the repository's own tests (§8), not imported |
| tests in `viewer/tests/design.rs` (ruling 12) | the viewer crate has `viewer/tests/contract.rs` only | `design.rs` is to be written, test-first (§8, §10) |
| engine numbers "at commit `db3ed2b`" | `HullType::geometry` and `hull_radius` give the same `η`, `τ` and `r` at `2520a1b` (re-run, §D.72) | cited at `2520a1b`; the table (§5.1) adds dry mass, which since T-96 includes the drive and differs from the shell cost |
| MSV 2 turrets, GSV 6 turrets (§6.1) | a Systems hull's reserved payload fraction is 0 (`HullType::geometry`), so `design_loadout` gives every Systems hull zero beams and zero tubes, at every size | **Systems hulls carry no hardpoints.** A Systems hull is unarmed by the ratified geometry (`Hyades_mineral_cost_curve.md` §2.3). Removed from §6.1 |
| one hardpoint is one weapon | the engine counts mounts slot-organically (design law #2): LCV, LCU and LOU 1, ROU 12, GCV and GCU 317, GOU 440 (§D.72) | a hardpoint is a **drawn group** of mounts, not one mount (§6.1, R-VD25) |
| drones as a module; "drones need a General hull" | the engine builds two weapon families, beam and missile (`combat::Loadout`); warfare §8.17 specifies pulse and torpedo; nothing specifies drones | drones are proposed future Design content, not drawn in the prototype (R-VD10) |
| four drive technologies (fusion torch, bond-energy rocket, magnetoplasma, countermass keel) | the engine has one drive quantity, specific thrust, scaled by one per-empire factor `f` (Technology §8, T-136, nothing built) | the four looks are proposed Design content with no engine quantity behind them (§7, R-VD10). The prototype draws one exhaust whose length follows the replay's `accel` and whose side follows `burn` |
| liveries for self, mutual defense, trading partner, non-aggression, neutral, enemy, total war | politics §7.1 RATIFIED a stance enum per ordered pair: `Unknown`, `Neutral`, `TradePartner`, `Mercenary`, `Client`/`Patron`, `Rival`, `Foe`; the engine today knows `Relation::{Enemy, Neutral}` only (T-11) | **RATIFIED (R-VD23):** the ratified stance enum, in three groups (§4.1). The two new neutral permutations are OPEN (R-VD28) |
| "ruling 16 binds every level" (stack members placed around a position is R-VD21) | ruling 16 is the tactical mode's; interface §7.1 already lays juicy clusters out around their place ("Tactical mode is unchanged: there a glyph stands on its hull (ruling 16)") | ruling 16 does not bind the juicy zoom levels; R-VD21 no longer asks it |
| material, livery and light colors are Wada colors in the draft's data file | ruling 36: both modes draw only in the palette (`viewer/src/palette.rs::Palette`), and the palette's material colors are R-UI1's tone-mapped `hy_*` colors, with platinum at OKLCH 0.84, 0.012, 250 | every color in this spec becomes a `Palette` entry, so the live editor and a ratification reach it. Which material colors the two modes share is **OPEN (R-VD24)** |
| owner identity at zooms 1–3 by relationship or by seat color (R-VD22) | ruling 27: a stack's **owner** reads while it is under attack. Two seats with one stance toward the viewer wear one livery | relationship alone cannot satisfy ruling 27; zooms 1–2 need a seat cue (§12.1, R-VD22) |
| zoom 1: "wrecks stay dark where they drifted" | ruling 22: a wreck fades to a pinpoint after 250 ms of wall time; a wreck coasts (warfare §8.19) | a wreck's model goes dark and fades to a pinpoint over 250 ms, and the pinpoint follows the coasting wreck (§12.2) |
| zoom 2 strength bar: relative costs Limited 1, Medium 4, General 16 | ruling 17: magnitudes are Band readings. The engine's shell costs are 0.02, 0.10, 1.0 kt (1 : 5 : 50) | the bar reads the engine's cost-ladder Band of the armed hulls' summed cost (§12.3) |
| zoom 1: General : Limited length ratio "about 6" | equal-volume radius ratio GSV : LSV 6.74, GOU : LOU 6.77 (§5.1) | corrected |
| zoom 1 entry: "the view follows the battle until the player pans, and zooms out when the sides would not fit" | presentation S10 (interface ruling 41): the view moves only on the viewer's action unless the viewer has turned on a follow option | entering zoom 1 frames the encounter once, as part of the viewer's action; following it and zooming out are a **follow option, off by default** (§12.1) |
| the livery shows the **viewing seat's** stance (§4.1) | presentation S4, S5, Q7: a spectator has no seat and chooses whose plan to follow | a livery shows the stance of the empire whose view the viewer has chosen; a seated player's default is their own seat. The spectator's default is **OPEN (R-VD30)** |
| owner by seat color on counts and rings (R-VD22's recommendation); stance by livery color; tier by light color at zoom 2 | presentation WP4: every color is paired with a shape | each of the three needs a shape beside its color: the owner's seat mark (§4.4's division and charge) beside the count (R-VD22), a mark per stance group (R-VD30), a tier mark at zoom 2 (R-VD21). Mineral arcs keep a fixed order, so position pairs with color (§12.3) |
| display flicker "at random 1/14 s steps", a sweep "about every 3 s", twinkles and flocks on their own periods | presentation WP5 (accept): the state shown at a simulation time is the same whichever way playback reached it | a mark that shows simulation state is a function of simulation time; a decorative cycle shows no state, carries nothing from one frame to the next, and draws its random steps from a hash of the hull and the step (§1.3) |
| "zoom 1 · engagement" | warfare §8.19 (T-133): there are no engagements; the presentation stream says `EncounterBegan`, `EncounterEnded` | the level is **zoom 1 · encounter**; *engagement range* stays, as the engine's name for reach (`combat::engagement_range_ly`) |
| a fight at zoom 1 read at whatever rate the replay opens at | presentation WP5: default 2.5 yr/s, slow playback to 0.03 yr/s; a 0.1-year fight is about 2 frames at the default | zoom 1 is watched at slow playback; a fight ping offers it from the encounter's start (WP6, §12.2) |
| — | presentation S2, WP4, WP6: standing, win-objects, next event, tree icons and colors, card highlights, light fronts and pings are drawn | none has a look yet; §13 lists them as **OPEN (R-VD31)** |
| §3.5 (Variant K), §5.4 (the ten hulls), §5.5 (hull files), §9, §10, §12.4 | absent from the draft | Variant K is removed (the author, 2026-12-01; R-VD20 closed). §5.4 is written here (§5.3–§5.4); §5.5, §9 and §10 are written as open sections or plans; §12.4 is marked missing, and the zoom-3 half of R-VD22 waits on the author's text |

---

## 1. Rulings this builds on

### 1.1 From the engine and the cost curve

From `docs/Hyades_mineral_cost_curve.md` §2:

- **Hulls are not self-similar** (RATIFIED, §2.1).
- **Roundness falls by role**: Systems > Contact > Offensive (RATIFIED, §2.2).
  **A General Systems Vehicle is a literal sphere** (`η` = 1). This is a fact
  about the engine's prices, and the models take it as a design cue, not a
  constraint (§5.2).
- **Cost is the shell.** Cost × `η` = `r³ − (r − τ)³`, where `τ` is the
  role's shell thickness (§2.3; `HullType::hull_radius`).
- **A Systems hull has no payload volume** (§2.3, `reserved_payload_fraction`
  0), so it mounts no weapon at any size. Contact hulls reserve 0.15 of their
  volume for payload and Offensive hulls 0.45.

From the engine (`src/sim.rs`):

- **Ten hull types in three families** (`HullType`, `HullFamily`): Systems LSV,
  MSV, GSV; Contact LCV, LCU, GCV, GCU; Offensive LOU, ROU, GOU. LCU and GCU
  share LCV's and GCV's geometry.
- **A Design is a class on one hull** (`Class`, the author's ruling: a class
  names one hull). The named Designs are in §5.4. `Unnamed` is a hull with no
  authored Design.
- **A Design's weapons are fixed when it is built** (warfare §8.17, design law
  #12): beam mounts or missile tubes, counted slot-organically
  (`design_loadout`).

**What the model must convey.** A player reads a ship's **size, hull type
and Design** (weapons, weapon material, drive) from the model. Its **role**
(what it is doing) is conveyed by animation, which this spec does not yet
specify (R-VD27).

### 1.2 From the interface spec

`docs/Hyades_interface.md` §1. Each binds this spec as stated:

| ruling | what it requires here |
|---|---|
| 1 | the visuals read the replay and nothing reaches back (design law #15). Every quantity a model shows must be in the replay (§9.2) |
| 4 | juicy style is found, with lighting at its heart, and needs levels of detail — §12 is the levels |
| 12 | test-driven: §8's checks are written as tests before the renderer |
| 17 | a magnitude drawn is an engine Band reading, not a viewer logarithm |
| 18 | armed hulls stay prominent at every zoom |
| 19 | no seat is drawn in a material color; liveries keep ≥ 0.08 ΔE from every material (§4.2) |
| 20 | motion is smooth acceleration, as the sim flies it |
| 21 | in-game names for the basics and the apex; supers shown by color until T-142 |
| 22 | a wreck fades to a pinpoint after 250 ms of wall time |
| 27 | a stack's owner reads while it is under attack, and its loss of a hull is visible |
| 29 | counts count hulls on their primary role; hulls heading home are counted apart in the retreat color |
| 30, 31, 32, 34 | clusters follow the zoom; 30 or 60 frames a second; paths as ratified |
| 36, 37 | both modes draw only in the palette; the juicy background is `ink` |
| 41, 42 | what is displayed, logged and revealed is the presentation spec's (§1.3); a spectator is the player client with order entry removed |

### 1.3 From the presentation spec

`docs/Hyades_presentation.md` (Rev 6, with the rulings of 2026-12-29 and
2026-12-30). Each binds this spec as stated:

| rule | what it requires here |
|---|---|
| S1 | no mark depends on a result not yet presented to that viewer: a model, light, ring, exhaust or label reads the state at the viewer's clock |
| S2 | the standing, any win-object under construction and what happens next stay on screen at every zoom level (§13) |
| S9 | every viewer may see everything the simulation has done; a livery is a view of a public stance table and hides nothing (§4.1) |
| S10 | no level moves the view on its own; following an encounter is a follow option, off by default (§12.1) |
| S4, S5, Q7 | a spectator sees the same models as a player; with no seat of its own it chooses whose view to take (§4.1, R-VD30) |
| WP4 | three layers cover the highlight and the run, and layer 1 is drawn at every zoom level (§13); every color is paired with a shape; layer-1 text meets R-PS6's minimum (OPEN), which sets the smallest label in §12 |
| WP5 | default playback 2.5 yr/s and slow playback to 0.03 yr/s (RATIFIED); playback reads stored states; the state shown at a simulation time is the same whichever way playback reached it |
| WP6 | activity pings on the board and at the screen edge, grouped by location with a count; a fight ping stays until the round ends and, selected, moves the view there and offers slow playback from the encounter's start (§12.2, §13) |

**Time in an animated mark.** A mark that shows simulation state (exhaust,
beams, hits, damage, a wreck's fade, a hull's position in its flock) is a
function of the simulation time the viewer's clock shows. A decorative cycle
(the display's sweep and flicker, a light's twinkle, the apex storm, a flock's
idle motion) shows no state; it may run on wall time, carries nothing from one
frame to the next, and takes any random step from a hash of the hull and the
step's index. So rewinding, seeking and replaying to one simulation time give
the same state. The wreck fade's 250 ms of wall time (ruling 22) is read from
the clock in the same way (interface §6.6).

---

## 2. Surfaces

A ship carries five kinds of surface, each with one job.

| channel | carries | where |
|---|---|---|
| **plating** | Design: the hull's dominant material, its tier drawn as a finish | armor panels, and the panels under the livery display |
| **weapon material** | Design: the material the weapons are made of | weapon housings, spinal barrels, blister pods |
| **livery** (a display, §4.3) | the viewing empire's stance toward the owner (§4.1) | projected as color blocks on whole faces of the hull's parts: field on the type's largest faces, stripe a band across the main mass, trim on chamfers, chines or deck edges, accent on one small part (§4.3) |
| **hardware** | nothing; it shows the ship is built | gray (frame, steel, dark): frame between panels, struts and lattice sections standing in place of plating, decks, masts, engine blocks, barrels and cells. No strut holds a plated part off the hull (§5.3 principle 7). Colored: rings on Contact towers and capacitor banks (**rim**). Greebles take the plating's own color, darkened (**greeble**, **greeble_dark**), §5.6. All hardware carries human-scale texture |
| **decal** (a display, §4.3) | the owner's seat | projected over one panel on each flank |

**Harmony** — OPEN, a method for comparing color pairs (R-VD5); **not built
in the prototype**, which needs none of it. The draft
estimates a harmony relation from Wada Sanzō's color combinations: each pair
of Wada's 159 colors falls in a cell by lightness gap (4 bins) and hue gap (5
bins, one of them for pairs with a near-neutral color), and a pair's harmony
is the log-ratio of the share of Wada's co-occurring pairs in its cell to the
share of all pairs in it (a log-ratio: the logarithm of one share over
another; positive means Wada placed that relation together more often than
chance would). The table and its range are in §D.72.1. No confidence interval
has been computed for it, so a harmony difference smaller than the table's
spread between cells is not used to choose between two colors. Building it
needs Wada's 159 colors and his combination lists as data in the repository,
sourced from a published edition (References) and not from the lab.

---

## 3. Materials and the plating

### 3.1 The seven colors — OPEN (R-VD24)

The materials and their in-game names are RATIFIED
(`Hyades_galaxy_and_autopilot.md` §4.1, R-M1; the super names are
placeholders, T-142). The colors are proposed:

| material | in-game name | Wada color | hex | OKLCH (L, C, h) | tier |
|---|---|---|---|---|---|
| Cyan | Cage Ice | Antwarp Blue (123) | `#008aa1` | 0.58, 0.103, 215 | basic |
| Magenta | Rosepeter | Old Rose (11) | `#d94d99` | 0.63, 0.190, 350 | basic |
| Yellow | Voltslate | Orange Yellow (61) | `#ffab00` | 0.80, 0.170, 74 | basic |
| Red | Ambient Superconductor (placeholder) | Spectrum Red (17) | `#f20000` | 0.60, 0.248, 29 | super |
| Green | Metamaterial (placeholder) | Rainette Green (97) | `#85b857` | 0.73, 0.139, 132 | super |
| Blue | Countermass (placeholder) | Blue (122) | `#0d75ff` | 0.59, 0.223, 259 | super |
| Platinum | Strange Matter | Neutral Gray (155) | `#b5d1cc` | 0.84, 0.031, 184 | apex |

OKLCH is lightness, chroma and hue in Björn Ottosson's OKLab space; ΔE in this
spec is Euclidean distance in OKLab. Two limits apply to any replacement
(*placeholders*, checked in §8): every super's hue within 25° of the
midpoint of the two basics it is refined from (Blue ← Cyan + Magenta, Red ←
Magenta + Yellow, Green ← Yellow + Cyan); and every pair of materials at least
0.04 apart under simulated deuteranopia (Machado et al., 2009).

**One set of material colors for both modes** — OPEN (R-VD24). Ruling 36
requires every drawn color to be a `Palette` color. The tactical palette's
material colors (interface §6.2: `hy_cyan` … `hy_blue`, platinum at 0.84,
0.012, 250) and the table above are two proposals for the same eight things.
*Recommendation:* one set, held in `Palette`, used by both modes, so a material
reads the same in a glyph's cargo stripe and on a hull's plating. Which set,
or a merge of the two, is the author's choice on the live editor (ruling 13);
the candidate must pass both specs' checks (§8 here; interface §6.2's 3:1
contrast on the ground).

### 3.2 The plating rule — RATIFIED (R-VD1, the author, 2026-12-01); thresholds and finishes *placeholders*

A hull is painted in **one** material's color, never a blend
— the **tier-dominant** rule:

- The hull's tier comes from the refined shares of the minerals it was built
  from (`World::hull_minerals`, recorded at the bank withdrawal): apex if
  Platinum ≥ 10%, else super if Red + Green + Blue ≥ 25%, else basic
  (*placeholders*, `materials.tier`).
- The plating is the largest-share material **of that tier**, in that tier's
  finish. Example: 70% Cyan and 30% Blue is super, so it is painted Blue in
  lacquer.

| tier | finish (*placeholders*) |
|---|---|
| basic | metal 0.05, roughness 0.72: matte |
| super | metal 0.2, roughness 0.36, clearcoat 0.5: lacquer. The clearcoat lobe is GGX at roughness 0.05 with reflectance 0.04, scaled by 0.25, so its highlight does not clip to white |
| apex | metal 1.0, roughness 0.10: a near-white mirror (reflectance 0.97, tinted 25% toward Neutral Gray) with a sub-surface storm (§3.4) and iridescence 0.15 |

Shading at zoom 0: GGX microfacet specular (Walter et al., 2007). The
environment is a sky gradient, a lobe reflecting the key light
(`lighting.env_key`) and two studio softboxes (`lighting.env_box`), so a
mirror has something to reflect. The shaders write sRGB-encoded values; clear
the background with `ink` (ruling 37) as given, not linearized. Zoom 1 draws
the tier's color flat (§12.2).

### 3.3 Material effects — OPEN (R-VD11)

Each plating material has a shader effect that loosely follows its fiction
(`materials.effects`). It applies to plating (panels and the panels under the
display) and to the weapon material (§6.2). Pattern size is in cells per hull
unit, so a large hull carries finer texture than a small one. Detail smaller
than about a pixel fades out, computed from the screen-space rate of change of
the pattern coordinates, so a distant hull reads as its plain color. Zoom 0
only.

| material | fiction (R-M1) | effect | cells per hull unit |
|---|---|---|---|
| Cyan | hydrogen caged in a metal lattice at core pressure | Cloudy, glossier ice (roughness 0.25) crossed by a pale metal cage lattice; a hydrogen glint at each cage's center twinkles on its own rhythm | 14 |
| Magenta | single-bonded nitrogen doped with erbium; the bond energy feeds weapons, the erbium lases | Crystal facets (3D Voronoi cells) of varying depth with darker boundaries; in about half the facets a thin line along the facet's axis flashes; a slow glow for stored bond energy | 9 |
| Yellow | alternating sodium (conductor) and salt (insulator) layers | Slate strata alternating metallic and matte bands with bedding planes; bright current pulses along the conductor bands. Bands are about 0.008 hull units wide, so they read as grain | 60 |
| Blue | negative mass | Sinks of varied mass (log-uniform over a 10× range) on two lattices 2.7× apart, some sites occupied. Each sink bends the normal toward it, so reflections lens, and darkens the surface near it. Its ripples run inward, with a wavelength that scales with its mass and grows with distance. Ripples from neighboring sinks overlap, so no single scale repeats | 8 |
| Red | an electron-pair condensate at ordinary pressure | Dark flux-vortex cores with breathing rings; glowing current loops circulate | 10 |
| Green | conducting resonators on a cage lattice | Split-ring resonators in a grid; a slow wave of signature control passes over the hull, damping it toward black and lighting the resonators green | 16 |
| Platinum | spent only on win conditions | the prism storm (§3.4) | — |

Gains (0.9), speeds and cell sizes are *placeholders*.

### 3.4 Strange Matter: the prism storm — OPEN (R-VD9)

- **Filaments.** Two level bands (at 0.61 and, at 0.8 strength, 0.42) of
  domain-warped 3D value noise in the hull's own coordinates (`scale` 4.2
  noise cells per body radius), dense enough that the storm reads as white
  with spectral fringes. The warp changes with time, so filaments split and
  merge.
- **Flow is regional and continuous.** The storm is divided into regions
  around seeds on a jittered lattice (`region` 0.6 regions per storm cell);
  each seed follows its own path. Each region expands about its own center and
  drifts in its own direction (`wander` 1.5 storm cells per expansion period).
  The center and the drift are blended between a point's two nearest seeds, so
  both are continuous across a region's edge, and where two regions meet their
  flows press together. No offset or rotation is applied to the whole hull at
  once.
- **Expanding.** Two copies of the field cross-fade, each growing by a factor
  of 2 about its region's center over `expand_s` (3 s), with weight
  sin(π·phase); a copy fades out before it resets.
- **Prism.** Red, green and blue each sample the filaments at a small offset
  (`dispersion` 0.07 noise units). Where they overlap they add to white; at
  the edges they separate into spectral fringes.
- **Depth.** 2 layers on a computer and 1 on a phone, at increasing depth
  along the view ray (`depth` 0.05 of the body radius), so the storm shifts
  with parallax and reads as below the surface.
- **Brightness.** A faint white haze (`haze` 0.45) and storm gain 1.8, both
  weighted by `1 − Fresnel`, so grazing angles show the mirror.

All storm values are *placeholders*.

---

## 4. Relationship liveries and decals

### 4.1 The sets — stances RATIFIED (R-VD23); hostile set and new permutations OPEN (R-VD4, R-VD28)

A livery is four colors in four slots: field, stripe, trim, accent. The
colors come from three **Wada sets**, one per group of stances; within a
group, each stance gets a different **permutation** of its set.

**The liveries show the stance enum politics §7.1 RATIFIED, in three groups
— RATIFIED (R-VD23, the author's decision, 2026-12-01).** `Self` is not a
stance; it is the viewing empire's own hulls. The livery shows the **viewing
empire's** stance toward the owner, `stance[view][owner]` — stance is not
symmetric (politics §7.1), and a display relative to the viewer is what §4.3
already specifies.

**The viewing empire** is the empire whose view the viewer has chosen. A
seated player's default is their own seat. Any viewer may choose another
empire: the stance table is public (presentation S9), so the choice reveals
nothing, and a spectator choosing whose plan to follow (Q7) takes that
empire's view. **OPEN (R-VD30):** a spectator's default before choosing, and
the shape each stance group pairs with its colors (presentation WP4).
*Recommendation:* until a spectator chooses, every hull wears the `Neutral`
livery and the owner reads from its seat mark (§12.1); the stance groups pair
with a frame round the seat mark — a circle for allied, a square for neutral,
a triangle for hostile. The engine knows two stances today
(`Relation::{Enemy, Neutral}`, T-133; the rest is T-11).

| group | stances | arrangement |
|---|---|---|
| allied | `Self`, `TradePartner`, `Client`, `Patron` | a Latin square: the four share all four colors, and no two put the same color in the same slot |
| neutral | `Neutral`, `Unknown`, `Mercenary` | three permutations of the neutral set with no slot in common; the draft supplies one, the other two are OPEN (R-VD28) |
| hostile | `Rival`, `Foe` | two permutations with no slot in common |

The prototype draws `Self`, `Neutral` (for the engine's `Neutral`) and `Foe`
(for the engine's `Enemy`), the three the replay can carry today (§9.2).

| group | set | colors (OKLCH L, C, h) |
|---|---|---|
| allied | Wada plate 218 + Vandyke Brown | Helvetia Blue (124) `#0057ba` 0.48 0.17 257 · Grayish Lavender A (134) `#b8b8ff` 0.81 0.10 284 · Deep Violet / Plumbeous (145) `#5c7287` 0.54 0.04 247 · Vandyke Brown (87) `#362304` 0.27 0.05 75 |
| neutral | Wada plate 203 + Dull Violet Black | Pale Lemon Yellow (40) `#fff59e` 0.96 0.11 103 · Vinaceous Cinnamon (49) `#f59994` 0.78 0.11 23 · Lincoln Green (108) `#405416` 0.42 0.09 126 · Dull Violet Black (131) `#06004f` 0.20 0.13 269 |
| hostile | Wada plate 147 + Dull Violet Black | Spinel Red (10) `#ff4dc9` 0.71 0.24 343 · Vandyke Red (34) `#740909` 0.36 0.14 28 · Turquoise Green (88) `#b5ffc2` 0.94 0.11 149 · Dull Violet Black (131) `#06004f` 0.20 0.13 269 |

The draft's permutations, assigned to the ratified stances. Which allied
permutation goes to which allied stance, and which hostile to which hostile,
is a **placeholder** carried from the draft's row order (the draft's
relationship name is in parentheses). `Unknown` and `Mercenary` have no row
until R-VD28 settles their permutations:

| stance (draft name) | field | stripe | trim | accent |
|---|---|---|---|---|
| `Self` (self) | Helvetia Blue | Grayish Lavender | Deep Violet / Plumbeous | Vandyke Brown |
| `Patron` (mutual defense) | Grayish Lavender | Deep Violet / Plumbeous | Vandyke Brown | Helvetia Blue |
| `TradePartner` (trading partner) | Deep Violet / Plumbeous | Vandyke Brown | Helvetia Blue | Grayish Lavender |
| `Client` (non-aggression) | Vandyke Brown | Helvetia Blue | Grayish Lavender | Deep Violet / Plumbeous |
| `Neutral` (neutral) | Pale Lemon Yellow | Dull Violet Black | Vinaceous Cinnamon | Lincoln Green |
| `Rival` (enemy) | Dull Violet Black | Spinel Red | Vandyke Red | Turquoise Green |
| `Foe` (total war) | Vandyke Red | Turquoise Green | Spinel Red | Dull Violet Black |

R-VD4 (which hostile set) is separate: Wada 147 + Dull Violet Black (Spinel
Red reads pink-red) against Wada 237 + Dull Violet Black (Carmine Red, Madder
Brown; needs an allied set without Grayish Lavender).

### 4.2 Rules for any livery change

Harmony (§2) is preferred over distinct colors. A replacement or a new set
must keep (limits are *placeholders*, checked in §8):

- no material color in a livery, and every livery color ≥ 0.08 ΔE from every
  material (ruling 19);
- inside a set, colors ≥ 0.10 apart;
- in each slot, no two stances with the same color or with colors closer than
  0.10 ΔE;
- allied sets cool (no warm chromatic color: chroma ≥ 0.06 outside hues
  150°–320°); hostile sets angry (at least two angry colors, none cool
  chromatic; angry means hue near 25°, chromatic and not pale, or near
  black); the neutral set gray (mean chroma ≤ 0.08);
- the most hostile stance's field the angriest color, `Neutral`'s field the
  grayest, and each row's field–stripe contrast as high as the set allows (the
  stripe band crosses field faces, §4.3).

A search over arrangements under these rules is a Rust example to be
written, `viewer/examples/livery_search.rs` (§9.1): it enumerates the
permutations of a set, keeps those that pass every rule above, and prints
them ranked by the smallest same-slot ΔE. R-VD28's two neutral permutations
are its first use. Substituting a color from outside the sets (the draft
drew substitutes from Wada plates that share a color with the set) needs the
Wada data of §2 and is not part of the prototype.

### 4.3 The livery and decal are a display, not paint — OPEN (R-VD18)

A stance is relative to the viewer, so a hull is never painted with it. Each
viewer's interface projects it over the hull. This is also what keeps a
livery out of replicated state (design law #15): it is computed per viewer
from the replay.

- **On the hull,** livery regions are made of what lies under them
  (`livery_display.physical`): field, stripe and decal faces are plating
  (with the material effect and the apex storm); trim and accent faces are
  steel. Nothing on the hull is painted in a stance's colors.
- **Color blocks that survive low poly.** The livery is laid on whole faces
  of a hull's parts, so the low-poly model (zoom 1, §12.2) carries the same
  blocks as the full model, each a flat-colored face. A part's faces are
  classed by their outward normal (top, bottom, front, back, side, upper,
  lower, chamfer) and painted by the part's `paint` map; `bands` paint a span
  of a part's axis. Each type places the four colors the same way at every
  size, which is one of the four marks of type heritage (§5.3):

  | type | field | stripe | trim | accent |
  |---|---|---|---|---|
  | SV | the main mass's sides | a band round the main mass | its chamfers (a ball: its bow and stern caps) | the bridge or cab front |
  | CV | the flight decks' tops (LCV: the body's top) | a band across the core's top | deck edges and the body's upper chamfers | the island front |
  | CU | the tower's or sail's flat sides | a band near the top | the leading faces | the dish |
  | OU | the dorsal armor (top and upper facets) | a chevron band across the nose | the chines (sides) | fin tips, the flare's face |

  Shares of the hull's surface the draft reported are in §D.72.2
  (*estimates*); the meshes' own shares are re-measured by §8's tests.
- **Trim and accent elsewhere:** nozzle collars and weapon tips take their
  livery colors directly.
- **The display** draws the same triangles a second time, lifted along their
  normals by 1.2% of the body radius plus 1.5 × the panel relief, blended at
  alpha 0.72 without writing depth (the hull hides the display's far side).
  Effects at zoom 0: a projection sweep crossing the hull about every 3 s;
  brief flicker (12% dimming at 1/14 s steps, each step's dimming drawn from a
  hash of the hull and the step, §1.3); a rim that brightens where the display
  is seen edge-on. No scanlines.
- **Dark livery colors** (Dull Violet Black, Vandyke Brown, Vandyke Red) still
  show projector light in the rim and sweep, at least 0.22 in each channel.
- **Lights are physical:** engine glows, muzzles and running lights never
  take livery colors. Running lights and windows take the hull family's light
  color (§5.6); muzzles and nozzle throats take the drive's color (§7).

Display values are *placeholders* (`livery_display`).

### 4.4 Seat decals — OPEN (R-VD5)

18 heraldic decals, one per seat of the largest fair table (`FAIR_COUNTS`):
six divisions × three charges. Seat `i` takes division `i mod 6` and charge
`⌊i / 6⌋`. Each decal is colored from the viewer's livery for that seat,
authored at 256 px, shown at 32 px with nearest filtering, as one square panel
on each flank (its side 0.34 to 0.45 of the local radius by kind). StarCraft
II's club icons follow similar limits (255 × 255; Blizzard, Patch 2.1
preview). A decal reads at zoom 0 only: at zoom 1 a Limited hull is 12 px long
(§12.2), so the seat cue there is not the decal on the hull but the decal's
division and charge drawn as a **seat mark** beside the cluster's label
(R-VD22, §12.1).

---

## 5. Hulls

### 5.1 The engine's numbers

From `docs/Hyades_mineral_cost_curve.md` §2.3 and `src/sim.rs`
`HullType::geometry` / `hull_radius`, re-run at `2520a1b`
(`examples/volume_ladder`, §D.72.3). LCU and GCU share LCV's and GCV's
geometry. These are engine values, not estimates.

| hull | family | size | shell cost (share of a General hull) | dry mass, kt (shell + drive) | `η` | `t/r` | `r` | shell cost / V | beam mounts or tubes |
|---|---|---|---|---|---|---|---|---|---|
| LSV | Systems | Limited | 0.02 | 0.0201 | 0.86 | 0.057 | 0.474 | 0.187 | 0 |
| MSV | Systems | Medium | 0.10 | 0.109 | 0.98 | 0.031 | 1.032 | 0.091 | 0 |
| GSV | Systems | General | 1.00 | 1.315 | 1.00 | 0.010 | 3.195 | 0.031 | 0 |
| LCV, LCU | Contact | Limited | 0.02 | 0.0200 | 0.75 | 0.141 | 0.345 | 0.488 | 1 beam |
| GCV, GCU | Contact | General | 1.00 | 1.100 | 0.96 | 0.025 | 2.351 | 0.077 | 317 beams |
| LOU | Offensive | Limited | 0.02 | 0.0200 | 0.64 | 0.301 | 0.269 | 1.053 | 1 beam, or 1 tube (Butte, Mesa) |
| ROU | Offensive | Rapid | 0.10 | 0.100 | 0.73 | 0.172 | 0.553 | 0.592 | 12 beams |
| GOU | Offensive | General | 1.00 | 1.022 | 0.93 | 0.054 | 1.819 | 0.166 | 440 beams |

`η` (shape efficiency) = surface area of the equal-volume sphere ÷ surface
area; `r` is the equal-volume radius in hull units; `τ = (t/r)·r` is the shell
thickness. Mounts are what `design_loadout` gives the hull (§D.72.3); whether a
Design on it is armed is the Design's.

### 5.2 Roundness is a design cue, not a constraint — RATIFIED (the author, 2026-12-01)

**No hull's roundness is constrained.** The rule of
thumb: the **relative** roundness of the engine's reference shapes is
approximately held across the ten types and their named Designs — the GSV
the roundest, the Systems hulls rounder than the Contact hulls, the Contact
hulls rounder than the Offensive ones, and the LOU the least round (§5.1's
`η`). The family order compares hulls of one size; across sizes the larger
hull is the rounder, so a General hull of any family is rounder than any
Limited hull (the GOU, 0.93, against the LCV, 0.75). The purpose is to
give a designer cues, not to bound the design space. The requirement (§8) is that every
form follows the engine's order (§D.72.4): the ten `Unnamed`
forms (the author, 2026-12-02, after the clay GCU read as the least round
hull) and the eleven named Designs, each **held to its hull's `η`** (the
author, 2026-12-03). The forms fall in eight tiers, one per distinct `η`: the
GSV and its Designs roundest, then the MSV's, the GCV's and GCU's, the GOU,
the LSV's, the LCV's and LCU's, the ROU, and the LOU's least round. **The
order is not met.** The round 9 forms were placed in their tiers with
`roundness.py`, whose area estimate overstates the `η` of thin parts (a plate
0.024 thick reads 0.489 against 0.294 exact); measured on the forms' meshes,
whose area is within 6% on the same plates, the order fails, with the
`Unnamed` LSV (0.388) below every LCV form (§D.72.4, *the roundness estimator*). The
clay's values sit below the engine's, because plates, bells and struts add
surface; the order is held, not the values.

The reference shapes the cue is read from: a cylinder for the Limited hulls
and the ROU (the ROU's `η` = 0.73 is the Gangster anchor's cylinder at
κ = 4, cost curve §2.2), and a prolate spheroid for the MSV and the General
hulls (the GSV a sphere), each solved to the engine's `η` and to the volume
(4/3)π`r³`. The cost curve calls Medium and Rapid hulls ellipsoids and leaves
their semi-axes open (R-MC3a); R-VD15 follows R-MC3a.

### 5.3 The design bible: principles — OPEN (R-VD16, R-VD26)

A player reads a hull's **type** from its character and marks, its **size**
from its mass and its human-scale lights, and its **Design** from its
silhouette, its mount points and its hardware,
at every zoom where the hull is a model (zooms 0 and 1).

**What the two inspiration sources contribute, and what they cannot.** The
author named *Stars! Supernova Genesis* and *EVE Online*. Hyades takes
principles from them, never a shape, a name, a color scheme or a silhouette.

- *EVE Online*'s published redesign notes (§References) describe three
  practices this spec adopts: a ship's **silhouette is checked from the front
  and top, not only the side**, because a shape that reads from the side can
  read as one block from the front; a variant keeps enough of its hull to
  be recognized; and a role is shown by
  **exaggerating the shape its function already suggests**. The same notes
  record the cost: concealed detail spent "a lot more polygons" than planned.
  **Hyades has no factions; it applies EVE's faction practice to its three
  hull families instead** (the author, 2026-12-01, and 2026-12-03: the
  per-hull rulesets did not make the Systems or the Offensive hulls read as
  one family). Each family has one set of **touch points** (§5.3.1) — a
  gesture, a construction, armor, windows, drives and weapons — kept at
  every size and chosen to contrast with the other two families', the way
  one EVE faction's ships are told from another's. Every seat builds the
  same ten hulls, and a seat is told apart by its livery and decal (§4),
  never by its shapes.
- *Stars! Supernova Genesis* was announced with a hull-and-components ship
  model ("30 hull types for vehicles, nearly 30 beam weapons, 16 engine
  types"; GameSpot, §References) and with a race's weapons not visually
  distinct from another race of the same kind. Hyades takes the
  **hull-plus-visible-components** model: a weapon module or a drive looks the
  same on every hull that mounts it, scaled, so a player who has learned it
  once reads it everywhere. No published source available to this revision
  describes that game's ship silhouettes; nothing here is drawn from them.
- **What neither source has: the budget.** Zoom 1 draws a Limited hull 12 px
  long and a General hull 31 px, in 196–1,452 triangles (the draft's
  estimate, §D.72.2), many at once. Detail that needs a close camera does not exist at
  zoom 1. So every cue below is assigned to the zoom at which it is visible.

**The principles** (each a *placeholder* rule until R-VD16 and R-VD26 are
ratified):

1. **Silhouette first, from every angle.** At zoom 1 a hull is identified by
   its outline in one flat color. The galaxy view is top-down (interface
   §6.1) and a hull flies in 3D, so any view of it can reach the screen,
   turned to any heading. Each hull is checked as a solid silhouette at its
   zoom 1 length (12, 19.2 or 30.7 px) from 40 directions spread over the
   sphere, each turned onto its long axis, against every view of every other
   hull (§8). A Design whose silhouette from some angle matches another
   hull's from some angle fails.
   **The check is run twice**: once at zoom 1 length, and once with every
   view scaled to fill the same frame, so an outline cannot pass on size
   alone (the author, 2026-12-02: the GCU from above read as the MSV from
   the front). A round hull seen end-on is a disk, so every round hull needs
   a mass that breaks the disk from that axis: the GCU's upright wing, the
   MSV's side pod.
   **A mass that tells a Design apart breaks the outline along at least two
   of the three axes** (*placeholder*, from §D.72.4): a tall element also
   reaches forward, aft or sideways, and a flat element also bends. A mass
   that extends along one axis only disappears when seen along that axis: in
   the first draft, Watchfire's terraces and Vigil's tower vanished from
   above, and Tripwire seen edge-on matched an LOU seen broadside.
2. **Each family has touch points, and every Design in it keeps them**
   (the author, 2026-12-01 for the rule, 2026-12-03 for its level). The
   touch points (§5.3.1) fix what every Design in the family shares — its
   gesture, its construction, its armor, its windows, its drives and where
   its weapons sit — together with its character, livery block placement
   (§4.3), window and running-light color (§5.6) and zoom 2 light shape
   (§12.3). The hull adds its size and its roundness tier (§5.2). Inside
   these, a Design's massing is free.
3. **A Design is a composition, written as a character, a massing and a
   gesture** (§5.3.2). It is not a base hull plus a part: a Design may
   reshape, wrap, split or hang masses off its hull's body, provided the
   result keeps its family's touch points, its hull's roundness tier and the
   engine's size (§5.1).
4. **Detail that distinguishes a Design is at least 2 px at zoom 1** in one
   screen dimension: at least 0.17 of the hull's length on a Limited hull
   (2 of 12 px), 0.10 on a Medium (2 of 19.2 px) and 0.07 on a General (2 of
   30.7 px). Anything smaller is zoom 0 detail.
5. **Function shows, character leads.** A miner should look like it bites,
   a colonizer should glow with lived-in windows, a freighter should look
   heavy, a picket should look like it is watching. The character line
   (§5.3.2) decides how; the role only says what must be legible.
6. **Weapons and drives are components.** A module looks the same on every
   hull (§6.1), in the Design's weapon material (§6.2).
7. **Struts are structure, not supports** (the author, 2026-12-01). A strut
   or lattice may be exposed where it *is* the hull: a section of open
   structure standing in place of plating, inside the hull's outline. It
   never stands off the hull holding a plated part, a tank or a module in
   space — no trusses, girder cages or open frames around a working ship.
   Every plated part is mounted on the hull's skin or on another plated part.
8. **A named Design is unique inside its family's touch points, and its
   mounts and hardware differ substantially** (the author, 2026-12-01). A
   named Design changes the counter graph, so a player must be able to tell
   it from every other Design on the same hull at a glance. It keeps every
   touch point of its family — a crewed hull's windows stay visible, a
   Systems hull keeps its bands and collar — and differs in its massing, **where its weapons and modules
   are mounted, and what hardware it carries**. *Example:* a light
   deep-space beam ROU and a main-battle-line missile ROU are both hunched
   and armored with their crew behind a slit, but the first carries a few
   long beam mounts along its spine and a large sensor array, and the second
   carries banks of launch cells across its shoulders and a heavy magazine
   bulge, and the two read as different ships from any distance. There is no
   minimum silhouette difference from the `Unnamed` form, and no Design is
   required to carry an animation; how a hull's role is animated is R-VD27.
9. **Later is more elaborate** (the author, 2026-12-01). Hull types, sizes
   and Designs that a seat reaches later in a game are more complex and more
   striking to look at than earlier ones, so the fleet's look shows the
   empire's progress. The budget grows by stage (all *placeholders*; which
   card unlocks which Design is the Technology tree's, and the stage follows
   it once it is set):

   | stage | hulls and Designs | secondary masses | small details at zoom 1 | triangles at zoom 1 |
   |---|---|---|---|---|
   | 0, the seeded roster | LSV, LCV and their first Designs (Taproot, Outrider) | 1–2 | 2–4 | ≤ 300 |
   | 1, Medium, Rapid and later Limited | MSV, ROU, LCU, LOU, and any Design a card unlocks on an LSV or LCV | 2–3 | 4–8 | ≤ 700 |
   | 2, General | GSV, GCV, GCU, GOU | 3–5 | 8–16 | ≤ 1,500 |

   Within one hull, a Design unlocked later is more elaborate than the one
   before it. Plating tier (§5.6's plates) adds to the same progression
   without a rule of its own: a super or apex hull already reads richer.

#### 5.3.1 Three families, one set of touch points each — OPEN (R-VD16)

Each hull family is designed the way *EVE Online* designs a faction (the
author, 2026-12-03). CCP's redesign notes for the Minmatar Rupture
(§References) name the faction's **touch points** and keep them at every
size: a silhouette gesture (a wedge, an inverted pyramid, a high rear), a
construction ("everything should be on display", against the Caldari's
enclosed "sleek and uniform shell"), its armor (chunky spaced plates), its
windows, its engines ("oversized") and where its weapons sit. Each
faction's set is chosen to contrast with the others'. Hyades does the same
for its three families. **The Contact vehicles and the Contact units are one
family** (the author, 2026-12-03): one wing, lying flat on a vehicle and
standing upright on a unit. Every row is *proposed* (R-VD16), except where a
ruling is named.

| touch point | **Systems** (LSV, MSV, GSV) | **Contact** (LCV, GCV, LCU, GCU) | **Offensive** (LOU, ROU, GOU) |
|---|---|---|---|
| character | a home that travels: generous, rounded, lived-in | a working platform that goes out and looks | a warship built to hunt |
| gesture | **level and buoyant**: one swollen body, carried flat | **a swept wing whose root is the hull**, flat on a vehicle, upright on a unit: the core is the wing's thickened root, and only the root carries mass; the tip ends free, as the Tempest's sails do (the author, 2026-12-03) | **a wedge**: the prow lower than the shoulders, every line raked toward the target |
| construction | enclosed: one smooth sphere or capsule, its tanks and pods faired into it | open: deck undersides show their ribs; dishes face ahead on drums at the root | enclosed angular armor, an inverted pyramid in section, with chines |
| armor | a smooth shell; plate seams are texture, not massing (the author, 2026-12-03: no bands or rings) | deck plating with lit edges | faceted plates |
| windows | flush rows of warm windows, lights only (the author, 2026-12-03: no bow gallery) | a lit crew island or dome on the wing | none: sensor slits under an armored brow |
| drives | a collar of bells on a neck behind the body | nacelles faired into the wing's trailing edge | bells in a row across a flat stern |
| weapons and hardware | in blisters on the shell | on the wing's leading edge near the root, and on the island | a spinal weapon or rails past the prow, batteries in rows along the flanks |
| height | plated sails over the collar | plated sails rooted beside the core | a dorsal sail aft, a ventral keel |
| lights, shader, texture | warm windows, satin metal, plates in rows of latitude | lights in the Contact color on the deck edges, satin metal, plates along the wing | the sensor slits in the threat color, matte armor, plates raked forward |

**Every form reads as a spaceship first** (the author, 2026-12-01). It is
assembled from ship parts: pressure hulls, tanks, armor plates, struts,
booms, dishes, turrets, radiator panels and drive bells. The benchmark is
the author's reference images from the *Stars! Supernova Genesis* ship
designer, which read as spaceships even as untextured clay. No Design is
drawn as an animal or an object, and no part is shaped as a body, limb,
tail, head or shell.

**No masts** (the author, 2026-12-02). A thin pole standing off the hull
is not used for height or reach. A hull gains height with **plated sails**:
framed, ribbed panels swept back, in the proportion of *EVE Online*'s
Tempest (the author's example of a well-designed vertical ship; proportion
only, nothing copied). A dish sits on a drum, a boom or a wing, never on a
pole. Forward reach comes from a heavy boom, a barrel or a rail.

**Every form is one body** (the author, 2026-12-03). Every part touches the
hull or another part across a face, so the clay form is one connected piece;
a part that floats free of the hull, however small, is a defect
(`docs/visual/silhouettes/connected.py`, §8). With pods faired into the
hull rather than hung on struts, the Systems construction keeps principle 7.

**What the hull adds** is its size (§5.1), its roundness tier (§5.2) and its
`Unnamed` form (§5.4). Within a family the General hull is the roundest,
because the touch points are the same and its primary mass is fuller:

| hull | `η` (§5.1) | tier | primary mass |
|---|---|---|---|
| GSV | 1.00 | 1 | a great sphere |
| MSV | 0.98 | 2 | a sphere |
| GCV | 0.96 | 3 | a long core grown from a flat wing's root |
| GCU | 0.96 | 3 | a round core under an upright wing |
| GOU | 0.93 | 4 | a massive rounded hull, the only rounded Offensive one |
| LSV | 0.86 | 5 | a short capsule |
| LCV | 0.75 | 6 | a flat wing |
| LCU | 0.75 | 6 | an upright wing on a foot |
| ROU | 0.73 | 7 | a wedge |
| LOU | 0.64 | 8 | a narrow wedge, the least round |

The family table of lineages and the ten per-hull rulesets this section
held until 2026-12-03 are in §D.72.4, with why they were replaced.

#### 5.3.2 Adding a named Design — OPEN (R-VD26)

A new Design is written in this order, and lands as a row in §5.4.

1. **The character line.** One sentence describing what the ship is like to
   meet, written before any shape, in the way the Culture novels describe a
   ship class by what it does to whoever meets it. *Example:* "Outrider —
   the first light an empire sends ahead of itself: a broad, quiet hull with
   an observatory where its crew stand watch, and a lantern at its bow." The
   line must not fit any existing Design on the same hull; if two lines could
   swap, one of them is rewritten.
2. **The massing.** One primary mass (about 60% of the silhouette), its
   secondary masses (about 30% together) and small details (about 10%)
   (*placeholder* shares; counts by stage, principle 9). Name each mass and
   what it does. Masses may be any shape — shells, crags, petals, collars,
   tanks, blades, spires — and may wrap, overlap or contradict each other,
   as the *Stars! Supernova Genesis* probe wraps a mechanical core in two
   curved shells and its tanker bands a sphere and slings a tank beneath it.
3. **The gesture.** The line the silhouette makes and where it leads the eye:
   lunging, hunched, rearing, coiled, sprawling, upright, slung. Two Designs
   on one type do not share a gesture unless their massing is unlike.
4. **At least one contrast** inside the Design: round against angular,
   smooth against busy, or heavy against slender. Contrast is what makes a
   small silhouette read as designed rather than as a lump.
5. **The mount points and hardware** (principle 8): where each weapon and
   module sits and what it carries, chosen to differ substantially from every
   other Design on the hull, because a named Design changes the counter
   graph. Then the stage's budget (principle 9).
6. **Check it:** every touch point of its family (§5.3.1), its hull's
   roundness tier (§5.2), principle 4's 2 px, and principle 1's silhouette
   difference from every other hull and Design from every angle (§8). Add its
   massing to `docs/visual/silhouettes/volumes.py` as a function of its
   primary mass's scale, solve that scale to its tier with
   `roundness.py`, and run `compare.py` in both modes.
7. **Name it** under §5.3.3, then add its row to §5.4 and its hardpoints to
   §6.1.

There is no fixed vocabulary of parts and no grid of slots: the family's
touch points keep a new Design related to its siblings, and the character line,
the mounts and the silhouette test keep it distinct from them.

#### 5.3.3 Naming a Design — OPEN (R-VD29)

The engine's names follow a landform convention (R-O42b): small landforms
for Limited hulls, larger for larger. *Proposed alternative convention:* a Design's name says, sincerely and in
one or two words, what the ship means to the empire that built it — the
trees spec's satire (`Hyades_trees_and_card_value.md` §1), told straight:
a colonizer is a promise (**Seedfall**, **Hearthland**), an armed colonizer
an entitlement (**Manifest**), a picket a guardian (**Watchfire**,
**Vigil**), a scout a longing (**Wanderlust**, **Outrider**). Rules: no name
taken from a ship, ship class or faction of the three works this spec draws
on (Banks's Culture novels, *EVE Online*, *Stars!*); no two Designs
share a first letter on one hull; a name is a word a player can say. The
proposed names are in §5.4. Adopting them renames the engine's `Class`
variants in the same change, because engine identifiers use the docs' terms
(`AGENTS.md` §6).

### 5.4 The ten hulls and their named Designs — OPEN (R-VD7, R-VD26, R-VD29)

Every row is proposed. The engine's `Class` names are ratified (R-O42b,
Technology §1.6); the proposed names beside them are an alternative, OPEN
(R-VD29, §5.3.3). The Design's role is the engine's; the stage is principle
9's. Hardpoints are §6.1's. The **`Unnamed` form** is what a hull looks like
with no named Design; it keeps its family's touch points (§5.3.1) and its
hull's roundness tier (§5.2) like any Design.

| hull | stage | `Unnamed` form |
|---|---|---|
| **LSV** | 0 | a short smooth capsule, two pods faired high on its shoulders in a V (so the view from the front is a V, not a cross), a radiator fin aft on each flank, a collar of three bells, a low plated sail |
| **LCV** | 0 | a delta wing, wider than long, whose root thickens into the hull; a crew island at the root with a plated sail above it and a shorter one below, two nacelles beside it in the trailing edge; the tips free |
| **LCU** | 1 | the LCV's wing stood upright on a long foot, its tip free; the crew island, a forward-facing dish and two nacelles in the foot |
| **LOU** | 1 | a narrow wedge with the prow lower than the shoulders, twin rails past the prow, two turrets on each flank, a swept fin on each flank, a small dorsal sail, two bells across a flat stern, a ventral keel |
| **MSV** | 1 | a smooth sphere, a bridge reaching forward from the bow, a collar of three bells, one pod faired under the starboard flank (asymmetric), plated sails above and below the collar |
| **ROU** | 1 | a wedge (the engine's solid) with the prow lower than its shoulders, a spinal barrel past the prow, three turrets on each flank and one dorsal, a tall swept plated dorsal sail, broad radiator fins aft, three bells across a flat stern, a ventral keel |
| **GSV** | 2 | stately: a great smooth sphere at the bow with an iris (R-VD19), a spine aft, a collar of four bells, a swept sail above and a shorter one below (the Tempest's proportion) |
| **GCV** | 2 | a broad clipped delta set aft, whose root swells into a long core that runs past the wing's apex as a blunt prow; the crew island on the core, four nacelles beside the root in the trailing edge; the tips free |
| **GCU** | 2 | the GCV's wing stood upright on a round core, its tip free; the crew island at its foot, a forward-facing dish on the core's bow, a short flat wing under the core, two nacelles |
| **GOU** | 2 | a massive rounded hull whose armored prow splits around the spinal gun; a stepped superstructure with two turrets and a tall swept plated sail aft, a shorter one below; sponsons carrying turret rows, each with a radiator fin aft; five bells in a row across a flat stern |

| Design: proposed name (engine `Class`) | hull · role (engine) | stage | character | massing and gesture | mount points and hardware |
|---|---|---|---|---|---|
| **Taproot** (Meadow) | LSV · Miner | 0 | a mining tug that clamps onto a rock and works it | primary: the LSV's capsule, squat. Secondary: two cutter booms on pylons under the belly, spread wider than the hull and reaching well past the bow, each ending in a cutter disk; an ore hopper between them; the collar of three bells. Gesture: **hunched** toward the rock. Contrast: a smooth body, working booms | a cutter head at the tip of each boom; the ore intake in the hopper; tool racks along the cab |
| **Wanderlust** (Spur) | LSV · Scout | 1 | a small, light scout that goes farther than anything else | primary: a slim capsule with its collar. Secondary: a heavy sensor boom ahead of the bow, tapering to a sensor head; two broad radiator panels on pylons, raised in a dihedral. Small: the boom tip. Gesture: **reaching**, the boom ahead of the hull. Contrast: a small hull, wide panels and a long boom | sensors in the boom head; radiators in the panels; no weapon mount |
| **Outrider** (Tor) | LCV · Scout, armed survey | 0 | the first light an empire sends ahead of itself: a broad, quiet hull with an observatory where its crew stand watch, and a lantern at its bow | primary: a crescent wing, its tips reaching aft of the stern, a raised spine. Secondary: an observatory dome lit warm from inside; the lantern, a sensor head on a short neck ahead of the bow; two nacelles beside the root. Small: window rows behind the leading edge, the beam on the starboard wing. Gesture: **gliding**, leaning toward what is ahead. Contrast: smooth plated wing, open glowing lantern | one beam mount on the starboard wing's leading edge (the author, 2026-12-01); the lantern on the bow; whisker antennas ahead of it |
| **Watchfire** (Cairn) | LCV · Picket | 1 | a picket that watches a lane with one great sensor dish | primary: a swept, clipped wing, its root thickened into the hull, with a crew island. Secondary: one great dish on a drum at the root, facing ahead; two canted plated sails rooted beside the island. Small: a turret on the port wing's leading edge near the root, two nacelles. Gesture: **watchful**, the dish high and forward. Contrast: a low flat wing, a tall round dish | one beam turret on the port wing; the dish |
| **Seedfall** (Delta) | MSV · Colonizer | 1 | a habitat ring carrying a colony to its new world | primary: a smooth capsule. Secondary: five landing pods faired round its bow like a seed head; the collar of three bells; a plated sail. Small: pod hatches. Gesture: **seeding**, its pods held forward. Contrast: a smooth body, a cluster of pods | landing pods round the bow; no weapon mount |
| **Tradewind** (Ford) | MSV · Freighter | 1 | a long-haul freighter, heavy with what it carries | primary: a long smooth capsule riding a flat deck of sixteen containers wider than the hull is long, on a keel. Secondary: the collar of three bells; a plated sail. Small: container seams. Gesture: **laden**, unhurried, low over its load. Contrast: a smooth body, a busy deck | containers on the deck; no weapon mount |
| **Hearthland** (Range) | GSV · Colonizer | 2 | a world carried to a new sky | primary: the great sphere. Secondary: a crown of three glazed domes on its upper face; two garden pods faired low on its flanks; the collar of three bells. Small: dome glazing, city speckle. Gesture: **settled**, crowned. Contrast: a smooth sphere, a glazed crown | transfer bays in the garden pods; no weapon mount |
| **Plenty** (Strait) | GSV · Freighter | 2 | a bulk carrier whose cargo spills out of its open bow | primary: a fat smooth capsule. Secondary: a block of containers standing out of its open bow; two pods faired on its flanks; the collar of three bells; a plated sail. Small: container rows. Gesture: **pouring** forward. Contrast: a smooth body, a busy bow | docking clamps at the bow's rim; containers in it |
| **Manifest** (Scarp) | GCV · Colonizer, armed | 2 | a walled city on the march, and whoever is in the way | primary: a delta wing whose root swells into a round core. Secondary: a wedge ram for a prow; an armored bulwark on the core's starboard shoulder carrying three gun towers; the domed city rising on the port shoulder. Small: window walls, gun barrels, deck-edge lights, two nacelles. Gesture: **advancing**, lopsided. Contrast: lit domes, dark bulwark | a turret on each of the three towers; the ram; none in the city |
| **Vigil** (Butte) | LOU · Sentry (missile) | 1 | a sentry that holds a lane with rows of launchers on both flanks | primary: the LOU's wedge, shortened. Secondary: three missile launcher banks in a row along each flank, each a boxy block topped with cell lids; a plated sail rising aft and leaning forward; two sensor rails spread in a V past the prow; a swept fin on each flank. Small: two bells across the stern, the keel. Gesture: **poised to strike**. Contrast: a lean wedge, heavy flank banks | six launcher banks, three per flank; sensors in the rails and the sail |
| **Tripwire** (Mesa) | LOU · Picket (missile) | 1 | a picket lying low and wide with its hatch cracked open | primary: a flat arrowhead hull. Secondary: an armored hatch raised at the prow; a slim pod on a strut along each flank carrying three launcher banks in a row; four antenna spars angled down from the pods. Small: the sensor slits under the hatch's lip, two bells across the stern, a small sail. Gesture: **crouched**, ready to spring. Contrast: a flat hull, raised hatch and stepped banks | six launcher banks, three per pod; tripwire sensors at the spar tips |

The GSV iris — its blades, opening and interior — is R-VD19. Whether the
engine's two-role-per-hull classes (Vigil and Tripwire, engine Butte and
Mesa, share a loadout and differ by role) should differ in shape at all,
since §1.1 assigns role to animation, is part of R-VD26; *recommendation*:
yes, because the engine treats them as two Designs and a player chooses
between them. The stage of each Design is a *placeholder* until the
Technology tree sets which card unlocks it.

**A sample: Outrider (engine `Tor`)**, accepted by the author (2026-12-01) with the beam moved to the wing, is drawn as its zoom 0 hero view, the
inspection model shown in an info panel beside its engine stats and livery,
in `docs/visual/outrider_sample.html` (a standalone page; it loads three.js
r128 from cdnjs and three.js 0.128.0's post-processing from jsDelivr). It is
an illustration for the author's review, not a mesh the game reads (§5.5 is),
and it carries no triangle budget: the stage budgets in principle 9 apply to
the zoom 1 map model, which is a separate, smaller mesh not yet drawn.

### 5.5 The hull files — OPEN (R-VD7)

Each hull is a list of parts, written fresh in Rust in
`viewer/src/hulls.rs` from §5.1 (sizes, read from the engine's `HullType`,
never restated) and §5.3–§5.4 (the parts). There is no external data file
and no parser: the tables are Rust constants the renderer and the tests both
read, so the Lineup, the game and the checks cannot draw a hull differently.

| part field | meaning |
|---|---|
| `kind` | `Loft` (cross-sections along the hull axis), `Ball` (an ellipsoid), `Box`, `Cylinder`, `Cone` |
| `at`, `size` | position and extents in hull units, relative to the hull's radius `r` |
| `paint` | which channel each face takes: plating, a livery slot (§4.3), hardware, weapon material |
| `hardpoints` | the hardpoints on the part (§6.1) |
| `greebles` | coverage on its plating faces (§5.6) |

A named Design is its own part list, keyed by `Class` (`ships.designs`); the `Unnamed` form is the hull's list.
A hull's own values override its kind's (`ships.kinds.<kind>`), field by field.
The first meshes are low-poly and placeholders; the part list is what R-VD7
reviews.

### 5.6 Human scale, texture and greebles — OPEN (R-VD5, R-VD17)

| rule | value (*placeholders*) |
|---|---|
| human-scale lights | windows, deck lights and running lights have a fixed size in meters (`ships.scale`: 56 m per hull unit, window 0.4 m, running light 1.2 m, decks 3.5 m apart, windows 2.5 m apart), so the same light is a speck on a GSV and a porthole on an LCU. Lit windows stand in rows on crewed parts' sides. On Systems and Contact hulls a share of greebles carries one work light (`ships.kinds.<kind>.greeble_lights`: Systems 0.30, Contact 0.25, Offensive 0). Running lights mark the hull's extremes. Each light goes dark for 12% of its own period of about five minutes (`lighting.twinkle`). Color by family (`ships.kinds.<kind>.lights`): Systems **Seashell Pink** (43, `#ffcfc4`), Contact **Calamine Blue** (116, `#80ffcc`), Offensive **Hermosa Pink** (1, `#ffb3f0`), from one Wada plate (176) |
| scale | the engine has no length unit. At 56 m per unit the GSV is about 360 m across (R-VD17); the Culture fiction's GSV is tens of kilometers (`Hulls_classes_the_qualitative_counter-graph.md`), and the cost curve keeps the engine's ratios, not the fiction's lengths |
| fine texture | hardware slots carry staggered plates about 1.6 m × 0.9 m with grooves and per-plate tone and roughness, inside 6.4 m × 3.6 m plates (`ships.texture`); plating carries it at 0.35 strength. Zoom 0 only |
| greebles | per hull (`greebles`: `coverage` and weights, merged over the kind's), on plating faces only (never on livery faces, decals or weapons). They take the plating's own color darkened (`greeble` ×0.62, `greeble_dark` ×0.36, applied to the sRGB-encoded color before linearizing), rough (0.68–0.72), weakly metallic (0.30–0.35) (`ships.greebles.remap`: steel → greeble, frame → greeble_dark) |
| plates by tier | the plating is laid as plates, and the plating's tier (§3.2) sets their size and shape (the author, 2026-12-01; sizes *placeholders*). **Basic:** roughly standardized — rectangles of one size, 6.4 m × 3.6 m, in staggered rows along the hull axis; seams are zoom 0 detail. **Super and apex:** much larger plates of variable shape — polygons cut to the hull's curvature, from about 25 m across on a super hull up to a whole face on an apex hull, so the seams read at zoom 1 on Medium and General hulls and tell a refined hull from a basic one before its color does (R-VD8) |
| panel relief | 0.15 `τ` (R-VD8) |

---

## 6. Weapons (Design)

### 6.1 Hardpoints and modules — OPEN (R-VD7, R-VD10, R-VD25)

A **hardpoint** is a place on a part's face, in the hull's file (§5.5):

| mount | where | size |
|---|---|---|
| `turret` | on the face at (`s`, `u`) | a share of the part's local half-thickness |
| `spinal` | along +x from the hull's nose, at height `y` | a share of the hull's half-height, and a share of its length |
| `blister` | a housing over [s0, s1] on the face, its axis 0.55 of its radius off the face, faired into the armor | a share of the part's local half-thickness |

**A hardpoint is a drawn group of the engine's mounts** (R-VD25). The engine
gives a GOU 440 beams and a GCV 317 (§5.1); a model cannot draw them one by
one at zoom 1. *Proposed:* a hull's mounts are divided evenly across its
hardpoints, and a hardpoint's module is drawn at its fixed size whatever its
share. A Design with zero mounts draws no hardpoint. The count a player needs
is drawn elsewhere (zoom 2's strength bar, §12.3; the inspector).

The **Design's loadout** fills each hardpoint with a module. The engine builds
**beam** and **missile** loadouts (`combat::Loadout`); a Design has one or the
other. Drones are proposed and not in the engine; a drone module is drawn
only once a weapons Design specifies one (R-VD10).

| module | turret | spinal | blister: body | blister: tip |
|---|---|---|---|---|
| beam | twin-barrel turret: frame base, weapon-material housing, steel barrels, accent muzzles | a weapon-material lance with steel field coils and a glowing accent muzzle | the pod ringed by five **capacitor banks**, each a rim hoop with a glowing `charge` hoop (stored energy) | an emitter barrel |
| missile | launcher bank: a boxy weapon-material block with a 2 × 2 grid of raised cell lids, an accent band; a missile Design carries **several banks in a row along each flank** (three per side on the LOU), because reloading is slow (the author, 2026-12-02) | a weapon-material collar of six tubes | the pod with a **magazine deck** along its top (weapon material, frame lid) and two rows of dark reload hatches (stored rounds) | a triple tube cluster |
| drone (proposed, not built) | hangar module: weapon-material housing, a dark bay mouth, a launch rail with two parked drones | a forward hangar mouth with lights and three drones out front | in place of the pod, an enclosed **hangar nacelle** in the weapon material: bow block, dark launch-tube mouth, rim bands, lit launch slit | a small bay mouth |

| hull | hardpoints (*placeholders*) |
|---|---|
| LSV, MSV, GSV | **none** — a Systems hull has no payload volume (§1.1) |
| LCV | 1 turret on the body's top, 0.45 |
| GCV | 4 turrets on the core (2 top, 2 bottom), 0.18 |
| LCU | 1 turret on the sail's starboard face, 0.45 |
| GCU | 6 turrets on the tower (front and back at s 0.35, 0.65; port, starboard), 0.14; spinal 0.18 × 0.18 at its foot |
| LOU | spinal 0.5 × 0.25; 2 turrets on its flanks, 0.55. Butte: three launcher banks along each flank, in place of the turrets; Mesa: three launcher banks along each sponson. The engine gives the LOU **one tube** (§5.1), so these banks draw one tube's cells and magazine as a group (R-VD25); how many banks a tube count draws on larger hulls is OPEN under R-VD25 |
| ROU | 3 blisters (top, port, starboard) over s 0.40–0.72, 0.5; spinal 0.45 × 0.20 |
| GOU | 5 waist blisters over s 0.30–0.50 (top, port, starboard, two below), 0.42; 3 nose blisters over s 0.62–0.88 (top, port, starboard), 0.30; spinal 0.26 × 0.10 |


### 6.2 The weapon material — OPEN (R-VD13)

Weapons are a separate paint slot, `weapon` (color `weapon_material`, finish
`weapon_tier`). The Design chooses a composition; the plating rule (§3.2)
turns it into one material, and the housings get that material's color, tier
finish and effect, or the apex mirror and storm. The value `hull` uses the
hull's plating. Default: Magenta (Rosepeter), whose bond energy feeds weapons
(R-M1; *placeholder*). The engine records one bill per hull
(`hull_minerals`) and no separate weapon bill; until a weapons Design carries
one, the prototype draws weapons in the default.

The ship shader has two material channels: 0 for plating (and the panels
under the display), 1 for the `weapon` slot. Each channel has its own effect
kind and parameters, apex flag and iridescence; storm parameters are shared.
Iridescence applies only to fragments of an apex channel.

---

## 7. Drives (Design) — OPEN (R-VD10)

The engine's drive is one quantity, thrust per drive mass (R-MC16), scaled by
a per-empire factor `f` that the first Technology card writes (T-136, not
built). There is no drive technology to choose. The four looks below are
proposed Design content for when drive technologies exist:

| drive | fiction | exhaust |
|---|---|---|
| fusion torch | Cage Ice hydrogen as propellant | a narrow white-hot core with standing shock diamonds in a blue sheath, flickering fast; 7 nozzle radii long |
| bond-energy rocket | Rosepeter's single-bonded nitrogen | a short, ragged, turbulent flame, yellow to red; 3.5 radii |
| magnetoplasma | superconducting magnets confining a plasma | a long thin violet beam wound with moving helical striations; 11 radii |
| countermass keel | negative mass | no exhaust: a viewer-facing disc around each nozzle lenses space (dark core, bright ring, ripples running inward); nozzle glow at 25% |

**What the prototype draws**, from the replay's `accel` and `burn` (interface
§3): every hull uses the fusion torch; its length scales with the hull's
acceleration relative to its hull type's empty acceleration (*placeholder*),
it points aft while gaining speed and forward while braking (the replay's
`burn` sign, as interface §7.1's plume already does), and it is off while
coasting. That is the cue observers need in a fight — who is burning toward
whom — and it reads the engine rather than a look with no quantity behind it.

Each nozzle's exhaust is one camera-facing quad drawn after the hull without
writing depth; light adds, and the countermass core darkens what lies behind.
Nozzle throats and engine glows take the drive's core color. Colors, lengths
and widths are *placeholders*.

---

## 8. Checks

Write these as tests in `viewer/tests/design.rs` (ruling 12), before the
renderer they test, using the viewer's own OKLab conversion
(`viewer/src/color.rs`) and the Machado et al. deuteranopia matrix at
severity 1.0. Limits are *placeholders*. The tests assert the **limits**; the
middle column is what the author's draft reported (§D.72.2), kept so a reader
can see whether the repository's values differ. The values the tests measure
on first run are recorded in §D.72, and the reported column is not a golden.

| check | draft's reported value | limit |
|---|---|---|
| materials: min ΔE | 0.158 (Magenta – Red) | ≥ 0.12 |
| materials under deuteranopia: min ΔE | 0.081 (Cyan – Magenta) | ≥ 0.04 |
| materials (chromatic): lightness spread | 0.22 | ≤ 0.25 |
| super hue vs the midpoint of its basics, max | 23.7° | ≤ 25° |
| liveries: same color in the same slot | 0 | 0 |
| liveries: min ΔE between two colors in one slot | 0.138 (`Patron` – `Rival`, trim) | ≥ 0.10 |
| liveries: min slot-wise mean ΔE between stances | 0.259 | ≥ 0.10 |
| the same under deuteranopia | 0.205 | ≥ 0.05 |
| any livery color to any material color | 0.082 (Deep Violet / Plumbeous – Cyan) | ≥ 0.08 |
| fixed hardware color to material color | 0.115 (rim – Green) | ≥ 0.10 |
| livery–plating harmony: worst (livery, material) mean; mean of 49 | −0.251 (`Client` on Blue); 0.008 | reported once the harmony method of §2 is built; not in the prototype |
| material pairs Wada placed together | 6 of 21 | reported once the Wada data of §2 exists; not in the prototype |
| livery color pairs Wada placed together | 27 of 42 | reported once the Wada data of §2 exists; not in the prototype |
| every mesh vertex and normal finite | — | required |

Added by this revision, each against the engine:

| check | limit |
|---|---|
| the model's `η`, `r` and hull family are read from `HullType` (through the replay or the contract test), not restated | equal |
| a hull with zero mounts and zero tubes has no hardpoint | required |
| every named `Class` has its own part list, and its row in §5.4 has a character, a massing, a gesture and its mount points and hardware | required |
| every detail that distinguishes a Design meets §5.3 principle 4 at its hull's zoom 1 size | required |
| no view of one hull matches any view of another at zoom 1 length, over 40 directions, each turned onto its long axis, under 4 reflections (§5.3 principle 1; `docs/visual/silhouettes/compare.py`) | ≥ 8% of the larger mask differs (*placeholder*) |
| the same, with every view scaled to fill one 24 px frame (`compare.py <threshold> shape`) | ≥ 15% of the larger mask differs (the author's target, 2026-12-02; met by the round 6 volumes, §D.72.4) |
| every form's measured roundness, the ten `Unnamed` forms and every named Design at its hull's `η`, follows §5.1's `η` order (`docs/visual/silhouettes/roundness.py`) | required (the author, 2026-12-02, and 2026-12-03 for the Designs): forms of unequal `η` at least 0.01 apart, forms of equal `η` within 0.02 (both *placeholders*). **Not met** on the meshes; `roundness.py` overstates thin parts (§D.72.4) |
| every form is one body: every voxel of its clay form joined to every other across faces (`docs/visual/silhouettes/connected.py`) | required (the author, 2026-12-03) |
| every model's triangle count at zoom 1 is within its stage's budget (§5.3 principle 9) | ≤ the stage's budget (*placeholder*) |
| every color the models use is a `Palette` color (ruling 36) | required |

The stance checks are written against the rows of §4.1; they are re-run when R-VD28 adds the `Unknown` and `Mercenary` rows.

---

## 9. Data and tooling

### 9.1 Built from the repository — RATIFIED (the author, 2026-12-01)

The author's lab stays outside the repository. Every implementation step
works from this spec and the engine, and creates what it needs:

| what | where it goes | source |
|---|---|---|
| material, livery, light, hardware and effect colors | `Palette` entries (`viewer/src/palette.rs`, ruling 36) | the hex values in §3.1, §4.1 and §5.6 |
| colors this spec names without a value: hardware frame, steel and dark grays, rim (Buffy Citrine) and cut (Dark Slate Purple) | `Palette` entries, marked *placeholder* | chosen by the implementer: the Wada colors from a published edition (References), the grays at OKLCH L 0.35 / 0.55 / 0.20, C ≤ 0.01 (*placeholders*) |
| finishes, effect strengths, scale, lights, greebles, livery blocks | `viewer/src/styling.rs`, a Rust module of constants; the dotted names in this spec (`ships.scale`, `materials.tier`, `lighting.twinkle` …) are its fields | §3–§7 |
| hull parts and Design part lists | `viewer/src/hulls.rs` (§5.5) | §5.1, §5.3–§5.4 |
| checks | `viewer/tests/design.rs` (§8) | §8 |
| livery search | `viewer/examples/livery_search.rs` (§4.2) | §4.1, §4.2 |
| the Lineup (all ten hulls and every named Design at zoom 1 size) | a page in `web/` beside `palette.html` | `hulls.rs` |

No scripts and no data file outside Rust: the viewer crate already holds the
color math, and a constant in Rust is reachable by the renderer, the tests
and the palette editor with no loader. Every tool runs inside `AGENTS.md`
§2's 60-second rule or stays out of CI.

### 9.2 What the replay must carry

Ruling 1: the visuals read the replay only. Replay version 1 (interface §3)
carries the hull code, the Design class, beams, tubes, `accel`, `burn`,
damage, flags and cargo. It does **not** carry:

| needed for | field | source in the engine |
|---|---|---|
| plating (§3.2) | the hull's build bill by material | `World::hull_minerals`, recorded when the bank paid for the hull |
| liveries (§4) | each seat's stance toward each other seat, per frame | `Relation` (`Enemy`/`Neutral`) today; politics §7.1's stance when T-11 lands |
| weapon material (§6.2) | a weapons bill | none yet |
| drive look (§7) | a drive technology | none yet; `f` when T-136 lands |
| missiles in flight (§12.2) | each round's position, per frame | `sim::missile`'s rounds |
| role animation (R-VD27) | per hull, per frame: what it is doing (surveying, mining, unloading, tracking or firing on a target, sighting a hull) and its cargo fill | the replay's cargo and flags carry part of it; the rest is an engine read to be listed in #402 |

A per-viewer livery is computed from the stance table in the viewer, so
nothing per-viewer enters the replay.

The presentation's event stream (presentation WP1; #435, #436, #437) carries
what §12 and §13 draw from events: `EncounterBegan` and `EncounterEnded` (fight
pings, the zoom 1 entry), `HullWrecked` and `HullWithdrew` (wrecks, the retreat
color), `CardPresented` and `CardFailed` (a card's highlight at its target),
`DoctrineInformed` (light fronts) and the `WinObject*` events.

---

## 10. Implementation order

The order puts the prototype the author asked for first: one fight drawn so a
player and an observer can see who is shooting whom and who is losing. Each
step is a GitHub issue (§11, last table).

1. **Design data** (§9.1): the colors into `Palette`, the finishes, lights
   and scale into `viewer/src/styling.rs`.
2. **Replay fields** for plating and stance (§9.2).
3. **`viewer/tests/design.rs`**: the color checks first (§8), which need only
   step 1.
4. **Low-poly hull meshes** for the ten hulls' `Unnamed` forms and the named
   Designs, from the hull files (§5.4, §5.5), with the geometry checks of §8.
5. **Zoom 1, the encounter view** (§12.2): flat-shaded meshes on WebGL2,
   size by class, flocks, beams, exhaust by `accel` and `burn`, wrecks per
   ruling 22. **This is the playable prototype.**
6. **Zoom 2, the hex view** (§12.3), replacing the juicy mode's dot clusters
   at that range.
7. **Zoom 0, the inspection view**: materials, effects, the livery display,
   decals.
8. **Zoom 3** once §12.4 is written.

---

## 11. Register

### 11.1 Open decisions

| code | decision | current value | what would settle it |
|---|---|---|---|
| ~~[R-VD1](https://github.com/dwindlehop-pixel/hyades-4x/issues/378)~~ | ~~Plating rule~~ — **resolved**: tier-dominant; `largest_share` removed (§3.2) | — | ratified by the author, 2026-12-01 |
| [R-VD4](https://github.com/dwindlehop-pixel/hyades-4x/issues/379) | Hostile set: Wada 147 or Wada 237 (§4.1) | 147 | the author's choice on the live view |
| [R-VD5](https://github.com/dwindlehop-pixel/hyades-4x/issues/380) | Hardware share and its rim and cut colors (Buffy Citrine, Dark Slate Purple), greeble shades and work-light shares, greeble coverage per hull, decals, the harmony method (§2, §4.4, §5.6) | as in §5.6 | the author's review on the zoom 0 Lineup |
| [R-VD6](https://github.com/dwindlehop-pixel/hyades-4x/issues/381) | A balance check: area-weighted OKLab mean per hull near neutral (Munsell) | not computed | computing it on `hulls.rs` (§9.1), then the author's judgment whether to make it a test |
| [R-VD7](https://github.com/dwindlehop-pixel/hyades-4x/issues/382) | All ten hulls under the type languages: parts, livery blocks, hardpoint layouts and module looks (§5.4–§6.1). The earlier ratification of the Limited and Medium hulls applied to profile bodies this replaces | §5.4, §6.1 | the author's review of the Lineup at zoom 0 and zoom 1 |
| [R-VD8](https://github.com/dwindlehop-pixel/hyades-4x/issues/383) | Panel relief, and plate sizes and shapes by tier (§5.6: basic standardized, super and apex much larger and variable, RATIFIED; the magnitudes are placeholders) | 0.15 `τ`; basic 6.4 m × 3.6 m; super from ~25 m; apex up to a whole face | the author's review at zooms 0 and 1 |
| [R-VD9](https://github.com/dwindlehop-pixel/hyades-4x/issues/384) | Apex storm values (§3.4) | §3.4 | the author's review at zoom 0 |
| [R-VD10](https://github.com/dwindlehop-pixel/hyades-4x/issues/385) | Which loadouts, weapon materials and drives a Design may choose per hull; drones and the four drive looks, neither in the engine (§6.1, §7) | beam and missile as built; drive looks proposed | a weapons Design that specifies a drone or a weapon bill, and T-136's drive write |
| [R-VD11](https://github.com/dwindlehop-pixel/hyades-4x/issues/386) | Material effect strengths at play distance (§3.3); the super names (T-142) | §3.3 | the author's review at zoom 0 |
| [R-VD13](https://github.com/dwindlehop-pixel/hyades-4x/issues/387) | Default weapon material | Magenta (Rosepeter) | the author's choice |
| [R-VD15](https://github.com/dwindlehop-pixel/hyades-4x/issues/388) | Engine solid for the MSV and ROU | spheroid (MSV), cylinder (ROU) | R-MC3a |
| [R-VD16](https://github.com/dwindlehop-pixel/hyades-4x/issues/389) | The three families' touch points (§5.3.1); that each family keeps one set at every size, after *EVE Online*'s factions, with the Contact vehicles and units as one family, is the author's (2026-12-03), the touch points' contents are proposed; every form one connected body, and a Contact wing's mass at its root only (the author, 2026-12-03). The surface rule is removed: roundness is a cue (§5.2) | §5.3.1 | the author's review of the Lineup |
| [R-VD17](https://github.com/dwindlehop-pixel/hyades-4x/issues/390) | Human scale | 56 m per hull unit | the author's choice |
| [R-VD18](https://github.com/dwindlehop-pixel/hyades-4x/issues/391) | The livery's color blocks per type (§4.3) | §4.3 | the author's review at zooms 0 and 1 |
| [R-VD19](https://github.com/dwindlehop-pixel/hyades-4x/issues/392) | The GSV iris: blades, opening, interior | not specified in the draft | the author's text |
| ~~[R-VD20](https://github.com/dwindlehop-pixel/hyades-4x/issues/393)~~ | ~~Variant K (composites and alloys)~~ — **resolved**: removed from the spec | — | ratified by the author, 2026-12-01 |
| [R-VD21](https://github.com/dwindlehop-pixel/hyades-4x/issues/394) | Zoom levels: bounds, class steps, flock ladder, light shapes, strength bar, knot form (§12) | §12 | the author's play of the zoom 1 prototype on the demo games |
| [R-VD22](https://github.com/dwindlehop-pixel/hyades-4x/issues/395) | Owner identity at zooms 1–3 under ruling 27 and presentation WP4 (a color paired with a shape); how zoom 3 marks a contested flow; §12.4 | seat color on counts and cluster rings, with the seat mark (§4.4's division and charge) beside the count (recommended) | the author's ruling, R-PS6's text size for the mark, and the text of §12.4 |
| ~~[R-VD23](https://github.com/dwindlehop-pixel/hyades-4x/issues/396)~~ | ~~Which stances the liveries show, and in which group (§4.1)~~ — **resolved**: the ratified stance enum in three groups (§4.1) | — | ratified by the author, 2026-12-01 |
| [R-VD28](https://github.com/dwindlehop-pixel/hyades-4x/issues/411) | The neutral permutations for `Unknown` and `Mercenary`, and which draft permutation each allied and hostile stance takes (§4.1) | draft row order, placeholder | two permutations of the neutral set with no slot in common that pass §8's ΔE check, then the author's review |
| [R-VD24](https://github.com/dwindlehop-pixel/hyades-4x/issues/397) | One set of material colors for both modes (§3.1, ruling 36) | two proposals | the author's choice on the palette editor (`web/palette.html`) |
| [R-VD25](https://github.com/dwindlehop-pixel/hyades-4x/issues/398) | A hardpoint as a drawn group of mounts (§6.1) | mounts divided evenly | the author's review at zoom 1 |
| [R-VD26](https://github.com/dwindlehop-pixel/hyades-4x/issues/399) | A Design as a composition (character, massing, gesture, contrast) inside its family's touch points and its hull's roundness tier, with distinct mounts and hardware (principle 8, the author, 2026-12-01); the progression budget by stage (principle 9); the rules for adding a named Design (§5.3.2); the Designs of §5.4 | §5.3, §5.3.2, §5.4 | the author's review of the Lineup at zoom 1 |
| [R-VD29](https://github.com/dwindlehop-pixel/hyades-4x/issues/412) | The Design names: the naming convention (§5.3.3) and the proposed names (§5.4), which rename the engine's `Class` variants | engine's landform names (R-O42b) | the author's choice |
| [R-VD30](https://github.com/dwindlehop-pixel/hyades-4x/issues/461) | Liveries under the presentation rules: a spectator's viewing empire before it chooses one, and the shape each stance group pairs with its colors (§4.1) | `Neutral` livery for all until chosen; circle, square, triangle frames (recommended) | the author's ruling |
| [R-VD31](https://github.com/dwindlehop-pixel/hyades-4x/issues/462) | The look of the presentation's marks at each zoom level: tree icons and colors, a card's highlight at its target, light fronts, pings, win-objects (§13) | not specified | the author's review on the zoom 1 prototype; R-PS6 for text size, R-PS2 for the highlight's length |
| [R-VD27](https://github.com/dwindlehop-pixel/hyades-4x/issues/400) | How a hull's role is conveyed by animation (§1.1). A per-Design live signature as a required mark was proposed and rejected by the author (2026-12-01) | not specified | the author's review at zoom 1, once the replay carries each hull's activity (§9.2) |

Codes R-VD2, R-VD3, R-VD12 and R-VD14 do not appear in the draft; they are not
reused.

### 11.2 Implementation issues

| step (§10) | issue |
|---|---|
| 1. Design data, written fresh from this spec | [#401](https://github.com/dwindlehop-pixel/hyades-4x/issues/401) |
| 2. Replay fields for plating and stance | [#402](https://github.com/dwindlehop-pixel/hyades-4x/issues/402) |
| 3. `viewer/tests/design.rs` | [#403](https://github.com/dwindlehop-pixel/hyades-4x/issues/403) |
| 4. Low-poly hull meshes | [#404](https://github.com/dwindlehop-pixel/hyades-4x/issues/404) |
| 5. Zoom 1, the encounter view (the prototype) | [#405](https://github.com/dwindlehop-pixel/hyades-4x/issues/405) |
| 6. Zoom 2, the hex view | [#406](https://github.com/dwindlehop-pixel/hyades-4x/issues/406) |
| 7. Zoom 0, the inspection view | [#407](https://github.com/dwindlehop-pixel/hyades-4x/issues/407) |
| 8. Zoom 3, the whole map | [#408](https://github.com/dwindlehop-pixel/hyades-4x/issues/408) |

---

## 12. Zoom levels — OPEN (R-VD21, R-VD22)

The models in §2–§7 are what a player sees close up: zoom 0, the inspection
view. Three further levels abstract them. Each level draws its marks from
cues the closer level already showed, so a player who knows the close-up can
read the far view and anticipate what the close-up holds — *yomi* (Japanese
for "reading"; in fighting games, predicting an opponent's next move from
what is visible). The draft's prototype, outside the repository, ran on
two engine replays: *beams*, a Tor stack closing on a parked Cairn stack
(years 0–0.3; the repository's `beams` demo, `src/demos.rs`), and *twelve*,
twelve seats at years 480–500 (no repository demo yet; §10 step 5 adds one). Every magnitude here is a
*placeholder*.

These levels are the juicy mode's levels of detail (ruling 4). They replace
interface §7.1's Galaxy, Sector and System light scaling for the juicy mode
only; the tactical mode keeps its levels.

### 12.1 The levels are separate

The map is at one level at a time and jumps between them; two levels are
never drawn together. Zooming within a level changes its scale; zooming past
a level's bound jumps to the next.

| level | shows | scale (px per ly) | on entry |
|---|---|---|---|
| zoom 0 · inspection | one hull, close | — | selecting a hull at zoom 1 |
| zoom 1 · encounter | one fight, both sides | 1,500 – 150,000 | from zoom 2 at the pointer, or by selecting a fight ping (presentation WP6): the nearest pair of armed clusters of different owners within 0.05 ly, framed once so both fit with 120 px around each. With the follow option on (off by default, presentation S10), the view follows the fight and zooms out when the sides would not fit; otherwise it stays where the viewer left it |
| zoom 2 · hexes | one or two hexes, every hull a light | 0.9 – 250 | from zoom 3: two hexes (121.2 ly across flats each, galaxy §1) span the screen's shorter side; from zoom 1: 40 px/ly |
| zoom 3 · the whole map | the whole map | fixed: the map fits the screen | — |

At engagement range (7.90 × 10⁻³ ly at the arena's accuracy, warfare §8.19.1)
a phone 412 px wide shows both sides at about 7,500 px/ly. The hulls of a
stack can share one position in the engine (their spread in *beams* is under
10⁻¹⁴ ly, the draft's estimate), so zoom 1 and zoom 2 place a stack's members around
its position, as interface §7.1's clusters already do; ruling 16 binds the
tactical mode only.

**Rulings that bind every level:** ruling 17 (a magnitude is the engine's
Band reading); ruling 18 (armed hulls stay prominent); rulings 29 and 30
(counts are exact, count hulls on their role, and never overlap); ruling 25
(a hex's work-years); ruling 27 (a stack's owner reads under attack); ruling
22 (wrecks).

**Owner identity** (R-VD22). The livery says the viewing empire's stance
toward the owner; two seats with one stance look the same. Ruling 27 needs the
owner, and presentation WP4 pairs every color with a shape.
*Recommendation:* at zooms 1 and 2 a cluster's count label and its ring are in
the owner's seat color (interface §6.2's seats, which ruling 19 keeps clear of
the materials), with the owner's seat mark (§4.4's division and charge) beside
the count, framed by its stance group's shape (R-VD30); the models and lights
keep the livery and material. The mark's size waits on R-PS6's minimum text
height (OPEN).

### 12.2 Zoom 1 · encounter — the prototype

**Playback.** At the default 2.5 yr/s a 0.1-year fight is about 2 frames at
60 frames a second (presentation WP5, estimate); at the slowest playback, 0.03
yr/s, it is 3.3 s. Zoom 1 is therefore read at slow playback: a fight ping
offers it from the encounter's start (WP6), and everything below that shows
state is drawn from simulation time (§1.3).

- **Models** are the hull's parts at low poly (§5.4): 196–1,452 triangles
  (the draft's estimate), every face one flat color: plating in the hull's material,
  livery blocks in the viewing empire's stance colors, hardware gray, weapons in the
  weapon material; the drive's exhaust at the stern (§7).
- **Size by class, not to scale**: a Limited hull is 12 px long, a Medium
  1.6 × and a General 2.56 × that. The engine's General : Limited ratio of
  equal-volume radius is 6.7–6.8 (§5.1); drawing to scale would leave a
  Limited hull at under 5 px beside a General one at 31.
- **Type by character** (§5.3.1): SV rounded masses clustered round a large
  one, CV a low wide shape with a broken skyline, CU a tower, OU a body with
  a clear front and a menacing profile; each family by its touch points (§5.3.1).
  **Design by its silhouette and its mounts** (§5.4). Two optional cues, toggled in the view's menu: *lights* (SV a steady
  row of windows, CV a pair blinking in turn, CU a beacon circling the hull,
  OU a double strobe at the nose, in the family's light color) and *badges*
  (each group's zoom 2 shape beside its count). The **Lineup** shows all ten
  hulls and every named Design at true zoom 1 size.
- **Count by flock depth**: a group of one hull code is drawn by its count on
  a base-4 ladder: 1–3 hulls each drawn; 4–15 one flock of 4; 16–63 three
  flocks of 4; 64 or more nine flocks (36 models); a label gives the exact
  count (ruling 29). Each level of the nesting moves on its own scale and
  period, larger and slower further out. Classes are placed largest first,
  outward. The ladder counts models, not a game magnitude, so ruling 17 does
  not apply to it.
- **Combat**: beams flicker between armed clusters of different owners within
  engagement range; a missile salvo is drawn as a light per round in flight
  once the replay carries rounds in flight (it does not: version 1 records
  hulls only, §9.2); a hit is a ring
  in the hit color (interface §7.1); damage dims a model's running lights in
  proportion to the replay's `damage`.
- **Wrecks**: a wrecked hull's lights go out and its model fades to a
  pinpoint over 250 ms of wall time (ruling 22); the pinpoint follows the
  wreck's coasting course.

### 12.3 Zoom 2 · hexes

- **Every hull a light**, a cluster (one owner's hulls within 22 px) a
  sunflower of lights, armed hulls innermost and bright, unarmed dim, largest
  classes inward; past 64 lights a cluster brightens instead (interface §7.1).
- **Light size** by class (1.25 px × class step^0.75); **shape** by type: SV a
  round glow, CV a square, CU a light in a ring (a dish), OU a four-point
  star (the Systems and Offensive light colors are 0.107 apart in OKLab, as
  reported in the draft, too close to tell apart at this size, so shape carries the type);
  **color** by plating material, so tier reads as hue family (basic C/M/Y,
  super R/G/B, apex Platinum). Presentation WP4 pairs every color with a
  shape, so tier also needs a shape at this size (**OPEN, R-VD21**). Until the replay carries the bill (§9.2), the
  draft's placeholder: a seat's General hulls take its archetype's super, its
  GCU and GOU Platinum, the rest the basic of that super.
- **Strength**: under each cluster its exact hull count and a bar whose
  length is the engine's cost-ladder Band reading of its armed hulls' summed
  dry mass (ruling 17); labels that would overlap are left out, the strongest
  placed first.
- **Crewed hulls twinkle** (the windows' twinkle, sped up to a 6 s period);
  the uncrewed GOU burns steady.
- **Worlds**: a disc sized by population, an owner ring with the owner's seat
  mark, mineral arcs past 4 px/ly in a fixed order clockwise from the top
  (cyan, magenta, yellow), so an arc's position pairs with its color; freight
  routes in the owner's color.

### 12.4 Zoom 3 · the whole map — MISSING (R-VD22)

The draft refers to zoom 3's **knots** (a knot's core shape by type, its size
by flock depth, knots counting armed hulls only) and to how a contested flow
on a hex edge is marked, but has no §12.4. It waits on the author's text.

### 12.5 Cues carried from level to level

| close level shows | next level shows it as |
|---|---|
| zoom 0 livery blocks | zoom 1 the same blocks, flat; zoom 2 and 3 the owner's seat color on labels and rings (R-VD22) |
| zoom 0 type language | zoom 1 the same parts at low poly; zoom 2 the type's light shape; zoom 3 the knot's core shape |
| zoom 0 Design masses | zoom 1 the same masses at low poly; not carried further |
| zoom 0 window lights in the family's color, 300 s twinkle | zoom 1 twinkling lights; zoom 2 twinkle |
| zoom 0 plating material | zoom 1 the same color; zoom 2 the light's color |
| zoom 0 weapons | zoom 1 weapon boxes; zoom 2 armed lights bright and inward; zoom 3 knots count armed hulls only |
| zoom 1 flock depth | zoom 2 sunflower size and count; zoom 3 knot size |
| zoom 2 freight lights on a route | zoom 3 flows on hex edges |

---

## 13. The presentation's marks — OPEN (R-VD31)

Presentation WP4's layers and WP6's pings put marks on the board that the
zoom levels must carry. Which marks appear, and when, is the presentation
spec's (RATIFIED there); how each looks at each level is open here. Every one
is drawn only once its event is presented (S1), in `Palette` colors (ruling 36)
clear of the material colors (ruling 19's limit), and with a shape beside its
color (WP4).

| mark | presentation source | what this spec must give it | status |
|---|---|---|---|
| tree icon and color, six of each | WP4 layer 1 | six icons that read at the smallest label size, six colors clear of the materials and the seat colors | OPEN (R-VD31) |
| a card's highlight at its target | WP5, WP4 layer 1 | a mark at a world, hex or empire that reads at zooms 1–3 for the highlight's length | OPEN (R-VD31); the length is R-PS2 (OPEN) |
| light front and arrival times | WP4 layer 2, Q4 | an expanding front from the event's place, at each zoom level | OPEN (R-VD31) |
| activity ping, on the board and at the screen edge | WP6 | a mark per kind, grouped by location with a count; a fight ping held until the round ends | OPEN (R-VD31) |
| win-object under construction | S2, WP4 | visible at every zoom level until completed or destroyed | OPEN (R-VD31); win-objects are not in the engine yet (#437) |
| standing and what happens next | S2, WP2 | screen furniture beside the board, not a board mark; this spec gives only its colors | OPEN (R-VD31); the score is R-PS7, R-PS14, R-PS17 (OPEN) |
| audience markers | WP6 | a fixed set of marks, off by default | OPEN (R-VD31); transport is R-PS20 (OPEN) |

---

## References

- Hyades repository at `2520a1b`: `docs/Hyades_mineral_cost_curve.md` §2.1–§2.3;
  `src/sim.rs` (`HullType::geometry`, `hull_radius`, `Class`,
  `design_loadout`); `src/combat.rs` (`Loadout`); `src/autopilot.rs`
  (`Relation`); `docs/Hyades_interface.md` §1, §3, §6.2, §7.1;
  `docs/Hyades_politics_trade_and_intelligence.md` §7.1;
  `docs/Hyades_warfare_tree.md` §8.17, §8.19; `docs/Hyades_technology_tree.md`
  §8; `docs/Hyades_galaxy_and_autopilot.md` §1, §4.1;
  `docs/Hulls_classes_the_qualitative_counter-graph.md` (the GSV-is-a-sphere
  ruling and the Culture fiction); `examples/record_replay.rs` (§12).
- Wada Sanzō, *A Dictionary of Color Combinations* (1933–34), Seigensha
  reprint; color data supplied by the author.
- A. H. Munsell, *A Grammar of Color* (1921), "Balance of Color":
  [Munsell Color](https://munsell.com/color-blog/grammar-of-color-munsell-intro-balance-color/).
- Björn Ottosson, [*A perceptual color space for image processing*](https://bottosson.github.io/posts/oklab/) (2020): OKLab, OKLCH.
- G. M. Machado, M. M. Oliveira, L. A. F. Fernandes, [*A Physiologically-based Model for Simulation of Color Vision Deficiency*](https://www.inf.ufrgs.br/~oliveira/pubs_files/CVD_Simulation/CVD_Simulation.html), IEEE TVCG 15(6), 2009.
- B. Walter, S. R. Marschner, H. Li, K. E. Torrance, [*Microfacet Models for Refraction through Rough Surfaces*](https://www.cs.cornell.edu/~srm/publications/EGSR07-btdf.html), EGSR 2007: GGX.
- Blizzard Entertainment, [*Patch 2.1 Preview*](https://news.blizzard.com/en-us/article/12077572/2-1): StarCraft II club icon and decal limits.
- Inigo Quilez, [*Domain warping*](https://iquilezles.org/articles/warp/): the storm's noise.
- CCP Games, [*Iconic Ships Reimagined — The Minmatar Rupture*](https://www.eveonline.com/news/view/iconic-ships-reimagined-the-minmatar-rupture) (2017): silhouette from several views, base hull and bolted-on variants, the polygon cost of concealed detail, and a faction's touch points kept at every size (§5.3, §5.3.1).
- CCP Games, [*The Dominix, Work In Progress And A New Art Director*](https://www.eveonline.com/news/view/the-dominix-work-in-progress-and-a-new-art-director) (2015): keeping a ship's silhouette across a redesign (§5.3).
- GameSpot, [*Stars! Supernova Genesis Preview*](https://www.gamespot.com/articles/stars-supernova-genesis-preview/1100-2614169/) and [*Stars! Supernova — First Impression*](https://www.gamespot.com/articles/stars-supernova-first-impression/1100-2579780/): hull types and component counts, weapons not distinct by race (§5.3).
