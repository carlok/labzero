//! Whole self-play games in a file, about eight bytes for each training position.
//!
//! File: `LZG1`, u16 generation, u64 fingerprint of the network that played, then
//! blocks: u32 length in bytes, u32 number of training positions, games. Game: u16
//! number of moves, u8 result, u8 length of the FEN, the FEN, then a u16 move and an
//! i16 score for each move. Numbers are little-endian.
//!
//! Which positions are good for training is decided when a game is read, so it can
//! change without new games. A block is written in one go: if a machine stops in the
//! middle, only the last block is lost, and readers leave it out.

use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom, Write};

use labzero::board::Board;
use labzero::mov::{Move, MoveKind};
use labzero::piece::PieceKind;
use labzero::search::MATE_BOUND;
use labzero::square::Square;

use crate::{record, RECORD};

const MAGIC: &[u8; 4] = b"LZG1";
const HEADER: u64 = 14;
/// Blocks of this size hold roughly 8,000 positions.
const BLOCK: usize = 1 << 16;
/// Added to the result when the game began from a position people had played.
const REAL: u8 = 4;

const KINDS: [(MoveKind, Option<PieceKind>); 9] = [
    (MoveKind::Quiet, None),
    (MoveKind::DoublePush, None),
    (MoveKind::Capture, None),
    (MoveKind::Castle, None),
    (MoveKind::EnPassant, None),
    (MoveKind::Promotion, Some(PieceKind::Knight)),
    (MoveKind::Promotion, Some(PieceKind::Bishop)),
    (MoveKind::Promotion, Some(PieceKind::Rook)),
    (MoveKind::Promotion, Some(PieceKind::Queen)),
];

fn pack(m: Move) -> u16 {
    let kind = KINDS.iter().position(|&k| k == (m.kind, m.promotion));
    let kind = kind.expect("a legal move") as u16;
    u16::from(m.from.0) | u16::from(m.to.0) << 6 | kind << 12
}

fn unpack(m: u16) -> Option<Move> {
    let &(kind, promotion) = KINDS.get(usize::from(m >> 12))?;
    let (from, to) = (Square((m & 63) as u8), Square((m >> 6 & 63) as u8));
    Some(Move {
        from,
        to,
        promotion,
        kind,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub start: String,
    /// Each move with the score its search found, seen by the side that moved.
    pub moves: Vec<(Move, i16)>,
    /// 0 for Black, 1 for a draw, 2 for White.
    pub result: u8,
    pub from_real: bool,
}

impl Game {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend((self.moves.len() as u16).to_le_bytes());
        out.push(self.result + if self.from_real { REAL } else { 0 });
        out.push(self.start.len() as u8);
        out.extend(self.start.as_bytes());
        for &(m, score) in &self.moves {
            out.extend(pack(m).to_le_bytes());
            out.extend(score.to_le_bytes());
        }
    }

    /// The first game in `bytes`, which then begins after it.
    fn read(bytes: &mut &[u8]) -> Option<Game> {
        let head = bytes.split_off(..4)?;
        let start = bytes.split_off(..usize::from(head[3]))?;
        let n = usize::from(u16::from_le_bytes([head[0], head[1]]));
        let moves = bytes.split_off(..4 * n)?.chunks(4).map(|m| {
            let score = i16::from_le_bytes([m[2], m[3]]);
            Some((unpack(u16::from_le_bytes([m[0], m[1]]))?, score))
        });
        Some(Game {
            start: String::from_utf8(start.to_vec()).ok()?,
            moves: moves.collect::<Option<_>>()?,
            result: head[2] & 3,
            from_real: head[2] & REAL != 0,
        })
    }

    /// The training positions: quiet move, no check, no mate in sight.
    pub fn records(&self) -> Vec<[u8; RECORD]> {
        let mut board = Board::from_fen(&self.start).expect("a starting position");
        let mut out = Vec::new();
        for &(m, score) in &self.moves {
            if matches!(
                m.kind,
                MoveKind::Quiet | MoveKind::DoublePush | MoveKind::Castle
            ) && !board.in_check(board.stm)
                && i32::from(score).abs() < MATE_BOUND
            {
                let white = board.stm.index() == 0;
                let result = if white { self.result } else { 2 - self.result };
                out.extend(record(&board, score.clamp(-3000, 3000), result));
            }
            board.make_move(m);
        }
        out
    }
}

/// Tells networks apart (FNV-1a, 64 bits). Every games file names its network.
pub fn fingerprint(network: &[u8]) -> u64 {
    network.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
    })
}

pub struct GameWriter<W: Write> {
    out: W,
    block: Vec<u8>,
    positions: u32,
}

impl<W: Write> GameWriter<W> {
    pub fn new(mut out: W, generation: u16, network: u64) -> Result<Self> {
        out.write_all(MAGIC)?;
        out.write_all(&generation.to_le_bytes())?;
        out.write_all(&network.to_le_bytes())?;
        Ok(Self {
            out,
            block: Vec::new(),
            positions: 0,
        })
    }

    /// Returns how many training positions the game has.
    pub fn add(&mut self, game: &Game) -> Result<usize> {
        let n = game.records().len();
        game.write(&mut self.block);
        self.positions += n as u32;
        if self.block.len() >= BLOCK {
            self.finish()?;
        }
        Ok(n)
    }

    /// Writes what is still waiting.
    pub fn finish(&mut self) -> Result<()> {
        if !self.block.is_empty() {
            let mut b = (self.block.len() as u32).to_le_bytes().to_vec();
            b.extend(self.positions.to_le_bytes());
            b.append(&mut self.block);
            self.out.write_all(&b)?;
            self.positions = 0;
        }
        Ok(())
    }
}

/// Where a block is, and how many training positions it has.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    at: u64,
    bytes: u32,
    pub positions: u32,
}

#[derive(Debug)]
pub struct GameFile {
    pub path: String,
    pub generation: u16,
    pub network: u64,
    pub blocks: Vec<Block>,
}

impl GameFile {
    pub fn open(path: &str) -> Result<Self> {
        let mut f = File::open(path)?;
        let size = f.metadata()?.len();
        let mut head = [0; HEADER as usize];
        if size < HEADER || f.read_exact(&mut head).is_err() || head[..4] != *MAGIC {
            let what = format!("{path} does not hold LabZero's own games");
            return Err(Error::new(ErrorKind::InvalidData, what));
        }
        let mut blocks = Vec::new();
        let mut at = HEADER;
        while at + 8 <= size {
            let mut b = [0; 8];
            f.seek(SeekFrom::Start(at))?;
            f.read_exact(&mut b)?;
            let [bytes, positions] =
                [0, 4].map(|i| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]));
            at += 8 + u64::from(bytes);
            if at > size {
                break;
            }
            blocks.push(Block {
                at: at - u64::from(bytes),
                bytes,
                positions,
            });
        }
        Ok(Self {
            path: path.to_string(),
            generation: u16::from_le_bytes([head[4], head[5]]),
            network: u64::from_le_bytes(head[6..].try_into().expect("eight bytes")),
            blocks,
        })
    }

    pub fn games(&self, block: &Block) -> Result<Vec<Game>> {
        let mut f = File::open(&self.path)?;
        f.seek(SeekFrom::Start(block.at))?;
        let mut bytes = vec![0; block.bytes as usize];
        f.read_exact(&mut bytes)?;
        let mut rest = &bytes[..];
        let mut games = Vec::new();
        while !rest.is_empty() {
            let damaged = || Error::new(ErrorKind::InvalidData, format!("{}: damaged", self.path));
            games.push(Game::read(&mut rest).ok_or_else(damaged)?);
        }
        Ok(games)
    }
}
