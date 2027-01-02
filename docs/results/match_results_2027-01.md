# Match results (January 2027)

All matches: `matchrun`, 20,000 real positions (`tools/real_openings.epd`), each played twice
with colours swapped, Apple M3 Pro, one thread unless stated. Ranges are 95% intervals from
pair results. Earlier matches: [December 2026](match_results_2026-12.md).

## Version 0.9.1 against 0.9.0 (1 January)

The only difference is the network. Both have the same size and learned from the same 184
million self-play positions, the new one in 40 passes instead of 10.

| Time | Games | Wins, draws, losses | Score | Elo |
|------|------:|---------------------|------:|-----|
| 1.5 s per game + 15 ms per move | 10,000 | 2078, 6363, 1559 | 52.6% | +18 [+14, +22] |
| 10 s per game + 0.1 s per move | 1,000 | 157, 747, 96 | 53.0% | +21 [+11, +31] |
| 4 s per 40 moves, two threads each | 1,000 | 163, 718, 119 | 52.2% | +15 [+5, +26] |

Before that, the two networks played 5,000 games at 100,000 nodes per move: +22 [+17, +28]
(1184 wins, 2955 draws, 861 losses).
That match was planned for 10,000 games and ended early because the computer was needed.

In the first match four games ended on time, and one in the third, lost by 0.9.0. At 1.5
seconds per game a few are normal. None of the 1,000 longer games did.

## Version 0.9.1 against other engines (1 January)

Under the conditions of the CCRL Blitz list: 76 s per game + 0.63 s per move on this computer,
which equals their 2 minutes + 1 second, 128 MB of hash, one thread. Opponents' ratings from
that list on the same day.

| Opponent | Rating | Games | Wins, draws, losses | Score | Points to |
|----------|-------:|------:|---------------------|------:|----------:|
| Carp 3.0.1 | 3525 | 80 | 26, 50, 4 | 63.8% | 3623 ± 45 |
| Superpawn 1.9.2 | 3595 | 80 | 29, 49, 2 | 66.9% | 3717 ± 45 |
| StockDory 0.4 | 3614 | 80 | 11, 52, 17 | 46.2% | 3588 ± 45 |

Carp and StockDory together give 3605 ± 31. Superpawn is left out of that estimate, because its
program for Macs has no code tuned for Apple processors. What the number means:
[How strong is LabZero?](../strength.md#on-the-ccrl-scale-about-3600-our-own-estimate)

## A wider network (31 December and 1 January)

768 instead of 512 neurons, same training data, 10 passes each. Not used in 0.9.1.

| Time | Games | Wins, draws, losses | Score | Elo |
|------|------:|---------------------|------:|-----|
| 100,000 nodes per move | 8,000 | 1972, 4710, 1318 | 54.1% | +28 [+24, +33] |
| 10 s per game + 0.1 s per move | 5,000 | 684, 3731, 585 | 51.0% | +7 [+2, +11] |

At equal nodes the wider network is clearly better. But it is about 20% slower, which costs
all of the gain in fast games ([0 in 10,000](match_results_2026-12.md#towards-version-090-31-december))
and three quarters of it in longer ones. Training the 512-wide one longer gave more.
