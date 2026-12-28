# UCI supported commands

Engine name: `labzero`

## Commands

| Command | Supported |
|---------|-----------|
| `uci` | yes — responds with `id`, options, `uciok` |
| `id version` | yes — semver from Cargo.toml (e.g. `0.4.0`) |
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

## Dev CLI (non-UCI)

```bash
labzero perft <depth> [fen]
```

Runs perft from optional FEN (default start position).

## Options

| Option | Type | Default | Notes |
|--------|------|---------|-------|
| `Hash` | spin (MB) | 64 | Transposition table size (1–4096) |
| `Threads` | spin | 1 | Lazy SMP workers (1–64); strength tests use **1** |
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

Search emits `info depth seldepth score nodes nps time pv` after each completed iterative-deepening iteration.

## Protocol matrix (Phase D2)

| `go` mode | Example | Expected |
|-----------|---------|----------|
| movetime | `go movetime 1000` | search ~1s, `bestmove` |
| depth | `go depth 8` | fixed depth, no clock stop |
| wtime/btime | `go wtime 30000 btime 30000 winc 2000 binc 2000` | allocates from clock |
| wtime + inc | `go wtime 10000 btime 10000 winc 500 binc 500` | increment bonus applied |
| infinite | `go infinite` | runs until `stop`; covered by raw async UCI tester |
| stop | `stop` during search | `bestmove` within ~1s in raw async tester |
| ucinewgame | after `stop` | clears TT, resets stop flag |
| Threads>1 | `setoption name Threads value 4` | Lazy SMP, shared TT |

Smoke: `./scripts/podman/verify-smoke` + gauntlet smoke after search/time changes.

## Strength measurement

Anchor ladder (comparable to beta): `THREADS=1 TC_MODE=movetime TC_SEC=1`.

Spot blitz: `TC_MODE=wtime TC_SEC=3 TC_INC=2`. Spot rapid: `TC_SEC=10 THREADS=4`.
