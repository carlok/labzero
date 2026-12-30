//! LabZero in a web page. The page writes a question into memory from `space`,
//! calls `why`, and reads the answer (`answer_len` bytes of JSON) from the
//! address that `why` returns. See `site/why.js`.

use std::cell::RefCell;
use std::sync::Arc;

use labzero::board::Board;
use labzero::time::Signals;
use labzero::uci::parse_position;
use labzero::why::{read_move, san, Kind};

thread_local! {
    static QUESTION: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ANSWER: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Room for a question of `len` bytes. Valid until the next call.
#[no_mangle]
pub extern "C" fn space(len: usize) -> *mut u8 {
    QUESTION.with_borrow_mut(|q| {
        *q = vec![0; len.min(10_000)];
        q.as_mut_ptr()
    })
}

/// Explain a move. The question is `startpos` or a FEN, then possibly ` moves ` and the
/// moves so far, then possibly `|` and the move to explain; without it, the best move is
/// explained. After another `|` may follow the kinds of reasons to look for, such as
/// `threat meets`; without them, all. Moves are written as `e7e5` or `e5`. The answer is
/// `null` when there is nothing to explain.
#[no_mangle]
pub extern "C" fn why(nodes: u32) -> *const u8 {
    answer(|question| explain(question, nodes.into()))
}

/// The value of a position (a question as above, without `|`): points of 100 for the side
/// to move, and the best move if the game is not over.
#[no_mangle]
pub extern "C" fn value(nodes: u32) -> *const u8 {
    answer(|question| evaluate(question, nodes.into()))
}

#[no_mangle]
pub extern "C" fn answer_len() -> usize {
    ANSWER.with_borrow(String::len)
}

fn answer(work: impl Fn(&str) -> Option<String>) -> *const u8 {
    let question = QUESTION.with_borrow(|q| String::from_utf8_lossy(q).into_owned());
    let answer = work(&question).unwrap_or_else(|| "null".into());
    ANSWER.with_borrow_mut(|a| {
        *a = answer;
        a.as_ptr()
    })
}

fn position(text: &str) -> Option<Board> {
    labzero::magic::init();
    let (start, moves) = text.split_once(" moves ").unwrap_or((text, ""));
    let mut board = parse_position(start).ok()?;
    if !board.is_playable() {
        return None;
    }
    for text in moves.split_whitespace() {
        let mv = read_move(&board, text)?;
        board.make_move(mv);
    }
    Some(board)
}

fn evaluate(question: &str, nodes: u64) -> Option<String> {
    let board = position(question)?;
    let (best, points) = labzero::why::value(&board, nodes, &Arc::new(Signals::default()));
    let best = best.map_or("null".into(), |m| format!("\"{}\"", san(&board, m)));
    let fen = board.to_fen();
    Some(format!(
        "{{\"fen\":\"{fen}\",\"best\":{best},\"points\":{points:.2}}}"
    ))
}

fn explain(question: &str, nodes: u64) -> Option<String> {
    let mut parts = question.split('|');
    let board = position(parts.next()?)?;
    let (mv, kinds) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut wanted = Kind::ALL.to_vec();
    wanted.retain(|k| kinds.is_empty() || kinds.split(' ').any(|name| name == k.name()));
    let mv = match mv {
        "" => None,
        m => Some(read_move(&board, m)?),
    };
    labzero::why::explain(&board, mv, nodes, &wanted, &Arc::new(Signals::default()))
        .map(|a| a.json())
}

#[cfg(test)]
mod tests {
    use super::{evaluate, explain};

    #[test]
    fn answers_and_refuses() {
        let mate = "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1";
        let a = explain(mate, 2_000).expect("answer");
        assert!(a.contains("\"san\":\"Rd8#\""), "{a}");
        let blunder = "r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3|a7a6";
        assert!(explain(blunder, 2_000).is_some_and(|a| a.contains("It allows Qxf7#.")));
        assert!(explain("startpos moves e2e4 e7e5|Nf3", 2_000).is_some_and(|a| a.contains("Nf3")));
        let one = explain(&format!("{mate}||threat"), 2_000).expect("answer");
        assert!(one.contains("\"reasons\":[]"), "{one}");
        let game = "startpos moves e4 e5 Bc4 Nc6 Qh5 Nf6";
        let value = evaluate(game, 2_000).expect("value");
        assert!(
            value.contains("\"best\":\"Qxf7#\",\"points\":100.00"),
            "{value}"
        );
        let over = evaluate(&format!("{game} Qxf7#"), 2_000).expect("value");
        assert!(over.contains("\"best\":null,\"points\":0.00"), "{over}");
        assert!(evaluate("startpos moves e4 e4", 2_000).is_none());
        for bad in [
            "",
            "nonsense",
            "8/8/8/8/8/8/8/8 w - - 0 1",
            "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1|d1a8",
            "3Rk3/8/8/8/8/8/8/4K3 w - - 0 1",
        ] {
            assert!(explain(bad, 2_000).is_none(), "{bad}");
        }
    }
}
