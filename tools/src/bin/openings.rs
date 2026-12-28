//! Print opening positions reached by random legal moves, one FEN per line.
//! Usage: openings <count> <plies> <seed>. Filter them with an engine later.

use labzero::board::Board;
use labzero::movegen::generate_legal_moves;

fn main() {
    let a: Vec<u64> = std::env::args()
        .skip(1)
        .map(|v| v.parse().unwrap())
        .collect();
    let mut seed = a[2] | 1;
    let mut out = 0;
    while out < a[0] {
        let mut b = Board::default();
        for _ in 0..a[1] {
            let m = generate_legal_moves(&b);
            if m.is_empty() {
                break;
            }
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            b.make_move(m[(seed >> 20) as usize % m.len()]);
        }
        if !generate_legal_moves(&b).is_empty() {
            println!("{}", b.to_fen());
            out += 1;
        }
    }
}
