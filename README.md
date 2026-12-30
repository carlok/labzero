<p align="center">
  <img src="LabZero-logo.png" alt="LabZero logo" width="220">
</p>

# LabZero

**[carlok.github.io/labzero](https://carlok.github.io/labzero/)**: watch it play, live

An original chess engine in Rust, with its own search and its own neural network. No
code or weights were copied from other engines.

**[Play it on Lichess](https://lichess.org/@/LabZeroBot0)** ·
**[Download](https://github.com/carlok/labzero/releases)** ·
**[Documentation](docs/README.md)** ·
**[Blog](https://carlok.github.io/blog/tag/labzero/)**

[![CI](https://github.com/carlok/labzero/actions/workflows/ci.yml/badge.svg)](https://github.com/carlok/labzero/actions/workflows/ci.yml)

LabZero is also an experiment: the engine is written and improved by AI assistants working
with a human: Cursor and Codex in June and July 2026, Claude since December. Changes are
tested in matches before they are kept, and the ideas that failed are
[recorded too](docs/results/match_results_2026-12.md).

## Ask it why

LabZero gives the reasons for its moves, and only those it has tested: it lets the opponent
pass to see what a move threatens, or takes a piece off the board to see whether the move
still works. There is no language model in it. Each reason comes with the probability that
it is true, and Stockfish checks how often they are: 95.5% of 1,386 reasons on 1,000 new positions.
AI assistants can ask it too, for one move or a whole game (`labzero mcp`).
["Why that move?"](docs/why.md)

## Strength

On Lichess the bot has a blitz rating of about 2700 (29 December 2026, nearly all games
against other bots, still rising). On the scale of the CCRL Blitz list we estimate about
3550 for version 0.8.0, from 440 games of our own; CCRL has not tested LabZero.
What these numbers mean, and how they were measured: [How strong is LabZero?](docs/strength.md)

## Download

Programs for Windows and Linux (x86-64) and for macOS (Apple Silicon) are on the
[releases page](https://github.com/carlok/labzero/releases). On Windows and Linux take
the `avx2` file if your processor is from about 2015 or later: it is faster. LabZero has no board of its
own: add it to a chess program such as Banksia or Cute Chess. The
[user manual](docs/guides/user_manual.md) explains how.

## Build it yourself

```bash
./scripts/build-host-engine.sh   # installs Rust if needed
./scripts/play-uci.sh            # prints the path to give to your chess program
```

The checks run in a container, so they give the same result everywhere:

```bash
./scripts/podman/build-image
./scripts/podman/ci
```

More under [building and testing](docs/guides/building_and_testing.md).

## What is where

| Path | Contents |
|------|----------|
| `engine/` | the engine ([architecture](docs/engine/architecture.md), [notes](docs/engine/engine_notes.md)) |
| `tools/` | match runner, self-play data and opening-book tools |
| `lichess_bot/` | the Lichess bot ([setup](docs/guides/bot_setup.md)) |
| `deploy/lichess/` | the bot as a service on a Linux server |
| `verifier/` | independent checks of the chess rules |
| `docs/` | [documentation](docs/README.md) |

## Licence

MIT, see [LICENSE](LICENSE). Two parts of the project page are other people's work under
the GPL: [Stockfish](site/stockfish/README.txt) and the
[pieces of the 2D board](site/pieces/README.txt).
