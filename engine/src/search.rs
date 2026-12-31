//! Iterative-deepening principal variation search.
//!
//! The techniques are standard ones from the chess-programming literature; the
//! code and constants here are labzero's own and tuned by its own matches.

use std::mem::MaybeUninit;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

use crate::board::Board;
use crate::mov::{Move, MoveKind};
use crate::movegen::{generate, generate_legal_moves, is_legal, GenKind, MoveList};
use crate::nnue::{AccStack, Network};
use crate::piece::PieceKind;
use crate::see::{see_ge, SEE_VALUES};
use crate::square::piece_index;
use crate::time::{Budget, Signals, TimeControl};
use crate::tt::{TranspositionTable, TtFlag};
use crate::tune::*;

pub const MATE_SCORE: i32 = 30_000;
/// Scores beyond this are forced mates.
pub const MATE_BOUND: i32 = MATE_SCORE - 1_000;
pub const MAX_DEPTH: u32 = 100;
pub const MAX_PLY: usize = 128;
const INF: i32 = 32_000;
const NO_EVAL: i32 = -31_999;
const HIST_MAX: i32 = 16_384;
const CORR_SIZE: usize = 16_384;
const CORR_MAX: i32 = 1_024;
/// Index used for "no previous move" in the continuation tables.
const NO_PIECE_TO: usize = 768;

type PieceTo = [i16; NO_PIECE_TO];

/// UCI score fragment: `score cp N` or `score mate N` (in moves).
pub fn format_uci_score(score: i32) -> String {
    if score >= MATE_BOUND {
        format!("score mate {}", (MATE_SCORE - score + 1) / 2)
    } else if score <= -MATE_BOUND {
        format!("score mate -{}", (MATE_SCORE + score + 1) / 2)
    } else {
        format!("score cp {score}")
    }
}

#[derive(Clone, Debug)]
pub struct SearchInfo {
    pub depth: u32,
    pub seldepth: u32,
    pub score: i32,
    /// The iteration was cut short, so the score can only be this or better.
    pub lower_bound: bool,
    pub nodes: u64,
    pub time_ms: u64,
    pub hashfull: u32,
    pub pv: Vec<Move>,
}

#[derive(Clone, Debug, Default)]
pub struct SearchResult {
    pub best_move: Option<Move>,
    pub ponder: Option<Move>,
    pub score: i32,
    pub nodes: u64,
    pub depth: u32,
}

pub struct SearchLimits {
    pub depth: u32,
    pub nodes: Option<u64>,
    pub budget: Option<Budget>,
    /// The game is drawn when this many plies have been played (0 = never).
    pub ply_cap: u32,
    /// Look only at these moves in the first position; empty for all.
    pub only: Vec<Move>,
    /// Works for another thread, which decides when to stop and reports the nodes.
    pub helper: bool,
}

impl SearchLimits {
    pub fn new(tc: &TimeControl, board: &Board, ply_cap: u32) -> Self {
        let moves_left =
            (ply_cap > 0).then(|| ply_cap.saturating_sub(board.game_ply()).div_ceil(2));
        let unlimited = tc.infinite || tc.depth.is_some() || tc.nodes.is_some();
        Self {
            depth: tc.depth.unwrap_or(MAX_DEPTH).clamp(1, MAX_DEPTH),
            nodes: tc.nodes,
            budget: if unlimited && tc.movetime_ms.is_none() {
                None
            } else {
                Budget::new(tc, board.stm.index() == 0, moves_left)
            },
            ply_cap,
            only: tc.searchmoves.clone(),
            helper: false,
        }
    }

    pub fn fixed(depth: u32) -> Self {
        Self {
            depth,
            nodes: None,
            budget: None,
            ply_cap: 0,
            only: Vec::new(),
            helper: false,
        }
    }

    pub fn fixed_nodes(nodes: u64) -> Self {
        Self {
            nodes: Some(nodes),
            ..Self::fixed(MAX_DEPTH)
        }
    }
}

/// Log-log reduction table, in 1/1024 plies.
struct Reductions {
    made_for: (i32, i32),
    table: Box<[[i32; 64]; 64]>,
}

impl Reductions {
    /// Rebuild when the parameters have changed.
    fn refresh(&mut self) {
        let wanted = (LmrBase.get(), LmrDiv.get());
        if self.made_for == wanted {
            return;
        }
        self.made_for = wanted;
        let (base, div) = (wanted.0 as f64 / 100.0, wanted.1 as f64 / 100.0);
        for (d, row) in self.table.iter_mut().enumerate().skip(1) {
            for (m, cell) in row.iter_mut().enumerate().skip(1) {
                let r = base + (d as f64).ln() * (m as f64).ln() / div;
                *cell = (r * 1024.0) as i32;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Ply {
    eval: i32,
    piece_to: usize,
    excluded: Option<Move>,
    killers: [Option<Move>; 2],
    in_check: bool,
    null: bool,
    /// Squares the opponent attacks.
    threats: u64,
}

impl Ply {
    const EMPTY: Self = Self {
        eval: NO_EVAL,
        piece_to: NO_PIECE_TO,
        excluded: None,
        killers: [None; 2],
        in_check: false,
        null: false,
        threats: 0,
    };
}

/// Two slots of padding let any node look two plies back without checks.
const PAD: usize = 4;

/// A position inside a search, with what the search found there.
pub struct Visited {
    pub board: Board,
    pub score: i32,
    pub nodes: u64,
}

pub struct Searcher {
    /// For training data: when not 0, `visited` collects the quiet positions that
    /// took at least this many nodes.
    pub visit_from: u64,
    pub visited: Vec<Visited>,
    pub tt: Arc<TranspositionTable>,
    pub signals: Arc<Signals>,
    /// Searchers for the other threads, kept so that they remember what they
    /// learned from one move to the next.
    pub helpers: Vec<Searcher>,
    /// Colour, then from and to squares, each split by "attacked by the enemy".
    quiet_hist: Box<[[[i16; 128]; 128]; 2]>,
    noisy_hist: Box<[[i16; 6]; NO_PIECE_TO]>,
    cont_hist: Box<[PieceTo; NO_PIECE_TO + 1]>,
    corr_pawn: Box<[[i16; CORR_SIZE]; 2]>,
    corr_side: Box<[[[i16; CORR_SIZE]; 2]; 2]>,
    corr_cont: Box<[i16; NO_PIECE_TO + 1]>,
    stack: Box<[Ply; MAX_PLY + 2 * PAD]>,
    pv: Vec<Vec<Move>>,
    acc: AccStack,
    lmr: Reductions,
    net: Option<&'static Network>,
    limits: SearchLimits,
    target_ms: u64,
    nodes: u64,
    /// How many of them the other threads know about.
    reported: u64,
    seldepth: usize,
    stopped: bool,
    root_depth: i32,
    root_best: Option<Move>,
    root_score: i32,
    root_ply: u32,
    best_move_nodes: u64,
    root_moves: Vec<Move>,
}

fn boxed<T: Copy, const N: usize>(value: T) -> Box<[T; N]> {
    match vec![value; N].into_boxed_slice().try_into() {
        Ok(b) => b,
        Err(_) => unreachable!("length is N"),
    }
}

#[inline(always)]
fn gravity(entry: &mut i16, bonus: i32, max: i32) {
    let e = *entry as i32;
    *entry = (e + bonus - e * bonus.abs() / max) as i16;
}

fn is_noisy(mv: Move) -> bool {
    matches!(
        mv.kind,
        MoveKind::Capture | MoveKind::EnPassant | MoveKind::Promotion
    )
}

impl Searcher {
    pub fn new(tt: Arc<TranspositionTable>, signals: Arc<Signals>) -> Self {
        Self {
            visit_from: 0,
            visited: Vec::new(),
            tt,
            signals,
            helpers: Vec::new(),
            quiet_hist: boxed([[0; 128]; 128]),
            noisy_hist: boxed([0; 6]),
            cont_hist: boxed([0; NO_PIECE_TO]),
            corr_pawn: boxed([0; CORR_SIZE]),
            corr_side: boxed([[0; CORR_SIZE]; 2]),
            corr_cont: boxed(0),
            stack: boxed(Ply::EMPTY),
            pv: vec![Vec::new(); MAX_PLY + 2],
            acc: AccStack::new(MAX_PLY + 2),
            lmr: Reductions {
                made_for: (-1, -1),
                table: boxed([0; 64]),
            },
            net: None,
            limits: SearchLimits::fixed(1),
            target_ms: 0,
            nodes: 0,
            reported: 0,
            seldepth: 0,
            stopped: false,
            root_depth: 0,
            root_best: None,
            root_score: 0,
            root_ply: 0,
            best_move_nodes: 0,
            root_moves: Vec::new(),
        }
    }

    pub fn standalone(hash_mb: usize) -> Self {
        Self::new(
            Arc::new(TranspositionTable::new(hash_mb)),
            Arc::new(Signals::default()),
        )
    }

    /// Forget everything learned from earlier positions.
    pub fn clear(&mut self) {
        self.tt.clear();
        self.helpers.clear();
        self.clear_history();
    }

    pub fn clear_history(&mut self) {
        self.quiet_hist.fill([[0; 128]; 128]);
        self.noisy_hist.fill([0; 6]);
        self.cont_hist.fill([0; NO_PIECE_TO]);
        self.corr_pawn.fill([0; CORR_SIZE]);
        self.corr_side.fill([[0; CORR_SIZE]; 2]);
        self.corr_cont.fill(0);
    }

    /// Search `board`. `on_info` runs after every finished iteration, and at the end
    /// if an unfinished one has changed the move.
    pub fn think(
        &mut self,
        board: &Board,
        limits: SearchLimits,
        mut on_info: Option<&mut dyn FnMut(&SearchInfo)>,
    ) -> SearchResult {
        let mut board = board.clone();
        self.root_moves = generate_legal_moves(&board);
        if self.root_moves.is_empty() {
            return SearchResult::default();
        }
        let wanted = |m: &Move| {
            let same = |w: &Move| (w.from, w.to, w.promotion) == (m.from, m.to, m.promotion);
            limits.only.iter().any(same)
        };
        if self.root_moves.iter().any(wanted) {
            self.root_moves.retain(wanted);
        }
        self.net = crate::nnue::active();
        self.lmr.refresh();
        self.acc.reset(&board);
        self.stack.fill(Ply::EMPTY);
        self.nodes = 0;
        self.reported = 0;
        self.stopped = false;
        self.root_best = Some(self.root_moves[0]);
        self.root_ply = board.game_ply();
        self.target_ms = limits.budget.map_or(u64::MAX, |b| b.hard);
        self.limits = limits;

        let mut result = SearchResult {
            best_move: self.root_best,
            ..Default::default()
        };
        let mut score = 0;
        let mut average = 0;
        let mut settled = 0u64;
        let only_move = self.root_moves.len() == 1;

        for depth in 1..=self.limits.depth as i32 {
            self.root_depth = depth;
            self.seldepth = 0;
            self.best_move_nodes = 0;
            let nodes_before = self.nodes;
            let previous = result.best_move;
            score = self.aspiration(&mut board, depth, score);
            if self.stopped {
                break;
            }
            let pv = self.pv[0].clone();
            result.best_move = pv.first().copied().or(self.root_best);
            result.ponder = pv.get(1).copied();
            result.score = score;
            result.depth = depth as u32;
            if let Some(cb) = on_info.as_deref_mut() {
                cb(&self.info(score, false, pv));
            }
            // A mate this close to the search depth will not get shorter.
            if score.abs() >= MATE_BOUND && depth > 2 * (MATE_SCORE - score.abs()) + 8 {
                break;
            }
            if let Some(b) = self.limits.budget {
                settled = if result.best_move == previous {
                    settled + 1
                } else {
                    0
                };
                let effort = self.best_move_nodes * 100 / (self.nodes - nodes_before).max(1);
                let drop = (average - score).clamp(0, 60) as u64;
                let percent = if only_move {
                    0
                } else {
                    (170 - 14 * settled.min(8)) * (190 - effort.min(100)) / 100 * (100 + 2 * drop)
                        / 100
                };
                self.target_ms = b.target(percent);
                average = if depth == 1 {
                    score
                } else {
                    (average + score) / 2
                };
                if self.time_is_up() {
                    break;
                }
            }
        }
        if self.stopped && self.root_best.is_some() && result.best_move != self.root_best {
            // The unfinished iteration already found a better move.
            result.best_move = self.root_best;
            result.ponder = None;
            if let Some(cb) = on_info {
                let mut pv = self.pv[0].clone();
                if pv.is_empty() {
                    // A new search with a wider window has cleared the line.
                    pv.extend(self.root_best);
                }
                cb(&self.info(self.root_score, true, pv));
            }
        }
        if result.ponder.is_none() {
            // Guess the reply from the hash table.
            let mut next = board.clone();
            next.make_move(result.best_move.expect("a legal move"));
            result.ponder = self
                .tt
                .probe(next.hash, 1)
                .and_then(|h| h.best_move)
                .filter(|&m| is_legal(&next, m));
        }
        result.nodes = self.nodes;
        result
    }

    fn info(&self, score: i32, lower_bound: bool, pv: Vec<Move>) -> SearchInfo {
        SearchInfo {
            depth: self.root_depth as u32,
            seldepth: self.seldepth as u32,
            score,
            lower_bound,
            nodes: self.nodes + self.signals.helper_nodes.load(Relaxed),
            time_ms: self.signals.elapsed_ms(),
            hashfull: self.tt.hashfull(),
            pv,
        }
    }

    fn time_is_up(&self) -> bool {
        self.limits.budget.is_some()
            && !self.signals.pondering.load(Relaxed)
            && self.signals.elapsed_ms() >= self.target_ms
    }

    #[inline(always)]
    fn should_stop(&mut self) -> bool {
        if self.stopped {
            return true;
        }
        if self.nodes & 1023 == 0 && self.root_depth > 1 {
            self.stopped = self.signals.stop.load(Relaxed) || self.time_is_up();
            if self.limits.helper {
                self.stopped |= self.signals.done.load(Relaxed);
                let new = self.nodes - self.reported;
                self.signals.helper_nodes.fetch_add(new, Relaxed);
                self.reported = self.nodes;
            }
        }
        if self.limits.nodes.is_some_and(|n| self.nodes >= n) && self.root_depth > 1 {
            self.stopped = true;
        }
        self.stopped
    }

    fn aspiration(&mut self, board: &mut Board, depth: i32, previous: i32) -> i32 {
        let mut delta = AspDelta.get();
        let (mut alpha, mut beta) = (-INF, INF);
        if depth >= 4 && previous.abs() < MATE_BOUND {
            alpha = previous - delta;
            beta = previous + delta;
        }
        let mut reduce = 0;
        loop {
            let score = self.negamax::<true>(board, (depth - reduce).max(1), 0, alpha, beta, false);
            if self.stopped {
                return score;
            }
            if score <= alpha {
                beta = (alpha + beta) / 2;
                alpha = (score - delta).max(-INF);
                reduce = 0;
                // Trouble: allow more time to find something better.
                if let Some(b) = self.limits.budget {
                    self.target_ms = self.target_ms.max(b.target(200));
                }
            } else if score >= beta {
                beta = (score + delta).min(INF);
                reduce = (reduce + 1).min(3);
            } else {
                return score;
            }
            delta += delta / 2;
            if delta > 600 {
                (alpha, beta) = (-INF, INF);
            }
        }
    }

    #[inline]
    fn raw_eval(&mut self, board: &Board) -> i32 {
        let raw = match self.net {
            Some(net) => self.acc.evaluate(net, board),
            None => crate::eval::evaluate(board),
        };
        crate::eval::opposite_bishops(board, raw) + crate::eval::endgame_drive(board)
    }

    /// Learned adjustment of the static evaluation, plus fading towards a draw
    /// as the fifty-move counter runs.
    #[inline]
    fn corrected(&self, board: &Board, raw: i32, ply: usize) -> i32 {
        let us = board.stm.index();
        let pawn = self.corr_pawn[us][board.pawn_hash as usize % CORR_SIZE] as i32;
        let cont = self.corr_cont[self.stack[ply + PAD - 1].piece_to] as i32;
        let fade = raw * (220 - board.halfmove.min(100) as i32) / 220;
        let side: i32 = (0..2)
            .map(|c| self.corr_side[us][c][board.side_hash[c] as usize % CORR_SIZE] as i32)
            .sum();
        (fade + (pawn * CorrPawn.get() + cont * CorrCont.get() + side * CorrSide.get()) / 1024)
            .clamp(-MATE_BOUND + 1, MATE_BOUND - 1)
    }

    fn learn_correction(&mut self, board: &Board, ply: usize, depth: i32, diff: i32) {
        let bonus = (diff * depth / 8).clamp(-CORR_MAX / 4, CORR_MAX / 4);
        let us = board.stm.index();
        let e = &mut self.corr_pawn[us][board.pawn_hash as usize % CORR_SIZE];
        gravity(e, bonus, CORR_MAX);
        for c in 0..2 {
            let e = &mut self.corr_side[us][c][board.side_hash[c] as usize % CORR_SIZE];
            gravity(e, bonus, CORR_MAX);
        }
        gravity(
            &mut self.corr_cont[self.stack[ply + PAD - 1].piece_to],
            bonus,
            CORR_MAX,
        );
    }

    #[inline(always)]
    fn piece_to(board: &Board, mv: Move) -> usize {
        let p = board.piece_at(mv.from).expect("mover");
        piece_index(p.color, p.kind) * 64 + mv.to.0 as usize
    }

    #[inline(always)]
    fn from_to(mv: Move, threats: u64) -> (usize, usize) {
        let split = |sq: u8| sq as usize + 64 * (threats >> sq & 1) as usize;
        (split(mv.from.0), split(mv.to.0))
    }

    #[inline(always)]
    fn quiet_score(&self, board: &Board, mv: Move, ply: usize) -> i32 {
        let pt = Self::piece_to(board, mv);
        let s = &self.stack;
        let (from, to) = Self::from_to(mv, s[ply + PAD].threats);
        self.quiet_hist[board.stm.index()][from][to] as i32
            + self.cont_hist[s[ply + PAD - 1].piece_to][pt] as i32
            + self.cont_hist[s[ply + PAD - 2].piece_to][pt] as i32 * ContTwo.get() / 128
            + self.cont_hist[s[ply + PAD - 4].piece_to][pt] as i32 * ContFour.get() / 128
    }

    fn victim(board: &Board, mv: Move) -> usize {
        board.piece_at(mv.to).map_or(0, |p| p.kind.index())
    }

    #[inline(always)]
    fn noisy_score(&self, board: &Board, mv: Move) -> i32 {
        let hist = self.noisy_hist[Self::piece_to(board, mv)][Self::victim(board, mv)] as i32;
        let gain = if mv.kind == MoveKind::Promotion && board.piece_at(mv.to).is_none() {
            0
        } else {
            SEE_VALUES[Self::victim(board, mv)]
        };
        let promo = match mv.promotion {
            Some(PieceKind::Queen) => 900,
            Some(_) => -2_000,
            None => 0,
        };
        (gain + promo) * 16 + hist / 2
    }

    fn reward(&mut self, board: &Board, mv: Move, ply: usize, bonus: i32) {
        let pt = Self::piece_to(board, mv);
        if is_noisy(mv) {
            let v = Self::victim(board, mv);
            gravity(&mut self.noisy_hist[pt][v], bonus, HIST_MAX);
            return;
        }
        let (from, to) = Self::from_to(mv, self.stack[ply + PAD].threats);
        let h = &mut self.quiet_hist[board.stm.index()][from][to];
        gravity(h, bonus, HIST_MAX);
        for back in [1, 2, 4] {
            let prev = self.stack[ply + PAD - back].piece_to;
            if prev != NO_PIECE_TO {
                gravity(&mut self.cont_hist[prev][pt], bonus, HIST_MAX);
            }
        }
    }

    fn is_draw(&self, board: &Board, ply: usize) -> bool {
        if board.halfmove >= 100 {
            // Checkmate on the hundredth ply still counts as mate.
            return !board.in_check(board.stm) || !generate_legal_moves(board).is_empty();
        }
        let reps = board.repetition_count_current();
        if reps >= 2 || board.insufficient_material() || crate::eval::bishop_misses_corner(board) {
            return true;
        }
        if reps == 1 {
            // Treat a first repetition inside the search as a draw already;
            // one that involves only game history needs a third occurrence.
            let window = (board.halfmove as usize).min(ply);
            let n = board.rep_keys.len();
            if board.rep_keys[n - window..].contains(&board.hash) {
                return true;
            }
        }
        self.limits.ply_cap > 0 && self.root_ply + ply as u32 >= self.limits.ply_cap
    }

    #[inline(always)]
    fn make(&mut self, board: &mut Board, mv: Move, ply: usize) -> crate::make_unmake::Undo {
        self.stack[ply + PAD].piece_to = Self::piece_to(board, mv);
        self.stack[ply + PAD].null = false;
        let undo = board.make_move(mv);
        self.tt.prefetch(board.hash);
        self.acc.push(board, &undo);
        self.nodes += 1;
        undo
    }

    #[inline(always)]
    fn unmake(&mut self, board: &mut Board, undo: crate::make_unmake::Undo) {
        board.unmake_move(undo);
        self.acc.pop();
    }

    fn update_pv(&mut self, ply: usize, mv: Move) {
        let (head, tail) = self.pv.split_at_mut(ply + 1);
        head[ply].clear();
        head[ply].push(mv);
        head[ply].extend_from_slice(&tail[0]);
    }

    fn negamax<const PV: bool>(
        &mut self,
        board: &mut Board,
        mut depth: i32,
        ply: usize,
        mut alpha: i32,
        mut beta: i32,
        cut_node: bool,
    ) -> i32 {
        let in_check = board.checkers() != 0;
        if depth <= 0 && in_check {
            depth = 1;
        }
        if depth <= 0 {
            return self.qsearch::<PV>(board, ply, alpha, beta);
        }
        if self.should_stop() {
            return 0;
        }
        let root = ply == 0;
        self.seldepth = self.seldepth.max(ply);
        self.pv[ply].clear();
        if !root {
            if self.is_draw(board, ply) {
                return 0;
            }
            if ply >= MAX_PLY - 1 {
                return if in_check { 0 } else { self.raw_eval(board) };
            }
            alpha = alpha.max(-MATE_SCORE + ply as i32);
            beta = beta.min(MATE_SCORE - ply as i32 - 1);
            if alpha >= beta {
                return alpha;
            }
        }

        let nodes_at_entry = self.nodes;
        let at = ply + PAD;
        let excluded = self.stack[at].excluded;
        let hit = if excluded.is_some() {
            None
        } else {
            self.tt.probe(board.hash, ply)
        };
        if let Some(h) = hit {
            let usable = match h.flag {
                TtFlag::Exact => true,
                TtFlag::Lower => h.score >= beta,
                TtFlag::Upper => h.score <= alpha,
            };
            if !PV && usable && h.depth >= depth && board.halfmove < 90 {
                return h.score;
            }
        }
        let mut tt_move = hit.and_then(|h| h.best_move);
        if root {
            tt_move = self.root_best.filter(|_| self.root_depth > 1).or(tt_move);
        }
        let tt_move = tt_move.filter(|&m| is_legal(board, m));
        let tt_noisy = tt_move.is_some_and(is_noisy);
        let was_pv = PV || hit.is_some_and(|h| h.was_pv);

        // --- static evaluation
        let raw;
        let eval;
        let mut guess;
        if in_check {
            (raw, eval, guess) = (NO_EVAL, NO_EVAL, NO_EVAL);
        } else if excluded.is_some() {
            // Same position as the caller's, which has evaluated it already.
            (raw, eval) = (NO_EVAL, self.stack[at].eval);
            guess = eval;
        } else {
            raw = match hit {
                Some(h) if h.eval != NO_EVAL => h.eval,
                _ => self.raw_eval(board),
            };
            eval = self.corrected(board, raw, ply);
            guess = eval;
            if hit.is_none() {
                self.tt.store_eval(board.hash, raw, ply, PV);
            }
            if let Some(h) = hit {
                let better = match h.flag {
                    TtFlag::Exact => true,
                    TtFlag::Lower => h.score > eval,
                    TtFlag::Upper => h.score < eval,
                };
                if better && h.score.abs() < MATE_BOUND {
                    guess = h.score;
                }
            }
        }
        self.stack[at].eval = eval;
        self.stack[at].in_check = in_check;
        self.stack[at].threats = board.attack_map(board.stm.opposite());
        self.stack[at + 1].killers = [None; 2];
        let improving = !in_check && {
            let two = self.stack[at - 2].eval;
            let four = self.stack[at - 4].eval;
            if two != NO_EVAL {
                eval > two
            } else {
                four == NO_EVAL || eval > four
            }
        };

        // --- whole-node pruning
        if !PV && !in_check && excluded.is_none() && beta.abs() < MATE_BOUND {
            if depth <= RfpDepth.get()
                && guess - RfpMargin.get() * (depth - improving as i32) >= beta
                && guess < MATE_BOUND
            {
                return (guess + beta) / 2;
            }
            if depth <= 3 && guess + RazorMargin.get() * depth < alpha {
                let s = self.qsearch::<false>(board, ply, alpha, alpha + 1);
                if s <= alpha {
                    return s;
                }
            }
            if depth >= NmpDepth.get()
                && guess >= beta
                && eval >= beta - 20 * depth + NmpOffset.get()
                && !self.stack[at - 1].null
                && !board.zugzwang_prone(board.stm)
            {
                let r = NmpBase.get() + depth / 3 + ((guess - beta) / NmpDiv.get()).min(3);
                self.stack[at].piece_to = NO_PIECE_TO;
                self.stack[at].null = true;
                let undo = board.null_move();
                self.acc.push_null();
                self.nodes += 1;
                let s =
                    -self.negamax::<false>(board, depth - r, ply + 1, -beta, -beta + 1, !cut_node);
                self.acc.pop();
                board.unnull_move(undo);
                self.stack[at].null = false;
                if self.stopped {
                    return 0;
                }
                if s >= beta {
                    return if s >= MATE_BOUND { beta } else { s };
                }
            }
            // A good capture that beats beta by a margin at reduced depth
            // almost always beats it at full depth too.
            let prob_beta = beta + ProbMargin.get();
            if depth >= ProbDepth.get()
                && prob_beta < MATE_BOUND
                && !hit.is_some_and(|h| h.depth >= depth - 3 && h.score < prob_beta)
            {
                let need = prob_beta - eval;
                let mut picker = Picker::noisy_only(tt_move.filter(|&m| is_noisy(m)));
                while let Some(mv) = picker.next(self, board, ply) {
                    if !see_ge(board, mv, need) {
                        continue;
                    }
                    let undo = self.make(board, mv, ply);
                    let mut s = -self.qsearch::<false>(board, ply + 1, -prob_beta, -prob_beta + 1);
                    if s >= prob_beta {
                        s = -self.negamax::<false>(
                            board,
                            depth - 4,
                            ply + 1,
                            -prob_beta,
                            -prob_beta + 1,
                            !cut_node,
                        );
                    }
                    self.unmake(board, undo);
                    if self.stopped {
                        return 0;
                    }
                    if s >= prob_beta {
                        self.tt.store(
                            board.hash,
                            depth - 3,
                            TtFlag::Lower,
                            s,
                            raw,
                            Some(mv),
                            ply,
                            was_pv,
                        );
                        return s;
                    }
                }
            }
        }
        // Without a hash move the ordering is poor: search shallower first.
        if depth >= IirDepth.get() && tt_move.is_none() && (PV || cut_node) && excluded.is_none() {
            depth -= 1;
        }

        // --- move loop
        let old_alpha = alpha;
        let mut best = -INF;
        let mut best_move = None;
        let mut searched = 0i32;
        let mut tried_quiet = MoveList::new();
        let mut tried_noisy = MoveList::new();
        let mut picker = Picker::new(tt_move, self.stack[at].killers);

        while let Some(mv) = picker.next(self, board, ply) {
            if Some(mv) == excluded || root && !self.root_moves.contains(&mv) {
                continue;
            }
            let noisy = is_noisy(mv);
            let hist = if noisy {
                self.noisy_hist[Self::piece_to(board, mv)][Self::victim(board, mv)] as i32
            } else {
                self.quiet_score(board, mv, ply)
            };
            let mut r = self.lmr.table[depth.min(63) as usize][searched.min(63) as usize];

            if !root && best > -MATE_BOUND && board.non_pawn_material(board.stm) > 0 {
                let lmr_depth = (depth - r / 1024).max(0);
                if !noisy {
                    if searched >= (LmpBase.get() + depth * depth) / (2 - improving as i32) {
                        picker.skip_quiets = true;
                    }
                    if !in_check
                        && lmr_depth <= 8
                        && eval + FutBase.get() + FutMargin.get() * lmr_depth <= alpha
                    {
                        picker.skip_quiets = true;
                        continue;
                    }
                    if lmr_depth <= 4 && hist < -HistPrune.get() * depth {
                        continue;
                    }
                    if lmr_depth <= 8 && !see_ge(board, mv, -SeeQuiet.get() * lmr_depth * lmr_depth)
                    {
                        continue;
                    }
                } else if depth <= 6 && !see_ge(board, mv, -SeeNoisy.get() * depth - hist / 64) {
                    continue;
                }
            }

            // --- singular extension: is the hash move the only good one?
            let mut extension = 0;
            if let Some(h) = hit.filter(|h| {
                !root
                    && Some(mv) == tt_move
                    && excluded.is_none()
                    && depth >= SingularDepth.get()
                    && h.depth >= depth - 3
                    && h.flag != TtFlag::Upper
                    && h.score.abs() < MATE_BOUND
                    && ply < 2 * self.root_depth as usize
            }) {
                let s_beta = h.score - SingularMargin.get() * depth;
                self.stack[at].excluded = Some(mv);
                let s = self.negamax::<false>(
                    board,
                    (depth - 1) / 2,
                    ply,
                    s_beta - 1,
                    s_beta,
                    cut_node,
                );
                self.stack[at].excluded = None;
                if self.stopped {
                    return 0;
                }
                if s < s_beta {
                    extension = 1 + (!PV && s < s_beta - DoubleMargin.get()) as i32;
                } else if s_beta >= beta {
                    return s_beta;
                } else if h.score >= beta {
                    extension = -2;
                } else if cut_node {
                    extension = -1;
                }
            }

            let before = self.nodes;
            let undo = self.make(board, mv, ply);
            searched += 1;
            let gives_check = board.checkers() != 0;
            let new_depth = depth - 1 + extension;
            let mut score = -INF;

            if searched > 1 && depth >= 2 {
                r += if cut_node { LmrCut.get() } else { 0 };
                r -= if was_pv { LmrPv.get() } else { 0 };
                r += if improving { 0 } else { LmrFlat.get() };
                r += if tt_noisy && !noisy {
                    LmrHashNoisy.get()
                } else {
                    0
                };
                r -= if gives_check { LmrCheck.get() } else { 0 };
                r -= if self.stack[at].killers.contains(&Some(mv)) {
                    1024
                } else {
                    0
                };
                r -= hist * 1024 / LmrHist.get();
                if noisy {
                    r -= 1024;
                }
                let reduced = (new_depth - (r / 1024).max(0)).clamp(1, new_depth.max(1));
                score = -self.negamax::<false>(board, reduced, ply + 1, -alpha - 1, -alpha, true);
                if score > alpha && reduced < new_depth {
                    score = -self.negamax::<false>(
                        board,
                        new_depth,
                        ply + 1,
                        -alpha - 1,
                        -alpha,
                        !cut_node,
                    );
                }
            } else if !PV || searched > 1 {
                score = -self.negamax::<false>(
                    board,
                    new_depth,
                    ply + 1,
                    -alpha - 1,
                    -alpha,
                    !cut_node,
                );
            }
            if PV && (searched == 1 || score > alpha) {
                score = -self.negamax::<true>(board, new_depth, ply + 1, -beta, -alpha, false);
            }
            self.unmake(board, undo);
            if self.stopped {
                return 0;
            }

            if score > best {
                best = score;
                if score > alpha {
                    best_move = Some(mv);
                    alpha = score;
                    if PV {
                        self.update_pv(ply, mv);
                    }
                    if root {
                        self.root_best = Some(mv);
                        self.root_score = score;
                        self.best_move_nodes = self.nodes - before;
                    }
                    if score >= beta {
                        break;
                    }
                }
            }
            if noisy {
                tried_noisy.push(mv);
            } else {
                tried_quiet.push(mv);
            }
        }

        if searched == 0 && best == -INF {
            return if excluded.is_some() {
                alpha
            } else if in_check {
                -MATE_SCORE + ply as i32
            } else {
                0
            };
        }

        if best >= beta {
            let mv = best_move.expect("cutoff move");
            let bonus = (HistBonus.get() * depth - 60).clamp(60, 1_700);
            self.reward(board, mv, ply, bonus);
            if !is_noisy(mv) {
                let k = &mut self.stack[at].killers;
                if k[0] != Some(mv) {
                    k[1] = k[0];
                    k[0] = Some(mv);
                }
                for &q in tried_quiet.iter() {
                    self.reward(board, q, ply, -bonus);
                }
            }
            for &n in tried_noisy.iter() {
                self.reward(board, n, ply, -bonus);
            }
        }

        if excluded.is_none() {
            let flag = if best >= beta {
                TtFlag::Lower
            } else if best > old_alpha {
                TtFlag::Exact
            } else {
                TtFlag::Upper
            };
            self.tt
                .store(board.hash, depth, flag, best, raw, best_move, ply, was_pv);
            if self.visit_from > 0
                && self.nodes - nodes_at_entry >= self.visit_from
                && !(root || in_check || best_move.is_some_and(is_noisy))
                && best.abs() < MATE_BOUND
            {
                let mut b = board.clone();
                b.rep_keys = Vec::new();
                self.visited.push(Visited {
                    board: b,
                    score: best,
                    nodes: self.nodes - nodes_at_entry,
                });
            }
            if !in_check
                && !best_move.is_some_and(is_noisy)
                && best.abs() < MATE_BOUND
                && (flag != TtFlag::Lower || best > eval)
                && (flag != TtFlag::Upper || best < eval)
            {
                self.learn_correction(board, ply, depth, best - eval);
            }
        }
        best
    }

    fn qsearch<const PV: bool>(
        &mut self,
        board: &mut Board,
        ply: usize,
        mut alpha: i32,
        beta: i32,
    ) -> i32 {
        if self.should_stop() {
            return 0;
        }
        self.seldepth = self.seldepth.max(ply);
        self.pv[ply].clear();
        if self.is_draw(board, ply) {
            return 0;
        }
        let in_check = board.checkers() != 0;
        if ply >= MAX_PLY - 1 {
            return if in_check { 0 } else { self.raw_eval(board) };
        }
        let hit = self.tt.probe(board.hash, ply);
        if let Some(h) = hit {
            let usable = match h.flag {
                TtFlag::Exact => true,
                TtFlag::Lower => h.score >= beta,
                TtFlag::Upper => h.score <= alpha,
            };
            if !PV && usable {
                return h.score;
            }
        }
        let old_alpha = alpha;
        let mut raw = NO_EVAL;
        let mut best = -INF;
        let mut futility = -INF;
        if !in_check {
            raw = match hit {
                Some(h) if h.eval != NO_EVAL => h.eval,
                _ => self.raw_eval(board),
            };
            best = self.corrected(board, raw, ply);
            if let Some(h) = hit {
                let better = match h.flag {
                    TtFlag::Exact => true,
                    TtFlag::Lower => h.score > best,
                    TtFlag::Upper => h.score < best,
                };
                if better && h.score.abs() < MATE_BOUND {
                    best = h.score;
                }
            }
            if best >= beta {
                return best;
            }
            alpha = alpha.max(best);
            futility = best + QsMargin.get();
        }

        let tt_move = hit
            .and_then(|h| h.best_move)
            .filter(|&m| (in_check || is_noisy(m)) && is_legal(board, m));
        let mut picker = if in_check {
            // The quiet moves are ordered by it.
            self.stack[ply + PAD].threats = board.attack_map(board.stm.opposite());
            Picker::new(tt_move, [None; 2])
        } else {
            Picker::noisy_only(tt_move)
        };
        let mut best_move = None;
        let mut searched = 0;
        let lone_king = board.color_bb(board.stm).count_ones() == 1;
        while let Some(mv) = picker.next(self, board, ply) {
            if best > -MATE_BOUND {
                // A lone king may take the last piece that could mate it: always look.
                if !in_check && mv.promotion.is_none() && !lone_king {
                    let gain = futility + SEE_VALUES[Self::victim(board, mv)];
                    if gain <= alpha {
                        best = best.max(gain);
                        continue;
                    }
                }
                if !see_ge(board, mv, 0) {
                    continue;
                }
                if in_check && !is_noisy(mv) {
                    // One safe evasion is enough to rule out mate.
                    picker.skip_quiets = true;
                }
            }
            let undo = self.make(board, mv, ply);
            searched += 1;
            let score = -self.qsearch::<PV>(board, ply + 1, -beta, -alpha);
            self.unmake(board, undo);
            if self.stopped {
                return 0;
            }
            if score > best {
                best = score;
                if score > alpha {
                    alpha = score;
                    best_move = Some(mv);
                    if PV {
                        self.update_pv(ply, mv);
                    }
                    if score >= beta {
                        break;
                    }
                }
            }
        }
        if in_check && searched == 0 {
            return -MATE_SCORE + ply as i32;
        }
        let flag = if best >= beta {
            TtFlag::Lower
        } else if PV && best > old_alpha {
            TtFlag::Exact
        } else {
            TtFlag::Upper
        };
        self.tt
            .store(board.hash, 0, flag, best, raw, best_move, ply, PV);
        best
    }
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Stage {
    Hash,
    GenNoisy,
    GoodNoisy,
    GenQuiet,
    Quiet,
    BadNoisy,
    Done,
}

/// Hands out moves best first, generating each group only when it is reached.
struct Picker {
    stage: Stage,
    hash: Option<Move>,
    killers: [Option<Move>; 2],
    noisy_only: bool,
    skip_quiets: bool,
    list: MoveList,
    /// Entry `i` is valid once `list[i]` has been scored.
    scores: [MaybeUninit<i32>; 256],
    next: usize,
    bad: MoveList,
}

impl Picker {
    fn new(hash: Option<Move>, killers: [Option<Move>; 2]) -> Self {
        Self {
            stage: Stage::Hash,
            hash,
            killers,
            noisy_only: false,
            skip_quiets: false,
            list: MoveList::new(),
            // SAFETY: as in `MoveList::new`.
            scores: unsafe { MaybeUninit::uninit().assume_init() },
            next: 0,
            bad: MoveList::new(),
        }
    }

    fn noisy_only(hash: Option<Move>) -> Self {
        Self {
            noisy_only: true,
            ..Self::new(hash, [None; 2])
        }
    }

    /// Selection sort step: the best remaining move, or `None` at the end.
    #[inline(always)]
    fn select(&mut self) -> Option<(Move, i32)> {
        let n = self.list.len();
        if self.next >= n {
            return None;
        }
        // SAFETY: both generation stages score every move they put in `list`.
        let scores: &mut [i32] =
            unsafe { std::slice::from_raw_parts_mut(self.scores.as_mut_ptr().cast(), n) };
        let mut best = self.next;
        for i in self.next + 1..n {
            if scores[i] > scores[best] {
                best = i;
            }
        }
        self.list.swap(self.next, best);
        scores.swap(self.next, best);
        self.next += 1;
        Some((self.list[self.next - 1], scores[self.next - 1]))
    }

    fn next(&mut self, s: &Searcher, board: &Board, ply: usize) -> Option<Move> {
        loop {
            match self.stage {
                Stage::Hash => {
                    self.stage = Stage::GenNoisy;
                    if self.hash.is_some() {
                        return self.hash;
                    }
                }
                Stage::GenNoisy => {
                    generate(board, GenKind::Noisy, !0, &mut self.list);
                    for i in 0..self.list.len() {
                        self.scores[i] = MaybeUninit::new(s.noisy_score(board, self.list[i]));
                    }
                    self.stage = Stage::GoodNoisy;
                }
                Stage::GoodNoisy => match self.select() {
                    Some((mv, _)) if Some(mv) == self.hash => {}
                    Some((mv, score)) => {
                        if self.noisy_only || (score > -8_000 && see_ge(board, mv, -score / 512)) {
                            return Some(mv);
                        }
                        self.bad.push(mv);
                    }
                    None if self.noisy_only => self.stage = Stage::Done,
                    None => self.stage = Stage::GenQuiet,
                },
                Stage::GenQuiet => {
                    self.list.clear();
                    self.next = 0;
                    if !self.skip_quiets {
                        generate(board, GenKind::Quiet, !0, &mut self.list);
                        for i in 0..self.list.len() {
                            let mv = self.list[i];
                            self.scores[i] = MaybeUninit::new(if self.killers[0] == Some(mv) {
                                1_000_000
                            } else if self.killers[1] == Some(mv) {
                                900_000
                            } else {
                                s.quiet_score(board, mv, ply)
                            });
                        }
                    }
                    self.stage = Stage::Quiet;
                }
                Stage::Quiet => match self.select() {
                    Some((mv, _)) if !self.skip_quiets => {
                        if Some(mv) != self.hash {
                            return Some(mv);
                        }
                    }
                    _ => {
                        self.next = 0;
                        self.stage = Stage::BadNoisy;
                    }
                },
                Stage::BadNoisy => {
                    if self.next < self.bad.len() {
                        self.next += 1;
                        return Some(self.bad[self.next - 1]);
                    }
                    self.stage = Stage::Done;
                }
                Stage::Done => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests;
