//! Training positions from stored games, in mixed order, for `nnue-train.py`.
//! Usage: feed count <files>                          what the files hold
//!        feed stream <threads> <seed> <skip> <files> records on stdout
//!
//! The seed fixes the order, so a training that stopped goes on where it was: `skip` is
//! the number of positions it has seen. Positions of one game stay together; the
//! trainer shuffles them with those of many thousand other games.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Result, Write};

use labzero_tools::games::{Block, GameFile};
use labzero_tools::RECORD;

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    labzero::magic::init();
    let open = |paths: &[String]| -> Result<Vec<GameFile>> {
        paths.iter().map(|p| GameFile::open(p)).collect()
    };
    if a[0] == "count" {
        let mut sums = BTreeMap::new();
        for f in open(&a[1..])? {
            let n: u64 = f.blocks.iter().map(|b| u64::from(b.positions)).sum();
            *sums.entry((f.generation, f.network)).or_insert(0) += n;
        }
        for ((generation, network), n) in sums {
            println!("{generation} {network:016x} {n}");
        }
        return Ok(());
    }
    let n = |i: usize| a[i].parse::<u64>().expect("a number");
    let (threads, seed, mut skip) = (n(1) as usize, n(2), n(3));
    let files = open(&a[4..])?;
    let mut order: Vec<(&GameFile, &Block)> = files
        .iter()
        .flat_map(|f| f.blocks.iter().map(move |b| (f, b)))
        .collect();
    shuffle(&mut order, seed);
    let seen = order.iter().take_while(|(_, b)| {
        let whole = u64::from(b.positions) <= skip;
        skip -= if whole { u64::from(b.positions) } else { 0 };
        whole
    });
    let first = seen.count();
    let mut out = std::io::stdout().lock();
    for part in order[first..].chunks(threads * 2) {
        for records in replay(part, threads) {
            let from = skip.min((records.len() / RECORD) as u64);
            skip -= from;
            match out.write_all(&records[from as usize * RECORD..]) {
                // The reader has enough.
                Err(e) if e.kind() == ErrorKind::BrokenPipe => return Ok(()),
                other => other?,
            }
        }
    }
    Ok(())
}

/// Each block's records, in the order of the blocks.
fn replay(blocks: &[(&GameFile, &Block)], threads: usize) -> Vec<Vec<u8>> {
    let one = |(file, block): &(&GameFile, &Block)| {
        let games = file.games(block).expect("games");
        let records = games.iter().flat_map(|g| g.records());
        records.collect::<Vec<_>>().into_flattened()
    };
    std::thread::scope(|scope| {
        let share = blocks.len().div_ceil(threads);
        let parts = blocks.chunks(share);
        let started: Vec<_> = parts
            .map(|part| scope.spawn(move || part.iter().map(one).collect::<Vec<_>>()))
            .collect();
        let done = started.into_iter().map(|t| t.join().expect("replay"));
        done.flatten().collect()
    })
}

/// Fisher and Yates, with SplitMix64 for the numbers.
fn shuffle<T>(v: &mut [T], mut seed: u64) {
    for i in (1..v.len()).rev() {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = seed;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        v.swap(i, ((x ^ (x >> 31)) % (i as u64 + 1)) as usize);
    }
}
