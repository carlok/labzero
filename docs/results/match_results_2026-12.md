# Match results (28 to 31 December 2026)

Newer ones: [January 2027](match_results_2027-01.md).

All matches: `matchrun`, 2,356 random 8-ply openings that Stockfish scores
within ±0.70, each played twice with colours swapped, Apple M3 Pro, one thread.
Ranges are 95% intervals from pair results. "Nodes" = fixed nodes per move, which
ignores speed differences. Matches with SPRT stop when the answer is clear, which
makes the point estimate a little optimistic.

## Kept

| Change | Setting | Games | Elo |
|--------|---------|------:|-----|
| Rebuilt engine vs `main` | 100 ms + 6 s bank | 32 | 32 wins, 0 losses |
| Quiet history split by attacked squares | 15k nodes | 1522 | +26 [+11, +41] |
| Correction by each side's pieces | 15k nodes | 1390 | +26 [+11, +41] |
| Singular extensions (cost of removing) | 10k nodes | 574 | −43 [−65, −21] |
| Net: + 2.7M self-play positions | 12k nodes | 246 | +127 [+87, +170] |
| Net: second generation, more self-play weight | 12k nodes | 406 | +67 [+39, +95] |
| Net: third generation, 13M self-play positions | 12k nodes | 600 | +34 [+12, +57] |
| 20 search constants tuned together (SPSA, 12,000 games) | 15 ms + 0.9 s | 550 | +48 [+27, +69] |
| The same, slower | 100 ms + 6 s | 240 | +23 [−3, +49] |
| No null move with a lone minor piece (fixes missed zugzwang mates) | 15k nodes | 1200 | +5 [−2, +12] |
| The same | 15 ms + 0.9 s | 800 | −10 [−27, +7] |

## Rejected or undecided

| Change | Setting | Games | Elo |
|--------|---------|------:|-----|
| History bonus on hash cutoffs | 15k nodes | 1600 | −8 [−23, +6] |
| Re-search depth adjustment | 15k nodes | 1600 | +3 [−11, +17] |
| Bonus for the move before a fail-low | 10k nodes | 1000 | +2 [−17, +20] |
| 512-wide net, no self-play data | 15 ms + 0.9 s | 300 | −55 [−89, −22] |
| 512-wide net, with self-play data | 12k nodes | 600 | +14 [−11, +39], and about 12% slower |
| Four king zones, 4.2M self-play positions | 12k nodes | 700 | +2 [−18, +22] |
| Training on self-play only | 12k nodes | 400 | −13 [−42, +16] |
| Half the target from game results (vs a quarter) | 12k nodes | 316 | −69 [−102, −38] |
| A twentieth from game results (vs a quarter) | 12k nodes | 700 | +8 [−13, +29] |
| Four king zones again, 13M self-play positions | 12k nodes | 600 | −27 [−50, −5] |

## Against Stockfish with limited strength

`UCI_LimitStrength`, `UCI_Elo` 3190, one thread each, 100 ms per move plus a
6 s reserve for labzero. This compares versions; it is not a rating.

| Version | Games | Score | Elo |
|---------|------:|------:|-----|
| First rebuilt version | 60 | 26.7% | −175 [−273, −98] |
| After network and tuning work | 120 | 42.5% | −52 [−98, −9] |

One of the 120 games ended on time; the side was not recorded.

## Previous release, and opening books

50 ms per move, one thread, starting from 51 four-ply openings taken from real
Lichess games, so that books apply. Books are in Polyglot format and are read by
the match script. "A" is a private merge of many books (58.6 million entries);
"B" holds one Stockfish move for each of 1.5 million positions.

| Match | Games | Score | Elo |
|-------|------:|------:|-----|
| v0.6.3 vs Stockfish at 2000 | 50 | 55.0% | +35 [−40, +113] |
| v0.6.3 with book A vs Stockfish at 2000 | 50 | 58.0% | +56 [−53, +178] |
| v0.6.3 vs Stockfish at 3190 | 20 | 0% | no win or draw |
| v0.7.0 vs Stockfish at 3190 | 160 | 47.8% | −15 [−59, +28] |
| v0.7.0 with book A vs Stockfish at 3190 | 160 | 48.1% | −13 [−57, +31] |
| v0.7.0 vs v0.6.3, both with book A | 30 | 96.7% | 28 wins, 2 draws |
| v0.7.0 with book A vs without (50k nodes) | 260 | 57.7% | +54 [+23, +85] |
| v0.7.0 with book B vs without (50k nodes) | 260 | 56.9% | +48 [+18, +79] |

A book helps against the same engine without one, but no gain is visible against
Stockfish.

## Spending the clock

A miniature 3+2 (4 s + 44 ms per move, one thread), 600 games per row. "Share" is
the part of the remaining clock planned for one move, on top of three quarters of
the increment.

| Setting | Score | Elo | Median clock left at the end |
|---------|------:|-----|-----------------------------:|
| share 1/17 vs 1/24 | 49.8% | −2 [−17, +13] | 13% vs 21% |
| share 1/12 vs 1/24 | 49.1% | −6 [−23, +10] | 8% vs 20% |

Unused time at the end costs nothing measurable, so 1/24 stays.

Tried again on 29 December with the 512-wide network and both sides thinking on
the opponent's time: 1/16 against 1/24 gave −6 [−22, +11] in 600 games. Still 1/24.

## Speed, and how much the training data matters

The same search, faster: move lists are no longer cleared before use, and the
network input is no longer rebuilt from every piece when a king changes zone.
Move, score, depth and node count are identical in 176 test positions. Time for
the same nodes fell by 18% on an M3 Pro and by about 12% on the Lichess bot's
server (a Skylake virtual machine).

Three 256-wide networks trained from scratch with equal effort (76 million
samples each) on different amounts of the same data, 1,500 games per row at
10,000 nodes per move:

| Match | Score | Elo |
|-------|------:|-----|
| All data (15.2M positions) vs a quarter | 63.5% | +96 [+80, +112] |
| All data vs half | 54.3% | +30 [+16, +44] |

29% more nodes (25,700 vs 20,000) scored 61.5% over 1,400 games: +81 [+67, +96].
Searches this short exaggerate the effect.

Tried on the server without success: 2 MB memory pages for the hash table (the
system could supply only 44 of 256 MB) and an AVX-512 build (slower).

## Networks trained on 110 million positions (29 December)

A night of self-play added 1.44 million games (109 million positions) at 4,000
nodes per move. The last four of its eight rounds were played with a network
trained on the first three. The full networks below started from random weights
and saw the whole set ten times. Opponent: the network in use until then, trained
on 15 million positions.

| Network | 10k nodes, 2,000 games | 1.5 s + 15 ms, 1,000 games |
|---------|------------------------|----------------------------|
| 256 wide, after three rounds (46M positions) | +37 [+25, +50] | |
| 256 wide | +95 [+82, +108] | +109 [+93, +125] |
| 256 wide, four king zones | +92 [+79, +105] | +106 [+90, +123] |
| 512 wide | +144 [+131, +158] | +116 [+101, +132] |

The 512-wide network searches 12% fewer nodes per second on an M3 Pro, and 8 to
14% fewer on the Lichess bot's server. Against the 256-wide one, with that
handicap built into the node counts, 1,500 games per row:

| Nodes per move (512 vs 256) | Score | Elo |
|-----------------------------|------:|-----|
| 8,770 vs 10,000 | 51.5% | +10 [−4, +25] |
| 52,600 vs 60,000 | 52.6% | +18 [+6, +30] |

The 512-wide network is now the embedded one.

## Version 0.8.0 (29 December)

One thread each, thinking only on their own time.

| Match | Setting | Games | Wins, draws, losses | Score | Elo |
|-------|---------|------:|---------------------|------:|-----|
| 0.8.0 vs 0.7.0 | 1.5 s + 15 ms | 1000 | 543, 359, 98 | 72.2% | +166 [+150, +184] |
| 0.8.0 vs Stockfish, `UCI_Elo` 3190 | 60 s + 0.5 s | 160 | 86, 65, 9 | 74.0% | +182 [+146, +222] |

At the conditions of the CCRL Blitz list: 76 s + 0.63 s on this computer, which
Stockfish 10's benchmark makes equal to 2 min + 1 s on CCRL's i7-4770K; hash 128 MB.

| Match | Games | Wins, draws, losses | Score | Elo |
|-------|------:|---------------------|------:|-----|
| 0.8.0 vs Frozenight 6.0.0 | 160 | 98, 58, 4 | 79.3% | +234 [+195, +278] |
| 0.8.0 vs Carp 3.0.1 | 160 | 36, 97, 27 | 52.8% | +20 [−9, +48] |
| 0.8.0 vs Reckless 0.5.0 | 120 | 96, 24, 0 | 89.9% | +380 [+324, +457] |

The opponents were compiled for this computer (`target-cpu=native`). Carp's authors
recommend a profile-guided build; here it is no faster (within 2%). What follows from
these matches: [strength](../strength.md).

## Towards version 0.9.0 (31 December)

From 20,000 real positions (`tools/real_openings.epd`), 1.5 s + 15 ms.

| Match | Games | Wins, draws, losses | Score | Elo |
|-------|------:|---------------------|------:|-----|
| 14 search constants tuned together (SPSA, 100,000 games) | 10,000 | 2091, 6570, 1339 | 53.8% | +26 [+22, +30] |
| New 512-wide network vs that of 0.8.0 | 10,000 | 2242, 6177, 1581 | 53.3% | +23 [+19, +27] |
| New 768-wide network vs new 512-wide one | 10,000 | 1862, 6290, 1848 | 50.1% | 0 [−3, +4] |

| All tuned constants, tested once more with the new network | 10,000 | 2306, 6399, 1295 | 55.1% | +35 [+31, +39] |

Both networks learned from the same 184 million self-play positions, none of them with
Stockfish's evaluations. The wider one makes slightly smaller errors (3.68% instead of
3.72% on held-out self-play), but searches about 20% fewer positions per second.

## Version 0.9.0 against 0.8.0 (31 December)

Same openings, one processor thread unless stated.

| Time | Games | Wins, draws, losses | Score | Elo |
|------|------:|---------------------|------:|-----|
| 1.5 s per game + 15 ms per move | 10,000 | 3001, 5775, 1224 | 58.9% | +62 [+58, +67] |
| 10 s per game + 0.1 s per move | 1,000 | 224, 709, 67 | 57.8% | +55 [+45, +65] |
| 4 s per 40 moves, two threads each | 2,000 | 464, 1332, 204 | 56.5% | +45 [+37, +54] |
| The same, repeated | 2,000 | 503, 1315, 182 | 58.0% | +56 [+48, +64] |

The last two matches are there for their clock and threads, not for the rating: CCRL's longer list plays with 40 moves in a fixed time.
Three neighbouring games of the first one broke off at the same moment, one with a loss on time by 0.9.0 and two without an
answer from 0.8.0. For two minutes around then the Mac ran on its battery, which is the probable cause. In the repeat, on
mains power, no game broke off.
