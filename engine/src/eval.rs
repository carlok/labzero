use crate::board::Board;
use crate::color::Color;
use crate::mov::Move;
use crate::piece::PieceKind;
use crate::square::{
    bb, bit_count, knight_attack_bb, pawn_attack_bb, piece_index, pop_lsb, Square, FILES, RANKS,
};

use crate::params::eval_params;

// Original piece-square tables (mg); eg derived with king/endgame adjustments.
const PST_PAWN_MG: [i32; 64] = [
    0, 0, 0, 0, 0, 0, 0, 0, 5, 10, 10, -20, -20, 10, 10, 5, 5, -5, -10, 0, 0, -10, -5, 5, 0, 0, 0,
    20, 20, 0, 0, 0, 5, 5, 10, 25, 25, 10, 5, 5, 10, 10, 20, 30, 30, 20, 10, 10, 50, 50, 50, 50,
    50, 50, 50, 50, 0, 0, 0, 0, 0, 0, 0, 0,
];

const PST_PAWN_EG: [i32; 64] = [
    0, 0, 0, 0, 0, 0, 0, 0, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 20, 20, 20, 20, 10, 10, 20, 20,
    20, 30, 30, 20, 20, 20, 30, 30, 40, 50, 50, 40, 30, 30, 50, 50, 50, 50, 50, 50, 50, 50, 80, 80,
    80, 80, 80, 80, 80, 80, 0, 0, 0, 0, 0, 0, 0, 0,
];

const PST_KNIGHT_MG: [i32; 64] = [
    -50, -40, -30, -30, -30, -30, -40, -50, -40, -20, 0, 5, 5, 0, -20, -40, -30, 5, 10, 15, 15, 10,
    5, -30, -30, 0, 15, 20, 20, 15, 0, -30, -30, 5, 15, 20, 20, 15, 5, -30, -30, 0, 10, 15, 15, 10,
    0, -30, -40, -20, 0, 0, 0, 0, -20, -40, -50, -40, -30, -30, -30, -30, -40, -50,
];

const PST_KNIGHT_EG: [i32; 64] = [
    -30, -20, -10, -10, -10, -10, -20, -30, -20, -10, 0, 5, 5, 0, -10, -20, -10, 0, 5, 10, 10, 5,
    0, -10, -10, 5, 10, 15, 15, 10, 5, -10, -10, 0, 10, 15, 15, 10, 0, -10, -10, 0, 5, 10, 10, 5,
    0, -10, -20, -10, 0, 0, 0, 0, -10, -20, -30, -20, -10, -10, -10, -10, -20, -30,
];

const PST_BISHOP_MG: [i32; 64] = [
    -20, -10, -10, -10, -10, -10, -10, -20, -10, 5, 0, 0, 0, 0, 5, -10, -10, 10, 10, 10, 10, 10,
    10, -10, -10, 0, 10, 10, 10, 10, 0, -10, -10, 5, 10, 10, 10, 10, 5, -10, -10, 0, 5, 10, 10, 5,
    0, -10, -10, 0, 0, 0, 0, 0, 0, -10, -20, -10, -10, -10, -10, -10, -10, -20,
];

const PST_BISHOP_EG: [i32; 64] = [
    -10, -5, -5, -5, -5, -5, -5, -10, -5, 5, 5, 5, 5, 5, 5, -5, -5, 5, 10, 10, 10, 10, 5, -5, -5,
    5, 10, 10, 10, 10, 5, -5, -5, 5, 10, 10, 10, 10, 5, -5, -5, 5, 10, 10, 10, 10, 5, -5, -5, 5, 5,
    5, 5, 5, 5, -5, -10, -5, -5, -5, -5, -5, -5, -10,
];

const PST_ROOK_MG: [i32; 64] = [
    0, 0, 0, 5, 5, 0, 0, 0, -5, 0, 0, 0, 0, 0, 0, -5, -5, 0, 0, 0, 0, 0, 0, -5, -5, 0, 0, 0, 0, 0,
    0, -5, -5, 0, 0, 0, 0, 0, 0, -5, -5, 0, 0, 0, 0, 0, 0, -5, 5, 10, 10, 10, 10, 10, 5, 0, 0, 0,
    0, 0, 0, 0, 0, 0,
];

const PST_ROOK_EG: [i32; 64] = [
    5, 10, 10, 10, 10, 10, 10, 5, 5, 10, 10, 10, 10, 10, 10, 5, 5, 10, 10, 10, 10, 10, 10, 5, 5,
    10, 10, 10, 10, 10, 10, 5, 5, 10, 10, 10, 10, 10, 10, 5, 5, 10, 10, 10, 10, 10, 10, 5, 5, 10,
    10, 10, 10, 10, 10, 5, 5, 10, 10, 10, 10, 10, 10, 5,
];

const PST_QUEEN_MG: [i32; 64] = [
    -20, -10, -10, -5, -5, -10, -10, -20, -10, 0, 5, 0, 0, 0, 0, -10, -10, 5, 5, 5, 5, 5, 0, -10,
    0, 0, 5, 5, 5, 5, 0, -5, -5, 0, 5, 5, 5, 5, 0, -5, -10, 0, 5, 5, 5, 5, 0, -10, -10, 0, 0, 0, 0,
    0, 0, -10, -20, -10, -10, -5, -5, -10, -10, -20,
];

const PST_QUEEN_EG: [i32; 64] = [
    -10, -5, -5, 0, 0, -5, -5, -10, -5, 0, 5, 5, 5, 5, 0, -5, -5, 5, 5, 5, 5, 5, 5, -5, 0, 5, 5, 5,
    5, 5, 5, 0, 0, 5, 5, 5, 5, 5, 5, 0, -5, 0, 5, 5, 5, 5, 5, 0, -5, -5, 0, 0, 0, 0, 0, -5, -10,
    -5, -5, 0, 0, -5, -5, -10,
];

const PST_KING_MG: [i32; 64] = [
    20, 30, 10, 0, 0, 10, 30, 20, 20, 20, 0, 0, 0, 0, 20, 20, -10, -20, -20, -20, -20, -20, -20,
    -10, -20, -30, -30, -40, -40, -30, -30, -20, -30, -40, -40, -50, -50, -40, -40, -30, -30, -40,
    -40, -50, -50, -40, -40, -30, -30, -40, -40, -50, -50, -40, -40, -30, -30, -40, -40, -50, -50,
    -40, -40, -30,
];

const PST_KING_EG: [i32; 64] = [
    -30, -20, -10, -10, -10, -10, -20, -30, -20, -10, 0, 5, 5, 0, -10, -20, -10, 0, 10, 15, 15, 10,
    0, -10, -10, 0, 15, 20, 20, 15, 0, -10, -10, 0, 15, 20, 20, 15, 0, -10, -10, 0, 10, 15, 15, 10,
    0, -10, -20, -10, 0, 0, 0, 0, -10, -20, -40, -30, -20, -10, -10, -10, -20, -40,
];

fn pst_mg(kind: PieceKind) -> &'static [i32; 64] {
    match kind {
        PieceKind::Pawn => &PST_PAWN_MG,
        PieceKind::Knight => &PST_KNIGHT_MG,
        PieceKind::Bishop => &PST_BISHOP_MG,
        PieceKind::Rook => &PST_ROOK_MG,
        PieceKind::Queen => &PST_QUEEN_MG,
        PieceKind::King => &PST_KING_MG,
    }
}

fn pst_eg(kind: PieceKind) -> &'static [i32; 64] {
    match kind {
        PieceKind::Pawn => &PST_PAWN_EG,
        PieceKind::Knight => &PST_KNIGHT_EG,
        PieceKind::Bishop => &PST_BISHOP_EG,
        PieceKind::Rook => &PST_ROOK_EG,
        PieceKind::Queen => &PST_QUEEN_EG,
        PieceKind::King => &PST_KING_EG,
    }
}

fn mirror_sq(sq: Square) -> Square {
    Square::new(sq.file(), 7 - sq.rank())
}

fn game_phase(board: &Board) -> i32 {
    let mut phase = 0u32;
    for color in [Color::White, Color::Black] {
        let base = color.index() * 6;
        phase += bit_count(board.pieces[base + PieceKind::Knight.index()]);
        phase += bit_count(board.pieces[base + PieceKind::Bishop.index()]);
        phase += bit_count(board.pieces[base + PieceKind::Rook.index()]) * 2;
        phase += bit_count(board.pieces[base + PieceKind::Queen.index()]) * 4;
    }
    (phase.min(24) * 256 / 24) as i32
}

fn piece_pst(kind: PieceKind, sq: Square, phase: i32) -> i32 {
    let mg = pst_mg(kind)[sq.index() as usize];
    let eg = pst_eg(kind)[sq.index() as usize];
    (phase * mg + (256 - phase) * eg) / 256
}

fn taper_mg_eg(mg: i32, eg: i32, phase: i32) -> i32 {
    (phase * mg + (256 - phase) * eg) / 256
}

fn is_passed_pawn(board: &Board, color: Color, sq: Square) -> bool {
    let enemy = color.opposite();
    let enemy_pawns = board.pieces[piece_index(enemy, PieceKind::Pawn)];
    let file = sq.file();
    let rank = sq.rank();

    let mut file_mask = 0u64;
    for df in -1i8..=1 {
        let f = file as i8 + df;
        if (0..8).contains(&f) {
            file_mask |= FILES[f as usize];
        }
    }

    let enemy_on_files = enemy_pawns & file_mask;
    let ahead = if color == Color::White {
        let mut mask = 0u64;
        for r in (rank + 1)..8 {
            mask |= RANKS[r as usize];
        }
        mask
    } else {
        let mut mask = 0u64;
        for r in 0..rank {
            mask |= RANKS[r as usize];
        }
        mask
    };
    enemy_on_files & ahead == 0
}

fn is_protected_passer(board: &Board, color: Color, sq: Square) -> bool {
    let pawns = board.pieces[piece_index(color, PieceKind::Pawn)];
    let mut p = pawns;
    while let Some(def_sq) = pop_lsb(&mut p) {
        if def_sq == sq {
            continue;
        }
        if pawn_attack_bb(def_sq, color) & bb(sq) != 0 {
            return true;
        }
    }
    false
}

fn passed_pawns(board: &Board, phase: i32) -> i32 {
    const MG_RANK: [i32; 8] = [0, 0, 8, 16, 28, 45, 75, 0];
    const EG_RANK: [i32; 8] = [0, 0, 12, 28, 50, 85, 140, 0];
    const MG_PROTECTED: i32 = 10;
    const EG_PROTECTED: i32 = 18;

    let mut s = 0;
    for color in [Color::White, Color::Black] {
        let sign = if color == Color::White { 1 } else { -1 };
        let pawns = board.pieces[piece_index(color, PieceKind::Pawn)];
        let mut p = pawns;
        while let Some(sq) = pop_lsb(&mut p) {
            if !is_passed_pawn(board, color, sq) {
                continue;
            }
            let rel_rank = if color == Color::White {
                sq.rank() as usize
            } else {
                (7 - sq.rank()) as usize
            };
            let bonus = taper_mg_eg(MG_RANK[rel_rank], EG_RANK[rel_rank], phase);
            s += sign * bonus;
            if is_protected_passer(board, color, sq) {
                s += sign * taper_mg_eg(MG_PROTECTED, EG_PROTECTED, phase);
            }
        }
    }
    s
}

fn mobility(board: &Board, phase: i32) -> i32 {
    let p = eval_params();
    let (knight_mg, knight_eg) = p.mob_knight;
    let (bishop_mg, bishop_eg) = p.mob_bishop;
    let (rook_mg, rook_eg) = p.mob_rook;
    let (queen_mg, queen_eg) = p.mob_queen;

    let occ = board.occupied();
    let mut s = 0;
    for color in [Color::White, Color::Black] {
        let sign = if color == Color::White { 1 } else { -1 };
        let own = board.color_bb(color);

        let mut knights = board.pieces[piece_index(color, PieceKind::Knight)];
        while let Some(sq) = pop_lsb(&mut knights) {
            let attacks = bit_count(knight_attack_bb(sq) & !own);
            let w = taper_mg_eg(knight_mg, knight_eg, phase);
            s += sign * attacks as i32 * w;
        }

        let mut bishops = board.pieces[piece_index(color, PieceKind::Bishop)];
        while let Some(sq) = pop_lsb(&mut bishops) {
            let attacks = bit_count(crate::magic::bishop_attacks(sq, occ) & !own);
            let w = taper_mg_eg(bishop_mg, bishop_eg, phase);
            s += sign * attacks as i32 * w;
        }

        let mut rooks = board.pieces[piece_index(color, PieceKind::Rook)];
        while let Some(sq) = pop_lsb(&mut rooks) {
            let attacks = bit_count(crate::magic::rook_attacks(sq, occ) & !own);
            let w = taper_mg_eg(rook_mg, rook_eg, phase);
            s += sign * attacks as i32 * w;
        }

        let mut queens = board.pieces[piece_index(color, PieceKind::Queen)];
        while let Some(sq) = pop_lsb(&mut queens) {
            let attacks = bit_count(crate::magic::queen_attacks(sq, occ) & !own);
            let w = taper_mg_eg(queen_mg, queen_eg, phase);
            s += sign * attacks as i32 * w;
        }
    }
    s
}

pub fn evaluate(board: &Board) -> i32 {
    let phase = game_phase(board);
    let mut score = 0i32;

    for sq in 0..64u8 {
        let s = Square(sq);
        if let Some(p) = board.piece_at(s) {
            let sign = if p.color == Color::White { 1 } else { -1 };
            let pst_sq = if p.color == Color::White {
                s
            } else {
                mirror_sq(s)
            };
            score +=
                sign * (eval_params().material[p.kind.index()] + piece_pst(p.kind, pst_sq, phase));
        }
    }

    score += bishop_pair(board);
    score += rook_files(board);
    score += pawn_structure(board);
    score += passed_pawns(board, phase);
    score += mobility(board, phase);
    score += king_safety(board);

    if board.stm == Color::White {
        score
    } else {
        -score
    }
}

/// Extra guidance when one side has only its king left and the other can force
/// mate: push the lone king to the edge (to a corner of the bishop's colour in
/// bishop-and-knight endings) and bring the kings together. Side-to-move view.
#[inline]
pub fn endgame_drive(board: &Board) -> i32 {
    let bare = |c: Color| board.color_bb(c).count_ones() == 1;
    let (strong, weak) = match (bare(Color::White), bare(Color::Black)) {
        (false, true) => (Color::White, Color::Black),
        (true, false) => (Color::Black, Color::White),
        _ => return 0,
    };
    let p = &board.pieces[strong.index() * 6..strong.index() * 6 + 6];
    let (minors, bishops, knights) = (p[1] | p[2], p[2], p[1]);
    let heavy = p[3] | p[4] != 0;
    let minor_mate = minors.count_ones() >= 2
        && bishops != 0
        && (knights != 0 || !board.insufficient_material());
    if !heavy && !minor_mate {
        return 0;
    }
    let lone = board.king_square(weak);
    let (f, r) = (lone.file() as i32, lone.rank() as i32);
    let edge = f.min(7 - f).min(r.min(7 - r));
    let mut drive =
        400 + (3 - edge) * 30 + (7 - king_distance(board.king_square(strong), lone)) * 12;
    if !heavy && knights != 0 && bishops.count_ones() == 1 {
        // Dark corners are a1 and h8.
        let to_corner = if bishops & DARK != 0 {
            (f + r).min(14 - f - r)
        } else {
            (7 - f + r).min(7 + f - r)
        };
        drive += (7 - to_corner) * 40;
    }
    if board.stm == strong {
        drive
    } else {
        -drive
    }
}

const DARK: u64 = 0xAA55_AA55_AA55_AA55;

/// With one bishop each, on opposite colours, and only pawns besides, a lead is
/// worth less than it looks: takes the score for the side to move and returns the
/// share of it to keep. That depends on the passed pawns of the side that is ahead.
/// The shares were measured on 90,000 positions from self-play, against positions
/// with bishops of one colour.
#[inline]
pub fn opposite_bishops(board: &Board, score: i32) -> i32 {
    let p = &board.pieces;
    if p[1] | p[3] | p[4] | p[7] | p[9] | p[10] != 0
        || p[2].count_ones() != 1
        || p[8].count_ones() != 1
        || (p[2] & DARK == 0) == (p[8] & DARK == 0)
    {
        return score;
    }
    let ahead = if score >= 0 {
        board.stm
    } else {
        board.stm.opposite()
    };
    score * opposite_bishops_share(passed_files(board, ahead)) / 16
}

/// In sixteenths, from the files with a passed pawn (bit 0 is the a-file).
fn opposite_bishops_share(files: u8) -> i32 {
    let spread = match files {
        0 => 0,
        _ => 7 - files.leading_zeros() - files.trailing_zeros(),
    };
    match (files.count_ones(), spread) {
        (0, _) => 5,
        (1, _) => 8,
        (2, 7) => 6,
        (2, 3) => 12,
        (2, 0..=2) => 10,
        _ => 16,
    }
}

/// The files on which `side` has a passed pawn.
fn passed_files(board: &Board, side: Color) -> u8 {
    let (mut own, mut stop) = (
        board.pieces[side.index() * 6],
        board.pieces[side.opposite().index() * 6],
    );
    if side == Color::Black {
        (own, stop) = (own.swap_bytes(), stop.swap_bytes());
    }
    // Every square that an enemy pawn still has in front of it, as seen from here.
    stop |= (stop & !0x0101_0101_0101_0101) >> 1 | (stop & !0x8080_8080_8080_8080) << 1;
    stop >>= 8;
    stop |= stop >> 8;
    stop |= stop >> 16;
    stop |= stop >> 32;
    let mut passed = own & !stop;
    passed |= passed >> 32;
    passed |= passed >> 16;
    passed |= passed >> 8;
    passed as u8
}

/// A certain draw: bishops and rook's pawns against a king next to the promotion
/// corner, when the bishops do not control it. No check or pawn can then keep the
/// king out of the corner, and the other king cannot come near enough to do it.
#[inline]
pub fn bishop_misses_corner(board: &Board) -> bool {
    let p = &board.pieces;
    if p[1] | p[3] | p[4] | p[7] | p[9] | p[10] != 0 {
        return false;
    }
    let (strong, weak) = match (p[2], p[8]) {
        (0, 0) => return false,
        (_, 0) => (Color::White, Color::Black),
        (0, _) => (Color::Black, Color::White),
        _ => return false,
    };
    if board.color_bb(weak).count_ones() != 1 {
        return false;
    }
    let file = match p[strong.index() * 6] {
        0 => return false,
        pawns if pawns & !0x0101_0101_0101_0101 == 0 => 0,
        pawns if pawns & !0x8080_8080_8080_8080 == 0 => 7,
        _ => return false,
    };
    let corner = Square::new(file, if strong == Color::White { 7 } else { 0 });
    let colour = if DARK >> corner.0 & 1 != 0 {
        DARK
    } else {
        !DARK
    };
    (p[2] | p[8]) & colour == 0 && king_distance(board.king_square(weak), corner) <= 1
}

fn king_distance(a: Square, b: Square) -> i32 {
    (a.file() as i32 - b.file() as i32)
        .abs()
        .max((a.rank() as i32 - b.rank() as i32).abs())
}

fn bishop_pair(board: &Board) -> i32 {
    let mut s = 0;
    for color in [Color::White, Color::Black] {
        let base = color.index() * 6;
        if bit_count(board.pieces[base + PieceKind::Bishop.index()]) >= 2 {
            let v = eval_params().bishop_pair;
            s += if color == Color::White { v } else { -v };
        }
    }
    s
}

fn rook_files(board: &Board) -> i32 {
    let mut s = 0;
    for color in [Color::White, Color::Black] {
        let sign = if color == Color::White { 1 } else { -1 };
        let rooks = board.pieces[crate::square::piece_index(color, PieceKind::Rook)];
        let mut r = rooks;
        while r != 0 {
            let sq = Square(r.trailing_zeros() as u8);
            let file_bb = 0x0101_0101_0101_0101u64 << sq.file();
            let pawns_on_file = (board.pieces[crate::square::piece_index(color, PieceKind::Pawn)]
                | board.pieces[crate::square::piece_index(color.opposite(), PieceKind::Pawn)])
                & file_bb;
            if pawns_on_file == 0 {
                s += sign * eval_params().rook_open;
            } else if pawns_on_file
                & board.pieces[crate::square::piece_index(color, PieceKind::Pawn)]
                == 0
            {
                s += sign * eval_params().rook_semi;
            }
            r &= r - 1;
        }
    }
    s
}

fn pawn_structure(board: &Board) -> i32 {
    let mut s = 0;
    for color in [Color::White, Color::Black] {
        let sign = if color == Color::White { 1 } else { -1 };
        let pawns = board.pieces[crate::square::piece_index(color, PieceKind::Pawn)];
        for file in 0..8u8 {
            let file_bb = 0x0101_0101_0101_0101u64 << file;
            let file_pawns = pawns & file_bb;
            if bit_count(file_pawns) > 1 {
                s -= sign * 8;
            }
            let mut p = file_pawns;
            while p != 0 {
                let sq = Square(p.trailing_zeros() as u8);
                let adjacent_file = |f: i8| -> u64 {
                    if (0..8).contains(&f) {
                        0x0101_0101_0101_0101u64 << (f as u8)
                    } else {
                        0
                    }
                };
                let support_files =
                    adjacent_file(sq.file() as i8 - 1) | adjacent_file(sq.file() as i8 + 1);
                let friendly_adj = pawns
                    & support_files
                    & if color == Color::White {
                        !0u64 << sq.index()
                    } else {
                        (1u64 << sq.index()) - 1
                    };
                if friendly_adj == 0 {
                    s -= sign * 6;
                }
                p &= p - 1;
            }
        }
    }
    s
}

fn king_safety(board: &Board) -> i32 {
    let mut s = 0;
    for color in [Color::White, Color::Black] {
        let sign = if color == Color::White { 1 } else { -1 };
        let king_sq = board.king_square(color);
        let rank = king_sq.rank() as i8;
        let expected_rank = if color == Color::White { 0..2 } else { 6..8 };
        if expected_rank.contains(&rank) {
            let shield_rank = if color == Color::White {
                rank + 1
            } else {
                rank - 1
            };
            if (0..8).contains(&shield_rank) {
                for f in king_sq.file().saturating_sub(1)..=king_sq.file().saturating_add(1).min(7)
                {
                    let sq = Square::new(f, shield_rank as u8);
                    if let Some(p) = board.piece_at(sq) {
                        if p.color == color && p.kind == PieceKind::Pawn {
                            s += sign * 8;
                        }
                    }
                }
            }
        }
        let file_bb = 0x0101_0101_0101_0101u64 << king_sq.file();
        let enemy_rooks =
            board.pieces[crate::square::piece_index(color.opposite(), PieceKind::Rook)];
        if enemy_rooks & file_bb != 0 {
            s -= sign * 10;
        }
    }
    s
}

pub fn score_move(mv: Move) -> i32 {
    let mut s = 0;
    if mv.kind == crate::mov::MoveKind::Capture
        || mv.kind == crate::mov::MoveKind::EnPassant
        || mv.promotion.is_some()
    {
        s += 1000;
    }
    if mv.promotion.is_some() {
        s += 500;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endgame_king_pst_differs_from_startpos_balance() {
        let kpk = Board::from_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1").unwrap();
        let kpk_score = evaluate(&kpk);
        assert!(kpk_score > 80, "kpk score was {kpk_score}");
    }

    #[test]
    fn advanced_passed_pawn_beats_second_rank() {
        let advanced = Board::from_fen("7k/8/4P3/8/8/8/8/4K3 w - - 0 1").unwrap();
        let second_rank = Board::from_fen("7k/8/8/8/8/4P3/8/4K3 w - - 0 1").unwrap();
        assert!(
            evaluate(&advanced) > evaluate(&second_rank),
            "e6 passer should outscore e3 passer"
        );
    }

    #[test]
    fn blocked_pawn_not_passed() {
        let blocked = Board::from_fen("4k3/8/3p4/4P3/8/8/8/4K3 w - - 0 1").unwrap();
        let clear = Board::from_fen("4k3/8/8/4P3/8/8/8/4K3 w - - 0 1").unwrap();
        assert!(
            evaluate(&clear) > evaluate(&blocked),
            "unblocked passer should score higher than blocked e5"
        );
    }

    #[test]
    fn protected_passer_beats_unprotected() {
        let protected = Board::from_fen("7k/8/8/4P3/3P4/8/8/4K3 w - - 0 1").unwrap();
        let unprotected = Board::from_fen("7k/8/8/4P3/8/8/8/4K3 w - - 0 1").unwrap();
        assert!(
            evaluate(&protected) > evaluate(&unprotected),
            "protected e5 should outscore lone e5"
        );
    }

    #[test]
    fn open_bishop_mobility_beats_blocked() {
        let open = Board::from_fen("4k3/8/8/8/8/8/6B1/4K3 w - - 0 1").unwrap();
        let blocked = Board::from_fen("4k3/ppp5/8/8/8/8/8/2B1K3 w - - 0 1").unwrap();
        assert!(
            evaluate(&open) > evaluate(&blocked),
            "open g2 bishop should outscore blocked c1 bishop"
        );
    }

    #[test]
    fn krk_drive_rewards_pushing_bare_king_to_edge() {
        let center = Board::from_fen("8/8/8/4k3/8/8/6R1/4K3 w - - 0 1").unwrap();
        let edge = Board::from_fen("4k3/8/8/8/8/8/6R1/4K3 w - - 0 1").unwrap();

        assert!(
            endgame_drive(&edge) > endgame_drive(&center),
            "KRK should prefer the bare king near the edge"
        );
    }

    #[test]
    fn krk_drive_rewards_strong_king_approach() {
        let far = Board::from_fen("8/8/8/4k3/8/8/6R1/4K3 w - - 0 1").unwrap();
        let close = Board::from_fen("8/8/8/2K1k3/8/8/6R1/8 w - - 0 1").unwrap();

        assert!(
            endgame_drive(&close) > endgame_drive(&far),
            "KRK should prefer bringing the strong king closer"
        );
    }

    #[test]
    fn krk_drive_applies_symmetrically_for_black() {
        let center = Board::from_fen("4k3/6r1/8/8/4K3/8/8/8 b - - 0 1").unwrap();
        let edge = Board::from_fen("4k3/6r1/8/8/8/8/8/4K3 b - - 0 1").unwrap();

        assert!(
            endgame_drive(&edge) > endgame_drive(&center),
            "black KRK should prefer the bare king near the edge"
        );
    }

    #[test]
    fn a_rook_pawn_whose_corner_the_bishop_cannot_reach_is_a_draw() {
        let draw = |fen: &str| bishop_misses_corner(&Board::from_fen(fen).unwrap());
        // From the game LabZeroBot0 - SBNovella on Lichess, and its mirror images.
        for fen in [
            "1k6/8/K7/8/PB6/8/8/8 b - - 0 1",
            "1k6/8/K7/8/PB6/8/8/8 w - - 0 1",
            "6k1/8/7K/8/6BP/8/8/8 w - - 0 1",
            "8/8/8/pb6/8/k7/8/1K6 b - - 0 1",
        ] {
            assert!(draw(fen), "{fen}");
        }
        for (fen, why) in [
            (
                "1k6/8/K7/8/P1B5/8/8/8 w - - 0 1",
                "the bishop controls the corner",
            ),
            ("8/8/K7/8/PB4k1/8/8/8 w - - 0 1", "the king is too far away"),
            ("1k6/8/K7/8/1P6/B7/8/8 w - - 0 1", "not a rook's pawn"),
            ("1k6/8/K7/8/PB5P/8/8/8 w - - 0 1", "a second pawn elsewhere"),
            (
                "1k6/8/K7/8/PB4p1/8/8/8 w - - 0 1",
                "the pawn could change file by a capture",
            ),
            ("1k6/8/K7/8/PBN5/8/8/8 w - - 0 1", "another piece"),
            ("1k6/8/K7/8/P7/8/8/8 w - - 0 1", "no bishop"),
        ] {
            assert!(!draw(fen), "{why}");
        }
    }

    fn shared(fen: &str, score: i32) -> i32 {
        opposite_bishops(&Board::from_fen(fen).unwrap(), score)
    }

    #[test]
    fn opposite_bishops_count_for_less_without_passed_pawns_far_apart() {
        for (fen, kept, why) in [
            ("4kb2/5p2/8/8/8/8/5P2/4KB2 w - - 0 1", 100, "no passed pawn"),
            ("4kb2/8/8/8/8/8/5P2/4KB2 w - - 0 1", 160, "one"),
            ("4kb2/8/8/8/8/8/4PP2/4KB2 w - - 0 1", 200, "two neighbours"),
            (
                "4kb2/8/8/8/8/8/2P2P2/4KB2 w - - 0 1",
                240,
                "two with two files between",
            ),
            ("4kb2/8/8/8/8/8/1P3P2/4KB2 w - - 0 1", 320, "two far apart"),
            (
                "4kb2/8/8/8/8/8/P6P/4KB2 w - - 0 1",
                120,
                "both rook's pawns",
            ),
            ("4kb2/8/8/8/8/8/3PPP2/4KB2 w - - 0 1", 320, "three"),
            (
                "4kb2/8/8/8/5P2/8/5P2/4KB2 w - - 0 1",
                160,
                "doubled pawns are one",
            ),
        ] {
            assert_eq!(shared(fen, 320), kept, "{why}");
        }
        // The passed pawns of the side that is ahead count, whoever is to move.
        assert_eq!(shared("4kb2/8/8/8/8/8/4PP2/4KB2 b - - 0 1", -320), -200);
        assert_eq!(shared("4kb2/4pp2/8/8/8/8/8/4KB2 b - - 0 1", 320), 200);
        assert_eq!(shared("4kb2/4pp2/8/8/8/8/8/4KB2 w - - 0 1", -320), -200);
        // A pawn that has already gone past the other one is passed.
        assert_eq!(shared("4kb2/8/5P2/4p3/8/8/8/4KB2 w - - 0 1", 320), 160);
    }

    #[test]
    fn other_endings_keep_their_score() {
        for (fen, why) in [
            (
                "4kb2/8/8/8/8/8/4PP2/2B1K3 w - - 0 1",
                "bishops of the same colour",
            ),
            ("4kb2/7r/8/8/8/8/4PP1R/4KB2 w - - 0 1", "rooks"),
            ("4kb2/8/8/8/8/8/4PP2/4KBN1 w - - 0 1", "a knight"),
            (
                "4kb2/8/8/8/8/8/4PP2/2B1KB2 w - - 0 1",
                "two bishops against one",
            ),
            ("4k3/8/8/8/8/8/4PP2/4K3 w - - 0 1", "pawns only"),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                "the start",
            ),
        ] {
            assert_eq!(shared(fen, 320), 320, "{why}");
        }
    }
}
