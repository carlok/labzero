//! Shared helpers for the training-data tools.

use labzero::board::Board;
use labzero::color::Color;
use labzero::square::pop_lsb;

pub const RECORD: usize = 68;
/// Result byte of positions that do not come from a finished game.
pub const NO_RESULT: u8 = 255;

/// One training record: 32 little-endian u16 features as seen by the side to
/// move (relative colour * 384 + kind * 64 + square, unused slots 768), then
/// i16 centipawns, u8 piece count and u8 result (0 loss, 1 draw, 2 win).
pub fn record(board: &Board, cp: i16, result: u8) -> Option<[u8; RECORD]> {
    let mut rec = [0u8; RECORD];
    let mut n = 0;
    for (idx, &pieces) in board.pieces.iter().enumerate() {
        let rel = usize::from((idx >= 6) != (board.stm == Color::Black));
        let mut b = pieces;
        while let Some(sq) = pop_lsb(&mut b) {
            if n == 32 {
                return None;
            }
            let s = if board.stm == Color::White {
                sq.0
            } else {
                sq.0 ^ 56
            };
            let f = (rel * 384 + (idx % 6) * 64 + s as usize) as u16;
            rec[n * 2..n * 2 + 2].copy_from_slice(&f.to_le_bytes());
            n += 1;
        }
    }
    for i in n..32 {
        rec[i * 2..i * 2 + 2].copy_from_slice(&768u16.to_le_bytes());
    }
    rec[64..66].copy_from_slice(&cp.to_le_bytes());
    rec[66] = n as u8;
    rec[67] = result;
    Some(rec)
}
