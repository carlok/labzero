//! The commands of the program that are not UCI.

use std::io::Write;
use std::process::{Command, Stdio};

/// What the program prints, and whether it ended well.
fn run(args: &[&str], input: &str) -> (String, bool) {
    let mut program = Command::new(env!("CARGO_BIN_EXE_labzero"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _ = program.stdin.take().unwrap().write_all(input.as_bytes());
    let out = program.wait_with_output().unwrap();
    (String::from_utf8(out.stdout).unwrap(), out.status.success())
}

#[test]
fn perft_counts_moves() {
    assert_eq!(run(&["perft", "3"], "").0, "perft 3 8902\n");
    let castling = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
    assert_eq!(run(&["perft", "2", castling], "").0, "perft 2 568\n");
    assert!(!run(&["perft"], "").1, "the depth is missing");
}

#[test]
fn bench_gives_the_same_count_every_time() {
    let count = || {
        run(&["bench", "2"], "")
            .0
            .split(' ')
            .next()
            .unwrap()
            .parse()
    };
    let first: u64 = count().unwrap();
    assert!(first > 0);
    assert_eq!(count(), Ok(first));
}

#[test]
fn eval_is_seen_from_the_side_to_move() {
    let eval = |fen: &str| run(&["eval", fen], "").0.trim().parse::<i32>().unwrap();
    assert!(eval("4k3/8/8/8/8/8/8/Q3K3 w - - 0 1") > 300);
    assert!(eval("4k3/8/8/8/8/8/8/Q3K3 b - - 0 1") < -300);
}

#[test]
fn mcp_answers_until_the_input_ends() {
    let ping = "{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n";
    let (answer, ended) = run(&["mcp"], ping);
    assert!(ended && answer.contains("\"id\":7"), "{answer}");
}
