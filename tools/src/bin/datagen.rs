//! Self-play training data: random openings, then fixed-node games.
//! Usage: datagen <out-prefix> <threads> <minutes> <nodes> <seed> [network|-] [starts.epd]
//!
//! With a file of starting positions, a quarter of the games begin from them, in
//! order, and go to `.real` files. The `.tree` files get positions from inside the
//! searches that took at least `TREE_NODES` nodes, without a game result.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use labzero::board::Board;
use labzero::mov::MoveKind;
use labzero::movegen::generate_legal_moves;
use labzero::search::{SearchLimits, Searcher, Visited, MATE_BOUND};
use labzero_tools::record;

/// A game stops once the score has been at least this large for eight plies.
/// Single positions this good were won 98% of the time; stopping here leaves
/// more of the data for positions that are still being fought over.
const DECIDED: i32 = 700;
/// Below this many nodes a score is not much better than the network's own.
const TREE_NODES: u64 = 200;
const NO_RESULT: u8 = 255;

struct Game {
    records: Vec<[u8; 68]>,
    trees: Vec<[u8; 68]>,
    /// 0 for Black, 1 for a draw, 2 for White.
    result: usize,
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<u64>().unwrap();
    let (threads, nodes, seed) = (n(1), n(3), n(4));
    let end = Instant::now() + Duration::from_secs(n(2) * 60);
    labzero::magic::init();
    let starts = a
        .get(6)
        .map(|p| std::fs::read_to_string(p).expect("starting positions"));
    let starts: Vec<&str> = starts.iter().flat_map(|s| s.lines()).collect();
    let next_start = AtomicUsize::new(0);
    if let Some(path) = a.get(5).filter(|p| *p != "-") {
        labzero::nnue::load_from_file(path).expect("network");
    }
    let (games, positions) = (AtomicU64::new(0), AtomicU64::new(0));
    let (real, trees) = (AtomicU64::new(0), AtomicU64::new(0));
    let results: [AtomicU64; 3] = Default::default();
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (a, games, positions, results) = (&a, &games, &positions, &results);
            let (starts, next_start, real, trees) = (&starts, &next_start, &real, &trees);
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn_scoped(scope, move || {
                    let file = |kind: &str| {
                        let path = format!("{}.{t}.{kind}", a[0]);
                        BufWriter::new(File::create(path).expect("output"))
                    };
                    let (mut out, mut real_out, mut tree_out) =
                        (file("bin"), file("real"), file("tree"));
                    let mut s = Searcher::standalone(8);
                    let mut rng = (seed * 1000 + t + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
                    while Instant::now() < end {
                        let from_real = !starts.is_empty() && random(&mut rng, 4) == 0;
                        let start = if from_real {
                            let i = next_start.fetch_add(1, Relaxed);
                            Board::from_fen(starts[i % starts.len()]).ok()
                        } else {
                            random_opening(&mut rng)
                        };
                        let Some(g) = start.and_then(|b| game(&mut s, b, nodes)) else {
                            continue;
                        };
                        let out = if from_real { &mut real_out } else { &mut out };
                        out.write_all(g.records.as_flattened()).expect("write");
                        tree_out.write_all(g.trees.as_flattened()).expect("write");
                        positions.fetch_add(g.records.len() as u64, Relaxed);
                        trees.fetch_add(g.trees.len() as u64, Relaxed);
                        games.fetch_add(1, Relaxed);
                        real.fetch_add(from_real as u64, Relaxed);
                        results[g.result].fetch_add(1, Relaxed);
                    }
                })
                .expect("spawn");
        }
    });
    println!(
        "games {games:?} ({real:?} from real positions) positions {positions:?} \
         tree positions {trees:?} black/draw/white {results:?}"
    );
}

fn random(rng: &mut u64, n: usize) -> usize {
    *rng ^= *rng << 13;
    *rng ^= *rng >> 7;
    *rng ^= *rng << 17;
    (*rng >> 24) as usize % n
}

fn random_opening(rng: &mut u64) -> Option<Board> {
    let mut board = Board::default();
    for _ in 0..8 + random(rng, 2) {
        let moves = generate_legal_moves(&board);
        if moves.is_empty() {
            return None;
        }
        board.make_move(moves[random(rng, moves.len())]);
    }
    Some(board)
}

fn game(s: &mut Searcher, mut board: Board, nodes: u64) -> Option<Game> {
    if generate_legal_moves(&board).is_empty() {
        return None;
    }
    s.clear();
    s.visit_from = 0;
    let start = s.think(&board, SearchLimits::fixed_nodes(nodes * 2), None);
    if start.score.abs() > 500 {
        return None;
    }
    s.visit_from = TREE_NODES;
    s.visited.clear();
    let mut played = HashSet::new();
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
        played.insert(board.hash);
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
    // Each position once, with its longest look, and none that the game itself had.
    let mut longest = BTreeMap::new();
    for v in s
        .visited
        .drain(..)
        .filter(|v| !played.contains(&v.board.hash))
    {
        let known = longest.get(&v.board.hash).map_or(0, |k: &Visited| k.nodes);
        if v.nodes > known {
            longest.insert(v.board.hash, v);
        }
    }
    let trees = longest.values();
    let records = kept
        .iter()
        .filter_map(|(b, cp)| {
            let r = if b.stm.index() == 0 { white } else { 2 - white };
            record(b, *cp, r as u8)
        })
        .collect();
    Some(Game {
        records,
        trees: trees
            .filter_map(|v| record(&v.board, v.score.clamp(-3000, 3000) as i16, NO_RESULT))
            .collect(),
        result: white,
    })
}
