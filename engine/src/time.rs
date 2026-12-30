//! Search limits and clock handling, shared between the UCI thread and the
//! search so that `stop` and `ponderhit` take effect while thinking.

use crate::mov::Move;
use crate::tune::{ClockHard, ClockInc, ClockMoves};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

#[derive(Clone, Debug, Default)]
pub struct TimeControl {
    pub movetime_ms: Option<u64>,
    pub wtime_ms: Option<u64>,
    pub btime_ms: Option<u64>,
    pub winc_ms: Option<u64>,
    pub binc_ms: Option<u64>,
    pub movestogo: Option<u32>,
    pub depth: Option<u32>,
    pub nodes: Option<u64>,
    pub infinite: bool,
    pub ponder: bool,
    /// Per-move time that is free and does not carry over (`go free <ms>`).
    pub free_ms: Option<u64>,
    /// Reserve that is only spent beyond the free time (`go ... bank <ms>`).
    pub bank_ms: Option<u64>,
    /// Look only at these moves (`go searchmoves ...`); empty for all.
    pub searchmoves: Vec<Move>,
}

/// Time since the program started. A web page has no clock for us, so there it
/// always reads zero and searches are limited by nodes instead.
#[cfg(not(target_arch = "wasm32"))]
struct Epoch(std::time::Instant);
#[cfg(target_arch = "wasm32")]
struct Epoch;

#[cfg(not(target_arch = "wasm32"))]
impl Epoch {
    fn start() -> Self {
        Self(std::time::Instant::now())
    }

    fn micros(&self) -> u64 {
        self.0.elapsed().as_micros() as u64
    }
}

#[cfg(target_arch = "wasm32")]
impl Epoch {
    fn start() -> Self {
        Self
    }

    fn micros(&self) -> u64 {
        0
    }
}

/// Cross-thread signals for one engine process.
pub struct Signals {
    epoch: Epoch,
    start_us: AtomicU64,
    pub stop: AtomicBool,
    pub pondering: AtomicBool,
    /// The main thread has finished, so its helpers should stop too. Not the same as
    /// `stop`: after `go ponder` or `go infinite` the answer still has to wait.
    pub done: AtomicBool,
    /// Positions searched by the helpers so far.
    pub helper_nodes: AtomicU64,
}

impl Default for Signals {
    fn default() -> Self {
        Self {
            epoch: Epoch::start(),
            start_us: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            pondering: AtomicBool::new(false),
            done: AtomicBool::new(false),
            helper_nodes: AtomicU64::new(0),
        }
    }
}

impl Signals {
    /// Arm for a new search; the clock starts now.
    pub fn begin(&self, ponder: bool) {
        self.restart_clock();
        self.stop.store(false, Relaxed);
        self.pondering.store(ponder, Relaxed);
    }

    /// The pondered move was played: our own clock starts running now.
    pub fn ponderhit(&self) {
        self.restart_clock();
        self.pondering.store(false, Relaxed);
    }

    fn restart_clock(&self) {
        self.start_us.store(self.epoch.micros(), Relaxed);
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.epoch
            .micros()
            .saturating_sub(self.start_us.load(Relaxed))
            / 1000
    }
}

/// How long one move may take, in milliseconds from the start of our clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Time that costs nothing: never stop earlier than this.
    pub floor: u64,
    /// Normal spending on top of `floor`; scaled by how settled the move is.
    pub share: u64,
    /// Never think longer than this.
    pub hard: u64,
}

impl Budget {
    /// `None` when the search is not limited by time. A `movetime` that comes
    /// together with clocks is an upper limit, not a target.
    pub fn new(tc: &TimeControl, white: bool, own_moves_left: Option<u32>) -> Option<Self> {
        let clock = Self::from_clock(tc, white, own_moves_left);
        match (tc.movetime_ms.map(|ms| ms.max(1)), clock) {
            (Some(cap), Some(b)) => Some(Self {
                floor: b.floor.min(cap),
                share: b.share,
                hard: b.hard.min(cap),
            }),
            (Some(ms), None) => Some(Self {
                floor: ms,
                share: 0,
                hard: ms,
            }),
            (None, clock) => clock,
        }
    }

    fn from_clock(tc: &TimeControl, white: bool, own_moves_left: Option<u32>) -> Option<Self> {
        let left = own_moves_left.unwrap_or(u32::MAX).max(1) as u64;
        if let Some(free) = tc.free_ms {
            let bank = tc.bank_ms.unwrap_or(0);
            // Spend a fixed fraction of what is left, so early middlegame
            // moves get the most and the bank never quite runs out.
            let share = bank / left.min(22);
            let hard = free + (share * 4).min(bank / 3);
            return Some(Self {
                floor: free.max(1),
                share,
                hard: hard.max(1),
            });
        }
        let (time, inc) = if white {
            (tc.wtime_ms, tc.winc_ms)
        } else {
            (tc.btime_ms, tc.binc_ms)
        };
        let (time, inc) = (time?, inc.unwrap_or(0));
        let usable = time.saturating_sub(30.min(time / 4)).max(1);
        let moves = tc
            .movestogo
            .map_or(ClockMoves.get() as u64, |m| m.max(1) as u64)
            .min(left);
        let share = (usable / moves + inc * ClockInc.get() as u64 / 100)
            .min(usable * 3 / 4)
            .max(1);
        let hard = if moves == 1 {
            share
        } else {
            (share * ClockHard.get() as u64).min(usable / 2)
        };
        Some(Self {
            floor: 0,
            share,
            hard: hard.max(1),
        })
    }

    /// Target for a move whose difficulty is `percent` of a normal one.
    pub fn target(&self, percent: u64) -> u64 {
        (self.floor + self.share * percent / 100).min(self.hard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_window_is_always_used_and_bank_never_overdrawn() {
        for bank in [0, 10, 500, 5_000, 60_000] {
            let tc = TimeControl {
                free_ms: Some(900),
                bank_ms: Some(bank),
                ..Default::default()
            };
            let b = Budget::new(&tc, true, None).unwrap();
            assert_eq!(b.floor, 900);
            assert!(b.hard >= 900 && b.hard <= 900 + bank);
            assert!(b.target(0) == 900 && b.target(1000) <= b.hard);
        }
    }

    #[test]
    fn movetime_next_to_a_clock_is_only_a_cap() {
        let mut tc = TimeControl {
            wtime_ms: Some(60_000),
            btime_ms: Some(60_000),
            movetime_ms: Some(30_000),
            ..Default::default()
        };
        let b = Budget::new(&tc, true, None).unwrap();
        assert!(b.target(100) < 5_000, "{b:?}");
        tc.movetime_ms = Some(200);
        assert_eq!(Budget::new(&tc, true, None).unwrap().hard, 200);
    }

    #[test]
    fn movetime_is_used_in_full() {
        let tc = TimeControl {
            movetime_ms: Some(250),
            ..Default::default()
        };
        let b = Budget::new(&tc, true, None).unwrap();
        assert_eq!((b.target(10), b.hard), (250, 250));
    }

    #[test]
    fn clock_budget_stays_inside_remaining_time() {
        for (time, inc) in [(1u64, 0u64), (50, 0), (1_000, 2_000), (180_000, 2_000)] {
            let tc = TimeControl {
                btime_ms: Some(time),
                binc_ms: Some(inc),
                ..Default::default()
            };
            let b = Budget::new(&tc, false, None).unwrap();
            assert!(b.hard <= time.max(1), "{time}+{inc}: {b:?}");
        }
    }
}
