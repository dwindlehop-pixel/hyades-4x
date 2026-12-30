# §D. Mechanisms — the replay viewer

*Part of the experiments record. Nothing here is normative. Table of contents: [`../README.md`](../README.md); how the record is organized: [`../AGENTS.md`](../AGENTS.md).*

---

## D.58 The replay viewer: frames, sizes, the palette's ink, and the GPU against the CPU

*Supports `docs/Hyades_interface.md` and T-149. Bed: the three replays
`examples/record_replay` writes — `expansion` (3 seats, seed 7, 300 planets
requested, 400 yr), `beams` (2 seats, seed 32, a 20-hull Tor
stack closing on a 20-hull Cairn stack), `sentries` (3 seats, seed 42, missile
sentries against a Tor raider). Timings are single-container readings, not
benchmarks: each is a median of 5 frames per run, on a shared container, and
carries no error bar.*

### D.58.1 Frames fell on event times, and repeated once a run's events stopped

The first recorder stepped the run until its clock reached a frame's year and
snapshotted at the clock — the time of the **first event at or after** that
year. Two defects followed. Frame times drifted onto event times (the `beams`
replay's frames 1–5 read 0.023, 0.082, 0.082, 0.082, 0.1 yr against 0.02 …
0.1), and once the run's queue held no event before the horizon, every
remaining frame repeated the last event's time: `beams` ended at **1.644 yr**
and `sentries` at **0.257 yr**, against a 3-year horizon, with the last
frames identical. Replaced by `Simulation::snapshot_at(t)` after applying every
event at or before `t`; both replays now end at 3.000 yr and every frame falls
on `k · 0.02`. `a_replay_carries_every_hull_and_world_of_every_frame` asserts
the frame time exactly.

### D.58.2 Replay sizes and load times

| replay | frames | size | load in the wasm module |
|---|---|---|---|
| `expansion`, 400 yr, a frame every 5 yr | 81 | 8,863 kB (2.1 MB gzip) | 237–276 ms |
| `beams`, 3 yr, every 0.02 yr | 151 | 674 kB | 14–17 ms |
| `sentries`, 3 yr, every 0.02 yr | 151 | 561 kB | 11–15 ms |

The first `expansion` replay, on a larger and longer scenario, was 37.6 MB;
writing each hull's static fields once in a table after the frames, leaving out
hulls recycled for their minerals, and shortening the scenario brought it to
the row above. The count of worlds is what galaxy generation produces, which
exceeds `planet_count` (150 requested gives 159 on the contract test's bed).

### D.58.3 The tone map's ink against the seat colors

Seat 1's color (Red archetype, `hy_red` through the tone map) on the ground,
WCAG 2 contrast, by the `ink` parameter: **2.91 at 0.07, 2.98 at 0.04**, and at
or above 3.0 at 0.02 and at 0.0. The other seventeen tested seats pass at all
four. So 0.02 is the highest of the four values tried at which every seat
reaches 3:1; values between 0.02 and 0.04 were not tried.

### D.58.4 What a frame costs, and the GPU against the CPU

Rendered by the wasm module under Node at 960 × 600 screen pixels
(`web/test/smoke.mjs`):

| | tactical | juicy, first CPU version (one run) | juicy, after the two optimizations below (range over five runs) |
|---|---|---|---|
| `expansion` at 400 yr | 2.4–6.0 ms | 85.2 ms | 27.1–38.9 ms |
| `beams` | 0.1–0.4 ms | 66.2 ms | 15.7–19.6 ms |
| `sentries` | 0.1–0.3 ms | 61.3 ms | 16.1–17.4 ms |

The CPU juicy renderer's passes, native release, 960 × 600, 50 repetitions each
(`viewer/examples/juicy_phases`): before — upsample 8.61 ms, resolve 5.95 ms,
blur 1.50, downsample 1.03; after precomputing the bilinear weights per row and
column and tabulating the tone curve indexed by the light's float bits —
upsample 1.91–2.53 ms, resolve 2.03 ms. These are one run each on a shared
container; the blur's two readings (1.47 and 1.89 ms) with no change to it
bound the run-to-run spread at about ±0.4 ms.

**GPU against CPU** (`web/test/browser.mjs`, headless Chromium with SwiftShader,
the `sentries` replay at 30% of its span, 690 lights, the canvas's size in a
1280 × 800 window): per-pixel maximum channel difference **mean 0.17 codes, 99th
percentile 2, maximum 6**, over one frame, two runs with identical results.
SwiftShader is a software rasterizer; the difference on a hardware GPU has not
been measured. The test's tolerance (mean < 1, 99th percentile ≤ 4, maximum
≤ 24) leaves room for a hardware GPU's half-float rounding.

The GPU's frame time has not been measured: SwiftShader's would describe the
CPU it runs on, and no hardware GPU is available to the test.

### D.58.5 The first deployment on a phone, and the overlay that took every tap (T-151)

**The theater's size.** The deployed site under Playwright's Pixel 7 emulation
(412 × 839 CSS pixels): the canvas was **623 × 148 CSS pixels**, wider than the
screen, with sideways scroll. The header, the side panel and the log were laid
out below and beside it as on a wide screen. After the client restructure
(§8 of `Hyades_interface.md`), the same emulation gives **412 × 700** (83% of the
height) with no sideways scroll, and opening the panel or the log does not
change it (`web/test/browser.mjs` asserts ≥ 60% and no scroll).

**Selection.** Picking through the module (`hv_pick` at a drawn hull's position)
selected the hull; a mouse click at the same point selected nothing, and a
`pointerup` listener on the canvas never fired. `#message`, the full-stage
overlay that carries loading and error text, had its own `display: grid`, which
overrides the `hidden` attribute's `display: none`; so a hidden message still
covered the canvas and received every pointer event. The deployed `style.css`
carried the same rule. A `[hidden] { display: none !important; }` rule fixed
it; the browser test now clicks and taps a hull the module reports drawn
(`hv_text(10)`). Inference: this overlay is why the author could not select
anything on a phone. Confidence: high for the overlay, since the same rule and
the same page structure were deployed; it would be lower if a tap on the
deployed site had ever selected anything.

**Juicy legibility.** The test `a_hull_outshines_any_world_but_a_homeworld`
renders the viewer's three-seat test replay at 320 × 200 and compares the
dimmest lone hull against the brightest lone non-home world, as the sum of the
8-bit channels at their pixels. Under the first lights (world core 1.5, halo
0.35, bloom weight 0.6): **hull 341, world 562** — a world outshone every hull.
Under the dimmed lights (world core 0.3, an unowned world at half that, halo
0.03, territory 0.12 at a homeworld and 0.025 at a colony, bloom weight 0.35):
**hull 341, world 278**. One frame of one replay; a bound on nothing beyond it.

**The 503.** Not reproduced. The session's container cannot reach the deployed
site (its proxy refuses the connection), and the local server the browser test
runs never answers 503. The page builds no URL that differs between modes, so a
503 in juicy mode came from the server. Inference: it was GitHub Pages
answering while a deployment replaced the site; confidence low, and a 503
reproduced outside a deployment window would refute it. The client now fetches
the module, the index and a replay up to four times on a 5xx or a dropped
connection, 0.5, 1 and 2 s apart, and shows the status with a "Try again"
button if all fail; the browser test serves one 503 and checks the second
request loads.

### D.58.6 The fan, retired; quiet traffic and the armed exception (T-152)

**Superseded design — the fan** (T-151, `Hyades_interface.md` §6.4 before
T-152). Unalike stacks in one place were drawn side by side to the right of the
place, 22 tactical pixels apart, each joined back to the place by a one-pixel
leader line in the grid color, at most four, the rest merged into a marker.
What it was wrong about: a glyph was drawn where its hull was not, and the
leader lines — one per offset glyph, redrawn every frame as stacks formed and
split — read to the author as "weird distracting glitches with the little
lines". Replaced by drawing every glyph at its own position and ordering the
overlap (`tactical::display_order`).

**The literal quiet rule hid a fight.** Taken as written, "unladen Systems and
Contact vehicles are unobtrusive" made every unladen Contact hull one dim
pixel. The `beams` replay's two fleets are LCV pickets with one beam mount each
(20 Cairn, 20 Tor), never laden. At the replay's end, tactical mode drew 16
stacks and **one** pixel that was not the ground, out of 144,000; the module
smoke test failed on it ("1 colors"). Exempting armed hulls draws the surviving
fleet as one glyph with a count of 18 at the replay's midpoint, and the smoke
test passes on all three replays. The author then ruled that armed hulls stay
prominent (`Hyades_interface.md` ruling 18).

**Holdings in the recorded replays.** In `expansion` (60 yr, three seats, 150
worlds requested) the only holdings are the three homeworlds' banks: Band 2.00
of each basic at year 0, read on the cost ladder, and Band 0.00 of each from
year 30, because a homeworld spends its bank as fast as it fills. No outpost
holding appears inside 60 years. The engine–viewer contract test's bed (three
seats, 150 worlds, 80 yr, seed 7) does record holdings at worlds their holder
does not own, and asserts at least one.

**What the new fields cost in size.** The three replays `web/build.sh --quick`
records, before and after cargo by material and holdings were written: `beams`
274,915 → 322,279 bytes (+17%), `expansion` 234,967 → 282,410 (+20%),
`sentries` 221,107 → 261,268 (+18%). One build each; the recording is
deterministic, so these are exact for this commit.

### D.58.7 Steps in a fight, the `beams` setup, and the seat hues (T-154)

**The steps were the replay's precision.** Positions were written to two
decimals of a light year. The `beams` fight spans 0.03 ly — the Tor stack
starts 0.03 ly from the Cairns and fire opens at about 0.009 ly — so every hull
moved in 0.01-ly jumps whatever the sim did, and the viewer's straight-line
interpolation between equal positions read as stops. Velocities, written to
four decimals, were smooth all along: a withdrawing Cairn's recorded `vx`
falls −0.018, −0.036, −0.055 … ly/yr per 0.02-yr frame, a constant 0.94
ly/yr². Positions are now written to four decimals, and the viewer
interpolates on the cubic Hermite curve through both frames' positions and
velocities. Sampled every 0.005 yr through the viewer on the re-recorded
replay, that Cairn's finite-difference speed tracks its interpolated velocity
within 0.003 ly/yr from 0.12 to 0.48 yr (−0.016 against −0.018 at the start,
−0.335 against −0.335 at the end). One hull, one replay.

**What each stack in `beams` is doing.** The replay recorder seeds both fleets
in open space in the picket role (`examples/record_replay.rs`): 20 Cairns
parked 0.5 ly from seat 0's homeworld, and 20 Tors 0.03 ly beyond them moving
toward them at 0.3 ly/yr. A seeded station-role fleet takes its position and
velocity — "parked at rest, or shedding the velocity from there" — so the Tors
brake at 0.94 ly/yr² with no destination; their stopping distance, 0.048 ly,
carries them through the Cairns. Neither stack has a post (`dest` −1 in every
frame), a target or an objective. With no diplomacy (T-11) each seat regards
the other as neutral, and the default Doctrine fires on neutrals only in the
picket role, so both open fire when in reach. A hull returning fire on a
neutral breaks off only if it believes it can outrun the shooter, and a hull
past its structure heads home (`Standing::under_fire`, warfare §8.19): all 20
Tors turned for home past their structure at t ≈ 0.094–0.108 and were wrecked;
two Cairns, at 1.21 and 1.16 of structure, withdrew; the other 18 (damage 0.95,
0.21, 0.03 and fifteen untouched) received no further event and stayed parked
for the rest of the run. *Superseded for the replay by §D.58.8: the Tors'
starting speed is now one they can shed in the gap.*

**Seat hues.** On the proposed palette the materials sit at OKLCH hues magenta
8°, red 30°, rounds 39°, yellow 83°, green 118°, cyan 200°, blue 240°, and the
old seat 0–2 colors were the blue, red and green materials themselves. A fifth
seat hue at 145° came within 0.063 of green at L 0.6; a fourth at 270° within
0.072 of blue at L 0.65. Swept over 265°–290°, the worst seat-to-material
distance rose 0.065 → 0.090 and the worst seat-to-seat distance fell 0.040 →
0.023; 280° keeps both bounds (0.086, 0.040). Lightness stays at or below 0.78,
because a pale violet at 0.84 came within 0.069 of platinum.

### D.58.8 The `beams` Tors close at a speed they can shed (T-156)

At the author's report that the Tors' starting speed was too large for them to
match velocity with the Cairns: at 0.3 ly/yr and a proper braking acceleration
of 0.94 ly/yr², a Tor needs 0.048 ly to stop and starts 0.03 ly out, so no
course it could fly ends at rest beside the Cairns. The recorder now reads the
Tors' braking acceleration off the hull at `t = 0` (0.9399 ly/yr²) and sets
their speed to the one that braking sheds in exactly the gap,
`v = √(γ² − 1)/γ` with `γ = 1 + a·L`: **0.2326 ly/yr**. The determinism
suite's arm keeps 0.3 ly/yr, because it pins the braking-through mechanism.

Re-recorded, seed 32, 3 yr, frames every 0.02 yr (one run):

| | before (0.3 ly/yr) | after (0.2326 ly/yr) |
|---|---|---|
| Tors at rest beside the Cairns possible | no — 0.018 ly overshoot | yes — rest at the Cairns' place |
| fire opens | the stacks overlapping | t ≈ 0.13 yr, the Tors 0.006 ly out, closing at 0.11 ly/yr |
| Tors wrecked | 20, past structure at t ≈ 0.094–0.108 | 20, all by t 0.18 |
| Cairns past structure, withdrawn home | 2 | 9 (worst 1.48 of structure) |
| Cairns standing at the site at the end | 18 | 11 |

The Tors still brake on the course they started on and close into the Cairns'
reach while still moving, because a picket with no post has no decision that
holds it off at range; under fire it holds that course (warfare §8.19).

---

## D.59 Hexes, the clipped galaxy, a pan that moved glyphs, and counts over counts (T-159 – T-163, T-171)

**The works trend, superseded (T-159 → T-162).** The first juicy hex line
showed a hex's works against four frames earlier, as a share of the earlier
sum over a doubling: whiter and up to 3× brighter rising, 0.3× falling. In
the 400-yr `expansion` replay works were flat to ~120 yr (9.12 kt in every
frame, 1,045.73 kt at 400 yr), so the quick 60-yr replay drew every hex flat,
and at 380 yr two hexes read bright. The author ruled that the brightness
shows each seat's work-years, not deltas (interface ruling 25).

**The clipped galaxy (T-161).** Worlds kept inside the prescribed hexes, of
those the unclipped field generates, at seeds 1 and 7:

| seats | hexes | kept |
|---|---|---|
| 2 | 10 | 6,236 and 6,242 of 6,729 (92.7%, 92.8%) |
| 3 | 12 | 6,396 and 6,398 of 6,731 (95.0%, 95.1%) |
| 6 | 19 | 9,626 and 9,620 of 10,059 (95.7%, 95.6%) |
| 12 | 37 | 13,765 and 13,773 of 14,056 (97.9%, 98.0%) |
| 18 | 61 | 18,502 and 18,507 of 18,718 (98.8%, 98.9%) |

The first rule kept only the homeworld hexes and their neighbors, which at 12
and 18 seats left the hexes inside the homeworld ring empty: 72.4% and 33.7%
kept on seed 1. The author confirmed no empty center, and the enclosed hexes
were added.

Clip on against off, the standard bed (3 seats, 800 yr, seeds 1, 7, 42,
31337, paired; a scratch harness sampling every 5 yr):

| | per seed | mean ± SE |
|---|---|---|
| colonies at 800 yr | +0.10, −0.23, +0.06, +0.06% | −0.00% ± 0.08 |
| colony-years | +0.09, −0.05, +0.07, −0.05% | +0.02% ± 0.04 |
| work-years | +1.29, +1.33, +0.24, +0.28% | +0.78% ± 0.30 |

Colonies and colony-years are flat. Work-years reads 2.6 SE on four seeds,
4/4 positive; no replication set was run, so it is not established as an
effect. Run cost: 71–95 s per run either way.

Test targets, the old binary (`main` at 7fadb4a) beside the new on one
container, two interleaved rounds: determinism 37.7 and 38.4 s against 37.4
and 36.5 s; smoke 10.4 and 10.8 s against 10.3 and 10.3 s. A reading of 28.4 s
for determinism earlier in the session was on the previous container.

**A pan that moved glyphs (T-160).** Two lattices fixed to the screen. Stacks
were screen cells, so a pan moved hulls between stacks; the regression test
(hulls a third of a cell apart, the camera moved by tenths of a cell) failed
at one tenth. Glyph pixels were each glyph's screen position rounded, so two
stacks less than a pixel apart shared a pixel or not as the view moved — the
author's "the pointy part of the glyph gets separated or smushed together" in
`beams`; with the stack lattice fixed and per-glyph rounding restored, the
same test failed at four tenths of a cell.

**Juicy `beams` (T-163).** Twenty hulls at one point were twenty lights summed
at one spot, which the tone curve saturated, so a loss changed little, and a
hit was a flash of intensity 6 over three hull radii in the hit color, which
covered the seat color. The first cluster pass separated seats only within one
stack square; the two stacks fell in neighboring squares and the Tor dots
drew inside the Cairn cluster. Grouping clusters by screen overlap separated
them: at t 0.152 yr the 20 Cairns and the remaining Tors draw apart, and at
0.180 yr the Tor cluster is gone.

**Counts over counts, and places that merged as the view zoomed in (T-171).**
A scratch probe (not landed) loaded each `--quick` replay, centered the view
on the mean of its hulls, and swept 41 instants × 31 scales from 200 px/ly up
by ×1.25 to 1.6e5 px/ly (and from 0.3 px/ly on `expansion`, to cover the
Galaxy and Sector levels). At each it counted pairs where a drawn count's box
overlapped another place's glyph or count, and the zoom-in steps where the
number of drawn places fell. Before the numbers below, two errors in the
probe were corrected: it gave a count to places that draw none (all wrecks,
or a quiet hull on top), and it took a digit as four pixels wide, not three.

| replay | square lattice: overlapping pairs / zoom-in drops | overlapping footprints: overlapping pairs / zoom-in drops |
|---|---|---|
| `beams` | 6,050 / 77 | 0 / 1 |
| `sentries` | 714 / 60 | 0 / 2 |
| `expansion`, from 200 px/ly | 0 / 5 | 0 / 1 |
| `expansion`, from 0.3 px/ly | 0 / 86 | 0 / 2 |

A first footprint gave a quiet hull its one pixel and left 21 drops on
`beams`: quiet traffic one pixel apart at a homeworld, whose pixels coincide
or not as the galaxy rounds at each scale. A footprint of the pixel and the
ring about it took that to 1. Inference: the drops that remain are the same
rounding at a footprint's edge, one pixel either way; confidence moderate,
and printing the places at those steps would test it. At 8,882 px/ly,
t 0.200 yr, the lattice drew the `beams` stacks' glyphs and counts over one
another; the footprints draw one place, 7 hulls on their role and 13 heading
home. The hit ring, radius half body + 4, covered a count's first column
there before and after the change; the counts now start two pixels later.

## D.62 Frame pacing, paths in place of routes, the `Band IV` jitter, and the palette in play (T-173 – T-178)

*Supports `docs/Hyades_interface.md` rulings 31–36, §4, §6.2, §6.5, §6.7 and
§7.1. Bed: the replays `examples/record_replay` writes at this commit. Every
timing is a single-container reading on a shared 4-core container with no
error bar; the A/B rows are two interleaved rounds of the same probe, and the
spread between rounds is the only variance estimate.*

### D.62.1 What a frame costs, and the pacing

**Per-frame module cost**, wasm in Node (a scratch probe: four seek points
in each replay, 60 ticks of 1/60 s each, the module's work for one frame —
`hv_render` in tactical, `hv_prepare_lights` for the GPU juicy path, the CPU
renderer for the fallback), `main` against this branch, round 1 / round 2,
median ms:

| replay | tactical, `main` | tactical, branch | juicy prep, `main` | juicy prep, branch | juicy CPU, `main` | juicy CPU, branch |
|---|---|---|---|---|---|---|
| `beams` | 0.40 / 0.43 | 0.37 / 0.43 | 0.17 / 0.24 | 0.18 / 0.19 | 30.5 / 30.2 | 29.1 / 30.1 |
| `sentries` | 0.37 / 0.39 | 0.47 / 0.32 | 0.13 / 0.13 | 0.11 / 0.11 | 29.3 / 30.3 | 29.7 / 29.8 |
| `expansion` | 6.29 / 5.35 | 3.70 / 4.15 | 6.65 / 6.67 | 3.51 / 4.45 | 44.2 / 43.5 | 41.7 / 46.2 |
| `palette` | 8.09 / 8.06 | 4.28 / 4.20 | 7.91 / 7.90 | 4.35 / 4.28 | 36.7 / 38.6 | 36.4 / 35.1 |

p95, `expansion` tactical: 9.53 / 10.18 on `main`, 6.13 / 6.35 on the branch;
`palette` tactical: 24.8 / 26.0 against 13.5 / 16.6. The branch draws routes
no longer and caches a seat's glyph fill per frame instead of mixing it per
hull. Inference: the busy replays' tactical and juicy-prep frames cost
0.5–0.7× what they did, and the CPU juicy fallback is unchanged at 29–46 ms,
which caps it near 22–34 fps on this container whatever the pacing; moderate
confidence, and a profile of the CPU renderer on a phone would change it.

**In the browser** (headless Chromium, SwiftShader software WebGL2, a scratch
probe pressing Space through the shell and reading its status line after
3 s; 60 fps target unless stated):

| replay | tactical fps | juicy fps | yr/s at the rate |
|---|---|---|---|
| `beams` (0.05 yr/s) | 49 | 18 | 0.050 / 0.049 |
| `expansion` (6.67 yr/s) | 45 | 3 | 7.18 / 4.22 |
| `palette` (1.67 yr/s) | 60 | 12 | 1.81 / 1.66 |
| `forge` (1.00 yr/s) | 51 | 6 | 1.000 / 0.950 |
| `expansion`, 30 fps target | 31 | 4 | 7.22 / 5.41 |
| `palette`, 30 fps target | 31 | 11 | 1.80 / 1.62 |

Two readings from it. **The excess yr/s in tactical is a fixed offset**: on
`expansion` it is +1.66 yr at 1.5 s and +1.67 yr at 6 s of play (7.78 and
6.94 yr/s), which is one 0.25 s step at 6.67 yr/s — the first frame after
pressing play counts the wall time a slow frame took. **The juicy shortfall
was the cap**: at 3–6 fps a frame lasts longer than the 0.25 s cap on `dt`,
so the clock lost the rest; the cap is now 1 s. SwiftShader runs the GPU
passes on the CPU, so the juicy fps here bound nothing about a device with a
GPU; the measurement that is missing is the same probe on one.

### D.62.2 Routes, superseded (T-152 → T-174)

Routes drew a line from every hull in flight to its destination world, in the
seat's color 90% of the way to the ground. On `expansion` hundreds of hulls are
in flight at once, and the lines covered the field; the author found the view
illegible (ruling 32). A route also said nothing about the drive: a hull
braking into a world and one coasting past it drew the same line. Paths
(interface §6.7) draw only large stacks, only five years ahead, and color the
drive.

### D.62.3 The `Band IV` jitter

The juicy hex line is a row of dots and, on a `Band IV` hex, a row of dashes.
Both were counted from **where the screen cut the edge**, not from the edge's
corner, so whenever the view moved — a pan, the camera following a selection,
a zoom — the cut point moved and every dot slid along the edge by up to one
spacing. That is the jitter. With the camera still, a scratch probe on
`expansion` at 30% of the replay moved no dot in 200 steps of 0.2 yr, and on
`forge` none in 200; the dots move only with the view.

The fix counts from the edge's corner and lights the dots whose positions fall
on screen. `a_hexs_dots_move_with_the_hex_when_the_view_pans` pans by
(0.37, 0), (11.3, −7.9) and (−23, 15.5) pixels at zoom 1 and asserts every dot
moves with the hex; it fails on the old code and passes on the new.

**No world in the 400-yr `expansion` replay reaches `Band IV` works at this
commit** (the most is a `Band III` reading), so the dashes the author saw came
from an earlier recording; `forge` starts six homeworlds at `Band IV`
population and works to show them.

### D.62.4 The palette in play

Sizes at this commit (`examples/record_replay`): `palette` 12.8 MB, 101
frames, 18 seats, 600 planets requested, 100 yr — 50 frames at 0.02 yr over
the first year, then every 2 yr; `forge` 0.47 MB, 61 frames, 6 seats, 60 yr.
A first `palette` at 40 yr with every frame 0.1 yr apart was 51.7 MB, which is
what the dense opening (interface §3) is for.

What each replay exercises (a scratch census over every row of every frame),
with the year each first appears:

| | `palette` | `forge` | `expansion` |
|---|---|---|---|
| seats with hulls | 18 | 6 | 3 |
| roles | Picket, Sentry, Scout 0; Reserve, Scrapped 0.1; Miner, Freighter 8; Colonizer 72 | Scout | Scout 0; Miner, Freighter 10; Colonizer 75; Reserve 120 |
| carried | Ordnance 0; the three basics 68; settlers 72 | — | the three basics 70; settlers 75 |
| held | the three basics | the basics; Strange Matter 5 | the basics; Red, Green, Strange Matter 400 |
| drive, braking, hot burn, hits, wrecks, heading home | all | drive, braking, hot | — |
| hex lines, established | yes | yes | yes |
| `Band IV` works | no | yes | no |

Nothing shipped shows the Blue super, or any super or the apex as cargo.

**Why `forge` is its own replay.** Starting `palette`'s homeworlds developed
was tried first, at 100 yr: works `Band IV` with population `Band IV`, `II .785`,
`III .5` and `III .9`. Every arm reached `Band IV` works, and none flew a
colonizer or carried a basic in 100 yr: the `II .785` arm flew miners and
freighters, and the other three no miner, freighter or colonizer at all. Inference: a
developed homeworld spends its first century deepening and forging before
expanding, so a replay cannot open with `Band IV` and show the expansion
traffic within a shippable horizon; low confidence in the mechanism, which a
census of the production decisions on that bed would settle.

## D.63 The demo games as recipes, their coverage, and the viewer's memory (T-180 – T-182)

*Supports `docs/Hyades_interface.md` rulings 38–39, §2, §3 and §6.2. Bed: the
five demos in `hyades_engine::demos` at this commit. Timings are single runs
on a shared 4-core container unless a range is given, and a range is two
runs; no error bar is available for them.*

### D.63.1 One recipe, one replay, on both targets

Every full demo recorded through the wasm32 engine module (`hyades_sim.wasm`
in Node, a frame at a time in steps of 4) and through the native engine
(`examples/record_replay`) gives **byte-identical replays**, five of five:

| demo | frames | replay | native record | wasm32 record (Node) | open in headless Chromium |
|---|---|---|---|---|---|
| `expansion` | 81 | 11.6 MB | 0.5 s | 0.85–0.98 s | 1.5–2.6 s |
| `beams` | 151 | 1.0 MB | 0.0 s | 0.07 s | 0.3–0.4 s |
| `palette` | 111 | 42.8 MB | 3.3 s | 4.75–4.94 s | 5.9–6.9 s |
| `forge` | 81 | 28.7 MB | 3.2 s | 5.67 s | 6.0–6.7 s |
| `sentries` | 151 | 0.8 MB | 0.1 s | 0.08 s | 0.3 s |

"Open" is from loading the page at `?replay=<name>` to the first drawn frame:
fetching and compiling the module, recording in a worker, handing the replay
over and parsing it. The module is 1.0 MB; its memory reaches 148 MB while
recording `palette` or `forge` and is released when the shell ends the
worker. The three demos #29 shipped unchanged record byte for byte what the
old example wrote.

### D.63.2 What each demo shows

A scratch census over every hull row of every frame. Hull and Design pairs
seen:

| demo | pairs |
|---|---|
| `palette` (600 yr, 18 seats, 300 planets requested) | LSV Spur, LSV Meadow, LSV Ford, LSV Unnamed, MSV Delta, MSV Ford, GSV Strait, LCV Tor, LCV Cairn, LOU Butte — 10 |
| `forge` (800 yr, 6 seats, 300 planets requested) | the ten above, LCU, GCU, ROU and GOU Unnamed, GSV Range, GCV Scarp, LOU Mesa — 17 |

Materials carried: all eight in both (`palette`: Blue 51 rows, Green 51, Red
34, Strange Matter 37; `forge`: Blue 909, Green 1,273, Red 712, Strange Matter
778). Held from: the supers and the apex at 330–350 yr in `palette`, 330–400 yr
in `forge`. `Band IV` works: `forge` from 740 yr, `palette` none. Roles: all
eight in `forge`. Cards landed: 18 of 18 and 6 of 6 at 200 yr.

How the demos got there, arm by arm:

| arm | size | what it showed, or why it failed |
|---|---|---|
| `palette` 400 yr, 600 planets, 5-yr frames, survey cards among the six | 74.6 MB | 669,285 of ~800,000 hull rows are Spur scouts; the survey cards add scouts |
| `palette` 400 yr, 300 planets, 10-yr frames, no survey cards | 24.2 MB | 18 cards land; supers held from 330 yr; **no scout is built after 200 yr** (the field is surveyed), so the Warfare card has no scouts to move onto Tor, and colonizers stay on Delta |
| `palette` 600 yr, the same plus super-billed twins (shipped) | 42.8 MB | supers and the apex carried |
| `forge` works and population at `Band IV`, 60 yr (#29) | 0.47 MB | forging takes priority over building; only the starting scouts move |
| `forge` works at `Band IV`, population default, 600 yr | 2.8 MB | **0 cards land**: each seat holds 0.008–0.009 kt of basics from 50 to 250 yr against a 0.5 kt card. Inference: works four Bands above the people are mostly unstaffed, so the homeworld mines almost nothing; not measured directly |
| `forge` default start, 800 yr, cards and twins | 32.1 MB | 6 cards land, all eight materials carried, `Band IV` from 420 yr, Butte sentries and Cairn pickets built; no Range, Scarp, Tor, Mesa, LCU, GCU, ROU or GOU |
| the same plus the parade and a 10-ly survey (shipped) | 28.7 MB | all 17 pairs; `Band IV` from 740 yr |

No yard built a Range or Scarp in any arm. The General colonizer rung is taken
only when a center can pay for it and it delivers more settlers per mineral
than the Medium one (`BaselineAutopilot::production_choice`); the census
counts builds, and the comparison itself was not instrumented.

### D.63.3 The viewer's memory

Wasm memory of the viewer module after `hv_load` (a scratch Node probe; it
does not move in the first render of either mode):

| demo | before | after |
|---|---|---|
| `palette` | 454 MB | 262 MB |
| `forge` | 305 MB | 178 MB |
| `expansion` | 129 MB | 74 MB |

Natively, with a counting allocator on `palette`: the parse tree was 492 MB
and the peak 657 MB; after, 110 MB and 275 MB, with the built replay itself
123 MB in both. Two causes. **A `Value` per number**: storing a numbers-only
array as `Vec<f64>` at first changed nothing measurable, because the
`Vec<Value>` → `Vec<f64>` collect reused the original allocation in place and
kept 32 bytes of capacity a number; parsing straight into a `Vec<f64>` and
shrinking it to size is what took the tree from 492 to 110 MB. **A copy of the
input**: `hv_load` copied the input buffer into a `String` before parsing,
another 43 MB for `palette`; it now parses in place and releases the buffer.
The replay holds 453,905 hull rows for `palette`, 286,195 for `forge` and
121,794 for `expansion`.

## D.64 A demo run live (T-183)

Supports `Hyades_interface.md` ruling 40, §2 and §3.1.

**A run read piece by piece is the run read whole.** `replay::tests::a_head_and_its_chunks_are_the_whole_replay`
reassembles the head and its chunks (a 150-world, 2-seat, 120-yr bed, every
log category) to the whole replay's frames, hulls and events, with the event
cap set to half the run's events so it is crossed after the head.
`viewer/tests/contract.rs::a_live_run_read_as_it_arrives_is_the_run_read_whole`
appends a chunk a frame for every quick demo and compares the viewer's
`Replay` to the whole recording's, field for field, including hex works and
wreck times.

**Time to the first frame, and to the whole run**, full demos, headless
Chromium on SwiftShader (software GL) in this container, a scratch probe
sampling the status line every 100 ms, two rounds each:

| demo | first frame shown | whole run arrived | samples waiting at the last frame |
|---|---|---|---|
| `expansion` | 320, 546 ms | 1.62, 1.95 s | 1 of 12, 1 of 13 |
| `palette` | 424, 408 ms | 5.85, 5.96 s | 1 of 43, 1 of 45 |
| `forge` | 380, 284 ms | 5.64, 5.95 s | 1 of 45, 1 of 46 |

Before T-183 the viewer opened once the whole recording was in: 1.5–2.6 s
(`expansion`), 5.9–6.9 s (`palette`) and 6.0–6.7 s (`forge`) (§D.63.1). The
one waiting sample in each run is the first, before the first chunk arrives;
at the opening rate (a run in 60 s) the engine is ahead of the clock from then
on. These are bounds for this container only; a phone's engine runs slower,
and how often the clock waits there is the missing measurement.

## D.65 Juicy displacement between drawn frames (T-184)

Supports `Hyades_interface.md` §4 (the opening rate) and §7.1 (eased
clusters, trails). The author's report: *"Every frame still produces a lot of
janky displacement in the juicy view. Large changes without tweening
animation."*

**Method.** A scratch probe (`viewer/examples/jank_probe.rs`, not landed)
plays each full demo from its start for 10 s of wall time at 60 drawn frames
a second, at the viewer's opening zoom (960 × 600), and follows every hull on
screen by id: its own screen motion per frame, its light's motion beyond it,
and the change in its light's per-frame motion from one frame to the next — a
light moving at a steady speed reads as smooth, and a change in that speed
reads as a jolt. The first version counted hulls off screen as well, and put
`palette`'s median hull motion at 569 pixels a frame; that was the traffic
outside the view, and every figure below counts hulls on screen only.

| demo, opening | on-screen hull motion a frame | change in a light's motion a frame (p99.9, max) |
|---|---|---|
| `palette`, 10 yr/s, uneased | p99 40.1, max 234 px | 64.2, 179.0 px |
| `palette`, 10 yr/s, eased | p99 40.1, max 234 px | 56.3, 94.3 px |
| `palette`, 0.070 yr/s, eased | p99 1.0, max 1 px | 8.1, 14.0 px |
| `forge`, 13.3 yr/s, uneased | p99 31.5, max 161 px | 54.3, 77.3 px |
| `forge`, 13.3 yr/s, eased | p99 31.5, max 161 px | 12.1, 20.3 px |
| `forge`, 0.30 yr/s, eased | p99 2.0, max 3 px | 0.01, 0.0 px |
| `beams`, 0.05 yr/s, uneased | p99 1.1, max 1 px | 39.3, 61.7 px |
| `beams`, 0.05 yr/s, eased | p99 1.1, max 1 px | 4.6, 6.4 px |
| `sentries`, 0.05 yr/s, uneased | p99 1.2, max 1 px | 11.1, 15.2 px |
| `sentries`, 0.05 yr/s, eased | p99 1.2, max 1 px | 1.25, 2.1 px |

Two mechanisms, each measured on its own:

- **A cluster's layout is redone every frame.** In `beams` and `sentries`
  the hulls move about a pixel a frame and their lights jumped up to 62 and
  15 pixels: a dot's place in its cluster changed whole when a hull joined or
  left it, or when a rival's cluster arrived in the same place. Eased, the
  largest change is 6.4 and 2.1 pixels, spread over the frames the easing
  takes.
- **The opening rate outran the opening zoom.** `palette` and `forge` open
  framed on a fight, at 3,450 and 789 pixels a light year, at a rate that
  played the run in a minute; a hull at light speed then crossed 575 and 175
  pixels a frame. Easing does not touch that, since it is the hulls' own
  motion. Bounding the opening rate by `OPENING_SCREEN_SPEED` takes on-screen
  motion to at most 1 and 3 pixels a frame. `expansion` opens at the galaxy
  level and is unchanged (0.2 pixels a frame).

These are estimates from one 10-s window per demo at one zoom; another
window or zoom is the missing measurement for how often the easing still
moves a light by more than a few pixels a frame (`palette`'s ring fight, at
14 pixels, is the largest seen).


## D.72 The visual design draft: the author's lab and the engine

Supports `Hyades_visual_design.md` (Rev 1) §0, §2, §5.1, §6.1, §8 and §12.
Two beds: the author's visual lab, which stays outside the repository (the
author, 2026-12-01), whose numbers are recorded here as the author's draft
gave them and cannot be re-run from the repository; and the engine at
`2520a1b`, re-run for this revision. The repository's own measurements of
the same quantities come from `viewer/tests/design.rs` once it is written
(spec §8, §9.1) and are to be added here beside these.

### D.72.1 Wada harmony (the lab, not re-run)

Pairs of Wada's 159 colors, binned by lightness gap (4 bins) and hue gap (5
bins, one for pairs with a near-neutral color). Wada placed 1,106 of 12,561
pairs together. Largest cells: neutral with a lightness gap ≥ 0.40, +0.57;
analogous hue (< 30°) with a lightness gap < 0.12, −0.40. Every other cell
lies between −0.30 and +0.13. No confidence interval was computed; the
missing measurement is a resample of Wada's plates (a bootstrap: recomputing
the table on plates drawn with replacement) giving each cell's spread.

### D.72.2 The current proposal's checks and shares (the lab, not re-run)

The values in the spec's §8 first table, as the draft reported them.
Livery shares of a hull's surface: field 9–31%, stripe 0.8–5.8%, trim
0.5–12%, accent 0–5.4%; plating 13–47%. Zoom 1 models: 196–1,452 triangles.
Systems and Offensive light colors 0.107 apart in OKLab. Two values whose
spec content the author has since removed (2026-12-01): Variant K's material
colors, minimum ΔE 0.078; and the enclosed hull's area/volume^(2/3) over its
reference solid's, worst |ratio − 1| 0.090 (GCU, 72 grid cells) and 0.091
(GOU, 128). In the *beams* replay the hulls of one stack are
under 10⁻¹⁴ ly apart. Each is one measurement on one data file; no spread
across files exists.

### D.72.3 The engine's hulls (re-run at `2520a1b`)

`cargo run --release --example volume_ladder`, `SimConfig::new(1)`:

| hull | dry kt | radius | `r³` | hold | shell |
|---|---|---|---|---|---|
| LSV | 0.02010 | 0.4742 | 0.10664 | 0.08944 | 0.01720 |
| MSV | 0.10921 | 1.0317 | 1.09800 | 1.00000 | 0.09800 |
| GSV | 1.31544 | 3.1953 | 32.62278 | 31.62278 | 1.00000 |
| LCV | 0.02000 | 0.3447 | 0.04097 | 0.02597 | 0.01500 |
| GCV | 1.09954 | 2.3511 | 12.99582 | 12.03582 | 0.96000 |
| LOU | 0.02000 | 0.2688 | 0.01942 | 0.00662 | 0.01280 |
| ROU | 0.10000 | 0.5529 | 0.16906 | 0.09606 | 0.07300 |
| GOU | 1.02187 | 1.8191 | 6.01987 | 5.08987 | 0.93000 |

The radii equal the draft's to three decimals, so the geometry did not move
between `db3ed2b` and `2520a1b`. Mount counts from `design_loadout` (a scratch
example, not landed): LCV 1 beam, LCU 1, GCV (Scarp) 317, GCU 317, LOU 1,
LOU Butte 0 beams and 1 tube, ROU 12, GOU 440, MSV (Delta) 0. These are
engine values, exact for this configuration. The draft's hardpoints gave the
MSV 2 turrets and the GSV 6, which no Systems Design can fill; that is why the
spec removes them (§0).

### D.72.4 Silhouettes from every angle (2026-12-01)

**Question.** Can each named Design and each `Unnamed` form be told apart
from any angle at zoom 1? The author raised the concern that a vertical
silhouette could match a horizontal one. The galaxy view is top-down and a
hull flies in 3D, so any view of a hull can reach the screen.

**Bed.** 21 hand-built volumes (11 named Designs, 10 `Unnamed` forms) in
`docs/visual/silhouettes/volumes.py`, read from visual design §5.4 and the
rulesets of §5.3.1. These are massing studies, not meshes, and every result
below holds only for these shapes. Each volume is a 176³ voxel grid.

**Method.**
- Each volume is projected from 40 directions on a Fibonacci lattice over the
  half sphere. Each hull is drawn at its zoom 1 length: Limited 12 px,
  Medium 19.2 px, General 30.7 px.
- Each silhouette is turned so its principal axis lies flat. Pairs are
  compared under 4 reflections.
- **Difference** = pixels in one silhouette and not the other ÷ pixels in the
  larger silhouette, taken at the best alignment.
- **Confusable share** = the share of either hull's 40 views that fall within
  the threshold of some view of the other.
- Harness: `python3 docs/visual/silhouettes/compare.py <threshold> true <out.tsv>`.
  It takes about 21 s on this container and is deterministic.
- Sheets: `docs/visual/silhouettes/sheet.py`. The page is
  `docs/visual/silhouette_study.html`.

**Results.** Counts are of the 210 pairs.

| volumes | threshold | pairs with any confusable view | largest confusable share |
|---|---|---|---|
| first draft | 8% | 9 | 25% (LOU, Vigil) |
| first draft | 15% | 25 | 66% |
| after three iterations | 8% | **0** | 0% |
| after three iterations | 15% | 19 | 34% (GCV, GOU, both `Unnamed`) |

- **First draft, at 8%.** The confusable pairs with a named Design or a
  same-size pair were:
  - LCV and Watchfire, 4% apart: the terraces vanish from above.
  - LOU and Vigil, 0%: the tower vanishes from above.
  - LOU and Tripwire, 3%: the delta seen edge-on matches the LOU seen broadside.
  - GSV and GCV, 5%: round decks seen from above read as a sphere.
  - GSV and Hearthland, 5%: the spiral and domes are too small.
- **Fixes, in three rounds.** Each fix makes the distinguishing mass reach
  along a second axis:
  - Watchfire's terraces step out past the stern.
  - Vigil's sensor head is a hammer reaching ahead of the nose.
  - Tripwire's wingtips droop.
  - GCV's decks are chamfered slabs.
  - Hearthland's domes are larger and its pod hangs on a stalk.
  - Seedfall's petals are wider, with a gap, reaching past the nose.
  - Wanderlust's dish is wider.
  - The MSV carries its hauling band.
  - Round three gave Tradewind long panniers past the stern. At 15%, its
    confusable share with Seedfall fell from 45% to 10%.
- **Inference.** A mass that extends along one axis only makes its hull
  confusable when seen along that axis. It held for all 4 such masses in the
  first draft, and each fix removed the confusion. This is the source of
  §5.3 principle 1's two-axis rule (*placeholder*).

**What is not measured.**
- Lights, livery, plating and the real meshes are not included. Each would add
  distinctions, so these counts are an upper bound on confusion for these
  shapes.
- Views that fall between the 40 sampled directions are not covered.
- Whether the remaining 15% pairs matter depends on the zoom 1 camera (R-UI7)
  and on the author's review of the Lineup.

**Round 2: the rulesets redone (2026-12-01).** The author rejected round 1's
Designs as uninspired: no Offensive silhouette read as a predator, and
Wanderlust's lance and dish read as a sex toy. The author asked for the
relative roundness of §5.2 to be applied.

- The rulesets were rewritten with a lineage and a gesture per family, and
  with §5.2's roundness order. The Offensive hulls carry five predator marks.
- 10 Designs and 5 `Unnamed` forms were redrawn in `volumes.py`. Outrider is
  unchanged.
- `clay.py` adds shaded renders from four angles, so a form can be judged, not
  only its outline.

Same bed and method as round 1:

| volumes | threshold | pairs with any confusable view | largest confusable share |
|---|---|---|---|
| round 2 | 8% | **1** (Taproot, `Unnamed` LSV) | 4% |
| round 2 | 15% | 8 | 30% (Taproot, `Unnamed` LSV) |

- **Taproot against the `Unnamed` LSV.** The confusable views look from
  above and behind, where the carapace hides the jaws.
- **Three attempts on the jaws:** thicker jaws, a tick-shaped body, then jaws
  spread wider than the carapace. The 15% share went 39%, 51%, 30%; the third
  is kept.
- **Inference.** A Limited Design whose distinguishing mass hangs under its
  hull is the hardest case for this check. At 12 px a Limited hull covers about
  70 pixels. The inference rests on this one pair.

**Round 3: the Offensive hulls as spaceships (2026-12-01).** The author
rejected round 2's Offensive forms: the predator lineage was meant to suggest
design elements, and the round 2 forms read as animals, not spaceships. The
spec now says a lineage supplies cues built from ship hardware, never anatomy.

- LOU, ROU, GOU, Vigil and Tripwire were redrawn as warships: a chined dart
  with twin rails (LOU), a hunter-killer with a spinal barrel and a raked
  dorsal mast (ROU), a battleship with a split armored prow and five drive
  bells (GOU), the dart with a raised launcher tower (Vigil), and a flat
  arrowhead with a raised hatch and launcher sponsons (Tripwire).
- The first redraw left the LOU confusable with the `Unnamed` LCV from 6% of
  angles at 8%, and Tripwire with it from 2.5%: both were flat in the
  edge-on views. A ventral keel on the LOU and taller sponsons on Tripwire
  removed both.

| volumes | threshold | pairs with any confusable view | largest confusable share |
|---|---|---|---|
| round 3 | 8% | **1** (Taproot, `Unnamed` LSV) | 4% |
| round 3 | 15% | 14 | 32.5% (`Unnamed` LSV, Tripwire) |

At 15% the count rose from 8 to 14. The six new pairs each set an Offensive
form against a Systems or Contact form (Tripwire with the `Unnamed` LSV, LCV and
LCU; the `Unnamed` LCV with the LOU and the ROU; the LOU with Wanderlust); the largest is 32.5% of angles. Round 2's Systems and Contact
Designs are unchanged and are still drawn as animals (a moth, an owl, a
nautilus, a humpback), which the new spec rule does not allow.

**Round 4: every form built from ship parts (2026-12-01).** The author
found round 3 still too literal and set the benchmark: the reference images
from the *Stars! Supernova Genesis* ship designer read as spaceships even in
clay. Those ships are assembled from parts: pressure hulls, tanks, curved
armor cowls, struts, booms and drive bells.

- `volumes.py` gained a parts kit (`cyl`, `cowl`, `bell`, `strut`,
  `turret`), and 16 forms were rebuilt from it: the LSV, MSV, GSV, LOU, ROU
  and GOU `Unnamed` forms and ten Designs. The LCU and GCU `Unnamed` forms
  were then rebuilt the same way (a mast ship; a stepped tower on a banded
  core), since in clay they read as a post and a vase. The LCV and GCV
  `Unnamed` forms and Outrider are unchanged. The round 1–3 definitions and
  three unused helpers were deleted.
- The first measurement, before the LCU and GCU were rebuilt, left two pairs confusable at 8%: the `Unnamed` LCU
  and LSV (5% of angles) and the `Unnamed` GCU and Plenty (2.5%). Wider
  side tanks on the LSV removed the first. Plenty needed a bridge tower and
  two side tanks on struts before the second cleared.

| volumes | threshold | pairs with any confusable view | largest confusable share |
|---|---|---|---|
| round 4 | 8% | **0** | — |
| round 4 | 15% | 9 | 28.75% (`Unnamed` GCV, Hearthland) |

Taproot against the `Unnamed` LSV, the one pair that failed at 8% in rounds 2
and 3, is confusable from 2.5% of angles at 15% (30% in round 3). The round 2
inference that a Limited Design hung under its hull is the hardest case does
not hold for these volumes: struts and booms change the outline from more
angles than a carapace's jaws did.

**Round 5: outlines with size removed; no masts; a stately GSV
(2026-12-02).** The author saw the GCU from above as the MSV from the
front, called the GSV ungainly, and ruled out masts, citing *EVE Online*'s
Tempest as a well-designed vertical ship.

- **A second check, with size removed.** Rounds 1–4 compared every view at
  zoom 1 length, so two outlines of one shape passed whenever their hulls'
  sizes differed. `compare.py <threshold> shape` scales every view to fill
  a 24 px frame first, as a thumbnail does. On the round 4 volumes it put
  the GCU-from-above against the MSV's closest view at **9.7%**, inside 15%
  and outside 8%, and flagged two pairs at 8% (the `Unnamed` GCU and GSV,
  7%; the `Unnamed` GCV and LSV, 8%). Inference: at 8% the size-free check
  did not catch the pair the author saw, so 8% is lax for it; 15% did.
- **Changes.** The GCU gained three plated vanes, so its top view is a
  three-pointed star (closest view to the MSV now 16.0%). Every mast was
  replaced (LSV, GSV, ROU, GOU, Plenty, Manifest, LCU, GCU, Watchfire,
  Vigil, Wanderlust's side booms) by a plated sail (`sail` in
  `volumes.py`) or removed. The GSV became a sphere in a broad skirt
  trailing aft with a sail above and below. Its first skirt, a full
  disk, made the GSV's top view confusable with the MSV and GCV at 8% in
  the size-free check (2.5% of angles each); widening the skirt sideways and
  cutting it square aft cleared both.
- `clay.py` now splats each voxel over the pixels its cell covers. The
  round 2–4 renders showed views along a grid axis as dot grids, which made
  unlike outlines look alike on the page.

| volumes | check | threshold | pairs with any confusable view | largest confusable share |
|---|---|---|---|---|
| round 5 | zoom 1 length | 8% | **0** | — |
| round 5 | zoom 1 length | 15% | 11 | 28.75% (`Unnamed` GCV, Hearthland) |
| round 5 | size removed | 8% | **0** | — |
| round 5 | size removed | 15% | 12 | 38.75% (`Unnamed` GCV, Hearthland) |

**Round 6: launcher banks; no pair under 15% with size removed
(2026-12-02).** The author pointed to *EVE Online*'s Drake, whose flanks
carry three sets of missile launchers on each side ("most contemporary
missile systems have lots of launchers because reloading is extremely
slow"), and set the target of no confusable pair at 15% with size removed.

- **Launcher banks.** `bank` in `volumes.py` is a launcher block with a
  grid of raised cell lids. Vigil carries three per flank; Tripwire's two
  pods carry three each. The engine gives the LOU one tube, so the banks
  draw that tube's cells as a group; the bank count on larger hulls is
  R-VD25, OPEN.
- **Reshaped to clear the size-free check at 15%.** The `Unnamed` GCV
  became a catamaran carrier with long decks on its flanks; the GSV gained
  a spine aft of its sphere with the skirt swept back from the sphere; the
  MSV gained a longer bridge module, a longer side tank and two sails;
  Hearthland's ring tilts 45°; the LSV's tanks rise in a V on angled yokes;
  Tradewind's containers step to a peak amidships and its racks moved
  forward; Watchfire's dishes grew and spread wider.
- The first LSV in this round, with its tanks level on a cross yoke, was
  confusable with Tripwire at 8% at zoom 1 length (7.55% from the closest
  view pair). Raising the tanks in a V cleared it.

| volumes | check | threshold | pairs with any confusable view | largest confusable share |
|---|---|---|---|---|
| round 6 | zoom 1 length | 8% | **0** | — |
| round 6 | zoom 1 length | 15% | 7 | 13.75% (`Unnamed` LCV, `Unnamed` LOU) |
| round 6 | size removed | 8% | **0** | — |
| round 6 | size removed | 15% | **0** | — |

All seven pairs left at zoom 1 length and 15% are two Limited hulls,
which zoom 1 draws 12 px long; the same pairs pass at 15% with size
removed.

**Round 7: roundness in the engine's order (2026-12-02).** The author asked
whether the LCV should be that much less round than the GOU. By §5.1's `η`
it should (0.75 against 0.93). A measurement of the clay forms
(`roundness.py`) found the same order for that pair and departures
elsewhere, and the author chose to match the order for all ten `Unnamed`
forms.

- **The measurement.** `η` = the surface area of the equal-volume sphere ÷
  the surface area. The area is the coarea integral of the gradient of the
  voxel mask, smoothed by a 5-tap binomial kernel. A sphere reads 0.998
  (exact 1.000); a cylinder 4.2 diameters long reads 0.742 (exact 0.727), a
  2% overestimate. Plates, bells and struts add surface, so every clay value
  sits below the engine's.
- **Before.** GSV 0.622, GOU 0.586, MSV 0.563, LSV 0.561, LOU 0.535, LCV
  0.510, GCV 0.503, LCU 0.495, ROU 0.492, GCU 0.437. The LOU was not the
  least round, and the GCU and GCV were among the least round where the
  engine has them at 0.96.
- **First attempt, refuted.** Raising the General and Medium forms toward
  their engine values (GSV 0.71, MSV 0.66, GCV and GCU 0.61) made their
  oblique and end-on views blobs: the size-free check at 15% found 1 to 5
  other hulls confusable with each reshaped hull, among the GSV, MSV, GCV,
  GCU, GOU, Plenty and Manifest. Inference: in this check, rounder outlines are more
  alike. The order was then set at a lower level, by thickening the GCV's
  decks and the GCU's vanes and adding plates to the Limited and Rapid hulls.
- **Changes.** The GCV's core is larger and its decks thicker, set out on
  pylons, with the inner and lower decks removed. The GCU's tower is taller
  and its vanes thick and tapering. The GOU's hull is lower, with a taller
  sail, a ventral sail and a fin on each sponson. The LSV gained a dorsal
  sail and two radiator panels and a slimmer hull. The LCV's deck is
  thinner. The LCU's sail is taller. The ROU is slimmer, with a taller sail
  and broader fins. The LOU's core is a faceted diamond section, with
  broader radiator panels and a fin on each flank. The GSV and MSV are
  unchanged.

| hull | engine `η` | clay, round 6 | clay, round 7 |
|---|---|---|---|
| GSV | 1.00 | 0.622 | 0.622 |
| MSV | 0.98 | 0.563 | 0.563 |
| GCV | 0.96 | 0.503 | 0.548 |
| GCU | 0.96 | 0.437 | 0.544 |
| GOU | 0.93 | 0.586 | 0.521 |
| LSV | 0.86 | 0.561 | 0.510 |
| LCV | 0.75 | 0.510 | 0.476 |
| LCU | 0.75 | 0.495 | 0.490 |
| ROU | 0.73 | 0.492 | 0.457 |
| LOU | 0.64 | 0.535 | 0.428 |

Neighbors of unequal `η` are 0.011 to 0.059 apart (LSV to GOU is the
smallest); the two equal pairs are 0.004 (GCV, GCU) and 0.014 (LCV, LCU)
apart. Those margins are smaller than the 2% calibration error on a
cylinder, so the order is a property of this measurement, not an
independent fact about the shapes. The named Designs were not reshaped and
do not follow the order: Vigil reads 0.505, rounder than every Limited and
Rapid `Unnamed` form, and Tradewind 0.396.

| volumes | check | threshold | pairs with any confusable view | largest confusable share |
|---|---|---|---|---|
| round 7 | zoom 1 length | 8% | **0** | — |
| round 7 | zoom 1 length | 15% | 7 | 12.5% (`Unnamed` LCV, `Unnamed` LOU) |
| round 7 | size removed | 8% | **0** | — |
| round 7 | size removed | 15% | **0** | — |

The data files below are round 7. The `shape` files are the size-free
check. The roundness values are printed by
`docs/visual/silhouettes/roundness.py`; no data file is kept for them.

Data: [`data/D.72.4-silhouettes-08.tsv`](../../../data/D.72.4-silhouettes-08.tsv),
[`data/D.72.4-silhouettes-15.tsv`](../../../data/D.72.4-silhouettes-15.tsv),
[`data/D.72.4-silhouettes-shape-08.tsv`](../../../data/D.72.4-silhouettes-shape-08.tsv)
and [`data/D.72.4-silhouettes-shape-15.tsv`](../../../data/D.72.4-silhouettes-shape-15.tsv) (repository root `data/`, documented in `data/README.md`) are
the final volumes at 8% and 15%. Columns: the pair, the smallest difference
over all view pairs, the confusable share, and the largest difference among
the three axis views.

**Round 8: the families' touch points, and every Design in its hull's tier
(2026-12-03).** The author found the GCU unacceptable, and found that the
Offensive and Systems hulls did not read as families; asked that the family
design differences be learned from *EVE Online*'s faction touch points; that
the named Designs take part in the roundness order; and that the Contact
vehicles and Contact units be unified.

- **The research.** CCP's *Iconic Ships Reimagined — The Minmatar Rupture*
  (CCP Pointy Bits, 2017) names the touch points a faction keeps at every
  size: a silhouette gesture (Minmatar: a wedge, an inverted pyramid, a high
  rear), a construction (Minmatar "everything should be on display", bulk
  made of voids, against the Caldari "enclosed into a sleek and uniform
  shell"), armor (chunky spaced plates), windows (large warm galleries
  against "utilitarian and sparse"), engines ("oversized") and weapons
  (broadside gun ports). Each faction's set contrasts with the others', and
  Tech 1 hulls stay close to the faction silhouette where Tech 2 hulls may
  deviate. CCP's 2010 art blog on the Scorpion says faction variants change
  the paint job. No CCP primary source for the Amarr or Gallente traits was
  found in this round, only secondary write-ups, so nothing here rests on
  them.
- **The touch points** are §5.3.1's table: Systems level and buoyant, an
  enclosed banded body with a bow gallery and a collar of bells; Contact a
  swept wing, flat on a vehicle and upright on a unit, with a crew island and
  nacelles in the trailing edge; Offensive a wedge with the prow lower than
  the shoulders, faceted armor, a spinal weapon or rails past the prow,
  flank batteries and bells across a flat stern. The new GCU is the GCV's
  wing stood upright on a round core.
- **The tiers.** Every form, `Unnamed` or named, is a function of `b`, the
  scale of its primary mass, and `b` was solved by bisection on
  `roundness.eta` to its hull's tier target: 0.575, 0.555, 0.537, 0.520,
  0.503, 0.487, 0.470, 0.453 for tiers 1 to 8 (*placeholders*, spaced to
  clear §8's 0.01 gap). `volumes.py` stores the solved `b` to three
  decimals; the masks at full precision were checked bit-identical against
  the solve before rounding.
- **What one knob could not do.** `b` alone could not bring Vigil below
  about 0.455, the LSV below about 0.51, or the round 7 Plenty and Tradewind
  above about 0.50. Plenty and Tradewind were redesigned on the Systems
  capsule; Vigil and the LOU on the Offensive wedge; the LSV gained a
  radiator fin on each flank. Where `eta` is not monotone in `b` the
  bisection stops short of its target (the LSV at 0.509 against 0.503), and
  the tier gaps still hold.
- **Tradewind.** The first round 8 Tradewind (a capsule with container
  stacks on its flanks) collided with four General hulls in the size-free
  check at 15%: the GSV (worst difference 0.115, 11.25% of views
  confusable), the GCU (0.120, 8.75%), Hearthland (0.141, 2.5%) and Plenty
  (0.149, 2.5%). Riding the capsule on a flat deck of sixteen containers
  cleared all four, at the same tier.

| form | hull | tier | `b` | clay `η`, round 7 | clay `η`, round 8 |
|---|---|---|---|---|---|
| `Unnamed` GSV | GSV | 1 | 0.769 | 0.622 | 0.575 |
| Hearthland | GSV | 1 | 1.058 | 0.564 | 0.575 |
| Plenty | GSV | 1 | 0.824 | 0.473 | 0.574 |
| `Unnamed` MSV | MSV | 2 | 0.824 | 0.563 | 0.554 |
| Seedfall | MSV | 2 | 1.253 | 0.411 | 0.557 |
| Tradewind | MSV | 2 | 1.377 | 0.396 | 0.556 |
| `Unnamed` GCU | GCU | 3 | 0.781 | 0.544 | 0.537 |
| `Unnamed` GCV | GCV | 3 | 0.974 | 0.548 | 0.537 |
| Manifest | GCV | 3 | 1.000 | 0.511 | 0.537 |
| `Unnamed` GOU | GOU | 4 | 0.963 | 0.521 | 0.519 |
| `Unnamed` LSV | LSV | 5 | 0.631 | 0.510 | 0.509 |
| Taproot | LSV | 5 | 0.765 | 0.497 | 0.503 |
| Wanderlust | LSV | 5 | 1.343 | 0.455 | 0.498 |
| `Unnamed` LCU | LCU | 6 | 1.093 | 0.490 | 0.487 |
| `Unnamed` LCV | LCV | 6 | 1.349 | 0.476 | 0.487 |
| Outrider | LCV | 6 | 1.437 | 0.486 | 0.487 |
| Watchfire | LCV | 6 | 1.386 | 0.415 | 0.487 |
| `Unnamed` ROU | ROU | 7 | 0.691 | 0.457 | 0.470 |
| `Unnamed` LOU | LOU | 8 | 0.518 | 0.428 | 0.453 |
| Tripwire | LOU | 8 | 1.029 | 0.443 | 0.456 |
| Vigil | LOU | 8 | 0.469 | 0.505 | 0.453 |

Forms of unequal `η` are at least 0.010 apart (the GOU at 0.519 against the
LSV at 0.509 is the smallest gap); forms of equal `η` are within 0.011 (the
LSV's tier, 0.498 to 0.509). As in round 7, these gaps are smaller than the
2% calibration error on a cylinder, so the order is a property of this
measurement, not an independent fact about the shapes.

| volumes | check | threshold | pairs with any confusable view | largest confusable share |
|---|---|---|---|---|
| round 8 | zoom 1 length | 8% | **0** | — |
| round 8 | zoom 1 length | 15% | 4, all with the `Unnamed` LCV (LCU, LOU, Tripwire, Outrider) | 4% (LCV, LCU) |
| round 8 | size removed | 8% | **0** | — |
| round 8 | size removed | 15% | **0** | — |

The closest pair at zoom 1 length is the LCV and the LCU (worst difference
0.118); with size removed, Tradewind and Plenty (0.151). The four data files
are now round 8.

**Superseded at round 8: the family lineages and the ten per-hull
rulesets.** §5.3.1 held the text below from round 4 to round 7. It was
replaced because it did not do what it was for: each hull's ruleset was
written separately, so the Systems and the Offensive hulls shared no
construction, armor, drive or weapon layout and did not read as families
(the author, 2026-12-03), and the CV and CU had separate characters.

> #### 5.3.1 Ten rulesets: one per hull — OPEN (R-VD16)
>
> Each hull type is designed the way *EVE Online* designs a faction: a
> ruleset that every Design on the hull keeps. Two layers, both *proposed*.
>
> **The family's character** is shared by the sizes of one family. Each
> family draws on one **lineage** of living things and objects, so that every
> Design in it reads as kin, and has one **gesture**. Roundness follows §5.2's
> rule of thumb: the GSV the roundest; Systems rounder than Contact, Contact
> rounder than Offensive; within a family the General hull roundest; the LOU
> the least round of all (`η`, §5.1).
>
> | family | character | lineage | gesture | massing habit | at zoom 1 |
> |---|---|---|---|---|---|
> | **SV** (Systems) | a home that travels: generous, rounded, lived-in | shells, carapaces, gourds, whales, worlds (gesture only) | **buoyant**, heavy and calm | a swollen primary mass; secondary masses **wrap** it (bands, rings, cowls) or **hang** from it on struts (tanks, booms, pods) | a cluster of rounded masses around one large one |
> | **CV** (Contact) | a working platform that goes out and looks | rays, moths, owls (gesture only) | **spread**, gliding and alert | a broad wing or deck; a crew perch **rises** on top; an open sensor element (a lantern, dishes, antenna booms) **reaches** ahead | a low wide shape with a broken skyline |
> | **CU** (Contact) | a lighthouse: tall, still, listening | lighthouses, herons, standing stones (gesture only) | **upright**, poised | an upright spire or sail; secondary masses **crown** it (dishes, rings, a beacon) and **anchor** it (a heavy foot) | a tower, taller than long from the side |
> | **OU** (Offensive) | a warship built to hunt | wasps, scorpions, sharks, leviathans (gesture only) | **stalking**: the prow lower than the shoulders, every line raked forward toward the target | an angular armored forebody over a cylindrical core, ahead of a heavier drive section, so the front reads as the business end; a weapon that **reaches past the prow** (rails, a spinal barrel, a raised launcher, a split armored prow) | a shape with a clear front, leaning at you |
>
> **Every form reads as a spaceship first** (the author, 2026-12-01). It is
> assembled from ship parts: pressure hulls, tanks, curved armor cowls and
> plates, struts and trusses, booms, dishes, turrets, radiator panels and
> drive bells. The benchmark is the author's reference images from the
> *Stars! Supernova Genesis* ship designer, which read as spaceships even as
> untextured clay. A lineage shows only in the overall gesture or one
> proportion (raised panels, a high wide sensor boom, a raised sail); no
> Design is drawn as an animal or an object, and no part is shaped as a body,
> limb, tail, head or shell.
>
> **No masts** (the author, 2026-12-02). A thin pole standing off the hull
> is not used for height or reach. A hull gains height with **plated sails**:
> framed, ribbed panels swept back, above and below a dense core, in the
> proportion of *EVE Online*'s Tempest (the author's example of a
> well-designed vertical ship; proportion only, nothing copied). A dish sits
> on a drum or a sail, never on a pole. Forward reach comes from a heavy
> boom, a barrel or a rail, which the hull's weapon or sensor needs.
>
> **Every Offensive Design carries five predator cues**, each built from ship hardware:
>
> 1. a weapon that reaches past the prow (rails, a spinal barrel, sensor prongs ahead of the launcher banks);
> 2. a sensor cluster in the threat color under a low armored brow, never windows;
> 3. chines and angular armor plates over a cylindrical core;
> 4. no round surface larger than a turret blister, except on the GOU, whose hull is rounded;
> 5. a heavier drive section behind the armored forebody.
>
> CV and CU share the engine's geometry (§5.1), so they are told apart by
> orientation first: from the front, a CV is wide and a CU is tall.
>
> **The hull's ruleset** is particular to each of the ten hulls. Rows are the
> elements the author named; plate *size* follows plating tier (§5.6), so the
> texture row gives only plate layout. Greeble counts are at zoom 1 and rise
> with stage (principle 9). Every row is *proposed* (R-VD16).
>
> | element | LSV | MSV | GSV |
> |---|---|---|---|
> | lineage (gesture only) | a beetle or a tick: a carapace over working parts | a gourd, a whale, a nautilus: a ribbed shell that holds many | a world, a moon, a horn of plenty: the biggest thing that carries life |
> | roundedness | rounded (`η` 0.86): a domed carapace, a flat belly | very round (0.98): swollen, ribbed | the roundest (1.00): a sphere or a great curving horn |
> | curved surface | compound over the back; the belly flat | compound, broken by ribs | compound at every scale |
> | chamfer and angle | none: every edge filleted | small fillets on the ribs | rounded steps; no sharp edge |
> | openness | closed cowl; the tools and booms underneath | closed, with bays and chambers that open | closed, with large glazed openings (the iris, domes, a horn's mouth) |
> | asymmetry | bilateral | bilateral, or a spiral (a coil) | radial; rings, spirals and curls allowed |
> | crew sections | a cab glazed under the carapace's lip | a bridge with a wraparound window band; lit chambers | whole decks and terraces of windows; garden domes |
> | greebles | sparse, 2–4, underneath | moderate, along the ribs | dense, in the rings, terraces and mouths |
> | lights | warm cab windows; one white running light | warm window bands; amber cargo markers | city-light speckle; garden light |
> | nacelles | none: one drive block under the stern | a faired cluster aft, or a fluke | a drive collar ring aft |
> | hardware and mounts | under the belly on struts: booms, tools | on the ribs and fins | on rings, piers and the mouth's rim |
> | shader | satin painted metal | satin metal, glossy glazing | satin metal, glazing lit from inside |
> | texture | plates in rows across the carapace, split down the spine like wing cases | plate rows following the ribs | plates in rings of latitude |
>
> | element | LCV | GCV | LCU | GCU |
> |---|---|---|---|---|
> | lineage (gesture only) | a ray, a moth, an owl | a flight of birds, a flying city | a heron, a standing stone | a lighthouse, a minaret |
> | roundedness | angular (`η` 0.75): a flat wing, its top gently domed | round (0.96): a round core under spreading decks and walls | angular (0.75): a lean sail on a heavy foot | round (0.96): a round core under a tapering tower |
> | curved surface | single-curvature sweeps: wings, a crowned spine | decks and walls curved in plan, the core domed | one large swept surface | nested curved fins up the tower |
> | chamfer and angle | soft leading edge, sharp trailing edge | lit lips on every deck edge | blade edges | flared lips at each tier |
> | openness | closed, with one open sensor element in exposed structure (principle 7) | semi-open: deck undersides show their ribs | closed sail, open dish frame at the tip | lattice tower segments |
> | asymmetry | bilateral hull; a single mount may sit on one wing | bilateral; one side may rise into walls or towers | bilateral; the sail may lean | radial |
> | crew sections | a crew perch on top, lit warm (a bridge, an observatory, a brow) | towers and domes with window walls | one cupola at the foot | a lit gallery ring at the tower's waist |
> | greebles | sparse, 2–4, on top | dense on the deck tops | sparse, at the foot | moderate, rings and vanes |
> | lights | deck-edge lights in the Contact color; warm crew windows; sensor eyes in the Contact light | deck-edge strips, window walls | one beacon at the sail's tip | a beacon crown and the gallery ring |
> | nacelles | two, faired into the trailing edge | several, under the deck edges | one bell in the foot | a ring of bells round the foot |
> | hardware and mounts | on the wings' leading edges or flush on the belly | turrets on the walls and decks | the dish at the tip; a weapon at the foot | a crowned array of dishes |
> | shader | satin metal, light clearcoat | satin metal, glossy window walls | smooth semi-gloss | smooth semi-gloss |
> | texture | plates in rows along the length | plates following each deck's curve | long vertical plates | vertical plates tapering with the tower |
>
> | element | LOU | ROU | GOU |
> |---|---|---|---|
> | lineage (gesture only) | a wasp, a scorpion, a trapdoor spider: small and venomous; a blade prow, prongs, a waist | a shark: the pack hunter; a low prow, a raked dorsal sail, swept fins | a leviathan: the thing beneath the ship; a massive rounded hull, a split prow |
> | roundedness | the least round (`η` 0.64): faceted blades and rails | angular (0.73): one swept line from prow over the shoulder to the drives | rounded (0.93): a massive rounded hull, the roundest Offensive hull |
> | curved surface | none: flat facets meeting at chines | one long sweep; flat beveled flanks | the rounded hull and sponsons |
> | chamfer and angle | knife-edge chamfers at 30–45° | heavy bevels | rounded mass, cut sharp at the split prow and the dorsal ridges |
> | openness | closed | closed; intakes recessed in the flanks | closed, except the gap between the prow horns, where the spinal gun's muzzle glows |
> | asymmetry | allowed in the weapon layout | allowed in the weapon layout | allowed, large |
> | crew sections | none visible: a cluster of 3–6 sensor slits under the brow | an armored bridge behind a slit in the shoulder | none: the GOU is uncrewed |
> | greebles | armor ridges along the back | moderate, in the flank intakes | dense, between the dorsal ridges and along the sponsons |
> | lights | the sensor cluster, in the threat color | a thin sensor line | sensor clusters along the flanks; the muzzle's glow |
> | nacelles | one bell behind the drive section | two, low at the flanks behind the fins | a ring of five bells behind a narrowed neck |
> | hardware and mounts | at the tip of what reaches: twin rails past the prow; two flank turrets | a spinal barrel under the prow; turret blisters on the dorsal and the flanks | the spinal between the prow horns; turret rows along the sponsons; dorsal turrets |
> | shader | matte black lacquer, a sheen on the edges | matte armor, worn edges | matte black, emissive trenches |
> | texture | overlapping plates raked forward | layered plates overlapping toward the rear | plates following the hull's curve |

**Round 9: one body, wings with free tips, plain Systems hulls
(2026-12-03).** The author found Watchfire ungainly and the Contact gesture
awkward and not integrated, ruled that only one end of a wing may end in
mass (the Tempest's sails as the example), disliked the Systems bands, rings
and bow gallery, and found parts of the clay disconnected.

- **The connectivity census.** `connected.py` labels each form's voxels
  into pieces joined across faces (so parts that touch only at an edge or a
  corner count as apart). On the round 8 volumes, 12 of 21 forms were in
  pieces: the LSV and Outrider in 6, Plenty and the LOU in 5, the GCV in 4,
  the GCU and the ROU in 3, the MSV, Watchfire and the GOU in 2. The detached
  pieces were fins, rails and sails set past the hull they were drawn
  against, pods on struts too thin for the grid, nacelles off the wing, the
  GCU's dish at the wing tip, and single-voxel crumbs at Outrider's wing
  tips. All 21 are now one piece.
- **Contact.** The `wing` primitive gained a root bulge, so the core grows
  out of the wing instead of sitting on it. No mass sits at a wing's tip: the
  GCU and LCU dishes moved from the tip to the bow of the core or foot,
  Watchfire's transverse boom with a dish at each end became one dish on a
  drum at the root, Manifest's towers moved from the starboard wing edge to
  the core's shoulder, and the GCV's outboard nacelles moved inboard.
- **Systems.** The raised bands, every torus (the collar's ring, the GSV's
  iris and spine rings, Seedfall's habitat ring, Hearthland's ring, Plenty's
  mouth ring) and the bow gallery are deleted. Pods are faired into the hull
  by a fairing as broad as the pod, so no Systems pod is held off the hull on
  a strut and principle 7 holds. Seedfall carries five pods round its bow and
  Hearthland two garden pods and taller sails in place of its rings.
- **What the unified wing cost.** With one wing on every Contact form, the
  forms collided with each other: on the first pass the LCV was confusable
  with Watchfire at zoom 1 length at 8% (worst difference 0.034, 8.75% of
  views), with Outrider (0.065) and, with size removed, with the GCV (16.25%
  of views), Watchfire, Manifest and the GSV. Each was cleared by a change of
  planform or massing, measured against every other form before landing:
  Watchfire a clipped swept wing, the GCV a clipped delta set aft with its
  core running past the apex as a prow, the LCV a plated sail above its
  island and a shorter one below, Seedfall five shorter pods (four and six
  collided with the GCV, LCU or GSV), and the GCU a longer flat wing under its
  core (a taller upright wing cleared the GOU and then collided with the
  GCV, 0.14).
- **Tiers.** `b` was re-solved for every form. Hearthland, the LOU and Vigil
  could not reach their tiers by `b` alone (Hearthland read 0.743 at the
  smallest `b`; the LOU 0.472 and Vigil 0.495) and were given larger sails,
  fins and keels.

| form | pieces, round 8 | `b` | clay `η`, round 9 |
|---|---|---|---|
| `Unnamed` GSV | 1 | 0.559 | 0.575 |
| Hearthland | 1 | 0.762 | 0.575 |
| Plenty | 5 | 0.729 | 0.576 |
| `Unnamed` MSV | 2 | 0.707 | 0.554 |
| Seedfall | 1 | 0.724 | 0.558 |
| Tradewind | 1 | 1.336 | 0.555 |
| `Unnamed` GCV | 4 | 1.360 | 0.537 |
| `Unnamed` GCU | 3 | 0.724 | 0.537 |
| Manifest | 1 | 0.858 | 0.537 |
| `Unnamed` GOU | 2 | 0.951 | 0.520 |
| `Unnamed` LSV | 6 | 0.416 | 0.505 |
| Taproot | 1 | 0.596 | 0.504 |
| Wanderlust | 1 | 1.374 | 0.503 |
| `Unnamed` LCV | 1 | 1.027 | 0.487 |
| `Unnamed` LCU | 1 | 0.451 | 0.487 |
| Outrider | 6 | 1.676 | 0.487 |
| Watchfire | 2 | 1.239 | 0.487 |
| `Unnamed` ROU | 3 | 0.666 | 0.470 |
| `Unnamed` LOU | 5 | 0.769 | 0.453 |
| Vigil | 1 | 0.783 | 0.453 |
| Tripwire | 1 | 0.887 | 0.450 |

Forms of unequal `η` are at least 0.015 apart (the GOU at 0.520 against the
LSV at 0.505); forms of equal `η` are within 0.004 (the MSV's tier, 0.554 to
0.558).
The round 7 caveat about the 2% calibration error still applies.

| volumes | check | threshold | pairs with any confusable view | largest confusable share |
|---|---|---|---|---|
| round 9 | zoom 1 length | 8% | **0** | — |
| round 9 | zoom 1 length | 15% | 5: the `Unnamed` LCV with Watchfire, Tripwire, the LCU and Outrider; the LSV with the LOU | 5% (LCV with Watchfire, and with Tripwire) |
| round 9 | size removed | 8% | **0** | — |
| round 9 | size removed | 15% | **0** | — |

The four data files are now round 9.

**The roundness estimator (2026-12-30).** `roundness.py` measures area as the
coarea integral of the gradient of the voxel mask after a 5-tap binomial blur.
The blur spans more than a thin part's thickness, so the gradients of its two
faces partly cancel and the area is undercounted. On a 0.6 × 0.4 plate, the
estimator against the exact `η`:

| half-thickness | `roundness.py` | exact | mesh (`viewer` surface nets, same 0.0126 spacing) |
|---|---|---|---|
| 0.012 | 0.489 | 0.294 | 0.309 |
| 0.024 | 0.498 | 0.428 | 0.450 |
| 0.05 | 0.637 | 0.592 | 0.610 |
| 0.1 | 0.772 | 0.726 | — |

The mesh reads a cylinder of radius 0.2 and length 0.8 at 0.825 against 0.832
exact. Its error is under 6% on every probe (5.1% on the plates); the estimator's reaches +66%. So
every tier solved since round 7 was solved on a measurement that favors sails,
fins, wings and plates. Measured on the round 9 forms' meshes (surface nets,
then simplified to the zoom 1 budget; `viewer/examples/hull_census`, one run,
deterministic):

| form | tier | `roundness.py` | mesh |
|---|---|---|---|
| GSV | 1 | 0.575 | 0.501 |
| Hearthland | 1 | 0.575 | 0.526 |
| Plenty | 1 | 0.576 | 0.520 |
| MSV | 2 | 0.554 | 0.503 |
| Seedfall | 2 | 0.558 | 0.512 |
| Tradewind | 2 | 0.555 | 0.458 |
| GCV | 3 | 0.537 | 0.503 |
| GCU | 3 | 0.537 | 0.483 |
| Manifest | 3 | 0.537 | 0.488 |
| GOU | 4 | 0.520 | 0.443 |
| LSV | 5 | 0.505 | 0.388 |
| Taproot | 5 | 0.504 | 0.441 |
| Wanderlust | 5 | 0.503 | 0.369 |
| LCV | 6 | 0.487 | 0.446 |
| LCU | 6 | 0.487 | 0.404 |
| Outrider | 6 | 0.487 | 0.418 |
| Watchfire | 6 | 0.487 | 0.433 |
| ROU | 7 | 0.470 | 0.350 |
| LOU | 8 | 0.453 | 0.284 |
| Vigil | 8 | 0.453 | 0.313 |
| Tripwire | 8 | 0.450 | 0.382 |

On the meshes the spread inside a tier reaches 0.072 (tier 5) against the
0.02 limit, and tiers overlap: tier 5's LSV and Wanderlust sit below every
tier 6 form, tier 2's Tradewind below tier 3, and tier 8's Tripwire above tier
7's ROU. The §8 roundness requirement is unmet by the round 9 forms. All 21
meshes are one piece, so the one-body check is unaffected; the silhouette
checks read masks, not area, and are unaffected.

---

## D.71 The presentation spec's evidence, reference games and change history (Rev 1 – Rev 6)

*Supports `docs/Hyades_presentation.md`. No bed: this entry holds the author's
sources and arithmetic for Rev 6, and the record of what Revs 1–5 proposed and
the author withdrew. Revs 1–5 were drafted outside the repository; this is the
first time any of them is in `docs/`.*

### D.71.1 Reference games

| Game | What serves the viewer | What Hyades should not copy |
|---|---|---|
| **Hearthstone** *(closest in play experience)* | Low execution demand. Improbable results are the moments a professional player called memorable ([PC Gamer](https://www.pcgamer.com/uk/hearthstones-savjz-on-rng-tilt-and-the-mistakes-ladder-players-make)). Newcomers were reported to follow it [easily](https://www.tentonhammer.com/articles/rng-in-hearthstone-isn-t-actually-a-bad-thing). | Alternating turns, which can take up to 75 s each ([Game Developer](https://www.gamedeveloper.com/game-platforms/designers-don-t-sleep-on-marvel-snap-s-simultaneous-turns)). Randomness with no response available. |
| **Marvel Snap** *(closest to the card step)* | Both players choose at once, and an opponent's cards stay hidden [until you have played](https://seasonedgaming.com/2022/10/19/review-marvel-snap-the-art-of-the-cards/). Six turns take about three minutes ([GameSpot](https://www.gamespot.com/articles/marvel-snap-is-a-new-fast-paced-collectible-card-game-from-ex-hearthstone-devs/1100-6503602/)), or roughly 30 s per turn (estimate). | Reveal order set by the game. In Snap the [player in the lead reveals first](https://steamcommunity.com/app/1997040/discussions/0/4366878147918502337/?l=greek). |
| **Teamfight Tactics** | A 30 s setup phase, then automatic combat of up to 40 s. Standing is ranked by remaining life points ([LoL Wiki](https://wiki.leagueoflegends.com/en-us/Teamfight_Tactics_%28game%29)). One player guide says that when combat starts, the player [becomes a spectator](https://metabot.gg/en/TFT/guides/how-to-play-teamfight-tactics-beginners-guide). | Adding spectator tools years after release. Riot called them a priority in [August 2019](https://win.gg/news/teamfight-tactics-developer-calls-spectate-mode-high-priority/) and announced them in [December 2023](https://apptrigger.com/2023/12/04/teamfight-tactics-getting-spectator-mode-coming-patch-14-1). |
| **Dota Auto Chess** | No fog of war, so streamers needed no broadcast delay. 30 s of planning alternates with automatic combat ([SteelSeries](https://steelseries.com/blog/why-dota-auto-chess-so-popular-86)). | Dependence on early novelty ([Inven Global](https://www.invenglobal.com/hearthstone/articles/10060/2019-started-as-the-year-of-the-autobattler-but-did-it-end-that-way-too)). |
| **StarCraft II** *(contrast case)* | A small unit list, about 45 in total, and unit scale adjusted for clarity ([Kotaku](https://kotaku.com/the-sacrifices-of-starcraft-ii-made-in-the-name-of-spor-5777029)). Items in production tell viewers what is coming ([MIT Game Lab](https://cms.mit.edu/mit-overseer-observer-mod-starcraft-2)). | Mechanical speed. Fog of war as a source of viewer interest. |

YouTube Shorts accepts videos up to [three minutes](https://support.google.com/youtube/answer/15424877?hl=en),
which is the 180 s bound on a clip in spec WP7.

### D.71.2 Evidence for the qualities Q1–Q10

**Evidence grades:** **A**, measurement of audience behavior. **B**, developer
statement, qualitative study, trade press or player guide. A quality with fewer
than three independent cases is labeled **hypothesis**.

| Quality | Grade | Evidence |
|---|---|---|
| Q1 | B, hypothesis: 1 case | StarCraft viewers valued comebacks, long back-and-forth games and information released gradually ([Cheung & Huang 2011](https://jeffhuang.com/papers/StarcraftSpectator_CHI11.pdf)). |
| Q2 | B, hypothesis: 1 case | Cheung & Huang recommend deciding when information appears over showing as much as possible at once. |
| Q3 | B, 3 cases | StarCraft II limited unit types. Hearthstone was reported as easy to follow. Chess broadcasts reduce a position to [one bar](https://lichess.org/forum/redirect/post/FMkmT8At), although some viewers dislike it. |
| Q4 | B, hypothesis: 1 case | StarCraft II's production display. |
| Q5 | B, 3 cases | Hearthstone's team moved toward randomness that is [followed by a skilled response](https://kotaku.com/hearthstones-randomness-can-be-tough-for-pros-to-swallo-1823835943). Teamfight Tactics includes chance. Marvel Snap combines hidden choices. |
| Q6 | B, 3 cases | Teamfight Tactics, Auto Chess and Marvel Snap. |
| Q7 | A for motive | Social and emotional motives were associated with hours watched in a self-report survey of 1,097 Twitch users ([Sjöblom & Hamari 2017](https://doi.org/10.1016/j.chb.2016.10.019)). |
| Q8 | ratified under S11 | In an online study of 81 people, viewers had [mixed feelings](https://umtl.cs.uni-saarland.de/paper_preprints/Lessel-StreamersHell.pdf) about influencing a stream, which supports a default of off. |
| Q9 | B, hypothesis: 2 cases | Hearthstone has [compilation channels](https://outof.games/comments/35816). Balatro's viewers [reacted loudly to very large scores](https://www.thumbsticks.com/poker-pixels-and-persuasion-the-marketing-bets-behind-balatro/). |
| Q10 | B, 3 cases | Balatro had a free demo, Teamfight Tactics launched inside an existing client, and Auto Chess was a mod inside Dota 2. |

**Limits.** These games were chosen because they succeeded, so the list
describes shared features and does not establish causes. No source found gives
a reliable method for viral spread.

### D.71.3 Playtest interval

With 20 people and 16 correct, the Wilson 95% confidence interval is 58–92%
(re-computed when Rev 6 was added). A single session of this size is weak
evidence.

### D.71.4 The lookahead cheat

The established defense against a client that waits for opponents' moves is to
commit to a hidden value first and reveal it after all commitments arrive
([Baughman, Liberatore & Levine 2007](https://courses.cs.duke.edu/compsci512/spring14/15-744/S07/papers/p1-baughman.pdf)).
[Bicorn](https://eprint.iacr.org/2023/221.pdf) describes the commit, reveal and
recover family R-PS8 sketches, and shows that a withheld salt can bias a seed
derived from all salts.

### D.71.5 The cancel option's value (model estimate)

If the value of playing over passing is normal with a mean of one standard
deviation, cancelling whenever the value is negative adds `φ(1) − (1 − Φ(1)) =
0.083` of the mean and is used `1 − Φ(1) = 0.159` of the time. A model, not a
measurement: no bed measures the distribution of a card's value against a pass.

### D.71.6 Arithmetic re-checked when Rev 6 was added

Reproduces: the time-budget table (e.g. (1,800/8 − 45)/3 = 60 s), the score
example (0.5^(5/6) = 0.56, 0.5^(5/8) = 0.65, 0.5^(7/8) = 0.55), the 16-bit hex
radius (3·147·148 + 1 = 65,269 ≤ 65,536), the clip lengths, and the reveal sizes
(37 and 31 bytes). Does not reproduce: "a match covers 2,100–3,900 years";
30–45 min of 123–195 s rounds at 150–300 simulated years per round gives about
2,200–4,150 years. Corrected: "an 18-seat map at radius 8 has 217 hexes" — an
18-seat galaxy keeps 61 hexes (`src/galaxy.rs`, test-pinned); the conclusion that
16 bits suffice for a hex still holds. Corrected: the 2.5 yr/s default was
attributed to `galaxy.rs`, which does not contain it; it is the T-24 throughput
floor in `AGENTS.md`.

### D.71.7 Change history

**Rev 5 → Rev 6** (the author's rulings, 2026-12-29)

| Rev 5 item | Disposition |
|---|---|
| Weighted geometric mean | Ratified. |
| R-PS14, tree value formulas | The raw value is the tree's objective in cmd §6. Narrowed to the four objectives given in words. |
| R-PS15, minimum ratio | Resolved: none. Ratios are in [0.0, 1.0], and an objective that is zero for every empire is left out. |
| R-PS16, time allowance | Narrowed to players. The game never waits for spectators. |
| Re-running the simulation for reverse playback | Removed. A slow viewer uses no extra packets or simulation time. |

**Rev 4 → Rev 5**

| Rev 4 item | Disposition |
|---|---|
| WP2 search for a standing measure | Replaced by the author's formula over the six tree metrics. |
| R-PS4, simulation speed | Resolved: 2.5 years per second is the default, and each viewer controls playback. |
| Shared speed schedule for all clients | Rejected. Netcode limits rule out a shared clock. |
| Skip control | Extended to fast forward, slow, fast reverse and slow reverse. |

**Rev 3 → Rev 4**

| Rev 3 item | Disposition |
|---|---|
| R-PS10, skip control | Ratified. |
| R-PS11, own earlier cards in the lock check | Ratified: assumed to succeed. |
| R-PS12, cost of a failed card | Ratified: actions spent, minerals not. |
| R-PS13, reserved minerals | Ratified: Doctrine can hold minerals for future use, including new cards. Graceful degradation is required and is specified elsewhere. |

**Rev 2 → Rev 3**

| Rev 2 item | Disposition |
|---|---|
| All cards and their order lock together | Ratified. |
| Hidden new cards defined by presentation | Corrected. Transmission is the reveal, and the card step is not. |
| Steps 2 and 3 hidden during step 1; staged reveals | Removed. |
| R-PS3, highlight layout | Resolved: all at once. |
| R-PS5, legality | Resolved: at lock and again at step start. |
| R-PS4 speed range | Source correction, not a ruling: used the 2.5 years per second figure, attributed to `galaxy.rs` (see §D.71.6). |

**Rev 1 → Rev 2** (Rev 1 was titled `Hyades_spectator_experience.md`)

| Rev 1 item | Disposition |
|---|---|
| Scope limited to spectators | Extended to players and spectators. |
| Unequal information (Q2, light-lag as hidden threat) | Removed. Q2 applies to presentation. |
| Audience votes on orders (Q8, WP9) | Removed. Presentation effects by consent (S11). |
| G4, G7 | Defined; closed. |
| WP2 win-chance estimator | Replaced by a standing indicator found by iteration. |
| WP3 suspense and surprise metrics | Rejected and removed, with its definition and the studies based on it. |
| WP5 reveal ordered by the engine; R-SP3 to R-SP6 | Rejected. Replaced by three card steps in player order. |
| WP6 automatic camera | Rejected. Replaced by pings and viewer control. |
| WP7 durations | Recalculated from card-step length. |
| WP8 viewer tests | Moved to spec §6 as human work. |
| R-SP1, R-SP2, R-SP7, R-SP8 | Withdrawn with their packages. |

**Adding Rev 6 to `docs/`** (not a ruling): the fire events were renamed to the
warfare spec's terms (`EngagementStarted`/`EngagementResolved`/`ShipWrecked`/
`ShipEscaped` → `EncounterBegan`/`EncounterEnded`/`HullWrecked`/`HullWithdrew`);
the evidence, history and arithmetic moved here; R-PS14 was narrowed by citing
trees §2.3; R-PS18–R-PS22 and five cross-spec conflicts (spec §10) were recorded.

### D.71.8 The round's working values before R-PS18

Superseded on 2026-12-30 by the author's four-phase round (spec §5 WP5). Rev 6
derived the simulated length of a card step from wall time: a run of 20–40 s per
step, a card step of 26–50 s, three steps in 78–150 s, a round of 123–195 s, and
9–22 rounds in a 30–45 min match (all estimates from placeholders). At 2.5 yr/s
that is 50–100 simulated years per step and 150–300 per round. Its budget formula
was `(match seconds ÷ rounds − planning) ÷ 3` seconds per card step.

What it was wrong about: it filled the whole round with card steps, so it had no
phase without a card, and it disagreed with the 400-year round and with the 180 s
floor in sessions §4.3.1. The ruling fixes the length in simulated years, and wall
time follows from it: 100 yr ÷ 2.5 yr/s = 40 s per phase; 4 × 40 s + 3 × (6–10 s)
of highlight = 178–190 s; plus 45 s of planning = 223–235 s.

### D.71.9 The replay's opening rate before the C-2 ruling

Superseded on 2026-12-30 by the author's ruling that a live match, a replay and a
demo all open at 2.5 yr/s (spec §10 C-2). Interface §4 opened a replay at a rate
that played it through in 60 seconds (*placeholder*), or slower, so that a hull at
light speed crossed no more than `OPENING_SCREEN_SPEED` = 240 screen pixels a
second at the opening zoom (T-184, *proposed*): 4 pixels a frame at 60 frames a
second. Before T-184 `palette` and `forge` opened on a fight at 10 and 13 yr/s;
T-184 lowered them to 0.070 and 0.30 yr/s (§D.65).

What the ruling does to those two demos, from the zooms in §D.65 (3,450 and 789
pixels a light year): at 2.5 yr/s a hull at light speed crosses 144 and 33 pixels
a frame at 60 frames a second (upper bounds, since no hull flies faster). Played
whole, they last 4 and 5.3 minutes (exact, from 600 and 800 years), and a 4,000-year match lasts 26.7 minutes (exact).
Measured once the rate was built (#458): a scratch script, not landed, ran each
full demo through the shipped modules and played it from its start for 10 s of
wall time, or to its end, at 60 frames a second and the opening zoom (960 × 600),
following every hull glyph on screen in the tactical mode from frame to frame.

| demo | lasts at 2.5 yr/s | hull motion a frame, p99 (99th percentile) | largest |
|---|---|---|---|
| `expansion` | 160 s | 2.0 px | 2.8 px |
| `beams` | 1.2 s | 60.0 px | 68.0 px |
| `palette` | 240 s | 24.1 px | 64.5 px |
| `forge` | 320 s | 18.9 px | 23.4 px |
| `sentries` | 1.2 s | 60.0 px | 62.8 px |

The durations are exact (span ÷ 2.5); the motions are estimates from one run of
one window each, and glyph positions are rounded to the tactical mode's pixel.
`beams` and `sentries` record 3 years, so each ends 1.2 s after it starts, and
`palette`'s densely recorded first year passes in 0.4 s. At the menu's ×1/64
(0.039 yr/s) the two 3-year demos last 77 s; the author chose that opening for
them on 2026-12-30.
