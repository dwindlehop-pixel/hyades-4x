//! **The seam's contract** (`docs/Hyades_interface.md` §2): what the engine
//! records, the viewer reads — every world, every hull of every frame, with
//! its Design, and the log — and the tactical mode plans every one of them.
//!
//! The only place the two crates meet, and only in a test: the viewer's
//! library does not link the engine.

use hyades_engine::log::{LogCategory, LogFilter};
use hyades_engine::prelude::*;
use hyades_engine::replay::{record_run, ReplayConfig};
use hyades_engine::units::Price;
use hyades_viewer::camera::Camera;
use hyades_viewer::palette::Palette;
use hyades_viewer::replay::Replay;
use hyades_viewer::tactical::{plan, Op, Scene};

fn recorded() -> (String, Simulation) {
    let mut g = GalaxyConfig::new(3, 7);
    g.planet_count = 150;
    let galaxy = Galaxy::generate(g).unwrap();
    let mut cfg = SimConfig::new(7);
    cfg.horizon_years = 80.0;
    let mut sim = Simulation::with_baseline(galaxy.clone(), cfg);
    sim.set_log_filter(LogFilter::none().with(LogCategory::Vehicles));
    let twin = {
        let mut t = Simulation::with_baseline(galaxy.clone(), cfg);
        t.set_log_filter(LogFilter::none().with(LogCategory::Vehicles));
        t
    };
    let rc = ReplayConfig {
        frame_years: 10.0,
        dense: None,
        plays: Vec::new(),
        max_events: 100_000,
        label: "contract".into(),
        focus: None,
    };
    (record_run(&galaxy, sim, &rc), twin)
}

#[test]
fn the_viewer_reads_every_world_hull_and_event_the_engine_recorded() {
    let (json, mut twin) = recorded();
    let r = Replay::from_json(&json).expect("the viewer reads the engine's replay");
    assert_eq!(r.frames.len(), 9);
    let (mut hulls, mut laden, mut rival_mines) = (0, 0, 0);
    let mut works = 0.0;
    for (k, f) in r.frames.iter().enumerate() {
        let t = k as f64 * 10.0;
        while twin.next_event_time().is_some_and(|n| n <= t) {
            twin.step();
        }
        let snap = twin.snapshot_at(t);
        assert_eq!(f.t, t);
        assert_eq!(f.rows.len(), snap.vehicles.len(), "frame {k}: every hull");
        assert_eq!(r.planets.len(), snap.planets.len(), "every world");
        for v in &snap.vehicles {
            let row = f.rows.iter().find(|row| row.id == v.id).expect("each hull by id");
            let hull = r.hull_table[&v.id];
            assert_eq!(r.designs[hull.design], v.design, "its Design");
            assert_eq!(r.hulls[hull.hull], v.hull, "its hull");
            assert_eq!(hull.owner, v.owner as usize, "its seat");
            if let Some(w) = v.wrecked_at {
                assert!(hull.wrecked_at.is_some_and(|got| (got - w).abs() <= 5e-7), "its wreck time");
            }
            assert_eq!(r.kinds[row.kind], format!("{:?}", v.kind), "its role");
            assert_eq!((row.wrecked, row.withdrawing), (v.wrecked(), v.withdrawing), "its wreck and homeward flags");
            assert!((row.pos[0] - v.position.x).abs() <= 0.005, "its position");
            let c = v.cargo;
            let want = [c.cyan, c.magenta, c.yellow, c.red, c.green, c.blue, c.apex, c.ordnance];
            for (got, want) in row.mix.iter().zip(want) {
                assert!((got - want).abs() <= 5e-4 * want.max(1e-3), "its cargo by material: {got} vs {want}");
            }
            laden += usize::from(want.iter().any(|&x| x > 0.0));
        }
        assert_eq!(f.holdings.len(), snap.holdings.len(), "frame {k}: every holding");
        for (got, h) in f.holdings.iter().zip(&snap.holdings) {
            assert_eq!((got.planet, got.seat), (h.planet.0, h.owner as usize));
            let m = h.minerals;
            let kt = [m.cyan, m.magenta, m.yellow, m.red, m.green, m.blue, m.apex, m.ordnance];
            for (b, kt) in got.bands.iter().zip(kt) {
                match b {
                    None => assert_eq!(kt, 0.0, "none held reads None"),
                    Some(b) => {
                        assert!((b - Price::new(kt).band().bands()).abs() <= 0.005, "the Band reading of {kt} kt")
                    }
                }
            }
            rival_mines += usize::from(snap.planets[h.planet.0 as usize].owner != Some(h.owner));
        }
        for (i, p) in snap.planets.iter().enumerate() {
            assert_eq!(f.owner[i], p.owner.map(|o| o as usize), "frame {k}: world {i}'s owner");
            let want = p.works.kilotons();
            assert!((f.works_kt[i] - want).abs() <= 5e-4 * want, "frame {k}: world {i}'s works, kt");
            works += want;
        }
        hulls += f.rows.len();
    }
    assert!(hulls > 50, "the run put hulls in the frames: {hulls}");
    assert!(laden > 0, "and cargo in a hold");
    assert!(rival_mines > 0, "and a holding at a world its holder does not own");
    assert!(works > 0.0, "and works standing on a world");
    assert!(!r.events.is_empty() && r.events.windows(2).all(|w| w[0].t <= w[1].t));
}

#[test]
fn the_tactical_mode_plans_every_recorded_entity() {
    let (json, _) = recorded();
    let r = Replay::from_json(&json).unwrap();
    let mut camera = Camera::new(960.0, 600.0);
    camera.fit(r.planets.iter().map(|p| p.pos), 20.0);
    let palette = Palette::default();
    for t in [0.0, 35.0, 80.0] {
        let view = r.view_at(t);
        let s = Scene { replay: &r, view: &view, camera: &camera, palette: &palette, selected: None, rate: 1.0 };
        let ops = plan(&s);
        let worlds = ops.iter().filter(|o| matches!(o, Op::World { .. })).count();
        let drawn: u32 = ops.iter().map(|o| if let Op::Hull { count, .. } = o { *count } else { 0 }).sum();
        assert_eq!(worlds, r.planets.len(), "t {t}");
        assert_eq!(drawn as usize, view.hulls.len(), "t {t}: every hull drawn or counted in a stack");
    }
}

/// **A live run, read as it arrives, is the run read whole** (T-183): every
/// demo's head and its chunks, appended in turn through the viewer, read to
/// the replay its whole recording reads to — frames, hulls with their wreck
/// times, hex works and the log. While pieces are still arriving the replay
/// is live and the clock's span is the horizon; the last piece ends both.
#[test]
fn a_live_run_read_as_it_arrives_is_the_run_read_whole() {
    use hyades_viewer::app::Viewer;
    for d in hyades_engine::demos::demos(true) {
        let whole = {
            let mut r = d.recorder();
            r.step(usize::MAX);
            Replay::from_json(&r.finish()).unwrap()
        };
        let mut r = d.recorder();
        r.step(1);
        let mut v = Viewer::load(&r.head(), 960.0, 600.0).unwrap();
        assert!(v.replay.live && v.timeline.t1 == d.horizon, "{}: live, spanning the horizon", d.name);
        let mut pieces = 0;
        while v.replay.live {
            r.step(1);
            v.append(&r.chunk()).unwrap();
            pieces += 1;
            assert_eq!(v.timeline.ready, v.replay.t1(), "{}: the clock plays to the last frame", d.name);
        }
        assert!(pieces > 1, "{}: arrived in {pieces} pieces", d.name);
        assert_eq!(v.replay, whole, "{}", d.name);
        assert_eq!((v.timeline.t1, v.timeline.ready), (whole.t1(), whole.t1()), "{}", d.name);
        assert!(v.append(&r.chunk()).is_err(), "{}: nothing appends to a finished run", d.name);
    }
}

/// **A round's cards read as player, card and target** (presentation S2, S3,
/// WP5): the header carries the barrier schedule, the status names the round,
/// and the cards panel lists every seat at its barrier, a seat with no card as
/// such. The barrier is brought to 100 yr, as the engine's own play test does.
#[test]
fn the_viewer_reads_each_rounds_cards_as_player_card_and_target() {
    use hyades_engine::cards::{CardId, Order, Target};
    use hyades_viewer::rounds::{round_cards, Rounds};
    let mut g = GalaxyConfig::new(3, 5);
    g.planet_count = 150;
    let galaxy = Galaxy::generate(g).unwrap();
    let mut cfg = SimConfig::new(5);
    cfg.horizon_years = 120.0;
    cfg.years_to_first_round = 100.0;
    let mut sim = Simulation::with_baseline(galaxy.clone(), cfg);
    sim.set_log_filter(LogFilter::none().with(LogCategory::Cards));
    let plays = vec![
        Order { seat: PlayerId(1), card: Some(CardId(1)), target: Target::Player(PlayerId(2)) },
        Order { seat: PlayerId(2), card: Some(CardId(3)), target: Target::None },
    ];
    let rc = ReplayConfig {
        frame_years: 10.0,
        dense: None,
        plays: vec![(100.0, plays)],
        max_events: 100_000,
        label: "rounds".into(),
        focus: None,
    };
    let r = Replay::from_json(&record_run(&galaxy, sim, &rc)).unwrap();
    let rounds = Rounds::of(&r).expect("the header carries the round schedule");
    assert_eq!((rounds.first, rounds.every), (100.0, 400.0));
    assert_eq!(round_cards(&r, 99.0), "", "the opening has no cards");
    assert_eq!(
        round_cards(&r, 110.0),
        "Round 1 · cards at 100 yr\n\
         P0\tno card\n\
         P1\tP1 played Politics Balanced (card 1) on P2, round 1\n\
         P2\tP2 played Growth Inscrutable (card 3), no target, round 1\n"
    );
}

/// **The camera never moves without the viewer** (presentation S10, WP6's
/// accept): a whole recorded run played through, forward and back, leaves the
/// view where it was framed.
#[test]
fn playing_a_run_through_never_moves_the_camera() {
    use hyades_viewer::app::Viewer;
    let (json, _) = recorded();
    let mut v = Viewer::load(&json, 800.0, 600.0).unwrap();
    let framed = v.camera;
    v.timeline.play();
    for _ in 0..400 {
        v.tick(0.1);
    }
    assert!(v.timeline.t >= v.timeline.t1, "the clock reached the end: {}", v.timeline.t);
    v.timeline.set_rate(-40.0);
    v.timeline.play();
    for _ in 0..40 {
        v.tick(0.1);
    }
    assert!(v.timeline.t < v.timeline.t1, "and came back");
    assert_eq!(v.camera, framed, "no tick moved the view");
}

/// **A fight ping appears when its encounter begins and not before** (presentation
/// WP6, S1): on the quick `beams` demo, whose two fleets close and fire, the
/// pings at the first recorded encounter's instant include it, and none stand
/// an instant before the first one. Its place is the target hull's, read from
/// the frames.
#[test]
fn a_fight_ping_appears_when_its_encounter_begins() {
    use hyades_viewer::pings::{fights, live};
    let demo = hyades_engine::demos::demo("beams", true).unwrap();
    let mut rec = demo.recorder();
    rec.step(usize::MAX);
    let r = Replay::from_json(&rec.finish()).unwrap();
    let f = fights(&r);
    assert!(!f.is_empty(), "the demo's fleets fire");
    let first = f[0].t;
    assert!(live(&r, &f, first - 1e-6).is_empty(), "nothing before the first encounter");
    let now = live(&r, &f, first);
    assert!(!now.is_empty(), "the first encounter pings at its instant");
    let at = r.track(f[0].hull, first, first, 1)[0].pos;
    assert_eq!(now[0].pos, at, "at the target hull's place");
    assert_eq!(live(&r, &f, r.frames.last().unwrap().t).len(), f.len(), "no round ends in a 1-year run");
}
