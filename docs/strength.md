# How strong is LabZero?

There is no single number for a chess engine: a rating only has a meaning among the
players, the time and the computer it was measured with. These are the measurements we
have, newest version first. None of them is a FIDE rating.

## On Lichess

[LabZeroBot0](https://lichess.org/@/LabZeroBot0) plays rated 3+2 games, nearly all
against other bots, on a small server with two cores.

| Date | Blitz rating | Rated games | Engine |
|------|-------------:|------------:|--------|
| 29 December 2026 | 2698 ± 90 | 270 | several versions; 0.8.0 since that afternoon, when the rating was 2639 |

The range is two of Lichess's rating deviations (45). Most of these games were played by
weaker versions, and the rating was still rising. The bot also uses an opening book,
which is not part of the engine.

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

## How to read the figures

- Numbers in brackets are 95% ranges: the true value is very likely inside.
- 100 Elo more means a score of 64%, 200 Elo more 76%.
- All matches, with their conditions and the ideas that failed, are in the
  [match results](results/match_results_2026-12.md); the checks before every new version
  are in the [release checks](results/release_checks.md).
- Figures from June 2026, in the [archive](archive/2026-06/README.md), belong to a
  different engine and were partly measured with a faulty clock.
