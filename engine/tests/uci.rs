//! Talks to the real program, as a chess GUI does.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

const MATE_IN_ONE: &str = "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1";

struct Gui {
    engine: Child,
    to: ChildStdin,
    from: Receiver<String>,
}

impl Gui {
    fn start() -> Self {
        let mut engine = Command::new(env!("CARGO_BIN_EXE_labzero"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(engine.stdout.take().unwrap()).lines();
        let (tx, from) = channel();
        std::thread::spawn(move || lines.map_while(Result::ok).all(|l| tx.send(l).is_ok()));
        let to = engine.stdin.take().unwrap();
        Self { engine, to, from }
    }

    fn send(&mut self, line: &str) {
        writeln!(self.to, "{line}").unwrap();
    }

    /// All lines up to the first that starts with `word`, or `None` after `ms`.
    fn until(&mut self, word: &str, ms: u64) -> Option<Vec<String>> {
        let mut lines = Vec::new();
        loop {
            let line = self.from.recv_timeout(Duration::from_millis(ms)).ok()?;
            let done = line.starts_with(word);
            lines.push(line);
            if done {
                return Some(lines);
            }
        }
    }
}

impl Drop for Gui {
    /// Asks the engine to leave, and makes it if it does not.
    fn drop(&mut self) {
        let _ = writeln!(self.to, "quit");
        for _ in 0..500 {
            if matches!(self.engine.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.engine.kill();
        let _ = self.engine.wait();
    }
}

/// A search that ends by itself must still wait for `ponderhit` or `stop`.
#[test]
fn bestmove_waits_while_pondering() {
    for threads in [1, 2] {
        for (go, release) in [
            ("go ponder wtime 60000 btime 60000", "ponderhit"),
            ("go ponder wtime 60000 btime 60000", "stop"),
            ("go infinite", "stop"),
        ] {
            let mut gui = Gui::start();
            gui.send(&format!("setoption name Threads value {threads}"));
            gui.send(&format!("position fen {MATE_IN_ONE}"));
            gui.send(go);
            let early = gui.until("bestmove", 700);
            assert!(early.is_none(), "{threads} threads, {go}: too early");
            gui.send(release);
            let end = gui.until("bestmove", 5_000).expect("bestmove");
            assert!(end.last().unwrap().starts_with("bestmove d1d8"), "{end:?}");
        }
    }
}

#[test]
fn searchmoves_limits_the_first_move() {
    let mut gui = Gui::start();
    gui.send(&format!("position fen {MATE_IN_ONE}"));
    gui.send("go depth 6 searchmoves h2h3 d1a1");
    let end = gui.until("bestmove", 5_000).expect("bestmove");
    let best = end.last().unwrap().split(' ').nth(1).unwrap().to_string();
    assert!(["h2h3", "d1a1"].contains(&best.as_str()), "{best}");
    // None of them legal: the list is ignored.
    gui.send("go depth 6 searchmoves a7a5");
    let end = gui.until("bestmove", 5_000).expect("bestmove");
    assert!(end.last().unwrap().starts_with("bestmove d1d8"));
}

#[test]
fn info_counts_the_table_and_all_threads() {
    let mut gui = Gui::start();
    gui.send("setoption name Hash value 1");
    gui.send("setoption name Threads value 2");
    gui.send("position startpos");
    gui.send("go movetime 700");
    let lines = gui.until("bestmove", 5_000).expect("bestmove");
    let number = |line: &str, name: &str| -> u64 {
        let mut words = line.split(' ').skip_while(|w| *w != name);
        words.nth(1).unwrap().parse().unwrap()
    };
    let last = lines.iter().rev().find(|l| l.contains(" pv ")).unwrap();
    assert!((1..=1000).contains(&number(last, "hashfull")), "{last}");
    assert!(number(last, "nodes") > 0);
}

#[test]
fn says_who_it_is_and_what_can_be_set() {
    let mut gui = Gui::start();
    gui.send("uci");
    let lines = gui.until("uciok", 5_000).expect("uciok");
    let name = format!("id name labzero {}", env!("CARGO_PKG_VERSION"));
    assert!(lines.contains(&name), "{lines:?}");
    for option in ["Hash", "Threads", "Ponder", "BookFile", "MoveOverhead"] {
        let start = format!("option name {option} type ");
        assert!(lines.iter().any(|l| l.starts_with(&start)), "{option}");
    }
    gui.send("isready");
    assert_eq!(gui.until("readyok", 5_000).unwrap(), ["readyok"]);
}

/// The defaults the CCRL testers ask for: 256 MB of hash, one thread, no book, no pondering.
#[test]
fn testers_need_not_change_the_defaults() {
    let mut gui = Gui::start();
    gui.send("uci");
    let lines = gui.until("uciok", 5_000).expect("uciok");
    for option in [
        "Hash type spin default 256 ",
        "Threads type spin default 1 ",
        "OwnBook type check default false",
        "Ponder type check default false",
    ] {
        let start = format!("option name {option}");
        assert!(lines.iter().any(|l| l.starts_with(&start)), "{option}");
    }
}

/// Commands that make no sense must not stop the engine.
#[test]
fn a_game_with_odd_commands_in_between() {
    let mut gui = Gui::start();
    for line in [
        "",
        "hello",
        "setoption",
        "setoption name Hash value many",
        "setoption name Nothing value 3",
        "setoption name BookFile value /no/such/book.bin",
        "setoption name NnueFile value /no/such/net.lzc",
        "setoption name MoveOverhead value 20",
        "setoption name PlyCap value 200",
        "setoption name Hash value 2",
        "ucinewgame",
        "position fen not a position",
        "position startpos moves e2e4 e7e5 g1f3",
        "go wtime 1000 btime 1000 winc 10 binc 10 movestogo 20",
    ] {
        gui.send(line);
    }
    let end = gui.until("bestmove", 5_000).expect("bestmove");
    let best = end.last().unwrap().split(' ').nth(1).unwrap();
    let (from, to) = best.split_at(2);
    assert!(from.ends_with(['7', '8', '5']) && to.len() >= 2, "{best}");
    // Checkmate: there is no move to play.
    gui.send("position startpos moves f2f3 e7e5 g2g4 d8h4");
    gui.send("go depth 3");
    let end = gui.until("bestmove", 5_000).expect("bestmove");
    assert_eq!(end.last().unwrap(), "bestmove 0000");
}

#[test]
fn why_answers_in_words_and_as_json() {
    let mut gui = Gui::start();
    gui.send(&format!("position fen {MATE_IN_ONE}"));
    gui.send("why nodes 2000 d1d8");
    let words = gui.until("why end", 30_000).expect("why end");
    assert!(words.len() > 1 && words.iter().all(|l| l.starts_with("why ")));
    gui.send("why json nodes 2000");
    let json = gui.until("why end", 30_000).expect("why end");
    assert!(json[0].starts_with("why json {"), "{json:?}");
    gui.send("why a7a5");
    let error = gui.until("why end", 5_000).expect("why end");
    assert_eq!(error, ["why error illegal move a7a5", "why end"]);
}
