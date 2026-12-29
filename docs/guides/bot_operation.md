# Lichess bot: daily operation

The commands below run in the foreground. On a server the bot runs as a service: see
[deploy/lichess/README.md](../../deploy/lichess/README.md).

## Ways to run it

| Command (`lichess_bot/run-local.sh …`) | What it does |
|---|---|
| `--listen --unrated` | waits for challenges |
| `--challenge SomeUser --unrated` | challenges one or more players, then waits |
| `--challenge-loop --unrated` | looks for bots to play, one after the other |
| `--challenge-loop --unrated --closest-superior` | always the closest stronger bot |
| `--dry-run` | test without Lichess |

Rated games must be asked for with `--rated`. Add `--games N` to stop after N finished
games.

Do not close the terminal during a game. The first Ctrl-C waits for the game to end; a
second one quits at once.

## Stopping after the current game

Write this to `lichess_bot/local/challenge-control.json`:

```json
{"stop_after_current_game": true}
```

The bot finishes its game and sends no new challenge. Set it to `false`, or remove the
file, to continue. Do this before stopping the service: stopping it during a game
abandons the game.

## Avoiding an opponent

List it in `lichess_bot/local/avoid-bots.json`. This applies to challenges in both
directions.

```json
{"bots": ["SomeBot", "AnotherBot"]}
```

## Lichess's daily limits

A bot may play 100 games against bots and send 200 challenges to bots per 24 hours.
Each limit has its own 24 hours. They begin with the first game or challenge after the
last 24 hours ended, not at midnight.

- Being refused does not make the wait longer.
- A refusal because of the 100 games still uses up one of the 200 challenges.
- At 3+2 the bot plays about six games an hour, so it plays for about 16 hours and
  then waits for about 8.

The bot counts both limits in `lichess_bot/local/challenge-quota.json`, which survives
a restart. It stops at its own limit or at 198 challenges, and goes on seconds after
the 24 hours end. If Lichess refuses earlier and says for how long, it waits exactly
that long.

## Games and results

Finished games are saved as PGN files in `lichess_bot/local/pgn/`.

To count the finished rated 3+2 games in blocks of ten:

```bash
lichess_bot/.venv/bin/python -m lichess_bot.ladder_stats --games 30 --block 10
```

## Where the bot stands among the others

`run-radar.sh` reads the list of online bots and reports their number, the spread of
their blitz ratings, our place among them and the nearest stronger ones. It is a
separate program and never touches a game.

```bash
lichess_bot/run-radar.sh --once
lichess_bot/run-radar.sh --notify --notify-interval-min 60
```

Its records go to `lichess_bot/local/bot-radar/`, one file per day.

## Looking for mistakes after a block of games

`--oracle-after-block`, together with `--games N`, lets Stockfish judge some of the
moves just played and lists the worst ones. It needs `STOCKFISH` to point to the
program. The labels go to `data/oracle/` and the report to `docs/oracle/`. To compare
two engine versions on real games, use the
[release checks](../results/release_checks.md) instead.
