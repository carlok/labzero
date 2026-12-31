# Architecture

How the parts of the repository fit together. How the engine thinks is in the
[engine notes](engine_notes.md).

## Engine (`engine/`)

| Module | Role |
|--------|------|
| `uci.rs` | UCI commands and options; one worker thread searches, so `stop` is always answered |
| `board.rs`, `make_unmake.rs` | Position, hash keys, repetition and draw rules; making and taking back moves |
| `square.rs`, `piece.rs`, `color.rs`, `mov.rs`, `zobrist.rs`, `fen.rs` | Basic types, hash keys, FEN |
| `movegen.rs`, `magic.rs` | Legal moves and attack tables |
| `search.rs` | Principal variation search, move ordering, pruning and extensions |
| `smp.rs` | Several threads on one search, sharing the hash table |
| `tt.rs` | Lock-free hash table, in 2 MB memory pages on Linux if available |
| `see.rs` | What a sequence of captures on one square gains or loses |
| `nnue.rs` | The neural network that evaluates positions (`engine/nets/default.lzc`, built in) |
| `eval.rs`, `params.rs` | Old hand-written evaluation, used only with `NnueFile=none`; tables by Tomasz Michniewski |
| `time.rs` | How long to think |
| `why.rs` | Reasons for a move, each tested by experiment (["Why that move?"](../why.md)) |
| `review.rs` | The turning points of a game, with their reasons |
| `mcp.rs` | `labzero mcp`: lets AI assistants ask for both |
| `book.rs`, `polyglot.rs` | Optional opening books, off by default |
| `tune.rs` | Search constants, adjustable for tuning matches |
| `perft.rs` | Move counts for checking the move generator |

Positions are stored as bitboards, with a table from square to piece beside them.

## Chess rules

All of them: castling, en passant, promotion to any piece, checkmate, stalemate, the
fifty-move rule and threefold repetition. The engine itself has no endgame tables and
does not resign; the Lichess bot can do both. It reports one best line (no multi-PV).

The move generator is checked against known move counts, for example 119,060,324
positions six half-moves from the start, and against three independent programs.

## Everything else

| Path | Role |
|------|------|
| `web/` | The engine built for web pages: reasons in the browser |
| `verifier/` | Independent checks in Python (`python-chess`) and Rust (`cozy-chess`, `shakmaty`) |
| `tools/` | Match runner, self-play data, data conversion, opening-book builder |
| `scripts/nnue-train.py` | Trains the network |
| `lichess_bot/` | The bot: talks to Lichess and runs the engine as a separate program |
| `deploy/lichess/` | The bot as a service on Linux |
| `tournaments/` | Fastchess and Cute Chess scripts |
| `experiments/puzzle/` | Small studies on puzzles |
