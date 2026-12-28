//! Self-play training data: random openings, then fixed-node games.
//! Usage: datagen <out-prefix> <threads> <minutes> <nodes> <seed> [network]

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use labzero::board::Board;
use labzero::mov::MoveKind;
use labzero::movegen::generate_legal_moves;
use labzero::search::{SearchLimits, Searcher, MATE_BOUND};
use labzero_tools::record;

/// A game stops once the score has been at least this large for eight plies.
/// Single positions this good were won 98% of the time; stopping here leaves
/// more of the data for positions that are still being fought over.
const DECIDED: i32 = 700;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<u64>().unwrap();
    let (threads, nodes, seed) = (n(1), n(3), n(4));
    let end = Instant::now() + Duration::from_secs(n(2) * 60);
    labzero::magic::init();
    if let Some(path) = a.get(5) {
        labzero::nnue::load_from_file(path).expect("network");
    }
    let (games, positions) = (AtomicU64::new(0), AtomicU64::new(0));
    let results: [AtomicU64; 3] = Default::default();
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (a, games, positions, results) = (&a, &games, &positions, &results);
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn_scoped(scope, move || {
                    let path = format!("{}.{t}.bin", a[0]);
                    let mut out = BufWriter::new(File::create(path).expect("output"));
                    let mut s = Searcher::standalone(8);
                    let mut rng = (seed * 1000 + t + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
                    while Instant::now() < end {
                        if let Some((recs, r)) = game(&mut s, &mut rng, nodes) {
                            for rec in &recs {
                                out.write_all(rec).expect("write");
                            }
                            positions.fetch_add(recs.len() as u64, Relaxed);
                            games.fetch_add(1, Relaxed);
                            results[r].fetch_add(1, Relaxed);
                        }
                    }
                })
                .expect("spawn");
        }
    });
    println!("games {games:?} positions {positions:?} black/draw/white {results:?}");
}

fn game(s: &mut Searcher, rng: &mut u64, nodes: u64) -> Option<(Vec<[u8; 68]>, usize)> {
    let mut random = |n: usize| {
        *rng ^= *rng << 13;
        *rng ^= *rng >> 7;
        *rng ^= *rng << 17;
        (*rng >> 24) as usize % n
    };
    let mut board = Board::default();
    for _ in 0..8 + random(2) {
        let moves = generate_legal_moves(&board);
        if moves.is_empty() {
            return None;
        }
        board.make_move(moves[random(moves.len())]);
    }
    if generate_legal_moves(&board).is_empty() {
        return None;
    }
    s.clear();
    let start = s.think(&board, SearchLimits::fixed_nodes(nodes * 2), None);
    if start.score.abs() > 500 {
        return None;
    }
    let mut kept: Vec<(Board, i16)> = Vec::new();
    let (mut winning, mut drawish) = (0i32, 0);
    let white = loop {
        if generate_legal_moves(&board).is_empty() {
            break match (board.in_check(board.stm), board.stm.index()) {
                (false, _) => 1,
                (true, 0) => 0,
                (true, _) => 2,
            };
        }
        if board.is_draw() || board.game_ply() >= 400 {
            break 1;
        }
        s.tt.new_search();
        let r = s.think(&board, SearchLimits::fixed_nodes(nodes), None);
        let mv = r.best_move?;
        if matches!(
            mv.kind,
            MoveKind::Quiet | MoveKind::DoublePush | MoveKind::Castle
        ) && !board.in_check(board.stm)
            && r.score.abs() < MATE_BOUND
        {
            let mut b = board.clone();
            b.rep_keys = Vec::new();
            kept.push((b, r.score.clamp(-3000, 3000) as i16));
        }
        let view = if board.stm.index() == 0 {
            r.score
        } else {
            -r.score
        };
        winning = match view {
            v if v >= DECIDED => winning.max(0) + 1,
            v if v <= -DECIDED => winning.min(0) - 1,
            _ => 0,
        };
        drawish = if view.abs() <= 5 { drawish + 1 } else { 0 };
        if winning.abs() >= 8 {
            break if winning > 0 { 2 } else { 0 };
        }
        if drawish >= 14 && board.game_ply() > 100 {
            break 1;
        }
        board.make_move(mv);
    };
    let recs = kept
        .iter()
        .filter_map(|(b, cp)| {
            let r = if b.stm.index() == 0 { white } else { 2 - white };
            record(b, *cp, r as u8)
        })
        .collect();
    Some((recs, white))
}
