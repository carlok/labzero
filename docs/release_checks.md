# Release checks

Every new version goes through two checks before it replaces the old one, and
both results are recorded below, good or bad.

1. **Laboratory:** a match between the new and the old version. This decides.
2. **Real games:** both versions choose a move in every position of the bot's
   recent Lichess games, and Stockfish judges the choices. This shows where the
   new version is better or worse, and which losses it would have avoided.

After about 100 rated games with the new version, its Lichess result is added.

## How to run them

Build both versions the same way (`cargo build --release -p labzero`, the old one
from its tag or commit in a separate worktree) and keep the machine otherwise
idle. First the usual tests: `cargo test --release --workspace`, and the Python
tests in the container (`./scripts/podman/ci`).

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

About half an hour for 90 games. Two million nodes per move for the old version,
roughly what the bot's server manages at 3+2, and the same time for the new one.
Use `--limit 500` for a quick look. **Pass:** the gain is not clearly negative.
Look at any group of positions where the new version is worse, and at the moves
that lost games.

The positions come from games an older version played, which can flatter the new
one a little, so this check cannot replace the match.

## Record

Newest first.

### 29 December 2026: 512-wide network (commit 8a3158b)

Old version: the same engine with the previous 256-wide network (commit 4dd5bdd).

- **Laboratory:** +116 Elo [+101, +132], 66.1% of 1,000 games. Passed. Played with
  the settings above and a different set of openings. More matches are in
  `match_results_2026-12.md`.
- **Real games:** running.
- **On Lichess afterwards:** not yet known. Rating before: 2639.
