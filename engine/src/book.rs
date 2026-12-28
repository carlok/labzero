//! Opening book: a text file with one line of UCI moves per row, all from the
//! standard start position. Every position on a line suggests its next move, so
//! transpositions are found and leaving a line simply ends the book.
//!
//! A file name ending in `.bin` is read as a Polyglot book instead.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::board::Board;
use crate::mov::Move;
use crate::movegen::generate_legal_moves;
use crate::polyglot::PolyglotBook;

#[derive(Default)]
pub struct Book {
    /// Position key -> suggested moves with how many lines contain them.
    moves: HashMap<u64, Vec<(Move, u32)>>,
    polyglot: Option<PolyglotBook>,
    enabled: bool,
}

impl Book {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn load_file(&mut self, path: &Path) -> std::io::Result<()> {
        self.moves.clear();
        self.polyglot = None;
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
        {
            self.polyglot = Some(PolyglotBook::open(path)?);
        } else {
            self.load_text(&fs::read_to_string(path)?);
        }
        Ok(())
    }

    /// A token starting with `!` is played on the board but not suggested: it
    /// stands for an opponent's move we would not choose ourselves.
    fn load_text(&mut self, text: &str) {
        self.moves.clear();
        for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
            let mut board = Board::default();
            for token in line.split_whitespace() {
                let (uci, suggest) = match token.strip_prefix('!') {
                    Some(rest) => (rest, false),
                    None => (token, true),
                };
                let legal = generate_legal_moves(&board);
                let Some(mv) = legal.into_iter().find(|m| m.to_uci() == uci) else {
                    break;
                };
                if suggest {
                    let known = self.moves.entry(board.hash).or_default();
                    match known.iter_mut().find(|(m, _)| *m == mv) {
                        Some((_, n)) => *n += 1,
                        None => known.push((mv, 1)),
                    }
                }
                board.make_move(mv);
            }
        }
    }

    /// A suggested move, chosen at random in proportion to its line count or
    /// weight.
    pub fn probe(&mut self, board: &Board) -> Option<Move> {
        if !self.enabled {
            return None;
        }
        let legal = generate_legal_moves(board);
        let from_file;
        let known = match &mut self.polyglot {
            Some(book) => {
                from_file = book.moves(board, &legal).unwrap_or_default();
                &from_file
            }
            None => self.moves.get(&board.hash)?,
        };
        let total: u32 = known.iter().map(|(_, n)| n).sum();
        if total == 0 {
            return None;
        }
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos() as u64);
        let mut pick = ((seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33) % total as u64) as u32;
        known
            .iter()
            .find(|(_, n)| {
                let hit = pick < *n;
                pick = pick.wrapping_sub(if hit { 0 } else { *n });
                hit
            })
            .map(|(m, _)| *m)
            .filter(|m| legal.contains(m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(moves: &str) -> Board {
        let mut b = Board::default();
        for uci in moves.split_whitespace() {
            let mv = generate_legal_moves(&b)
                .into_iter()
                .find(|m| m.to_uci() == uci)
                .unwrap();
            b.make_move(mv);
        }
        b
    }

    #[test]
    fn suggests_moves_by_position_and_is_silent_elsewhere() {
        let mut book = Book::new();
        book.load_text("# comment\nd2d4 g8f6 c2c4 e7e6 g1f3\n!e2e4 e7e5\n");
        assert!(book.probe(&Board::default()).is_none(), "off by default");
        book.set_enabled(true);
        let mut uci = |b: &Board| book.probe(b).map(Move::to_uci);
        assert_eq!(uci(&Board::default()).as_deref(), Some("d2d4"));
        assert_eq!(uci(&after("e2e4")).as_deref(), Some("e7e5"));
        // Same position by another move order.
        assert_eq!(uci(&after("c2c4 e7e6 d2d4 g8f6")).as_deref(), Some("g1f3"));
        assert_eq!(uci(&after("a2a4")), None);
        assert_eq!(uci(&after("e2e4 e7e5 g1f3")), None);
    }
}
