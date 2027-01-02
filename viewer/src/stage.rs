//! **The juicy mode's stage** (`docs/Hyades_interface.md` §7.3): what it keeps
//! between frames, so a frame works out only what changed.
//!
//! - **Still** ([`Stage::still`]): worlds, glow and hex lines, worked out when
//!   the camera, the palette or the replay frame changes.
//! - **The swarm** ([`Stage::swarm`]): every hull, packed once per replay
//!   interval and moved by the renderer ([`crate::swarm`]).
//! - **Moving** ([`Stage::moving`]): the few lights worked out every frame —
//!   the selected hull's path, wrecks, and the rings about hits.
//!
//! At the system level of detail ([`Lod::System`]) the few hulls on screen are
//! laid out every frame instead, clusters and all, and the swarm is not drawn.

use crate::camera::{Camera, Lod};
use crate::juicy::{self, Light, Lights, Tween, PIXEL};
use crate::palette::{Palette, Status};
use crate::replay::View;
use crate::swarm::{self, Motion, Swarm, TINTS};
use crate::tactical::{plan_hulls, Scene};
use std::sync::atomic::{AtomicU32, Ordering};

/// How far outside the screen a hull still counts at the system level, px: a
/// hull just off it can share a place with one just on it.
const CLOSE_MARGIN_PX: f64 = 200.0;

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
    still_for: Option<(usize, Camera, Palette)>,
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
            self.swarm = Swarm::pack(s.replay, s.view.frame, was);
            self.swarm_version = new_version();
            if before.is_some() {
                self.laid_wall = self.wall;
            }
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

    fn place_still(&mut self, s: &Scene) {
        let unchanged = self
            .still_for
            .as_ref()
            .is_some_and(|(frame, camera, palette)| (*frame, camera, palette) == (s.view.frame, s.camera, s.palette));
        if !unchanged {
            // The works in a hex are the frame's, so its lines hold still to
            // the next one.
            let view = View { t: s.replay.frames[s.view.frame].t, frame: s.view.frame, hulls: Vec::new() };
            self.still = juicy::still_lights(&Scene { view: &view, ..*s }, &self.swarm.hexes);
            self.still_version = new_version();
            self.tints = swarm::tints(s.palette);
            self.still_for = Some((s.view.frame, *s.camera, s.palette.clone()));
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
