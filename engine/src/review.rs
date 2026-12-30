//! A whole game: finds the turning points and explains them with tested reasons.
//! The project page does the same in `site/review.js`, move by move to show its progress.

use std::sync::Arc;

use crate::board::Board;
use crate::mov::Move;
use crate::time::Signals;
use crate::why::{explain, read_move, value, Answer, Kind, LONGER};

/// A move that seems to cost this many points of 100 gets a longer look.
const SUSPECT: f64 = 5.0;
/// It is explained if it still costs this many.
const LOSS: f64 = 10.0;
/// Turning points explained, the most expensive ones.
const MOST: usize = 6;

pub struct Turn {
    /// Half-moves played before it.
    pub ply: usize,
    pub played: Answer,
    /// The better move and why it is good.
    pub better: Answer,
    /// The reply that punishes the mistake and why it works.
    pub reply: Option<Answer>,
}

/// The turning points of a game, in the order they were played. Empty also when stopped.
pub fn turning_points(
    start: &Board,
    moves: &[Move],
    nodes: u64,
    signals: &Arc<Signals>,
) -> Vec<Turn> {
    let mut boards = vec![start.clone()];
    for &mv in moves {
        let mut next = boards[boards.len() - 1].clone();
        next.make_move(mv);
        boards.push(next);
    }
    let points = |ply: usize, nodes| value(&boards[ply], nodes, signals).1;
    let short: Vec<f64> = (0..boards.len()).map(|ply| points(ply, nodes)).collect();
    // A move costs what its player had before it, minus what is left after it.
    let cost = |before: f64, after: f64| before - (100.0 - after);
    let mut suspects: Vec<(usize, f64)> = (0..moves.len())
        .filter(|&ply| cost(short[ply], short[ply + 1]) >= SUSPECT)
        .map(|ply| {
            let n = LONGER * nodes;
            (ply, cost(points(ply, n), points(ply + 1, n)))
        })
        .filter(|&(_, lost)| lost >= LOSS)
        .collect();
    suspects.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut turns: Vec<Turn> = suspects
        .into_iter()
        .filter_map(|(ply, _)| {
            let why =
                |board: &Board, mv, kinds: &[Kind]| explain(board, Some(mv), nodes, kinds, signals);
            let (board, mv) = (&boards[ply], moves[ply]);
            let played = why(board, mv, &[Kind::Better, Kind::Allows])?;
            let line = |kind| {
                played
                    .reasons
                    .iter()
                    .find(|r| r.kind == kind)
                    .map(|r| &r.line)
            };
            // Without a better move it is not sure enough to call this one a mistake.
            let best = line(Kind::Better)?[0];
            let answer = line(Kind::Allows).map(|l| l[1]);
            let for_reply = [Kind::Mate, Kind::Taken, Kind::Threat];
            let for_better = [Kind::Mate, Kind::Threat, Kind::Taken, Kind::Meets];
            Some(Turn {
                ply,
                better: why(board, best, &for_better)?,
                reply: answer.and_then(|r| why(&boards[ply + 1], r, &for_reply)),
                played,
            })
        })
        .take(MOST)
        .collect();
    turns.sort_by_key(|t| t.ply);
    turns
}

impl Turn {
    /// `11.Bg5 (White)`, then one line for each reason.
    pub fn text(&self) -> Vec<String> {
        let mut words = self.played.fen.split(' ').skip(1);
        let white = words.next() == Some("w");
        let number = words.nth(3).unwrap_or("?");
        let (dots, side) = if white {
            (".", "White")
        } else {
            ("...", "Black")
        };
        let mut lines = vec![format!("{number}{dots}{} ({side})", self.played.san)];
        lines.extend(self.played.sentences());
        for other in self.reply.iter().chain([&self.better]) {
            lines.extend(other.sentences().iter().map(|line| about(&other.san, line)));
        }
        lines
    }
}

/// A reason for another move than the one in the title, so it is named.
fn about(san: &str, line: &str) -> String {
    if let Some(rest) = line.strip_prefix("Its next idea is") {
        format!("The idea of {san} is{rest}")
    } else if let Some(rest) = line.strip_prefix("It ") {
        format!("{san} {rest}")
    } else {
        line.to_string()
    }
}

/// The moves of a game: `e4 e5`, `e2e4 e7e5` or `1. e4 e5 2. Nf3`. An error names the first
/// word that is not a legal move there.
pub fn read_moves(start: &Board, text: &str) -> Result<Vec<Move>, String> {
    let mut board = start.clone();
    let mut moves = Vec::new();
    for word in text.split_whitespace() {
        // `1.e4`, `1.`, `1...`: what follows the last dot.
        let word = word.rsplit('.').next().unwrap_or(word);
        if ["", "1-0", "0-1", "1/2-1/2", "*"].contains(&word) {
            continue;
        }
        let mv = read_move(&board, word).ok_or_else(|| {
            let place = moves.len() + 1;
            format!("\"{word}\" is not a legal move there (half-move {place}).")
        })?;
        board.make_move(mv);
        moves.push(mv);
    }
    Ok(moves)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fen::STARTPOS_FEN;

    #[test]
    fn reads_moves() {
        let start = Board::from_fen(STARTPOS_FEN).unwrap();
        let game = read_moves(&start, "1. e4 e5 2.Nf3 b8c6 3. Bb5 a6 1/2-1/2").unwrap();
        assert_eq!(game.len(), 6);
        assert_eq!(game[3].to_uci(), "b8c6");
        let error = read_moves(&start, "1. e4 e5 2. Ke3").unwrap_err();
        assert_eq!(error, "\"Ke3\" is not a legal move there (half-move 3).");
    }

    #[test]
    fn finds_the_turning_point() {
        let start = Board::from_fen(STARTPOS_FEN).unwrap();
        let game = read_moves(&start, "e4 e5 Bc4 Nc6 Qh5 Nf6 Qxf7#").unwrap();
        let turns = turning_points(&start, &game, 2_000, &Arc::default());
        let last = turns.last().expect("a turning point");
        assert_eq!(last.ply, 5);
        let text = last.text();
        assert_eq!(text[0], "3...Nf6 (Black)");
        assert!(text[1].contains(" was better: "), "{text:?}");
        assert!(text[2].starts_with("It allows Qxf7#."), "{text:?}");
        assert_eq!(text[3], "Qxf7# is checkmate.");
    }
}
