//! The programs that prepare openings, training positions and the book.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use labzero::board::Board;
use labzero::mov::{Move, MoveKind};
use labzero::movegen::generate_legal_moves;
use labzero_tools::games::{fingerprint, Game, GameFile, GameWriter};
use labzero_tools::{record, RECORD};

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

/// A game with every kind of move, played by this rule: the rarest kind first.
fn sample(seed: usize) -> Game {
    let start = ["r3k2r/2P2pp1/8/3pP3/8/8/1p3PPP/R3K2R w KQkq d6 0 9", START][seed % 2];
    let mut board = Board::from_fen(start).unwrap();
    let mut moves = Vec::new();
    while moves.len() < 30 {
        let mut all = generate_legal_moves(&board);
        let used = |k: MoveKind| {
            moves
                .iter()
                .filter(|(m, _): &&(Move, i16)| m.kind == k)
                .count()
        };
        all.sort_by_key(|m| (used(m.kind), (m.from.0 as usize * 7 + seed) % 64, m.to.0));
        let Some(&m) = all.first() else { break };
        moves.push((m, (seed * 31 % 900) as i16 - 450));
        board.make_move(m);
    }
    Game {
        start: start.to_string(),
        moves,
        result: (seed % 3) as u8,
        from_real: seed.is_multiple_of(4),
    }
}

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Writes 1,200 games and returns them with the file's path.
fn stored(name: &str, generation: u16, network: &[u8]) -> (Vec<Game>, String) {
    labzero::magic::init();
    let path = file(name).to_str().unwrap().to_string();
    let out = std::fs::File::create(&path).unwrap();
    let mut out = GameWriter::new(out, generation, fingerprint(network)).unwrap();
    let games: Vec<Game> = (0..1200).map(sample).collect();
    for g in &games {
        assert_eq!(out.add(g).unwrap(), g.records().len());
    }
    out.finish().unwrap();
    (games, path)
}

#[test]
fn stored_games_come_back_whole() {
    let (games, path) = stored("whole.games", 3, b"a network");
    let kinds = |k| games[0].moves.iter().any(|(m, _)| m.kind == k);
    for k in [
        MoveKind::EnPassant,
        MoveKind::Castle,
        MoveKind::Promotion,
        MoveKind::Capture,
    ] {
        assert!(kinds(k), "{k:?}");
    }
    let f = GameFile::open(&path).unwrap();
    assert_eq!((f.generation, f.network), (3, fingerprint(b"a network")));
    // The trainer calls the network by the same name (test_training_games.py).
    assert_eq!(fingerprint(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert!(f.blocks.len() > 1);
    let read = f.blocks.iter().flat_map(|b| f.games(b).unwrap());
    assert!(read.eq(games.iter().cloned()));
    let positions: usize = games.iter().map(|g| g.records().len()).sum();
    let counted: u32 = f.blocks.iter().map(|b| b.positions).sum();
    assert_eq!(counted as usize, positions);

    // A machine that stops while it writes costs the last block only.
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
    let cut = GameFile::open(&path).unwrap();
    assert_eq!(cut.blocks.len(), f.blocks.len() - 1);
}

#[test]
fn only_quiet_positions_become_training_data() {
    labzero::magic::init();
    let fen = "4k3/8/8/3p4/4P3/8/8/R3K3 w Q - 0 1";
    let mut board = Board::from_fen(fen).unwrap();
    let mut moves = Vec::new();
    for (uci, score) in [
        ("e1c1", 31),     // kept: castling
        ("e8f7", 29_500), // mate in sight
        ("e4d5", 120),    // takes something
        ("f7e7", -4000),  // kept, the score cut to 3000
        ("d1e1", 50),     // kept
        ("e7d6", 0),      // answers a check
    ] {
        let all = generate_legal_moves(&board);
        let m = all.into_iter().find(|m| m.to_uci() == uci).expect(uci);
        moves.push((m, score));
        board.make_move(m);
    }
    let game = Game {
        start: fen.to_string(),
        moves,
        result: 2,
        from_real: false,
    };
    let records = game.records();
    let said = |r: &[u8; RECORD]| (i16::from_le_bytes([r[64], r[65]]), r[67]);
    let said: Vec<_> = records.iter().map(said).collect();
    assert_eq!(said, [(31, 2), (-3000, 0), (50, 2)]);
}

#[test]
fn feed_gives_every_position_once_and_goes_on_where_it_stopped() {
    let (games, one) = stored("feed1.games", 1, b"first");
    let (_, two) = stored("feed2.games", 2, b"second");
    let feed = |args: &[&str]| run(env!("CARGO_BIN_EXE_feed"), args).stdout;
    let n: usize = games.iter().map(|g| g.records().len()).sum();
    let said = String::from_utf8(feed(&["count", &one, &two, &two])).unwrap();
    let line = |g: usize, name: &[u8], n: usize| format!("{g} {:016x} {n}\n", fingerprint(name));
    assert_eq!(said, line(1, b"first", n) + &line(2, b"second", 2 * n));

    let stream = |threads: &str, seed: &str, skip: usize| {
        feed(&["stream", threads, seed, &skip.to_string(), &one, &two])
    };
    let all = stream("1", "7", 0);
    assert_eq!(all.len(), 2 * n * RECORD);
    assert!(
        all == stream("3", "7", 0),
        "threads do not change the order"
    );
    for skip in [1, n / 2, n + 5, 2 * n] {
        assert!(all[skip * RECORD..] == stream("2", "7", skip), "{skip}");
    }
    let other = stream("2", "8", 0);
    assert!(all != other, "another seed, another order");
    let sorted = |bytes: &[u8]| {
        let mut r: Vec<Vec<u8>> = bytes.chunks(RECORD).map(<[u8]>::to_vec).collect();
        r.sort_unstable();
        r
    };
    assert!(sorted(&all) == sorted(&other), "but the same positions");
}

#[test]
fn feed_takes_nothing_but_our_own_games() {
    let path = file("foreign.bin");
    std::fs::write(&path, [7; 680]).unwrap();
    let args = ["count", path.to_str().unwrap()];
    let out = Command::new(env!("CARGO_BIN_EXE_feed"))
        .args(args)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("LabZero's own games"));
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
fn datagen_writes_one_file_and_names_the_network() {
    let out = file("selfplay.games");
    let starts = file("starts.epd");
    std::fs::write(&starts, "8/8/4k3/8/8/3KP3/8/8 w - - 0 1\n").unwrap();
    let net = concat!(env!("CARGO_MANIFEST_DIR"), "/../engine/nets/default.lzc");
    let [out, starts] = [&out, &starts].map(|p| p.to_str().unwrap());
    let args = [out, "2", "0", "300", "1", net, "4", starts];
    let said = run(env!("CARGO_BIN_EXE_datagen"), &args);
    assert!(String::from_utf8_lossy(&said.stdout).starts_with("games 0 (0 from real positions)"));
    let f = GameFile::open(out).unwrap();
    let network = fingerprint(&std::fs::read(net).unwrap());
    assert_eq!((f.generation, f.network), (4, network));
    assert!(f.blocks.is_empty());
    assert!(!Path::new(&format!("{out}.part")).exists());
}
