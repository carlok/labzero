//! Answers "why this move?" with reasons the engine has tested.
//!
//! Every reason is an experiment: change one thing, search again, and speak only
//! if the result changes enough. To see what a move threatens, the opponent
//! passes. To see what a move prevents, we pass. To see why another move is
//! worse, it is played and answered. To see which piece the move relies on, that
//! piece is taken off the board. Each reason carries the position and the moves
//! of its experiment, so any other engine can repeat it.
//!
//! The sentences come from fixed patterns. There is no language model here.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

use crate::board::{Board, BLACK_OO, BLACK_OOO, WHITE_OO, WHITE_OOO};
use crate::color::Color;
use crate::mov::{Move, MoveKind};
use crate::movegen::generate_legal_moves;
use crate::piece::PieceKind;
use crate::search::{SearchInfo, SearchLimits, Searcher, MATE_BOUND, MATE_SCORE};
use crate::see::{see_capture_value, SEE_VALUES};
use crate::square::{bb, piece_index, Square};
use crate::time::Signals;
use crate::tt::TranspositionTable;

/// Searches one question gets unless the caller asks for more or fewer.
pub const DEFAULT_NODES: u64 = 50_000;
/// The second look at an experiment is this many times longer than the first.
pub const LONGER: u64 = 4;
/// From a score to points of 100: how far a win begins, and how gradually. Fitted to
/// Stockfish's expected points in positions from human games and the bot's games.
const WIN_AT: f64 = 160.0;
const WIN_WIDTH: f64 = 90.0;
/// An experiment whose first look shows less than this is not looked at again.
const FIRST_MARGIN: f64 = 4.0;
/// A reason is given only if it is at least this likely to be true.
const SPEAK_AT: f64 = 0.8;
const HASH_MB: usize = 16;
/// At most this many pieces are named as the ones a move relies on.
const MAX_RELIES: usize = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// The move forces mate.
    Mate,
    /// Every other move is clearly worse.
    Only,
    /// What the move threatens to do next.
    Threat,
    /// Why the opponent should not take a piece that looks free.
    Taken,
    /// The opponent's threat that the move deals with.
    Meets,
    /// Why another natural move is worse.
    Instead,
    /// A piece without which the move would be a mistake.
    Relies,
    /// The explained move is itself a mistake: a better one exists.
    Better,
    /// How the opponent punishes that mistake.
    Allows,
    /// Another move is about as good. Said when there is no other reason.
    Also,
}

impl Kind {
    pub const ALL: [Kind; 10] = [
        Kind::Mate,
        Kind::Only,
        Kind::Threat,
        Kind::Taken,
        Kind::Meets,
        Kind::Instead,
        Kind::Relies,
        Kind::Better,
        Kind::Allows,
        Kind::Also,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Mate => "mate",
            Kind::Only => "only",
            Kind::Threat => "threat",
            Kind::Taken => "taken",
            Kind::Meets => "meets",
            Kind::Instead => "instead",
            Kind::Relies => "relies",
            Kind::Better => "better",
            Kind::Allows => "allows",
            Kind::Also => "also",
        }
    }
}

/// One tested reason. Playing `line` from `fen` leaves the side that made the
/// explained move with `after` points of 100; `before` is what it is compared to.
#[derive(Clone, Debug)]
pub struct Reason {
    pub kind: Kind,
    pub text: String,
    pub fen: String,
    pub line: Vec<Move>,
    pub before: f64,
    pub after: f64,
    /// How likely the reason is to be true, 0 to 1.
    pub sure: f64,
    pub first: (f64, f64),
}

#[derive(Clone, Debug)]
pub struct Answer {
    pub fen: String,
    pub mv: Move,
    pub san: String,
    /// Points of 100 for the side to move after the explained move.
    pub points: f64,
    pub reasons: Vec<Reason>,
    pub nodes: u64,
}

fn points(score: i32) -> f64 {
    if score.abs() >= MATE_BOUND {
        return if score > 0 { 100.0 } else { 0.0 };
    }
    let chance = |s: f64| 1.0 / (1.0 + ((WIN_AT - s) / WIN_WIDTH).exp());
    50.0 * (1.0 + chance(score as f64) - chance(-score as f64))
}

struct Lab {
    searcher: Searcher,
    signals: Arc<Signals>,
    nodes: u64,
    /// The best play that the last search found.
    line: Vec<Move>,
}

struct Found {
    best: Option<Move>,
    score: i32,
}

impl Lab {
    fn new(signals: Arc<Signals>) -> Self {
        let tt = Arc::new(TranspositionTable::new(HASH_MB));
        Self {
            searcher: Searcher::new(tt, Arc::clone(&signals)),
            signals,
            nodes: 0,
            line: Vec::new(),
        }
    }

    fn stopped(&self) -> bool {
        self.signals.stop.load(Relaxed)
    }

    /// Search for the side to move; also handles finished games.
    fn search(&mut self, board: &Board, nodes: u64) -> Found {
        if board.is_draw() {
            return Found {
                best: None,
                score: 0,
            };
        }
        if generate_legal_moves(board).is_empty() {
            let score = if board.in_check(board.stm) {
                -MATE_SCORE
            } else {
                0
            };
            return Found { best: None, score };
        }
        self.searcher.tt.new_search();
        let line = &mut self.line;
        let mut keep = |info: &SearchInfo| line.clone_from(&info.pv);
        let limits = SearchLimits::fixed_nodes(nodes);
        let r = self.searcher.think(board, limits, Some(&mut keep));
        self.nodes += r.nodes;
        Found {
            best: r.best_move,
            score: r.score,
        }
    }

    /// Points for the side to move of `board` once it has played `mv`, and the reply.
    fn play(&mut self, board: &Board, mv: Move, nodes: u64) -> (f64, Option<Move>, i32) {
        let f = self.search(&after(board, mv), nodes);
        (100.0 - points(f.score), f.best, -f.score)
    }
}

fn after(board: &Board, mv: Move) -> Board {
    let mut b = board.clone();
    b.make_move(mv);
    b
}

fn passed(board: &Board) -> Board {
    let mut b = board.clone();
    b.null_move();
    b
}

/// The position without the piece on `sq`, or `None` if it would not be legal.
fn without(board: &Board, sq: Square) -> Option<Board> {
    let piece = board.piece_at(sq)?;
    if piece.kind == PieceKind::King {
        return None;
    }
    let mut b = board.clone();
    b.pieces[piece_index(piece.color, piece.kind)] &= !bb(sq);
    b.sync_mailbox();
    if piece.kind == PieceKind::Rook {
        for (corner, right) in [
            (7, WHITE_OO),
            (0, WHITE_OOO),
            (63, BLACK_OO),
            (56, BLACK_OOO),
        ] {
            if sq.index() == corner {
                b.castling &= !right;
            }
        }
    }
    if piece.kind == PieceKind::Pawn {
        b.ep_square = None;
    }
    let b = Board::from_fen(&b.to_fen()).ok()?;
    (!b.in_check(b.stm.opposite())).then_some(b)
}

fn find(board: &Board, mv: Move) -> Option<Move> {
    generate_legal_moves(board)
        .into_iter()
        .find(|m| m.from == mv.from && m.to == mv.to && m.promotion == mv.promotion)
}

fn letter(kind: PieceKind) -> &'static str {
    match kind {
        PieceKind::Pawn => "",
        PieceKind::Knight => "N",
        PieceKind::Bishop => "B",
        PieceKind::Rook => "R",
        PieceKind::Queen => "Q",
        PieceKind::King => "K",
    }
}

fn word(kind: PieceKind) -> &'static str {
    match kind {
        PieceKind::Pawn => "pawn",
        PieceKind::Knight => "knight",
        PieceKind::Bishop => "bishop",
        PieceKind::Rook => "rook",
        PieceKind::Queen => "queen",
        PieceKind::King => "king",
    }
}

fn square(sq: Square) -> String {
    format!(
        "{}{}",
        (b'a' + sq.file()) as char,
        (b'1' + sq.rank()) as char
    )
}

fn side(color: Color) -> &'static str {
    match color {
        Color::White => "White",
        Color::Black => "Black",
    }
}

/// The move in standard notation, for example `Nbd7`, `exd5`, `O-O` or `e8=Q#`.
pub fn san(board: &Board, mv: Move) -> String {
    let next = after(board, mv);
    let end = if !next.in_check(next.stm) {
        ""
    } else if generate_legal_moves(&next).is_empty() {
        "#"
    } else {
        "+"
    };
    if mv.kind == MoveKind::Castle {
        let name = if mv.to.file() == 6 { "O-O" } else { "O-O-O" };
        return format!("{name}{end}");
    }
    let kind = board
        .piece_at(mv.from)
        .map_or(PieceKind::Pawn, |piece| piece.kind);
    let takes = board.piece_at(mv.to).is_some() || mv.kind == MoveKind::EnPassant;
    let from = square(mv.from);
    let mut s = String::from(letter(kind));
    if kind == PieceKind::Pawn {
        if takes {
            s.push_str(&from[..1]);
        }
    } else {
        let rivals: Vec<Square> = generate_legal_moves(board)
            .into_iter()
            .filter(|m| m.to == mv.to && m.from != mv.from)
            .map(|m| m.from)
            .filter(|&f| board.piece_at(f).is_some_and(|p| p.kind == kind))
            .collect();
        if !rivals.is_empty() {
            if rivals.iter().all(|f| f.file() != mv.from.file()) {
                s.push_str(&from[..1]);
            } else if rivals.iter().all(|f| f.rank() != mv.from.rank()) {
                s.push_str(&from[1..]);
            } else {
                s.push_str(&from);
            }
        }
    }
    if takes {
        s.push('x');
    }
    s.push_str(&square(mv.to));
    if let Some(p) = mv.promotion {
        s.push('=');
        s.push_str(letter(p));
    }
    s + end
}

/// What one experiment showed: points of 100 for our side with the change
/// (`after`) and without it (`before`), in a short look and in a longer one.
#[derive(Clone, Copy, Debug)]
struct Trial {
    first: (f64, f64),
    second: (f64, f64),
}

impl Trial {
    /// Run `look` with the short and, if that shows enough, the long budget.
    fn run(nodes: u64, mut look: impl FnMut(u64) -> (f64, f64)) -> Option<Self> {
        let first = look(nodes);
        if (first.0 - first.1).abs() < FIRST_MARGIN {
            return None;
        }
        let second = look(nodes * LONGER);
        ((first.0 > first.1) == (second.0 > second.1)).then_some(Self { first, second })
    }
}

/// How likely a reason is to be true. A logistic regression on 5,171 reasons that
/// Stockfish checked by repeating the experiment (docs/why.md). `Also` claims the
/// opposite of all others, no difference, and has one of its own from 384 cases.
fn certainty(kind: Kind, trial: &Trial, pieces: u32) -> f64 {
    if kind == Kind::Also {
        let gap = |t: (f64, f64)| (t.0 - t.1).abs();
        let gap = gap(trial.first).max(gap(trial.second));
        let sum = 3.06 - 0.31 * gap - 1.06 * (f64::from(pieces) / 16.0 - 1.0);
        return if gap < 6.0 {
            1.0 / (1.0 + (-sum).exp())
        } else {
            0.0
        };
    }
    let start = match kind {
        Kind::Better => -1.44,
        Kind::Allows => -1.52,
        Kind::Only => -1.99,
        Kind::Threat => -1.66,
        Kind::Taken => -1.68,
        Kind::Meets => -1.83,
        Kind::Instead => -1.93,
        Kind::Relies => -1.98,
        Kind::Mate | Kind::Also => return 1.0,
    };
    let first = (trial.first.0 - trial.first.1).abs();
    let second = (trial.second.0 - trial.second.1).abs();
    let effect = first.min(second).min(50.0);
    let high = trial.second.0.max(trial.second.1);
    let low = trial.second.0.min(trial.second.1);
    let sum = start
        + 1.15 * effect / 10.0
        + 0.65 * (first - second).abs().min(30.0) / 10.0
        - 0.47 * (low - 60.0).max(0.0) / 10.0 // winning either way
        - 0.56 * (40.0 - high).max(0.0) / 10.0 // losing either way
        + 1.35 * (f64::from(pieces) / 16.0 - 1.0);
    1.0 / (1.0 + (-sum).exp())
}

/// Collects the reasons that are likely enough to be true.
struct Case<'a> {
    lab: &'a mut Lab,
    pieces: u32,
    reasons: Vec<Reason>,
}

impl Case<'_> {
    fn add(&mut self, kind: Kind, text: String, fen: String, line: Vec<Move>, trial: Trial) {
        let sure = certainty(kind, &trial, self.pieces);
        if sure >= SPEAK_AT {
            let (before, after) = trial.second;
            self.reasons.push(Reason {
                kind,
                text,
                fen,
                line,
                before,
                after,
                sure,
                first: trial.first,
            });
        }
    }
}

/// A legal move written as `g1f3` or as `Nf3`; `+`, `#` and `=` may be left out.
pub fn read_move(board: &Board, text: &str) -> Option<Move> {
    let plain = |s: &str| s.replace(['+', '#', '=', '!', '?'], "").replace('0', "O");
    let wanted = plain(text.trim());
    generate_legal_moves(board)
        .into_iter()
        .find(|&m| m.to_uci() == text.trim() || plain(&san(board, m)) == wanted)
}

/// The best move and its value in points of 100 for the side to move. Finished games
/// have a value too, but no move.
pub fn value(board: &Board, nodes: u64, signals: &Arc<Signals>) -> (Option<Move>, f64) {
    let found = Lab::new(Arc::clone(signals)).search(board, nodes.max(1_000));
    (found.best, points(found.score))
}

/// Explain `mv`, or the best move when none is given. Looks only for the `wanted` kinds of
/// reasons, or for all if there are none in the list. `None` if there is no legal
/// move, if `mv` is not legal, or if the search was stopped.
pub fn explain(
    board: &Board,
    mv: Option<Move>,
    nodes: u64,
    wanted: &[Kind],
    signals: &Arc<Signals>,
) -> Option<Answer> {
    let want = |kinds: &[Kind]| wanted.is_empty() || kinds.iter().any(|k| wanted.contains(k));
    let n = nodes.max(1_000);
    let mut lab = Lab::new(Arc::clone(signals));
    let best = lab.search(board, 2 * LONGER * n).best?;
    let mv = match mv {
        Some(m) => find(board, m)?,
        None => best,
    };
    let us = side(board.stm);
    let them = side(board.stm.opposite());
    let name = san(board, mv);
    let fen = board.to_fen();
    let next = after(board, mv);
    // The value of the move, for each budget; the experiments compare with it.
    let short = lab.play(board, mv, n).0;
    let (here, reply, score) = lab.play(board, mv, LONGER * n);
    let line = lab.line.clone();
    let base = |nodes: u64| if nodes > n { here } else { short };

    let mut case = Case {
        lab: &mut lab,
        pieces: board.occupied().count_ones(),
        reasons: Vec::new(),
    };

    let mut mistake = false;
    if mv != best {
        let trial = Trial::run(n, |k| (case.lab.play(board, best, k).0, base(k)));
        if let Some(t) = trial.filter(|t| t.second.0 > t.second.1) {
            let (top, left) = t.second;
            let text = format!(
                "{} was better: {top:.0} points of 100 for {us} instead of {left:.0}.",
                san(board, best)
            );
            case.add(Kind::Better, text, fen.clone(), vec![best], t);
            mistake = !case.reasons.is_empty();
            if let Some(r) = reply.filter(|_| mistake) {
                let mut then = wins(&next, r, "wins", captured(board, mv));
                if then.is_empty() && line.first() == Some(&r) {
                    then = example(&after(&next, r), &line[1..]);
                }
                let text = format!("It allows {}{then}.", san(&next, r));
                case.add(Kind::Allows, text, fen.clone(), vec![mv, r], t);
            }
        }
    }
    if !mistake {
        if score >= MATE_BOUND && want(&[Kind::Mate]) {
            // Counted in our moves, the explained one included.
            let moves = (MATE_SCORE - score + 1) / 2 + 1;
            let over = generate_legal_moves(&next).is_empty();
            case.reasons.push(Reason {
                kind: Kind::Mate,
                text: if over {
                    "It is checkmate.".to_string()
                } else {
                    format!("It forces mate in {moves}.")
                },
                fen: fen.clone(),
                line: vec![mv],
                before: here,
                after: here,
                sure: 1.0,
                first: (short, short),
            });
        } else if score < MATE_BOUND {
            if want(&[Kind::Threat]) {
                case.threat(&next, &base, n);
            }
            if want(&[Kind::Taken]) {
                case.taken(board, mv, us, &base, n);
            }
        }
        if want(&[Kind::Meets]) && !board.in_check(board.stm) {
            case.meets(board, them, &base, n);
        }
        let mut rival = None;
        if want(&[Kind::Only, Kind::Instead, Kind::Also]) {
            rival = case.others(board, mv, us, &base, n);
        }
        if want(&[Kind::Relies]) {
            case.relies(board, mv, &name, n);
        }
        if let Some(m) = rival.filter(|_| case.reasons.is_empty()) {
            case.also(board, m, &base, n);
        }
    }

    let reasons = std::mem::take(&mut case.reasons);
    let answer = Answer {
        fen,
        mv,
        san: name,
        points: here,
        reasons,
        nodes: lab.nodes,
    };
    (!lab.stopped()).then_some(answer)
}

/// What the move takes.
fn captured(board: &Board, mv: Move) -> Option<PieceKind> {
    match mv.kind {
        MoveKind::EnPassant => Some(PieceKind::Pawn),
        _ => board.piece_at(mv.to).map(|p| p.kind),
    }
}

/// What each side takes when both keep taking on the square of `mv`, always with the least
/// valuable piece, until it does not pay; and what that is worth to the side that starts.
fn exchange(board: &Board, mv: Move) -> (i32, Vec<PieceKind>, Vec<PieceKind>) {
    let mut ours: Vec<PieceKind> = captured(board, mv).into_iter().collect();
    let mut gain: i32 = ours.iter().map(|k| SEE_VALUES[k.index()]).sum();
    let mut theirs = Vec::new();
    let next = after(board, mv);
    let back = generate_legal_moves(&next)
        .into_iter()
        .filter(|m| m.to == mv.to)
        .min_by_key(|m| next.piece_at(m.from).map(|p| p.kind.index()));
    if let Some((worth, mut taken, lost)) = back.map(|m| exchange(&next, m)).filter(|e| e.0 > 0) {
        gain -= worth;
        theirs.append(&mut taken);
        ours.extend(lost);
    }
    (gain, ours, theirs)
}

/// ", which wins a knight for a pawn" if the exchanges on that square win something.
/// `paid` is what the side to move has just lost: taking it back wins nothing.
fn wins(board: &Board, mv: Move, verb: &str, paid: Option<PieceKind>) -> String {
    if mv.promotion.is_some() || board.piece_at(mv.to).is_none() {
        return String::new();
    }
    let (mut gain, mut ours, mut theirs) = exchange(board, mv);
    if let Some(kind) = paid {
        gain -= SEE_VALUES[kind.index()];
        theirs.push(kind);
    }
    // A bishop for a knight is not worth a word.
    if gain < SEE_VALUES[0] || san(board, mv).ends_with('#') {
        return String::new();
    }
    // What both sides lose cancels out.
    ours.retain(|k| {
        let same = theirs.iter().position(|t| t == k);
        same.map(|i| theirs.remove(i)).is_none()
    });
    let list = |kinds: &[PieceKind]| {
        let names: Vec<String> = kinds.iter().map(|k| format!("a {}", word(*k))).collect();
        names.join(" and ")
    };
    match theirs.is_empty() {
        true => format!(", which {verb} {}", list(&ours)),
        false => format!(", which {verb} {} for {}", list(&ours), list(&theirs)),
    }
}

/// ", and then for example Qa3, Nxc3, bxc3, Nxe4": what may follow a quiet move, up to the
/// second move of the side that played it. Not a claim, so it is not tested.
fn example(board: &Board, line: &[Move]) -> String {
    let mut board = board.clone();
    let mut moves = Vec::new();
    for &mv in line.iter().take(line.len().min(4) / 2 * 2) {
        moves.push(san(&board, mv));
        board.make_move(mv);
    }
    match moves.is_empty() {
        true => String::new(),
        false => format!(", and then for example {}", moves.join(", ")),
    }
}

/// The last move of a line and what it leads to: "Bxf7+ and mate.", "Qxf7#." or
/// "Nxe4: Black would have 92 points of 100."
fn outcome(reply: &str, us: &str, points: f64, mate: bool) -> String {
    if reply.ends_with('#') {
        format!("{reply}.")
    } else if mate {
        format!("{reply} and mate.")
    } else {
        format!("{reply}: {us} would have {points:.0} points of 100.")
    }
}

/// A move that catches the eye: a capture, a check or a promotion.
fn forcing(board: &Board, mv: Move) -> bool {
    let next = after(board, mv);
    board.piece_at(mv.to).is_some()
        || mv.kind == MoveKind::EnPassant
        || mv.promotion.is_some()
        || next.in_check(next.stm)
}

impl Case<'_> {
    /// What the move threatens: the opponent passes.
    fn threat(&mut self, next: &Board, base: &impl Fn(u64) -> f64, n: u64) {
        if next.in_check(next.stm) {
            return;
        }
        let free = passed(next);
        let Some(t) = self.lab.search(&free, n).best else {
            return;
        };
        let trial = Trial::run(n, |k| (base(k), self.lab.play(&free, t, k).0));
        let Some(trial) = trial.filter(|t| t.second.1 > t.second.0) else {
            return;
        };
        let text = if forcing(&free, t) {
            let gain = wins(&free, t, "would win", None);
            format!("It threatens {}{gain}.", san(&free, t))
        } else {
            format!("Its next idea is {}.", san(&free, t))
        };
        self.add(Kind::Threat, text, free.to_fen(), vec![t], trial);
    }

    /// Why a piece can be left where taking it looks good: the opponent takes it.
    fn taken(&mut self, board: &Board, mv: Move, us: &str, base: &impl Fn(u64) -> f64, n: u64) {
        let next = after(board, mv);
        // Taking looks good if the exchanges on that square would win something.
        let mut takes: Vec<(i32, Move)> = generate_legal_moves(&next)
            .into_iter()
            .filter(|m| next.piece_at(m.to).is_some())
            .map(|m| (see_capture_value(&next, m), m))
            .filter(|x| x.0 > 0)
            .collect();
        takes.sort_by_key(|x| -x.0);
        for (_, take) in takes.into_iter().take(3) {
            let bare = after(&next, take);
            let (mut reply, mut mate) = (None, false);
            let trial = Trial::run(n, |k| {
                let found = self.lab.search(&bare, k);
                (reply, mate) = (found.best, found.score >= MATE_BOUND);
                (points(found.score), base(k))
            });
            let (Some(t), Some(r)) = (trial.filter(|t| t.second.0 > t.second.1), reply) else {
                continue;
            };
            let text = format!(
                "If {}, then {}",
                san(&next, take),
                outcome(&san(&bare, r), us, t.second.0, mate)
            );
            let said = self.reasons.len();
            self.add(Kind::Taken, text, board.to_fen(), vec![mv, take, r], t);
            if self.reasons.len() > said {
                return;
            }
        }
    }

    /// What the move meets: we pass, and the opponent does its worst.
    fn meets(&mut self, board: &Board, them: &str, base: &impl Fn(u64) -> f64, n: u64) {
        let free = passed(board);
        let Some(t) = self.lab.search(&free, n).best else {
            return;
        };
        let trial = Trial::run(n, |k| (base(k), 100.0 - self.lab.play(&free, t, k).0));
        let Some(trial) = trial.filter(|t| t.second.0 > t.second.1) else {
            return;
        };
        let text = if forcing(&free, t) {
            format!("It meets {them}\u{2019}s threat of {}.", san(&free, t))
        } else {
            format!("It meets {them}\u{2019}s idea of {}.", san(&free, t))
        };
        self.add(Kind::Meets, text, free.to_fen(), vec![t], trial);
    }

    /// Why not another move, and whether there is a good one at all.
    /// Returns the best other move.
    fn others(
        &mut self,
        board: &Board,
        mv: Move,
        us: &str,
        base: &impl Fn(u64) -> f64,
        n: u64,
    ) -> Option<Move> {
        // A glance at all of them, then a proper look at those that seem best.
        let mut list: Vec<(f64, Move)> = generate_legal_moves(board)
            .into_iter()
            .filter(|&m| m != mv)
            .map(|m| (self.lab.play(board, m, n / 50).0, m))
            .collect();
        if list.is_empty() {
            self.reasons.push(Reason {
                kind: Kind::Only,
                text: "It is the only legal move.".to_string(),
                fen: board.to_fen(),
                line: Vec::new(),
                before: base(n + 1),
                after: base(n + 1),
                sure: 1.0,
                first: (base(n), base(n)),
            });
            return None;
        }
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut likely: Vec<(f64, Move)> = list
            .iter()
            .take(5)
            .map(|&(_, m)| (self.lab.play(board, m, n).0, m))
            .collect();
        likely.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut second = likely[0].1;
        let trial = Trial::run(n, |k| {
            let mut best = f64::MIN;
            for &(_, m) in likely.iter().take(2) {
                let (p, ..) = self.lab.play(board, m, k);
                if p > best {
                    (best, second) = (p, m);
                }
            }
            (base(k), best)
        });
        let said = self.reasons.len();
        if let Some(t) = trial.filter(|t| t.second.0 > t.second.1) {
            let text = format!(
                "No other move comes close. The next best, {}, leaves {us} {:.0} points of 100 instead of {:.0}.",
                san(board, second),
                t.second.1,
                t.second.0
            );
            self.add(Kind::Only, text, board.to_fen(), vec![second], t);
        }

        // One natural move that fails: first those that catch the eye.
        let eye = list.iter().map(|x| x.1).filter(|&m| forcing(board, m));
        let quiet = likely.iter().map(|x| x.1).filter(|&m| !forcing(board, m));
        let named = self.reasons.len() > said; // `second` has been dealt with
        let tries = eye.take(3).chain(quiet.take(3));
        let tries: Vec<Move> = tries.filter(|&m| !named || m != second).collect();
        for m in tries {
            let (mut reply, mut mate) = (None, false);
            let trial = Trial::run(n, |k| {
                let (p, r, score) = self.lab.play(board, m, k);
                (reply, mate) = (r, score <= -MATE_BOUND);
                (base(k), p)
            });
            let (Some(t), Some(r)) = (trial.filter(|t| t.second.0 > t.second.1), reply) else {
                continue;
            };
            let text = format!(
                "Not {}, because of {}",
                san(board, m),
                outcome(&san(&after(board, m), r), us, t.second.1, mate)
            );
            let said = self.reasons.len();
            self.add(Kind::Instead, text, board.to_fen(), vec![m, r], t);
            if self.reasons.len() > said {
                break;
            }
        }
        Some(likely[0].1)
    }

    /// Whether `m` is about as good as the explained move: here the two looks must find
    /// next to no difference.
    fn also(&mut self, board: &Board, m: Move, base: &impl Fn(u64) -> f64, n: u64) {
        let mut look = |k| (base(k), self.lab.play(board, m, k).0);
        let (first, second) = (look(n), look(LONGER * n));
        let other = san(board, m);
        let text = match second.1 {
            p if p < 10.0 => format!("{other} would be no better."),
            _ => format!("{other} would do as well."),
        };
        self.add(
            Kind::Also,
            text,
            board.to_fen(),
            vec![m],
            Trial { first, second },
        );
    }

    /// What the move relies on: take one of our own pieces off the board.
    fn relies(&mut self, board: &Board, mv: Move, name: &str, n: u64) {
        let start = self.reasons.len();
        for i in 0..64u8 {
            let sq = Square::from_index(i);
            let ours = board.piece_at(sq).filter(|p| p.color == board.stm);
            let (Some(piece), false) = (ours, sq == mv.from || self.lab.stopped()) else {
                continue;
            };
            let Some(bare) = without(board, sq).filter(|b| find(b, mv).is_some()) else {
                continue;
            };
            // A cheap look first; most pieces do not matter.
            let quick = self.lab.search(&bare, n / 10).best;
            let Some(quick) = quick.filter(|&m| m != mv) else {
                continue;
            };
            let gap = self.lab.play(&bare, quick, n / 10).0 - self.lab.play(&bare, mv, n / 10).0;
            if gap < FIRST_MARGIN {
                continue;
            }
            let mut other = None;
            let trial = Trial::run(n, |k| {
                other = self.lab.search(&bare, k).best;
                let top = other.map_or(0.0, |m| self.lab.play(&bare, m, k).0);
                (top, self.lab.play(&bare, mv, k).0)
            });
            // If the better move is only there because the piece is gone (it stood in the
            // way), that says nothing about the move being explained.
            let other = other.filter(|&m| find(board, m).is_some());
            let (Some(t), Some(m)) = (trial.filter(|t| t.second.0 > t.second.1), other) else {
                continue;
            };
            let text = format!(
                "It relies on the {} on {}. Without it, {name} would be a mistake and {} better.",
                word(piece.kind),
                square(sq),
                san(&bare, m)
            );
            self.add(Kind::Relies, text, bare.to_fen(), vec![mv], t);
        }
        self.reasons[start..].sort_by(|a, b| b.sure.total_cmp(&a.sure));
        self.reasons.truncate(start + MAX_RELIES);
    }
}

impl Answer {
    /// Lines for people.
    pub fn text(&self) -> Vec<String> {
        let us = if self.fen.contains(" w ") {
            "White"
        } else {
            "Black"
        };
        let mut lines = vec![format!(
            "{}: {:.0} points of 100 for {us}.",
            self.san, self.points
        )];
        if self.reasons.is_empty() {
            lines.push("No single reason passed the tests.".to_string());
        }
        lines.extend(self.sentences());
        lines
    }

    /// The reasons, each with its certainty.
    pub fn sentences(&self) -> Vec<String> {
        // Rounded down: never "100% sure" of something that is only likely.
        let sentence = |r: &Reason| match r.sure {
            s if s < 1.0 => format!("{} ({:.0}% sure)", r.text, (100.0 * s).floor()),
            _ => r.text.clone(),
        };
        self.reasons.iter().map(sentence).collect()
    }

    /// One line for programs, with every experiment.
    pub fn json(&self) -> String {
        let reasons: Vec<String> = self
            .reasons
            .iter()
            .map(|r| {
                let line: Vec<String> = r.line.iter().map(|m| m.to_uci()).collect();
                format!(
                    "{{\"kind\":\"{}\",\"text\":\"{}\",\"fen\":\"{}\",\"line\":\"{}\",\"before\":{:.2},\"after\":{:.2},\"sure\":{:.3},\"first\":[{:.1},{:.1}],\"forcing\":{}}}",
                    r.kind.name(),
                    r.text,
                    r.fen,
                    line.join(" "),
                    r.before,
                    r.after,
                    r.sure,
                    r.first.0,
                    r.first.1,
                    Board::from_fen(&r.fen).is_ok_and(|b| r.line.first().is_some_and(|&m| forcing(&b, m)))
                )
            })
            .collect();
        format!(
            "{{\"fen\":\"{}\",\"move\":\"{}\",\"san\":\"{}\",\"points\":{:.2},\"nodes\":{},\"reasons\":[{}]}}",
            self.fen,
            self.mv.to_uci(),
            self.san,
            self.points,
            self.nodes,
            reasons.join(",")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(fen: &str) -> Board {
        crate::magic::init();
        Board::from_fen(fen).expect("fen")
    }

    fn mv(b: &Board, uci: &str) -> Move {
        find(b, Move::from_uci(uci).expect("uci")).expect("legal")
    }

    fn ask(fen: &str, uci: Option<&str>) -> Answer {
        let b = board(fen);
        let m = uci.map(|u| mv(&b, u));
        explain(&b, m, 5_000, &[], &Arc::new(Signals::default())).expect("answer")
    }

    fn reason(a: &Answer, kind: Kind) -> Option<&Reason> {
        a.reasons.iter().find(|r| r.kind == kind)
    }

    #[test]
    fn standard_notation() {
        for (fen, uci, want) in [
            ("4k3/8/8/8/8/8/3N4/1N2K1N1 w - - 0 1", "d2f3", "Ndf3"),
            ("4k3/8/8/3N4/8/8/8/3NK3 w - - 0 1", "d5e3", "N5e3"),
            ("6k1/8/8/8/Q2Q4/8/8/Q3K3 w - - 0 1", "a4d1", "Qa4d1"),
            ("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2", "e5d6", "exd6"),
            ("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", "a7a8q", "a8=Q+"),
            ("4k2r/8/8/8/8/8/8/4K3 b k - 0 1", "e8g8", "O-O"),
            ("r3k3/8/8/8/8/8/8/4K3 b q - 0 1", "e8c8", "O-O-O"),
            ("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", "d1d8", "Rd8#"),
        ] {
            let b = board(fen);
            assert_eq!(san(&b, mv(&b, uci)), want, "{fen}");
        }
    }

    #[test]
    fn bait_is_explained() {
        // Legal's mate: White gives up the queen.
        let legal = "rn1qkbnr/ppp2p1p/3p2p1/4p3/2B1P1b1/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 0 5";
        let a = ask(legal, Some("f3e5"));
        let r = reason(&a, Kind::Taken).expect("the queen can be taken");
        assert_eq!(r.text, "If Bxd1, then Bxf7+ and mate.");
        // Nothing is on offer after an ordinary first move.
        let a = ask(crate::fen::STARTPOS_FEN, Some("e2e4"));
        assert!(reason(&a, Kind::Taken).is_none());
    }

    #[test]
    fn names_what_an_exchange_wins() {
        let says = |fen: &str, mv: &str| {
            let b = board(fen);
            wins(&b, read_move(&b, mv).expect(mv), "wins", None)
        };
        // The pawn takes a knight and is taken by the bishop.
        let knight = "r3k2r/pp1q1ppp/2nbb3/2p1p3/3pP1nN/3P2PP/PPP1NPBK/R1BQ1R2 w kq - 1 12";
        assert_eq!(says(knight, "hxg4"), ", which wins a knight for a pawn");
        // Nobody can take back; a protected pawn; a fair trade.
        assert_eq!(
            says("4k3/8/8/3r4/8/8/8/3RK3 w - - 0 1", "Rxd5"),
            ", which wins a rook"
        );
        assert_eq!(says("4k3/4p3/3p4/8/8/8/8/3RK3 w - - 0 1", "Rxd6"), "");
        assert_eq!(says("4k3/4p3/3r4/8/8/8/8/3RK3 w - - 0 1", "Rxd6"), "");
        // Two rooks against rook and pawn: the rooks cancel out.
        assert_eq!(
            says("3rk3/8/8/3p4/8/8/3R4/3RK3 w - - 0 1", "Rxd5"),
            ", which wins a pawn"
        );
        assert_eq!(says("4k3/8/8/8/8/8/8/3RK3 w - - 0 1", "Rd5"), "");
        // What has just been lost counts: a trade of rooks, then a queen for a rook.
        let back = |fen: &str| {
            let b = board(fen);
            let rook = Some(PieceKind::Rook);
            wins(&b, read_move(&b, "Rxd5").unwrap(), "wins", rook)
        };
        assert_eq!(back("4k3/8/8/3r4/8/8/8/3RK3 w - - 0 1"), "");
        assert_eq!(
            back("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1"),
            ", which wins a queen for a rook"
        );
    }

    #[test]
    fn says_when_another_move_would_do() {
        // A dead draw: nobody can get through.
        let a = ask("4k3/8/p1p1p1p1/P1P1P1P1/8/8/8/4K3 w - - 0 1", None);
        let [r] = &a.reasons[..] else {
            panic!("one answer: {:?}", a.text());
        };
        assert_eq!(r.kind, Kind::Also);
        assert!(r.text.ends_with(" would do as well."), "{}", r.text);
        // Lost either way.
        let a = ask("7k/8/8/8/8/8/1QR5/K7 b - - 0 1", None);
        assert!(reason(&a, Kind::Also).is_some_and(|r| r.text.ends_with(" would be no better.")));
    }

    #[test]
    fn gives_only_the_wanted_kinds() {
        let b = board("r1bqkb1r/pppp1ppp/2n2n2/4p1N1/2B1P3/8/PPPP1PPP/RNBQK2R b KQkq - 5 4");
        let signals = Arc::new(Signals::default());
        let a = explain(&b, None, 5_000, &[Kind::Threat, Kind::Meets], &signals).expect("answer");
        let kinds: Vec<Kind> = a.reasons.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [Kind::Threat, Kind::Meets]);
        // A sound move, asked only whether it is a mistake.
        let a = explain(&b, Move::from_uci("d7d5"), 5_000, &[Kind::Better], &signals);
        assert!(a.expect("answer").reasons.is_empty());
    }

    #[test]
    fn values_positions() {
        let signals = Arc::new(Signals::default());
        let look = |fen: &str| value(&board(fen), 5_000, &signals);
        let (best, points) = look("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1");
        assert_eq!(
            (best.map(|m| m.to_uci()).as_deref(), points),
            (Some("d1d8"), 100.0)
        );
        // Checkmated, and stalemated.
        assert_eq!(look("3R2k1/5ppp/8/8/8/8/5PPP/6K1 b - - 1 1"), (None, 0.0));
        let (best, points) = look("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");
        assert!(best.is_none() && (points - 50.0).abs() < 1e-9);
    }

    #[test]
    fn reads_moves_in_both_notations() {
        let b = board("r3k2r/1P6/8/8/8/8/8/R3K2R w KQkq - 0 1");
        for (text, uci) in [
            ("e1g1", "e1g1"),
            ("O-O", "e1g1"),
            ("0-0-0", "e1c1"),
            ("Rxa8", "a1a8"),
            ("Rxa8+", "a1a8"),
            ("bxa8=Q+", "b7a8q"),
            ("bxa8N", "b7a8n"),
        ] {
            assert_eq!(read_move(&b, text), Some(mv(&b, uci)), "{text}");
        }
        for text in ["", "Nf3", "e2e4", "O", "axb8"] {
            assert_eq!(read_move(&b, text), None, "{text}");
        }
    }

    #[test]
    fn pinned_piece_needs_no_file_in_notation() {
        // Both knights reach c3, but the one on e2 is pinned.
        let b = board("4r1k1/8/8/8/8/8/4N3/1N2K3 w - - 0 1");
        assert_eq!(san(&b, mv(&b, "b1c3")), "Nc3");
    }

    #[test]
    fn removing_a_piece_keeps_the_position_legal() {
        let b = board("r3k2r/8/8/8/8/8/4B3/R3K2R w KQkq - 0 1");
        let at = |f, r| Square::new(f, r);
        assert!(without(&b, at(4, 0)).is_none(), "kings stay");
        assert!(without(&b, at(0, 5)).is_none(), "empty square");
        let bare = without(&b, at(7, 0)).expect("legal");
        assert_eq!(bare.to_fen().split(' ').nth(2), Some("Qkq"));
        assert_eq!(bare.hash, bare.compute_hash());
        // Taking this bishop away would leave Black in check with White to move.
        let b = board("4k3/8/8/8/4b3/8/4R3/4K3 w - - 0 1");
        assert!(without(&b, at(4, 3)).is_none());
    }

    #[test]
    fn points_are_symmetric_and_bounded() {
        assert!((points(0) - 50.0).abs() < 1e-9);
        for s in [15, 160, 700, MATE_SCORE - 3] {
            assert!((points(s) + points(-s) - 100.0).abs() < 1e-9);
            assert!(points(s) > 50.0 && points(s) <= 100.0);
        }
    }

    #[test]
    fn mate_is_said_plainly() {
        let a = ask("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", None);
        assert_eq!(a.san, "Rd8#");
        assert_eq!(
            reason(&a, Kind::Mate).map(|r| r.text.as_str()),
            Some("It is checkmate.")
        );
        // Kc7 and then the rook gives mate on the a-file.
        let a = ask("k7/8/2K5/8/8/8/8/1R6 w - - 0 1", None);
        assert_eq!(
            reason(&a, Kind::Mate).map(|r| r.text.as_str()),
            Some("It forces mate in 2.")
        );
    }

    #[test]
    fn meets_the_threat_of_mate() {
        // White threatens Qxf7 mate.
        let a = ask(
            "r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3",
            Some("g7g6"),
        );
        let r = reason(&a, Kind::Meets).expect("the threat is there");
        assert!(r.text.contains("Qxf7#"), "{}", r.text);
        assert!(r.before - r.after >= 10.0);
        assert!(reason(&a, Kind::Threat).is_some_and(|r| r.text.contains("gxh5")));
    }

    #[test]
    fn a_mistake_is_called_one() {
        // Ignoring the threat of mate in one.
        let a = ask(
            "r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3",
            Some("a7a6"),
        );
        assert!(reason(&a, Kind::Better).is_some());
        let r = reason(&a, Kind::Allows).expect("punished");
        assert_eq!(r.text, "It allows Qxf7#.");
        assert_eq!(r.line.len(), 2);
    }

    #[test]
    fn every_experiment_can_be_repeated() {
        for fen in [
            "r1bqkb1r/pppp1ppp/2n2n2/4p1N1/2B1P3/8/PPPP1PPP/RNBQK2R b KQkq - 5 4",
            "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQK2R b KQkq - 0 5",
            "8/8/8/4k3/8/4K3/4P3/8 w - - 0 1",
        ] {
            for r in &ask(fen, None).reasons {
                let mut b = board(&r.fen);
                for &m in &r.line {
                    let m = find(&b, m).expect("legal in the position given");
                    b.make_move(m);
                }
            }
        }
    }

    #[test]
    fn same_question_same_answer() {
        let fen = "r1bqkb1r/pppp1ppp/2n2n2/4p1N1/2B1P3/8/PPPP1PPP/RNBQK2R b KQkq - 5 4";
        assert_eq!(ask(fen, None).json(), ask(fen, None).json());
    }

    #[test]
    fn no_answer_without_a_legal_move_or_after_stop() {
        let signals = Arc::new(Signals::default());
        let mated = board("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3");
        assert!(explain(&mated, None, 5_000, &[], &signals).is_none());
        let b = board(crate::fen::STARTPOS_FEN);
        assert!(explain(&b, Move::from_uci("e2e5"), 5_000, &[], &signals).is_none());
        signals.stop.store(true, Relaxed);
        assert!(explain(&b, None, 5_000, &[], &signals).is_none());
    }
}
