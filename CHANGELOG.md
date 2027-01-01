# Changelog

## 0.9.1 — 2027-01-01

Against 0.9.0: +18 Elo [+14, +22] in 10,000 games at 1.5 s + 15 ms, +21 [+11, +31] in 1,000 games at 10 s + 0.1 s.

- **Evaluation:** the same network, trained longer: 40 passes over its 184 million positions instead of 10. Nothing else about how LabZero plays has changed.

## 0.9.0 — 2026-12-31

Against 0.8.0: +62 Elo [+58, +67] in 10,000 games at 1.5 s + 15 ms, +55 [+45, +65] in 1,000 games at 10 s + 0.1 s.

- **"Why that move?":** the new command `why` gives the reasons for a move. Each one is tested by experiment and comes with the probability that it is true; Stockfish checks how often they are (`docs/why.md`, `scripts/check-reasons.py`). It does not change how LabZero plays.
- **For AI assistants:** `labzero mcp` lets an assistant explain moves and review whole games with LabZero's tested reasons (Model Context Protocol).
- **Fixed:** with two or more threads, a search that ended by itself while pondering sent `bestmove` before `ponderhit`. Moves out of check were tried in a poor order.
- **Fixed:** a lone king that could take the last dangerous piece, and so draw, was not always seen to do it at the end of a line.
- **Drawn endings:** a bishop and rook's pawns that cannot win, because the bishop misses the corner and the king is there, now count as a draw at once. With bishops of opposite colours the score is lowered, depending on the passed pawns; the amounts were measured on 90,000 positions from self-play.
- **Fixed:** the last `info` line always starts with the move that is played. When time ran out just after a better move was found, that move was played but not shown, and fastchess warned about it. The moves are the same as before.
- **Search:** 14 constants that steer how deep the search looks were tuned over 100,000 games. The new values won a match of 10,000 games against the old ones, +26 Elo [+22, +30] at 1.5 s + 15 ms.
- **Speed:** static evaluations are kept in the hash table, so the network runs less often; the same search takes about 3% less time.
- **Evaluation:** a new network, trained on 184 million positions from LabZero's games against itself and no longer on Stockfish's evaluations. It won a match of 10,000 games against the old one, +23 Elo [+19, +27] at 1.5 s + 15 ms. A 768-wide network was no stronger, because it is about 20% slower.
- **Hash:** 256 MB by default instead of 64, as the CCRL testers find helpful. The speed is the same; starting takes 17 ms instead of 7.
- **UCI:** `go searchmoves`, `hashfull`, and node counts that include every thread. `labzero bench` searches a fixed set of positions; the node count is the same in every build.
- **Measuring:** matches now start from 20,000 real positions (`tools/real_openings.epd`, picked by `scripts/make-openings.py` from the Stockfish evaluations Lichess publishes). The random openings used so far made new networks look better than they are.
- **Tooling:** networks train almost three times faster. Self-play can start from real positions and also records positions from inside its searches.
- **Lichess bot:** the Telegram messages show the number of the game out of the day's 100, the change of the rating and how the game ended.
- **Checks:** every commit is tested before it is made, and the share of tested lines may not fall (`scripts/check-commit.py`). GitHub runs the tests of the tools, the bot and the page too.
- **Removed:** functions nothing used, and 13 scripts from June for features the engine no longer has. The moves are the same as before.
- **Removed:** the hand-written evaluation (`NnueFile` `none`), which the network replaced in 0.7.0. Its middlegame piece-square tables were Tomasz Michniewski's published ones, not our own as the code said.

## 0.8.0 — 2026-12-29

- **Evaluation:** new neural network, 512 instead of 256 neurons wide, trained from random weights on about 110 million positions, most of them from our own self-play: +116 Elo [+101, +132] against the previous one.
- **Speed:** the same search takes 12 to 18% less time. All threads keep what they learned between moves, and on Linux the hash table uses 2 MB memory pages if enough are set aside (`deploy/lichess/README.md`).
- **Books:** `BookFile` also reads Polyglot books (`.bin`).
- **Downloads:** new for Windows; Windows and Linux have a faster version for processors with AVX2; the Linux programs run on every distribution. All builds are checked to give the same moves (`scripts/check-build.py`).
- **Release checks:** every version is matched against the previous one and compared with it on the bot's real games (`scripts/compare-on-games.py`, `docs/results/release_checks.md`).
- **Lichess bot:** thinks on the opponent's time, chooses opponents by its own estimate of its strength, greets at the start of a game, sees draw offers, aborts games that never start, and resumes by itself when a daily limit ends.
- **Tooling:** the match runner plays with increments; training handles more data than fits in memory.
- **Documentation:** new [index](docs/README.md), new page on [strength](docs/strength.md), the bot's guide in three parts, June's documents moved to `docs/archive/2026-06/`.

## 0.7.0 — 2026-12-28

- **Engine rebuilt:** legal move generation, corrected exchange evaluation, new principal variation search with modern pruning and extensions, new clock handling for sudden death, increment and moves-to-go. Notes in `docs/engine/engine_notes.md`, match results in `docs/results/match_results_2026-12.md`.
- **Evaluation:** a neural network is built into the binary (`engine/nets/default.lzc`). It was trained from random weights on public Stockfish-evaluated positions and 13M positions of our own self-play. `NnueFile=none` switches to the classical evaluation.
- **UCI:** `Ponder`, `ponderhit`, `MoveOverhead`, `OwnBook`/`BookFile`, `NnueFile`. A `movetime` sent with clocks is a cap.
- **Tooling:** `tools/` has a match runner (SPRT, SPSA), self-play data generation and a book builder; `scripts/nnue-train.py` trains the network.
- **Lichess:** `deploy/lichess/` runs the bot as a service on a Linux VM.
- **Removed:** `labzero selfplay` and the `LABZERO_NNUE*`, `LABZERO_POLICY*` and `LABZERO_ROOT_POLICY` variables. The host sprint, NNUE and policy scripts that use them no longer apply.
- **Build:** default release profile now uses thin LTO, one codegen unit, and panic abort at the workspace root.
- **Tooling:** added `scripts/host-nps-bench.sh` for repeatable host NPS probes across thread counts and fixed FENs.
- **Tooling:** added `scripts/build-host-and-bot-engine.sh` to refresh `target/release/labzero` and gitignored bot binary copies.
- **lichess_bot:** optional best-effort Telegram start/end notifications, `--notify-test` text/file mode, busy-human challenge notifications; coverage gate raised to 50%.

## 0.6.3 — 2026-06-29

- **lichess_bot:** added a sidecar online-bot blitz radar that samples `/api/bot/online?nb=512`, records JSONL snapshots, and reports count, min/max, average, median, quartiles, rating buckets, LabZero percentile, and nearest stronger bots.
- **lichess_bot:** radar can send best-effort Telegram summaries using the existing notification configuration.
- **Release:** ops/tooling tag only; no engine search/eval change, no binary refresh requirement, and no new strength claim.

## 0.6.2 — 2026-06-28

- **Search:** score 3-fold repetition and 50-move draws as `0` in `negamax`/`qsearch` (before TT cutoff); root rank v3 wired (first-on-tie, draw/repeat/progress at root)
- **UCI:** clear `stop` flag at each `go`
- **Harness:** `TC_MODE=wtime` real-clock vs `freshclock synthetic`; `DEBUG_MOVES`, `MAX_PLIES`, SIGINT footer; `host-benchmark-analyze.py`
- **Measurement honesty:** withdraw public **≈2600 / ≈2400** headline. Legacy gauntlet rows used **freshclock synthetic** (full 3+2 reset each move), not production wtime.
- **Real-clock gates (INVALID):** SF@2500 1–5–3/9; SF@2400 0–4–1/5. Smoke SF@2400 4g 1–0–3 pass.
- **Gate:** classical sprint gate unsets/warns on `LABZERO_NNUE` / `LABZERO_POLICY`
- **lichess_bot:** local run scripts, ladder stats, tests (see `lichess_bot/README.md`)

## 0.6.1 — 2026-06-26

- **Search:** fixed iterative-deepening time accounting so `should_start_depth` receives the previous iteration duration instead of cumulative elapsed time
- **Measurement:** direct 3+2 **T=4** vs SF@2600 **32g → 13–9–10 (56.2%, 18/32 W-equiv, perf ≈2644)** (`gate_sf2600_idtime_32g`); 0 illegal/errors
- **Release:** package/tag **v0.6.1**; README/ladder headline now uses the direct SF2600 row

## 0.6.0 — 2026-06-24

- **Search:** magic bitboards + precomputed leaper tables; O(1) mailbox `piece_at`; clone-once legality in movegen (~3.6× perft 6, ~1.4× depth-12 search vs pre-sprint)
- **Eval:** runtime tunable params via `LABZERO_EVAL_PARAMS` (`engine/src/params.rs`); default weights unchanged
- **NNUE:** original two-perspective net (`engine/src/nnue.rs`), off by default; `LABZERO_NNUE` / `NnueFile`; host train/verify scripts
- **Tooling:** resumable `host-gauntlet`, `host-spsa`, self-play CLI, sprint wrappers (`host-sprint-*`), `host-kill-sprint`, `host-record-gauntlet`; operator guide `docs/archive/2026-06/superhuman-band-sprint.md`
- **Measurement:** 3+2 **T=4** vs SF@2500 **32g → 18–7–7 (67.2%, perf ≈2624)** (`baseline_sf2500`); 0 illegal/errors
- **Tuning:** SPSA s2 (500 iters) **rollback** — same protocol with `spsa_s2.best.params` **11–10–11 (51.6%)** vs baseline (`gate_sf2500_32g`)
- **Headline:** README/ladder **≈2600** on limited-Stockfish benchmarks (was ≈2400)

## 0.5.4 — 2026-06-23

- **SEE:** fix `see_capture_value` sign semantics for capture move ordering (undefended wins positive; defended losses negative); direct unit tests in `engine/src/see.rs`
- **Search:** bounded history gravity + quiet malus on beta cutoffs (`HISTORY_MAX`, capped `history_bonus`, penalize earlier quiet non-cutoffs)
- **Measurement:** 3+2 blitz **T=4** vs SF@2000 **20–6–6 (71.9%, 23/32 W-equiv)**; SF@2200 **16g 7–7–2**, **32g 12–7–13 (57.8%, perf ≈ 2257)**; 0 illegal/errors
- **Headline:** README/ladder **≈2200** on limited-Stockfish benchmarks (was ≈2100)
- **Note:** qsearch SEE pruning attempted twice and rolled back; not included in this release
- **Docs:** ladder/lab_log sync; benchmark artifacts through `benchmark_20260623T104424Z`

## 0.5.3 — 2026-06-22

- **Search:** null-move EP/hash fix (`NullUndo`); timed TT score cutoffs re-enabled post-Zobrist; **qsearch skips stand-pat in check** (full legal evasions)
- **Measurement:** 3+2 blitz vs SF@2000 **T=4 32g → 16–7–9 (64.1%)**; direct SF@2100 **19–11–2 (62.5%)** validates headline; README **≈2100**
- **Docs:** ladder/lab_log/architecture sync; benchmark artifacts through `benchmark_20260622T185217Z`

## 0.5.2 — 2026-06-21

- **SMP:** Lazy SMP v2 — helpers start iterative deepening at staggered depths 3/4/5; aspiration cold-start fix for helper threads
- **Search:** `search_with_info_from_depth` entrypoint; start-depth clamp when above max
- **Measurement:** 3+2 blitz vs SF@2000 — **T=4 7–5–4 (56.2%, perf ≈ 2044)**; headline **≈2050** on limited-Stockfish benchmarks (later revised to **≈2100** after 32g confirms)
- **Docs:** ladder/lab_log/architecture sync; benchmark artifacts `benchmark_20260621T181146Z`, `benchmark_20260621T184359Z`

## 0.5.1 — 2026-06-21

- **TT:** 64-shard transposition table (per-shard mutex; reduces SMP lock contention)
- **Hash:** deterministic Zobrist keys + incremental XOR on make/unmake (`engine/src/zobrist.rs`)
- **Measurement:** 3+2 blitz vs SF@2000 — post-Zobrist **T=1 62.5%**, **T=4 50.0%** (16 games); README **≈2000** on limited-Stockfish benchmarks
- **Docs:** ladder/lab_log/paper sync for blitz confirm and SMP spots

## 0.5.0 — 2026-06-21

- **Phase D — search stability:** tactical regression suite (`verifier/positions/tactical.epd`, fixed-depth tests); TT `complete` flag; score cutoffs for `go depth` only (movetime ordering-only); LMR table softened (`move_idx/10`); aspiration from depth 5
- **Phase D — time/UCI:** `ucinewgame` resets stop flag; UCI protocol matrix in docs; `host-benchmark.sh` wtime via `white_clock`/`black_clock`
- **Phase D — eval:** tune pawn structure / isolated pawn / rook-on-open-file weights
- **Measurement:** anchor (1+0): SF@2000 **37.5%** (32-game confirm, ≈1911 perf); blitz (3+2 @ SF2000): **48.4%** (32-game confirm) — see `docs/archive/2026-06/ladder.md`

## 0.4.0 — 2026-06-20

- **Search (Phase C):** remove depth-6 cap (default 64), aspiration, PV move ordering, root make/unmake; TT move ordering under timed search (score cutoffs disabled after regression)
- **Time:** soft stop before new ID iteration, panic reserve, increment-aware wtime allocation
- **UCI:** `info` lines (depth/score/nodes/nps/time), `Hash`, `Threads`, `OwnBook`/`BookFile`
- **Eval:** enable pawn structure, rook files, king safety (original weights)
- **SMP:** Lazy SMP with shared TT (Threads 1–8, default 1)
- **Book:** optional opening lines (disabled for strength ladder)
- **Benchmark:** `TC_MODE=movetime|wtime`, `THREADS` env in `host-benchmark.sh`

## 0.3.0-beta — 2026-06-20

- **Search:** quiescence, transposition table, null-move pruning, LMR, killer/history ordering, SEE
- **Eval:** tapered mg/eg PSTs, pawn structure, bishop pair, rook files, king safety, mobility
- Strength ladder re-measured vs Stockfish limited-Elo (see `docs/archive/2026-06/ladder.md`)

## 0.2.0 — 2026-06-20

- Sprint roadmap: deep verification, gauntlet, human-play docs, Lichess bot bridge
- UCI `id version` in handshake
- UCI move replay via legal move resolution (fixes multi-game desync)
- Synchronous search in UCI loop for stability

## 0.1.0 — 2026-06-20

- Initial MVP: original Rust UCI engine, Podman CI, smoke verification
