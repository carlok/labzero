//! Original attack tables for LabZero.
//!
//! Leaper attacks (knight, king, pawn) are precomputed lookup tables. Slider
//! attacks (bishop, rook, queen) use plain-magic multiply-shift bitboards whose
//! multipliers in `MAGICS` were found by the seeded search in this file's tests,
//! so none are taken from another engine; `stored_magics_come_from_our_search`
//! repeats that search. The search takes seconds, too long for every start.

use std::sync::LazyLock;

use crate::color::Color;
use crate::square::{Bitboard, Square};

const BISHOP_DIRS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
const ROOK_DIRS: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Slider attacks for `sq` given `occ`, by walking rays until a blocker. Used
/// only to build the magic tables (cold path).
fn ray_attacks(sq: usize, occ: u64, dirs: &[(i8, i8)]) -> u64 {
    let mut attacks = 0u64;
    let f0 = (sq % 8) as i8;
    let r0 = (sq / 8) as i8;
    for &(df, dr) in dirs {
        let mut f = f0 + df;
        let mut r = r0 + dr;
        while (0..8).contains(&f) && (0..8).contains(&r) {
            let s = (r * 8 + f) as u64;
            attacks |= 1u64 << s;
            if occ & (1u64 << s) != 0 {
                break;
            }
            f += df;
            r += dr;
        }
    }
    attacks
}

/// Relevant-occupancy mask: ray squares excluding the far edge square of each
/// direction (a blocker on the edge cannot change what lies beyond it).
fn slider_mask(sq: usize, dirs: &[(i8, i8)]) -> u64 {
    let mut mask = 0u64;
    let f0 = (sq % 8) as i8;
    let r0 = (sq / 8) as i8;
    for &(df, dr) in dirs {
        let mut f = f0 + df;
        let mut r = r0 + dr;
        while (0..8).contains(&f) && (0..8).contains(&r) {
            let nf = f + df;
            let nr = r + dr;
            if !(0..8).contains(&nf) || !(0..8).contains(&nr) {
                break;
            }
            mask |= 1u64 << (r * 8 + f) as u64;
            f += df;
            r += dr;
        }
    }
    mask
}

/// Deterministic xorshift64 PRNG used only for magic search.
#[cfg(test)]
struct XorShift(u64);

#[cfg(test)]
impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Sparse candidate: ANDing three draws yields few set bits, which makes
    /// good magic multipliers far more often than dense values.
    fn sparse(&mut self) -> u64 {
        self.next() & self.next() & self.next()
    }
}

struct SquareMagic {
    mask: u64,
    magic: u64,
    shift: u32,
    attacks: Vec<u64>,
}

impl SquareMagic {
    #[inline(always)]
    fn lookup(&self, occ: u64) -> u64 {
        let idx = ((occ & self.mask).wrapping_mul(self.magic) >> self.shift) as usize;
        self.attacks[idx]
    }
}

/// Enumerate every subset of `mask` via the carry-rippler trick.
fn occupancy_subsets(mask: u64) -> Vec<u64> {
    let mut subsets = Vec::with_capacity(1 << mask.count_ones());
    let mut sub = 0u64;
    loop {
        subsets.push(sub);
        sub = sub.wrapping_sub(mask) & mask;
        if sub == 0 {
            break;
        }
    }
    subsets
}

fn build_square_magic(sq: usize, dirs: &[(i8, i8)], magic: u64) -> SquareMagic {
    let mask = slider_mask(sq, dirs);
    let shift = 64 - mask.count_ones();
    // Unused slots stay u64::MAX; harmless since they are never indexed.
    let mut attacks = vec![u64::MAX; 1 << mask.count_ones()];
    for occ in occupancy_subsets(mask) {
        attacks[(occ.wrapping_mul(magic) >> shift) as usize] = ray_attacks(sq, occ, dirs);
    }
    SquareMagic {
        mask,
        magic,
        shift,
        attacks,
    }
}

/// A multiplier that sends no two occupancies with different attacks to the
/// same slot.
#[cfg(test)]
fn find_magic(sq: usize, dirs: &[(i8, i8)], rng: &mut XorShift) -> u64 {
    let mask = slider_mask(sq, dirs);
    let shift = 64 - mask.count_ones();
    let subsets = occupancy_subsets(mask);
    let refs: Vec<u64> = subsets.iter().map(|&o| ray_attacks(sq, o, dirs)).collect();
    let mut table = vec![u64::MAX; subsets.len()];
    loop {
        let magic = rng.sparse();
        // Reject candidates that scatter the top bits poorly.
        if mask.wrapping_mul(magic) & 0xFF00_0000_0000_0000 == 0 {
            continue;
        }
        table.fill(u64::MAX);
        let fits = subsets.iter().zip(&refs).all(|(&occ, &attacks)| {
            let slot = &mut table[(occ.wrapping_mul(magic) >> shift) as usize];
            let free = *slot == u64::MAX;
            if free {
                *slot = attacks;
            }
            free || *slot == attacks
        });
        if fits {
            return magic;
        }
    }
}

fn knight_table() -> [u64; 64] {
    const OFFSETS: [(i8, i8); 8] = [
        (1, 2),
        (2, 1),
        (2, -1),
        (1, -2),
        (-1, -2),
        (-2, -1),
        (-2, 1),
        (-1, 2),
    ];
    let mut table = [0u64; 64];
    for (sq, slot) in table.iter_mut().enumerate() {
        let f0 = (sq % 8) as i8;
        let r0 = (sq / 8) as i8;
        for (df, dr) in OFFSETS {
            let f = f0 + df;
            let r = r0 + dr;
            if (0..8).contains(&f) && (0..8).contains(&r) {
                *slot |= 1u64 << (r * 8 + f) as u64;
            }
        }
    }
    table
}

fn king_table() -> [u64; 64] {
    let mut table = [0u64; 64];
    for (sq, slot) in table.iter_mut().enumerate() {
        let f0 = (sq % 8) as i8;
        let r0 = (sq / 8) as i8;
        for df in -1i8..=1 {
            for dr in -1i8..=1 {
                if df == 0 && dr == 0 {
                    continue;
                }
                let f = f0 + df;
                let r = r0 + dr;
                if (0..8).contains(&f) && (0..8).contains(&r) {
                    *slot |= 1u64 << (r * 8 + f) as u64;
                }
            }
        }
    }
    table
}

fn pawn_table() -> [[u64; 64]; 2] {
    let mut table = [[0u64; 64]; 2];
    for (color, side) in table.iter_mut().enumerate() {
        let dr: i8 = if color == 0 { 1 } else { -1 };
        for (sq, slot) in side.iter_mut().enumerate() {
            let f0 = (sq % 8) as i8;
            let r0 = (sq / 8) as i8;
            for df in [-1i8, 1] {
                let f = f0 + df;
                let r = r0 + dr;
                if (0..8).contains(&f) && (0..8).contains(&r) {
                    *slot |= 1u64 << (r * 8 + f) as u64;
                }
            }
        }
    }
    table
}

struct Tables {
    knight: [u64; 64],
    king: [u64; 64],
    pawn: [[u64; 64]; 2],
    bishop: Vec<SquareMagic>,
    rook: Vec<SquareMagic>,
    /// Squares strictly between two aligned squares.
    between: Vec<[u64; 64]>,
    /// The whole line through two aligned squares.
    line: Vec<[u64; 64]>,
}

/// Build the attack tables now instead of on first use, which would otherwise
/// be charged to the clock of the first move.
pub fn init() {
    LazyLock::force(&TABLES);
}

fn line_tables() -> (Vec<[u64; 64]>, Vec<[u64; 64]>) {
    let mut between = vec![[0u64; 64]; 64];
    let mut line = vec![[0u64; 64]; 64];
    for a in 0..64usize {
        for b in 0..64usize {
            for dirs in [&BISHOP_DIRS, &ROOK_DIRS] {
                let (abit, bbit) = (1u64 << a, 1u64 << b);
                if a != b && ray_attacks(a, 0, dirs) & bbit != 0 {
                    between[a][b] = ray_attacks(a, bbit, dirs) & ray_attacks(b, abit, dirs);
                    line[a][b] = (ray_attacks(a, 0, dirs) & ray_attacks(b, 0, dirs)) | abit | bbit;
                }
            }
        }
    }
    (between, line)
}

#[inline(always)]
pub fn between(a: Square, b: Square) -> Bitboard {
    TABLES.between[(a.0 & 63) as usize][(b.0 & 63) as usize]
}

#[inline(always)]
pub fn line(a: Square, b: Square) -> Bitboard {
    TABLES.line[(a.0 & 63) as usize][(b.0 & 63) as usize]
}

/// Multipliers for bishops and rooks, by square.
#[rustfmt::skip]
const MAGICS: [[u64; 64]; 2] = [
    [
        0x0820_a004_0042_8020, 0x4110_2600_8102_0600, 0x4870_0080_8101_0140, 0x2394_1146_0004_0000,
        0x0002_0a10_0040_0404, 0x2410_8630_4120_0060, 0x0040_8190_0921_1100, 0x0000_1048_2804_1004,
        0x8008_2420_2284_0f00, 0x0000_4c01_0202_1200, 0x0000_1404_1482_0882, 0x2308_8404_3280_18c4,
        0x1440_0606_1004_c600, 0x3000_0208_2444_0010, 0x4800_0a10_8404_4000, 0x0004_8042_0221_2004,
        0x0a22_4004_602c_0111, 0x0007_2088_1004_0088, 0x8204_8010_0508_1100, 0x2018_2044_0400_1046,
        0x0004_0060_80a0_0040, 0x000a_4102_0310_0300, 0x0000_c800_8a10_1000, 0x4083_0102_2401_0480,
        0x0205_6020_4002_0404, 0x0068_0400_2004_0180, 0x0228_0400_9200_2200, 0x0104_0800_1122_00c0,
        0x8405_0010_1100_4008, 0x4308_0120_0200_9c00, 0x0680_8082_040c_0400, 0xa004_00c0_0280_4400,
        0x2110_3008_c291_120b, 0x0008_0248_0802_1802, 0x0020_3090_0002_0402, 0x8808_8200_8108_0080,
        0x2421_0104_0002_0020, 0x001a_8101_0002_0080, 0x0884_0c01_8a04_2290, 0x0008_0050_4000_8200,
        0xc401_1002_9200_2002, 0x0420_4202_1180_6000, 0x1012_10c0_2820_1000, 0x0100_0020_1102_0804,
        0x0400_4090_0882_0300, 0x0820_0400_8420_0200, 0x0020_142c_4088_3040, 0x1010_0411_8080_8130,
        0x2228_a403_2010_1000, 0x4c60_2202_1024_0824, 0x0038_8215_0888_0440, 0x4110_0140_6088_0030,
        0x4080_2040_8282_0022, 0x4000_4008_1901_0000, 0x81a0_222a_0805_3002, 0xa009_0809_2442_0100,
        0x0248_c048_0821_1000, 0x0040_0a02_0501_0860, 0x4000_0028_8404_0900, 0x0101_a000_4084_0400,
        0x0220_0058_4048_2210, 0x3000_0120_0444_0822, 0x1000_a028_5200_8421, 0x0010_4110_0c10_8026,
    ],
    [
        0x8180_0182_1140_0268, 0x0140_0040_2000_9008, 0x4500_0845_0010_2000, 0x1080_1000_8284_0800,
        0x4100_0288_0011_0014, 0x0200_0706_00b0_0804, 0x0180_0080_0a00_0100, 0x0200_0132_8302_0144,
        0x0050_8001_9022_4002, 0x0080_4020_0040_1003, 0x0181_0040_1104_2002, 0x180e_0009_40a2_1200,
        0x0082_000c_102a_0020, 0x0900_8014_0002_0080, 0x0003_0009_0092_0024, 0x0040_8021_4100_0480,
        0x0000_2080_0c82_4000, 0x0900_4440_1000_2000, 0x8800_8880_2002_1001, 0x2008_2100_0830_0101,
        0x0000_1100_0408_0100, 0x0180_8080_0400_0200, 0x0080_0400_0210_2801, 0x0004_8200_2881_004c,
        0x0100_4000_8000_82e2, 0x01a4_5000_4001_2000, 0x0010_2002_8030_0080, 0x0101_1000_8028_0080,
        0x9642_0400_8080_0800, 0x9141_0009_0002_0400, 0x0120_0204_0018_3045, 0x0108_6092_0000_d401,
        0x0803_4001_8080_002b, 0x4842_6010_00c0_0540, 0x4081_8220_0580_1000, 0x2082_0008_2200_4010,
        0x3000_c468_0100_1101, 0x0011_8004_0180_0200, 0xc000_8801_2400_1002, 0x0042_2081_0200_0044,
        0xc800_2281_4000_8003, 0x0000_4000_2000_8080, 0x022a_a000_1000_8080, 0x0000_0812_0042_0020,
        0x8208_0080_0c02_8008, 0x0000_4020_1c08_0110, 0x0000_6c02_0001_0100, 0x2001_0084_0042_0001,
        0x0080_1040_0020_0040, 0x0400_2000_c001_8880, 0x0000_9200_c020_8200, 0x8000_2801_8110_0080,
        0x102b_0008_0004_1100, 0x8802_0004_1008_9a00, 0x0800_0118_1002_1400, 0x2010_0120_4d84_0600,
        0xc349_3325_0080_0241, 0x0003_0080_9440_0021, 0x600c_6000_400c_1101, 0x0044_2810_0021_000d,
        0x240a_0011_2008_0406, 0x0102_0004_0128_1052, 0x0020_0a10_8809_1014, 0x8110_0040_8100_2402,
    ],
];

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let build = |dirs: &[(i8, i8)], magics: &[u64; 64]| {
        (0..64)
            .map(|sq| build_square_magic(sq, dirs, magics[sq]))
            .collect()
    };
    let bishop = build(&BISHOP_DIRS, &MAGICS[0]);
    let rook = build(&ROOK_DIRS, &MAGICS[1]);
    let (between, line) = line_tables();
    Tables {
        between,
        line,
        knight: knight_table(),
        king: king_table(),
        pawn: pawn_table(),
        bishop,
        rook,
    }
});

// `king_square` yields index 64 for a kingless board (used by some unit-test
// positions). Treat any off-board square as having no attacks, matching the
// previous loop-based generators which simply produced nothing off the edge.
#[inline(always)]
pub fn knight_attacks(sq: Square) -> Bitboard {
    let i = sq.index() as usize;
    if i >= 64 {
        return 0;
    }
    TABLES.knight[i]
}

#[inline(always)]
pub fn king_attacks(sq: Square) -> Bitboard {
    let i = sq.index() as usize;
    if i >= 64 {
        return 0;
    }
    TABLES.king[i]
}

#[inline(always)]
pub fn pawn_attacks(sq: Square, color: Color) -> Bitboard {
    let i = sq.index() as usize;
    if i >= 64 {
        return 0;
    }
    TABLES.pawn[color.index()][i]
}

#[inline(always)]
pub fn bishop_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    let i = sq.index() as usize;
    if i >= 64 {
        return 0;
    }
    TABLES.bishop[i].lookup(occ)
}

#[inline(always)]
pub fn rook_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    let i = sq.index() as usize;
    if i >= 64 {
        return 0;
    }
    TABLES.rook[i].lookup(occ)
}

#[inline(always)]
pub fn queen_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    bishop_attacks(sq, occ) | rook_attacks(sq, occ)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::square::{sliding_attacks, BISHOP_DIRS as SQ_BISHOP, ROOK_DIRS as SQ_ROOK};

    #[test]
    fn stored_magics_come_from_our_search() {
        let mut rng = XorShift(0x1234_5678_9abc_def1);
        let found = [&BISHOP_DIRS, &ROOK_DIRS]
            .map(|dirs| std::array::from_fn(|sq| find_magic(sq, dirs, &mut rng)));
        assert!(found == MAGICS, "{found:#018x?}");
    }

    #[test]
    fn magic_matches_ray_walk_all_squares() {
        // Exhaustive over a pseudo-random sample of occupancies per square.
        let mut rng = XorShift(0xdead_beef_cafe_1234);
        for sq in 0..64usize {
            let s = Square::from_index(sq as u8);
            for _ in 0..256 {
                let occ = rng.next() & rng.next();
                assert_eq!(
                    bishop_attacks(s, occ),
                    sliding_attacks(s, occ, &SQ_BISHOP),
                    "bishop mismatch sq={sq} occ={occ:#x}"
                );
                assert_eq!(
                    rook_attacks(s, occ),
                    sliding_attacks(s, occ, &SQ_ROOK),
                    "rook mismatch sq={sq} occ={occ:#x}"
                );
            }
        }
    }
}
