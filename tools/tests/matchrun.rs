//! Runs whole matches between small made-up engines whose games are known in advance.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
/// As White the winner gives mate on f7 and the loser is mated on h4.
const WINNER: Engine = Engine::new("e2e4 f1c4 d1h5 h5f7", "e7e5 d8h4");
const LOSER: Engine = Engine::new("f2f3 g2g4", "e7e5 b8c6 g8f6");

struct Engine {
    white: &'static str,
    black: &'static str,
    /// Shell command run before every answer.
    before: &'static str,
    /// Score told as White; as Black the opposite.
    cp: i32,
}

impl Engine {
    const fn new(white: &'static str, black: &'static str) -> Self {
        Self {
            white,
            black,
            before: ":",
            cp: 0,
        }
    }

    fn write(&self, path: &Path) {
        let script = format!(
            r#"#!/bin/sh
n=0 strong=1
while read -r line; do
  case "$line" in
    uci) echo uciok ;;
    isready) echo readyok ;;
    quit) exit ;;
    "setoption name Skill value "*) [ "${{line##* }}" -gt 50 ] && strong=1 || strong=0 ;;
    position*) n=0; case "$line" in *" moves "*) set -- ${{line#* moves }}; n=$# ;; esac ;;
    go*)
      echo "$line" >> "$0.go"
      {before}
      if [ $((n % 2)) = 0 ]; then list="{white}" cp={cp}; else list="{black}" cp=$((0 - {cp})); fi
      if [ $strong = 0 ]; then
        if [ $((n % 2)) = 0 ]; then list="{weak_white}"; else list="{weak_black}"; fi
      fi
      set -- $list; shift $((n / 2))
      echo "info depth 1 score cp $cp pv $1"
      echo "bestmove $1" ;;
  esac
done
"#,
            before = self.before,
            white = self.white,
            black = self.black,
            cp = self.cp,
            weak_white = LOSER.white,
            weak_black = LOSER.black,
        );
        std::fs::write(path, script).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

struct Match {
    dir: PathBuf,
    text: String,
    games: Vec<String>,
}

impl Match {
    fn run(name: &str, a: &Engine, b: &Engine, args: &[&str]) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        a.write(&dir.join("a"));
        b.write(&dir.join("b"));
        std::fs::write(dir.join("openings"), format!("{START}; the start\n\n")).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_matchrun"))
            .current_dir(&dir)
            .args(["--a", "./a", "--b", "./b", "--openings", "openings"])
            .args(["--conc", "1", "--pgn", "games", "--label", name])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let games = std::fs::read_to_string(dir.join("games")).unwrap_or_default();
        Self {
            text: String::from_utf8(out.stdout).unwrap(),
            games: games.lines().map(str::to_string).collect(),
            dir,
        }
    }

    fn says(&self, what: &str) {
        assert!(
            self.text.contains(what),
            "no '{what}' in\n{}\n{:?}",
            self.text,
            self.games
        );
    }
}

#[test]
fn counts_wins_from_both_colours_for_the_right_engine() {
    let m = Match::run("wins", &WINNER, &LOSER, &["--games", "4"]);
    m.says("FINAL wins games 4 W-D-L 4-0-0");
    m.says("pairs [0, 0, 0, 0, 2]");
    m.says(r#"{"mate": 4}"#);
    assert_eq!(m.games.len(), 4);
    assert!(m.games[0].contains("white=a;a=2;mate") && m.games[0].ends_with("h5f7"));
    assert!(m.games[1].contains("white=b;a=2;mate") && m.games[1].ends_with("d8h4"));

    let m = Match::run("losses", &LOSER, &WINNER, &["--games", "2"]);
    m.says("W-D-L 0-0-2");
    m.says("pairs [1, 0, 0, 0, 0]");
}

#[test]
fn an_illegal_move_loses() {
    let cheat = Engine::new("e2e5", "e7e4");
    let m = Match::run("illegal", &cheat, &WINNER, &["--games", "2"]);
    m.says("W-D-L 0-0-2");
    m.says(r#""illegal": 2"#);
}

#[test]
fn a_late_answer_and_no_answer_lose() {
    // Allowed 100 ms; up to 200 ms more the answer is still read, and counts as late.
    let late = Engine {
        before: "sleep 0.2",
        ..WINNER
    };
    let m = Match::run(
        "late",
        &late,
        &WINNER,
        &["--games", "2", "--bank", "100", "--inc", "0"],
    );
    m.says("W-D-L 0-0-2");
    m.says(r#""time": 2"#);

    let silent = Engine {
        before: "continue",
        ..WINNER
    };
    let m = Match::run(
        "silent",
        &silent,
        &WINNER,
        &["--games", "2", "--bank", "100", "--inc", "0"],
    );
    m.says("W-D-L 0-0-2");
    m.says(r#""no answer": 2"#);
}

#[test]
fn both_engines_must_agree_before_a_game_is_cut_short() {
    let white = "a2a3 b2b3 c2c3 d2d3 e2e3";
    let black = "a7a6 b7b6 c7c6 d7d6 e7e6";
    let sure = Engine {
        cp: 950,
        ..Engine::new(white, black)
    };
    let m = Match::run("agree", &sure, &sure, &["--games", "2"]);
    m.says(r#""adjudicated win": 2"#);
    m.says("pairs [0, 0, 1, 0, 0]");
    assert!(
        m.games[0].ends_with("c7c6"),
        "after six plies: {:?}",
        m.games
    );

    // One side is sure, the other sees a level game: play goes on until the list ends.
    let level = Engine::new(white, black);
    let m = Match::run("disagree", &sure, &level, &["--games", "2"]);
    assert!(!m.text.contains("adjudicated"), "{}", m.text);
}

#[test]
fn a_position_seen_three_times_is_a_draw() {
    let back_and_forth = Engine::new(
        "g1f3 f3g1 g1f3 f3g1 g1f3 f3g1",
        "g8f6 f6g8 g8f6 f6g8 g8f6 f6g8",
    );
    let m = Match::run(
        "repeat",
        &back_and_forth,
        &back_and_forth,
        &["--games", "2"],
    );
    m.says("W-D-L 0-2-0");
    m.says(r#""repetition": 2"#);
}

#[test]
fn the_clock_told_to_the_engines_keeps_the_lag_back() {
    let args = [
        "--games", "2", "--bank", "5000", "--inc", "40", "--lag", "15",
    ];
    let m = Match::run("clock", &WINNER, &LOSER, &args);
    let told = std::fs::read_to_string(m.dir.join("a.go")).unwrap();
    let first = told.lines().next().unwrap();
    assert_eq!(first, "go wtime 4985 btime 4985 winc 25 binc 25");

    let args = ["--games", "2", "--a-go", "nodes:700", "--b-go", "bank"];
    let m = Match::run("effort", &WINNER, &LOSER, &args);
    let told = |file: &str| std::fs::read_to_string(m.dir.join(file)).unwrap();
    assert!(told("a.go").lines().all(|l| l == "go nodes 700"));
    assert!(told("b.go").starts_with("go free 100 bank 6000"));
}

#[test]
fn a_clear_result_ends_the_match_early() {
    let args = ["--games", "400", "--sprt", "0,50"];
    let m = Match::run("sprt", &WINNER, &LOSER, &args);
    m.says("LLR(0,50)");
    assert!(m.games.len() < 100, "{} games", m.games.len());
}

/// An engine that wins with a Skill above 50 and loses otherwise: tuning must raise it.
#[test]
fn tuning_moves_towards_the_winner() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tune-params");
    std::fs::write(&dir, "Skill 50 0 100 10\n\n").unwrap();
    let args = ["--games", "12", "--spsa", dir.to_str().unwrap()];
    let m = Match::run("tune", &WINNER, &WINNER, &args);
    let last = m.text.lines().last().unwrap();
    assert!(last.starts_with("pair 6: Skill=5"), "{last}");
    assert!(last.contains("(+"), "{last}");
}
