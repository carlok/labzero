# User manual: playing against LabZero

LabZero is a chess engine without a board of its own. You play it either on Lichess or
through a chess program that supports the UCI protocol. It is much
stronger than nearly all human players, so give it little time or a small depth if you
want a chance.

## On Lichess

The bot is [LabZeroBot0](https://lichess.org/@/LabZeroBot0). It plays rated standard
games at 3+2, one at a time. So far it has only played other bots, but people can
challenge it too. If it is busy, your challenge is declined: try again a few minutes later.

## On your computer

### 1. Get the engine

Download it from [GitHub Releases](https://github.com/carlok/labzero/releases), or
[build it yourself](building_and_testing.md). On macOS and Linux, make the download
executable and test it:

```bash
chmod +x labzero-0.9.0-macos-aarch64
printf 'uci\nisready\nquit\n' | ./labzero-0.9.0-macos-aarch64
```

The last line should be `readyok`.

The macOS program is not signed by Apple, so macOS blocks it at first: right-click it,
choose Open and confirm. To check a download, compare it with the `.sha256` file next to
it.

### 2. Add it to a chess program

| Program | Platform |
|---------|----------|
| [Banksia](https://banksia.info/) | Windows, macOS, Linux |
| [Cute Chess](https://github.com/cutechess/cutechess/releases) | Windows, macOS, Linux |
| [Lucas Chess](https://lucaschess.blogspot.com/) | Windows |
| [Arena](http://www.playwitharena.de/) | Windows |

In Banksia, for example: Engines → Install / Add UCI engine, choose the LabZero file,
protocol UCI, then start a new game Human vs Engine. If you built the engine yourself,
`./scripts/play-uci.sh` prints its path.

### 3. Settings worth changing

| Option | Advice |
|--------|--------|
| `Threads` | number of cores to use; more is stronger |
| `Hash` | memory in MB; 256 is plenty for normal games |
| `OwnBook`, `BookFile` | opening book of your own (`.bin` in Polyglot format) |

All options are listed under [UCI commands](../engine/uci_supported.md).

### 4. Ask why

LabZero can give the reasons for a move, each with the probability that it is true. Chess
programs have no button for this yet, so start LabZero in a terminal and type:

```text
position startpos moves e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 f3g5
why
why Nxe4
```

The first `why` explains LabZero's own move, the second the move you name. In place of
`startpos moves …` you can give any position as `fen …`. More: ["Why that move?"](../why.md).

## Problems

| Problem | Solution |
|---------|----------|
| "This engine doesn't support any protocol" on macOS | the file is a Linux program, for example `.cargo-target/release/labzero` from the container; use the macOS download or `target/release/labzero` |
| The engine does not start | check that the file is executable; on macOS allow it as described above |
| No moves appear | make sure the engine is set up as UCI, not WinBoard/XBoard |
| Illegal move or crash | please [open an issue](https://github.com/carlok/labzero/issues) with the position (FEN) and the move |
