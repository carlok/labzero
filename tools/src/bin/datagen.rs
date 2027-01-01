//! Self-play training data: random openings, then fixed-node games, stored whole.
//! Usage: datagen <out.games> <threads> <minutes> <nodes> <seed> <network> <generation> [starts.epd]
//!
//! The file (see `games.rs`) is called `<out.games>.part` until the last game is over.
//! With a file of starting positions, a quarter of the games begin from them, in order.
//! Generation 0 is played by a network of random numbers.

use std::fs::File;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use labzero::board::Board;
use labzero::movegen::generate_legal_moves;
use labzero::search::{SearchLimits, Searcher};
use labzero_tools::games::{fingerprint, Game, GameWriter};

/// A game stops once the score has been at least this large for eight plies.
/// Single positions this good were won 98% of the time; stopping here leaves
/// more of the data for positions that are still being fought over.
const DECIDED: i32 = 700;
/// The scores of younger networks mean too little to end a game.
const FIRST_TRUSTED: u16 = 2;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<u64>().unwrap();
    let (threads, nodes, seed, generation) = (n(1), n(3), n(4), n(6) as u16);
    let end = Instant::now() + Duration::from_secs(n(2) * 60);
    labzero::magic::init();
    let starts = a
        .get(7)
        .map(|p| std::fs::read_to_string(p).expect("starting positions"));
    let starts: Vec<&str> = starts.iter().flat_map(|s| s.lines()).collect();
    let next_start = AtomicUsize::new(0);
    let network = fingerprint(&std::fs::read(&a[5]).expect("network"));
    labzero::nnue::load_from_file(&a[5]).expect("network");
    let part = format!("{}.part", a[0]);
    let out = GameWriter::new(File::create(&part).expect("output"), generation, network);
    let out = Mutex::new(out.expect("write"));
    let [games, positions, real] = [(); 3].map(|()| AtomicU64::new(0));
    let results: [AtomicU64; 3] = Default::default();
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (out, games, positions, results) = (&out, &games, &positions, &results);
            let (starts, next_start, real) = (&starts, &next_start, &real);
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn_scoped(scope, move || {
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
                        let trusted = generation >= FIRST_TRUSTED;
                        let Some(mut g) = start.and_then(|b| game(&mut s, b, nodes, trusted))
                        else {
                            continue;
                        };
                        g.from_real = from_real;
                        let n = out.lock().unwrap().add(&g).expect("write");
                        positions.fetch_add(n as u64, Relaxed);
                        games.fetch_add(1, Relaxed);
                        real.fetch_add(from_real as u64, Relaxed);
                        results[usize::from(g.result)].fetch_add(1, Relaxed);
                    }
                })
                .expect("spawn");
        }
    });
    out.lock().unwrap().finish().expect("write");
    std::fs::rename(part, &a[0]).expect("rename");
    println!(
        "games {games:?} ({real:?} from real positions) positions {positions:?} \
         black/draw/white {results:?}"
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

/// One game. With `trusted` scores it ends as soon as they say who wins, or that nobody does.
fn game(s: &mut Searcher, mut board: Board, nodes: u64, trusted: bool) -> Option<Game> {
    if generate_legal_moves(&board).is_empty() {
        return None;
    }
    let fen = board.to_fen();
    s.clear();
    let start = s.think(&board, SearchLimits::fixed_nodes(nodes * 2), None);
    if start.score.abs() > 500 {
        return None;
    }
    let mut moves = Vec::new();
    let (mut winning, mut drawish) = (0i32, 0);
    let result = loop {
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
        moves.push((mv, r.score as i16));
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
        if trusted && winning.abs() >= 8 {
            break if winning > 0 { 2 } else { 0 };
        }
        if trusted && drawish >= 14 && board.game_ply() > 100 {
            break 1;
        }
        board.make_move(mv);
    };
    Some(Game {
        start: fen,
        moves,
        result,
        from_real: false,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn play(fen: &str, nodes: u64, trusted: bool) -> Option<Game> {
        labzero::magic::init();
        let mut s = Searcher::standalone(1);
        game(&mut s, Board::from_fen(fen).unwrap(), nodes, trusted)
    }

    #[test]
    fn openings_are_random_but_repeatable() {
        let opening = |seed: u64| random_opening(&mut (seed | 1)).map(|b| b.hash);
        assert_eq!(opening(12345), opening(12345));
        let different: HashSet<_> = (0..20).map(|n| opening(n * 1_000_003 + 7)).collect();
        assert!(different.len() > 15);
        let b = random_opening(&mut 99).unwrap();
        assert!((8..=9).contains(&b.game_ply()));
    }

    #[test]
    fn a_game_gives_positions_with_its_result() {
        let start = "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 1";
        let g = play(start, 1_500, true).unwrap();
        let records = g.records();
        assert!(records.len() > 10 && g.result <= 2 && records.len() <= g.moves.len());
        for rec in &records {
            // Seen by the side to move: White's result or the opposite of it.
            assert!([g.result, 2 - g.result].contains(&rec[67]));
            assert!(i16::from_le_bytes([rec[64], rec[65]]).abs() <= 3000);
        }
    }

    #[test]
    fn only_trusted_scores_end_a_game() {
        let starts = [
            "4k3/8/4K3/4P3/8/8/8/8 w - - 0 1",
            "4k3/ppp5/8/8/8/8/PPPP4/4K3 w - - 0 1",
            "4k3/pppp4/8/8/8/8/PPPPP3/4K3 w - - 0 1",
            "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 1",
        ];
        let mut earlier = 0;
        for fen in starts {
            let [Some(short), Some(long)] = [true, false].map(|trusted| play(fen, 300, trusted))
            else {
                continue;
            };
            assert_eq!(short.moves[..], long.moves[..short.moves.len()], "{fen}");
            earlier += usize::from(short.moves.len() < long.moves.len());
        }
        assert!(earlier > 0);
    }

    #[test]
    fn a_game_without_mating_material_is_a_draw() {
        assert_eq!(
            play("8/8/4k3/8/8/3KB3/8/8 w - - 0 1", 300, true)
                .unwrap()
                .result,
            1
        );
    }

    #[test]
    fn hopeless_and_finished_positions_are_left_out() {
        assert!(play("4k3/8/8/8/8/8/8/QQ2K3 w - - 0 1", 300, true).is_none());
        assert!(play("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", 300, true).is_none());
    }
}
