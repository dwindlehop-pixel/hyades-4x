//! **The swarm** (`docs/Hyades_interface.md` §7.3): every hull of one replay
//! interval, packed once for a renderer that moves them itself.
//!
//! A 12-seat game has over a hundred thousand hulls on the map. Working out
//! each one's place every frame took most of a phone's frame at six thousand.
//! Between two replay frames a hull follows one cubic Hermite curve
//! ([`crate::replay::hermite`]), so its state at the two ends is all a renderer
//! needs: [`Ship`] carries it, the web shell uploads the list once per
//! interval, and the vertex shader in `web/gpu.js` works out each place from
//! [`Motion`], a few numbers a frame. [`Swarm::lights`] is the same arithmetic
//! on the CPU: the reference, and the fallback without WebGL2.

use crate::juicy::{
    light, linear, streak, Light, CLUSTER_DOT_SPACING, CLUSTER_GAP, CLUSTER_MAX_DOTS, GOLDEN_ANGLE, HULL, PLUME,
    QUIET_HULL, TRAIL_MAX_SHARE, TRAIL_MIN_PX, TRAIL_SHARE, TWEEN_SECONDS,
};
use crate::palette::{Palette, Status};
use crate::replay::{hermite, Hull, Replay, Row};
use crate::tactical::{is_quiet, HOT_ACCEL};
use std::collections::BTreeSet;

/// The colors a ship or its plume is drawn in, by number: each seat's, the
/// retreat color, then coasting, drive, braking and hot drive.
pub const SEAT_TINTS: usize = 18;
const RETREAT: u8 = SEAT_TINTS as u8;
const DRIVES: usize = SEAT_TINTS + 1;
pub const TINTS: usize = DRIVES + 4;
/// [`Ship::kind`]'s flags: a quiet hull; one with a plume; its drive's number,
/// two bits from `DRIVE_SHIFT`; a hull gone by the next frame, which stands
/// where it was last recorded; and a hull after the first of its cluster,
/// whose plume the first one's stands for.
pub const QUIET: u8 = 1;
pub const PLUMED: u8 = 2;
pub const DRIVE_SHIFT: u8 = 2;
pub const HELD: u8 = 16;
pub const FOLLOWS: u8 = 32;
/// Offsets are in this fraction of a hull radius, and a dot's weight in this
/// fraction of a hull.
pub const OFFSET_UNIT: f64 = 1.0 / 64.0;
pub const WEIGHT_UNIT: f64 = 1.0 / 16.0;

/// **One hull over one interval.** `repr(C)`: the web shell hands the list to
/// the GPU as an instance buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Ship {
    /// `x, y` (ly) and `vx, vy` (ly/yr) at the interval's start, and its end.
    pub from: [f32; 4],
    pub to: [f32; 4],
    /// Its light's place off the hull as last shown, and in this layout.
    pub was: [i16; 2],
    pub at: [i16; 2],
    /// Its color's number, its flags, the hulls its dot stands for (none past
    /// the most dots), and when in the interval it is wrecked ([`until`]).
    pub kind: [u8; 4],
}

/// Bytes per [`Ship`].
pub const SHIP_BYTES: usize = std::mem::size_of::<Ship>();

/// **A hit**: a ring about the hull that took it, or about its cluster where
/// stacks open into clusters.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hit {
    /// A ship at the place, and the cluster's middle off it and the radius of
    /// its dots, hull radii.
    ship: Ship,
    middle: [f64; 2],
    reach: f64,
}

/// **What moves between frames**: the camera, the clock within the interval,
/// and how far stacks have slid to their new layout. `repr(C)`, all `f32`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Motion {
    pub center: [f32; 2],
    pub scale: f32,
    /// A hull's light radius, px.
    pub radius: f32,
    /// Years in the interval, and the share of it gone: now, and when the last
    /// frame was drawn.
    pub span: f32,
    pub share: f32,
    pub share_was: f32,
    /// How much of the way from the old layout is still to go; the same last
    /// frame is not kept, so a slide leaves no trail.
    pub keep: f32,
    /// 1 where stacks open into clusters of dots.
    pub spread: f32,
    /// The longest trail, px; 0 when no hull can have moved far enough for one.
    pub trail: f32,
}

/// Floats in a [`Motion`].
pub const MOTION_FLOATS: usize = std::mem::size_of::<Motion>() / 4;

#[derive(Clone, Debug, Default)]
pub struct Swarm {
    /// The frame the interval starts at, its time, and its length.
    frame: usize,
    t: f64,
    span: f64,
    /// Ships with a plume, then the rest.
    pub ships: [Vec<Ship>; 2],
    hits: Vec<Hit>,
    /// Rows of hulls wrecked by the interval's end: from then on they are drawn
    /// one by one, outside the swarm.
    pub wrecks: Vec<usize>,
    /// Every hex a world or a hull stands in at the interval's start.
    pub hexes: BTreeSet<(i64, i64)>,
    /// Each hull's offsets before and in this layout, where either is not
    /// zero, in id order.
    offsets: Vec<Offsets>,
    /// Some offset differs from the one shown before.
    slides: bool,
}

/// A hull's id, and its light's offset before and in a layout.
type Offsets = (u64, [i16; 2], [i16; 2]);
/// A hull as a place sorts it: the course it is on over the interval, its seat
/// and whether it is heading home, and its row.
type Stood = ([u32; 4], (usize, bool), usize);

/// Hulls read in one step, at least: a few milliseconds of a phone's frame.
const STEP_ROWS: usize = 8192;
/// Offsets worked out in one step for each hull read in one: that part costs
/// about a quarter as much a hull.
const OFFSET_STEP: usize = 4;

/// **An interval being packed**, a step at a time: a 12-seat game's hulls take
/// longer than a frame, so the next interval's are packed while this one plays.
#[derive(Clone, Debug)]
pub struct Packing {
    out: Swarm,
    /// A ship per row of the frame, none for a wreck.
    ships: Vec<Option<Ship>>,
    stood: Vec<Stood>,
    /// Rows of hulls hit in the interval before.
    hits: BTreeSet<usize>,
    hex: Option<(i64, i64)>,
    /// Rows read, and rows whose offsets are worked out.
    read: usize,
    placed: usize,
    laid_out: bool,
}

impl Packing {
    /// The interval from `frame` to the next, with nothing packed yet.
    pub fn new(replay: &Replay, frame: usize) -> Packing {
        let f = &replay.frames[frame];
        let span = replay.frames.get(frame + 1).map_or(0.0, |n| n.t - f.t);
        let hexes = replay.planets.iter().map(|p| replay.hex_of(p.pos)).collect();
        Packing {
            out: Swarm { frame, t: f.t, span, hexes, ..Swarm::default() },
            ships: Vec::with_capacity(f.rows.len()),
            stood: Vec::new(),
            hits: BTreeSet::new(),
            hex: None,
            read: 0,
            placed: 0,
            laid_out: false,
        }
    }

    /// **Packs `share` of the interval's hulls further**, whole at 1, and
    /// whether it is done. `before` is the layout shown until this one, with
    /// how much of its own slide will still be to go: each light slides from
    /// there. Without it, and for a hull new to the theater, a light starts at
    /// its place.
    pub fn step(&mut self, replay: &Replay, share: f64, before: Option<(&Swarm, f64)>) -> bool {
        let n = replay.frames[self.out.frame].rows.len();
        let rows = ((n as f64 * share).ceil() as usize).max(STEP_ROWS);
        if self.read < n {
            self.read_rows(replay, rows);
        } else if !self.laid_out {
            self.lay_out_places();
        } else if self.placed < n {
            self.place(replay, rows * OFFSET_STEP, before);
        }
        self.laid_out && self.placed == n
    }

    /// Packs all that is left.
    pub fn finish(mut self, replay: &Replay, before: Option<(&Swarm, f64)>) -> Swarm {
        while !self.step(replay, 1.0, before) {}
        self.out
    }

    fn read_rows(&mut self, replay: &Replay, most: usize) {
        let out = &mut self.out;
        let f = &replay.frames[out.frame];
        let Some(from) = f.rows.get(self.read).map(|r| r.id) else { return };
        // Every list is in id order, so each is walked once beside the rows.
        let mut ends = Walk::new(replay.frames.get(out.frame + 1).map_or(&[], |n| &n.rows), from, |r: &Row| r.id);
        let prev = out.frame.checked_sub(1).map(|i| &replay.frames[i]);
        let mut befores = Walk::new(prev.map_or(&[], |p| &p.rows), from, |r: &Row| r.id);
        let mut table = replay.hull_table.range(from..).peekable();
        for (i, r) in f.rows.iter().enumerate().skip(self.read).take(most) {
            self.read = i + 1;
            while table.next_if(|(id, _)| **id < r.id).is_some() {}
            let hull = table.peek().filter(|(id, _)| **id == r.id).map(|(_, h)| **h);
            let end = ends.at(r.id);
            let here = replay.hex_of(r.pos);
            if self.hex != Some(here) {
                out.hexes.insert(here);
                self.hex = Some(here);
            }
            let wrecked_at = hull.and_then(|h| h.wrecked_at);
            if r.wrecked || wrecked_at.is_some_and(|w| w < f.t + out.span) {
                out.wrecks.push(i);
            }
            if r.wrecked || wrecked_at.is_some_and(|w| w <= f.t) {
                self.ships.push(None);
                continue;
            }
            let hit = befores.at(r.id).is_some_and(|p| r.damage > p.damage);
            let mut ship = ship(replay, r, end, hull);
            ship.kind[3] = wrecked_at.map_or(0, |w| until((w - f.t) / out.span.max(f64::MIN_POSITIVE)));
            if ship.kind[1] & QUIET != 0 {
                if hit {
                    out.hits.push(Hit { ship, middle: [0.0, 0.0], reach: 1.0 });
                }
            } else {
                if hit {
                    self.hits.insert(i);
                }
                let course = [ship.from[0], ship.from[1], ship.to[0], ship.to[1]].map(f32::to_bits);
                self.stood.push((course, (hull.map_or(0, |h| h.owner), r.withdrawing), i));
            }
            self.ships.push(Some(ship));
        }
    }

    /// One place after another, in it one side after another, in id order.
    fn lay_out_places(&mut self) {
        self.stood.sort_unstable();
        for place in self.stood.chunk_by(|a, b| a.0 == b.0) {
            self.out.lay_out(place, &self.hits, &mut self.ships);
        }
        let plumed = self.ships.iter().flatten().filter(|s| s.kind[1] & PLUMED != 0).count();
        self.out.ships = [plumed, self.ships.len() - plumed].map(Vec::with_capacity);
        self.laid_out = true;
    }

    /// Sets where each light slides from, and sorts the ships by plume.
    fn place(&mut self, replay: &Replay, most: usize, before: Option<(&Swarm, f64)>) {
        let out = &mut self.out;
        let rows = &replay.frames[out.frame].rows;
        let Some(from) = rows.get(self.placed).map(|r| r.id) else { return };
        let mut shown = Walk::new(before.map_or(&[], |(b, _)| &b.offsets), from, |o: &Offsets| o.0);
        let mut there = Walk::new(before.map_or(&[], |(b, _)| &replay.frames[b.frame].rows), from, |r: &Row| r.id);
        let left = before.map_or(0.0, |(_, keep)| keep);
        for (r, s) in rows.iter().zip(&self.ships).skip(self.placed).take(most) {
            self.placed += 1;
            let Some(mut s) = *s else { continue };
            s.was = match (shown.at(r.id), there.at(r.id)) {
                (Some(o), _) => [0, 1].map(|c| (o.2[c] as f64 + (o.1[c] - o.2[c]) as f64 * left).round() as i16),
                (None, Some(_)) => [0, 0],
                (None, None) => s.at,
            };
            if s.was != [0, 0] || s.at != [0, 0] {
                out.offsets.push((r.id, s.was, s.at));
                out.slides |= s.was != s.at;
            }
            out.ships[(s.kind[1] & PLUMED == 0) as usize].push(s);
        }
    }

    /// The frame the interval starts at.
    pub fn frame(&self) -> usize {
        self.out.frame
    }

    /// What is packed, once it is done.
    pub fn swarm(&self) -> &Swarm {
        &self.out
    }
}

impl Swarm {
    /// **Lays out one place**: each seat's hulls a sunflower spiral of dots in
    /// id order, and where seats share the place, each spiral to its own side.
    fn lay_out(&mut self, place: &[Stood], hits: &BTreeSet<usize>, ships: &mut [Option<Ship>]) {
        let radius = |n: usize| CLUSTER_DOT_SPACING * (n.min(CLUSTER_MAX_DOTS) as f64).sqrt();
        let sides: Vec<&[Stood]> = place.chunk_by(|a, b| a.1 == b.1).collect();
        let widest = sides.iter().map(|m| radius(m.len())).fold(0.0, f64::max);
        let m = sides.len();
        let apart = if m > 1 { (widest + CLUSTER_GAP) / (std::f64::consts::PI / m as f64).sin() } else { 0.0 };
        for (k, members) in sides.iter().enumerate() {
            let (sin, cos) = (std::f64::consts::TAU * k as f64 / m as f64).sin_cos();
            let (n, middle) = (members.len(), [apart * cos, apart * sin]);
            let dots = n.min(CLUSTER_MAX_DOTS);
            let weight = (n as f64 / dots as f64 / WEIGHT_UNIT).round().min(255.0) as u8;
            for (d, &(.., i)) in members.iter().enumerate() {
                let Some(s) = &mut ships[i] else { continue };
                let (sin, cos) = (GOLDEN_ANGLE * d as f64).sin_cos();
                let r = CLUSTER_DOT_SPACING * (d as f64).sqrt();
                let dot = d < dots;
                let at = if dot { [middle[0] + r * cos, middle[1] + r * sin] } else { middle };
                s.at = at.map(|v| (v / OFFSET_UNIT).round() as i16);
                s.kind[2] = if dot { weight } else { 0 };
                if d > 0 {
                    s.kind[1] |= FOLLOWS;
                }
            }
            if members.iter().any(|(.., i)| hits.contains(i)) {
                self.hits.extend(ships[members[0].2].map(|ship| Hit { ship, middle, reach: radius(n) }));
            }
        }
    }

    /// Whether this is the interval the clock is in at `t`, whole: the last
    /// frame's interval grows when a live run's next frame arrives.
    pub fn covers(&self, replay: &Replay, t: f64) -> bool {
        let i = replay.frame_at(t);
        !self.hexes.is_empty() && self.frame == i && (self.span > 0.0) == (i + 1 < replay.frames.len())
    }

    /// The share of the interval gone at `t`.
    pub fn share(&self, t: f64) -> f64 {
        if self.span > 0.0 {
            (t - self.t) / self.span
        } else {
            0.0
        }
    }

    pub fn span(&self) -> f64 {
        self.span
    }

    /// Whether any light is still sliding, with `keep` of the way to go.
    pub fn sliding(&self, keep: f64) -> bool {
        self.slides && keep > 0.0
    }

    /// The ring about each hit: its middle and the radius of what it is about,
    /// juicy px.
    pub fn rings<'a>(&'a self, m: &'a Motion, size: [f64; 2]) -> impl Iterator<Item = ([f64; 2], f64)> + 'a {
        let k = (m.spread * m.radius) as f64;
        self.hits.iter().map(move |h| {
            let (p, _) = Ship { at: [0, 0], was: [0, 0], ..h.ship }.place(m, m.share as f64, size);
            ([p[0] + k * h.middle[0], p[1] + k * h.middle[1]], if k > 0.0 { k * h.reach } else { m.radius as f64 })
        })
    }

    /// **Every ship's lights, worked out here**: what the vertex shaders in
    /// `web/gpu.js` draw.
    pub fn lights(&self, m: &Motion, tints: &[[f32; 3]; TINTS], size: [f64; 2], out: &mut Vec<Light>) {
        let (r, clustered) = (m.radius as f64, m.spread > 0.0);
        let on = |p: [f64; 2], margin: f64| {
            p[0] > -margin && p[1] > -margin && p[0] < size[0] + margin && p[1] < size[1] + margin
        };
        for (s, plumed) in self.ships.iter().zip([true, false]).flat_map(|(part, p)| part.iter().map(move |s| (s, p))) {
            if s.kind[3] > 0 && until(m.share as f64) >= s.kind[3] {
                continue;
            }
            let (p, v) = s.place(m, m.share as f64, size);
            let k = if s.kind[1] & QUIET != 0 { QUIET_HULL } else { HULL };
            let weight = if clustered { s.kind[2] as f32 * WEIGHT_UNIT as f32 } else { 1.0 };
            let color = tints[s.kind[0] as usize].map(|c| c * k * weight);
            if weight > 0.0 && on(p, 4.0 * r) {
                out.push(light(p[0], p[1], r, color, 1.0));
            }
            if m.trail > 0.0 && weight > 0.0 {
                let (then, _) = s.place(m, m.share_was as f64, size);
                let len = (then[0] - p[0]).hypot(then[1] - p[1]);
                if len > TRAIL_MIN_PX && len <= m.trail as f64 {
                    streak(out, p, then, r, color, 2.0 * TRAIL_SHARE);
                }
            }
            if plumed && !(clustered && s.kind[1] & FOLLOWS != 0) && on(p, 24.0) {
                let speed = v[0].hypot(v[1]);
                if speed > 0.0 {
                    let drive = (s.kind[1] >> DRIVE_SHIFT & 3) as usize;
                    // Behind the hull, or ahead of it when braking.
                    let len = plume_px(speed) / speed * if drive == 2 { 1.0 } else { -1.0 };
                    let tail = [p[0] + v[0] * len, p[1] - v[1] * len];
                    streak(out, p, tail, r, tints[DRIVES + drive], PLUME);
                }
            }
        }
    }
}

/// A share of the interval as [`Ship::kind`] holds it, in steps of 1/250; none
/// inside the interval is 0, which says never.
fn until(share: f64) -> u8 {
    if share > 1.0 {
        0
    } else {
        1 + (share.max(0.0) * 250.0) as u8
    }
}

/// A plume's length at `speed` (ly/yr), juicy px: twice the tactical vector's
/// tactical pixels ([`crate::tactical`]).
fn plume_px(speed: f64) -> f64 {
    6.0 + 12.0 * speed.min(1.0)
}

fn state(r: &Row) -> [f32; 4] {
    [r.pos[0] as f32, r.pos[1] as f32, r.vel[0] as f32, r.vel[1] as f32]
}

fn ship(replay: &Replay, r: &Row, end: Option<&Row>, hull: Option<Hull>) -> Ship {
    let quiet = is_quiet(replay, r.kind, r.laden(), hull.as_ref());
    let drive = match r.burn {
        b if b > 0 && r.accel >= HOT_ACCEL => 3,
        b if b > 0 => 1,
        b if b < 0 => 2,
        _ => 0,
    };
    let mut from = state(r);
    // A hull burning from rest points where it is bound.
    if r.in_flight && from[2..] == [0.0, 0.0] && r.burn != 0 {
        if let Some(to) = r.dest.and_then(|d| replay.planets.get(d as usize)) {
            let d = [to.pos[0] - r.pos[0], to.pos[1] - r.pos[1]];
            let n = d[0].hypot(d[1]).max(1e-9);
            (from[2], from[3]) = ((1e-6 * d[0] / n) as f32, (1e-6 * d[1] / n) as f32);
        }
    }
    let flag = |on: bool, bit: u8| if on { bit } else { 0 };
    let flags =
        flag(quiet, QUIET) | flag(r.in_flight && !quiet, PLUMED) | drive << DRIVE_SHIFT | flag(end.is_none(), HELD);
    let owner = (hull.map_or(0, |h| h.owner) % SEAT_TINTS) as u8;
    let color = if r.withdrawing && !quiet { RETREAT } else { owner };
    let one = (1.0 / WEIGHT_UNIT) as u8;
    Ship { from, to: end.map_or(from, state), kind: [color, flags, one, 0], ..Ship::default() }
}

impl Ship {
    /// Where its light stands at `share` of the interval, juicy px, and its
    /// velocity, ly/yr.
    fn place(&self, m: &Motion, share: f64, size: [f64; 2]) -> ([f64; 2], [f64; 2]) {
        let [a, b] = [self.from, self.to].map(|s| s.map(f64::from));
        let (p, v) = if self.kind[1] & HELD != 0 || m.span <= 0.0 {
            ([a[0], a[1]], [a[2], a[3]])
        } else {
            let (p, v) = hermite(
                [a[0], a[1], 0.0],
                [a[2], a[3], 0.0],
                [b[0], b[1], 0.0],
                [b[2], b[3], 0.0],
                m.span as f64,
                share,
            );
            ([p[0], p[1]], [v[0], v[1]])
        };
        let (keep, k) = (m.keep as f64, (m.spread * m.radius) as f64 * OFFSET_UNIT);
        let off = [0, 1].map(|c| (self.at[c] as f64 + (self.was[c] as f64 - self.at[c] as f64) * keep) * k);
        let scale = m.scale as f64;
        let x = size[0] / 2.0 + (p[0] - m.center[0] as f64) * scale + off[0];
        let y = size[1] / 2.0 - (p[1] - m.center[1] as f64) * scale + off[1];
        ([x, y], v)
    }
}

/// A list in id order, read beside another: each lookup starts where the last
/// one ended.
struct Walk<'a, T, K: Fn(&T) -> u64> {
    list: &'a [T],
    id: K,
    at: usize,
}

impl<'a, T, K: Fn(&T) -> u64> Walk<'a, T, K> {
    /// The list from id `from` on.
    fn new(list: &'a [T], from: u64, id: K) -> Self {
        let at = list.partition_point(|x| id(x) < from);
        Walk { list, id, at }
    }

    fn at(&mut self, id: u64) -> Option<&'a T> {
        while self.at < self.list.len() && (self.id)(&self.list[self.at]) < id {
            self.at += 1;
        }
        self.list.get(self.at).filter(|x| (self.id)(x) == id)
    }
}

/// The colors by number, linear.
pub fn tints(pal: &Palette) -> [[f32; 3]; TINTS] {
    std::array::from_fn(|i| {
        linear(match i {
            i if i < SEAT_TINTS => pal.seat(i),
            i if i == RETREAT as usize => pal.status(Status::Retreat),
            i => match i - DRIVES {
                1 => pal.status(Status::Drive),
                2 => pal.status(Status::Braking),
                3 => pal.status(Status::DriveHot),
                _ => pal.roles.grid,
            },
        })
    })
}

/// How much of a slide is still to go `wall` seconds after it began.
pub fn keep(wall: f64) -> f64 {
    let k = (-wall.max(0.0) / TWEEN_SECONDS).exp();
    // Under a twentieth of a pixel of the widest cluster's offset.
    if k < 5e-4 {
        0.0
    } else {
        k
    }
}

/// The longest trail to draw, px: none where a hull at light speed, moving
/// `years` a frame at `scale`, cannot pass the shortest.
pub fn longest_trail(years: f64, scale: f64, size: [f64; 2]) -> f64 {
    if years.abs() * scale > TRAIL_MIN_PX {
        TRAIL_MAX_SHARE * size[0].max(size[1])
    } else {
        0.0
    }
}
