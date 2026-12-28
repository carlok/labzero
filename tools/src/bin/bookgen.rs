//! Build an opening book from labzero's own long searches (no game database).
//! For each colour: one move of ours per position, several plausible replies.
//! Usage: bookgen <threads> <nodes> <widths e.g. 5,4,3,3,2> <out>

use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

use labzero::board::Board;
use labzero::mov::Move;
use labzero::movegen::generate_legal_moves;
use labzero::search::{SearchLimits, Searcher};

/// Replies this much worse than the best one are not worth preparing for.
const MARGIN: i32 = 45;

#[derive(Clone)]
struct Node {
    board: Board,
    line: String,
}

impl Node {
    fn after(&self, mv: Move, ours: bool) -> Self {
        let mut n = self.clone();
        n.board.make_move(mv);
        let _ = write!(n.line, "{}{} ", if ours { "" } else { "!" }, mv.to_uci());
        n
    }
}

/// Apply `f` to every node on `threads` workers; results keep their order.
fn map<T: Send>(
    threads: usize,
    nodes: &[Node],
    f: impl Fn(&mut Searcher, &Node) -> T + Sync,
) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<T>>> = Mutex::new(nodes.iter().map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn_scoped(scope, || {
                    let mut s = Searcher::standalone(128);
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        let Some(n) = nodes.get(i) else { return };
                        s.clear();
                        let r = f(&mut s, n);
                        out.lock().unwrap()[i] = Some(r);
                    }
                })
                .expect("spawn");
        }
    });
    out.into_inner().unwrap().into_iter().flatten().collect()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let threads: usize = a[0].parse().unwrap();
    let nodes: u64 = a[1].parse().unwrap();
    let widths: Vec<usize> = a[2].split(',').map(|w| w.parse().unwrap()).collect();
    labzero::magic::init();
    let mut text = String::from("# labzero's own analysis; built by tools/src/bin/bookgen.rs\n");
    for white in [true, false] {
        let mut seen = HashSet::new();
        let mut level = vec![Node {
            board: Board::default(),
            line: String::new(),
        }];
        let mut widths = widths.iter();
        let mut our_turn = white;
        loop {
            if our_turn {
                level = map(threads, &level, |s, n| {
                    let r = s.think(&n.board, SearchLimits::fixed_nodes(nodes), None);
                    r.best_move.map(|m| n.after(m, true))
                })
                .into_iter()
                .flatten()
                .collect();
                for n in &level {
                    text.push_str(n.line.trim_end());
                    text.push('\n');
                }
                eprintln!("{} positions answered", level.len());
            } else {
                let Some(&width) = widths.next() else { break };
                level = map(threads, &level, |s, n| {
                    let mut replies: Vec<(i32, Move)> = generate_legal_moves(&n.board)
                        .into_iter()
                        .map(|m| {
                            let child = n.after(m, false);
                            let r =
                                s.think(&child.board, SearchLimits::fixed_nodes(nodes / 20), None);
                            (-r.score, m)
                        })
                        .collect();
                    replies.sort_by_key(|&(score, _)| -score);
                    let best = replies.first().map_or(0, |r| r.0);
                    replies
                        .into_iter()
                        .filter(|r| r.0 >= best - MARGIN)
                        .take(width)
                        .map(|(_, m)| n.after(m, false))
                        .collect::<Vec<_>>()
                })
                .into_iter()
                .flatten()
                .filter(|n| !generate_legal_moves(&n.board).is_empty() && seen.insert(n.board.hash))
                .collect();
            }
            our_turn = !our_turn;
        }
    }
    std::fs::write(&a[3], text).expect("write book");
}
