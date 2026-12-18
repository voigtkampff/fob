use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Game,
    Idle,
    Unavailable,
}

#[derive(Default)]
pub struct Session {
    pending: Option<(Presence, Instant)>,
    mode: Mode,
    game_seen: bool,
}

#[derive(Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Ready,
    Gaming,
    Manual,
}

impl Session {
    pub fn gaming(&self) -> bool {
        self.mode == Mode::Gaming
    }

    pub fn manual(&mut self) {
        if self.game_seen {
            self.mode = Mode::Manual;
        }
        self.pending = self
            .pending
            .filter(|(presence, _)| *presence == Presence::Idle);
    }

    pub fn stop(&mut self) {
        *self = Self::default();
    }

    pub fn observe(&mut self, presence: Presence, now: Instant) -> bool {
        match presence {
            Presence::Game => self.game_seen = true,
            Presence::Idle if self.mode == Mode::Ready => self.game_seen = false,
            _ => {}
        }
        let (after, next) = match (&self.mode, presence) {
            (Mode::Ready, Presence::Game) => (Duration::from_secs(2), Mode::Gaming),
            (Mode::Gaming | Mode::Manual, Presence::Idle) => (Duration::from_secs(5), Mode::Ready),
            _ => {
                self.pending = None;
                return false;
            }
        };
        let since = match self.pending {
            Some((previous, since)) if previous == presence => since,
            _ => {
                self.pending = Some((presence, now));
                return false;
            }
        };
        if now.duration_since(since) < after {
            return false;
        }
        let was_gaming = self.gaming();
        self.mode = next;
        self.pending = None;
        self.game_seen = self.mode != Mode::Ready;
        was_gaming != self.gaming()
    }
}

#[cfg(windows)]
#[path = "steam_games/windows.rs"]
mod windows;

#[cfg(windows)]
pub use windows::Detector;

#[cfg(not(windows))]
#[derive(Default)]
pub struct Detector;

#[cfg(not(windows))]
impl Detector {
    pub fn sample(&mut self) -> Presence {
        Presence::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_continuous_start_and_last_exit() {
        let mut session = Session::default();
        let start = Instant::now();
        let mut at = |ms, presence| session.observe(presence, start + Duration::from_millis(ms));
        assert!(!at(0, Presence::Game));
        assert!(!at(1999, Presence::Game));
        assert!(at(2000, Presence::Game));
        assert!(!at(3000, Presence::Game));
        assert!(!at(4000, Presence::Idle));
        assert!(!at(8999, Presence::Idle));
        assert!(!at(9000, Presence::Game));
        assert!(!at(10000, Presence::Idle));
        assert!(at(15000, Presence::Idle));
        assert!(!session.gaming());
    }

    #[test]
    fn unavailable_breaks_both_timers_without_changing_presets() {
        let mut session = Session::default();
        let start = Instant::now();
        let mut at = |s, presence| session.observe(presence, start + Duration::from_secs(s));
        assert!(!at(0, Presence::Game));
        assert!(!at(1, Presence::Unavailable));
        assert!(!at(2, Presence::Game));
        assert!(at(4, Presence::Game));
        assert!(!at(5, Presence::Idle));
        assert!(!at(9, Presence::Unavailable));
        assert!(!at(10, Presence::Idle));
        assert!(at(15, Presence::Idle));
    }

    #[test]
    fn manual_selection_cancels_a_pending_switch_and_suppresses_the_session() {
        let mut session = Session::default();
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        assert!(!session.observe(Presence::Game, at(0)));
        session.manual();
        assert!(!session.observe(Presence::Game, at(2)));
        assert!(!session.observe(Presence::Idle, at(3)));
        assert!(!session.observe(Presence::Unavailable, at(7)));
        assert!(!session.observe(Presence::Game, at(8)));
        assert!(!session.observe(Presence::Idle, at(9)));
        assert!(!session.observe(Presence::Idle, at(14)));
        assert!(!session.observe(Presence::Game, at(15)));
        assert!(session.observe(Presence::Game, at(17)));
        session.manual();
        assert!(!session.gaming());
        assert!(!session.observe(Presence::Game, at(18)));
        assert!(!session.observe(Presence::Game, at(20)));
    }

    #[test]
    fn manual_selection_without_game_evidence_allows_the_first_game() {
        for initial in [None, Some(Presence::Unavailable), Some(Presence::Idle)] {
            let mut session = Session::default();
            let start = Instant::now();
            if let Some(initial) = initial {
                session.observe(initial, start);
            }
            session.manual();
            assert!(!session.observe(Presence::Game, start + Duration::from_secs(1)));
            assert!(session.observe(Presence::Game, start + Duration::from_secs(3)));
        }
    }

    #[test]
    fn game_evidence_survives_signal_loss_but_not_disabling_detection() {
        let mut session = Session::default();
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        assert!(!session.observe(Presence::Game, at(0)));
        assert!(!session.observe(Presence::Unavailable, at(1)));
        session.manual();
        assert!(!session.observe(Presence::Game, at(2)));
        assert!(!session.observe(Presence::Game, at(4)));
        session.stop();
        assert!(!session.observe(Presence::Game, at(5)));
        assert!(session.observe(Presence::Game, at(7)));
    }

    #[test]
    fn closing_while_automatic_restores_and_restarts_the_entry_timer() {
        let mut session = Session::default();
        let start = Instant::now();
        assert!(!session.observe(Presence::Game, start));
        assert!(session.observe(Presence::Game, start + Duration::from_secs(2)));
        session.stop();
        assert!(!session.gaming());
        assert!(!session.observe(Presence::Game, start + Duration::from_secs(30)));
        assert!(session.observe(Presence::Game, start + Duration::from_secs(32)));
    }
}
