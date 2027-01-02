//! **The tactical mode** (`docs/Hyades_interface.md` §6): every entity at its
//! position, as a glyph of its Design in its seat's and Doctrine's colors,
//! with the simulation's state in colors that are not on the palette.
//!
//! Drawn into a coarse framebuffer — one tactical pixel is [`PIXEL`] screen
//! pixels — that the shell scales up without smoothing.
//!
//! Rendering is two steps so the invariant can be tested apart from the
//! pixels: [`plan`] lays out one [`Op`] per world and per hull at its
//! projected position, and [`paint`] draws them.

use crate::camera::{Camera, Lod};
use crate::color::{mix, Rgb};
use crate::glyph::{self, glyph, role_mark, Family, Glyph, Size};
use crate::palette::{Palette, Status, PEOPLE};
use crate::raster::Raster;
use crate::replay::{Hull, Replay, View};
use std::collections::BTreeMap;

/// Screen pixels per tactical pixel.
pub const PIXEL: f64 = 2.0;
/// A drive at or above this acceleration, ly/yr² (about 1 g), draws hot.
pub const HOT_ACCEL: f64 = 1.0;
/// Hexes narrower than this many tactical pixels are not drawn: the grid
/// would be a fill.
pub const MIN_HEX_PX: f64 = 6.0;
/// Tactical pixels of a holding's bar per whole Band (proposed, R-UI4).
pub const BAR_PX_PER_BAND: f64 = 2.0;
/// A holding's tallest bar, tactical pixels: Band V.
pub const BAR_MAX: u8 = 10;

/// Tactical pixels past a glyph's half body where its place's first count
/// starts: clear of the ears, the hit ring and the selection brackets, so a
/// hit never covers a digit.
pub const COUNT_OFFSET_PX: i64 = 6;
/// Tactical pixels between the on-role count and the retreating count.
pub const COUNT_GAP_PX: i64 = 2;
/// Tactical pixels one digit of a count advances: three wide and one clear.
pub const DIGIT_PX: i64 = 4;
/// The digits a place's footprint leaves room for in each of its two counts
/// (proposed, R-UI4): a place of a hundred hulls or more on its role, or
/// heading home, draws a count up to four pixels past its footprint.
pub const COUNT_ROOM_DIGITS: i64 = 2;

/// A marker's side, tactical pixels: larger for more hulls.
pub fn marker_px(count: usize) -> i64 {
    match count {
        0..=1 => 3,
        2..=9 => 5,
        10..=99 => 7,
        _ => 9,
    }
}

/// **A holding's bar height** from its Band reading on the cost ladder:
/// [`BAR_PX_PER_BAND`] per Band, at least one pixel for anything held — a
/// trace below Band Empty reads negative — and none for nothing.
pub fn bar_height(band: Option<f64>) -> u8 {
    match band {
        None => 0,
        Some(b) => (b * BAR_PX_PER_BAND).round().clamp(1.0, BAR_MAX as f64) as u8,
    }
}

/// Something the viewer can select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    World(u32),
    Hull(u64),
}

/// What a hull's glyph is built from: hull code, Design class, armed with
/// beams, armed with tubes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GlyphKey {
    pub hull: usize,
    pub design: usize,
    pub beams: bool,
    pub tubes: bool,
}

// Most ops in a plan are hulls, so boxing the large variant would add an
// allocation per hull and save no memory.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    World {
        id: u32,
        /// Screen position, pixels.
        s: [f64; 2],
        /// The tactical pixel `s` falls in.
        at: [i64; 2],
        r: f64,
        /// The owning seat's color, or the dim world color.
        color: Rgb,
        /// A homeworld's ring.
        ring: Option<Rgb>,
        /// Every seat's holding here: its color and one bar height per
        /// material on the books ([`bar_height`]). Empty at the galaxy level.
        holdings: Vec<(Rgb, [u8; 8])>,
        selected: bool,
    },
    Hull {
        id: u64,
        s: [f64; 2],
        /// The tactical pixel the hull stands in, where its glyph is drawn.
        at: [i64; 2],
        /// Hulls this glyph stands for: its stack's size on the stack's
        /// lowest id, 0 on the others, which are not drawn.
        count: u32,
        /// The ids of the hulls this glyph stands for, on the drawn one.
        members: Vec<u64>,
        /// On the glyph drawn on top in its place, the ids of every hull in
        /// the place when there is more than one; empty otherwise.
        place: Vec<u64>,
        /// The place this hull is in, as the index among the plan's hulls of
        /// the place's first hull: one value on every hull of a place.
        site: usize,
        /// On the glyph drawn on top in its place, the place's counts drawn
        /// beside it (T-172): hulls still on their role, and hulls heading
        /// home off it. A wreck is in neither.
        counts: (u32, u32),
        /// Drawn as a marker, a square in the seat's color sized by count: one
        /// owner's hulls in one place at the galaxy level.
        marker: bool,
        /// **Drawn as one dim pixel**: a scout, or an unladen, unarmed hull of
        /// the Systems or Contact family — traffic, kept out of the way. An
        /// armed hull is never quiet: a picket of the Contact family is what a
        /// fight is made of (ruling 18).
        quiet: bool,
        /// Where it is drawn among overlapping glyphs: higher on top. See
        /// [`display_order`].
        order: u64,
        key: GlyphKey,
        /// On a wreck, how much of its glyph still shows: 1 at the instant,
        /// 0 a pinpoint ([`wreck_glyph_share`]). `None` on a standing hull.
        wreck: Option<f64>,
        /// The seat's color, or the wreck color.
        outline: Rgb,
        /// The outline's color, dimmed toward the ground.
        inner: Rgb,
        /// The Doctrine role's accent.
        core: Rgb,
        /// The role's 3×3 mark ([`role_mark`]), drawn at the glyph's pip.
        mark: Option<[bool; 9]>,
        marks: Rgb,
        /// The drive vector's far end and color.
        vector: Option<([i64; 2], Rgb)>,
        /// Share of structure lost, 0 to 1.
        damage: f64,
        hit: bool,
        laden: bool,
        /// What the hold carries, kt, by material and then people
        /// ([`PEOPLE`]): the glyph's fill is striped in these shares.
        cargo: [f64; 9],
        selected: bool,
    },
}

/// Everything a frame of either mode is drawn from.
pub struct Scene<'a> {
    pub replay: &'a Replay,
    pub view: &'a View,
    pub camera: &'a Camera,
    pub palette: &'a Palette,
    pub selected: Option<Pick>,
    /// Years of game time per second of wall time, the playback's rate as a
    /// magnitude: what a wreck's fade is timed against.
    pub rate: f64,
}

/// **Wall-clock seconds a wreck's glyph takes to fade to a pinpoint**
/// (the author's ruling, T-158).
pub const WRECK_FADE_SECONDS: f64 = 0.25;

/// **How much of a wreck's glyph still shows at `t`**: 1 at the instant it
/// was wrecked, falling to 0 — a pinpoint — [`WRECK_FADE_SECONDS`] of wall
/// time later at playback rate `rate` (years per second). Read from the
/// clock, so playing, rewinding and seeking all show the same fade. A wreck
/// whose time the replay does not carry is a pinpoint.
pub fn wreck_glyph_share(wrecked_at: Option<f64>, t: f64, rate: f64) -> f64 {
    let span = rate.abs() * WRECK_FADE_SECONDS;
    match wrecked_at {
        Some(w) if span > 0.0 => (1.0 - (t - w) / span).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

/// **The tactical pixel a galaxy point is drawn in** (T-160). The galaxy is
/// rounded to pixels at the view's scale, and the pan is a whole number of
/// pixels added to every point alike, so two points keep their pixel offset
/// however the view is panned. Rounding each point's own screen position
/// instead let neighbors less than a pixel apart fall in one pixel or in
/// two as the view moved, and glyphs merged and parted.
pub fn pixel_of(c: &Camera, p: [f64; 3]) -> [i64; 2] {
    let [x, y] = subpixel_of(c, p);
    [x.floor() as i64, y.floor() as i64]
}

/// **Where in tactical pixels a galaxy point falls, to a fraction of one**:
/// on the same lattice as [`pixel_of`] — the galaxy at the view's scale, plus
/// the pan as a whole number of pixels — so a path drawn through it meets the
/// glyph standing there, and a pan moves both alike.
pub fn subpixel_of(c: &Camera, p: [f64; 3]) -> [f64; 2] {
    let k = c.scale / PIXEL;
    let x = p[0] * k - (c.center[0] * k).floor() + (c.width / (2.0 * PIXEL)).floor();
    let y = -p[1] * k - (-c.center[1] * k).floor() + (c.height / (2.0 * PIXEL)).floor();
    [x, y]
}

/// **Which of two overlapping glyphs is drawn on top** (proposed, R-UI4):
/// a live hull over a wreck and a prominent hull over a [quiet](Op::Hull)
/// one; then by role, the fighting roles highest; then the smaller hull over
/// the larger, so both stay visible; then the hull farther from its seat's
/// homeworld, the frontier, over the one nearer home.
pub fn display_order(wrecked: bool, quiet: bool, role: &str, size: Size, from_home_ly: f64) -> u64 {
    let tier = if wrecked {
        0
    } else if quiet {
        1
    } else {
        2
    };
    let role = match role {
        "Scout" => 1,
        "Miner" => 2,
        "Freighter" => 3,
        "Colonizer" => 4,
        "Sentry" => 5,
        "Picket" => 6,
        _ => 0,
    };
    let size = match size {
        Size::General => 0,
        Size::Medium => 1,
        Size::Limited => 2,
    };
    let distance = (from_home_ly.max(0.0) * 16.0).min((1u64 << 48) as f64 - 1.0) as u64;
    (tier << 60) | (role << 56) | (size << 52) | distance
}

/// **A quiet hull** (§6.6): a scout, or an unarmed Systems or Contact hull
/// with nothing aboard. It is drawn faint in both modes.
pub fn is_quiet(r: &Replay, kind: usize, laden: bool, hull: Option<&Hull>) -> bool {
    let code = hull.and_then(|h| r.hulls.get(h.hull)).map_or("", String::as_str);
    let armed = hull.is_some_and(|h| h.beams > 0 || h.tubes > 0);
    r.kinds.get(kind).is_some_and(|k| k == "Scout")
        || (!laden && !armed && matches!(glyph::family(code), Family::Systems | Family::Contact))
}

/// One [`Op`] per world and one per hull in the view, each at its position.
pub fn plan(s: &Scene) -> Vec<Op> {
    let mut ops = plan_worlds(s);
    ops.extend(plan_hulls(s));
    ops
}

/// One [`Op`] per world.
fn plan_worlds(s: &Scene) -> Vec<Op> {
    let (r, f, pal) = (s.replay, &s.replay.frames[s.view.frame], s.palette);
    let screen = |p: [f64; 3]| s.camera.project(p);
    let lod = s.camera.lod();
    let base = match lod {
        Lod::Galaxy => 0.0,
        Lod::Sector => 1.0,
        Lod::System => 2.0,
    };
    let mut ops = Vec::with_capacity(r.planets.len());
    for p in &r.planets {
        let owner = f.owner.get(p.id as usize).copied().flatten();
        let color = owner.map_or(pal.roles.world_dim, |o| pal.seat(o));
        let sp = screen(p.pos);
        let holdings = if lod == Lod::Galaxy {
            Vec::new()
        } else {
            let first = f.holdings.partition_point(|h| h.planet < p.id);
            f.holdings[first..]
                .iter()
                .take_while(|h| h.planet == p.id)
                .map(|h| (pal.seat(h.seat), h.bands.map(bar_height)))
                .collect()
        };
        ops.push(Op::World {
            id: p.id,
            s: sp,
            at: pixel_of(s.camera, p.pos),
            // A colony is a disc in its seat's color, a pixel wider than an
            // unowned world at every level.
            r: base + if owner.is_some() { 1.0 } else { 0.0 } + if p.home { 1.0 } else { 0.0 },
            color,
            ring: if p.home { Some(color) } else { None },
            holdings,
            selected: s.selected == Some(Pick::World(p.id)),
        });
    }
    ops
}

/// One [`Op`] per hull in the view, in the view's order, stacked.
pub fn plan_hulls(s: &Scene) -> Vec<Op> {
    let (r, pal) = (s.replay, s.palette);
    let mut ops = Vec::with_capacity(s.view.hulls.len());
    // A mix runs through OKLab, a cube root and a power per channel, so each
    // seat's dimmed fill is worked out once a plan, not once a hull.
    let mut fills: BTreeMap<usize, Rgb> = BTreeMap::new();
    let wreck_fill = mix(pal.status(Status::Wreck), pal.roles.ground, pal.fill_dim());
    for h in &s.view.hulls {
        let row = &h.row;
        let sp = s.camera.project(row.pos);
        let here = pixel_of(s.camera, row.pos);
        let key =
            GlyphKey { hull: h.hull.hull, design: h.hull.design, beams: h.hull.beams > 0, tubes: h.hull.tubes > 0 };
        let role = r.kinds.get(row.kind).map_or("", String::as_str);
        let code = r.hulls.get(h.hull.hull).map_or("", String::as_str);
        let quiet = !row.wrecked && is_quiet(r, row.kind, h.laden, Some(&h.hull));
        let seat = pal.seat(h.hull.owner);
        let (outline, core, marks) = if row.wrecked {
            (pal.status(Status::Wreck), pal.roles.grid, pal.roles.grid)
        } else {
            (seat, pal.role(role), pal.roles.text_bright)
        };
        let inner = if row.wrecked {
            wreck_fill
        } else {
            *fills.entry(h.hull.owner).or_insert_with(|| mix(seat, pal.roles.ground, pal.fill_dim()))
        };
        let home = r.seats.get(h.hull.owner).and_then(|st| r.planets.get(st.home as usize)).map(|p| p.pos);
        let from_home = home.map_or(0.0, |o| {
            let d = [row.pos[0] - o[0], row.pos[1] - o[1], row.pos[2] - o[2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        });
        let mut cargo = [0.0; 9];
        cargo[..8].copy_from_slice(&row.mix);
        cargo[PEOPLE] = row.settlers;
        ops.push(Op::Hull {
            id: h.hull.id,
            s: sp,
            at: here,
            count: 1,
            members: Vec::new(),
            place: Vec::new(),
            site: 0,
            counts: (0, 0),
            marker: false,
            quiet,
            order: display_order(row.wrecked, quiet, role, glyph::size(code), from_home),
            key,
            wreck: row.wrecked.then(|| wreck_glyph_share(h.hull.wrecked_at, s.view.t, s.rate)),
            outline,
            inner,
            core,
            mark: role_mark(role),
            marks,
            vector: if quiet { None } else { vector(s, h.row, here) },
            damage: row.damage.clamp(0.0, 1.0),
            hit: h.hit,
            laden: h.laden,
            cargo,
            selected: s.selected == Some(Pick::Hull(h.hull.id)),
        });
    }
    stack(&mut ops, s);
    ops
}

/// **A hull's footprint**, tactical pixels about its anchor, inclusive:
/// `[left, top, right, bottom]` of what is drawn for it (§6.4). Below the
/// galaxy level it is the glyph with its damage bar on the left and, for a
/// hull that can carry its place's counts, room for them on the right; at
/// the galaxy level, the largest marker. A quiet hull is its one pixel and
/// the ring about it, so dots in touching pixels are one place however the
/// galaxy rounds to pixels.
pub fn footprint(lod: Lod, size: Size, quiet: bool, wrecked: bool) -> [i64; 4] {
    if quiet {
        return [-1, -1, 1, 1];
    }
    if lod == Lod::Galaxy {
        let h = marker_px(usize::MAX) / 2;
        return [-h, -h, h, h];
    }
    let r = glyph::body_px(size) / 2;
    // Two columns of ears either side, two rows above and below; the
    // damage bar one column left of the ears.
    let (left, edge) = (-(r + 3), r + 2);
    // Two counts of `COUNT_ROOM_DIGITS` digits, as `paint_with` sets them: a
    // digit's last column is one short of the next digit's start, and the
    // second count starts a gap past the column after the first. A wreck is
    // in no count, so it never carries one.
    let digits = COUNT_ROOM_DIGITS * DIGIT_PX - 1;
    let counts = r + COUNT_OFFSET_PX + digits + COUNT_GAP_PX + digits - 1;
    let right = if wrecked { edge } else { counts };
    [left, -edge, right, edge]
}

/// **Places** (§6.4, the author's ruling, T-171): hulls whose
/// [footprints](footprint) overlap on screen are one place, joined
/// transitively. The reach is in tactical pixels, so in light-years it
/// shrinks as the view zooms in — a fight parts into its hulls, a galaxy
/// gathers into clusters — and no count is drawn over another place's glyph
/// or count. Pixels are the galaxy rounded at the view's scale
/// ([`pixel_of`]), so a pan regroups nothing (T-160). Returns, per hull, the
/// index of its place's first hull.
pub fn places(boxes: &[[i64; 4]]) -> Vec<usize> {
    fn root(p: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while p[r] != r {
            r = p[r];
        }
        p[i] = r;
        r
    }
    let mut parent: Vec<usize> = (0..boxes.len()).collect();
    // Two boxes that overlap have their left-top corners less than the
    // widest box apart, so each is checked against the 3×3 cells about it.
    let cw = boxes.iter().map(|b| b[2] - b[0] + 1).max().unwrap_or(1);
    let ch = boxes.iter().map(|b| b[3] - b[1] + 1).max().unwrap_or(1);
    // Only looked up, never walked, so a hash map's order cannot reach the
    // result: the partition, and each place's least index, are the same
    // whichever order cells are visited in.
    let mut cells: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (i, b) in boxes.iter().enumerate() {
        let (cx, cy) = (b[0].div_euclid(cw), b[1].div_euclid(ch));
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &j in cells.get(&(cx + dx, cy + dy)).map_or(&[][..], Vec::as_slice) {
                    let o = &boxes[j];
                    if b[0] <= o[2] && o[0] <= b[2] && b[1] <= o[3] && o[1] <= b[3] {
                        let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
                        parent[ri.max(rj)] = ri.min(rj);
                    }
                }
            }
        }
        cells.entry((cx, cy)).or_default().push(i);
    }
    (0..boxes.len()).map(|i| root(&mut parent, i)).collect()
}

/// **Stacks** (`docs/Hyades_interface.md` §6.4): in one [place](places),
/// hulls with one owner, Design, role, wreck state and quietness are one
/// glyph with a count, carrying the worst damage, any hit, the sum of their
/// cargo and any selection, drawn where its lowest-id hull stands. At the
/// galaxy level a stack is every hull of one owner in a place, drawn as a
/// marker sized by count. Glyphs in one place overlap in [`display_order`];
/// the one on top carries the place's count.
fn stack(ops: &mut [Op], s: &Scene) {
    let lod = s.camera.lod();
    let boxes: Vec<[i64; 4]> = s
        .view
        .hulls
        .iter()
        .zip(ops.iter())
        .map(|(h, op)| {
            let Op::Hull { at, quiet, .. } = op else { unreachable!("the plan's hulls follow its worlds") };
            let size = glyph::size(s.replay.hulls.get(h.hull.hull).map_or("", String::as_str));
            let f = footprint(lod, size, *quiet, h.row.wrecked);
            [at[0] + f[0], at[1] + f[1], at[0] + f[2], at[1] + f[3]]
        })
        .collect();
    let site = places(&boxes);
    // At the galaxy level a group is one owner's armed or unarmed hulls in a
    // place; below it, one owner's hulls of one Design, role, wreck state and
    // quietness.
    // A wreck is never stacked with a live hull, at any level (T-172).
    type Group = (usize, usize, bool, bool, Option<(GlyphKey, usize, bool)>);
    let mut groups: BTreeMap<Group, Vec<usize>> = BTreeMap::new();
    for (i, h) in s.view.hulls.iter().enumerate() {
        let Op::Hull { key, quiet, site: at_site, .. } = &mut ops[i] else { continue };
        *at_site = site[i];
        let kind = (lod != Lod::Galaxy).then_some((*key, h.row.kind, *quiet));
        groups.entry((site[i], h.hull.owner, key.beams || key.tubes, h.row.wrecked, kind)).or_default().push(i);
    }
    let mut places: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for ((place, ..), mut members) in groups {
        members.sort_unstable();
        let (mut damage, mut hit, mut laden, mut selected, mut quiet, mut order) =
            (0.0f64, false, false, false, true, 0);
        let mut cargo = [0.0; 9];
        let mut ids = Vec::with_capacity(members.len());
        for &m in &members {
            if let Op::Hull {
                id,
                damage: d,
                hit: h,
                laden: l,
                selected: sel,
                count,
                quiet: q,
                order: o,
                cargo: c,
                ..
            } = &mut ops[m]
            {
                (damage, hit, laden, selected) = (damage.max(*d), hit | *h, laden | *l, selected | *sel);
                (quiet, order) = (quiet & *q, order.max(*o));
                for k in 0..9 {
                    cargo[k] += c[k];
                }
                *count = 0;
                ids.push(*id);
            }
        }
        let lead = members[0];
        if let Op::Hull {
            count,
            members: mem,
            marker,
            damage: d,
            hit: h,
            laden: l,
            selected: sel,
            quiet: q,
            order: o,
            cargo: c,
            ..
        } = &mut ops[lead]
        {
            (*count, *marker, *d, *h, *l, *sel) =
                (members.len() as u32, lod == Lod::Galaxy, damage, hit, laden, selected);
            (*q, *o, *c) = (quiet, order, cargo);
            *mem = ids;
        }
        places.entry(place).or_default().push(lead);
    }
    let state: BTreeMap<u64, (bool, bool)> =
        s.view.hulls.iter().map(|h| (h.hull.id, (h.row.wrecked, h.row.withdrawing))).collect();
    for leads in places.into_values() {
        // The glyph drawn last, as [`drawing_order`] sorts them.
        let top = *leads.iter().max_by_key(|&&i| (op_order(&ops[i]), op_id(&ops[i]))).unwrap();
        let all: Vec<u64> = leads
            .iter()
            .flat_map(|&i| match &ops[i] {
                Op::Hull { members, .. } => members.clone(),
                Op::World { .. } => Vec::new(),
            })
            .collect();
        let (mut on_role, mut retreating) = (0, 0);
        for id in &all {
            match state.get(id) {
                Some((false, false)) => on_role += 1,
                Some((false, true)) => retreating += 1,
                _ => {}
            }
        }
        if all.len() > 1 {
            if let Op::Hull { place, counts, .. } = &mut ops[top] {
                *place = all;
                *counts = (on_role, retreating);
            }
        }
    }
}

fn op_order(op: &Op) -> u64 {
    match op {
        Op::Hull { order, .. } => *order,
        Op::World { .. } => 0,
    }
}

fn op_id(op: &Op) -> u64 {
    match op {
        Op::Hull { id, .. } => *id,
        Op::World { id, .. } => *id as u64,
    }
}

/// The drive vector: along the velocity, or toward the destination when the
/// hull is burning from rest; longer the faster it goes. Colored by the drive
/// — burning, burning hot, braking — and dim while it coasts.
fn vector(s: &Scene, row: crate::replay::Row, here: [i64; 2]) -> Option<([i64; 2], Rgb)> {
    if !row.in_flight {
        return None;
    }
    let speed = row.vel[0].hypot(row.vel[1]);
    let dir = if speed > 0.0 {
        [row.vel[0] / speed, row.vel[1] / speed]
    } else {
        let to = s.replay.planets.get(row.dest? as usize)?.pos;
        let d = [to[0] - row.pos[0], to[1] - row.pos[1]];
        let n = d[0].hypot(d[1]);
        if n == 0.0 || row.burn == 0 {
            return None;
        }
        [d[0] / n, d[1] / n]
    };
    let color = match row.burn {
        b if b > 0 && row.accel >= HOT_ACCEL => s.palette.status(Status::DriveHot),
        b if b > 0 => s.palette.status(Status::Drive),
        b if b < 0 => s.palette.status(Status::Braking),
        _ => s.palette.roles.grid,
    };
    let len = 3.0 + 6.0 * speed.min(1.0);
    Some(([here[0] + (dir[0] * len).round() as i64, here[1] - (dir[1] * len).round() as i64], color))
}

/// The drawn hull ops (`count ≥ 1`), bottom first in [`display_order`], ties
/// by id.
pub fn drawing_order(ops: &[Op]) -> Vec<usize> {
    let mut drawn: Vec<usize> = (0..ops.len()).filter(|&i| matches!(ops[i], Op::Hull { count: 1.., .. })).collect();
    drawn.sort_by_key(|&i| (op_order(&ops[i]), op_id(&ops[i])));
    drawn
}

/// Draws the hex grid, the [path](crate::paths), the worlds with their
/// holdings, and then the hulls in [`display_order`], with glyphs from
/// `cache` (kept between frames).
pub fn paint_with(s: &Scene, ops: &[Op], r: &mut Raster, cache: &mut GlyphCache) {
    let pal = s.palette;
    r.clear(pal.roles.ground);
    hex_grid(s, r);
    // A path is antialiased: a faint line finer than a pixel, so it moves by
    // less than one and never hides a glyph (T-174). Coordinates are moved
    // half a pixel so integers are pixel centers, as the line takes them.
    let center = |p: [f64; 3]| {
        let q = subpixel_of(s.camera, p);
        [q[0] - 0.5, q[1] - 0.5]
    };
    if let Some(path) = crate::paths::flown(s) {
        for w in path.points.windows(2) {
            r.line_aa(center(w[0].pos), center(w[1].pos), w[0].color, w[0].alpha);
        }
    }
    for op in ops {
        if let Op::World { at, r: rad, color, ring, holdings, selected, .. } = op {
            r.disc(at[0], at[1], *rad, *color);
            if let Some(c) = ring {
                r.circle(at[0], at[1], rad + 2.0, *c);
            }
            bars(r, pal, *at, *rad, holdings);
            if *selected {
                brackets(r, *at, *rad as i64 + 3, pal.status(Status::Selected));
            }
        }
    }
    for i in drawing_order(ops) {
        let Op::Hull {
            at,
            count,
            key,
            outline,
            inner,
            core,
            mark,
            marks,
            vector,
            damage,
            hit,
            laden,
            cargo,
            selected,
            marker,
            quiet,
            wreck,
            counts,
            ..
        } = &ops[i]
        else {
            continue;
        };
        // A wreck fades toward the ground to a pinpoint in the wreck color.
        let share = wreck.unwrap_or(1.0);
        if share <= 0.0 && !*marker {
            r.set(at[0], at[1], *outline);
            if *hit {
                r.circle(at[0], at[1], 3.0, pal.status(Status::Hit));
            }
            if *selected {
                brackets(r, *at, 3, pal.status(Status::Selected));
            }
            continue;
        }
        let fade = |c: Rgb| if share < 1.0 { mix(c, pal.roles.ground, 1.0 - share) } else { c };
        let (outline, inner, core, marks) = (&fade(*outline), &fade(*inner), &fade(*core), &fade(*marks));
        if *quiet {
            r.set(at[0], at[1], *inner);
            if *hit {
                r.circle(at[0], at[1], 3.0, pal.status(Status::Hit));
            }
            if *selected {
                brackets(r, *at, 3, pal.status(Status::Selected));
            }
            continue;
        }
        let armed = key.beams || key.tubes;
        if *marker {
            // Solid for armed hulls, hollow for the rest, as a glyph's body.
            let side = marker_px(*count as usize);
            let h = side / 2;
            for y in -h..=h {
                for x in -h..=h {
                    let edge = x.abs() == h || y.abs() == h;
                    r.set(at[0] + x, at[1] + y, if edge || armed { *outline } else { *inner });
                }
            }
            if *hit {
                r.circle(at[0], at[1], (h + 3) as f64, pal.status(Status::Hit));
            }
            if *selected {
                brackets(r, *at, h + 3, pal.status(Status::Selected));
            }
            continue;
        }
        if let Some((end, c)) = vector {
            r.line(at[0], at[1], end[0], end[1], *c);
        }
        let g = cache.get(s.replay, *key);
        let (gw, ax, ay) = (g.w, g.ax, g.ay);
        r.stamp(&g.outline, gw, ax, ay, at[0], at[1], *outline);
        // The body: solid when armed, hollow otherwise — armed and unarmed
        // read apart before anything else. A hold's cargo stripes the whole
        // body of an unarmed hull and the bottom two rows of an armed one.
        let solid = armed;
        r.stamp(&g.inner, gw, ax, ay, at[0], at[1], if solid { *outline } else { *inner });
        // A wreck's hold is wreckage: it shows in the wreck color, unstriped.
        if *laden && wreck.is_none() {
            let last = (0..g.h).rev().find(|&y| (0..g.w).any(|x| g.inner[y * g.w + x])).unwrap_or(0);
            stripes(r, pal, g, *at, cargo, if solid { last.saturating_sub(1) } else { 0 });
        }
        if let Some(m) = mark {
            let (px, py) = (at[0] + g.pip.0 as i64 - ax as i64, at[1] + g.pip.1 as i64 - ay as i64);
            r.stamp(m, 3, 1, 1, px, py, if solid { pal.roles.ground } else { *core });
        }
        r.stamp(&g.marks, gw, ax, ay, at[0], at[1], *marks);
        let half = ax as i64 - 2;
        if *damage > 0.0 {
            let n = (damage * (2 * half + 1) as f64).ceil() as i64;
            for k in 0..n {
                r.set(at[0] - half - 3, at[1] + half - k, fade(pal.status(Status::Damage)));
            }
        }
        if wreck.is_some() {
            r.set(at[0], at[1], pal.status(Status::Wreck));
        }
        if *hit {
            r.circle(at[0], at[1], (half + 4) as f64, pal.status(Status::Hit));
        }
        if *selected {
            brackets(r, *at, half + 5, pal.status(Status::Selected));
        }
        // The place's counts: hulls on their role, then — in the retreat
        // color — hulls heading home. Wrecks are in neither (T-172).
        let (on_role, retreating) = *counts;
        let mut x = at[0] + half + COUNT_OFFSET_PX;
        if on_role > 1 || (on_role > 0 && retreating > 0) {
            x = r.number(x, at[1] - 2, on_role, pal.roles.text_bright) + COUNT_GAP_PX;
        }
        if retreating > 0 {
            r.number(x, at[1] - 2, retreating, pal.status(Status::Retreat));
        }
    }
}

/// **A hold's composition**: the glyph's body from row `from` down, in
/// vertical stripes, one per material carried, each as wide as its share of
/// the cargo's mass, in book order and then people. A hold whose composition
/// the replay does not carry is filled in the laden color.
fn stripes(r: &mut Raster, pal: &Palette, g: &Glyph, at: [i64; 2], cargo: &[f64; 9], from: usize) {
    let total: f64 = cargo.iter().sum();
    let cols: Vec<usize> = (0..g.w).filter(|&x| (from..g.h).any(|y| g.inner[y * g.w + x])).collect();
    for (k, &x) in cols.iter().enumerate() {
        let color = if total > 0.0 {
            let f = (k as f64 + 0.5) / cols.len() as f64 * total;
            let mut acc = 0.0;
            let m = (0..9).find(|&m| {
                acc += cargo[m];
                cargo[m] > 0.0 && f <= acc
            });
            pal.material(m.unwrap_or_else(|| (0..9).rev().find(|&m| cargo[m] > 0.0).unwrap()))
        } else {
            pal.status(Status::Laden)
        };
        for y in from..g.h {
            if g.inner[y * g.w + x] {
                r.set(at[0] + x as i64 - g.ax as i64, at[1] + y as i64 - g.ay as i64, color);
            }
        }
    }
}

/// **Holdings**: under a world, one group per seat holding there — a base in
/// the seat's color under one vertical bar per material on the books, in book
/// order, each as tall as [`bar_height`] reads its Band. Under, because a
/// hull's count and damage are drawn either side of the place.
fn bars(r: &mut Raster, pal: &Palette, at: [i64; 2], rad: f64, holdings: &[(Rgb, [u8; 8])]) {
    let x0 = at[0] - 4;
    let base = bar_base(at, rad);
    for (g, (seat, heights)) in holdings.iter().enumerate() {
        let x = x0 + 10 * g as i64;
        r.line(x, base, x + 7, base, *seat);
        for (m, &h) in heights.iter().enumerate() {
            for k in 1..=h as i64 {
                r.set(x + m as i64, base - k, pal.material(m));
            }
        }
    }
}

/// The row a world's holding bars stand on: clear of the world and of a
/// General glyph's tag row beneath a hull parked there.
pub fn bar_base(at: [i64; 2], rad: f64) -> i64 {
    at[1] + rad as i64 + 4 + BAR_MAX as i64
}

/// Four corner brackets `d` pixels out from `at`, in the selection color.
fn brackets(r: &mut Raster, at: [i64; 2], d: i64, c: Rgb) {
    for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        let (x, y) = (at[0] + sx * d, at[1] + sy * d);
        r.line(x, y, x - sx * 2, y, c);
        r.line(x, y, x, y - sy * 2, c);
    }
}

/// The center of hex `(i, j)`, ly.
pub fn hex_center(replay: &Replay, (i, j): (i64, i64)) -> [f64; 2] {
    let w = 3f64.sqrt() * replay.meta.hex_side_ly;
    let o = replay.meta.hex_origin;
    [o[0] + i as f64 * w * 3f64.sqrt() / 2.0, o[1] + i as f64 * w / 2.0 + j as f64 * w]
}

/// **The hexes worth drawing**: those a world or a hull stands in at this
/// instant. Empty space draws no grid.
pub fn active_hexes(s: &Scene) -> std::collections::BTreeSet<(i64, i64)> {
    let worlds = s.replay.planets.iter().map(|p| p.pos);
    let hulls = s.view.hulls.iter().map(|h| h.row.pos);
    worlds.chain(hulls).map(|p| s.replay.hex_of(p)).collect()
}

/// **Whether hexes are drawn at all**: a hex at least [`MIN_HEX_PX`]
/// tactical pixels across. Smaller, the grid would be a fill. Both modes ask.
pub fn hexes_shown(s: &Scene) -> bool {
    let side = s.replay.meta.hex_side_ly;
    side > 0.0 && 3f64.sqrt() * side * s.camera.scale / PIXEL >= MIN_HEX_PX
}

/// **A hex's six corners on screen**, screen pixels, in order around it.
pub fn hex_corners(s: &Scene, h: (i64, i64)) -> [[f64; 2]; 6] {
    hex_corners_ly(s.replay, h).map(|p| s.camera.project([p[0], p[1], 0.0]))
}

/// **A hex's six corners in the galaxy**, ly, in order around it.
pub fn hex_corners_ly(replay: &Replay, h: (i64, i64)) -> [[f64; 2]; 6] {
    let side = replay.meta.hex_side_ly;
    let c = hex_center(replay, h);
    std::array::from_fn(|k| {
        let (sin, cos) = (60.0 * k as f64).to_radians().sin_cos();
        [c[0] + side * cos, c[1] + side * sin]
    })
}

/// **Work-years at which a seat's hold on a hex is established** (T-162,
/// proposed): `Band II` works — a kiloton — standing a century.
pub const ESTABLISHED_WORK_YEARS: f64 = 100.0;
/// The faintest seat line, as a share of full brightness (T-162, proposed).
pub const SEAT_LINE_FLOOR: f64 = 0.25;
/// Screen pixels between a hex's nested lines (T-162, proposed).
pub const HEX_LINE_STEP_PX: f64 = 4.0;

/// **One seat's line in a hex** (T-162).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatLine {
    pub seat: usize,
    /// The seat's works in the hex integrated to the instant shown, kt·yr.
    pub work_years: f64,
    /// [`SEAT_LINE_FLOOR`] at no work-years, rising to 1 at
    /// [`ESTABLISHED_WORK_YEARS`].
    pub brightness: f64,
    pub established: bool,
}

/// **What a hex's lines show** (T-162): a line per seat with works standing
/// in it, the seat with the most work-years outermost, and whether a world
/// in it holds `Band IV` works.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HexLines {
    pub seats: Vec<SeatLine>,
    pub band_iv: bool,
}

/// **Every hex's lines at the instant shown** (T-162). Work-years run
/// between the frame shown and the next, so a line brightens smoothly; the
/// seats present and `Band IV` are the frame's.
pub fn hex_lines(s: &Scene) -> BTreeMap<(i64, i64), HexLines> {
    let frames = &s.replay.frames;
    let f = &frames[s.view.frame];
    let next = frames.get(s.view.frame + 1);
    let frac = next.map_or(0.0, |n| if n.t > f.t { ((s.view.t - f.t) / (n.t - f.t)).clamp(0.0, 1.0) } else { 0.0 });
    let mut out: BTreeMap<(i64, i64), HexLines> = BTreeMap::new();
    for w in f.hex_works.iter().filter(|w| w.kt > 0.0) {
        let later = next.and_then(|n| n.hex_works.iter().find(|x| x.hex == w.hex && x.seat == w.seat));
        let work_years = w.work_years + later.map_or(0.0, |l| (l.work_years - w.work_years) * frac);
        let e = out.entry(w.hex).or_default();
        e.band_iv |= w.band_iv;
        let share = (work_years / ESTABLISHED_WORK_YEARS).clamp(0.0, 1.0);
        e.seats.push(SeatLine {
            seat: w.seat,
            work_years,
            brightness: SEAT_LINE_FLOOR + (1.0 - SEAT_LINE_FLOOR) * share,
            established: work_years >= ESTABLISHED_WORK_YEARS,
        });
    }
    for l in out.values_mut() {
        l.seats.sort_by(|a, b| b.work_years.total_cmp(&a.work_years).then(a.seat.cmp(&b.seat)));
    }
    out
}

/// A hex's corners moved `d` toward its center, in the corners' own units —
/// none when the hex is too small to take the inset.
pub fn inset_corners(v: [[f64; 2]; 6], d: f64) -> Option<[[f64; 2]; 6]> {
    let c = [v.iter().map(|p| p[0]).sum::<f64>() / 6.0, v.iter().map(|p| p[1]).sum::<f64>() / 6.0];
    let r = ((v[0][0] - c[0]) * (v[0][0] - c[0]) + (v[0][1] - c[1]) * (v[0][1] - c[1])).sqrt();
    (r > 2.0 * d).then(|| v.map(|p| [p[0] + (c[0] - p[0]) * d / r, p[1] + (c[1] - p[1]) * d / r]))
}

/// The color of a seat's line: the seat's color toward the ground by its
/// brightness, and an established line tinted toward the bright text color.
pub fn seat_line_color(pal: &Palette, l: &SeatLine) -> Rgb {
    let c = mix(pal.roles.ground, pal.seat(l.seat), l.brightness);
    if l.established {
        mix(c, pal.roles.text_bright, ESTABLISHED_TINT)
    } else {
        c
    }
}

/// How far an established seat line is tinted toward the bright text color
/// (T-162, proposed).
pub const ESTABLISHED_TINT: f64 = 0.35;
/// A `Band IV` border's dashes, on and off, in steps along the edge.
pub const BAND_IV_DASH: (usize, usize) = (3, 2);

/// The command view's active hexes (flat-top, a side of `hex_side_ly`, one
/// centered on `hex_origin`), all six edges each.
fn hex_grid(s: &Scene, r: &mut Raster) {
    if !hexes_shown(s) {
        return;
    }
    let pal = s.palette;
    let lines = hex_lines(s);
    let none = HexLines::default();
    let px = |p: [f64; 2]| pixel_of(s.camera, [p[0], p[1], 0.0]);
    for h in active_hexes(s) {
        let corners = hex_corners_ly(s.replay, h);
        let l = lines.get(&h).unwrap_or(&none);
        // The edge: the grid's line, or a dashed bright one where a world
        // holds `Band IV` works.
        let v = corners.map(px);
        for k in 0..6 {
            let (p, q) = (v[k], v[(k + 1) % 6]);
            if l.band_iv {
                dashed(r, p, q, BAND_IV_DASH, pal.roles.text_bright);
            } else {
                r.line(p[0], p[1], q[0], q[1], pal.roles.hex);
            }
        }
        // A line per seat with works here, nested inward.
        for (n, seat) in l.seats.iter().enumerate() {
            let Some(inner) = inset_corners(corners, HEX_LINE_STEP_PX * (n + 1) as f64 / s.camera.scale) else {
                break;
            };
            let v = inner.map(px);
            let c = seat_line_color(pal, seat);
            for k in 0..6 {
                let (p, q) = (v[k], v[(k + 1) % 6]);
                r.line(p[0], p[1], q[0], q[1], c);
            }
        }
    }
}

/// A dashed line from `p` to `q`: `dash.0` pixels on, `dash.1` off.
fn dashed(r: &mut Raster, p: [i64; 2], q: [i64; 2], dash: (usize, usize), c: Rgb) {
    let n = (q[0] - p[0]).abs().max((q[1] - p[1]).abs()).max(1);
    for i in 0..=n {
        if (i as usize) % (dash.0 + dash.1) < dash.0 {
            let f = i as f64 / n as f64;
            let x = p[0] as f64 + (q[0] - p[0]) as f64 * f;
            let y = p[1] as f64 + (q[1] - p[1]) as f64 * f;
            r.set(x.round() as i64, y.round() as i64, c);
        }
    }
}

/// Glyphs by key, built on first use.
#[derive(Default)]
pub struct GlyphCache(BTreeMap<GlyphKey, Glyph>);

impl GlyphCache {
    pub fn get(&mut self, replay: &Replay, k: GlyphKey) -> &Glyph {
        self.0.entry(k).or_insert_with(|| {
            let name = |list: &[String], i: usize| list.get(i).cloned().unwrap_or_default();
            glyph(&name(&replay.hulls, k.hull), &name(&replay.designs, k.design), k.beams as u32, k.tubes as u32)
        })
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::tests::TINY;

    fn paint(s: &Scene, ops: &[Op], r: &mut Raster) {
        paint_with(s, ops, r, &mut GlyphCache::default());
    }

    fn render(s: &Scene, r: &mut Raster) {
        paint(s, &plan(s), r);
    }

    struct Fixture {
        replay: Replay,
        camera: Camera,
        palette: Palette,
    }

    fn fixture() -> Fixture {
        let replay = Replay::from_json(TINY).unwrap();
        let mut camera = Camera::new(320.0, 200.0);
        camera.fit(replay.planets.iter().map(|p| p.pos), 20.0);
        Fixture { replay, camera, palette: Palette::default() }
    }

    fn raster(c: &Camera) -> Raster {
        Raster::new((c.width / PIXEL).ceil() as usize, (c.height / PIXEL).ceil() as usize)
    }

    #[test]
    fn every_world_and_every_hull_is_planned_once_at_its_position() {
        let f = fixture();
        for t in [0.0, 2.5, 7.0, 10.0] {
            let view = f.replay.view_at(t);
            let s = Scene {
                replay: &f.replay,
                view: &view,
                camera: &f.camera,
                palette: &f.palette,
                selected: None,
                rate: 1.0,
            };
            let ops = plan(&s);
            let mut worlds: Vec<u32> = Vec::new();
            let mut hulls: Vec<u64> = Vec::new();
            for op in &ops {
                match op {
                    Op::World { id, at, .. } => {
                        assert_eq!(*at, pixel_of(&f.camera, f.replay.planets[*id as usize].pos));
                        worlds.push(*id);
                    }
                    Op::Hull { id, at, .. } => {
                        let h = view.hulls.iter().find(|h| h.hull.id == *id).expect("a planned hull is in the view");
                        assert_eq!(*at, pixel_of(&f.camera, h.row.pos));
                        hulls.push(*id);
                    }
                }
            }
            assert_eq!(worlds, (0..f.replay.planets.len() as u32).collect::<Vec<_>>(), "t {t}");
            let mut want: Vec<u64> = view.hulls.iter().map(|h| h.hull.id).collect();
            want.sort();
            hulls.sort();
            assert_eq!(hulls, want, "t {t}");
        }
    }

    #[test]
    fn every_planned_entity_leaves_pixels_at_its_position() {
        let f = fixture();
        let view = f.replay.view_at(10.0);
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let mut r = raster(&f.camera);
        let ops = plan(&s);
        paint(&s, &ops, &mut r);
        let ground = f.palette.roles.ground.to_ints();
        for op in &ops {
            let at = match op {
                Op::World { at, .. } | Op::Hull { at, .. } => *at,
            };
            assert_ne!(r.get(at[0], at[1]), Some(ground), "{op:?}");
        }
    }

    #[test]
    fn a_hull_wears_its_seat_on_its_body_and_its_role_at_its_center() {
        let f = fixture();
        let view = f.replay.view_at(0.0);
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let freighter = ops.iter().find(|o| matches!(o, Op::Hull { id: 5, .. })).unwrap();
        let Op::Hull { outline, inner, core, mark, key, laden, .. } = freighter else { unreachable!() };
        assert_eq!(*outline, f.palette.seat(0));
        assert_eq!(*inner, mix(f.palette.seat(0), f.palette.roles.ground, f.palette.fill_dim()));
        assert_eq!(*core, f.palette.role("Freighter"));
        assert_eq!(*mark, role_mark("Freighter"));
        assert_eq!(f.replay.designs[key.design], "Ford");
        assert_eq!(f.replay.hulls[key.hull], "MSV");
        assert!(*laden);
    }

    /// One hull of `id` at the frame of `t`, zoomed so a glyph is drawn whole,
    /// alone in its view, painted; and where it stands.
    fn alone(f: &Fixture, t: f64, id: u64, tweak: impl Fn(&mut crate::replay::HullView)) -> (Raster, [i64; 2]) {
        let mut view = f.replay.view_at(t);
        view.hulls.retain(|h| h.hull.id == id);
        tweak(&mut view.hulls[0]);
        let mut cam = f.camera;
        cam.scale = crate::camera::SYSTEM_PX_PER_LY * 2.0;
        cam.center = [view.hulls[0].row.pos[0], view.hulls[0].row.pos[1]];
        let s = Scene { replay: &f.replay, view: &view, camera: &cam, palette: &f.palette, selected: None, rate: 1.0 };
        let mut r = raster(&cam);
        render(&s, &mut r);
        (r, pixel_of(&cam, view.hulls[0].row.pos))
    }

    /// Hull 6 unarmed and moved onto an LOU, the Offensive family's Limited
    /// hull, so it is drawn as a glyph and not as quiet traffic.
    fn unarmed_lou(h: &mut crate::replay::HullView) {
        (h.hull.beams, h.hull.hull) = (0, 7);
    }

    #[test]
    fn an_armed_body_is_solid_and_an_unarmed_body_hollow() {
        let f = fixture();
        let seat = f.palette.seat(1).to_ints();
        let hollow = mix(f.palette.seat(1), f.palette.roles.ground, f.palette.fill_dim()).to_ints();
        // Hull 6, a picket on an LCV with a beam mount, at t 0: a diamond.
        let (armed, at) = alone(&f, 0.0, 6, |_| {});
        assert_eq!(armed.get(at[0] + 2, at[1]), Some(seat), "solid in the seat's color");
        // Unarmed, it would be quiet traffic on its Contact hull; on an
        // Offensive hull (an LOU triangle) it is a glyph, hollow.
        let (bare, at) = alone(&f, 0.0, 6, unarmed_lou);
        assert_eq!(bare.get(at[0] + 2, at[1] + 2), Some(hollow), "hollow: the seat's color dimmed");
    }

    #[test]
    fn an_armed_hull_carrying_rounds_stays_solid_with_its_cargo_along_the_bottom() {
        let f = fixture();
        let (r, at) = alone(&f, 0.0, 6, |h| {
            h.laden = true;
            h.row.mix[7] = 0.2;
        });
        let rounds = f.palette.material(7).to_ints();
        assert_eq!(r.get(at[0] + 2, at[1]), Some(f.palette.seat(1).to_ints()), "the body stays solid");
        assert_eq!(r.get(at[0], at[1] + 3), Some(rounds), "the diamond's bottom interior row is the cargo");
        assert_ne!(r.get(at[0] + 2, at[1] + 1), Some(rounds), "and only the bottom two rows");
    }

    #[test]
    fn the_role_is_a_mark_at_the_center_and_reads_on_either_body() {
        let f = fixture();
        // An armed picket: an X in the ground color on its solid body.
        let (r, at) = alone(&f, 0.0, 6, |_| {});
        let ground = f.palette.roles.ground.to_ints();
        for (dx, dy) in [(-1, -1), (1, -1), (0, 0), (-1, 1), (1, 1)] {
            assert_eq!(r.get(at[0] + dx, at[1] + dy), Some(ground), "the X at {dx},{dy}");
        }
        assert_eq!(r.get(at[0], at[1] - 1), Some(f.palette.seat(1).to_ints()), "and the body between its arms");
        // Unarmed, the same mark in the role's accent on the hollow body —
        // a pixel low on a triangle, whose interior sits low.
        let (r, at) = alone(&f, 0.0, 6, unarmed_lou);
        assert_eq!(r.get(at[0], at[1] + 1), Some(f.palette.role("Picket").to_ints()));
        assert_eq!(r.get(at[0] - 1, at[1]), Some(f.palette.role("Picket").to_ints()));
    }

    #[test]
    fn at_the_galaxy_level_armed_and_unarmed_hulls_are_separate_markers() {
        let f = fixture();
        let mut view = crowd(&f, 2);
        let mut armed = view.hulls[0];
        (armed.hull.id, armed.row.id, armed.hull.beams) = (400, 400, 1);
        view.hulls.push(armed);
        let cam = galaxy_camera(&f);
        let s = Scene { replay: &f.replay, view: &view, camera: &cam, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let marker_of = |id| {
            ops.iter().find_map(|o| match o {
                Op::Hull { members, count: 1.., marker: true, .. } if members.contains(&id) => Some(members.clone()),
                _ => None,
            })
        };
        assert_eq!(marker_of(400), Some(vec![400]), "the armed hull is its own marker");
        assert!(!marker_of(5).unwrap().contains(&400), "apart from the unarmed Fords");
    }

    #[test]
    fn the_drive_vector_reads_burn_and_points_where_the_hull_goes() {
        let f = fixture();
        let view = f.replay.view_at(0.0);
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        // Hull 5 burns at rest toward world 2, which lies up and to the right.
        let Some(Op::Hull { at, vector: Some((end, color)), .. }) =
            ops.iter().find(|o| matches!(o, Op::Hull { id: 5, .. }))
        else {
            panic!("a burning hull has a vector")
        };
        assert_eq!(*color, f.palette.status(Status::Drive));
        assert!(end[0] > at[0] && end[1] < at[1], "{at:?} → {end:?}");
        let view = f.replay.view_at(10.0);
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        assert!(
            matches!(ops.iter().find(|o| matches!(o, Op::Hull { id: 9, .. })), Some(Op::Hull { vector: None, .. })),
            "a scout burns quietly: no vector"
        );
        // Hull 5 has stopped: no drive, no vector.
        assert!(matches!(
            ops.iter().find(|o| matches!(o, Op::Hull { id: 5, .. })),
            Some(Op::Hull { vector: None, .. })
        ));
    }

    #[test]
    fn a_wreck_is_drawn_in_the_wreck_color_and_a_hit_rings() {
        let f = fixture();
        // Hull 6 is wrecked at 9.5 yr: its whole glyph at the instant.
        let view = f.replay.view_at(9.5);
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let Some(Op::Hull { outline, hit, damage, wreck, .. }) =
            ops.iter().find(|o| matches!(o, Op::Hull { id: 6, .. }))
        else {
            panic!()
        };
        assert_eq!(*outline, f.palette.status(Status::Wreck));
        assert!(*hit);
        assert_eq!(*damage, 1.0);
        assert_eq!(*wreck, Some(1.0));
        let mut r = raster(&f.camera);
        paint(&s, &ops, &mut r);
        assert!(r.count(f.palette.status(Status::Hit)) > 0, "the hit ring is drawn");
        assert!(r.count(f.palette.status(Status::Damage)) > 0, "the damage bar is drawn");
    }

    /// **A wreck fades to a pinpoint in a quarter second of wall time**
    /// (T-158): at 1 yr/s, half faded 0.125 yr after, and one pixel in the
    /// wreck color from 0.25 yr on — whether the clock got there forward or
    /// back.
    #[test]
    fn a_wreck_fades_to_a_pinpoint_after_a_quarter_second() {
        assert_eq!(wreck_glyph_share(Some(9.5), 9.5, 1.0), 1.0);
        assert!((wreck_glyph_share(Some(9.5), 9.625, 1.0) - 0.5).abs() < 1e-12);
        assert_eq!(wreck_glyph_share(Some(9.5), 9.75, 1.0), 0.0);
        assert!((wreck_glyph_share(Some(9.5), 9.5125, 0.1) - 0.5).abs() < 1e-12, "timed in wall seconds");
        assert!((wreck_glyph_share(Some(9.5), 9.5125, -0.1) - 0.5).abs() < 1e-12, "the same rewinding");
        assert_eq!(wreck_glyph_share(None, 9.5, 1.0), 0.0, "no wreck time: a pinpoint");
        assert_eq!(wreck_glyph_share(Some(9.5), 9.5, 0.0), 0.0, "no rate: a pinpoint");

        let f = fixture();
        let wreck = f.palette.status(Status::Wreck);
        let count = |t: f64| {
            let view = f.replay.view_at(t);
            let s = Scene {
                replay: &f.replay,
                view: &view,
                camera: &f.camera,
                palette: &f.palette,
                selected: None,
                rate: 1.0,
            };
            let mut r = raster(&f.camera);
            paint(&s, &plan(&s), &mut r);
            (r.count(wreck), r.count(f.palette.status(Status::Damage)))
        };
        let (whole, bar) = count(9.5);
        let (half, half_bar) = count(9.625);
        let (point, no_bar) = count(9.8);
        assert!(whole > 1 && bar > 0, "the whole glyph: {whole} wreck pixels");
        assert_eq!(
            (half, half_bar),
            (1, 0),
            "half faded: the glyph toward the ground, the pinpoint in the wreck color"
        );
        assert_eq!((point, no_bar), (1, 0), "a pinpoint: one pixel");
    }

    #[test]
    fn the_hex_grid_is_drawn_when_hexes_are_wide_enough_and_not_when_they_are_a_fill() {
        let f = fixture();
        let view = f.replay.view_at(0.0);
        let hex = f.palette.roles.hex;
        let mut cam = f.camera;
        cam.scale = 1.0;
        let s = Scene { replay: &f.replay, view: &view, camera: &cam, palette: &f.palette, selected: None, rate: 1.0 };
        let mut r = raster(&cam);
        paint(&s, &[], &mut r);
        assert!(r.count(hex) > 0, "a 121-ly hex is 60 tactical pixels across");
        cam.scale = MIN_HEX_PX / 121.0;
        let s = Scene { replay: &f.replay, view: &view, camera: &cam, palette: &f.palette, selected: None, rate: 1.0 };
        paint(&s, &[], &mut r);
        assert_eq!(r.count(hex), 0);
    }

    /// **A hex's lines are its seats' work-years** (T-162): one per seat with
    /// works there, the most work-years outermost, brightening from the floor
    /// to full at the established mark and running smoothly between frames;
    /// an established line takes the bright tint; a `Band IV` world dashes
    /// the edge bright.
    #[test]
    fn a_hexs_lines_are_its_seats_work_years() {
        let f = fixture();
        let lines_at = |r: &Replay, t: f64| {
            let view = r.view_at(t);
            let s = Scene { replay: r, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
            hex_lines(&s)
        };
        // At 0 yr nothing has been integrated yet: every seat line is at the floor.
        let first = lines_at(&f.replay, 0.0);
        assert!(!first.is_empty());
        assert!(first.values().flat_map(|l| &l.seats).all(|l| l.work_years == 0.0 && l.brightness == SEAT_LINE_FLOOR));
        // Halfway to the second frame, work-years are halfway to its.
        let mid = lines_at(&f.replay, 5.0);
        for w in f.replay.frames[0].hex_works.iter().filter(|w| w.kt > 0.0) {
            let at10 = f.replay.frames[1].hex_works.iter().find(|x| x.hex == w.hex && x.seat == w.seat).unwrap();
            let l = mid[&w.hex].seats.iter().find(|l| l.seat == w.seat).unwrap();
            assert!((l.work_years - 0.5 * at10.work_years).abs() < 1e-9);
            let share = l.work_years / ESTABLISHED_WORK_YEARS;
            assert!((l.brightness - (SEAT_LINE_FLOOR + (1.0 - SEAT_LINE_FLOOR) * share)).abs() < 1e-12);
        }
        for l in mid.values() {
            assert!(l.seats.windows(2).all(|p| p[0].work_years >= p[1].work_years), "most work-years outermost");
            assert!(!l.band_iv);
        }
        // Established, and Band IV.
        let mut r = f.replay.clone();
        for w in &mut r.frames[0].hex_works {
            w.work_years = 2.0 * ESTABLISHED_WORK_YEARS;
            w.band_iv = true;
        }
        let at = lines_at(&r, 0.0);
        let l = at.values().next().unwrap();
        assert!(l.band_iv && l.seats[0].established && l.seats[0].brightness == 1.0);
        let full = f.palette.seat(l.seats[0].seat);
        let (got, want) =
            (seat_line_color(&f.palette, &l.seats[0]), mix(full, f.palette.roles.text_bright, ESTABLISHED_TINT));
        assert!((got.r - want.r).abs() + (got.g - want.g).abs() + (got.b - want.b).abs() < 1e-6, "{got:?} vs {want:?}");
        let view = r.view_at(0.0);
        let s = Scene { replay: &r, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let mut raster = raster(&f.camera);
        paint(&s, &[], &mut raster);
        assert!(raster.count(f.palette.roles.text_bright) > 0, "the Band IV edge is dashed bright");
        assert!(raster.count(seat_line_color(&f.palette, &l.seats[0])) > 0, "the seat's line is drawn");
    }

    /// **A place counts hulls on their role, and apart from them hulls
    /// heading home; never a wreck** (T-172, the author's ruling). The two
    /// counts are drawn in their own colors, and a galaxy-level marker is
    /// never sized by wrecks.
    #[test]
    fn a_place_counts_hulls_on_their_role_and_retreating_hulls_apart_and_no_wreck() {
        let f = fixture();
        let mut view = f.replay.view_at(0.0);
        let five = *view.hulls.iter().find(|h| h.hull.id == 5).unwrap();
        view.hulls.clear();
        // Four on their role, two heading home, three wrecked, one place.
        for k in 0..9u64 {
            let mut c = five;
            (c.hull.id, c.row.id) = (400 + k, 400 + k);
            c.row.withdrawing = (4..6).contains(&k);
            c.row.wrecked = k >= 6;
            view.hulls.push(c);
        }
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let counts: Vec<(u32, u32)> = ops
            .iter()
            .filter_map(|o| {
                if let Op::Hull { counts, place, .. } = o {
                    (place.len() > 1).then_some(*counts)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(counts, vec![(4, 2)], "four on their role, two heading home, the wrecks in neither");
        let mut r = raster(&f.camera);
        paint(&s, &ops, &mut r);
        assert!(r.count(f.palette.status(Status::Retreat)) > 0, "the retreat count, in its own color");

        // At the galaxy level a marker's size is its live hulls'.
        let mut far = f.camera;
        far.scale = 0.5;
        assert_eq!(far.lod(), Lod::Galaxy);
        let s = Scene { replay: &f.replay, view: &view, camera: &far, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let markers: Vec<(u32, bool)> = ops
            .iter()
            .filter_map(|o| match o {
                Op::Hull { count, wreck, .. } if *count > 0 => Some((*count, wreck.is_some())),
                _ => None,
            })
            .collect();
        assert!(markers.contains(&(6, false)) && markers.contains(&(3, true)), "wrecks stack apart: {markers:?}");
    }

    /// A view with copies of hull 5 at its place: `alike` more of the same
    /// Design, and one built to another.
    fn crowd(f: &Fixture, alike: u64) -> View {
        let mut view = f.replay.view_at(0.0);
        let five = *view.hulls.iter().find(|h| h.hull.id == 5).unwrap();
        for k in 0..alike {
            let mut c = five;
            (c.hull.id, c.row.id, c.row.damage) = (100 + k, 100 + k, 0.1 * k as f64);
            view.hulls.push(c);
        }
        let mut other = five;
        (other.hull.id, other.hull.design) = (200, 4);
        view.hulls.push(other);
        view
    }

    /// **Panning a paused view regroups nothing** (T-160, T-171): places
    /// are footprints overlapping in pixels of the galaxy at the view's
    /// scale, not of the screen, so moving the camera by any amount keeps
    /// every stack's members, its drawn glyph and the drawing order. On a
    /// screen-fixed lattice hulls crossed cell edges as the view moved, and
    /// glyphs flickered in size and order.
    #[test]
    fn panning_keeps_every_stack_and_the_drawing_order() {
        let f = fixture();
        let mut view = f.replay.view_at(0.0);
        let five = *view.hulls.iter().find(|h| h.hull.id == 5).unwrap();
        // A row of alike hulls 8/3 tactical pixels apart: some pairs within
        // a footprint's reach, the row's ends beyond it.
        let cell_ly = 8.0 * PIXEL / f.camera.scale;
        for k in 0..12 {
            let mut c = five;
            (c.hull.id, c.row.id) = (300 + k, 300 + k);
            c.row.pos[0] += k as f64 * cell_ly / 3.0;
            view.hulls.push(c);
        }
        let stacks = |cam: &Camera| {
            let s =
                Scene { replay: &f.replay, view: &view, camera: cam, palette: &f.palette, selected: None, rate: 1.0 };
            let ops = plan(&s);
            let mut groups: Vec<Vec<u64>> = ops
                .iter()
                .filter_map(|o| match o {
                    Op::Hull { id, count: 1.., members, .. } => {
                        Some(if members.is_empty() { vec![*id] } else { members.clone() })
                    }
                    _ => None,
                })
                .collect();
            groups.sort();
            let order: Vec<u64> = drawing_order(&ops).iter().map(|&i| op_id(&ops[i])).collect();
            // Every drawn glyph's pixel, relative to the first: a pan moves
            // them all alike or not at all.
            let at: Vec<[i64; 2]> = drawing_order(&ops)
                .iter()
                .filter_map(|&i| if let Op::Hull { at, .. } = &ops[i] { Some(*at) } else { None })
                .collect();
            let rel: Vec<[i64; 2]> = at.iter().map(|p| [p[0] - at[0][0], p[1] - at[0][1]]).collect();
            (groups, order, rel)
        };
        let base = stacks(&f.camera);
        let pixel_ly = PIXEL / f.camera.scale;
        for step in 1..10 {
            let mut cam = f.camera;
            cam.center[0] += step as f64 * cell_ly / 10.0;
            cam.center[1] -= step as f64 * cell_ly / 7.0;
            assert_eq!(stacks(&cam), base, "panned {step}/10 of a cell");
            // And by fractions of a pixel, where rounding each glyph alone
            // merged and parted glyphs less than a pixel apart.
            let mut cam = f.camera;
            cam.center[0] += step as f64 * pixel_ly / 10.0;
            cam.center[1] += step as f64 * pixel_ly / 9.0;
            assert_eq!(stacks(&cam), base, "panned {step}/10 of a pixel");
        }
    }

    /// **A place is footprints that overlap, joined transitively** (T-171),
    /// and only those: boxes are inclusive, so edges in touching columns are
    /// apart, and moving every box alike keeps the partition.
    #[test]
    fn places_join_overlapping_footprints_transitively_and_only_them() {
        let b = |x: i64| [x, 0, x + 9, 9];
        let boxes = [b(0), b(9), b(18), b(40)];
        let site = places(&boxes);
        assert_eq!(site, vec![0, 0, 0, 3], "0 meets 1, 1 meets 2, 3 stands clear");
        let moved: Vec<[i64; 4]> =
            boxes.iter().map(|v| [v[0] - 1_000_003, v[1] + 77, v[2] - 1_000_003, v[3] + 77]).collect();
        assert_eq!(places(&moved), site);
        assert_eq!(places(&[b(0), b(10)]), vec![0, 1], "adjacent columns do not overlap");
    }

    /// **No count is drawn over another place, at any zoom, and zooming in
    /// only parts places** (T-171, the author's report on `beams`): a lattice
    /// of stack squares put hulls a pixel apart in two places when a square's
    /// edge fell between them, each drawing a count over the other's, and
    /// moved its edges as the view zoomed so places merged and parted.
    #[test]
    fn no_count_is_drawn_over_another_place_and_zooming_in_only_parts_places() {
        let f = fixture();
        let mut view = f.replay.view_at(0.0);
        let five = *view.hulls.iter().find(|h| h.hull.id == 5).unwrap();
        // Alike hulls along a line at widening gaps, some heading home.
        for k in 0..20u64 {
            let mut c = five;
            (c.hull.id, c.row.id) = (300 + k, 300 + k);
            c.row.pos[0] += (k * k) as f64 * 1e-4;
            c.row.pos[1] += (k % 3) as f64 * 3e-4;
            c.row.withdrawing = k % 4 == 0;
            view.hulls.push(c);
        }
        let r = glyph::body_px(glyph::size(&f.replay.hulls[five.hull.hull])) / 2;
        let digits = |n: u32| n.to_string().len() as i64;
        let hit = |a: [i64; 4], b: [i64; 4]| a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3];
        let mut camera = f.camera;
        camera.center = [five.row.pos[0], five.row.pos[1]];
        let mut coarser: Option<BTreeMap<u64, usize>> = None;
        let (mut counted, mut most_counts, mut sizes) = (0, 0, Vec::new());
        for step in 0..14 {
            camera.scale = 100.0 * 2f64.powi(step);
            let s = Scene {
                replay: &f.replay,
                view: &view,
                camera: &camera,
                palette: &f.palette,
                selected: None,
                rate: 1.0,
            };
            let ops = plan(&s);
            let site: BTreeMap<u64, usize> = ops
                .iter()
                .filter_map(|o| if let Op::Hull { id, site, .. } = o { Some((*id, *site)) } else { None })
                .collect();
            // What each drawn glyph covers, and each drawn count.
            let mut glyphs = Vec::new();
            let mut labels = Vec::new();
            for o in &ops {
                let Op::Hull { at, count: 1.., site, counts, quiet: false, .. } = o else { continue };
                let g = footprint(camera.lod(), Size::Medium, false, true);
                glyphs.push((*site, [at[0] + g[0], at[1] + g[1], at[0] + g[2], at[1] + g[3]]));
                let (on, back) = *counts;
                if on > 1 || back > 0 {
                    let x = at[0] + r + COUNT_OFFSET_PX;
                    let mut end = x + DIGIT_PX * digits(on) - 2;
                    if back > 0 {
                        end += 1 + COUNT_GAP_PX + DIGIT_PX * digits(back) - 1;
                    }
                    labels.push((*site, [x, at[1] - 2, end, at[1] + 2]));
                }
            }
            counted += labels.len();
            most_counts = most_counts.max(labels.len());
            sizes.push(site.values().collect::<std::collections::BTreeSet<_>>().len());
            for (a, l) in &labels {
                for (b, g) in glyphs.iter().chain(&labels) {
                    assert!(a == b || !hit(*l, *g), "a count over another place at {} px/ly", camera.scale);
                }
            }
            // Every place at this zoom lies inside one place of the coarser.
            if let Some(c) = &coarser {
                let mut parent: BTreeMap<usize, usize> = BTreeMap::new();
                for (id, p) in &site {
                    assert_eq!(*parent.entry(*p).or_insert(c[id]), c[id], "zooming in joined two places");
                }
            }
            coarser = Some(site);
        }
        assert!(counted > 0 && most_counts > 1, "places drew counts side by side: {most_counts}");
        assert!(sizes[0] < sizes[sizes.len() - 1], "the sweep spans places joined and parted: {sizes:?}");
    }

    #[test]
    fn every_hull_is_drawn_or_counted_in_a_drawn_stack() {
        let f = fixture();
        let view = crowd(&f, 4);
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let total: u32 = ops.iter().map(|o| if let Op::Hull { count, .. } = o { *count } else { 0 }).sum();
        assert_eq!(total as usize, view.hulls.len());
        let lead = |id| {
            ops.iter().find_map(|o| match o {
                Op::Hull { id: i, count, damage, cargo, .. } if *i == id => Some((*count, *damage, *cargo)),
                _ => None,
            })
        };
        let (n, damage, cargo) = lead(5).unwrap();
        assert_eq!(n, 5, "five alike Fords are one glyph");
        assert!((damage - 0.3).abs() < 1e-12, "carrying the worst damage among them");
        assert_eq!(cargo[0], 15.0, "and the cargo of all five");
        assert_eq!(lead(101).unwrap().0, 0, "a stacked hull is not drawn on its own");
        assert_eq!(lead(200).unwrap().0, 1, "the unalike hull is its own glyph");
    }

    #[test]
    fn every_glyph_is_drawn_where_its_hull_stands_and_overlaps_in_display_order() {
        let f = fixture();
        let mut view = f.replay.view_at(0.0);
        let five = *view.hulls.iter().find(|h| h.hull.id == 5).unwrap();
        for d in 0..7 {
            let mut c = five;
            (c.hull.id, c.row.id, c.hull.design) = (300 + d as u64, 300 + d as u64, d);
            view.hulls.push(c);
        }
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        for op in &ops {
            if let Op::Hull { id, at, .. } = op {
                let h = view.hulls.iter().find(|h| h.hull.id == *id).unwrap();
                assert_eq!(*at, pixel_of(&f.camera, h.row.pos), "hull {id} where it stands");
            }
        }
        let here = pixel_of(&f.camera, five.row.pos);
        let order: Vec<usize> = drawing_order(&ops)
            .into_iter()
            .filter(|&i| matches!(&ops[i], Op::Hull { at, .. } if *at == here))
            .collect();
        assert_eq!(order.len(), 8, "the Ford and seven other Designs, one glyph each");
        let orders: Vec<u64> = order.iter().map(|&i| op_order(&ops[i])).collect();
        assert!(orders.windows(2).all(|w| w[0] <= w[1]), "bottom first");
        let top = &ops[*order.last().unwrap()];
        let Op::Hull { place, .. } = top else { unreachable!() };
        assert_eq!(place.len(), 8, "the glyph on top carries the place's count");
        let tops = ops.iter().filter(|o| matches!(o, Op::Hull { place, .. } if !place.is_empty())).count();
        assert_eq!(tops, 1, "one count per place");
    }

    #[test]
    fn the_display_order_puts_the_fight_and_the_frontier_on_top() {
        let o = |w, q, role, size, d| display_order(w, q, role, size, d);
        assert!(o(false, false, "Picket", Size::Medium, 1.0) > o(false, false, "Freighter", Size::Medium, 1.0));
        assert!(o(false, false, "Freighter", Size::Medium, 1.0) > o(false, false, "Miner", Size::Medium, 1.0));
        assert!(o(false, false, "Miner", Size::General, 0.0) > o(false, true, "Picket", Size::Limited, 99.0));
        assert!(o(false, true, "Scout", Size::General, 0.0) > o(true, false, "Picket", Size::Limited, 99.0));
        assert!(o(false, false, "Freighter", Size::Limited, 1.0) > o(false, false, "Freighter", Size::General, 1.0));
        assert!(o(false, false, "Freighter", Size::Medium, 30.0) > o(false, false, "Freighter", Size::Medium, 20.0));
    }

    #[test]
    fn a_scout_and_unladen_traffic_are_one_dim_pixel_and_a_laden_hull_is_a_glyph() {
        let f = fixture();
        let view = f.replay.view_at(10.0);
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let quiet = |id| ops.iter().any(|o| matches!(o, Op::Hull { id: i, quiet: true, .. } if *i == id));
        assert!(quiet(9), "the scout");
        assert!(!quiet(5), "the laden freighter");
        assert!(!quiet(6), "a wreck is not traffic");
        let view0 = f.replay.view_at(0.0);
        let s0 = Scene {
            replay: &f.replay,
            view: &view0,
            camera: &f.camera,
            palette: &f.palette,
            selected: None,
            rate: 1.0,
        };
        assert!(
            plan(&s0).iter().any(|o| matches!(o, Op::Hull { id: 6, quiet: false, .. })),
            "an armed Contact picket, unladen, is not traffic"
        );
        let mut view0 = f.replay.view_at(0.0);
        view0.hulls.iter_mut().find(|h| h.hull.id == 5).unwrap().laden = false;
        let s = Scene {
            replay: &f.replay,
            view: &view0,
            camera: &f.camera,
            palette: &f.palette,
            selected: None,
            rate: 1.0,
        };
        let ops = plan(&s);
        assert!(ops.iter().any(|o| matches!(o, Op::Hull { id: 5, quiet: true, vector: None, .. })), "unladen MSV");
        let mut r = raster(&f.camera);
        paint(&s, &ops, &mut r);
        let at = pixel_of(&f.camera, view0.hulls[0].row.pos);
        let inner = mix(f.palette.seat(0), f.palette.roles.ground, f.palette.fill_dim());
        assert_eq!(r.get(at[0], at[1]), Some(inner.to_ints()), "one pixel in the dimmed seat color");
        // The same hull laden is a glyph: the MSV square's corner is its
        // outline, in the seat's color (clear of the homeworld's ring, which
        // passes 4 pixels out on the axes and not at the corners).
        let mut laden = raster(&f.camera);
        render(&Scene { view: &f.replay.view_at(0.0), ..s }, &mut laden);
        let seat = f.palette.seat(0).to_ints();
        assert_eq!(laden.get(at[0] + 5, at[1] + 5), Some(seat), "laden: the glyph's corner");
        assert_ne!(r.get(at[0] + 5, at[1] + 5), Some(seat), "quiet: no glyph");
    }

    /// **A path is a faint antialiased line, under the glyphs** (T-174): the
    /// selected freighter's path lays partial shades of its drive's color over
    /// the ground — light finer than a pixel — and nothing else draws one.
    #[test]
    fn a_selected_hulls_path_is_drawn_faint_and_antialiased() {
        let f = fixture();
        let view = f.replay.view_at(5.0);
        let at = |selected| {
            let s =
                Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected, rate: 1.0 };
            let ops = plan(&s);
            let mut r = raster(&f.camera);
            paint(&s, &ops, &mut r);
            r
        };
        let (plain, picked) = (at(None), at(Some(Pick::Hull(5))));
        let ground = f.palette.roles.ground.to_ints();
        let changed: Vec<[u8; 3]> = (0..picked.h as i64)
            .flat_map(|y| (0..picked.w as i64).map(move |x| (x, y)))
            .filter(|&(x, y)| picked.get(x, y) != plain.get(x, y) && plain.get(x, y) == Some(ground))
            .map(|(x, y)| picked.get(x, y).unwrap())
            .collect();
        assert!(changed.len() > 10, "the path crosses the ground: {}", changed.len());
        let shades: std::collections::BTreeSet<[u8; 3]> = changed.iter().copied().collect();
        assert!(shades.len() > 3, "antialiased: many shades, not one ink");
        let full = crate::paths::drive_color(&f.palette, 0.0, 0).to_ints();
        assert!(!changed.contains(&full), "faint: never the full color");
    }

    #[test]
    fn a_colony_is_a_disc_in_its_seats_color_wider_than_an_unowned_world() {
        let f = fixture();
        let (v0, v1) = (f.replay.view_at(0.0), f.replay.view_at(10.0));
        let world2 = |view: &View| {
            let s =
                Scene { replay: &f.replay, view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
            plan(&s).into_iter().find_map(|o| match o {
                Op::World { id: 2, r, color, .. } => Some((r, color)),
                _ => None,
            })
        };
        let (r0, c0) = world2(&v0).unwrap();
        let (r1, c1) = world2(&v1).unwrap();
        assert_eq!(c0, f.palette.roles.world_dim, "unowned at t 0");
        assert_eq!(c1, f.palette.seat(0), "P0's colony at t 10");
        assert!(r1 > r0);
    }

    #[test]
    fn a_holding_bar_is_two_pixels_a_band_and_one_for_a_trace() {
        assert_eq!(bar_height(None), 0, "nothing held");
        assert_eq!(bar_height(Some(-0.4)), 1, "a trace below Band Empty still shows");
        assert_eq!(bar_height(Some(2.1)), 4);
        assert_eq!(bar_height(Some(3.25)), 7);
        assert_eq!(bar_height(Some(9.0)), BAR_MAX, "capped at Band V");
    }

    #[test]
    fn a_worlds_holdings_are_drawn_beside_it_one_bar_per_material() {
        let f = fixture();
        let view = f.replay.view_at(0.0);
        let mut cam = f.camera;
        cam.scale = crate::camera::SECTOR_PX_PER_LY * 2.0;
        let s = Scene { replay: &f.replay, view: &view, camera: &cam, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let held = |id| {
            ops.iter().find_map(|o| match o {
                Op::World { id: i, holdings, .. } if *i == id => Some(holdings.clone()),
                _ => None,
            })
        };
        assert_eq!(held(0).unwrap(), vec![(f.palette.seat(0), [4, 4, 7, 0, 0, 0, 0, 0])]);
        assert_eq!(held(2).unwrap(), vec![(f.palette.seat(1), [1, 0, 0, 0, 0, 0, 0, 0])], "a rival's mine");
        let mut r = raster(&cam);
        paint(&s, &ops, &mut r);
        let at = pixel_of(&cam, f.replay.planets[0].pos);
        let Some(Op::World { r: rad, .. }) = ops.iter().find(|o| matches!(o, Op::World { id: 0, .. })) else {
            panic!()
        };
        let (x0, base) = (at[0] - 4, bar_base(at, *rad));
        assert_eq!(r.get(x0 + 2, base - 7), Some(f.palette.material(2).to_ints()), "yellow's bar, seven tall");
        assert_ne!(r.get(x0 + 2, base - 8), Some(f.palette.material(2).to_ints()));
        assert_eq!(r.get(x0, base), Some(f.palette.seat(0).to_ints()), "the base in the holder's color");
        assert!(base - (BAR_MAX as i64) > at[1] + *rad as i64, "the bars clear the world");
        // The galaxy level draws none.
        let s = Scene {
            replay: &f.replay,
            view: &view,
            camera: &galaxy_camera(&f),
            palette: &f.palette,
            selected: None,
            rate: 1.0,
        };
        assert!(plan(&s).iter().all(|o| !matches!(o, Op::World { holdings, .. } if !holdings.is_empty())));
    }

    #[test]
    fn a_laden_glyph_is_striped_in_its_cargos_materials_by_mass() {
        let f = fixture();
        let view = f.replay.view_at(0.0);
        let mut cam = f.camera;
        cam.scale = crate::camera::SECTOR_PX_PER_LY * 2.0;
        cam.center = [0.0, 0.0];
        let s = Scene { replay: &f.replay, view: &view, camera: &cam, palette: &f.palette, selected: None, rate: 1.0 };
        let mut r = raster(&cam);
        render(&s, &mut r);
        let (cyan, yellow) = (r.count(f.palette.material(0)), r.count(f.palette.material(2)));
        assert!(cyan > 0 && yellow > 0, "3 kt of cyan and 1.5 of yellow: {cyan} {yellow}");
        assert!(cyan > yellow, "the larger share is the wider stripe: {cyan} {yellow}");
    }

    #[test]
    fn a_stack_shows_its_count() {
        let f = fixture();
        let (one, many) = (crowd(&f, 0), crowd(&f, 4));
        let text = f.palette.roles.text_bright;
        let mut counts = Vec::new();
        for view in [&one, &many] {
            let s =
                Scene { replay: &f.replay, view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
            let mut r = raster(&f.camera);
            render(&s, &mut r);
            counts.push(r.count(text));
        }
        assert!(counts[1] > counts[0], "the digit 5 is drawn: {counts:?}");
    }

    #[test]
    fn a_selection_is_bracketed() {
        let f = fixture();
        let view = f.replay.view_at(0.0);
        let s = Scene {
            replay: &f.replay,
            view: &view,
            camera: &f.camera,
            palette: &f.palette,
            selected: Some(Pick::Hull(5)),
            rate: 1.0,
        };
        let mut r = raster(&f.camera);
        render(&s, &mut r);
        assert!(r.count(f.palette.status(Status::Selected)) > 0);
    }

    #[test]
    fn glyphs_are_built_once_per_key() {
        let mut cache = GlyphCache::default();
        let k = GlyphKey { hull: 1, design: 7, beams: false, tubes: false };
        let a = cache.get(&Replay::from_json(TINY).unwrap(), k).clone();
        assert_eq!(cache.len(), 1);
        let _ = cache.get(&Replay::from_json(TINY).unwrap(), k);
        assert_eq!(cache.len(), 1);
        assert_eq!(a, glyph("MSV", "Ford", 0, 0));
    }

    #[test]
    fn a_point_lands_in_the_hex_whose_center_is_nearest() {
        let r = Replay::from_json(TINY).unwrap();
        let side = r.meta.hex_side_ly;
        for h in [(0, 0), (1, 0), (0, 1), (-2, 3), (5, -4)] {
            let c = hex_center(&r, h);
            assert_eq!(r.hex_of([c[0], c[1], 0.0]), h, "a center is its own hex");
            for k in 0..6 {
                // Just inside each vertex, still this hex.
                let a = (60.0 * k as f64).to_radians();
                let p = [c[0] + 0.95 * side * a.cos(), c[1] + 0.95 * side * a.sin(), 0.0];
                assert_eq!(r.hex_of(p), h, "{h:?} vertex {k}");
            }
        }
        let a = hex_center(&r, (0, 0));
        let b = hex_center(&r, (1, 0));
        assert!(((b[0] - a[0]).hypot(b[1] - a[1]) - 3f64.sqrt() * side).abs() < 1e-9, "neighbors one width apart");
    }

    #[test]
    fn only_hexes_holding_a_world_or_a_hull_are_active() {
        let f = fixture();
        let view = f.replay.view_at(10.0);
        let s =
            Scene { replay: &f.replay, view: &view, camera: &f.camera, palette: &f.palette, selected: None, rate: 1.0 };
        let active = active_hexes(&s);
        let mut want: std::collections::BTreeSet<(i64, i64)> =
            f.replay.planets.iter().map(|p| f.replay.hex_of(p.pos)).collect();
        want.extend(view.hulls.iter().map(|h| f.replay.hex_of(h.row.pos)));
        assert_eq!(active, want);
        assert!(active.len() <= f.replay.planets.len() + view.hulls.len());
    }

    /// A camera far enough out that the view is a galaxy.
    fn galaxy_camera(f: &Fixture) -> Camera {
        let mut c = f.camera;
        c.scale = crate::camera::SECTOR_PX_PER_LY / 2.0;
        c.center = [10.0, 0.0];
        c
    }

    #[test]
    fn at_the_galaxy_level_one_owners_hulls_in_a_place_are_one_marker() {
        let f = fixture();
        let view = crowd(&f, 4);
        let cam = galaxy_camera(&f);
        let s = Scene { replay: &f.replay, view: &view, camera: &cam, palette: &f.palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let drawn: Vec<&Op> = ops.iter().filter(|o| matches!(o, Op::Hull { count: 1.., .. })).collect();
        let total: u32 = drawn.iter().map(|o| if let Op::Hull { count, .. } = o { *count } else { 0 }).sum();
        assert_eq!(total as usize, view.hulls.len(), "every hull is counted");
        assert!(drawn.iter().all(|o| matches!(o, Op::Hull { marker: true, .. })), "the galaxy draws markers");
        let five = drawn.iter().find(|o| matches!(o, Op::Hull { members, .. } if members.contains(&5))).unwrap();
        let Op::Hull { count, members, .. } = five else { unreachable!() };
        assert_eq!(*count, 6, "the five Fords and the Delta are one owner's cluster");
        assert_eq!(members.len(), 6);
        let mut r = raster(&cam);
        paint(&s, &ops, &mut r);
        assert!(r.count(f.palette.seat(0)) > 0, "the marker is in the seat's color");
    }
}
