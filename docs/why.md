# "Why that move?"

LabZero can say why it plays a move, and how sure it is of each reason. No language
model is involved: the engine tests a reason before giving it, and Stockfish, a
stronger engine, then checks how often the reasons are true. That share is published
here and measured again for every version.

After 1. e4 e5 2. Nf3 Nc6 3. Bc4 Nf6 4. Ng5:

> **4… d5**: 50 points of 100 for Black.
> - It threatens dxc4, which would win a bishop. (99% sure)
> - It meets White's threat of Nxf7. (99% sure)
> - Not Nxe4, because of Bxf7+: Black would have 28 points of 100. (88% sure)

## Try it

The [project page](https://carlok.github.io/labzero/) explains the moves of the game the bot
is playing. It also reviews a game of yours, in your browser.

`why` is in version 0.9.0 and later ([download](https://github.com/carlok/labzero/releases)).

In the engine, after any `position` command:

| Command | Answer |
|---|---|
| `why` | the best move and its reasons |
| `why Nxe4` or `why f6e4` | the reasons for or against that move |
| `why nodes 100000` | with longer tests (the default is 50,000 positions per look) |
| `why json` | the same with everything needed to repeat each test |

Every line starts with `why`, and the last one is `why end`. `why` is not part of the UCI
standard. Chess programs ignore it, and it does not change how LabZero plays.

### From an AI assistant

A language model explains chess fluently, but does not tell you which of its reasons are
wrong. `labzero mcp` lets an assistant such as Claude ask LabZero for tested reasons, through the
[Model Context Protocol](https://modelcontextprotocol.io/). It offers two tools:
`explain_move`, and `review_game`, which finds the turning points of a whole game. In the
assistant's settings, with the path to the LabZero program on your computer:

```json
{ "mcpServers": { "labzero": { "command": "/path/to/labzero", "args": ["mcp"] } } }
```

Then paste a game and ask what went wrong. LabZero itself runs on your computer. An
assistant may still add remarks of its own; LabZero reminds it, with every answer, to say so.

## How a reason is tested

Each reason is a claim that can turn out false. LabZero changes one thing, searches
again, and compares the result with the move it is explaining.

| Reason | The experiment |
|---|---|
| It threatens … | the opponent passes, and we play the threat |
| If they take it, then … | the opponent takes a piece that looks free, and we reply |
| It meets the threat of … | we pass, and the opponent plays the threat |
| Not …, because of … | we play the other move, and the opponent replies |
| No other move comes close | we play the next best move |
| It relies on the knight on … | that piece is taken off the board: is the move still good? |
| … was better | for a given move: we play the best one instead |
| … would do as well | said when there is no other reason: the other move must make next to no difference |

Results are in points of 100: 100 is a certain win, 50 a certain draw. Every experiment
is done twice, the second time with four times as many positions, and both must point the
same way. From the size of the effect in both, LabZero works out the probability that the
reason is true. It stays silent below 80%.

When a capture is involved it also says what it wins, such as "a knight for a pawn". That is
counted from the exchanges on that square, less what the explained move took itself. In 250
practice cases Stockfish's own line won at least as much, give or take a pawn, in 95%. Moves
given "for example" are LabZero's own main line, not a tested claim.

## How often is it wrong?

**About 1 in 25. In the exam 96.0% of the reasons were true.** It used 1,000 positions that
played no part in building this: 500 from public Lichess evaluations, 500 from the bot's own
games. In 200 of them LabZero had to explain a random move instead of its own. It gave 1,391
reasons and expected 95.7% of them to be true. Measured with version 0.9.1 on 1 January 2027.

| Reason | Given | True | LabZero expected |
|---|---:|---:|---:|
| It threatens … | 227 | 96.9% | 96.2% |
| If they take it, then … | 72 | 95.8% | 96.1% |
| It meets the threat of … | 218 | 95.4% | 95.7% |
| Not …, because of … | 501 | 96.8% | 96.1% |
| No other move comes close | 73 | 91.8% | 94.4% |
| It relies on … | 124 | 95.2% | 92.8% |
| … was better | 86 | 95.3% | 96.4% |
| It allows … | 86 | 95.3% | 96.1% |
| It mates | 4 | 100% | 100% |
| **All** | **1,391** | **96.0%** (94.8% to 96.9%) | **95.7%** |

The range allows for chance and for reasons that share a position. The smaller rows are
less certain: with 73 reasons, 91.8% could also be 83% or 96%.

**It knows when it is unsure:**

| LabZero says it is … sure | Given | True |
|---|---:|---:|
| 80% to 90% | 201 | 83.1% |
| 90% to 95% | 154 | 92.9% |
| 95% to 98% | 371 | 98.7% |
| 98% or more | 665 | 99.1% |

**Sometimes there is no reason.** In 276 of the 1,000 positions none passed. In 228 of them
LabZero says instead that another move would do as well, and in 96.9% of those Stockfish
finds less than 5 points between the two moves. These answers are not counted as reasons
above. In the other 48 positions it says nothing.

**The tests make the difference.** On 160 practice positions, reasons given without any test
were true 37% of the time, and with a single test 79%.

**What counts as true.** Stockfish 19 repeats the same experiment with 400,000 positions
per search. The reason is true if the effect goes the same way and is at least 5 points
of 100.

**What this does not measure.** Whether the reasons are the ones a teacher would choose,
whether they help anybody, or whether they are complete. A true reason can still be a
dull one. Reasons about plans, pawn structure or the safety of the king are not covered
yet.

Repeat it with `scripts/check-reasons.py`.

## Take the same exam

Another engine, a chess tool or a language model can have its reasons checked in the same
way. Write them to a file, for any of the positions in `tools/why_exam.txt`:

```json
[{ "fen": "8/5p2/…", "move": "e2d3",
   "reasons": [{ "kind": "threat", "says": "Kc4" },
               { "kind": "instead", "says": "Kd1 Kxe5" }] }]
```

| `kind` | The claim | `says` (moves as `Nxe5` or `f3e5`) |
|---|---|---|
| `threat` | after the move, if the opponent passed, we would play this | our move |
| `meets` | if we passed, the opponent would play this | their move |
| `instead` | this other move is worse, because of this reply | our move, their reply |
| `taken` | the opponent can take this, but we have an answer | their move, our reply |
| `relies` | without the piece on this square the move would be a mistake | the square |
| `only` | every other move is clearly worse | nothing |

```bash
scripts/check-reasons.py --answers theirs.json
```

The script needs Stockfish and the Python package `chess`. It plays each experiment and
prints the share of true reasons. A reason with an impossible move counts as false. LabZero's
own answers, written in this form, give exactly the same experiments as before.

**A first, small try (30 December 2026).** Three language models explained the same 40 moves
as LabZero, without an engine. They were told how reasons are tested, and to give up to three
per move, only if at least 80% sure. The game counts as decided if Stockfish gives one side
95 points or more:

| | Reasons | True, game still open | True, game decided |
|---|---:|---:|---:|
| LabZero | 80 | 54 of 59 | 20 of 21 |
| Claude Opus 5.6 | 44 | 25 of 25 | 9 of 19 |
| Claude Sonnet 5.6 | 28 | 14 of 15 | 5 of 13 |
| Claude Haiku 5.5 | 8 | 4 of 5 | 1 of 3 |

While the game was open, the two larger models were no less reliable than LabZero; they gave
fewer reasons. When it was decided they often did not notice, and explained a threat that no
longer changed anything.

This is too small to rank anyone. We split the positions only after seeing the answers. The
kinds of reasons are LabZero's own, only moves for which it had a reason were used, and each
model had one try.

## How good is the game review?

A review looks at every move, then explains up to six turning points, the most expensive
first. Checked on 60 public Lichess games that played no part in building it (rapid and
blitz, players rated 1090 to 2190, 1620 on average), with Stockfish judging all moves:

| | |
|---|---:|
| Turning points shown | 231, about four per game |
| Really cost at least 5 points of 100 | 92% |
| Games where the biggest mistake was found | 54 of 59 |
| Moves that cost 25 points or more, found | 89% |
| Blunders by Lichess's definition (15 points or more), found | 68% |
| Mistakes by Lichess's definition (10 points or more), found | 50% |

So what it shows is nearly always worth looking at, but it is not a complete list. It leaves
out what it is not sure about, and everything after the sixth turning point.

## What is new here, and what is not

Letting a side pass to find a threat is old, and chess programs have shown threats this
way for decades. Taking a piece off the board to see what it is worth is known too.
Several tools explain moves in words:

- [DecodeChess](https://decodechess.com/) explains Stockfish's moves. We found no published
  error rate.
- Many recent projects let a language model write the explanation around an engine's
  analysis, among them [TRACE-Chess](https://arxiv.org/abs/2611.36459) and
  [chess_coach](https://github.com/technoir7/chess_coach). The second one does count its
  wrong answers.
- [C3X](https://github.com/WhoSia/C3X) also explains Stockfish's decisions with changed
  positions, and is at an early stage.
- [Queen](https://arxiv.org/abs/2610.03695) (2026) is a small language model that plays at
  master level and explains its own moves. Other language models rated its explanations, for
  instance for coherence. We found no share of true reasons.
- "[Hallucinations on the Board](https://arxiv.org/abs/2608.04240)" (2026) measured why this
  matters: a leading language model without tools got 22% of its statements about chess
  positions wrong.

We have not found another engine that explains its own moves by experiment, gives each
reason a probability, and publishes how often it is wrong. If you know one, please
[tell us](https://github.com/carlok/labzero/issues). The error rates above cannot be
compared directly: they were measured on different claims and positions. That is why
[the exam is open](#take-the-same-exam) to others.

## What comes next

This is meant to run for months, not to be finished today.

1. **Every version:** the share of true reasons becomes the third
   [release check](results/release_checks.md), next to strength.
2. **More kinds of reasons:** sacrifices (what we get for the material), plans over several
   moves, pawn structure, king safety. Each one is added only with its experiment and its
   measured error rate.
3. **Proofs:** when LabZero says that a move mates, it should show the whole proof: its answer
   to every defence, for a small separate program to check with nothing but the rules of chess.
   Later also for winning material within a few moves. Each statement will say what it is:
   proven, measured (anyone can repeat the search), or estimated.
4. **Better choice:** which of the true reasons would a player want to hear first?
5. **The bot's games:** a public collection of explained positions from its Lichess games,
   with Stockfish's verdict on every reason, so others can test their own explainers on it.
6. **Assistants:** how many untested reasons does a language model still add when it can
   ask LabZero, and how many of those are true?
