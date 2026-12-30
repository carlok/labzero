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
