# How strong is LabZero?

There is no single number for a chess engine: a rating only has a meaning among the
players, the time and the computer it was measured with. These are the measurements we
have, newest version first. None of them is a FIDE rating.

## On Lichess

[LabZeroBot0](https://lichess.org/@/LabZeroBot0) plays rated 3+2 games, until the end of
2026 on a small server with two cores and since then on a Mac. All its opponents so far were other bots.

| Date | Blitz rating | Rated games | Engine |
|------|-------------:|------------:|--------|
| 2 January 2027 | 2818 ± 90 | 604 | several versions; 0.9.1 since 1 January |
| 29 December 2026 | 2698 ± 90 | 270 | several versions; 0.8.0 since that afternoon, when the rating was 2639 |

The range is two of Lichess's rating deviations (45). Most of these games were played by
weaker versions. The rise since December has several causes that we cannot separate: newer
versions, a faster computer and new rules for choosing opponents. The bot also uses an opening
book, which is not part of the engine.

## On the CCRL scale: about 3600 (our own estimate)

[CCRL](https://computerchess.org.uk/) is the best-known rating list for chess engines. It
has not tested LabZero. To estimate where a version would stand on its Blitz list, we play
engines from that list under the
[list's conditions](https://computerchess.org.uk/404/about.html): the equivalent of 2
minutes plus 1 second per move on their reference computer, one thread, no thinking on
the opponent's time, 128 MB of hash, no opening book of its own.

### 0.9.1 (1 January 2027)

| Opponent | CCRL Blitz, 1 January 2027 | Games | Wins, draws, losses | Score | Points to |
|----------|---------------------------:|------:|---------------------|------:|----------:|
| Carp 3.0.1 | 3525 | 80 | 26, 50, 4 | 63.8% | 3623 ± 45 |
| StockDory 0.4 | 3614 | 80 | 11, 52, 17 | 46.2% | 3588 ± 45 |

Together that is 3605 ± 31. The range covers only the luck in our 160 games. We say "about
3600", and believe that the true value is between 3540 and 3660, for these reasons:

- There are only two opponents, and their own ratings are not exact either.
- We played on an Apple M3 Pro. CCRL tests on Intel and AMD processors, where LabZero loses
  some of its speed: 11% relative to Carp, measured with 0.8.0. For StockDory we have not
  measured it.

A third opponent is not counted: Superpawn 1.9.2 (3595 on the list), 29 wins, 49 draws and 2
losses in 80 games. That alone would point to 3717 ± 45, and all three together to 3642 ± 26.
But its program for Macs has no code tuned for Apple processors, so it is slower here than on
CCRL's computers.

### 0.8.0 (29 December 2026)

| Opponent | CCRL Blitz, 25 December 2026 | Games | Wins, draws, losses | Score | Points to |
|----------|-----------------------------:|------:|---------------------|------:|----------:|
| Carp 3.0.1 | 3525 | 160 | 36, 97, 27 | 52.8% | 3545 [3516, 3573] |
| Frozenight 6.0.0 | 3362 | 160 | 98, 58, 4 | 79.3% | 3596 [3557, 3640] |
| Reckless 0.5.0 | 3231 | 120 | 96, 24, 0 | 89.9% | 3611 [3555, 3688] |

The average, weighted by how much each match tells, is 3567. We said "about 3550", and
believed that the true value was between 3500 and 3620, for these reasons:

- Carp is the only opponent of similar strength, and that match gives the lowest value.
  Large differences are harder to turn into a rating.
- We played on an Apple M3 Pro, with opponents we compiled ourselves. CCRL tests on Intel
  and AMD processors. On an Intel server (Skylake) LabZero loses 11% of its speed
  relative to Carp and 22% relative to Reckless, and gains 5% on Frozenight. If twice the
  speed is worth about 60 Elo, the average drops by 7 points, to 3560.
- The match against Stockfish with limited strength, below, points lower: about 3370. A
  strong engine that weakens itself on purpose is a different kind of opponent, but we
  cannot explain the whole difference.

## Against Stockfish with limited strength

Stockfish can limit itself to a given rating (`UCI_Elo`), 3190 at most.

| Version | Time | Games | Score | Difference |
|---------|------|------:|------:|------------|
| 0.8.0 | 60 s per game + 0.5 s per move | 160 | 74.0% | +182 Elo [+146, +222] |
| 0.7.0 | 50 ms per move | 160 | 47.8% | −15 Elo [−59, +28] |
| 0.6.3 | 50 ms per move | 20 | 0% | no win or draw |

## Compared with earlier versions

Matches between two versions of the engine. They overstate the difference against other
opponents.

| Change | Games | Gain |
|--------|------:|------|
| 0.6.3 → 0.7.0 (rebuilt engine, own network) | 30 | 28 wins, 2 draws |
| 0.7.0 → 0.8.0 (all changes below) | 1,000 | +166 Elo [+150, +184] |
| 0.7.0 → network with 512 instead of 256 neurons, more training data | 1,000 | +116 Elo [+101, +132] |
| → second thread keeps what it learned (two threads) | 1,500 | +11 Elo [+1, +22] |
| → large memory pages (Linux) | 1,200 | +12 Elo [−0, +25] |
| 0.8.0 → 0.9.0 (new network, tuned search, faster) | 10,000 | +62 Elo [+58, +67] |
| 0.9.0 → 0.9.1 (the same network, trained longer) | 10,000 | +18 Elo [+14, +22] |

## How to read the figures

- Numbers in brackets are 95% ranges: the true value is very likely inside.
- 100 Elo more means a score of 64%, 200 Elo more 76%.
- All matches, with their conditions and the ideas that failed, are in the
  match results ([January 2027](results/match_results_2027-01.md),
  [December 2026](results/match_results_2026-12.md)); the checks before every new version
  are in the [release checks](results/release_checks.md).
- Figures from June 2026, in the [archive](archive/2026-06/README.md), belong to a
  different engine and were partly measured with a faulty clock.
