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
numbers, with our own trainer. The training data are games the engine played against
itself, labelled with its own scores. Up to version 0.8.0 a small part (2%) were public
positions with Stockfish's evaluations, so Stockfish served as a teacher there, and the
engine that scored the newer games had learned from them. Some of those games also start
from positions that Stockfish's evaluation called level. None of Stockfish's code or
weights are or were in the engine. Details are in the [engine notes](engine_notes.md).

## Verifier and tooling (`verifier/`, `tournaments/`)

**Allowed and encouraged**

- `python-chess`, `cozy-chess`, `shakmaty` for independent cross-checks
- Stockfish **binary** as opponent/oracle (never source)
- CuteChess, Fastchess, fuzzing frameworks

The engine under test must stand alone; verifiers compare behavior, not shared code.
