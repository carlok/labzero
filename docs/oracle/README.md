# Oracle reports

The Lichess bot writes its reports here when it runs with `--oracle-after-block`:
Stockfish's judgement of some of the moves just played. See
[daily operation](../guides/bot_operation.md#looking-for-mistakes-after-a-block-of-games).
Labels and other large files go to `data/oracle/`, which Git ignores.

Stockfish is only a judge here; none of its code or weights are in the engine. The June
2026 reports and workflow are in the [archive](../archive/2026-06/README.md).
