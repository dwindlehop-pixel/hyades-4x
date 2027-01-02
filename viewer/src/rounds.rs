//! **Rounds** (`docs/Hyades_presentation.md` WP5): where the clock stands in
//! the match's round structure, read from the replay's round schedule, and
//! the cards each round's barrier applied.
//!
//! The engine has one card per seat per barrier today; the three card steps
//! of WP5 wait on #432. What this module shows is therefore the round and its
//! barrier, never a step.

use crate::replay::{Event, Replay};

/// A round barrier schedule: the first barrier's year and the years between
/// barriers, as the replay header carries them. Rounds are numbered from 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rounds {
    pub first: f64,
    pub every: f64,
    /// The run's end, years: no barrier fires after it.
    pub end: f64,
}

/// One seat's card at a barrier: the log sentence, or `None` for no card.
#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    pub seat: usize,
    pub text: Option<String>,
}

/// A barrier's events and the clock are written with a few decimals, so a
/// card belongs to the barrier it lies within this many years of.
const AT_BARRIER_YEARS: f64 = 1e-3;

impl Rounds {
    pub fn of(replay: &Replay) -> Option<Rounds> {
        let [first, every] = replay.meta.rounds?;
        Some(Rounds { first, every, end: replay.meta.horizon_years })
    }

    /// The year round `r` (from 1) opens at.
    pub fn barrier(&self, r: u32) -> f64 {
        self.first + self.every * f64::from(r.saturating_sub(1))
    }

    /// The round the clock is in: the latest barrier at or before `t`, or
    /// `None` in the card-free opening.
    pub fn round_at(&self, t: f64) -> Option<u32> {
        if t + AT_BARRIER_YEARS < self.first {
            return None;
        }
        Some(((t + AT_BARRIER_YEARS - self.first) / self.every).floor() as u32 + 1)
    }

    /// The next barrier after `t`, if one fires before the run ends: the end
    /// of the current round's presentation.
    pub fn next_barrier(&self, t: f64) -> Option<f64> {
        let next = self.barrier(self.round_at(t).map_or(1, |r| r + 1));
        (next <= self.end + AT_BARRIER_YEARS).then_some(next)
    }

    /// Every seat's card at round `r`'s barrier, seat by seat. A seat with
    /// no card there reads `None`.
    pub fn plays(&self, r: u32, seats: usize, events: &[Event]) -> Vec<Play> {
        let at = self.barrier(r);
        let mut plays: Vec<Play> = (0..seats).map(|seat| Play { seat, text: None }).collect();
        for e in events.iter().filter(|e| e.kind == "CardPlayed" && (e.t - at).abs() <= AT_BARRIER_YEARS) {
            if let Some(p) = e.seat.and_then(|s| plays.get_mut(s)) {
                p.text = Some(e.text.clone());
            }
        }
        plays
    }

    /// The status line's segment: the round, and the years to the next
    /// barrier.
    pub fn status(&self, t: f64) -> String {
        let here = match self.round_at(t) {
            None => "opening".to_string(),
            Some(r) => format!("round {r}"),
        };
        match self.next_barrier(t) {
            Some(next) => format!("{here} · next cards in {:.0} yr", (next - t).max(0.0)),
            None => format!("{here} · no more cards"),
        }
    }
}

/// **The round's cards**, for the cards panel: a header line naming the
/// round, then one line per seat, `P{seat} \t sentence`, with `no card` for a
/// seat that played none. Only the round the clock is in: the next round's
/// cards are not transmitted until its planning ends, so showing them earlier
/// would break S1. Empty in the opening and for a replay with no rounds.
pub fn round_cards(replay: &Replay, t: f64) -> String {
    let Some(rounds) = Rounds::of(replay) else { return String::new() };
    let Some(r) = rounds.round_at(t) else { return String::new() };
    let mut out = format!("Round {r} · cards at {:.0} yr\n", rounds.barrier(r));
    for p in rounds.plays(r, replay.seats.len(), &replay.events) {
        out.push_str(&format!("P{}\t{}\n", p.seat, p.text.as_deref().unwrap_or("no card")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rounds() -> Rounds {
        Rounds { first: 200.0, every: 400.0, end: 1000.0 }
    }

    #[test]
    fn the_opening_is_before_the_first_barrier_and_a_barrier_opens_its_round() {
        let r = rounds();
        assert_eq!(r.round_at(0.0), None);
        assert_eq!(r.round_at(199.9), None);
        assert_eq!(r.round_at(200.0), Some(1), "a barrier's own instant is its round");
        assert_eq!(r.round_at(599.9), Some(1));
        assert_eq!(r.round_at(600.0), Some(2));
        assert_eq!(r.barrier(1), 200.0);
        assert_eq!(r.barrier(3), 1000.0);
    }

    #[test]
    fn the_next_barrier_is_the_end_of_the_round_and_none_fires_past_the_run() {
        let r = rounds();
        assert_eq!(r.next_barrier(0.0), Some(200.0));
        assert_eq!(r.next_barrier(200.0), Some(600.0));
        assert_eq!(r.next_barrier(700.0), Some(1000.0));
        assert_eq!(r.next_barrier(1000.0), None);
        assert_eq!(r.status(150.0), "opening · next cards in 50 yr");
        assert_eq!(r.status(1000.0), "round 3 · no more cards");
    }

    #[test]
    fn a_seat_with_no_card_at_the_barrier_reads_none() {
        let ev = |t: f64, seat: usize, text: &str| Event {
            t,
            category: 5,
            kind: "CardPlayed".into(),
            seat: Some(seat),
            text: text.into(),
            hull: None,
        };
        let events = [ev(200.0, 1, "P1 played Growth Balanced (card 4), no target, round 1"), ev(600.0, 0, "later")];
        let plays = rounds().plays(1, 3, &events);
        assert_eq!(plays.len(), 3);
        assert_eq!(plays[0].text, None, "seat 0's card is in round 2, not 1");
        assert_eq!(plays[1].text.as_deref(), Some("P1 played Growth Balanced (card 4), no target, round 1"));
        assert_eq!(plays[2].text, None);
    }
}
