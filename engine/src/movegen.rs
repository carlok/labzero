//! Fully legal move generation using check and pin masks, so no candidate has
//! to be played on the board to find out whether it leaves the king attacked.

use std::mem::MaybeUninit;
use std::ops::{Deref, DerefMut};

use crate::board::{Board, BLACK_OO, BLACK_OOO, WHITE_OO, WHITE_OOO};
use crate::color::Color;
use crate::magic::{between, bishop_attacks, line, queen_attacks, rook_attacks};
use crate::mov::{Move, MoveKind};
use crate::piece::PieceKind;
use crate::square::{
    bb, king_attack_bb, knight_attack_bb, pawn_attack_bb, piece_index, pop_lsb, Square, RANKS,
};

/// Fixed-capacity move list living on the stack (218 is the known maximum).
pub struct MoveList {
    moves: [MaybeUninit<Move>; 256],
    len: usize,
}

impl MoveList {
    #[inline]
    pub fn new() -> Self {
        Self {
            // SAFETY: an array of `MaybeUninit` needs no initialisation. Writing
            // `[uninit(); 256]` instead makes the compiler clear the whole list.
            moves: unsafe { MaybeUninit::uninit().assume_init() },
            len: 0,
        }
    }

    #[inline(always)]
    pub fn push(&mut self, mv: Move) {
        self.moves[self.len] = MaybeUninit::new(mv);
        self.len += 1;
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }
}

impl Default for MoveList {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for MoveList {
    type Target = [Move];
    #[inline(always)]
    fn deref(&self) -> &[Move] {
        // SAFETY: the first `len` entries were initialised by `push`.
        unsafe { std::slice::from_raw_parts(self.moves.as_ptr().cast(), self.len) }
    }
}

impl DerefMut for MoveList {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut [Move] {
        // SAFETY: as in `deref`.
        unsafe { std::slice::from_raw_parts_mut(self.moves.as_mut_ptr().cast(), self.len) }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum GenKind {
    All,
    /// Captures, en passant and every promotion.
    Noisy,
    /// Everything `Noisy` leaves out.
    Quiet,
}

pub fn generate_legal_moves(board: &Board) -> Vec<Move> {
    let mut list = MoveList::new();
    generate(board, GenKind::All, !0, &mut list);
    list.to_vec()
}

/// Is `mv` (for example from the hash table) legal here?
pub fn is_legal(board: &Board, mv: Move) -> bool {
    let mut list = MoveList::new();
    generate(board, GenKind::All, bb(mv.from), &mut list);
    list.contains(&mv)
}

#[inline]
fn push_targets(from: Square, mut targets: u64, enemy: u64, out: &mut MoveList) {
    while let Some(to) = pop_lsb(&mut targets) {
        out.push(if enemy & bb(to) != 0 {
            Move::capture(from, to)
        } else {
            Move::quiet(from, to)
        });
    }
}

/// Append the legal moves of `kind` made by pieces standing on `from_mask`.
pub fn generate(board: &Board, kind: GenKind, from_mask: u64, out: &mut MoveList) {
    let us = board.stm;
    let them = us.opposite();
    let own = board.color_bb(us);
    let enemy = board.color_bb(them);
    let occ = own | enemy;
    let mine = &board.pieces[us.index() * 6..us.index() * 6 + 6];
    let theirs = &board.pieces[them.index() * 6..them.index() * 6 + 6];
    let king = board.king_square(us);

    let wanted = match kind {
        GenKind::All => !own,
        GenKind::Noisy => enemy,
        GenKind::Quiet => !occ,
    };

    let mut king_from = mine[5] & from_mask;
    while let Some(from) = pop_lsb(&mut king_from) {
        let mut targets = king_attack_bb(from) & wanted;
        let without_king = occ ^ bb(from);
        while let Some(to) = pop_lsb(&mut targets) {
            if !board.attacked_with_occ(to, them, without_king) {
                push_targets(from, bb(to), enemy, out);
            }
        }
    }

    // Test positions may have no king: then nothing is pinned or in check.
    let (mut pinned, mut evasion) = (0u64, !0u64);
    let mut in_check = false;
    if king.0 < 64 {
        let checkers = board.attackers_to(king, occ) & enemy;
        if checkers != 0 {
            if checkers & (checkers - 1) != 0 {
                return;
            }
            in_check = true;
            evasion = checkers | between(king, Square(checkers.trailing_zeros() as u8));
        }
        let mut snipers = (rook_attacks(king, 0) & (theirs[3] | theirs[4]))
            | (bishop_attacks(king, 0) & (theirs[2] | theirs[4]));
        while let Some(s) = pop_lsb(&mut snipers) {
            let blockers = between(king, s) & occ;
            if blockers != 0 && blockers & (blockers - 1) == 0 {
                pinned |= blockers & own;
            }
        }
    }
    let allowed = |from: Square| {
        if pinned & bb(from) != 0 {
            evasion & line(king, from)
        } else {
            evasion
        }
    };

    let mut b = mine[1] & from_mask & !pinned;
    while let Some(from) = pop_lsb(&mut b) {
        push_targets(from, knight_attack_bb(from) & wanted & evasion, enemy, out);
    }
    for (idx, attacks) in [
        (2, bishop_attacks as fn(Square, u64) -> u64),
        (3, rook_attacks),
        (4, queen_attacks),
    ] {
        let mut b = mine[idx] & from_mask;
        while let Some(from) = pop_lsb(&mut b) {
            push_targets(
                from,
                attacks(from, occ) & wanted & allowed(from),
                enemy,
                out,
            );
        }
    }

    let (last, start, up): (u64, u64, i8) = match us {
        Color::White => (RANKS[7], RANKS[1], 8),
        Color::Black => (RANKS[0], RANKS[6], -8),
    };
    let mut b = mine[0] & from_mask;
    while let Some(from) = pop_lsb(&mut b) {
        let ok = allowed(from);
        let one = Square((from.0 as i8 + up) as u8);
        let mut targets = pawn_attack_bb(from, us) & enemy & ok;
        let free = occ & bb(one) == 0;
        if free {
            targets |= bb(one) & ok;
        }
        if targets & last != 0 {
            if kind != GenKind::Quiet {
                while let Some(to) = pop_lsb(&mut targets) {
                    for p in [
                        PieceKind::Queen,
                        PieceKind::Knight,
                        PieceKind::Rook,
                        PieceKind::Bishop,
                    ] {
                        out.push(Move::promotion(from, to, p));
                    }
                }
            }
        } else {
            push_targets(from, targets & wanted, enemy, out);
            if free && bb(from) & start != 0 && kind != GenKind::Noisy {
                let two = Square((one.0 as i8 + up) as u8);
                if bb(two) & ok & !occ != 0 {
                    out.push(Move {
                        from,
                        to: two,
                        promotion: None,
                        kind: MoveKind::DoublePush,
                    });
                }
            }
        }
    }

    if let Some(ep) = board.ep_square.filter(|_| kind != GenKind::Quiet) {
        let victim = Square(ep.0 ^ 8);
        let mut b = mine[0] & from_mask & pawn_attack_bb(ep, them);
        if board.pieces[piece_index(them, PieceKind::Pawn)] & bb(victim) == 0 {
            b = 0;
        }
        while let Some(from) = pop_lsb(&mut b) {
            // Both pawns leave their squares, so test the resulting lines.
            let after = (occ ^ bb(from) ^ bb(victim)) | bb(ep);
            let exposed = king.0 < 64
                && (rook_attacks(king, after) & (theirs[3] | theirs[4]) != 0
                    || bishop_attacks(king, after) & (theirs[2] | theirs[4]) != 0);
            let answers_check = evasion & (bb(victim) | bb(ep)) != 0;
            if !exposed && answers_check {
                out.push(Move {
                    from,
                    to: ep,
                    promotion: None,
                    kind: MoveKind::EnPassant,
                });
            }
        }
    }

    if kind != GenKind::Noisy && !in_check && from_mask & mine[5] != 0 {
        generate_castling(board, us, occ, out);
    }
}

fn generate_castling(board: &Board, us: Color, occ: u64, out: &mut MoveList) {
    let (base, short, long) = match us {
        Color::White => (0u8, WHITE_OO, WHITE_OOO),
        Color::Black => (56, BLACK_OO, BLACK_OOO),
    };
    let king = Square(base + 4);
    let rooks = board.pieces[piece_index(us, PieceKind::Rook)];
    if board.pieces[piece_index(us, PieceKind::King)] & bb(king) == 0 {
        return;
    }
    // (right, rook square, squares that must be empty, king path, target)
    for (right, rook, empty, path, to) in [
        (short, base + 7, 0x60u64, [base + 5, base + 6], base + 6),
        (long, base, 0x0E, [base + 3, base + 2], base + 2),
    ] {
        if board.castling & right != 0
            && rooks & bb(Square(rook)) != 0
            && occ & (empty << base) == 0
            && !path
                .iter()
                .any(|&s| board.is_square_attacked(Square(s), us.opposite()))
        {
            out.push(Move {
                from: king,
                to: Square(to),
                promotion: None,
                kind: MoveKind::Castle,
            });
        }
    }
}
