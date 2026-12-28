//! Evaluation network (format LZC2), trained by `scripts/nnue-train.py`.
//!
//! Inputs are the 768 piece-square facts seen from each side, mirrored
//! left-right so that side's own king stands on files a-d, with separate weights
//! for each zone that king can be in. Both views go
//! through one shared layer; the two hidden vectors (side to move first) pass a
//! squared clipped ReLU into one linear output chosen by the piece count.
//!
//! Moving a piece changes only a few inputs, so the hidden sums
//! ("accumulators") are carried along the search line and updated on demand.

use std::sync::{LazyLock, RwLock};

use crate::board::Board;
use crate::color::Color;
use crate::make_unmake::{castle_rook_squares, Undo};
use crate::mov::MoveKind;
use crate::piece::{Piece, PieceKind};
use crate::square::{pop_lsb, Square};

pub const HIDDEN: usize = 256;
const BUCKETS: usize = 8;
/// King zones: b1-corner, centre of the back rank, second rank, further up.
const ZONES: usize = 4;
const INPUTS: usize = 768 * ZONES;
const QA: i32 = 255;
const QB: i32 = 64;
const SCALE: i32 = 400;

#[repr(C, align(64))]
#[derive(Clone)]
struct Row([i16; HIDDEN]);

pub struct Network {
    input: Vec<Row>,
    bias: Row,
    output: Vec<[Row; 2]>,
    output_bias: [i32; BUCKETS],
}

impl Network {
    pub fn from_bytes(buf: &[u8]) -> Result<Self, String> {
        let header = buf.get(..16).ok_or("nnue: file too short")?;
        let word = |i: usize| u32::from_le_bytes(header[i..i + 4].try_into().unwrap()) as usize;
        if &header[..4] != b"LZC2" || word(4) != HIDDEN || word(8) != BUCKETS {
            return Err("nnue: not an LZC2 network of the expected size".into());
        }
        let zones = word(12);
        let body = &buf[16..];
        if zones != 1 && zones != ZONES {
            return Err("nnue: unsupported number of king zones".into());
        }
        let inputs = 768 * zones;
        let rows = inputs + 1 + 2 * BUCKETS;
        if body.len() != rows * HIDDEN * 2 + BUCKETS * 4 {
            return Err("nnue: wrong file length".into());
        }
        let row = |i: usize| {
            let mut r = Row([0; HIDDEN]);
            let at = i * HIDDEN * 2;
            for (v, c) in r.0.iter_mut().zip(body[at..].chunks_exact(2)) {
                *v = i16::from_le_bytes([c[0], c[1]]);
            }
            r
        };
        let mut output_bias = [0; BUCKETS];
        for (v, c) in output_bias
            .iter_mut()
            .zip(body[rows * HIDDEN * 2..].chunks_exact(4))
        {
            *v = i32::from_le_bytes(c.try_into().unwrap());
        }
        Ok(Self {
            // A network without zones uses the same weights in all of them.
            input: (0..INPUTS).map(|i| row(i % inputs)).collect(),
            bias: row(inputs),
            output: (0..BUCKETS)
                .map(|b| [row(inputs + 1 + 2 * b), row(inputs + 2 + 2 * b)])
                .collect(),
            output_bias,
        })
    }

    fn output(&self, own: &Row, opp: &Row, pieces: u32) -> i32 {
        let b = ((pieces as usize).saturating_sub(2) / 4).min(BUCKETS - 1);
        let sum = screlu_dot(own, &self.output[b][0]) + screlu_dot(opp, &self.output[b][1]);
        // sum is scaled by QA * QA * QB, the bias by QA * QB.
        ((sum / QA as i64 + self.output_bias[b] as i64) * SCALE as i64 / (QA * QB) as i64) as i32
    }
}

/// Sum of clamp(x, 0, QA)^2 * w. `clamp * w` fits i16 because |w| <= 127.
/// Written out for AVX2 because the compiler only finds a half-width version.
#[cfg(target_feature = "avx2")]
#[inline]
fn screlu_dot(x: &Row, w: &Row) -> i64 {
    use std::arch::x86_64::*;
    // SAFETY: AVX2 is enabled for this build, `Row` is 64-byte aligned and its
    // length is a multiple of 16.
    unsafe {
        let (zero, top) = (_mm256_setzero_si256(), _mm256_set1_epi16(QA as i16));
        let mut sum = _mm256_setzero_si256();
        for i in (0..HIDDEN).step_by(16) {
            let a = _mm256_load_si256(x.0.as_ptr().add(i).cast());
            let b = _mm256_load_si256(w.0.as_ptr().add(i).cast());
            let v = _mm256_min_epi16(_mm256_max_epi16(a, zero), top);
            sum = _mm256_add_epi32(sum, _mm256_madd_epi16(_mm256_mullo_epi16(v, b), v));
        }
        let half = _mm_add_epi32(
            _mm256_castsi256_si128(sum),
            _mm256_extracti128_si256::<1>(sum),
        );
        let quarter = _mm_add_epi32(half, _mm_shuffle_epi32::<0b0100_1110>(half));
        let one = _mm_add_epi32(quarter, _mm_shuffle_epi32::<0b0000_0001>(quarter));
        _mm_cvtsi128_si32(one) as i64
    }
}

/// Sum of clamp(x, 0, QA)^2 * w. `clamp * w` fits i16 because |w| <= 127.
#[cfg(not(target_feature = "avx2"))]
#[inline]
fn screlu_dot(x: &Row, w: &Row) -> i64 {
    let mut sum = 0i32;
    for (&x, &w) in x.0.iter().zip(&w.0) {
        let v = x.clamp(0, QA as i16);
        sum = sum.wrapping_add(v.wrapping_mul(w) as i32 * v as i32);
    }
    sum as i64
}

static NET: LazyLock<RwLock<Option<&'static Network>>> = LazyLock::new(|| {
    let embedded: &[u8] = include_bytes!("../nets/default.lzc");
    let net = Network::from_bytes(embedded).ok();
    RwLock::new(net.map(|n| &*Box::leak(Box::new(n))))
});

/// The active network, if any. Loaded networks live until the process exits.
pub fn active() -> Option<&'static Network> {
    *NET.read().unwrap()
}

/// Replace the active network; `none` switches to the hand-written evaluation.
pub fn load_from_file(path: &str) -> Result<(), String> {
    let net = if path == "none" {
        None
    } else {
        let bytes = std::fs::read(path).map_err(|e| format!("nnue: cannot read {path}: {e}"))?;
        Some(&*Box::leak(Box::new(Network::from_bytes(&bytes)?)))
    };
    *NET.write().unwrap() = net;
    Ok(())
}

/// Which weights a side's view uses, decided by where its king stands.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct KingView {
    mirror: bool,
    zone: u8,
}

impl KingView {
    #[inline]
    fn of(king: Square, view: Color) -> Self {
        let (file, rank) = (king.file(), king.rank());
        let rank = if view == Color::Black { 7 - rank } else { rank };
        Self {
            mirror: file >= 4,
            zone: match rank {
                0 if file.min(7 - file) < 2 => 0,
                0 => 1,
                1 => 2,
                _ => 3,
            },
        }
    }
}

#[inline(always)]
fn feature(piece: Piece, sq: Square, view: Color, king: KingView) -> usize {
    let mut s = sq.0 as usize;
    if view == Color::Black {
        s ^= 56;
    }
    if king.mirror {
        s ^= 7;
    }
    king.zone as usize * 768 + usize::from(piece.color != view) * 384 + piece.kind.index() * 64 + s
}

fn king_view(board: &Board, view: Color) -> KingView {
    KingView::of(board.king_square(view), view)
}

/// Pieces that appeared and vanished with one move.
#[derive(Clone, Copy, Default)]
struct Delta {
    add: [Option<(Piece, Square)>; 2],
    sub: [Option<(Piece, Square)>; 2],
}

#[derive(Clone)]
struct Frame {
    acc: [Row; 2],
    ready: [bool; 2],
    king: [KingView; 2],
    delta: Delta,
}

/// Accumulators for every position on the current search line.
pub struct AccStack {
    frames: Vec<Frame>,
    top: usize,
}

impl AccStack {
    pub fn new(depth: usize) -> Self {
        let empty = Frame {
            acc: [Row([0; HIDDEN]), Row([0; HIDDEN])],
            ready: [false; 2],
            king: [KingView::default(); 2],
            delta: Delta::default(),
        };
        Self {
            frames: vec![empty; depth + 2],
            top: 0,
        }
    }

    pub fn reset(&mut self, board: &Board) {
        self.top = 0;
        self.frames[0].ready = [false; 2];
        self.frames[0].king = [
            king_view(board, Color::White),
            king_view(board, Color::Black),
        ];
    }

    /// Record the move that was just made on `board`.
    #[inline]
    pub fn push(&mut self, board: &Board, undo: &Undo) {
        let mv = undo.mv;
        let placed = board.piece_at(mv.to).expect("moved piece");
        let moved = match mv.promotion {
            Some(_) => Piece::new(placed.color, PieceKind::Pawn),
            None => placed,
        };
        let mut delta = Delta {
            add: [Some((placed, mv.to)), None],
            sub: [Some((moved, mv.from)), undo.captured],
        };
        if mv.kind == MoveKind::Castle {
            let (from, to) = castle_rook_squares(mv);
            let rook = Piece::new(placed.color, PieceKind::Rook);
            delta.add[1] = Some((rook, to));
            delta.sub[1] = Some((rook, from));
        }
        let mut king = self.frames[self.top].king;
        if placed.kind == PieceKind::King {
            king[placed.color.index()] = KingView::of(mv.to, placed.color);
        }
        self.top += 1;
        let f = &mut self.frames[self.top];
        f.ready = [false; 2];
        f.king = king;
        f.delta = delta;
    }

    /// A null move changes no input; only the side to move flips.
    #[inline]
    pub fn push_null(&mut self) {
        let (before, after) = self.frames.split_at_mut(self.top + 1);
        let src = &before[self.top];
        let dst = &mut after[0];
        dst.king = src.king;
        dst.ready = src.ready;
        dst.delta = Delta::default();
        for v in 0..2 {
            if src.ready[v] {
                dst.acc[v].0 = src.acc[v].0;
            }
        }
        self.top += 1;
    }

    #[inline]
    pub fn pop(&mut self) {
        self.top -= 1;
    }

    pub fn evaluate(&mut self, net: &Network, board: &Board) -> i32 {
        self.prepare(net, board, Color::White);
        self.prepare(net, board, Color::Black);
        let acc = &self.frames[self.top].acc;
        let us = board.stm.index();
        net.output(&acc[us], &acc[us ^ 1], board.occupied().count_ones())
    }

    fn prepare(&mut self, net: &Network, board: &Board, view: Color) {
        let v = view.index();
        let king = self.frames[self.top].king[v];
        // Find the closest usable ancestor.
        let mut at = self.top;
        while !self.frames[at].ready[v] {
            if at == 0 || self.frames[at - 1].king[v] != king || self.top - at > 12 {
                return self.refresh(net, board, view);
            }
            at -= 1;
        }
        while at < self.top {
            at += 1;
            let (before, after) = self.frames.split_at_mut(at);
            let (src, dst) = (&before[at - 1].acc[v], &mut after[0]);
            let row = |p: Option<(Piece, Square)>| {
                p.map(|(piece, sq)| &net.input[feature(piece, sq, view, king)])
            };
            let d = dst.delta;
            let out = &mut dst.acc[v];
            let (Some(a), Some(s)) = (row(d.add[0]), row(d.sub[0])) else {
                out.0 = src.0; // null move
                dst.ready[v] = true;
                continue;
            };
            match (row(d.add[1]), row(d.sub[1])) {
                (None, None) => {
                    for i in 0..HIDDEN {
                        out.0[i] = src.0[i].wrapping_add(a.0[i]).wrapping_sub(s.0[i]);
                    }
                }
                (None, Some(s2)) => {
                    for i in 0..HIDDEN {
                        out.0[i] = src.0[i]
                            .wrapping_add(a.0[i])
                            .wrapping_sub(s.0[i])
                            .wrapping_sub(s2.0[i]);
                    }
                }
                (a2, s2) => {
                    let (a2, s2) = (a2.unwrap(), s2.unwrap());
                    for i in 0..HIDDEN {
                        out.0[i] = src.0[i]
                            .wrapping_add(a.0[i])
                            .wrapping_sub(s.0[i])
                            .wrapping_add(a2.0[i])
                            .wrapping_sub(s2.0[i]);
                    }
                }
            }
            dst.ready[v] = true;
        }
    }

    fn refresh(&mut self, net: &Network, board: &Board, view: Color) {
        let v = view.index();
        let f = &mut self.frames[self.top];
        let acc = &mut f.acc[v];
        acc.0 = net.bias.0;
        let mut occ = board.occupied();
        while let Some(sq) = pop_lsb(&mut occ) {
            let piece = board.piece_at(sq).expect("occupied");
            let row = &net.input[feature(piece, sq, view, f.king[v])];
            for (a, w) in acc.0.iter_mut().zip(&row.0) {
                *a = a.wrapping_add(*w);
            }
        }
        f.ready[v] = true;
    }
}

/// Evaluate one position from scratch.
pub fn evaluate(board: &Board) -> Option<i32> {
    let net = active()?;
    let mut stack = AccStack::new(0);
    stack.reset(board);
    Some(stack.evaluate(net, board))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movegen::generate_legal_moves;

    #[test]
    fn incremental_updates_match_full_evaluation() {
        let Some(net) = active() else { return };
        let mut seed = 7u64;
        for fen in [
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "8/1P3k2/8/2pP4/8/5K2/1p6/8 w - c6 0 1",
            crate::fen::STARTPOS_FEN,
        ] {
            let mut board = Board::from_fen(fen).unwrap();
            let mut stack = AccStack::new(128);
            stack.reset(&board);
            for ply in 0..100 {
                let moves = generate_legal_moves(&board);
                if moves.is_empty() {
                    break;
                }
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695);
                let mv = moves[(seed >> 33) as usize % moves.len()];
                let undo = board.make_move(mv);
                stack.push(&board, &undo);
                // Skip some evaluations so that several deltas queue up.
                if ply % 3 != 1 {
                    assert_eq!(
                        Some(stack.evaluate(net, &board)),
                        evaluate(&board),
                        "{fen} {ply}"
                    );
                }
            }
        }
    }

    #[test]
    fn rejects_malformed_files() {
        assert!(Network::from_bytes(b"LZN2").is_err());
        assert!(Network::from_bytes(&[0; 4096]).is_err());
    }
}
