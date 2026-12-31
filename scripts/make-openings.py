#!/usr/bin/env python3
"""Pick starting positions for matches or self-play from public analysed positions.

Reads JSON lines with "fen", "cp" and "mate" (Stockfish evaluations published by Lichess,
https://database.lichess.org/#evals) and keeps level positions with nearly all pieces on
the board, with different pawns in each.

    scripts/make-openings.py SOURCE.jsonl --count 20000 --out FILE.epd [--not OTHER.epd]
"""

import argparse
import json
import random
import re
from pathlib import Path

import chess


def pawns(fen: str) -> str:
    """The placement with everything but the pawns removed."""
    rows = []
    for row in fen.split()[0].split("/"):
        row = re.sub(r"\d", lambda m: "." * int(m[0]), row)
        rows.append(re.sub(r"[^pP]", ".", row))
    return "/".join(rows)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("source")
    parser.add_argument("--count", type=int, required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--pieces", type=int, default=28, help="at least this many on the board")
    parser.add_argument("--level", type=int, default=70, help="at most this many centipawns for either side")
    parser.add_argument("--per-pawns", type=int, default=1, help="positions with the same pawns")
    parser.add_argument("--not", dest="others", nargs="*", default=[], help="leave out positions with the pawns of these files")
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()

    found = []
    with open(args.source) as source:
        for line in source:
            r = json.loads(line)
            if r.get("mate") is not None or r.get("cp") is None or abs(r["cp"]) > args.level:
                continue
            if sum(c.isalpha() for c in r["fen"].split()[0]) >= args.pieces:
                found.append(" ".join(r["fen"].split()[:4]))
    found = sorted(set(found))
    random.Random(args.seed).shuffle(found)
    used = {}
    for other in args.others:
        for line in Path(other).read_text().splitlines():
            used[pawns(line)] = args.per_pawns
    chosen = []
    for fen in found:
        key = pawns(fen)
        if used.get(key, 0) >= args.per_pawns:
            continue
        board = chess.Board(fen + " 0 1")
        if not board.is_valid() or board.is_check() or board.legal_moves.count() < 5:
            continue
        used[key] = used.get(key, 0) + 1
        chosen.append(f"{board.fen()}")
        if len(chosen) == args.count:
            break
    Path(args.out).write_text("\n".join(chosen) + "\n")
    print(f"{len(found)} level positions, {len(chosen)} chosen")


if __name__ == "__main__":
    main()
