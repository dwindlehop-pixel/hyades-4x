//! **Paths** (`docs/Hyades_interface.md` §6.7, T-174, the author's ruling):
//! where the selected hull has been. Both modes draw the same path, each in
//! its own style.
//!
//! **A path's color is its drive** ([`drive_color`]): a dim gray where the
//! hull coasts, moved toward [`Status::BlueShift`] where the drive gains
//! speed and toward [`Status::RedShift`] where it sheds it, the farther the
//! harder it burns. A path fades toward its start.

use crate::color::{mix, Rgb};
use crate::palette::{Palette, Status};
use crate::replay::TrackPoint;
use crate::tactical::{Pick, Scene};

/// Instants sampled along a path.
pub const PATH_SAMPLES: usize = 128;
/// A path's opacity at its hull, and at its start (proposed, R-UI4).
pub const PATH_ALPHA: f64 = 0.7;
pub const PATH_START_ALPHA: f64 = 0.25 * PATH_ALPHA;
/// The coasting gray: this share of the way from the ground to the text
/// color (proposed, R-UI4).
pub const PATH_COAST: f64 = 0.45;
/// The acceleration at which a path's color is half way from the coasting
/// gray to its shift, ly/yr² — a quarter g, about a laden Medium hull's
/// burn (proposed, R-UI4).
pub const PATH_ACCEL_HALF: f64 = 0.25 * 1.0323;

/// One instant of a path: where, in what color, how opaque.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathPoint {
    pub pos: [f64; 3],
    pub color: Rgb,
    pub alpha: f64,
}

/// A path's instants in time order; a segment takes its first point's
/// color and opacity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub points: Vec<PathPoint>,
}

/// **A drive's color**: the coasting gray, moved toward the blue shift where
/// the burn gains speed (`burn > 0`) and toward the red shift where it sheds
/// it (`burn < 0`), by `a / (a + PATH_ACCEL_HALF)` of the way.
pub fn drive_color(pal: &Palette, accel: f64, burn: i8) -> Rgb {
    let coast = mix(pal.roles.ground, pal.roles.text, PATH_COAST);
    if burn == 0 || accel <= 0.0 {
        return coast;
    }
    let end = pal.status(if burn > 0 { Status::BlueShift } else { Status::RedShift });
    mix(coast, end, accel / (accel + PATH_ACCEL_HALF))
}

/// A track as a path, faded from [`PATH_ALPHA`] at `near` to
/// [`PATH_START_ALPHA`] at `far`. Points that share a drive share a color, which is worked out
/// once for them.
fn path(pal: &Palette, track: Vec<TrackPoint>, near: f64, far: f64) -> Path {
    let mut last: Option<(f64, i8, Rgb)> = None;
    let span = far - near;
    let points = track
        .into_iter()
        .map(|p| {
            let color = match last {
                Some((a, b, c)) if a == p.accel && b == p.burn => c,
                _ => drive_color(pal, p.accel, p.burn),
            };
            last = Some((p.accel, p.burn, color));
            let share = if span != 0.0 { ((p.t - near) / span).clamp(0.0, 1.0) } else { 0.0 };
            PathPoint { pos: p.pos, color, alpha: PATH_ALPHA + (PATH_START_ALPHA - PATH_ALPHA) * share }
        })
        .collect();
    Path { points }
}

/// **The selected hull's path to this instant**, from its first frame to the
/// clock: nothing ahead of the clock is drawn (the author's ruling on rule S1,
/// `docs/Hyades_presentation.md`).
pub fn flown(s: &Scene) -> Option<Path> {
    let Some(Pick::Hull(id)) = s.selected else { return None };
    let t = s.view.t;
    let start = s.replay.first_frame.get(&id).map_or(t, |&i| s.replay.frames[i].t);
    let p = path(s.palette, s.replay.track(id, start, t, PATH_SAMPLES), t, start);
    (p.points.len() > 1).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;
    use crate::color::delta_e;
    use crate::replay::tests::TINY;
    use crate::replay::Replay;

    #[test]
    fn a_drive_shifts_blue_gaining_speed_and_red_shedding_it_the_more_the_harder() {
        let p = Palette::default();
        let coast = drive_color(&p, 0.0, 0);
        assert_eq!(drive_color(&p, 3.0, 0), coast, "no burn, no shift");
        let (blue, red) = (p.status(Status::BlueShift), p.status(Status::RedShift));
        let soft = drive_color(&p, 0.1, 1);
        let hard = drive_color(&p, 3.0, 1);
        assert!(delta_e(hard, blue) < delta_e(soft, blue), "a harder burn is bluer");
        assert!(delta_e(soft, blue) < delta_e(coast, blue), "any burn is bluer than coasting");
        assert!(delta_e(drive_color(&p, 3.0, -1), red) < delta_e(hard, red), "braking is redder");
        let half = drive_color(&p, PATH_ACCEL_HALF, -1);
        assert!((delta_e(coast, half) - delta_e(half, red)).abs() < 0.02, "half way at PATH_ACCEL_HALF");
    }

    /// **Only the selected hull draws a path, and none of it is ahead of the
    /// clock** (rule S1): it runs from the hull's first frame to this instant,
    /// fading toward its start.
    #[test]
    fn only_the_selection_draws_a_path_and_none_of_it_is_ahead() {
        let r = Replay::from_json(TINY).unwrap();
        let camera = Camera::new(320.0, 200.0);
        let palette = Palette::default();
        let view = r.view_at(5.0);
        let scene =
            |selected| Scene { replay: &r, view: &view, camera: &camera, palette: &palette, selected, rate: 1.0 };
        assert_eq!(flown(&scene(None)), None, "nothing selected draws nothing");
        let p = flown(&scene(Some(Pick::Hull(5)))).expect("its past");
        assert!(p.points.last().unwrap().alpha > p.points[0].alpha, "the past fades toward its start");
        let now = view.hulls.iter().find(|h| h.hull.id == 5).unwrap().row.pos;
        assert_eq!(p.points.last().unwrap().pos, now, "and ends at the hull");
        assert_eq!(p.points[0].pos, r.view_at(0.0).hulls.iter().find(|h| h.hull.id == 5).unwrap().row.pos);
    }
}
