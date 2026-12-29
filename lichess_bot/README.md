# LabZero Lichess bot

Connects the engine to Lichess with the Bot API. It plays every game of
[LabZeroBot0](https://lichess.org/@/LabZeroBot0).

- [Setup](../docs/guides/bot_setup.md): account, token, first game
- [Settings](../docs/guides/bot_settings.md): opponents, draws, books, chat, notifications
- [Daily operation](../docs/guides/bot_operation.md): running, stopping, daily limits, results
- [As a service on a Linux server](../deploy/lichess/README.md)

Quick test without Lichess:

```bash
lichess_bot/run-local.sh --dry-run
```

Unit tests, which do not contact Lichess either:

```bash
./scripts/podman/run python3 -m pytest -q --no-cov lichess_bot/tests
```
