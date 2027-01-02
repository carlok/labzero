# Release checks

Every new version goes through four checks before it replaces the old one, and
all results are recorded below, good or bad.

1. **Laboratory:** a match between the new and the old version. This decides.
2. **Real games:** both versions choose a move in every position of the bot's
   recent Lichess games, and Stockfish judges the choices. This shows where the
   new version is better or worse, and which losses it would have avoided.
3. **Reasons:** Stockfish checks how often the version's answers to
   ["Why that move?"](../why.md) are true.
4. **Ready for testers:** [engine-ready](https://github.com/carlok/engine-ready) looks for
   what makes testers send an engine back, such as losses on time or a missing DLL.

After about 100 rated games with the new version, its Lichess result is added.

## How to run them

Build both versions the same way (`cargo build --release -p labzero`, the old one
from its tag or commit in a separate worktree) and keep the machine otherwise
idle. First the usual tests: `cargo test --release --workspace`, and the Python
tests in the container ([how](../guides/building_and_testing.md)).

### 1. Laboratory

```bash
cargo run --release -p labzero-tools --bin matchrun -- --a NEW --b OLD \
  --openings tools/release_openings.epd --games 1000 --conc 8 \
  --bank 1500 --inc 15 --lag 3 --a-opt MoveOverhead=1 --b-opt MoveOverhead=1
```

1.5 seconds per game plus 15 ms per move, 1,000 games, about ten minutes. The
openings are always the same ones, each played with both colours. **Pass:** the
whole 95% range is above zero. For a change that should not alter strength (a bug
fix, a clean-up), the range must not lie below zero.

### 2. Real games

```bash
scripts/compare-on-games.py --old OLD --new NEW --hours 48 --out results.json
```

About 45 minutes for 90 games. The old version gets two million nodes per move and
the new one the same time. The bot has more in a real game at 3+2: about 3.3
million on each of its two threads, plus the opponent's time.
A serious mistake costs at least 10 points of 100.
Use `--limit 500` for a quick look. **Pass:** the gain is not clearly negative.
Look at any group of positions where the new version is worse, and at the moves
that lost games.

The positions come from games an older version played, which can flatter the new
one a little, so this check cannot replace the match.

### 3. Reasons

```bash
scripts/check-reasons.py --engine NEW --out reasons.json
```

Eight minutes on nine cores, always the same 1,000 positions (`tools/why_exam.txt`). They must
not be used to improve the reasons. **Pass:** the share of true reasons is not clearly
lower than for the version before. The result also goes into [why.md](../why.md).

### 4. Ready for testers

The Release workflow does this by itself with the Windows and Linux programs, and publishes
nothing if one of them has something to fix. To try it before there is a tag, start the workflow
by hand, which only builds and checks.

Before the tag, also run it on your own computer, with nothing else running. Always take the
newest version from [PyPI](https://pypi.org/project/engine-ready/), not a copy of its source, and
give it the program that will be released, under the name it will be released with:

```bash
uvx engine-ready@latest --option "NnueFile=$PWD/engine/nets/default.lzc" NEW
```

The option makes it try a network from a file too. Record which version of engine-ready it was.

**Pass:** nothing to fix (`FIX`) on any system. Read the `LOOK` lines too.

## Record

Newest first.

### 1 January 2027: version 0.9.1

Old version: 0.9.0. `labzero bench`: 1,297,532. Only the network is new.

- **Laboratory:** +18 Elo [+14, +22], 52.6% of 10,000 games (2078 wins, 6363 draws, 1559
  losses) from real openings. Passed. +21 [+11, +31] in 1,000 longer games
  ([details](match_results_2027-01.md)).
- **40 moves in a fixed time, two threads:** +15 Elo [+5, +26] in 1,000 games. Passed. One
  game was lost on time, by 0.9.0.
- **Real games:** 11,102 positions from 177 games (30 December to 1 January). Passed, without
  a clear gain. Points given away per 100 moves: 0.66 → 0.62, change +0.04 [−0.02, +0.11].
  Same move in 70%; new clearly better in 328 positions, old in 301.

  | Positions | Number | Old: points lost per 100 moves | New | Serious mistakes, old | New |
  |-----------|-------:|----:|----:|----:|----:|
  | All positions | 11,102 | 0.66 | 0.62 | 211 | 192 |
  | 24 or more pieces | 1,720 | 1.23 | 1.23 | 61 | 59 |
  | 16 to 23 pieces | 3,062 | 0.81 | 0.76 | 77 | 65 |
  | Fewer than 16 pieces | 6,320 | 0.43 | 0.38 | 73 | 68 |
  | With White | 5,976 | 0.41 | 0.44 | 64 | 73 |
  | With Black | 5,126 | 0.95 | 0.83 | 147 | 119 |
  | In lost games | 3,048 | 0.90 | 0.93 | 88 | 81 |

  The gain is with Black; with White it is slightly worse, which may be chance. Of the 36
  costly moves in lost games, the new version avoids 18, the old one 17: the new network does
  not cure those losses.
- **Reasons:** 96.0% of 1,391 true [94.8%, 96.9%]; it expected 95.7%. Passed.
- **Ready for testers:** engine-ready 1.1.0 from PyPI, on macOS: nothing to fix, nothing to
  look at, 11 checks fine.
- **On Lichess afterwards:** 98 rated games at 3+2 up to the morning of 2 January, all against other
  bots: 7 wins, 76 draws, 15 losses, 45.9% (50.0% with White, 41.1% with Black). That is a
  performance of 2838 ± 32, against 2785 ± 37 for 0.9.0. Not all of it comes from the engine: since
  1 January the bot runs on a Mac with more threads, and with new rules for choosing opponents.

### 31 December 2026: version 0.9.0

Old version: 0.8.0. `labzero bench`: 1,336,054.

- **Laboratory:** +62 Elo [+58, +67], 58.9% of 10,000 games (3001 wins, 5775 draws, 1224
  losses) from real openings. Passed. +55 [+45, +65] in 1,000 longer games
  ([details](match_results_2026-12.md#version-090-against-080-31-december)).
- **40 moves in a fixed time, two threads:** +56 Elo [+48, +64] in 2,000 games, all played to the end. Passed.
  This is a repeat: in the first match (+45 [+37, +54]) three games broke off, probably because the
  Mac went onto its battery.
- **Real games:** 10,328 positions from 161 games (29 to 31 December). Passed, without a clear gain. Points
  given away per 100 moves: 0.80 → 0.82, change −0.02 [−0.19, +0.12]. With six or more pieces, 9,113 positions:
  0.66 → 0.57, change +0.09 [−0.01, +0.20], serious mistakes 166 → 148. With fewer pieces the new version seems to
  make more of them, 83 → 143, but 79 and 141 of these are no mistakes: they are positions with a bishop and the wrong
  rook's pawn, most from three drawn games. Every move draws there; 0.9.0 knows it, and Stockfish's score at one million
  positions does not. Of the 37 costly moves in lost games, the new version avoids 20, the old one 17.
- **Reasons:** 95.8% of 1,397 true [94.7%, 96.8%], as it expects itself (95.8%). Passed. On 30 December,
  before the new network, it was 95.5%.
- **Ready for testers:** engine-ready 1.1.0 from PyPI, on macOS: nothing to fix, nothing to look at, 11
  checks fine.
- **On Lichess afterwards:** 69 rated games at 3+2 on the server, all against other bots: 1 win,
  53 draws, 15 losses, 39.9%. That is a performance of 2785 ± 37, level with 0.8.0's 2802 ± 33,
  so the gain in the laboratory does not show here.

### 29 December 2026: version 0.8.0

Old version: 0.7.0. This covers the two steps below together and a faster search in
between; the engine plays the same moves as commit 0ec21cc.

- **Laboratory:** +166 Elo [+150, +184], 72.2% of 1,000 games (543 wins, 359 draws, 98
  losses). Passed.
- **Against another engine:** 74.0% of 160 games against Stockfish limited to 3190
  ([details](match_results_2026-12.md#version-080-29-december)).
- **Real games:** not repeated for the release; both steps passed on their own, below.
- **On Lichess afterwards:** see the next entry.

### 29 December 2026: faster and with a better second thread (commit 0ec21cc)

Old version: 512-wide network (commit 8a3158b, below). Two changes: the second
thread remembers what it learned between moves, and the hash table uses large memory
pages where the server offers them.

- **Speed on the bot's server:** 880,000 positions per second and thread against
  793,000 with two threads (+11%). With one thread, +7% to +15% in three runs. Same
  moves at the same number of positions.
- **Laboratory, second thread:** +11 Elo [+1, +22], 51.6% of 1,500 games with two
  threads each. Passed.
- **Laboratory, large pages:** +12 Elo [−0, +25], 51.8% of 1,200 games on the bot's
  server. Passed as a change of speed only. The two changes were not matched together.
- **Real games:** the same 5,509 positions, the new version with 11% more nodes.
  Passed: points lost per 100 moves 0.73 → 0.67, gain +0.06 [+0.03, +0.10]. Same move
  in 98%; new clearly better in 28 positions, old in 9. Serious mistakes 121 → 108. It
  is better or equal in every group of positions. This check uses one thread, so it
  shows only the gain from speed.
- **On Lichess afterwards:** 97 rated games at 3+2 in the first 21 hours, all against
  other bots: 4 wins, 73 draws, 20 losses, 41.8% against an average rating of 2860. That
  is a performance of 2802 ± 33. Rating 2639 → 2751. White 47.5%, Black 32.9%.

### 29 December 2026: 512-wide network (commit 8a3158b)

Old version: the same engine with the previous 256-wide network (commit 4dd5bdd).

- **Laboratory:** +116 Elo [+101, +132], 66.1% of 1,000 games. Passed. Played with
  the settings above and a different set of openings. More matches are in
  [match_results_2026-12.md](match_results_2026-12.md).
- **Laboratory, longer thinking:** +131 Elo [+105, +158], 131 wins, 146 draws and 23
  losses in 300 games at one million nodes per move (880,000 for the new version,
  which is slower).
- **Real games:** 5,509 positions from 93 games (28 and 29 December). Passed, but
  the gain is small and not certain: points lost per 100 moves 0.81 → 0.75, gain
  +0.06 [−0.04, +0.16]. Same move in 67%; new clearly better in 206 positions, old
  in 172. This looks like far less than the laboratory gain. Longer thinking does not
  explain it: see the second match.

  | Positions | Number | Old: points lost per 100 moves | New | Serious mistakes, old | New |
  |-----------|-------:|----:|----:|----:|----:|
  | All positions | 5509 | 0.81 | 0.75 | 135 | 116 |
  | 24 or more pieces | 1041 | 2.11 | 1.83 | 68 | 57 |
  | 16 to 23 pieces | 1571 | 1.08 | 1.03 | 54 | 46 |
  | Fewer than 16 pieces | 2897 | 0.20 | 0.22 | 13 | 13 |
  | With White | 2419 | 0.78 | 0.72 | 57 | 48 |
  | With Black | 3090 | 0.84 | 0.78 | 78 | 68 |
  | In lost games | 1715 | 0.85 | 0.87 | 49 | 50 |

  23 of the 24 lost games had a move that cost more than 5 points of 100. Asked
  again, the old version plays something much better in 10 of them and the new one
  in 9, so the new network does not cure those losses.

  The moves played in the games were better than either replay (0.47 points per 100
  moves, 66 serious mistakes): the bot has more time than the replay gives, thinks
  on the opponent's time and keeps its hash table between moves.
- **On Lichess afterwards:** it played no rated game; the version above replaced it the
  same day, before the bot's daily limit ended.
