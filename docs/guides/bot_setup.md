# Lichess bot: setup

`lichess_bot/bot.py` connects the engine to Lichess: it accepts and sends
challenges, plays the games and keeps to Lichess's daily limits. This page takes you
to the first game. Then see [settings](bot_settings.md) and
[daily operation](bot_operation.md). To run it as a service on a Linux server, follow
[deploy/lichess/README.md](../../deploy/lichess/README.md).

## 1. The account

Use a separate Lichess account that has never played a game. Turning it into a BOT
account cannot be undone, and Lichess refuses accounts that have already played.

Logged in as that account, create a token at
<https://lichess.org/account/oauth/token> with these permissions:

- `bot:play`
- `challenge:read`
- `challenge:write`

Put it in `lichess_bot/.env`, which Git ignores:

```bash
cp lichess_bot/.env.example lichess_bot/.env
chmod 600 lichess_bot/.env
```

```bash
LICHESS_TOKEN=lip_xxxxx
```

Then turn the account into a BOT account, once:

```bash
set -a
source lichess_bot/.env
set +a
curl -X POST -d '' -H "Authorization: Bearer ${LICHESS_TOKEN}" \
  https://lichess.org/api/bot/account/upgrade
```

If a game later fails with `This endpoint can only be used with a Bot account`, this
step has not been done.

## 2. The engine

The bot plays with its own copy of the engine, so that building a new version does not
disturb a game. This builds the engine and refreshes the copy, `lichess_bot/bin/labzero`:

```bash
./scripts/build-host-and-bot-engine.sh
```

A program downloaded from GitHub also works. On macOS it needs permission first:

```bash
xattr -d com.apple.quarantine lichess_bot/bin/labzero
chmod +x lichess_bot/bin/labzero
```

## 3. The settings file

```bash
cp lichess_bot/config.example.toml lichess_bot/config.toml
```

Set at least these. `threads` must not be more than the computer's cores.

```toml
engine = "lichess_bot/bin/labzero"
threads = 2
hash_mb = 256
```

## 4. Test without Lichess

The engine plays 20 half-moves against itself. The first run creates the Python
environment.

```bash
lichess_bot/run-local.sh --dry-run
```

It should end with `[IDLE] dry-run PASS (20 plies)`.

## 5. First game

One casual game against another bot, then stop:

```bash
lichess_bot/run-local.sh --challenge-loop --unrated --games 1
```

Run the account in one place only. Two copies with the same token answer the same
challenges and play the same games.

## Files

| Path | Contents | In Git |
|------|----------|--------|
| `lichess_bot/config.example.toml` | every setting, with comments | yes |
| `lichess_bot/config.toml` | your settings | no |
| `lichess_bot/.env` | token and notification secrets | no |
| `lichess_bot/bin/` | the bot's copy of the engine | no |
| `lichess_bot/local/` | games, logs, counters, control files | no |
