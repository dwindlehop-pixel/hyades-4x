//! **Activity pings** (`docs/Hyades_presentation.md` WP6): a mark on the board
//! where a fight began, and at the screen's edge for one outside the view.
//!
//! A fight ping appears when its encounter begins and stays until the round
//! ends, so a ping is a function of the clock alone: playing, rewinding and
//! seeking show the same pings at the same instant, and none before its event
//! is presented (S1). Nearby pings are grouped on screen with a count.

use crate::camera::Camera;
use crate::replay::Replay;
use crate::rounds::Rounds;
use std::collections::BTreeMap;

/// The event that raises a fight ping: a hull came within a shooter's reach.
pub const FIGHT_KIND: &str = "EncounterBegan";
/// Pings within one cell of this many screen pixels are one group
/// (*placeholder*).
pub const GROUP_PX: f64 = 28.0;
/// How far inside the screen's edge an off-screen group is drawn, pixels
/// (*placeholder*).
pub const EDGE_INSET_PX: f64 = 16.0;

/// A fight's start: its time and the hull it is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fight {
    pub t: f64,
    pub hull: u64,
}

/// Every fight start in the replay, in time order.
pub fn fights(replay: &Replay) -> Vec<Fight> {
    replay
        .events
        .iter()
        .filter(|e| e.kind == FIGHT_KIND)
        .filter_map(|e| Some(Fight { t: e.t, hull: e.hull? }))
        .collect()
}

/// A ping on the board: where its fight began, in ly, and when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ping {
    pub t: f64,
    pub pos: [f64; 3],
}

/// The pings shown at `now`: every fight begun at or before it whose round has
/// not ended. With no round schedule, a ping stays to the end of the run.
pub fn live(replay: &Replay, fights: &[Fight], now: f64) -> Vec<Ping> {
    let rounds = Rounds::of(replay);
    fights
        .iter()
        .take_while(|f| f.t <= now)
        .filter(|f| rounds.and_then(|r| r.next_barrier(f.t)).is_none_or(|end| now < end))
        .filter_map(|f| Some(Ping { t: f.t, pos: replay.track(f.hull, f.t, f.t, 1).first()?.pos }))
        .collect()
}

/// A group of pings as drawn: its screen position, held inside the screen
/// when it lies outside; the place and time of its first ping; and its count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Group {
    pub screen: [f64; 2],
    pub edge: bool,
    pub world: [f64; 3],
    pub first: f64,
    pub count: usize,
}

/// Groups `pings` on screen: a ping joins the first group whose first ping
/// lies within [`GROUP_PX`] of it, after off-screen ones are held at the edge,
/// so the groups along an edge merge as the ones on the board do. In order of
/// their first ping. A grid of [`GROUP_PX`] cells finds the candidates.
pub fn groups(pings: &[Ping], camera: &Camera) -> Vec<Group> {
    let (lo, hi) = ([EDGE_INSET_PX; 2], [camera.width - EDGE_INSET_PX, camera.height - EDGE_INSET_PX]);
    let mut cells: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    let mut out: Vec<Group> = Vec::new();
    for p in pings {
        let s = camera.project(p.pos);
        let held = [s[0].clamp(lo[0], hi[0].max(lo[0])), s[1].clamp(lo[1], hi[1].max(lo[1]))];
        let cell = ((held[0] / GROUP_PX).floor() as i64, (held[1] / GROUP_PX).floor() as i64);
        let near = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cell.0 + dx, cell.1 + dy)))
            .filter_map(|c| cells.get(&c))
            .flatten()
            .copied()
            .filter(|&g| (out[g].screen[0] - held[0]).hypot(out[g].screen[1] - held[1]) <= GROUP_PX)
            .min();
        match near {
            Some(g) => out[g].count += 1,
            None => {
                cells.entry(cell).or_default().push(out.len());
                out.push(Group { screen: held, edge: held != s, world: p.pos, first: p.t, count: 1 });
            }
        }
    }
    out
}

/// The groups as text for the shell: one line each,
/// `x \t y \t count \t edge(0|1) \t first`.
pub fn text(groups: &[Group]) -> String {
    groups
        .iter()
        .map(|g| format!("{:.1}\t{:.1}\t{}\t{}\t{:.4}\n", g.screen[0], g.screen[1], g.count, g.edge as u8, g.first))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        let mut c = Camera::new(200.0, 100.0);
        c.scale = 10.0;
        c
    }

    fn ping(t: f64, x: f64, y: f64) -> Ping {
        Ping { t, pos: [x, y, 0.0] }
    }

    /// **A fight ping stays until the round ends** (WP6): with barriers at 5
    /// and 15 yr, a fight at 6 yr shows from 6 until 15, and the same at every
    /// instant whichever way the clock came.
    #[test]
    fn a_fight_ping_stands_from_its_encounter_to_the_end_of_its_round() {
        let mut r = Replay::from_json(crate::replay::tests::TINY).unwrap();
        r.meta.rounds = Some([5.0, 10.0]);
        r.events.push(crate::replay::Event {
            t: 6.0,
            category: 0,
            kind: FIGHT_KIND.into(),
            seat: None,
            text: String::new(),
            hull: Some(5),
        });
        let f = fights(&r);
        let shown = |t: f64| live(&r, &f, t).len();
        assert_eq!([shown(5.9), shown(6.0), shown(14.9), shown(15.0)], [0, 1, 1, 0]);
    }

    #[test]
    fn nearby_pings_group_with_a_count_and_far_ones_stand_apart() {
        // 0.5 ly is 5 px at this scale, 2.6 ly is 26 px: both within a group's
        // reach of the first, though the second lies in another grid cell.
        let g =
            groups(&[ping(1.0, 0.0, 0.0), ping(2.0, 0.5, 0.5), ping(2.5, 2.6, 0.0), ping(3.0, 6.0, 0.0)], &camera());
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].count, 3);
        assert_eq!((g[0].first, g[0].edge), (1.0, false), "one place, three fights");
        assert_eq!((g[1].count, g[1].edge), (1, false));
    }

    #[test]
    fn an_off_screen_ping_is_held_at_the_edge_and_keeps_its_place() {
        let g = groups(&[ping(1.0, 100.0, 0.0), ping(2.0, 100.0, 1.0)], &camera());
        assert_eq!(g.len(), 1, "two far to the right share the edge");
        assert!(g[0].edge && g[0].screen[0] == 200.0 - EDGE_INSET_PX, "{:?}", g[0]);
        assert_eq!(g[0].world, [100.0, 0.0, 0.0], "selecting it goes to its first fight");
    }
}
