//! UCI front end. Commands are read on the calling thread while one worker
//! thread searches, so `stop`, `ponderhit` and `isready` are always answered.

use std::io::{self, BufRead, Write};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::board::Board;
use crate::book::Book;
use crate::fen::STARTPOS_FEN;
use crate::mov::Move;
use crate::movegen::generate_legal_moves;
use crate::search::{format_uci_score, SearchInfo, Searcher};
use crate::smp::run_search;
use crate::time::{Signals, TimeControl};
use crate::tt::TranspositionTable;

/// What the CCRL testers find helpful as a default, together with one thread.
const DEFAULT_HASH_MB: usize = 256;
const MAX_HASH_MB: usize = 4096;
const MAX_THREADS: usize = 64;
pub const SEARCH_STACK: usize = 16 << 20;

struct Engine {
    board: Board,
    searcher: Arc<Mutex<Searcher>>,
    signals: Arc<Signals>,
    book: Book,
    threads: usize,
    /// Safety margin taken off every clock we are given.
    overhead_ms: u64,
    ply_cap: u32,
    worker: Option<JoinHandle<()>>,
}

fn say(line: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

pub fn run_uci_loop() {
    crate::magic::init();
    let signals = Arc::new(Signals::default());
    let tt = Arc::new(TranspositionTable::new(DEFAULT_HASH_MB));
    let mut engine = Engine {
        board: Board::from_fen(STARTPOS_FEN).expect("startpos"),
        searcher: Arc::new(Mutex::new(Searcher::new(tt, Arc::clone(&signals)))),
        signals,
        book: Book::new(),
        threads: 1,
        overhead_ms: 10,
        ply_cap: 0,
        worker: None,
    };
    // Touch the network now for the same reason as the attack tables.
    let _ = crate::nnue::active();
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        if !engine.handle(line.trim()) {
            break;
        }
    }
    engine.halt();
}

impl Engine {
    /// Returns false when the engine should exit.
    fn handle(&mut self, line: &str) -> bool {
        let (cmd, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match cmd {
            "uci" => self.identify(),
            "isready" => say("readyok"),
            "ucinewgame" => {
                self.halt();
                self.searcher.lock().unwrap().clear();
            }
            "setoption" => {
                self.halt();
                self.set_option(rest);
            }
            "position" => {
                self.halt();
                match parse_position(rest) {
                    Ok(board) => self.board = board,
                    Err(e) => eprintln!("labzero: {e}"),
                }
            }
            "go" => {
                self.halt();
                self.go(parse_go(rest));
            }
            "why" => {
                self.halt();
                self.why(rest);
            }
            "stop" => self.halt(),
            "ponderhit" => self.signals.ponderhit(),
            "quit" => return false,
            _ => {}
        }
        true
    }

    fn identify(&self) {
        say(&format!("id name labzero {}", env!("CARGO_PKG_VERSION")));
        say("id author labzero");
        say(&format!(
            "option name Hash type spin default {DEFAULT_HASH_MB} min 1 max {MAX_HASH_MB}"
        ));
        say(&format!(
            "option name Threads type spin default 1 min 1 max {MAX_THREADS}"
        ));
        say("option name Ponder type check default false");
        say("option name OwnBook type check default false");
        say("option name BookFile type string default <empty>");
        say("option name NnueFile type string default <embedded>");
        say("option name MoveOverhead type spin default 10 min 0 max 5000");
        say("option name PlyCap type spin default 0 min 0 max 10000");
        if std::env::var_os("LABZERO_TUNE").is_some() {
            for p in crate::tune::ALL {
                say(&format!(
                    "option name {} type spin default {} min {} max {}",
                    p.name, p.default, p.min, p.max
                ));
            }
        }
        say("uciok");
    }

    fn halt(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.signals.stop.store(true, Relaxed);
            let _ = worker.join();
        }
    }

    fn set_option(&mut self, rest: &str) {
        let Some(rest) = rest.trim().strip_prefix("name ") else {
            return;
        };
        let (name, value) = rest.split_once(" value ").unwrap_or((rest, ""));
        let (name, value) = (name.trim(), value.trim());
        let number = value.parse::<u64>().ok();
        match (name.to_ascii_lowercase().as_str(), number) {
            ("hash", Some(mb)) => {
                let mb = (mb as usize).clamp(1, MAX_HASH_MB);
                let mut s = self.searcher.lock().unwrap();
                if s.tt.size_mb() != mb {
                    // Free the old table before allocating the new one; the
                    // helpers hold on to it too.
                    s.helpers.clear();
                    s.tt = Arc::new(TranspositionTable::new(1));
                    s.tt = Arc::new(TranspositionTable::new(mb));
                }
            }
            ("threads", Some(n)) => self.threads = (n as usize).clamp(1, MAX_THREADS),
            ("moveoverhead", Some(ms)) => self.overhead_ms = ms.min(5_000),
            ("plycap", Some(n)) => self.ply_cap = n.min(10_000) as u32,
            ("ownbook", _) => self.book.set_enabled(value.eq_ignore_ascii_case("true")),
            ("bookfile", _) => {
                if let Err(e) = self.book.load_file(std::path::Path::new(value)) {
                    eprintln!("labzero: cannot load book: {e}");
                }
            }
            ("nnuefile", _) if !value.is_empty() && !value.starts_with('<') => {
                if let Err(e) = crate::nnue::load_from_file(value) {
                    eprintln!("{e}");
                }
            }
            _ => {
                if let Ok(v) = value.parse() {
                    crate::tune::set(name, v);
                }
            }
        }
    }

    fn go(&mut self, mut tc: TimeControl) {
        let moves = generate_legal_moves(&self.board);
        if moves.is_empty() {
            say("bestmove 0000");
            return;
        }
        if !tc.ponder && tc.searchmoves.is_empty() {
            if let Some(mv) = self.book.probe(&self.board) {
                say(&format!("bestmove {}", mv.to_uci()));
                return;
            }
        }
        for t in [
            &mut tc.wtime_ms,
            &mut tc.btime_ms,
            &mut tc.movetime_ms,
            &mut tc.free_ms,
        ]
        .into_iter()
        .flatten()
        {
            *t = t.saturating_sub(self.overhead_ms).max(1);
        }
        self.signals.begin(tc.ponder);
        let board = self.board.clone();
        let searcher = Arc::clone(&self.searcher);
        let signals = Arc::clone(&self.signals);
        let (threads, ply_cap) = (self.threads, self.ply_cap);
        let worker = thread::Builder::new()
            .stack_size(SEARCH_STACK)
            .spawn(move || {
                let mut s = searcher.lock().unwrap();
                let result = run_search(&mut s, threads, &board, &tc, ply_cap, &mut print_info);
                // `bestmove` must not be sent before `ponderhit` or `stop`.
                while (signals.pondering.load(Relaxed) || tc.infinite)
                    && !signals.stop.load(Relaxed)
                {
                    thread::sleep(Duration::from_millis(1));
                }
                let best = result.best_move.unwrap_or(moves[0]);
                match result.ponder {
                    Some(p) => say(&format!("bestmove {} ponder {}", best.to_uci(), p.to_uci())),
                    None => say(&format!("bestmove {}", best.to_uci())),
                }
            })
            .expect("spawn search");
        self.worker = Some(worker);
    }
}

impl Engine {
    /// `why [json] [nodes <n>] [<move>]`: explain the best move, or the given one.
    /// Not part of UCI. Always ends with `why end`, also when stopped.
    fn why(&mut self, rest: &str) {
        let mut words = rest.split_whitespace();
        let (mut json, mut nodes, mut mv) = (false, crate::why::DEFAULT_NODES, None);
        while let Some(w) = words.next() {
            match w {
                "json" => json = true,
                "nodes" => nodes = words.next().and_then(|n| n.parse().ok()).unwrap_or(nodes),
                _ => match crate::why::read_move(&self.board, w) {
                    Some(m) => mv = Some(m),
                    None => {
                        say(&format!("why error illegal move {w}"));
                        say("why end");
                        return;
                    }
                },
            }
        }
        self.signals.begin(false);
        let board = self.board.clone();
        let signals = Arc::clone(&self.signals);
        let worker = thread::Builder::new()
            .stack_size(SEARCH_STACK)
            .spawn(move || {
                if let Some(answer) = crate::why::explain(&board, mv, nodes, &[], &signals) {
                    if json {
                        say(&format!("why json {}", answer.json()));
                    } else {
                        for line in answer.text() {
                            say(&format!("why {line}"));
                        }
                    }
                }
                say("why end");
            })
            .expect("spawn search");
        self.worker = Some(worker);
    }
}

fn print_info(i: &SearchInfo) {
    let pv: Vec<String> = i.pv.iter().map(|m| m.to_uci()).collect();
    say(&format!(
        "info depth {} seldepth {} {} nodes {} nps {} hashfull {} time {} pv {}",
        i.depth,
        i.seldepth,
        format_uci_score(i.score) + if i.lower_bound { " lowerbound" } else { "" },
        i.nodes,
        i.nodes * 1000 / i.time_ms.max(1),
        i.hashfull,
        i.time_ms,
        pv.join(" ")
    ));
}

/// The argument of the `position` command.
pub fn parse_position(rest: &str) -> Result<Board, String> {
    let (setup, moves) = match rest.split_once("moves") {
        Some((s, m)) => (s.trim(), m),
        None => (rest.trim(), ""),
    };
    let mut board = if setup == "startpos" {
        Board::from_fen(STARTPOS_FEN)?
    } else {
        Board::from_fen(setup.strip_prefix("fen").unwrap_or(setup).trim())?
    };
    for uci in moves.split_whitespace() {
        let mv = resolve_uci_move(&board, uci).ok_or_else(|| format!("illegal move {uci}"))?;
        board.make_move(mv);
    }
    Ok(board)
}

fn resolve_uci_move(board: &Board, uci: &str) -> Option<Move> {
    let want = Move::from_uci(uci)?;
    generate_legal_moves(board)
        .into_iter()
        .find(|m| m.from == want.from && m.to == want.to && m.promotion == want.promotion)
}

fn parse_go(rest: &str) -> TimeControl {
    let mut tc = TimeControl::default();
    let mut it = rest.split_whitespace().peekable();
    while let Some(k) = it.next() {
        let mut number = || {
            let v = it.peek()?.parse::<i64>().ok()?;
            it.next();
            Some(v.max(0) as u64)
        };
        match k {
            "depth" => tc.depth = number().map(|v| v as u32),
            "nodes" => tc.nodes = number(),
            "movetime" => tc.movetime_ms = number(),
            "wtime" => tc.wtime_ms = number(),
            "btime" => tc.btime_ms = number(),
            "winc" => tc.winc_ms = number(),
            "binc" => tc.binc_ms = number(),
            "movestogo" => tc.movestogo = number().map(|v| v as u32),
            "free" => tc.free_ms = number(),
            "bank" => tc.bank_ms = number(),
            "infinite" => tc.infinite = true,
            "searchmoves" => {
                while let Some(mv) = it.peek().and_then(|w| Move::from_uci(w)) {
                    tc.searchmoves.push(mv);
                    it.next();
                }
            }
            "ponder" => tc.ponder = true,
            _ => {}
        }
    }
    if tc.movetime_ms.is_none()
        && tc.wtime_ms.is_none()
        && tc.btime_ms.is_none()
        && tc.free_ms.is_none()
        && tc.depth.is_none()
        && tc.nodes.is_none()
    {
        tc.infinite = true;
    }
    tc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bank_clock_and_ponder() {
        let tc = parse_go("ponder free 1000 bank 54321");
        assert!(tc.ponder && !tc.infinite);
        assert_eq!((tc.free_ms, tc.bank_ms), (Some(1000), Some(54321)));
    }

    #[test]
    fn negative_clock_counts_as_zero() {
        assert_eq!(parse_go("wtime -15 btime 20").wtime_ms, Some(0));
    }

    #[test]
    fn position_with_moves_tracks_game_ply() {
        let b = parse_position(&format!("fen {STARTPOS_FEN} moves e2e4 e7e5 g1f3")).unwrap();
        assert_eq!(b.game_ply(), 3);
        assert!(parse_position("startpos moves e2e5").is_err());
    }
}
