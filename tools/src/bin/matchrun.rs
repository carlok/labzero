//! Engine-vs-engine matches under a free-window clock: every move gets a free
//! window that does not carry over, plus one bank per game that is only charged
//! for time beyond the window. Openings are played twice with colours swapped,
//! and results are analysed per pair.
//!
//!   matchrun --a <engine> --b <engine> --openings <epd> [--games 400]
//!     [--conc 8] [--window 100] [--bank 6000] [--sprt 0,5] [--out log]
//!     [--a-opt Name=Value]... [--b-opt Name=Value]... [--a-go movetime|bank|nodes:N]
//!     [--b-go ...] [--a-ponder] [--b-ponder] [--pgn file]
//!     [--spsa <params>] [--inc 33 [--lag 5]] [--movestogo 40]
//!
//! With `--inc`, the clock is an ordinary one instead: `--bank` ms for the game
//! plus `--inc` ms per move. Engines are told `--lag` ms less, as the Lichess bot
//! does. With `--movestogo N`, every N moves bring another `--bank` ms, as in the
//! 40-move controls of the rating lists; the increment is then 0 unless given.
//!
//! With `--spsa`, both sides run engine A and `--games` games tune the
//! parameters listed in the file, one `name value min max step` per line.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use labzero::board::Board;
use labzero::movegen::generate_legal_moves;

#[derive(Clone, Default)]
struct Side {
    path: String,
    opts: Vec<(String, String)>,
    /// Clock style: "movetime" for the window alone, "bank" for our own,
    /// "nodes:N" for a fixed effort per move (fast screening; give a big bank).
    go: String,
    ponder: bool,
}

struct Engine {
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
    side: Side,
    /// Position suffix we are pondering on, if any.
    pondering: Option<String>,
    expected: Option<String>,
}

impl Engine {
    fn start(side: &Side) -> Self {
        let mut child = Command::new(&side.path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("cannot start {}: {e}", side.path));
        let input = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let mut e = Self {
            child,
            input,
            lines,
            side: side.clone(),
            pondering: None,
            expected: None,
        };
        e.send("uci");
        e.wait("uciok", 10_000);
        for (n, v) in side.opts.clone() {
            e.send(&format!("setoption name {n} value {v}"));
        }
        e.send("isready");
        e.wait("readyok", 10_000);
        e
    }

    fn send(&mut self, s: &str) {
        let _ = writeln!(self.input, "{s}");
        let _ = self.input.flush();
    }

    /// Lines up to and including the one starting with `token`.
    fn wait(&mut self, token: &str, ms: u64) -> Option<Vec<String>> {
        let end = Instant::now() + Duration::from_millis(ms);
        let mut got = Vec::new();
        loop {
            match self
                .lines
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                Ok(l) => {
                    let done = l.starts_with(token);
                    got.push(l);
                    if done {
                        return Some(got);
                    }
                }
                Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => {
                    return None
                }
            }
        }
    }

    fn stop_pondering(&mut self) {
        if self.pondering.take().is_some() {
            self.send("stop");
            self.wait("bestmove", 2_000);
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.send("quit");
        std::thread::sleep(Duration::from_millis(20));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Config {
    sides: [Side; 2],
    window: u64,
    bank: u64,
    games: usize,
    conc: usize,
    /// Ordinary clock with this increment instead of a free window.
    inc: Option<u64>,
    lag: u64,
    /// Moves after which an ordinary clock gets the bank again.
    movestogo: Option<u64>,
}

impl Config {
    /// What an ordinary clock gains when a side has made its `made`-th move.
    fn refill(&self, made: u64) -> u64 {
        let control = self.movestogo.is_some_and(|n| made.is_multiple_of(n));
        self.inc.unwrap_or(0) + if control { self.bank } else { 0 }
    }

    /// The words after `go` for an ordinary clock with this much left for White
    /// and Black, when the side to move has made `made` moves.
    fn real_clock(&self, left: [u64; 2], made: u64) -> String {
        let inc = self.inc.unwrap_or(0).saturating_sub(self.lag);
        let [w, b] = left.map(|t| t.saturating_sub(self.lag).max(1));
        let control = self
            .movestogo
            .map_or(String::new(), |n| format!(" movestogo {}", n - made % n));
        format!("wtime {w} btime {b} winc {inc} binc {inc}{control}")
    }
}

struct GameEnd {
    /// White's score: 0, 1 or 2 half points.
    white: usize,
    reason: &'static str,
    moves: Vec<String>,
    bank_left: [u64; 2],
}

fn play(cfg: &Config, engines: &mut [Engine; 2], opening: &str, white: usize) -> GameEnd {
    let mut board = Board::from_fen(opening).expect("opening");
    let mut moves: Vec<String> = Vec::new();
    let mut bank = [cfg.bank; 2];
    let (mut agree_win, mut agree_draw) = (0i32, 0);
    let mut last_score = 0i32; // white view
    for e in engines.iter_mut() {
        e.send("ucinewgame");
        e.send("isready");
        e.wait("readyok", 10_000);
        e.expected = None;
    }
    let end = |white, reason, moves, bank_left| GameEnd {
        white,
        reason,
        moves,
        bank_left,
    };
    loop {
        let white_to_move = board.stm.index() == 0;
        if generate_legal_moves(&board).is_empty() {
            let r = if board.in_check(board.stm) {
                (if white_to_move { 0 } else { 2 }, "mate")
            } else {
                (1, "stalemate")
            };
            return end(r.0, r.1, moves, bank);
        }
        if board.is_repetition() {
            return end(1, "repetition", moves, bank);
        }
        if board.halfmove >= 100 {
            return end(1, "fifty", moves, bank);
        }
        if board.insufficient_material() {
            return end(1, "material", moves, bank);
        }
        if moves.len() >= 300 {
            return end(1, "ply cap", moves, bank);
        }
        let who = if white_to_move { white } else { white ^ 1 };
        let suffix = if moves.is_empty() {
            String::new()
        } else {
            format!(" moves {}", moves.join(" "))
        };
        let e = &mut engines[who];
        let limit = match cfg.inc {
            Some(_) => bank[who],
            None => cfg.window + bank[who],
        };
        // The stock bridge spreads the bank over 30 moves.
        let left = 30.min((300 - moves.len() as u64).div_ceil(2)).max(1);
        let made = moves.len() as u64 / 2;
        let real_clock =
            |bank: &[u64; 2], made| cfg.real_clock([bank[white], bank[white ^ 1]], made);
        let clock = match e.side.go.as_str() {
            _ if cfg.inc.is_some() => real_clock(&bank, made),
            "bank" => format!("free {} bank {}", cfg.window, bank[who]),
            fixed if fixed.starts_with("nodes") => fixed.replace(':', " "),
            _ => format!("movetime {}", cfg.window + bank[who] / left),
        };
        let start = Instant::now();
        if e.pondering.as_deref() == Some(suffix.as_str()) && e.pondering.is_some() {
            e.pondering = None;
            e.send("ponderhit");
        } else {
            e.stop_pondering();
            e.send(&format!("position fen {opening}{suffix}"));
            e.send(&format!("go {clock}"));
        }
        let reply = e.wait("bestmove", limit + 200);
        let used = start.elapsed().as_millis() as u64;
        let loser_score = if white_to_move { 0 } else { 2 };
        let Some(reply) = reply else {
            e.send("stop");
            return end(loser_score, "no answer", moves, bank);
        };
        if used > limit {
            return end(loser_score, "time", moves, bank);
        }
        match cfg.inc {
            Some(_) => bank[who] = bank[who] - used + cfg.refill(made + 1),
            None => bank[who] -= used.saturating_sub(cfg.window).min(bank[who]),
        }
        let mut words = reply.last().unwrap().split_whitespace().skip(1);
        let best = words.next().unwrap_or("").to_string();
        let ponder = words.nth(1).map(str::to_string);
        let Some(mv) = generate_legal_moves(&board)
            .into_iter()
            .find(|m| m.to_uci() == best)
        else {
            return end(loser_score, "illegal", moves, bank);
        };
        board.make_move(mv);
        moves.push(best);
        if let (true, Some(p)) = (e.side.ponder, ponder) {
            let line = format!(" moves {} {p}", moves.join(" "));
            e.send(&format!("position fen {opening}{line}"));
            e.send(&match cfg.inc {
                Some(_) => format!("go ponder {}", real_clock(&bank, made + 1)),
                None => format!("go ponder free {} bank {}", cfg.window, bank[who]),
            });
            e.pondering = Some(line);
        }

        // Adjudicate once both engines agree, to save time.
        let score = reply
            .iter()
            .rev()
            .find_map(|l| {
                let mut w = l.split_whitespace().skip_while(|&t| t != "score").skip(1);
                let kind = w.next()?;
                let v: i32 = w.next()?.parse().ok()?;
                Some(if kind == "mate" {
                    v.signum() * 20_000
                } else {
                    v
                })
            })
            .unwrap_or(0);
        let score = if white_to_move { score } else { -score };
        agree_win = if score.abs() >= 900
            && (last_score.abs() < 900 || score.signum() == last_score.signum())
        {
            agree_win + 1
        } else {
            0
        };
        agree_draw = if score.abs() <= 8 { agree_draw + 1 } else { 0 };
        last_score = score;
        if agree_win >= 6 {
            return end(
                if score > 0 { 2 } else { 0 },
                "adjudicated win",
                moves,
                bank,
            );
        }
        if moves.len() >= 80 && agree_draw >= 12 {
            return end(1, "adjudicated draw", moves, bank);
        }
    }
}

struct Tunable {
    name: String,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
}

/// Simultaneous perturbation: every pair of games compares two random opposite
/// nudges of all parameters and moves them a little towards the winner.
fn spsa(cfg: &Config, openings: &[String], file: &str) {
    let text = std::fs::read_to_string(file).expect("parameter file");
    let params: Vec<Tunable> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            let n = |i: usize| w[i].parse().expect("number");
            Tunable {
                name: w[0].into(),
                value: n(1),
                min: n(2),
                max: n(3),
                step: n(4),
            }
        })
        .collect();
    let start: Vec<f64> = params.iter().map(|p| p.value).collect();
    let state = Mutex::new((params, 0.0f64));
    let next = AtomicUsize::new(0);
    let rounds = (cfg.games / 2) as f64;
    let report = |k: usize, s: &(Vec<Tunable>, f64)| {
        let v: Vec<String> =
            s.0.iter()
                .zip(&start)
                .map(|(p, s)| format!("{}={:.1}({:+.1})", p.name, p.value, p.value - s))
                .collect();
        println!("pair {k}: {}", v.join(" "));
    };
    std::thread::scope(|scope| {
        for worker in 0..cfg.conc {
            let (state, next, report) = (&state, &next, &report);
            scope.spawn(move || {
                let mut rng = (worker as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let mut random = move || {
                    rng ^= rng << 13;
                    rng ^= rng >> 7;
                    rng ^= rng << 17;
                    (rng >> 11) as f64 / (1u64 << 53) as f64
                };
                let mut engines = [Engine::start(&cfg.sides[0]), Engine::start(&cfg.sides[0])];
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    if k as f64 >= rounds {
                        return;
                    }
                    let c = (rounds / (k as f64 + 1.0)).powf(0.101);
                    let gain = 0.002 * (1.1 * rounds / (0.1 * rounds + k as f64 + 1.0)).powf(0.602);
                    let mut nudges = Vec::new();
                    {
                        let s = state.lock().unwrap();
                        for p in &s.0 {
                            let d = if random() < 0.5 { -1.0 } else { 1.0 };
                            for (e, sign) in engines.iter_mut().zip([1.0, -1.0]) {
                                let v = (p.value + sign * d * c * p.step).clamp(p.min, p.max);
                                let v = (v + random()).floor() as i64; // rounds fairly
                                e.send(&format!("setoption name {} value {v}", p.name));
                            }
                            nudges.push(d);
                        }
                    }
                    let opening = &openings[k % openings.len()];
                    let mut points = 0.0;
                    for white in [0, 1] {
                        let g = play(cfg, &mut engines, opening, white);
                        let a = if white == 0 { g.white } else { 2 - g.white };
                        points += a as f64 - 1.0;
                    }
                    let mut s = state.lock().unwrap();
                    for (p, d) in s.0.iter_mut().zip(&nudges) {
                        let change = gain / c * p.step * points * d * 5.0;
                        p.value = (p.value + change).clamp(p.min, p.max);
                    }
                    if (k + 1).is_multiple_of(250) {
                        report(k + 1, &s);
                    }
                }
            });
        }
    });
    report(rounds as usize, &state.lock().unwrap());
}

fn elo(p: f64) -> f64 {
    -400.0 * (1.0 / p.clamp(1e-6, 1.0 - 1e-6) - 1.0).log10()
}

struct Tally {
    /// Pair results by half points of engine A: 0..=4.
    pairs: [usize; 5],
    wdl: [usize; 3],
    reasons: HashMap<&'static str, usize>,
    plies: usize,
}

impl Tally {
    /// (mean score, its standard error) from the pair distribution.
    fn stats(&self) -> (f64, f64, f64) {
        let n: usize = self.pairs.iter().sum();
        if n == 0 {
            return (0.5, 1.0, 1.0);
        }
        // A light prior keeps the variance finite for one-sided results.
        let w: Vec<f64> = self.pairs.iter().map(|&c| c as f64 + 0.02).collect();
        let t: f64 = w.iter().sum();
        let mean = (0..5).map(|i| w[i] * i as f64 / 4.0).sum::<f64>() / t;
        let var = (0..5)
            .map(|i| w[i] * (i as f64 / 4.0 - mean).powi(2))
            .sum::<f64>()
            / t;
        (mean, (var / n as f64).sqrt(), var)
    }

    fn llr(&self, e0: f64, e1: f64) -> f64 {
        let n: usize = self.pairs.iter().sum();
        let (mean, _, var) = self.stats();
        let s = |e: f64| 1.0 / (1.0 + 10f64.powf(-e / 400.0));
        let (s0, s1) = (s(e0), s(e1));
        n as f64 * (s1 - s0) * (2.0 * mean - s0 - s1) / (2.0 * var)
    }
}

fn main() {
    let mut cfg = Config {
        sides: [Side::default(), Side::default()],
        window: 100,
        bank: 6_000,
        games: 400,
        conc: 8,
        inc: None,
        lag: 0,
        movestogo: None,
    };
    let (mut openings, mut sprt, mut pgn, mut label) = (
        String::new(),
        None::<(f64, f64)>,
        None::<String>,
        String::new(),
    );
    let mut spsa_file = None;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut v = || it.next().unwrap_or_else(|| panic!("{a} needs a value"));
        let opt = |s: String| {
            let (n, v) = s.split_once('=').expect("Name=Value");
            (n.to_string(), v.to_string())
        };
        match a.as_str() {
            "--a" => cfg.sides[0].path = v(),
            "--b" => cfg.sides[1].path = v(),
            "--a-opt" => cfg.sides[0].opts.push(opt(v())),
            "--b-opt" => cfg.sides[1].opts.push(opt(v())),
            "--a-go" => cfg.sides[0].go = v(),
            "--b-go" => cfg.sides[1].go = v(),
            "--a-ponder" => cfg.sides[0].ponder = true,
            "--b-ponder" => cfg.sides[1].ponder = true,
            "--inc" => cfg.inc = Some(v().parse().unwrap()),
            "--lag" => cfg.lag = v().parse().unwrap(),
            "--movestogo" => {
                cfg.movestogo = Some(v().parse().unwrap());
                cfg.inc.get_or_insert(0);
            }
            "--window" => cfg.window = v().parse().unwrap(),
            "--bank" => cfg.bank = v().parse().unwrap(),
            "--games" => cfg.games = v().parse().unwrap(),
            "--conc" => cfg.conc = v().parse().unwrap(),
            "--openings" => openings = v(),
            "--spsa" => spsa_file = Some(v()),
            "--pgn" => pgn = Some(v()),
            "--label" => label = v(),
            "--sprt" => {
                let s = v();
                let (l, h) = s.split_once(',').expect("lo,hi");
                sprt = Some((l.parse().unwrap(), h.parse().unwrap()));
            }
            _ => panic!("unknown argument {a}"),
        }
    }
    let text = std::fs::read_to_string(&openings).expect("openings");
    let openings: Vec<String> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split(';').next().unwrap().trim().to_string())
        .collect();

    if let Some(file) = spsa_file {
        return spsa(&cfg, &openings, &file);
    }

    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let tally = Mutex::new(Tally {
        pairs: [0; 5],
        wdl: [0; 3],
        reasons: HashMap::new(),
        plies: 0,
    });
    let games_out: Arc<Mutex<Option<std::fs::File>>> = Arc::new(Mutex::new(
        pgn.map(|p| std::fs::File::create(p).expect("pgn file")),
    ));
    let started = Instant::now();
    let summary = |t: &Tally| {
        let (mean, err, _) = t.stats();
        let (lo, hi) = (elo(mean - 1.96 * err), elo(mean + 1.96 * err));
        let llr = sprt.map_or(String::new(), |(a, b)| {
            format!(" LLR({a},{b}) {:.2}", t.llr(a, b))
        });
        format!(
            "{label} games {} W-D-L {}-{}-{} score {:.1}% Elo {:+.0} [{:+.0},{:+.0}] pairs {:?}{llr} {}s",
            t.wdl.iter().sum::<usize>(), t.wdl[2], t.wdl[1], t.wdl[0],
            mean * 100.0, elo(mean), lo, hi, t.pairs, started.elapsed().as_secs()
        )
    };
    std::thread::scope(|scope| {
        for _ in 0..cfg.conc {
            scope.spawn(|| {
                let mut engines = [Engine::start(&cfg.sides[0]), Engine::start(&cfg.sides[1])];
                loop {
                    let pair = next.fetch_add(1, Ordering::Relaxed);
                    if pair * 2 >= cfg.games || stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let opening = &openings[pair % openings.len()];
                    let mut points = 0;
                    let mut results = Vec::new();
                    for white in [0, 1] {
                        let g = play(&cfg, &mut engines, opening, white);
                        for e in &mut engines {
                            e.stop_pondering();
                            if e.child.try_wait().ok().flatten().is_some()
                                || g.reason == "no answer"
                            {
                                *e = Engine::start(&e.side.clone());
                            }
                        }
                        let a = if white == 0 { g.white } else { 2 - g.white };
                        points += a;
                        if let Some(f) = games_out.lock().unwrap().as_mut() {
                            let _ = writeln!(
                                f,
                                "{opening};white={};a={a};{};bank={:?};{}",
                                ["a", "b"][white],
                                g.reason,
                                g.bank_left,
                                g.moves.join(" ")
                            );
                        }
                        results.push((a, g));
                    }
                    let mut t = tally.lock().unwrap();
                    t.pairs[points] += 1;
                    for (a, g) in results {
                        t.wdl[a] += 1;
                        *t.reasons.entry(g.reason).or_default() += 1;
                        t.plies += g.moves.len();
                    }
                    let done: usize = t.pairs.iter().sum();
                    if done.is_multiple_of(50) {
                        println!("{}", summary(&t));
                    }
                    if let Some((a, b)) = sprt {
                        if done >= 20 && t.llr(a, b).abs() >= 2.94 {
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                }
            });
        }
    });
    let t = tally.lock().unwrap();
    let n: usize = t.wdl.iter().sum();
    println!(
        "FINAL {}\n  endings {:?}, {} plies/game",
        summary(&t),
        t.reasons,
        t.plies / n.max(1)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tally(pairs: [usize; 5]) -> Tally {
        Tally {
            pairs,
            wdl: [0; 3],
            reasons: HashMap::new(),
            plies: 0,
        }
    }

    fn ordinary_clock(inc: u64, lag: u64, movestogo: Option<u64>) -> Config {
        Config {
            sides: [Side::default(), Side::default()],
            window: 100,
            bank: 4_000,
            games: 2,
            conc: 1,
            inc: Some(inc),
            lag,
            movestogo,
        }
    }

    #[test]
    fn a_clock_with_increment_tells_the_engine_less_than_it_has() {
        let cfg = ordinary_clock(100, 30, None);
        let words = cfg.real_clock([4_000, 20], 7);
        assert_eq!(words, "wtime 3970 btime 1 winc 70 binc 70");
        assert_eq!((cfg.refill(40), cfg.refill(41)), (100, 100));
    }

    #[test]
    fn forty_moves_bring_the_bank_again() {
        let cfg = ordinary_clock(0, 0, Some(40));
        let clock = "wtime 900 btime 800 winc 0 binc 0 movestogo";
        for (made, left) in [(0, 40), (1, 39), (39, 1), (40, 40), (79, 1)] {
            assert_eq!(cfg.real_clock([900, 800], made), format!("{clock} {left}"));
        }
        let gains: Vec<u64> = [1, 39, 40, 41, 80].map(|made| cfg.refill(made)).into();
        assert_eq!(gains, [0, 0, 4_000, 0, 4_000]);
    }

    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} is not {b}");
    }

    #[test]
    fn elo_of_known_scores() {
        near(elo(0.5), 0.0, 1e-9);
        near(elo(0.75), 190.85, 0.01);
        near(elo(0.25), -190.85, 0.01);
        near(elo(10.0 / 11.0), 400.0, 1e-6);
        assert!(elo(0.0).is_finite() && elo(1.0).is_finite());
    }

    /// The match that decided the constants of 0.9.0, worked out by hand: mean
    /// 2688 / 5000, variance 186.8 / 5000, so +26 Elo [+22, +30].
    #[test]
    fn mean_and_error_of_a_real_match() {
        let (mean, err, var) = tally([58, 838, 2561, 1380, 163]).stats();
        near(mean, 0.5376, 1e-4);
        near(var, 0.03737, 1e-4);
        near(err, 0.002734, 1e-5);
        near(elo(mean), 26.2, 0.1);
        near(elo(mean - 1.96 * err), 22.4, 0.1);
        near(elo(mean + 1.96 * err), 30.0, 0.1);
    }

    /// Two games from one opening are not independent, so the pair counts, not the
    /// single games, give the error: all pairs level means no doubt at all.
    #[test]
    fn pairs_not_games_set_the_error() {
        let level = tally([0, 0, 500, 0, 0]).stats();
        let split = tally([250, 0, 0, 0, 250]).stats();
        near(level.0, 0.5, 1e-9);
        near(split.0, 0.5, 1e-9);
        assert!(level.1 < 0.001, "{}", level.1);
        near(split.1, 0.5 / 500f64.sqrt(), 1e-4);
    }

    #[test]
    fn no_games_and_one_sided_results_stay_finite() {
        assert_eq!(tally([0; 5]).stats(), (0.5, 1.0, 1.0));
        let (mean, err, _) = tally([0, 0, 0, 0, 20]).stats();
        assert!(mean > 0.99 && err > 0.0 && err.is_finite());
    }

    #[test]
    fn likelihood_ratio_points_to_the_right_side() {
        let good = tally([58, 838, 2561, 1380, 163]);
        let bad = tally([163, 1380, 2561, 838, 58]);
        assert!(good.llr(0.0, 5.0) > 2.94);
        assert!(bad.llr(0.0, 5.0) < -2.94);
        // Halfway between the two hypotheses nothing is decided.
        near(tally([1, 1, 100, 1, 1]).llr(-5.0, 5.0), 0.0, 1e-6);
        assert_eq!(tally([0; 5]).llr(0.0, 5.0), 0.0);
    }
}
