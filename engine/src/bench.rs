//! `labzero bench`: a fixed amount of work. The node count is the same for every
//! build of the same source, and the speed tells testers how fast a machine is.

use std::time::Instant;

use crate::board::Board;
use crate::search::{SearchLimits, Searcher};

pub const DEPTH: u32 = 13;

/// Positions from openings to endings.
const POSITIONS: [&str; 24] = [
    "rnbq1rk1/ppppb1pp/4p3/5p2/2PPn3/2N2NP1/PP2PPBP/R1BQK2R w KQ - 0 1",
    "r2qkb1r/ppp2ppp/2n1pn2/2Pp1b2/3P1B2/2N1P3/PP3PPP/R2QKBNR b KQkq - 0 1",
    "r1bqkbnr/pp2pp1p/2np2p1/2p5/2B1PP2/2N2N2/PPPP2PP/R1BQK2R b KQkq - 0 1",
    "r3qrk1/pb3p1p/1pn1p1pP/4P3/1b2pP2/4B3/PPPN2P1/1K1RQB1R b - - 0 1",
    "r1b1k2r/p3bppp/1pnqpn2/8/3P4/P1NBBN2/1P3PPP/R2QK2R w KQkq - 0 1",
    "r1b1k2r/1p2bpp1/pq1ppn1p/8/4PP1B/2N2Q2/PPPR2PP/2K2B1R b kq - 0 1",
    "r2q1Nk1/1p6/3p3p/pPpP1p2/n2bp3/4R1PP/2P2PB1/4RQ1K b - - 0 1",
    "r1r3k1/pp1q1pbp/2n3p1/3Pp3/4P3/BN1Q4/P4PPP/2R2RK1 b - - 0 1",
    "1r2r1k1/1npb1pp1/1p1p4/p2P3p/P1PB3P/3B4/2PK1PP1/RR6 w - - 0 1",
    "r7/3nkppp/pr2p3/3b4/8/1P3PN1/P3B1PP/2R2R1K w - - 0 1",
    "3r4/1p2kppp/1N2bn2/4p3/8/P2nN1P1/1P3PBP/1R5K b - - 0 1",
    "3n2k1/1b3pp1/pp2p2p/4N3/P1Pb1B2/6NP/1P3PP1/6K1 w - - 0 1",
    "8/p3k3/1p6/1r2ppb1/6p1/P1P3P1/1PR1KP2/5N2 b - - 0 1",
    "5r1k/6p1/ppR3p1/8/4p3/8/PP1r1PPP/4R1K1 w - - 0 1",
    "4B2k/6b1/6p1/4p2p/p5q1/P3P1P1/5P1P/B4RK1 b - - 0 1",
    "8/k7/1p6/8/p4P2/P2n4/KPq4p/3R3Q w - - 0 1",
    "8/7k/ppR5/6pp/1r5P/1P3PK1/P7/8 b - - 0 1",
    "2r5/p4r2/2p5/7k/3P4/5pPQ/PP6/2K5 b - - 0 1",
    "8/7k/2Kp4/1P1rb3/7p/8/4R3/6B1 b - - 0 1",
    "8/6k1/8/4P2P/p4K2/P7/2b3r1/2R5 w - - 0 1",
    "3KQ1r1/7p/4q2r/8/6k1/3R4/5R2/8 w - - 0 1",
    "R7/P5k1/8/6P1/8/r4K2/8/8 w - - 0 1",
    "8/6R1/8/8/2p2P2/2k2K2/8/4r3 b - - 0 1",
    "8/2P1K3/3n2p1/3k4/5P2/8/8/8 b - - 0 1",
];

/// Search every position to `depth` with one thread; returns the nodes searched.
pub fn run(depth: u32) -> u64 {
    let mut total = 0;
    for fen in POSITIONS {
        let board = Board::from_fen(fen).expect("bench position");
        let mut searcher = Searcher::standalone(16);
        total += searcher
            .think(&board, SearchLimits::fixed(depth), None)
            .nodes;
    }
    total
}

/// Run and print in the form testing tools read: `<nodes> nodes <speed> nps`.
pub fn print(depth: u32) {
    let start = Instant::now();
    let nodes = run(depth);
    let nps = nodes as f64 / start.elapsed().as_secs_f64().max(1e-6);
    println!("{nodes} nodes {nps:.0} nps");
}

#[cfg(test)]
mod tests {
    #[test]
    fn same_work_every_time() {
        let nodes = super::run(5);
        assert!(nodes > 1_000);
        assert_eq!(nodes, super::run(5));
    }
}
