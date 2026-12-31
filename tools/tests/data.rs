//! The programs that prepare openings, training positions and the book.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use labzero::board::Board;
use labzero::movegen::generate_legal_moves;
use labzero_tools::{record, NO_RESULT, RECORD};

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn run(program: &str, args: &[&str]) -> Output {
    let out = Command::new(program).args(args).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    out
}

fn features(rec: &[u8]) -> Vec<u16> {
    let words = rec[..64]
        .chunks(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]));
    let mut used: Vec<u16> = words.filter(|&f| f != 768).collect();
    used.sort_unstable();
    used
}

#[test]
fn a_record_holds_the_position_as_the_side_to_move_sees_it() {
    // White: king e1, pawn e2. Black: king e8, rook a8.
    let white = Board::from_fen("r3k3/8/8/8/8/8/4P3/4K3 w - - 0 1").unwrap();
    let rec = record(&white, -300, 2).unwrap();
    assert_eq!(rec.len(), RECORD);
    // colour * 384 + kind * 64 + square; pawn 0, rook 3, king 5.
    let own = [12, 5 * 64 + 4];
    let other = [384 + 3 * 64 + 56, 384 + 5 * 64 + 60];
    assert_eq!(features(&rec), [own[0], own[1], other[0], other[1]]);
    assert_eq!(i16::from_le_bytes([rec[64], rec[65]]), -300);
    assert_eq!((rec[66], rec[67]), (4, 2));

    // The same position with colours and board turned round gives the same record.
    let black = Board::from_fen("4k3/4p3/8/8/8/8/8/R3K3 b - - 0 1").unwrap();
    let turned = record(&black, -300, 2).unwrap();
    assert_eq!(features(&turned), features(&rec));
}

#[test]
fn openings_are_legal_and_the_seed_repeats_them() {
    let program = env!("CARGO_BIN_EXE_openings");
    let first = run(program, &["12", "8", "5"]).stdout;
    assert_eq!(first, run(program, &["12", "8", "5"]).stdout);
    assert_ne!(first, run(program, &["12", "8", "7"]).stdout);
    let text = String::from_utf8(first).unwrap();
    assert_eq!(text.lines().count(), 12);
    for fen in text.lines() {
        let board = Board::from_fen(fen).unwrap();
        assert!(!generate_legal_moves(&board).is_empty(), "{fen}");
    }
}

#[test]
fn only_quiet_positions_become_training_data() {
    let line = |fen: &str, best: &str, cp: &str| {
        format!(r#"{{"fen":"{fen}","best_move":"{best}","cp":{cp},"mate":null}}"#)
    };
    let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
    let lines = [
        line(start, "g1f3", "31"),
        line(start, "e2e4", "99999"),
        line(start, "e2e4", "null"),
        // The best move takes something, promotes, or answers a check; the last is no position.
        line("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", "e4d5", "120"),
        line("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", "a7a8q", "900"),
        line("4k3/8/8/8/8/8/4r3/4K3 w - - 0 1", "e1e2", "0"),
        line("nonsense", "e2e4", "10"),
        "not even json".to_string(),
    ];
    let (input, output) = (file("evaluated.jsonl"), file("evaluated.bin"));
    std::fs::write(&input, lines.join("\n")).unwrap();
    let prep = |shard: &str, shards: &str| {
        let paths = [input.to_str().unwrap(), output.to_str().unwrap()];
        run(
            env!("CARGO_BIN_EXE_prep"),
            &[paths[0], paths[1], shard, shards],
        );
        std::fs::read(&output).unwrap()
    };
    let all = prep("0", "1");
    let kept: Vec<_> = all.chunks(RECORD).collect();
    assert_eq!(kept.len(), 2);
    let cp = |r: &[u8]| i16::from_le_bytes([r[64], r[65]]);
    assert_eq!(
        (cp(kept[0]), cp(kept[1])),
        (31, 3000),
        "large scores are cut"
    );
    assert_eq!((kept[0][66], kept[0][67]), (32, NO_RESULT));
    // Two shards share the lines between them.
    assert_eq!([prep("0", "2"), prep("1", "2")].concat(), all);
}

#[test]
fn the_book_answers_for_both_colours_with_legal_moves() {
    let out = file("book.txt");
    let args = ["2", "400", "2,1", out.to_str().unwrap()];
    run(env!("CARGO_BIN_EXE_bookgen"), &args);
    let text = std::fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    assert!(lines.len() >= 6, "{text}");
    for line in &lines {
        let mut board = Board::default();
        for word in line.split(' ') {
            let uci = word.trim_start_matches('!');
            let mv = generate_legal_moves(&board)
                .into_iter()
                .find(|m| m.to_uci() == uci)
                .unwrap_or_else(|| panic!("{uci} in '{line}'"));
            board.make_move(mv);
        }
    }
    // Replies of the other side carry a mark: as Black, the first move is one.
    assert!(lines.iter().any(|l| l.starts_with('!')));
    assert!(lines.iter().any(|l| !l.starts_with('!')));
}

/// Without any time it plays no game, but it opens its files and reports.
#[test]
fn datagen_writes_one_set_of_files_per_thread() {
    let out = file("selfplay");
    let starts = file("starts.epd");
    std::fs::write(&starts, "8/8/4k3/8/8/3KP3/8/8 w - - 0 1\n").unwrap();
    let args = [
        out.to_str().unwrap(),
        "2",
        "0",
        "300",
        "1",
        "-",
        starts.to_str().unwrap(),
    ];
    let said = run(env!("CARGO_BIN_EXE_datagen"), &args);
    assert!(String::from_utf8_lossy(&said.stdout).starts_with("games 0 (0 from real positions)"));
    for end in ["0.bin", "0.real", "0.tree", "1.bin", "1.real", "1.tree"] {
        assert_eq!(
            std::fs::metadata(file(&format!("selfplay.{end}")))
                .unwrap()
                .len(),
            0
        );
    }
}
