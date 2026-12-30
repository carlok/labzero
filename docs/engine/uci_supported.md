# UCI supported commands

Engine name: `labzero`

## Commands

| Command | Supported |
|---------|-----------|
| `uci` | yes — responds with `id`, options, `uciok` |
| `id version` | yes — semver from Cargo.toml (e.g. `0.8.0`) |
| `isready` | yes — responds with `readyok` |
| `ucinewgame` | yes — clears transposition table |
| `position startpos` | yes |
| `position startpos moves ...` | yes |
| `position fen ...` | yes |
| `position fen ... moves ...` | yes |
| `go` | yes — supports `depth`, `movetime`, `wtime`, `btime`, `winc`, `binc`, `movestogo`, `nodes`, `infinite`, `ponder`, and a per-move allowance plus a reserve, `free <ms> bank <ms>` |
| `ponderhit` | yes — the pondered search continues on our own clock |
| `stop` | yes |
| `quit` | yes |

## `why` (not part of the UCI standard)

`why [json] [nodes <n>] [<move>]` explains the best move, or the given one (`g1f3` or
`Nf3`), in the current position. Every answer line starts with `why`; the last is
`why end`. `stop` ends it early. The default is 50,000 nodes per look. It has a hash table
of its own, so it does not change how the engine plays afterwards. What the reasons mean and
how often they are true: ["Why that move?"](../why.md).

## Dev CLI (non-UCI)

```bash
labzero perft <depth> [fen]
```

Runs perft from optional FEN (default start position).

```bash
labzero mcp
```

Answers AI assistants over the Model Context Protocol instead of UCI:
[how to set it up](../why.md#from-an-ai-assistant).

## Options

| Option | Type | Default | Notes |
|--------|------|---------|-------|
| `Hash` | spin (MB) | 64 | Transposition table size (1–4096) |
| `Threads` | spin | 1 | Search threads (1–64) |
| `Ponder` | check | false | Accepted for GUIs; pondering is driven by `go ponder` |
| `OwnBook` | check | false | Enable opening book |
| `BookFile` | string | — | UCI move lines from the start position; `!` marks an opponent's move |
| `NnueFile` | string | embedded | Replace the built-in network (`none` = hand-written evaluation) |
| `MoveOverhead` | spin (ms) | 10 | Taken off every clock |
| `PlyCap` | spin | 0 | The game is drawn at this ply (for events that cap game length); 0 = no cap |

`go free F bank B`: `F` ms are free on every move and do not carry over; `B` is
one reserve for the whole game, spent only beyond `F`.

With `LABZERO_TUNE` set in the environment, `uci` also lists the search
constants in `engine/src/tune.rs`; they can be set by name either way.

Search emits `info depth seldepth score nodes nps time pv` after each completed iterative-deepening iteration. If the search is cut short after an iteration has found a better move, a last line shows that move with `score ... lowerbound`, so the last `pv` always starts with `bestmove`.

## Protocol matrix

| `go` mode | Example | Expected |
|-----------|---------|----------|
| movetime | `go movetime 1000` | search ~1s, `bestmove` |
| depth | `go depth 8` | fixed depth, no clock stop |
| wtime/btime | `go wtime 30000 btime 30000 winc 2000 binc 2000` | allocates from clock |
| wtime + inc | `go wtime 10000 btime 10000 winc 500 binc 500` | increment bonus applied |
| infinite | `go infinite` | runs until `stop`; covered by raw async UCI tester |
| stop | `stop` during search | `bestmove` within ~1s in raw async tester |
| ucinewgame | after `stop` | clears TT, resets stop flag |
| Threads>1 | `setoption name Threads value 4` | several threads, shared hash table |

Smoke: `./scripts/podman/verify-smoke` + gauntlet smoke after search/time changes.
