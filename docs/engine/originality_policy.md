# Originality policy

## Engine core (`engine/`)

**Forbidden**

- Copying or closely imitating source from Stockfish, Leela Chess Zero, Ethereal, Komodo, Berserk, Crafty, or other engines
- Engine-derived NNUE weights, evaluation terms, search heuristics as code, or precomputed tables copied from existing engines
- Chess move-generation or evaluation crates in the engine core
- Using Stockfish **source** as a reference implementation

**Allowed**

- General algorithms: bitboards, negamax, alpha-beta, perft, move ordering
- Published values and tables, if their author is named where they are used
- Public specs: chess rules, UCI, FEN, perft result tables (for testing only)

## The network

The weights in `engine/nets/default.lzc` are our own: training started from random
numbers, with our own trainer. The training data are public positions with Stockfish's
evaluations and, for the larger part, games the engine played against itself. So
Stockfish served as a teacher for some of the data; none of its code or weights are in
the engine. Details are in the [engine notes](engine_notes.md).

## Verifier and tooling (`verifier/`, `tournaments/`)

**Allowed and encouraged**

- `python-chess`, `cozy-chess`, `shakmaty` for independent cross-checks
- Stockfish **binary** as opponent/oracle (never source)
- CuteChess, Fastchess, fuzzing frameworks

The engine under test must stand alone; verifiers compare behavior, not shared code.
