# Engine rebuild (December 2026)

Match results are in [match_results_2026-12.md](../results/match_results_2026-12.md) and
[match_results_2027-01.md](../results/match_results_2027-01.md).

## What was wrong before

| Finding | Evidence |
|---------|----------|
| Static exchange evaluation was broken: a rook taking a free pawn scored −400 | ten hand-computed cases in `see.rs` |
| First move cost about 500 ms extra | attack tables were built on first use |
| Opening book played the first legal move after leaving its line | `book.rs`, now a lookup by position |
| Depth 7–10 in a second | pseudo-legal generation, full re-evaluation, no effective reductions |

## Search (`engine/src/search.rs`)

Principal variation search with aspiration windows. Whole-node pruning: reverse
futility, razoring, null move, ProbCut. Per move: late-move pruning, futility,
history and exchange pruning, logarithmic late-move reductions, singular
extensions with multicut. Move ordering uses quiet history split by whether the
from and to squares are attacked, continuation history (1, 2 and 4 plies back)
and capture history. The static evaluation is corrected by what earlier searches
found for the same pawn structure, the same pieces per side and the last move.

These are published, widely used methods. The code is original, and so are the constants
in `tune.rs`, which were set by our own matches. The piece values that weigh exchanges
(`see.rs`) are common ones.

With several threads, each one keeps its history tables from one move to the next.
Until 29 December only the first did, and the others started from nothing on every
move: +11 Elo [+1, +22] with two threads.

Nearly every hash table lookup misses the processor's caches, and with 4 kB memory
pages it also has to look up the address. On Linux the table uses 2 MB pages if an
administrator has set enough aside (`deploy/lichess/README.md`): 11% faster with two
threads on the bot's server, same moves.

## Evaluation (`engine/src/nnue.rs`)

768 piece-square inputs per side, mirrored by king file → 512 → 8 outputs chosen
by piece count. The format also allows separate weights for four king zones; the
network in use has one set for all, because zones have not won a match yet.
Weights started from random numbers. Training data: 184 million positions, all from
labzero's own self-play at 4,000 nodes per move, labelled with its own scores and, to a
small part, the game results. Since version 0.9.1 training goes over them 40 times; 0.9.0
stopped after 10, which was too early: the error on held-out self-play fell from 3.72% to
3.68%, and the network gained about 20 Elo at no cost in speed
([matches](../results/match_results_2027-01.md)).

Up to version 0.8.0, 2% of the positions were public ones with Stockfish evaluations.
They are gone; a few of them, kept apart, only measure the error. Two indirect traces are
left. The scores come from earlier labzero networks, and those had learned partly from
such evaluations. And about a quarter of the newest games start from real positions that
were picked as level by Stockfish's evaluation. More self-play made up for them and more: see the
[match results](../results/match_results_2026-12.md#towards-version-090-31-december).

Two lessons. Width needs data: trained on analysis positions alone, a 512-wide
network had lower error on held-out ones and still lost to a 256-wide one; with
110 million positions, mostly self-play, it won although it searches about 12%
fewer nodes per second.
And rounding to integers cost about 8 centipawns per evaluation, so the last 30%
of training now runs with rounded weights.

When a king crosses the middle of the board (or changes zone, in a network with
zones), the first layer has to start again. It then takes the last sums seen for
that king position and applies only the pieces that differ.

## Clock

Sudden death, increment and moves-to-go all go through `time.rs`. A `movetime`
sent together with clocks, as the Lichess bot does, is a cap, not a target. Extra
time goes to moves where the best move keeps changing, takes few of the nodes or
loses score. `go free F bank B` handles events with a fixed allowance per move
plus a reserve for the game.

## Tools

| Tool | Use |
|------|-----|
| `tools/src/bin/matchrun.rs` | matches on a clock or at fixed nodes, paired statistics, SPRT, SPSA |
| `tools/src/bin/datagen.rs` | self-play training data, from random openings and real positions |
| `scripts/make-openings.py` | picks starting positions from public evaluated positions |
| `tools/src/bin/prep.rs` | convert evaluated positions |
| `tools/src/bin/bookgen.rs` | opening book from our own searches |
| `engine/src/polyglot.rs` | reads Polyglot books: set `BookFile` to a `.bin` file and `OwnBook` to true |
| `scripts/nnue-train.py` | network trainer (`.venv-host-test`) |

## Removed

Removed from the engine in December 2026: the `LABZERO_NNUE*` and `LABZERO_ROOT_POLICY`
environment variables and the `labzero selfplay` command. `NnueFile` and
`tools/src/bin/datagen.rs` replace them. The scripts that needed them are gone too
(`host-sprint-*.sh`, `host-kill-sprint.sh`, `host-nnue-*`, `host-policy-*`, `host-oracle-train.py`);
the last commit that has them is `9b7b4f1`.

The hand-written evaluation, `NnueFile=none`, `LABZERO_EVAL_PARAMS` and `host-spsa.sh`, which
tuned it, followed on 31 December 2026. The network had made them superfluous. The code also called its
middlegame piece-square tables original, and they were not: they are those of Tomasz
Michniewski's [Simplified Evaluation Function](https://www.chessprogramming.org/Simplified_Evaluation_Function),
published for anyone to use.
