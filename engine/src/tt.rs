//! Lock-free transposition table.
//!
//! Each 16-byte entry holds `key ^ data` next to `data`, so an entry torn by
//! two threads writing at once simply fails its key check. Four entries share a
//! cache line, and entries from older searches are replaced first.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

use crate::mov::{Move, MoveKind};
use crate::piece::PieceKind;
use crate::search::MATE_BOUND;
use crate::square::Square;

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum TtFlag {
    Upper = 1,
    Lower = 2,
    Exact = 3,
}

#[derive(Copy, Clone, Debug)]
pub struct TtHit {
    pub score: i32,
    pub eval: i32,
    pub depth: i32,
    pub flag: TtFlag,
    pub best_move: Option<Move>,
    pub was_pv: bool,
}

#[derive(Default)]
struct Entry {
    check: AtomicU64,
    data: AtomicU64,
}

#[derive(Default)]
#[repr(align(64))]
struct Bucket([Entry; 4]);

/// The table's memory. On Linux it comes from the 2 MB pages an administrator
/// has set aside (`vm.nr_hugepages`), if there are enough: nearly every lookup
/// is a cache miss, and with 4 kB pages the processor has to find the address
/// first. Otherwise it is ordinary memory.
struct Buckets {
    ptr: *const Bucket,
    len: usize,
    /// Owns the memory unless it was mapped.
    heap: Vec<Bucket>,
}

// SAFETY: buckets hold only atomics, and the memory lives as long as `Buckets`.
unsafe impl Send for Buckets {}
unsafe impl Sync for Buckets {}

impl Buckets {
    fn new(len: usize) -> Self {
        if let Some(ptr) = huge::map(len * std::mem::size_of::<Bucket>()) {
            return Self {
                ptr: ptr.cast(),
                len,
                heap: Vec::new(),
            };
        }
        let heap: Vec<Bucket> = (0..len).map(|_| Bucket::default()).collect();
        Self {
            ptr: heap.as_ptr(),
            len,
            heap,
        }
    }
}

impl std::ops::Deref for Buckets {
    type Target = [Bucket];

    #[inline(always)]
    fn deref(&self) -> &[Bucket] {
        // SAFETY: `ptr` points to `len` buckets, zeroed or built by `new`.
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl Drop for Buckets {
    fn drop(&mut self) {
        if self.heap.is_empty() {
            huge::unmap(self.ptr.cast(), self.len * std::mem::size_of::<Bucket>());
        }
    }
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod huge {
    const PAGE: usize = 2 << 20;
    /// Read and write; private, anonymous, filled now, from the 2 MB pool.
    const PROT: i32 = 1 | 2;
    const FLAGS: i32 = 0x02 | 0x20 | 0x8000 | 0x4_0000 | 21 << 26;

    extern "C" {
        fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut u8;
        fn munmap(addr: *mut u8, len: usize) -> i32;
    }

    /// Zeroed memory in 2 MB pages, or `None` if not enough are set aside.
    pub fn map(bytes: usize) -> Option<*const u8> {
        if bytes < PAGE {
            return None;
        }
        let len = bytes.next_multiple_of(PAGE);
        // SAFETY: a new private mapping; the result is checked for MAP_FAILED.
        let p = unsafe { mmap(std::ptr::null_mut(), len, PROT, FLAGS, -1, 0) };
        (p as isize != -1).then_some(p.cast_const())
    }

    pub fn unmap(ptr: *const u8, bytes: usize) {
        // SAFETY: `ptr` and the rounded length are those of a mapping from `map`.
        unsafe { munmap(ptr.cast_mut(), bytes.next_multiple_of(PAGE)) };
    }
}

#[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
mod huge {
    pub fn map(_bytes: usize) -> Option<*const u8> {
        None
    }

    pub fn unmap(_ptr: *const u8, _bytes: usize) {}
}

pub struct TranspositionTable {
    buckets: Buckets,
    age: AtomicU8,
}

const AGE_MASK: u8 = 31;

fn pack_move(mv: Option<Move>) -> u16 {
    let Some(m) = mv else { return 0 };
    let kind = match (m.kind, m.promotion) {
        (_, Some(p)) => 5 + p.index() as u16, // 6..=9
        (MoveKind::DoublePush, _) => 1,
        (MoveKind::Capture, _) => 2,
        (MoveKind::Castle, _) => 3,
        (MoveKind::EnPassant, _) => 4,
        _ => 0,
    };
    m.from.0 as u16 | (m.to.0 as u16) << 6 | kind << 12
}

fn unpack_move(v: u16) -> Option<Move> {
    if v == 0 {
        return None;
    }
    let (from, to) = (Square((v & 63) as u8), Square((v >> 6 & 63) as u8));
    let promo = |k| Some(Move::promotion(from, to, k));
    let kind = match v >> 12 {
        0 => MoveKind::Quiet,
        1 => MoveKind::DoublePush,
        2 => MoveKind::Capture,
        3 => MoveKind::Castle,
        4 => MoveKind::EnPassant,
        6 => return promo(PieceKind::Knight),
        7 => return promo(PieceKind::Bishop),
        8 => return promo(PieceKind::Rook),
        _ => return promo(PieceKind::Queen),
    };
    Some(Move {
        from,
        to,
        promotion: None,
        kind,
    })
}

/// Bits: move 0-15, score 16-31, eval 32-47, depth 48-55, flag 56-57,
/// pv 58, age 59-63.
fn age_of(data: u64) -> u8 {
    (data >> 59) as u8
}

fn depth_of(data: u64) -> i32 {
    (data >> 48) as u8 as i32
}

impl TranspositionTable {
    pub fn new(mb: usize) -> Self {
        let n = (mb.max(1) << 20) / std::mem::size_of::<Bucket>();
        Self {
            buckets: Buckets::new(n),
            age: AtomicU8::new(0),
        }
    }

    pub fn size_mb(&self) -> usize {
        (self.buckets.len() * std::mem::size_of::<Bucket>()) >> 20
    }

    pub fn clear(&self) {
        for e in self.buckets.iter().flat_map(|b| &b.0) {
            e.check.store(0, Relaxed);
            e.data.store(0, Relaxed);
        }
        self.age.store(0, Relaxed);
    }

    /// Call once per search so that older entries become replaceable.
    pub fn new_search(&self) {
        self.age
            .store(self.age.load(Relaxed).wrapping_add(1) & AGE_MASK, Relaxed);
    }

    /// Entries written by the current search, in thousandths, from a sample.
    pub fn hashfull(&self) -> u32 {
        let age = self.age.load(Relaxed);
        let sample = self.buckets.iter().take(250).flat_map(|b| &b.0);
        let (mut used, mut seen) = (0, 0);
        for e in sample {
            let data = e.data.load(Relaxed);
            used += (data != 0 && age_of(data) == age) as u32;
            seen += 1;
        }
        1000 * used / seen.max(1)
    }

    #[inline(always)]
    fn bucket(&self, key: u64) -> &Bucket {
        let i = (key as u128 * self.buckets.len() as u128) >> 64;
        &self.buckets[i as usize]
    }

    #[inline(always)]
    pub fn prefetch(&self, key: u64) {
        let ptr: *const Bucket = self.bucket(key);
        #[cfg(target_arch = "x86_64")]
        // SAFETY: prefetching has no architectural effect; the pointer is valid.
        unsafe {
            use std::arch::x86_64::{_mm_prefetch, _MM_HINT_T0};
            _mm_prefetch::<_MM_HINT_T0>(ptr.cast());
        }
        #[cfg(target_arch = "aarch64")]
        // SAFETY: as above.
        unsafe {
            std::arch::asm!("prfm pldl1keep, [{0}]", in(reg) ptr, options(nostack, readonly, preserves_flags));
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let _ = ptr;
    }

    pub fn probe(&self, key: u64, ply: usize) -> Option<TtHit> {
        for e in &self.bucket(key).0 {
            let data = e.data.load(Relaxed);
            if data != 0 && e.check.load(Relaxed) ^ data == key {
                return Some(TtHit {
                    best_move: unpack_move(data as u16),
                    score: from_tt((data >> 16) as i16 as i32, ply),
                    eval: (data >> 32) as i16 as i32,
                    depth: depth_of(data),
                    flag: match data >> 56 & 3 {
                        1 => TtFlag::Upper,
                        2 => TtFlag::Lower,
                        _ => TtFlag::Exact,
                    },
                    was_pv: data >> 58 & 1 != 0,
                });
            }
        }
        None
    }

    /// Keep a static evaluation for later visits, but only in a free slot or over
    /// an entry of an older search: a search result is worth more.
    pub fn store_eval(&self, key: u64, eval: i32, ply: usize, pv: bool) {
        let age = self.age.load(Relaxed);
        let entries = self.bucket(key).0.iter().map(|e| e.data.load(Relaxed));
        let worst = entries.min_by_key(|&d| {
            let behind = age.wrapping_sub(age_of(d)) & AGE_MASK;
            match d {
                0 => i32::MIN,
                _ => depth_of(d) - 4 * behind as i32,
            }
        });
        if worst.is_some_and(|d| d == 0 || age_of(d) != age) {
            // The lowest possible bound: true, and it cuts nothing.
            self.store(key, 0, TtFlag::Lower, -32_000, eval, None, ply, pv);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn store(
        &self,
        key: u64,
        depth: i32,
        flag: TtFlag,
        score: i32,
        eval: i32,
        best_move: Option<Move>,
        ply: usize,
        pv: bool,
    ) {
        let age = self.age.load(Relaxed);
        let mut slot = None;
        let mut worst = i32::MAX;
        for e in &self.bucket(key).0 {
            let data = e.data.load(Relaxed);
            if data == 0 || e.check.load(Relaxed) ^ data == key {
                slot = Some((e, data));
                break;
            }
            let behind = age.wrapping_sub(age_of(data)) & AGE_MASK;
            let value = depth_of(data) - 4 * behind as i32;
            if value < worst {
                worst = value;
                slot = Some((e, data));
            }
        }
        let Some((e, old)) = slot else { return };
        let same = old != 0 && e.check.load(Relaxed) ^ old == key;
        // Keep a clearly deeper result for the same position from this search.
        if same && flag != TtFlag::Exact && depth_of(old) > depth + 4 && age_of(old) == age {
            return;
        }
        let mut mv = pack_move(best_move);
        if mv == 0 && same {
            mv = old as u16;
        }
        let data = mv as u64
            | (to_tt(score, ply) as i16 as u16 as u64) << 16
            | (eval.clamp(-32_000, 32_000) as i16 as u16 as u64) << 32
            | (depth.clamp(0, 255) as u64) << 48
            | (flag as u64) << 56
            | (pv as u64) << 58
            | (age as u64) << 59;
        e.check.store(key ^ data, Relaxed);
        e.data.store(data, Relaxed);
    }
}

/// Mate scores are stored relative to the node, not to the root.
fn to_tt(score: i32, ply: usize) -> i32 {
    if score >= MATE_BOUND {
        score + ply as i32
    } else if score <= -MATE_BOUND {
        score - ply as i32
    } else {
        score
    }
}

fn from_tt(score: i32, ply: usize) -> i32 {
    if score >= MATE_BOUND {
        score - ply as i32
    } else if score <= -MATE_BOUND {
        score + ply as i32
    } else {
        score
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movegen::generate_legal_moves;
    use crate::search::MATE_SCORE;
    use crate::Board;

    #[test]
    fn entry_roundtrip_keeps_every_field() {
        let tt = TranspositionTable::new(1);
        let b = Board::from_fen("r3k2r/1P6/8/3pP3/8/8/P7/R3K2R w KQkq d6 0 1").unwrap();
        for (i, mv) in generate_legal_moves(&b).into_iter().enumerate() {
            let key = 0x9E37_79B9_7F4A_7C15u64.wrapping_mul(i as u64 + 1);
            tt.store(key, 7, TtFlag::Lower, -123, 45, Some(mv), 3, true);
            let hit = tt.probe(key, 3).unwrap();
            assert_eq!(hit.best_move, Some(mv));
            assert_eq!((hit.score, hit.eval, hit.depth), (-123, 45, 7));
            assert_eq!(hit.flag, TtFlag::Lower);
            assert!(hit.was_pv);
        }
    }

    #[test]
    fn mate_scores_are_relative_to_the_node() {
        let tt = TranspositionTable::new(1);
        tt.store(99, 5, TtFlag::Exact, MATE_SCORE - 9, 0, None, 4, false);
        assert_eq!(tt.probe(99, 2).unwrap().score, MATE_SCORE - 7);
    }

    #[test]
    fn old_deep_entries_give_way_to_new_searches() {
        let tt = TranspositionTable::new(1);
        for i in 0..4u64 {
            tt.store(i + 1, 20, TtFlag::Exact, 0, 0, None, 0, false);
        }
        for _ in 0..8 {
            tt.new_search();
        }
        tt.store(77, 1, TtFlag::Exact, 5, 0, None, 0, false);
        assert_eq!(tt.probe(77, 0).unwrap().score, 5);
    }

    #[test]
    fn size_matches_request() {
        assert_eq!(TranspositionTable::new(16).size_mb(), 16);
    }

    #[test]
    fn static_evaluations_never_push_out_results_of_this_search() {
        let tt = TranspositionTable::new(1);
        // Keys that all fall into the first bucket.
        for key in 1..=8 {
            tt.store(key, 1, TtFlag::Exact, 10, 5, None, 0, false);
        }
        let kept = |tt: &TranspositionTable| (1..=8).filter(|&k| tt.probe(k, 0).is_some()).count();
        let before = kept(&tt);
        tt.store_eval(100, 77, 0, false);
        assert!(tt.probe(100, 0).is_none());
        assert_eq!(kept(&tt), before);
        tt.new_search();
        tt.store_eval(100, 77, 0, false);
        let hit = tt.probe(100, 0).expect("replaces an old entry");
        assert_eq!((hit.eval, hit.best_move), (77, None));
        assert!(hit.flag == TtFlag::Lower && hit.score < -31_000);
    }
}
