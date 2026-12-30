#!/usr/bin/env python3
"""How often are LabZero's reasons true? (docs/why.md)

Asks LabZero "why" in every position of the exam, then lets Stockfish repeat each
experiment LabZero did. A reason is true if the effect goes the same way and is at
least 5 points of 100. Where LabZero has no reason it may say that another move would do
as well; that is true if the two are less than 5 points apart, and is counted by itself.
Stockfish is only the judge; nothing from it goes into LabZero.

    scripts/check-reasons.py --engine target/release/labzero --out reasons.json

One of the release checks in docs/results/release_checks.md.

Explanations from elsewhere, such as another engine or a language model, can take the
same exam (format in docs/why.md):

    scripts/check-reasons.py --answers theirs.json
"""

from __future__ import annotations

import argparse
import json
import math
import os
import shutil
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
try:
    import chess
    import chess.engine
except ModuleNotFoundError:
    for candidate in (ROOT / "lichess_bot/.venv/bin/python", ROOT / ".venv-host-test/bin/python"):
        if candidate.exists() and Path(sys.executable) != candidate:
            os.execv(str(candidate), [str(candidate), *sys.argv])
    raise

NEEDED = 5.0
NAMES = {
    "threat": "It threatens …",
    "taken": "If they take, then …",
    "meets": "It meets the threat of …",
    "instead": "Not …, because of …",
    "only": "No other move comes close",
    "relies": "It relies on …",
    "better": "… was better",
    "allows": "It allows …",
    "mate": "Mate",
}


class Judge:
    """One LabZero and one Stockfish, used by one thread."""

    def __init__(self, engine: str | None, stockfish: str, nodes: int) -> None:
        self.labzero = engine and subprocess.Popen([engine], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.stockfish = chess.engine.SimpleEngine.popen_uci(stockfish)
        self.stockfish.configure({"Threads": 1, "Hash": 64, "UCI_ShowWDL": True})
        self.nodes = nodes

    def ask(self, fen: str, move: str) -> dict | None:
        self.labzero.stdin.write(f"position fen {fen}\nwhy json {move}\n")
        self.labzero.stdin.flush()
        answer = None
        for line in self.labzero.stdout:
            if line.startswith("why json "):
                answer = json.loads(line[9:])
            elif line.startswith("why end"):
                return answer
        raise RuntimeError(f"LabZero stopped at {fen}")

    def points(self, board: chess.Board, side: bool, moves: list[chess.Move] | None = None) -> float:
        """Expected points of 100 for `side`, if given with one of `moves`."""
        if outcome := board.outcome():
            return 50.0 if outcome.winner is None else 100.0 * (outcome.winner == side)
        limit = chess.engine.Limit(nodes=self.nodes)
        info = self.stockfish.analyse(board, limit, root_moves=moves, game=object())
        return 100 * info["wdl"].pov(side).expectation()

    def effect(self, answer: dict, reason: dict, value: float) -> float:
        """The experiment of one reason; positive if it goes the way LabZero says."""
        start = chess.Board(answer["fen"])
        side, kind = start.turn, reason["kind"]
        line = after(reason["fen"], reason["line"])
        if kind == "mate":
            return value - 50
        if kind == "only":
            others = [m for m in start.legal_moves if m.uci() != answer["move"]]
            return value - self.points(start, side, others) if others else 100.0
        if kind in ("threat", "taken", "better"):
            return self.points(line, side) - value
        if kind in ("meets", "instead", "also"):
            return value - self.points(line, side)
        if kind == "relies":
            return self.points(chess.Board(reason["fen"]), side) - self.points(line, side)
        if kind == "allows":
            return self.points(after(reason["fen"], answer["reasons"][0]["line"]), side) - self.points(line, side)
        raise ValueError(f"unknown kind of reason: {kind}")

    def close(self) -> None:
        self.stockfish.quit()
        if self.labzero:
            self.labzero.communicate("quit\n", timeout=10)


def after(fen: str, line: str) -> chess.Board:
    board = chess.Board(fen)
    for move in line.split():
        board.push_uci(move)
    return board


def experiment(fen: str, move: str, kind: str, says: str) -> tuple[str, str]:
    """Position and line that test a reason given in the short form of docs/why.md.

    Raises ValueError if that is not possible: an illegal move, or a pass out of check.
    """
    board = chess.Board(fen)
    if kind == "only":
        return fen, ""
    if kind == "relies":
        if not board.remove_piece_at(chess.parse_square(says)) or not board.is_valid():
            raise ValueError(f"cannot take away {says}")
        return board.fen(), board.parse_uci(move).uci()
    line = []
    if kind in ("threat", "taken"):
        line.append(board.push_uci(move))
    if kind in ("threat", "meets"):
        if board.is_check():
            raise ValueError("cannot pass in check")
        board.push(chess.Move.null())
        fen, line = board.fen(), []
    moves = says.split()
    if len(moves) != {"threat": 1, "meets": 1, "instead": 2, "taken": 2}[kind]:
        raise ValueError(f"wrong number of moves: {says}")
    for text in moves:
        try:
            line.append(board.push_uci(text))
        except ValueError:
            line.append(board.push_san(text))
    return fen, " ".join(m.uci() for m in line)


def share(reasons: list[dict]) -> str:
    """Share of true reasons with its 95% range (Wilson)."""
    n, k = len(reasons), sum(r["true"] for r in reasons)
    if not n:
        return "none"
    p, z = k / n, 1.96
    mid, half = p + z * z / (2 * n), z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n))
    low, high = (mid - half) / (1 + z * z / n), (mid + half) / (1 + z * z / n)
    return f"{p:.1%} [{low:.1%}, {high:.1%}]"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    who = parser.add_mutually_exclusive_group(required=True)
    who.add_argument("--engine", help="LabZero program")
    who.add_argument("--answers", help="judge the reasons in this file instead")
    parser.add_argument("--stockfish", default=shutil.which("stockfish"), help="the judge")
    parser.add_argument("--positions", default=ROOT / "tools/why_exam.txt", help="lines of FEN, or FEN|move")
    parser.add_argument("--judge-nodes", type=int, default=400_000)
    parser.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    parser.add_argument("--limit", type=int, help="only the first positions")
    parser.add_argument("--out", help="write every answer and verdict to this file")
    args = parser.parse_args()
    if not args.stockfish:
        parser.error("Stockfish not found; give it with --stockfish")

    if args.answers:
        questions = json.loads(Path(args.answers).read_text())
    else:
        questions = [q.split("|") for q in Path(args.positions).read_text().splitlines() if q and q[0] != "#"]
    questions = questions[: args.limit]
    local, lock, judges, answers = threading.local(), threading.Lock(), [], []
    started = time.monotonic()

    def work(question: list[str] | dict) -> None:
        if not hasattr(local, "judge"):
            local.judge = Judge(args.engine, args.stockfish, args.judge_nodes)
            with lock:
                judges.append(local.judge)
        judge = local.judge
        if args.answers:
            answer = question
        else:
            answer = judge.ask(question[0], question[1] if len(question) > 1 else "")
            if answer is None:
                raise RuntimeError(f"no answer for {'|'.join(question)}")
            answer["given"] = len(question) > 1
        board = chess.Board(answer["fen"])
        answer["judge"] = value = judge.points(after(answer["fen"], answer["move"]), board.turn)
        for reason in answer["reasons"]:
            if args.answers:
                try:
                    says = experiment(answer["fen"], answer["move"], reason["kind"], reason.get("says", ""))
                except (KeyError, ValueError) as error:
                    reason |= {"true": False, "effect": None, "error": str(error)}
                    continue
                reason["fen"], reason["line"] = says
            reason["effect"] = judge.effect(answer, reason, value)
            if reason["kind"] == "also":
                reason["true"] = abs(reason["effect"]) < NEEDED
            else:
                reason["true"] = reason["effect"] >= NEEDED
        with lock:
            answers.append(answer)
            if len(answers) % 100 == 0:
                print(f"{len(answers)} of {len(questions)}, {time.monotonic() - started:.0f} s", file=sys.stderr)

    with ThreadPoolExecutor(args.jobs) as pool:
        list(pool.map(work, questions))
    for judge in judges:
        judge.close()
    if args.out:
        Path(args.out).write_text(json.dumps(answers))

    also = [r for a in answers for r in a["reasons"] if r["kind"] == "also"]
    reasons = [r for a in answers for r in a["reasons"] if r["kind"] != "also"]
    silent = sum(not a["reasons"] for a in answers)
    print(f"{len(answers)} positions, {len(answers) - silent - len(also)} with a reason, {len(reasons)} reasons")
    if args.answers:
        print(f"{sum('error' in r for r in reasons)} of them cannot be true: the moves are not possible")
    print("\n| Reason | Given | True | Expected |\n|---|---:|---:|---:|")
    for kind, name in [*NAMES.items(), (None, "**All**")]:
        some = [r for r in reasons if kind in (None, r["kind"])]
        if some:
            sure = [r["sure"] for r in some if "sure" in r]
            expected = f"{sum(sure) / len(sure):.1%}" if sure else ""
            print(f"| {name} | {len(some)} | {share(some)} | {expected} |")
    if not all("sure" in r for r in reasons):
        return
    print("\n| … sure | Given | True |\n|---|---:|---:|")
    for low, high in ((0.0, 0.8), (0.8, 0.9), (0.9, 0.95), (0.95, 0.98), (0.98, 1.01)):
        some = [r for r in reasons if low <= r["sure"] < high]
        if some:
            print(f"| {low:.0%} to {min(high, 1):.0%} | {len(some)} | {share(some)} |")
    print(f"\nNo reason, but another move would do as well: {len(also)}, true {share(also)}. Silent: {silent}.")


if __name__ == "__main__":
    main()
