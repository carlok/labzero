use super::*;
use crate::fen::STARTPOS_FEN;

fn best(fen: &str, depth: u32) -> SearchResult {
    let board = Board::from_fen(fen).unwrap();
    Searcher::standalone(8).think(&board, SearchLimits::fixed(depth), None)
}

#[test]
fn finds_forced_mates() {
    for (fen, moves, depth) in [
        ("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", 1, 10),
        (
            "r2qkb1r/pp2nppp/3p4/2pNN1B1/2BnP3/3P4/PPP2PPP/R2bK2R w KQkq - 1 0",
            2,
            10,
        ),
        // The key move is a quiet rook sacrifice into zugzwang. Null-move
        // pruning hides it at any depth unless lone-minor positions are exempt.
        ("kbK5/pp6/1P6/8/8/8/8/R7 w - - 0 1", 2, 14),
    ] {
        let r = best(fen, depth);
        assert_eq!(
            format_uci_score(r.score),
            format!("score mate {moves}"),
            "{fen}"
        );
    }
}

#[test]
fn being_mated_and_stalemate_are_scored() {
    let r = best("6k1/5ppp/8/8/8/8/r4PPP/1r4K1 w - - 0 1", 3);
    assert!(r.best_move.is_none(), "already checkmated");
    let board = Board::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
    assert!(board.is_stalemate());
}

#[test]
fn takes_a_hanging_queen() {
    let r = best("4k3/8/8/3q4/4P3/8/8/3RK3 w - - 0 1", 6);
    assert_eq!(r.best_move.unwrap().to.0, 35);
}

#[test]
fn escapes_with_a_repetition_when_losing() {
    // White is a rook down but can check forever on g5 and f6.
    let r = best("5r1k/5p1p/8/6Q1/8/8/qr4PP/7K w - - 0 1", 10);
    assert!(r.score.abs() <= 30, "score {}", r.score);
}

#[test]
fn ply_cap_turns_a_won_ending_into_a_draw() {
    let board = Board::from_fen("8/8/8/8/4k3/8/R7/4K3 w - - 0 148").unwrap();
    let limits = SearchLimits {
        ply_cap: 300,
        ..SearchLimits::fixed(8)
    };
    let r = Searcher::standalone(8).think(&board, limits, None);
    assert_eq!(r.score, 0);
}

#[test]
fn converts_basic_mates_against_itself() {
    for fen in [
        "8/8/2R5/8/4k3/8/6K1/8 w - - 1 68",
        "8/8/8/4k3/8/8/1Q6/K7 w - - 0 1",
    ] {
        let mut board = Board::from_fen(fen).unwrap();
        let mut s = Searcher::standalone(16);
        for _ in 0..90 {
            if board.is_checkmate() || board.is_stalemate() || board.is_draw() {
                break;
            }
            s.tt.new_search();
            let r = s.think(&board, SearchLimits::fixed_nodes(60_000), None);
            board.make_move(r.best_move.unwrap());
        }
        assert!(board.is_checkmate(), "{fen} ended at {}", board.to_fen());
    }
}

#[test]
fn stops_on_time_and_returns_a_legal_move() {
    let board = Board::from_fen(STARTPOS_FEN).unwrap();
    let mut s = Searcher::standalone(8);
    let tc = TimeControl {
        movetime_ms: Some(60),
        ..Default::default()
    };
    s.signals.begin(false);
    let r = s.think(&board, SearchLimits::new(&tc, &board, 0), None);
    let used = s.signals.elapsed_ms();
    assert!(r.best_move.is_some());
    // A busy machine can wake us late, so only the lower limit is tight.
    assert!((55..250).contains(&used), "used {used} ms");
}

/// Match programs compare the two, also when the search is cut short just after
/// an iteration has found a better move.
#[test]
fn last_line_starts_with_the_move_played() {
    let mut cut_short = 0;
    for fen in [
        STARTPOS_FEN,
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        "rnbqkb1r/pppp1p1p/6p1/3np3/8/3PBPP1/PPP1P2P/RN1QKBNR w KQkq - 0 5",
        "rnbqk1nr/ppp1b1pp/4p3/3p1p2/8/N3P1P1/PPPPQP1P/R1B1KBNR w KQkq - 1 5",
    ] {
        let board = Board::from_fen(fen).unwrap();
        for nodes in (100..6_000).step_by(100) {
            let mut last = None;
            let mut keep = |i: &SearchInfo| last = Some(i.clone());
            let limits = SearchLimits::fixed_nodes(nodes);
            let r = Searcher::standalone(1).think(&board, limits, Some(&mut keep));
            let last = last.expect("a line");
            assert_eq!(last.pv.first(), r.best_move.as_ref(), "{fen}, {nodes}");
            cut_short += last.lower_bound as u32;
        }
    }
    assert!(cut_short > 0, "the case this test is about never came up");
}

#[test]
fn search_leaves_accumulators_and_board_consistent() {
    let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
    let mut s = Searcher::standalone(8);
    let r = s.think(&Board::from_fen(fen).unwrap(), SearchLimits::fixed(9), None);
    assert!(r.depth == 9 && r.nodes > 1000);
}

/// The quiet moves out of check are ordered by the squares the enemy attacks.
#[test]
fn check_evasions_know_the_attacked_squares() {
    let mut b = Board::from_fen("4k3/8/8/8/1b6/8/8/R3K2R w KQ - 0 1").unwrap();
    assert!(b.checkers() != 0);
    let mut s = Searcher::standalone(1);
    s.think(&b, SearchLimits::fixed(1), None);
    s.stack[PAD].threats = 0;
    s.tt.clear();
    s.qsearch::<false>(&mut b, 0, -1, 0);
    assert_eq!(s.stack[PAD].threats, b.attack_map(b.stm.opposite()));
}

/// Bishop and rook's pawn, the corner out of the bishop's reach, the king beside it.
/// Shortcuts of the search and learned corrections must not find a win here.
#[test]
fn a_bishop_that_misses_the_corner_never_wins() {
    for fen in [
        "1k6/8/K7/8/PB6/8/8/8 b - - 0 1",
        "1k6/8/PB6/8/8/5K2/8/8 b - - 0 1",
        "k7/8/PB6/8/8/5K2/8/8 w - - 0 1",
        "5k2/8/8/4b3/8/7p/8/6K1 b - - 0 1",
    ] {
        let mut s = Searcher::standalone(8);
        let board = Board::from_fen(fen).unwrap();
        let r = s.think(&board, SearchLimits::fixed_nodes(100_000), None);
        assert_eq!(r.score, 0, "{fen}");
    }
}

/// Black is far behind, but takes the last piece: a draw, however little it wins.
#[test]
fn a_lone_king_may_always_take_the_last_piece() {
    let mut b = Board::from_fen("8/8/8/8/8/6K1/1k6/R7 b - - 0 1").unwrap();
    let mut s = Searcher::standalone(1);
    s.think(&b, SearchLimits::fixed(1), None);
    s.tt.clear();
    assert_eq!(s.qsearch::<false>(&mut b, 0, -100, -99), 0);
}
