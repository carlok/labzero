use crate::board::{Board, BLACK_OO, BLACK_OOO, WHITE_OO, WHITE_OOO};
use crate::color::Color;
use crate::mov::{Move, MoveKind};
use crate::piece::{Piece, PieceKind};
use crate::square::{bb, pawn_attack_bb, piece_index, Square};
use crate::zobrist;

#[derive(Clone, Debug)]
pub struct Undo {
    pub mv: Move,
    pub captured: Option<(Piece, Square)>,
    pub castling: u8,
    pub ep_square: Option<Square>,
    pub halfmove: u16,
    pub hash: u64,
    pub pawn_hash: u64,
    pub side_hash: [u64; 2],
}

pub(crate) fn castle_rook_squares(mv: Move) -> (Square, Square) {
    let rank = mv.from.rank();
    if mv.to.file() == 6 {
        (Square::new(7, rank), Square::new(5, rank))
    } else {
        (Square::new(0, rank), Square::new(3, rank))
    }
}

/// Castling rights that survive a move touching each square.
const CASTLING_KEEP: [u8; 64] = {
    let mut t = [0xFFu8; 64];
    t[0] = !WHITE_OOO;
    t[7] = !WHITE_OO;
    t[4] = !(WHITE_OO | WHITE_OOO);
    t[56] = !BLACK_OOO;
    t[63] = !BLACK_OO;
    t[60] = !(BLACK_OO | BLACK_OOO);
    t
};

#[inline(always)]
fn toggle(board: &mut Board, piece: Piece, sq: Square) {
    let b = bb(sq);
    board.pieces[piece_index(piece.color, piece.kind)] ^= b;
    board.colors[piece.color.index()] ^= b;
}

pub fn make_move(board: &mut Board, mv: Move) -> Undo {
    let stm = board.stm;
    let moving = board.piece_at(mv.from).expect("moving piece");
    debug_assert_eq!(moving.color, stm);
    let mut undo = Undo {
        mv,
        captured: None,
        castling: board.castling,
        ep_square: board.ep_square,
        halfmove: board.halfmove,
        hash: board.hash,
        pawn_hash: board.pawn_hash,
        side_hash: board.side_hash,
    };
    board.push_rep();
    board.halfmove += 1;
    let mut hash = board.hash ^ zobrist::side_key();
    if let Some(ep) = board.ep_square.take() {
        hash ^= zobrist::ep_file_key(ep.file());
    }

    let capture_sq = if mv.kind == MoveKind::EnPassant {
        Square(mv.to.0 ^ 8)
    } else {
        mv.to
    };
    if let Some(cap) = board.piece_at(capture_sq) {
        toggle(board, cap, capture_sq);
        board.mailbox[capture_sq.0 as usize] = None;
        let k = zobrist::piece_key(piece_index(cap.color, cap.kind), capture_sq);
        hash ^= k;
        if cap.kind == PieceKind::Pawn {
            board.pawn_hash ^= k;
        } else {
            board.side_hash[cap.color.index()] ^= k;
        }
        undo.captured = Some((cap, capture_sq));
        board.halfmove = 0;
    }

    let placed = Piece::new(stm, mv.promotion.unwrap_or(moving.kind));
    toggle(board, moving, mv.from);
    toggle(board, placed, mv.to);
    board.mailbox[mv.from.0 as usize] = None;
    board.mailbox[mv.to.0 as usize] = Some(placed);
    let from_key = zobrist::piece_key(piece_index(stm, moving.kind), mv.from);
    let to_key = zobrist::piece_key(piece_index(stm, placed.kind), mv.to);
    hash ^= from_key ^ to_key;

    if moving.kind == PieceKind::Pawn {
        board.halfmove = 0;
        board.pawn_hash ^= from_key;
        if mv.promotion.is_none() {
            board.pawn_hash ^= to_key;
        } else {
            board.side_hash[stm.index()] ^= to_key;
        }
        if mv.kind == MoveKind::DoublePush {
            // Record the square only when a pawn stands ready to use it, so
            // equal positions hash equally for repetition detection.
            let ep = Square(mv.to.0 ^ 8);
            let enemy = board.pieces[piece_index(stm.opposite(), PieceKind::Pawn)];
            if pawn_attack_bb(ep, stm) & enemy != 0 {
                board.ep_square = Some(ep);
                hash ^= zobrist::ep_file_key(ep.file());
            }
        }
    } else {
        board.side_hash[stm.index()] ^= from_key ^ to_key;
    }
    if mv.kind == MoveKind::Castle {
        let (rook_from, rook_to) = castle_rook_squares(mv);
        let rook = Piece::new(stm, PieceKind::Rook);
        toggle(board, rook, rook_from);
        toggle(board, rook, rook_to);
        board.mailbox[rook_from.0 as usize] = None;
        board.mailbox[rook_to.0 as usize] = Some(rook);
        let idx = piece_index(stm, PieceKind::Rook);
        let keys = zobrist::piece_key(idx, rook_from) ^ zobrist::piece_key(idx, rook_to);
        hash ^= keys;
        board.side_hash[stm.index()] ^= keys;
    }

    let castling =
        board.castling & CASTLING_KEEP[mv.from.0 as usize] & CASTLING_KEEP[mv.to.0 as usize];
    if castling != board.castling {
        hash ^= zobrist::castling_key(board.castling) ^ zobrist::castling_key(castling);
        board.castling = castling;
    }
    if stm == Color::Black {
        board.fullmove += 1;
    }
    board.stm = stm.opposite();
    board.hash = hash;
    undo
}

pub fn unmake_move(board: &mut Board, undo: Undo) {
    let stm = board.stm.opposite();
    board.stm = stm;
    board.castling = undo.castling;
    board.ep_square = undo.ep_square;
    board.halfmove = undo.halfmove;
    board.hash = undo.hash;
    board.pawn_hash = undo.pawn_hash;
    board.side_hash = undo.side_hash;
    board.rep_keys.pop();

    let mv = undo.mv;
    let placed = board.piece_at(mv.to).expect("piece on to");
    let moving = if mv.promotion.is_some() {
        Piece::new(stm, PieceKind::Pawn)
    } else {
        placed
    };
    toggle(board, placed, mv.to);
    toggle(board, moving, mv.from);
    board.mailbox[mv.to.0 as usize] = None;
    board.mailbox[mv.from.0 as usize] = Some(moving);

    if let Some((cap, sq)) = undo.captured {
        toggle(board, cap, sq);
        board.mailbox[sq.0 as usize] = Some(cap);
    }
    if mv.kind == MoveKind::Castle {
        let (rook_from, rook_to) = castle_rook_squares(mv);
        let rook = Piece::new(stm, PieceKind::Rook);
        toggle(board, rook, rook_to);
        toggle(board, rook, rook_from);
        board.mailbox[rook_to.0 as usize] = None;
        board.mailbox[rook_from.0 as usize] = Some(rook);
    }
    if stm == Color::Black {
        board.fullmove -= 1;
    }
}

#[cfg(test)]
mod tests {
    use crate::board::Board;
    use crate::movegen::generate_legal_moves;
    use crate::square::Square;

    #[test]
    fn incremental_state_matches_recomputation() {
        let mut seed = 99u64;
        for fen in [
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        ] {
            let mut b = Board::from_fen(fen).unwrap();
            let start = b.clone();
            let mut undos = Vec::new();
            for _ in 0..80 {
                let moves = generate_legal_moves(&b);
                if moves.is_empty() {
                    break;
                }
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695);
                undos.push(b.make_move(moves[(seed >> 33) as usize % moves.len()]));
                assert_eq!(b.hash, b.compute_hash());
                assert_eq!(b.pawn_hash, b.compute_pawn_hash());
                assert_eq!(b.side_hash, b.compute_side_hash());
                for color in [crate::color::Color::White, crate::color::Color::Black] {
                    let map = b.attack_map(color);
                    for sq in 0..64 {
                        let hit = b.is_square_attacked(Square(sq), color);
                        assert_eq!(map >> sq & 1 != 0, hit);
                    }
                }
            }
            while let Some(u) = undos.pop() {
                b.unmake_move(u);
            }
            assert_eq!(b.to_fen(), start.to_fen());
            assert_eq!((b.hash, b.pieces), (start.hash, start.pieces));
        }
    }
}
