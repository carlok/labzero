# LabZero Puzzle Oracle Miner

This is an experimental workbench for finding LabZero's worst tactical and practical failures against Stockfish on puzzle-style positions.

The goal is diagnostic, not training: run LabZero and Stockfish on many FEN/EPD positions, rank the largest move losses, then turn repeated motifs into small engine regression packs.

## Layout

```text
experiments/puzzle/
  config.example.toml
  generator.example.toml
  lichess_puzzle_generator.py
  puzzle_oracle_miner.py
  puzzles/
    lichess/  # raw Lichess PGN dumps, ignored
    generated/  # generated EPD puzzle candidates, ignored
    sample/
      sample.epd
  out/       # generated JSONL, ignored
  reports/   # generated Markdown, ignored
```

Put puzzle files under `puzzles/<category>/`. Supported inputs are `.epd`, `.fen`, and `.txt` files with one position per line. Blank lines and `#` comments are ignored.

## Generate Puzzles From Lichess PGNs

Put raw Lichess PGN dumps under `experiments/puzzle/puzzles/lichess/`, for example:

```text
experiments/puzzle/puzzles/lichess/
  2016-03/
    lichess_db_standard_rated_2016-03.pgn
```

The generator streams the files, filters games where both players meet the Elo threshold, samples a small deterministic subset, and asks Stockfish for clear best-move gaps. Raw PGNs and generated puzzle runs are ignored by git.

Tiny reproducible sample:

```bash
lichess_bot/.venv/bin/python experiments/puzzle/lichess_puzzle_generator.py \
  --config experiments/puzzle/generator.example.toml \
  --max-games-scanned 2000 \
  --sample-games 5 \
  --max-puzzles 5 \
  --stockfish-nodes 10000 \
  --seed 1
```

Generated EPDs are written by category under `experiments/puzzle/puzzles/generated/latest/`, with a `candidates.jsonl` and `report.md` in the same run folder.

For a real but still bounded run, give the output directory a descriptive name:

```bash
run=experiments/puzzle/puzzles/generated/lichess_2030_s1000000_g1000_p256_n20000_seed17

lichess_bot/.venv/bin/python experiments/puzzle/lichess_puzzle_generator.py \
  --config experiments/puzzle/generator.example.toml \
  --output-dir "$run" \
  --max-games-scanned 1000000 \
  --sample-games 1000 \
  --max-puzzles 256 \
  --stockfish-nodes 20000 \
  --seed 17
```

The generator recursively scans all `.pgn` files below `--input-dir`. To run against a curated list of PGN files, create a small local subset directory with copies or symlinks, then pass that directory with `--input-dir`.

Feed generated puzzles into the existing LabZero-vs-Stockfish miner:

```bash
lichess_bot/.venv/bin/python experiments/puzzle/puzzle_oracle_miner.py \
  --puzzles-dir experiments/puzzle/puzzles/generated/latest \
  --max-positions 5
```

For the bounded run above:

```bash
lichess_bot/.venv/bin/python experiments/puzzle/puzzle_oracle_miner.py \
  --puzzles-dir "$run" \
  --labzero target/release/labzero \
  --stockfish /opt/homebrew/bin/stockfish \
  --max-positions 256 \
  --stockfish-nodes 50000 \
  --labzero-depth 8 \
  --out experiments/puzzle/out/lichess_2030_s1000000_g1000_p256_n20000_seed17_oracle_d8.jsonl \
  --report experiments/puzzle/reports/lichess_2030_s1000000_g1000_p256_n20000_seed17_oracle_d8.md
```

All generated EPDs, JSONL files, and reports are ignored by default. Promote only curated regression positions into tracked verifier files.

## Mine Existing Puzzle Folders

```bash
lichess_bot/.venv/bin/python experiments/puzzle/puzzle_oracle_miner.py \
  --config experiments/puzzle/config.example.toml
```

Useful overrides:

```bash
lichess_bot/.venv/bin/python experiments/puzzle/puzzle_oracle_miner.py \
  --puzzles-dir experiments/puzzle/puzzles \
  --labzero target/release/labzero \
  --stockfish /opt/homebrew/bin/stockfish \
  --max-positions 200 \
  --out experiments/puzzle/out/run.jsonl \
  --report experiments/puzzle/reports/run.md
```

## How To Use The Results

1. Sort the report by largest `loss_cp`.
2. Look for repeated motifs, not one-off weird positions.
3. Add 5-20 FENs for the motif to a verifier/regression pack.
4. Make one narrow engine change.
5. Re-run this miner and a small real-clock Stockfish smoke.

Example interpretation from a bounded run:

- generator: `1000000` games scanned, `51172` eligible, `1000` sampled, `256` puzzles emitted;
- oracle: `256` positions, buckets `243 ok`, `4 small`, `2 inaccuracy`, `5 mistakes`, `2 blunders`;
- motif: the non-ok cases were mostly early `material` positions, with two tactical misses;
- practical next step: build a small opening/material-tactics regression pack from the top 4-6 FENs before changing search or eval.

Do not overfit to one puzzle. A useful engine branch should start only after several failures share a motif, such as missed material defense, unsafe early king development, quiet tactical checks, or endgame conversion.

Keep large puzzle sets and generated output out of git.
