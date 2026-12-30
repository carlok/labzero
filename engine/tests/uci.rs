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
    fn drop(&mut self) {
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
