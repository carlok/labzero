//! Runs a search on one or more threads that share the transposition table.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::thread;

use crate::board::Board;
use crate::search::{SearchInfo, SearchLimits, SearchResult, Searcher};
use crate::time::TimeControl;

const STACK_BYTES: usize = 16 << 20;

/// Search with `main` and `threads - 1` helpers; helpers only fill the table.
pub fn run_search(
    main: &mut Searcher,
    threads: usize,
    board: &Board,
    tc: &TimeControl,
    ply_cap: u32,
    on_info: &mut (dyn FnMut(&SearchInfo) + Send),
) -> SearchResult {
    main.signals.done.store(false, Relaxed);
    main.signals.helper_nodes.store(0, Relaxed);
    main.tt.new_search();
    let limits = SearchLimits::new(tc, board, ply_cap);
    if threads <= 1 {
        return main.think(board, limits, Some(on_info));
    }
    let mut helpers = std::mem::take(&mut main.helpers);
    helpers.resize_with(threads - 1, || {
        Searcher::new(Arc::clone(&main.tt), Arc::clone(&main.signals))
    });
    let result = thread::scope(|scope| {
        for helper in &mut helpers {
            let only = limits.only.clone();
            thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, move || {
                    let unlimited = SearchLimits {
                        ply_cap,
                        only,
                        helper: true,
                        ..SearchLimits::fixed(crate::search::MAX_DEPTH)
                    };
                    helper.think(board, unlimited, None);
                })
                .expect("spawn helper");
        }
        let result = main.think(board, limits, Some(on_info));
        main.signals.done.store(true, Relaxed);
        result
    });
    main.helpers = helpers;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fen::STARTPOS_FEN;
    use crate::movegen::generate_legal_moves;
    use std::time::Instant;

    fn search(s: &mut Searcher, threads: usize, fen: &str, tc: &TimeControl) -> SearchResult {
        let board = Board::from_fen(fen).unwrap();
        s.signals.begin(false);
        run_search(s, threads, &board, tc, 0, &mut |_| {})
    }

    fn depth(depth: u32) -> TimeControl {
        TimeControl {
            depth: Some(depth),
            ..Default::default()
        }
    }

    #[test]
    fn several_threads_find_the_mate_and_end_together() {
        for threads in [1, 2, 4] {
            let mut s = Searcher::standalone(8);
            let fen = "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1";
            let r = search(&mut s, threads, fen, &depth(8));
            assert_eq!(r.best_move.unwrap().to_uci(), "d1d8", "{threads} threads");
            assert_eq!(s.helpers.len(), threads - 1);
        }
    }

    #[test]
    fn helpers_do_not_make_a_timed_search_late() {
        let mut s = Searcher::standalone(8);
        let tc = TimeControl {
            movetime_ms: Some(150),
            ..Default::default()
        };
        let start = Instant::now();
        let r = search(&mut s, 3, STARTPOS_FEN, &tc);
        let took = start.elapsed().as_millis();
        assert!((50..1_500).contains(&took), "{took} ms");
        let board = Board::from_fen(STARTPOS_FEN).unwrap();
        assert!(generate_legal_moves(&board).contains(&r.best_move.unwrap()));
    }

    #[test]
    fn threads_can_be_added_and_taken_away_between_moves() {
        let mut s = Searcher::standalone(8);
        for (threads, helpers) in [(3, 2), (2, 1), (4, 3), (1, 3)] {
            let r = search(&mut s, threads, STARTPOS_FEN, &depth(6));
            assert!(r.best_move.is_some() && r.depth >= 6, "{threads} threads");
            assert_eq!(s.helpers.len(), helpers, "{threads} threads");
        }
    }
}
