# Lichess bot: settings

Settings are read from `lichess_bot/config.toml` when the bot starts.
[`config.example.toml`](../../lichess_bot/config.example.toml) lists all of them with
comments; the values below are the ones in that file. Secrets go in `lichess_bot/.env`,
never here.

## Engine and clock

```toml
engine = "lichess_bot/bin/labzero"
threads = 4              # not more than the computer's cores
hash_mb = 64
# ponder = true          # think during the opponent's turn too
move_overhead_ms = 500   # kept back on every move for the network
# max_movetime_ms = 5000 # cap per move
```

The bot plays standard chess at one speed, 3+2 by default (`clock_limit`,
`clock_increment`). It declines challenges at another speed, and casual ones when it
runs with `--rated`, or the other way round. It plays one game at a time: keep
`max_parallel_games = 1`, because the engine is meant to have the computer to itself.

## Who may challenge the bot

```toml
accept_from = "any"   # any, human or bot
# min_rating = 1800
# max_rating = 2300
```

A human who challenges while a game is running gets the answer "busy", and the
operator a notification.

## Choosing opponents

With `--challenge-loop` the bot looks for opponents among the bots that are online.

```toml
min_blitz_games = 20
allow_provisional = false
target_rating_min_delta = -100   # relative to our own rating
target_rating_max_delta = 250
target_expected_score_min = 0.35
target_expected_score_max = 0.60
fallback_blitz_rating = 1950     # used while our own rating is provisional
use_fallback_rating_when_provisional = true
challenge_color = "random"       # random, white or black
```

The expected score is worked out from the two ratings; it only leaves out opponents
that are too weak or too strong.

The Lichess rating ignores casual games and lags behind an engine that has just
improved. If `strength_file` is set, the bot keeps its own estimate from its results
and looks for opponents around that. In rated play the estimate stays within 300
points of the Lichess rating.

```toml
challenge_wait_sec = 30          # give up on an unanswered challenge after this
challenge_interval_sec = 90
cancel_stale_outgoing_challenges = true
opponent_cooldown_sec = 1200     # do not play the same bot again within this time
first_move_timeout_sec = 60      # abort if the opponent does not start
max_challenge_attempts_per_cycle = 8
```

Bots that did not answer are remembered for 12 hours and asked last.

## Daily limits

```toml
max_bot_challenges_per_day = 100
bot_challenge_quota_margin = 10
```

The bot stops after the first number minus the second. A margin of 10 leaves ten games
a day for other uses; 0 uses all of them. How the limits work is explained under
[daily operation](bot_operation.md#lichesss-daily-limits).

## Chat

```toml
hello = "Hi! I'm {me}. Good luck!"
goodbye = "Good game!"
chat_rooms = ["player"]          # add "spectator" to show the chat to people watching
```

`{me}` and `{opponent}` are replaced by the names. Do not put a link in these texts,
not even a bare `github.com/...`: Lichess silently drops bot chat that contains one,
although it answers that all is well. The bot warns at startup if it finds a link.

## Draws and resigning

```toml
resign_enabled = false
offer_draw_enabled = false
accept_draw_enabled = true
accept_draw_losing_score = -100
accept_draw_equal_score = 25
accept_draw_equal_pieces = 8
accept_draw_min_ply = 40
accept_draw_low_time_sec = 10
accept_draw_low_time_score = 100
```

The bot accepts a draw only if it is clearly worse, if the position is nearly equal
late in the game with few pieces left, or if it is very short of time and not clearly
winning. Scores are in hundredths of a pawn. Try resigning and draw offers in casual
games before using them in rated ones.

## Opening books and endgame tables

```toml
polyglot_books = []              # Polyglot .bin files; the first one has priority
polyglot_max_depth = 20
opening_first_move = "book"      # book, e4 or d4 (only if the book has it)
syzygy_paths = []                # folders with Syzygy tables
syzygy_max_pieces = 7
```

Without books and tables the engine chooses every move. With tables, the bot looks up
positions with few enough pieces before it asks the engine: wins before draws before
losses, the fastest win, and in lost positions the longest resistance. Neither books
nor tables are part of this repository.

## Notifications

```toml
notify_provider = "none"         # none or telegram
notify_busy_human_challenge = true
notify_radar_after_game = true   # where the bot stands among the online bots
notify_block_summary = true      # result of a --games N block
```

For Telegram, put these in `lichess_bot/.env`:

```bash
LABZERO_NOTIFY_TELEGRAM_TOKEN=123456:abc
LABZERO_NOTIFY_TELEGRAM_CHAT_ID=123456789
```

The bot sends one message when a game starts and one when it ends:

> 🟢 **WIN** · game 97/100<br>
> ⚪ White against **SomeBot** 2773<br>
> 📈 Rating 2737 → **2744** (+7)<br>
> 🏁 Checkmate, 54 moves · [see the game](https://lichess.org)

97/100 is the 97th game against a bot out of the 100 that Lichess allows in 24 hours.
Those hours begin with the first game after the last 24 are over, not at midnight.
Games against people do not count and have no number.

A failed notification is logged and never stops a game. To test:

```bash
lichess_bot/run-local.sh --notify-test --notify-test-text "LabZero test"
```
