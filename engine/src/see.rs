//! Static exchange evaluation: material outcome of the capture sequence that a
//! move starts on its target square, both sides always recapturing with their
//! least valuable piece and free to stop when continuing would lose material.

use crate::board::Board;
use crate::magic::{bishop_attacks, rook_attacks};
use crate::mov::{Move, MoveKind};
use crate::piece::PieceKind;
use crate::square::{bb, Square};

/// Common values, published by Tomasz Michniewski among others (see `eval.rs`).
pub const SEE_VALUES: [i32; 6] = [100, 320, 330, 500, 900, 20_000];

/// Does the exchange started by `mv` win at least `threshold` centipawns?
pub fn see_ge(board: &Board, mv: Move, threshold: i32) -> bool {
    if mv.kind == MoveKind::Castle {
        return threshold <= 0;
    }
    let Some(mover) = board.piece_at(mv.from) else {
        return false;
    };
    let captured = if mv.kind == MoveKind::EnPassant {
        SEE_VALUES[0]
    } else {
        board
            .piece_at(mv.to)
            .map_or(0, |p| SEE_VALUES[p.kind.index()])
    };
    let (gain, at_risk) = match mv.promotion {
        Some(p) => (
            captured + SEE_VALUES[p.index()] - SEE_VALUES[0],
            SEE_VALUES[p.index()],
        ),
        None => (captured, SEE_VALUES[mover.kind.index()]),
    };

    // `balance` is what the side that just moved is ahead of its goal, first
    // assuming no recapture and then assuming the moved piece is lost.
    let mut balance = gain - threshold;
    if balance < 0 {
        return false;
    }
    balance -= at_risk;
    if balance >= 0 {
        return true;
    }

    let p = &board.pieces;
    let diagonal = p[2] | p[4] | p[8] | p[10];
    let straight = p[3] | p[4] | p[9] | p[10];
    let mut occ = board.occupied() & !bb(mv.from) | bb(mv.to);
    if mv.kind == MoveKind::EnPassant {
        occ &= !bb(Square(mv.to.0 ^ 8));
    }
    let mut attackers = board.attackers_to(mv.to, occ) & occ;
    let mut side = mover.color.opposite();
    let mut winning = true; // from the first mover's point of view

    loop {
        let ours = attackers & board.color_bb(side);
        if ours == 0 {
            break;
        }
        let base = side.index() * 6;
        let kind = (0..6).find(|&k| ours & p[base + k] != 0).unwrap_or(5);
        if kind == PieceKind::King.index() && attackers & board.color_bb(side.opposite()) != 0 {
            break; // the king may not step into an attack
        }
        winning = !winning;
        let piece = ours & p[base + kind];
        occ ^= 1 << piece.trailing_zeros();
        // Lines through the vacated square may open for sliders behind it.
        if matches!(kind, 0 | 2 | 4) {
            attackers |= bishop_attacks(mv.to, occ) & diagonal;
        }
        if matches!(kind, 3 | 4) {
            attackers |= rook_attacks(mv.to, occ) & straight;
        }
        attackers &= occ;
        balance = -balance - 1 - SEE_VALUES[kind];
        side = side.opposite();
        if balance >= 0 {
            break;
        }
    }
    winning
}

/// Exact exchange value, found by bisection over [`see_ge`]. For tests.
pub fn see_capture_value(board: &Board, mv: Move) -> i32 {
    let (mut lo, mut hi) = (-2_000i32, 2_000i32);
    while lo < hi {
        let mid = (lo + hi + 1).div_euclid(2);
        if see_ge(board, mv, mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movegen::generate_legal_moves;

    #[test]
    fn exchange_values_match_hand_computed_results() {
        for (name, fen, uci, expected) in [
            (
                "rook takes loose pawn",
                "4k3/8/8/p7/8/8/8/R3K3 w - - 0 1",
                "a1a5",
                100,
            ),
            (
                "same with a second rook behind",
                "4k3/8/8/p7/8/R7/R7/4K3 w - - 0 1",
                "a3a5",
                100,
            ),
            (
                "pawn takes loose queen",
                "4k3/8/8/3q4/4P3/8/8/3RK3 w - - 0 1",
                "e4d5",
                900,
            ),
            (
                "queen takes defended pawn",
                "4k3/8/1p6/p7/8/8/8/Q3K3 w - - 0 1",
                "a1a5",
                -800,
            ),
            (
                "knight takes defended rook",
                "4k3/8/1p6/r7/8/1N6/8/4K3 w - - 0 1",
                "b3a5",
                180,
            ),
            (
                "rook battery wins a defended pawn",
                "3rk3/8/8/3p4/8/8/3R4/3RK3 w - - 0 1",
                "d2d5",
                100,
            ),
            (
                "too few attackers",
                "3rk3/3r4/8/3p4/8/8/3R4/3RK3 w - - 0 1",
                "d2d5",
                -400,
            ),
            (
                "king cannot recapture into attack",
                "8/8/3k4/3p4/8/8/3R4/3RK3 w - - 0 1",
                "d2d5",
                100,
            ),
            (
                "en passant",
                "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1",
                "e5d6",
                100,
            ),
            (
                "quiet move into a pawn attack",
                "4k3/8/2p5/8/8/2N5/8/4K3 w - - 0 1",
                "c3d5",
                -320,
            ),
        ] {
            let board = Board::from_fen(fen).unwrap();
            let mv = generate_legal_moves(&board)
                .into_iter()
                .find(|m| m.to_uci() == uci)
                .unwrap();
            assert_eq!(see_capture_value(&board, mv), expected, "{name}");
        }
    }
}
