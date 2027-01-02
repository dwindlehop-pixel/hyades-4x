//! **The juicy mode's stage** (`docs/Hyades_interface.md` §7.3): what it keeps
//! between frames, so a frame works out only what changed.
//!
//! - **Still** ([`Stage::still`]): worlds, glow and hex lines, worked out when
//!   the camera or the palette changes, and every sixteenth of a replay interval.
//! - **The swarm** ([`Stage::swarm`]): every hull, packed once per replay
//!   interval and moved by the renderer ([`crate::swarm`]). While it plays,
//!   the next interval's is packed a little each frame ([`Stage::next`]).
//! - **Moving** ([`Stage::moving`]): the few lights worked out every frame —
//!   the selected hull's path, wrecks, and the rings about hits.
//!
//! At the system level of detail ([`Lod::System`]) the few hulls on screen are
//! laid out every frame instead, clusters and all, and the swarm is not drawn.

use crate::camera::{Camera, Lod};
use crate::juicy::{self, Light, Lights, Tween, PIXEL};
use crate::palette::{Palette, Status};
use crate::replay::View;
use crate::swarm::{self, Motion, Packing, Swarm, TINTS};
use crate::tactical::{plan_hulls, Scene};
use std::sync::atomic::{AtomicU32, Ordering};

/// How far outside the screen a hull still counts at the system level, px: a
/// hull just off it can share a place with one just on it.
const CLOSE_MARGIN_PX: f64 = 200.0;
/// How often in a replay interval the still lights are worked out again while
/// it plays: a hex line brightens with the work-years in it, so it rises in
/// steps of a sixteenth of the interval's.
const STILL_STEPS: f64 = 16.0;
/// The share of an interval in which the next one's hulls are read: the rest
/// is left for what follows, and for the renderer to take the ships.
const AHEAD_SHARE: f64 = 0.4;

fn new_version() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug, Default)]
pub struct Stage {
    pub still: Lights,
    pub moving: Vec<Light>,
    pub swarm: Swarm,
    pub motion: Motion,
    /// The ships' colors by number.
    pub tints: [[f32; 3]; TINTS],
    /// New each time the still lights or the swarm's ships are worked out, and
    /// never used twice, in any replay: a renderer keeps what it drew while the
    /// version holds.
    pub still_version: u32,
    pub swarm_version: u32,
    /// The next interval's swarm while it is packed, and its version once done.
    packing: Option<Packing>,
    next_version: Option<u32>,
    still_for: Option<(f64, Camera, Palette)>,
    tween: Tween,
    /// Wall seconds ticked; at the last frame, and when the swarm's layout last
    /// changed.
    wall: f64,
    drawn_wall: f64,
    laid_wall: f64,
    /// The clock at the last frame, and the years played by ticks since.
    drawn_t: Option<f64>,
    played: f64,
}

impl Stage {
    /// `dt` wall seconds have passed, and `years` were played in them.
    pub fn tick(&mut self, dt: f64, years: f64) {
        self.wall += dt;
        self.played += years;
    }

    /// Whether the swarm is drawn: below the system level of detail.
    pub fn swarms(camera: &Camera) -> bool {
        camera.lod() != Lod::System
    }

    /// Whether a light is still easing to its place (T-184).
    pub fn animating(&self, camera: &Camera) -> bool {
        if Self::swarms(camera) {
            self.swarm.sliding(self.motion.keep as f64)
        } else {
            self.tween.moving()
        }
    }

    /// **Brings the stage to `s`.** The view in `s` needs no hulls: the stage
    /// takes what it draws from the replay.
    ///
    /// A clock moved by anything but playing (a seek, a step, a log row) is not
    /// motion: then every light is where its layout puts it, with no trail.
    pub fn set(&mut self, s: &Scene) {
        let t = s.view.t;
        let before = self.drawn_t.filter(|b| (t - b - self.played).abs() <= 1e-9);
        self.place_swarm(s, before);
        self.place_still(s);
        self.moving.clear();
        juicy::path_lights(s, &mut self.moving);
        if Self::swarms(s.camera) {
            self.tween = Tween::default();
            self.place_wrecks(s);
        } else {
            let dt = if before.is_some() { self.wall - self.drawn_wall } else { f64::INFINITY };
            self.place_close(s, dt);
        }
        (self.drawn_t, self.drawn_wall, self.played) = (Some(t), self.wall, 0.0);
    }

    /// Packs the interval the clock is in, if it is a new one, and sets how its
    /// ships stand in it now.
    fn place_swarm(&mut self, s: &Scene, before: Option<f64>) {
        let t = s.view.t;
        if before.is_none() {
            self.laid_wall = f64::NEG_INFINITY;
        }
        if !self.swarm.covers(s.replay, t) {
            let was = before.map(|_| (&self.swarm, swarm::keep(self.wall - self.laid_wall)));
            let ahead = self.packing.take().filter(|p| before.is_some() && p.swarm().covers(s.replay, t));
            let version = self.next_version.take().filter(|_| ahead.is_some());
            self.swarm = ahead.unwrap_or_else(|| Packing::new(s.replay, s.view.frame)).finish(s.replay, was);
            self.swarm_version = version.unwrap_or_else(new_version);
            if before.is_some() {
                self.laid_wall = self.wall;
            }
        }
        if let Some(b) = before.filter(|b| *b != t) {
            self.pack_ahead(s, t - b);
        }
        let size = [s.camera.width, s.camera.height].map(|v| v / PIXEL);
        let spread = s.camera.lod() != Lod::Galaxy;
        self.motion = Motion {
            center: s.camera.center.map(|v| v as f32),
            scale: (s.camera.scale / PIXEL) as f32,
            radius: juicy::light_scale(s.camera.lod()).3 as f32,
            span: self.swarm.span() as f32,
            share: self.swarm.share(t) as f32,
            share_was: self.swarm.share(before.unwrap_or(t)) as f32,
            keep: swarm::keep(self.wall - self.laid_wall) as f32,
            spread: spread as u8 as f32,
            trail: swarm::longest_trail(before.map_or(0.0, |b| t - b), s.camera.scale / PIXEL, size) as f32,
        };
    }

    /// **Packs the next interval a little further**: the one playing leads to,
    /// `years` a frame, so that it is whole before the clock gets there.
    fn pack_ahead(&mut self, s: &Scene, years: f64) {
        let (now, last) = (s.view.frame, s.replay.frames.len() - 1);
        let next = if years > 0.0 { now.checked_add(1) } else { now.checked_sub(1) };
        // The last interval of a live run is not whole until its end arrives.
        let whole = |i: &usize| i < &last || (i == &last && !s.replay.live);
        let Some(next) = next.filter(whole) else { return };
        if self.packing.as_ref().is_none_or(|p| p.frame() != next) {
            (self.packing, self.next_version) = (Some(Packing::new(s.replay, next)), None);
        }
        let (Some(packing), None, true) = (&mut self.packing, self.next_version, self.swarm.span() > 0.0) else {
            return;
        };
        // How far this interval's slide will have come when the next one starts.
        let gone = self.swarm.share(s.view.t);
        let ahead = self.swarm.span() * if years > 0.0 { 1.0 - gone } else { gone };
        let keep = swarm::keep(self.wall - self.laid_wall + ahead / s.rate.max(f64::MIN_POSITIVE));
        let share = (years.abs() / (AHEAD_SHARE * self.swarm.span())).min(1.0);
        if packing.step(s.replay, share, Some((&self.swarm, keep))) {
            self.next_version = Some(new_version());
        }
    }

    /// The next interval's ships and their version, once they are packed, for a
    /// renderer to take before it draws them.
    pub fn next(&self) -> Option<(u32, &Swarm)> {
        Some((self.next_version?, self.packing.as_ref()?.swarm()))
    }

    fn place_still(&mut self, s: &Scene) {
        let step = (self.swarm.share(s.view.t) * STILL_STEPS).floor() / STILL_STEPS;
        let t = s.replay.frames[s.view.frame].t + step * self.swarm.span();
        let unchanged = self
            .still_for
            .as_ref()
            .is_some_and(|(at, camera, palette)| (*at, camera, palette) == (t, s.camera, s.palette));
        if !unchanged {
            let view = View { t, frame: s.view.frame, hulls: Vec::new() };
            self.still = juicy::still_lights(&Scene { view: &view, ..*s }, &self.swarm.hexes);
            self.still_version = new_version();
            self.tints = swarm::tints(s.palette);
            self.still_for = Some((t, *s.camera, s.palette.clone()));
        }
    }

    /// Wrecks and the rings about hits: few, and wrecks fade by the clock.
    fn place_wrecks(&mut self, s: &Scene) {
        let (w, h) = (s.camera.width, s.camera.height);
        let mut view = View { t: s.view.t, frame: s.view.frame, hulls: Vec::new() };
        for &row in &self.swarm.wrecks {
            let hull = s.replay.hull_view(view.frame, view.t, &s.replay.frames[view.frame].rows[row]);
            let q = s.camera.project(hull.row.pos);
            if hull.row.wrecked && q[0] > -50.0 && q[1] > -50.0 && q[0] < w + 50.0 && q[1] < h + 50.0 {
                view.hulls.push(hull);
            }
        }
        let scene = Scene { view: &view, ..*s };
        juicy::hull_lights(&scene, &plan_hulls(&scene), &mut Tween::default(), f64::INFINITY, &mut self.moving);
        let color = juicy::linear(s.palette.status(Status::Hit));
        let r = self.motion.radius as f64;
        for (c, reach) in self.swarm.rings(&self.motion, [w / PIXEL, h / PIXEL]) {
            juicy::ring(&mut self.moving, c, reach + 2.0 * r, r, color);
        }
    }

    /// The hulls on screen at the system level, each laid out now.
    fn place_close(&mut self, s: &Scene, dt: f64) {
        let view = Self::close_view(s);
        let scene = Scene { view: &view, ..*s };
        juicy::hull_lights(&scene, &plan_hulls(&scene), &mut self.tween, dt, &mut self.moving);
    }

    /// The hulls on screen, or near enough to share a place with one that is.
    pub fn close_view(s: &Scene) -> View {
        let (w, h) = (s.camera.width, s.camera.height);
        let a = s.camera.unproject([-CLOSE_MARGIN_PX, h + CLOSE_MARGIN_PX]);
        let b = s.camera.unproject([w + CLOSE_MARGIN_PX, -CLOSE_MARGIN_PX]);
        s.replay.view_within(s.view.t, [a[0], a[1], b[0], b[1]])
    }

    /// **Every light as set**, the swarm's worked out here: what the CPU
    /// renderer draws, and the reference the GPU one is checked against.
    pub fn lights(&self, s: &Scene) -> Lights {
        let mut out = self.still.clone();
        out.scene.extend(&self.moving);
        if Self::swarms(s.camera) {
            let size = [s.camera.width, s.camera.height].map(|v| v / PIXEL);
            self.swarm.lights(&self.motion, &self.tints, size, &mut out.scene);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Mode, Viewer};
    use crate::replay::tests::TINY;
    use crate::replay::Hull;

    /// The tiny replay in the juicy mode at the galaxy level, whole map in view.
    fn viewer() -> Viewer {
        let mut v = Viewer::load(TINY, 320.0, 200.0).unwrap();
        v.mode = Mode::Juicy;
        v.fit();
        v.camera.scale = 1.9;
        assert_eq!(v.camera.lod(), Lod::Galaxy);
        v
    }

    /// A third frame, ten years after the second and the same as it.
    fn add_a_frame(v: &mut Viewer) {
        let last = crate::replay::Frame { t: 20.0, ..v.replay.frames[1].clone() };
        v.replay.frames.push(last);
        v.timeline = crate::timeline::Timeline::new(0.0, 20.0, 1.0);
    }

    /// Plays `years` in one drawn frame of a sixtieth of a second.
    fn play(v: &mut Viewer, years: f64) {
        v.timeline.play();
        v.timeline.rate = years * 60.0;
        v.tick(1.0 / 60.0);
        v.prepare_lights();
    }

    /// The swarm's own lights, as the vertex shaders draw them.
    fn swarm_lights(v: &Viewer) -> Vec<Light> {
        let mut out = Vec::new();
        let size = [v.camera.width, v.camera.height].map(|x| x / PIXEL);
        v.stage.swarm.lights(&v.stage.motion, &v.stage.tints, size, &mut out);
        out
    }

    fn lit(lights: &[Light], at: [f64; 2], within: f64) -> bool {
        let at = at.map(|x| x / PIXEL);
        lights.iter().any(|l| (l.x as f64 - at[0]).hypot(l.y as f64 - at[1]) < within)
    }

    #[test]
    fn a_ship_the_renderer_moves_stands_where_the_replay_puts_it() {
        let mut v = viewer();
        for t in [0.0, 1.0, 5.0, 9.0, 10.0] {
            v.timeline.seek(t);
            v.prepare_lights();
            let lights = swarm_lights(&v);
            for h in &v.view().hulls {
                let at = v.camera.project(h.row.pos);
                assert!(h.row.wrecked || lit(&lights, at, 1e-3), "hull {} at {t}", h.hull.id);
            }
        }
    }

    /// The swarm drops a hull the instant it is wrecked, to the 250th of an
    /// interval, and from then on it is a light worked out every frame.
    #[test]
    fn a_wreck_leaves_the_swarm_when_it_happens() {
        let mut v = viewer();
        for (t, wrecked) in [(9.4, false), (9.55, true), (10.0, true)] {
            v.timeline.seek(t);
            v.prepare_lights();
            let at = v.camera.project(v.replay.hull_at(t, 6).unwrap().row.pos);
            assert_eq!(lit(&swarm_lights(&v), at, 1e-3), !wrecked, "in the swarm at {t}");
            assert_eq!(lit(&v.stage.moving, at, 1.0), wrecked, "drawn as a wreck at {t}");
        }
    }

    #[test]
    fn the_still_layer_and_the_swarm_are_worked_out_again_only_when_they_change() {
        let mut v = viewer();
        v.prepare_lights();
        let versions = |v: &Viewer| (v.stage.still_version, v.stage.swarm_version);
        let first = versions(&v);
        play(&mut v, 0.5);
        assert_eq!(versions(&v), first, "playing within a sixteenth of the interval changes neither");
        play(&mut v, 0.5);
        let stepped = versions(&v);
        assert!(stepped.0 != first.0 && stepped.1 == first.1, "the next sixteenth redraws the still layer only");
        v.camera.pan(3.0, 0.0);
        v.prepare_lights();
        let panned = versions(&v);
        assert!(panned.0 != stepped.0 && panned.1 == first.1, "a pan redraws the still layer only");
        play(&mut v, 9.5);
        let next = versions(&v);
        assert!(next.0 != panned.0 && next.1 != panned.1, "the next replay frame changes both");
        v.palette.roles.ink = v.palette.roles.text;
        v.prepare_lights();
        assert!(versions(&v).0 != next.0, "and a palette change the still layer");
    }

    #[test]
    fn a_ship_trails_while_it_plays_and_not_after_a_seek_or_a_pan() {
        let mut v = viewer();
        v.timeline.seek(5.0);
        v.prepare_lights();
        let still = swarm_lights(&v).len();
        play(&mut v, 4.0);
        assert!(swarm_lights(&v).len() > still, "4 years of play leave a trail");
        v.tick(0.0);
        v.camera.pan(40.0, 0.0);
        v.prepare_lights();
        assert_eq!(swarm_lights(&v).len(), still, "a pan leaves none");
        v.timeline.seek(5.0);
        v.prepare_lights();
        assert_eq!(swarm_lights(&v).len(), still, "nor a seek");
    }

    /// Playing either way, the next interval is whole before the clock reaches
    /// it, keeps its version when it is drawn, and holds what packing it at
    /// once would.
    #[test]
    fn the_next_interval_is_packed_while_this_one_plays() {
        let mut v = viewer();
        add_a_frame(&mut v);
        for (start, years, frame) in [(0.0, 0.2, 1), (19.9, -0.2, 0)] {
            v.timeline.seek(start);
            v.prepare_lights();
            assert!(v.stage.next().is_none(), "a seek packs nothing ahead");
            for _ in 0..30 {
                play(&mut v, years);
            }
            let (version, swarm) = v.stage.next().expect("whole before the clock is there");
            let ships = swarm.ships.clone();
            let whole = Packing::new(&v.replay, frame).finish(&v.replay, Some((&v.stage.swarm, 0.0)));
            assert_eq!(ships, whole.ships);
            while v.replay.frame_at(v.timeline.t) != frame {
                play(&mut v, years);
            }
            assert_eq!((v.stage.swarm_version, &v.stage.swarm.ships), (version, &ships));
        }
    }

    /// Below the system level hulls on one course open into a cluster, and when
    /// a replay frame changes who is in it every light slides to its new place.
    #[test]
    fn a_cluster_opens_at_the_sector_level_and_slides_when_it_changes() {
        let mut v = viewer();
        add_a_frame(&mut v);
        // Five more of hull 5 in the first frame, and eight more in the later
        // ones; none burns, so no plume is drawn.
        for (frame, more) in [(0, 5), (1, 8), (2, 8)] {
            let row = v.replay.frames[frame].rows.iter_mut().find(|r| r.id == 5).unwrap();
            (row.in_flight, row.burn) = (false, 0);
            let five = *row;
            for k in 0..more {
                let id = 100 + k;
                v.replay.frames[frame].rows.push(crate::replay::Row { id, ..five });
                let hull = Hull { id, owner: (k % 2) as usize, ..v.replay.hull_table[&5] };
                v.replay.hull_table.insert(id, hull);
            }
        }
        v.camera.scale = 30.0;
        v.camera.center = [10.0, 0.0];
        v.timeline.seek(9.9);
        v.prepare_lights();
        let shown = |v: &Viewer| {
            let t = v.timeline.t;
            let five = v.camera.project(v.replay.hull_at(t, 5).unwrap().row.pos).map(|x| x / PIXEL);
            let near = swarm_lights(v).into_iter().map(|l| [l.x as f64 - five[0], l.y as f64 - five[1]]);
            near.filter(|d| d[0].hypot(d[1]) < 60.0).collect::<Vec<_>>()
        };
        let apart = |a: &[[f64; 2]], b: &[[f64; 2]]| {
            a.iter()
                .map(|p| b.iter().map(|q| (p[0] - q[0]).hypot(p[1] - q[1])).fold(f64::MAX, f64::min))
                .fold(0.0, f64::max)
        };
        let before = shown(&v);
        assert!(before.len() >= 6 && apart(&before, &[[0.0, 0.0]]) > 2.0, "six hulls stand apart: {before:?}");
        // Slow enough for no trail.
        v.timeline.seek(9.9999);
        v.prepare_lights();
        play(&mut v, 0.0002);
        let start = shown(&v);
        assert!(v.animating(), "the layout is new");
        for _ in 0..240 {
            play(&mut v, 1e-6);
        }
        let end = shown(&v);
        assert!(!v.animating(), "settled");
        assert!(
            end.len() > before.len() && apart(&before, &start) < 0.1 && apart(&before, &end) > 0.4,
            "{before:?} {start:?} {end:?}"
        );
    }
}
