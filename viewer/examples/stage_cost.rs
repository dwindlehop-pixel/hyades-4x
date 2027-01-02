//! **What the juicy mode works out on the processor, by part**
//! (`docs/Hyades_interface.md` §7.3): packing one replay interval's ships, the
//! still lights, and a frame that changes neither. The median of 21 runs each.
//!
//! Run: `cargo run --release -p hyades-viewer --example stage_cost -- replay.json`.
use hyades_viewer::app::{Mode, Viewer};
use hyades_viewer::swarm::Swarm;
use hyades_viewer::tactical::Pick;
use std::time::Instant;

fn median_ms(mut f: impl FnMut(usize)) -> f64 {
    let mut ms: Vec<f64> = (0..21)
        .map(|i| {
            let t = Instant::now();
            f(i);
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    ms[10]
}

fn main() {
    let path = std::env::args().nth(1).expect("a replay file");
    let text = std::fs::read_to_string(path).expect("the replay reads");
    let t = Instant::now();
    let mut v = Viewer::load(&text, 1280.0, 800.0).expect("the replay loads");
    println!("load        {:8.2} ms", t.elapsed().as_secs_f64() * 1e3);
    v.mode = Mode::Juicy;
    let (mut ships, last) = (0, v.replay.frames.len() - 1);
    let ms = median_ms(|i| ships = Swarm::pack(&v.replay, last.saturating_sub(1 + i % 2), None).ships.len());
    println!("pack        {ms:8.2} ms, {ships} ships");
    let ms = median_ms(|i| {
        v.camera.pan(if i % 2 == 0 { 1.0 } else { -1.0 }, 0.0);
        v.prepare_lights();
    });
    println!("still layer {ms:8.2} ms");
    println!("frame       {:8.2} ms", median_ms(|_| v.prepare_lights()));
    v.selected = v.replay.frames[0].rows.first().map(|r| Pick::Hull(r.id));
    println!("inspector   {:8.2} ms", median_ms(|_| drop(v.inspector())));
}
