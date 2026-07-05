//! Original NNUE-style evaluation feeding the existing alpha-beta search.
//!
//! This is the S3/S4 "disruptive bet" from the roadmap. The network and its
//! weights are entirely original to this project: weights are produced only by
//! the host trainer (`scripts/host-nnue-train.py`) from labzero's own self-play
//! data and own search labels — no external engine games or weights — per
//! `docs/originality_policy.md`.
//!
//! Architecture (deliberately simple so a first net is trainable on local
//! compute and verifiable end-to-end):
//!   * Inputs: two perspectives (side-to-move, then the opponent). Each
//!     perspective is a sparse vector with king-bucketed piece-square rows plus
//!     compact castling and king-danger rows. These are input bits only; they
//!     do not add any direct classical centipawn terms.
//!   * `acc[p] = b_in + sum_active W_in[:, idx]`  (per perspective, dim `H`)
//!   * `h = clamp(acc, 0, 127)`  (clipped ReLU, quantized activation range)
//!   * `out = b_out + W_out · concat(h_stm, h_opp)`  (dim `2H` -> scalar)
//!   * `cp = out * 100 / out_div`  (centipawns, side-to-move relative)
//!
//! The accumulator is computed from scratch on each call here. That is correct
//! but not yet "efficiently updatable" inside search; incremental add/subtract
//! on make/unmake is a pure-speed follow-up that does not change outputs (the
//! "EU" in NNUE). It is intentionally deferred until a net actually passes the
//! gauntlet keep-gate, so we never optimize a net we are about to discard.
//!
//! Disabled by default: with no net configured the engine uses the classical
//! `eval::evaluate`, so this module is inert until the operator points
//! `LABZERO_NNUE` (or the `NnueFile` UCI option, wired in `uci.rs`) at a net.

use std::env;
use std::fs;
use std::sync::{LazyLock, RwLock};

use crate::board::{Board, BLACK_OO, BLACK_OOO, WHITE_OO, WHITE_OOO};
use crate::color::Color;
use crate::piece::PieceKind;
use crate::square::{king_attack_bb, piece_index, pop_lsb, Bitboard, Square};

const MAGIC: &[u8; 4] = b"LZN2";
const KING_BUCKETS: usize = 16;
const BASE_FEATURES: usize = 768;
const MAIN_FEATURES: usize = KING_BUCKETS * BASE_FEATURES;
const CASTLING_FEATURES: usize = 4;
const DANGER_FEATURES: usize = 4;
const CASTLING_BASE: usize = MAIN_FEATURES;
const DANGER_BASE: usize = CASTLING_BASE + CASTLING_FEATURES;
const NUM_FEATURES: usize = MAIN_FEATURES + CASTLING_FEATURES + DANGER_FEATURES;

/// A loaded, quantized network. All weights are integers exported by the host
/// trainer; inference is pure integer arithmetic for determinism across CPUs.
#[derive(Clone)]
pub struct Network {
    hidden: usize,
    /// Feature-major input weights, length `NUM_FEATURES * hidden`
    /// (`w_in[idx * hidden + h]`), so an active feature adds one contiguous row.
    w_in: Vec<i16>,
    /// Input biases, length `hidden`.
    b_in: Vec<i32>,
    /// Output weights over `concat(h_stm, h_opp)`, length `2 * hidden`.
    w_out: Vec<i16>,
    /// Output bias (scalar).
    b_out: i32,
    /// Final divisor mapping the integer output to centipawns.
    out_div: i32,
}

fn read_u32(buf: &[u8], off: &mut usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    let bytes = buf.get(*off..end)?;
    *off = end;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn read_i32(buf: &[u8], off: &mut usize) -> Option<i32> {
    read_u32(buf, off).map(|v| v as i32)
}

fn read_i16_vec(buf: &[u8], off: &mut usize, n: usize) -> Option<Vec<i16>> {
    let bytes_len = n.checked_mul(2)?;
    let end = off.checked_add(bytes_len)?;
    let slice = buf.get(*off..end)?;
    *off = end;
    Some(
        slice
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect(),
    )
}

fn read_i32_vec(buf: &[u8], off: &mut usize, n: usize) -> Option<Vec<i32>> {
    let bytes_len = n.checked_mul(4)?;
    let end = off.checked_add(bytes_len)?;
    let slice = buf.get(*off..end)?;
    *off = end;
    Some(
        slice
            .chunks_exact(4)
            .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    )
}

impl Network {
    /// Parse the `LZN2` binary format. Returns an error string on any
    /// truncation or magic/size mismatch so a bad file fails loudly.
    pub fn from_bytes(buf: &[u8]) -> Result<Network, String> {
        let mut off = 0usize;
        let magic = buf.get(0..4).ok_or("nnue: file too short for magic")?;
        if magic != MAGIC {
            let got = std::str::from_utf8(magic).unwrap_or("<non-utf8>");
            let expected = std::str::from_utf8(MAGIC).unwrap_or("<non-utf8>");
            return Err(format!("nnue: bad magic {got}, expected {expected}"));
        }
        off += 4;
        let hidden = read_u32(buf, &mut off).ok_or("nnue: truncated header (hidden)")? as usize;
        let num_features =
            read_u32(buf, &mut off).ok_or("nnue: truncated header (features)")? as usize;
        if num_features != NUM_FEATURES {
            return Err(format!(
                "nnue: feature count {num_features} != expected {NUM_FEATURES}"
            ));
        }
        if hidden == 0 || hidden > 4096 {
            return Err(format!("nnue: implausible hidden size {hidden}"));
        }
        let w_in =
            read_i16_vec(buf, &mut off, num_features * hidden).ok_or("nnue: truncated w_in")?;
        let b_in = read_i32_vec(buf, &mut off, hidden).ok_or("nnue: truncated b_in")?;
        let w_out = read_i16_vec(buf, &mut off, 2 * hidden).ok_or("nnue: truncated w_out")?;
        let b_out = read_i32(buf, &mut off).ok_or("nnue: truncated b_out")?;
        let out_div = read_i32(buf, &mut off).ok_or("nnue: truncated out_div")?;
        if out_div == 0 {
            return Err("nnue: out_div must be non-zero".into());
        }
        Ok(Network {
            hidden,
            w_in,
            b_in,
            w_out,
            b_out,
            out_div,
        })
    }

    pub fn from_file(path: &str) -> Result<Network, String> {
        let bytes = fs::read(path).map_err(|e| format!("nnue: cannot read {path}: {e}"))?;
        Network::from_bytes(&bytes)
    }

    /// Accumulate the active-feature rows for one perspective into `acc`.
    fn accumulate(&self, board: &Board, perspective: Color, acc: &mut [i32]) {
        acc.copy_from_slice(&self.b_in);
        for idx in active_indices(board, perspective) {
            let base = idx * self.hidden;
            let row = &self.w_in[base..base + self.hidden];
            for (a, &w) in acc.iter_mut().zip(row) {
                *a += w as i32;
            }
        }
    }

    /// Static evaluation in centipawns, positive favouring the side to move.
    pub fn evaluate(&self, board: &Board) -> i32 {
        let stm = board.stm;
        let opp = stm.opposite();
        let mut acc_stm = vec![0i32; self.hidden];
        let mut acc_opp = vec![0i32; self.hidden];
        self.accumulate(board, stm, &mut acc_stm);
        self.accumulate(board, opp, &mut acc_opp);

        let mut out: i64 = self.b_out as i64;
        for (&a, &w) in acc_stm.iter().zip(&self.w_out[..self.hidden]) {
            out += a.clamp(0, 127) as i64 * w as i64;
        }
        for (&a, &w) in acc_opp.iter().zip(&self.w_out[self.hidden..]) {
            out += a.clamp(0, 127) as i64 * w as i64;
        }
        (out * 100 / self.out_div as i64) as i32
    }
}

fn rel_square(sq: Square, perspective: Color) -> usize {
    if perspective == Color::White {
        sq.index() as usize
    } else {
        (sq.index() ^ 56) as usize
    }
}

fn perspective_king_bucket(board: &Board, perspective: Color) -> usize {
    let rel = rel_square(board.king_square(perspective), perspective);
    let file_bucket = (rel % 8) / 2;
    let rank_bucket = (rel / 8) / 2;
    rank_bucket * 4 + file_bucket
}

fn piece_feature_index(board: &Board, perspective: Color, sq: Square) -> Option<usize> {
    let piece = board.piece_at(sq)?;
    let bucket = perspective_king_bucket(board, perspective);
    let rel_color = if piece.color == perspective { 0 } else { 1 };
    let rel_sq = rel_square(sq, perspective);
    Some(bucket * BASE_FEATURES + rel_color * 384 + piece.kind.index() * 64 + rel_sq)
}

fn castling_features(board: &Board, perspective: Color, out: &mut Vec<usize>) {
    let (own_ks, own_qs, enemy_ks, enemy_qs) = match perspective {
        Color::White => (WHITE_OO, WHITE_OOO, BLACK_OO, BLACK_OOO),
        Color::Black => (BLACK_OO, BLACK_OOO, WHITE_OO, WHITE_OOO),
    };
    for (offset, flag) in [own_ks, own_qs, enemy_ks, enemy_qs].into_iter().enumerate() {
        if board.castling & flag != 0 {
            out.push(CASTLING_BASE + offset);
        }
    }
}

fn queen_attacks_ring(board: &Board, queen_bb: Bitboard, ring: Bitboard) -> bool {
    if queen_bb & ring != 0 {
        return true;
    }
    let occ = board.occupied();
    let mut queens = queen_bb;
    while let Some(q) = pop_lsb(&mut queens) {
        let attacks = crate::magic::bishop_attacks(q, occ) | crate::magic::rook_attacks(q, occ);
        if attacks & ring != 0 {
            return true;
        }
    }
    false
}

fn danger_features(board: &Board, perspective: Color, out: &mut Vec<usize>) {
    let king = board.king_square(perspective);
    let enemy = perspective.opposite();
    if board.in_check(perspective) {
        out.push(DANGER_BASE);
    }

    let ring = king_attack_bb(king);
    let mut attacked_ring_squares = 0usize;
    let mut ring_scan = ring;
    while let Some(sq) = pop_lsb(&mut ring_scan) {
        if board.is_square_attacked(sq, enemy) {
            attacked_ring_squares += 1;
        }
    }
    if attacked_ring_squares >= 1 {
        out.push(DANGER_BASE + 1);
    }
    if attacked_ring_squares >= 2 {
        out.push(DANGER_BASE + 2);
    }

    let queens = board.pieces[piece_index(enemy, PieceKind::Queen)];
    if queen_attacks_ring(board, queens, ring) {
        out.push(DANGER_BASE + 3);
    }
}

fn active_indices(board: &Board, perspective: Color) -> Vec<usize> {
    let mut out = Vec::with_capacity(40);
    for sq in 0..64u8 {
        if let Some(idx) = piece_feature_index(board, perspective, Square(sq)) {
            out.push(idx);
        }
    }
    castling_features(board, perspective, &mut out);
    danger_features(board, perspective, &mut out);
    debug_assert!(out.iter().all(|&idx| idx < NUM_FEATURES));
    out
}

static NET: LazyLock<RwLock<Option<Network>>> = LazyLock::new(|| {
    let net = match env::var("LABZERO_NNUE") {
        Ok(path) if !path.is_empty() => match Network::from_file(&path) {
            Ok(n) => {
                eprintln!("nnue: loaded network from {path}");
                Some(n)
            }
            Err(e) => {
                eprintln!("{e}; falling back to classical eval");
                None
            }
        },
        _ => None,
    };
    RwLock::new(net)
});

/// Load (or replace) the active network at runtime, e.g. from the `NnueFile`
/// UCI option. Returns an error string on failure, leaving any prior net intact.
pub fn load_from_file(path: &str) -> Result<(), String> {
    let net = Network::from_file(path)?;
    *NET.write().unwrap() = Some(net);
    Ok(())
}

/// Whether an NNUE network is active.
pub fn is_enabled() -> bool {
    NET.read().unwrap().is_some()
}

/// NNUE evaluation if a network is loaded, else `None` (caller uses classical).
pub fn evaluate(board: &Board) -> Option<i32> {
    NET.read().unwrap().as_ref().map(|n| n.evaluate(board))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fen::STARTPOS_FEN;

    /// Build a minimal valid LZN2 buffer with the given weights for testing.
    fn pack(
        hidden: usize,
        w_in: &[i16],
        b_in: &[i32],
        w_out: &[i16],
        b_out: i32,
        out_div: i32,
    ) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(MAGIC);
        v.extend_from_slice(&(hidden as u32).to_le_bytes());
        v.extend_from_slice(&(NUM_FEATURES as u32).to_le_bytes());
        for &w in w_in {
            v.extend_from_slice(&w.to_le_bytes());
        }
        for &b in b_in {
            v.extend_from_slice(&b.to_le_bytes());
        }
        for &w in w_out {
            v.extend_from_slice(&w.to_le_bytes());
        }
        v.extend_from_slice(&b_out.to_le_bytes());
        v.extend_from_slice(&out_div.to_le_bytes());
        v
    }

    #[test]
    fn rejects_bad_magic() {
        let mut buf = pack(1, &[0; NUM_FEATURES], &[0], &[0, 0], 0, 1);
        buf[0] = b'X';
        assert!(Network::from_bytes(&buf).is_err());
    }

    #[test]
    fn format_is_lzn2_with_expected_feature_count() {
        assert_eq!(MAGIC, b"LZN2");
        assert_eq!(NUM_FEATURES, 12_296);
        assert_eq!(MAIN_FEATURES, 12_288);
    }

    #[test]
    fn rejects_lzn1_magic() {
        let mut buf = pack(1, &[0; NUM_FEATURES], &[0], &[0, 0], 0, 1);
        buf[0..4].copy_from_slice(b"LZN1");
        let err = match Network::from_bytes(&buf) {
            Ok(_) => panic!("LZN1 buffer should be rejected"),
            Err(err) => err,
        };
        assert!(err.contains("expected"));
        assert!(err.contains("LZN2"));
    }

    #[test]
    fn rejects_truncation() {
        let buf = pack(2, &vec![0; NUM_FEATURES * 2], &[0, 0], &[0, 0, 0, 0], 0, 1);
        assert!(Network::from_bytes(&buf[..buf.len() - 3]).is_err());
    }

    #[test]
    fn zero_net_is_zero_plus_bias() {
        // hidden=1, all weights zero, b_out=500, out_div=100 -> 500*100/100 = 500.
        let buf = pack(1, &[0; NUM_FEATURES], &[0], &[0, 0], 500, 100);
        let net = Network::from_bytes(&buf).unwrap();
        let board = Board::from_fen(STARTPOS_FEN).unwrap();
        assert_eq!(net.evaluate(&board), 500);
    }

    #[test]
    fn known_feature_contributes_expected_value() {
        // hidden=1. Set the input weight for the stm-perspective feature of a
        // white pawn on a2 to 10, all biases zero, w_out[0]=2 (stm half),
        // out_div=1. On the startpos with white to move, white pawn a2:
        //   white king e1 -> bucket=2
        //   rel_color=0 (own), type=pawn=0, rel_sq=a2=8 -> idx=1544.
        // acc_stm[0] gets +10 from that pawn (and 0 from all else since only
        // idx 1544 is non-zero). clamp(10,0,127)=10. opp half weight is 0.
        //   out = 0 + 10*2 = 20 ; cp = 20*100/1 ... out_div=100 -> 20.
        let mut w_in = vec![0i16; NUM_FEATURES];
        let idx = 2 * BASE_FEATURES + 8;
        w_in[idx] = 10; // hidden=1 so position idx*1+0
        let buf = pack(1, &w_in, &[0], &[2, 0], 0, 100);
        let net = Network::from_bytes(&buf).unwrap();
        let board = Board::from_fen(STARTPOS_FEN).unwrap();
        // Only the a2 pawn lands on idx for the white (stm) perspective.
        assert_eq!(net.evaluate(&board), 20);
    }

    #[test]
    fn active_indices_stay_in_bounds() {
        let board = Board::from_fen(STARTPOS_FEN).unwrap();
        for perspective in [Color::White, Color::Black] {
            let indices = active_indices(&board, perspective);
            assert!(!indices.is_empty());
            assert!(indices.iter().all(|&idx| idx < NUM_FEATURES));
        }
    }

    #[test]
    fn king_bucket_changes_when_only_king_square_changes() {
        let e1 = Board::from_fen("4k3/8/8/8/8/8/P7/4K3 w - - 0 1").unwrap();
        let g1 = Board::from_fen("4k3/8/8/8/8/8/P7/6K1 w - - 0 1").unwrap();
        let pawn = Square::new(0, 1);
        let idx_e1 = piece_feature_index(&e1, Color::White, pawn).unwrap();
        let idx_g1 = piece_feature_index(&g1, Color::White, pawn).unwrap();
        assert_ne!(idx_e1, idx_g1);
        assert_eq!(idx_e1, 2 * BASE_FEATURES + 8);
        assert_eq!(idx_g1, 3 * BASE_FEATURES + 8);
    }

    #[test]
    fn black_perspective_uses_vertical_normalization() {
        let board = Board::from_fen("4k3/8/8/8/8/8/p7/4K3 b - - 0 1").unwrap();
        let pawn = Square::new(0, 1);
        let idx = piece_feature_index(&board, Color::Black, pawn).unwrap();
        assert_eq!(idx, 2 * BASE_FEATURES + 48);
    }

    #[test]
    fn castling_features_are_perspective_relative() {
        let board = Board::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w Kq - 0 1").unwrap();
        let white = active_indices(&board, Color::White);
        assert!(white.contains(&(CASTLING_BASE)));
        assert!(!white.contains(&(CASTLING_BASE + 1)));
        assert!(!white.contains(&(CASTLING_BASE + 2)));
        assert!(white.contains(&(CASTLING_BASE + 3)));

        let black = active_indices(&board, Color::Black);
        assert!(!black.contains(&(CASTLING_BASE)));
        assert!(black.contains(&(CASTLING_BASE + 1)));
        assert!(black.contains(&(CASTLING_BASE + 2)));
        assert!(!black.contains(&(CASTLING_BASE + 3)));
    }

    #[test]
    fn check_and_king_danger_features_activate() {
        let board = Board::from_fen("4k3/8/8/8/8/8/4q3/4K3 w - - 0 1").unwrap();
        let white = active_indices(&board, Color::White);
        assert!(white.contains(&DANGER_BASE));
        assert!(white.contains(&(DANGER_BASE + 1)));
        assert!(white.contains(&(DANGER_BASE + 2)));
        assert!(white.contains(&(DANGER_BASE + 3)));
    }
}
