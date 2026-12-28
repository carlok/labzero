//! Convert evaluated positions (JSON lines with `fen`, `cp`, `mate`,
//! `best_move`) into fixed-size training records, keeping quiet positions only.
//!
//! The record layout is documented in `labzero_tools::record`.

use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};

use labzero::board::Board;
use labzero::square::Square;
use labzero_tools::{record, NO_RESULT};

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let pat = format!("\"{name}\":");
    let start = line.find(&pat)? + pat.len();
    let rest = &line[start..];
    if let Some(quoted) = rest.strip_prefix('"') {
        quoted.split('"').next()
    } else {
        rest.split([',', '}']).next()
    }
}

fn square(s: &str) -> Option<Square> {
    let b = s.as_bytes();
    (b.len() >= 2 && (b'a'..=b'h').contains(&b[0]) && (b'1'..=b'8').contains(&b[1]))
        .then(|| Square::new(b[0] - b'a', b[1] - b'1'))
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (input, output) = (&args[1], &args[2]);
    let (shard, shards): (usize, usize) = (args[3].parse().unwrap(), args[4].parse().unwrap());
    let mut out = BufWriter::with_capacity(1 << 20, File::create(output)?);
    let (mut seen, mut kept) = (0u64, 0u64);
    for (i, line) in BufReader::with_capacity(1 << 20, File::open(input)?)
        .lines()
        .enumerate()
    {
        if i % shards != shard {
            continue;
        }
        let line = line?;
        seen += 1;
        let (Some(fen), Some(best)) = (field(&line, "fen"), field(&line, "best_move")) else {
            continue;
        };
        let Ok(board) = Board::from_fen(fen) else {
            continue;
        };
        let cp = match field(&line, "cp").and_then(|v| v.parse::<f32>().ok()) {
            Some(cp) => cp.clamp(-3000.0, 3000.0) as i16,
            None => continue,
        };
        if best.len() != 4 || board.in_check(board.stm) {
            continue;
        }
        let (Some(from), Some(to)) = (square(&best[..2]), square(&best[2..])) else {
            continue;
        };
        // Skip tactical positions: the search resolves those before evaluating.
        let captures = board.piece_at(to).is_some_and(|p| p.color != board.stm);
        let pawn_diagonal = from.file() != to.file()
            && board
                .piece_at(from)
                .is_some_and(|p| p.kind == labzero::piece::PieceKind::Pawn);
        if captures || pawn_diagonal {
            continue;
        }
        let Some(rec) = record(&board, cp, NO_RESULT) else {
            continue;
        };
        out.write_all(&rec)?;
        kept += 1;
    }
    eprintln!("shard {shard}: read {seen}, kept {kept}");
    out.flush()
}
