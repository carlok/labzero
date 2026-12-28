# Match results (28 December 2026)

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
