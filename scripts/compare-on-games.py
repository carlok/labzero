#!/usr/bin/env python3
"""Compare two LabZero builds on the positions of its own recent Lichess games.

Both builds choose a move in every position the bot had to think about (book
moves and forced moves are left out). Stockfish then scores those moves and the
one played in the game. Losses are expected game points: 1.00 is a win thrown
into a loss.

Part of the release checks in docs/results/release_checks.md. Stockfish is only the
judge here; nothing from it goes into the engine.

    scripts/compare-on-games.py --old OLD_BINARY --new NEW_BINARY

The positions come from games the old build (or an earlier one) played, which
can flatter the new one a little. A match between the builds is the measure of
strength; this check shows where the decisions changed.
"""

from __future__ import annotations

import argparse
import json
import os
import random
import shutil
import statistics as st
import sys
import threading
import time
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

try:
    import chess
    import chess.engine
except ModuleNotFoundError:
    root = Path(__file__).resolve().parents[1]
    for candidate in (root / "lichess_bot/.venv/bin/python", root / ".venv-host-test/bin/python"):
        if candidate.exists() and Path(sys.executable) != candidate:
            os.execv(str(candidate), [str(candidate), *sys.argv])
    raise

SERIOUS = 0.10
SPEED_FENS = (
    "r1bq1rk1/pp2bppp/2n1pn2/2pp4/3P1B2/2PBPN2/PP1N1PPP/R2QK2R w KQ - 0 8",
    "r2q1rk1/1b2bppp/p1n1pn2/1p6/3P4/1BN2N2/PP2QPPP/R1BR2K1 w - - 0 13",
    "8/5pk1/3r2p1/1p5p/2p1R2P/2P2KP1/1P3P2/8 w - - 0 40",
)


def fetch_games(user: str, hours: float) -> list[dict]:
    query = urllib.parse.urlencode(
        {"since": int((time.time() - hours * 3600) * 1000), "clocks": "true", "perfType": "bullet,blitz,rapid"}
    )
    request = urllib.request.Request(
        f"https://lichess.org/api/games/user/{urllib.parse.quote(user)}?{query}",
        headers={"Accept": "application/x-ndjson", "User-Agent": "game-review"},
    )
    with urllib.request.urlopen(request, timeout=600) as reply:
        return [json.loads(line) for line in reply if line.strip()]


def read_games(path: Path) -> list[dict]:
    text = path.read_text()
    return json.loads(text) if text.lstrip().startswith("[") else [json.loads(x) for x in text.splitlines() if x.strip()]


def side_and_result(game: dict, user: str) -> tuple[bool, float]:
    """(the user has White, points the user scored)"""
    white = game["players"]["white"].get("user", {}).get("name", "").lower() == user.lower()
    if "winner" not in game:
        return white, 0.5
    return white, float((game["winner"] == "white") == white)


def book_plies(game: dict, white: bool) -> int:
    """Plies up to the user's last book move, seen on the clock: it gains almost the whole increment.

    The first move does not run the clock on Lichess and always counts as book.
    """
    clocks = game.get("clocks", [])
    gain = game.get("clock", {}).get("increment", 0) * 100 - 50
    end = 0
    for ply in range(0 if white else 1, len(game["moves"].split()), 2):
        if ply >= len(clocks) or (ply >= 2 and clocks[ply] < clocks[ply - 2] + max(gain, 0)):
            break
        end = ply + 1
    return end


def decisions(game: dict, user: str) -> list[dict]:
    """The positions where the user had to think, each with its history and the move played."""
    white, result = side_and_result(game, user)
    book = book_plies(game, white)
    board, found = chess.Board(), []
    for ply, san in enumerate(game["moves"].split()):
        move = board.parse_san(san)
        if board.turn == white and ply >= book and board.legal_moves.count() > 1:
            found.append({"game": game["id"], "ply": ply, "white": white, "result": result, "board": board.copy(), "played": move.uci()})
        board.push(move)
    return found


def loss(row: dict, who: str) -> float:
    """Expected points given away by the move `who` chose, against the best move seen."""
    return max(row["value"].values()) - row["value"][row[who]]


def interval(rows: list[dict], measure, rounds: int = 1000) -> tuple[float, float]:
    """95% range of `measure`, drawing whole games because their positions are related."""
    games: dict[str, list[dict]] = {}
    for row in rows:
        games.setdefault(row["game"], []).append(row)
    pool, rng = list(games.values()), random.Random(1)
    values = sorted(measure([r for g in rng.choices(pool, k=len(pool)) for r in g]) for _ in range(rounds))
    return values[int(rounds * 0.025)], values[int(rounds * 0.975) - 1]


def gain(rows: list[dict]) -> float:
    return st.mean(loss(r, "old") - loss(r, "new") for r in rows)


def pieces(row: dict) -> int:
    return sum(c.isalpha() for c in row["fen"].split()[0])


GROUPS = (
    ("All positions", lambda r: True),
    ("24 or more pieces", lambda r: pieces(r) >= 24),
    ("16 to 23 pieces", lambda r: 16 <= pieces(r) < 24),
    ("Fewer than 16 pieces", lambda r: pieces(r) < 16),
    ("With White", lambda r: r["white"]),
    ("With Black", lambda r: not r["white"]),
    ("In lost games", lambda r: r["result"] == 0),
)


def report(rows: list[dict]) -> str:
    same = st.mean(r["old"] == r["new"] for r in rows)
    better = sum(loss(r, "old") - loss(r, "new") >= 0.01 for r in rows)
    worse = sum(loss(r, "new") - loss(r, "old") >= 0.01 for r in rows)
    low, high = interval(rows, gain)
    lines = [
        f"{len(rows)} positions from {len({r['game'] for r in rows})} games. Same move in {same:.0%}; "
        f"new clearly better in {better}, old in {worse}.",
        "",
        f"Points lost per 100 moves: old {100 * st.mean(loss(r, 'old') for r in rows):.2f}, "
        f"new {100 * st.mean(loss(r, 'new') for r in rows):.2f}, "
        f"played {100 * st.mean(loss(r, 'played') for r in rows):.2f}. "
        f"Gain {100 * gain(rows):+.2f} [{100 * low:+.2f}, {100 * high:+.2f}].",
        "",
        "| Positions | Number | Old: points lost per 100 moves | New | Serious mistakes, old | New |",
        "|-----------|-------:|----:|----:|----:|----:|",
    ]
    for name, chosen in GROUPS:
        part = [r for r in rows if chosen(r)]
        if part:
            lost = [100 * st.mean(loss(r, k) for r in part) for k in ("old", "new")]
            bad = [sum(loss(r, k) >= SERIOUS for r in part) for k in ("old", "new")]
            lines.append(f"| {name} | {len(part)} | {lost[0]:.2f} | {lost[1]:.2f} | {bad[0]} | {bad[1]} |")
    return "\n".join(lines)


def turning_points(rows: list[dict]) -> str:
    """The costliest move of each lost game that has one, and what each build plays there."""
    worst: dict[str, dict] = {}
    for r in rows:
        if r["result"] == 0 and loss(r, "played") > max(SERIOUS / 2, loss(worst[r["game"]], "played") if r["game"] in worst else 0):
            worst[r["game"]] = r
    lines = ["| Game | Move | Played | Old | New |", "|------|-----:|--------|-----|-----|"]
    for r in sorted(worst.values(), key=lambda r: -loss(r, "played")):
        board = chess.Board(r["fen"])
        cells = [f"{board.san(chess.Move.from_uci(r[k]))} −{100 * loss(r, k):.0f}" for k in ("played", "old", "new")]
        lines.append(f"| [{r['game']}](https://lichess.org/{r['game']}#{r['ply']}) | {r['ply'] // 2 + 1} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


class Engines:
    """One process per engine and thread."""

    def __init__(self):
        self.local, self.all, self.lock = threading.local(), [], threading.Lock()

    def get(self, name: str, path: str, options: dict) -> chess.engine.SimpleEngine:
        mine = self.local.__dict__.setdefault("engines", {})
        if name not in mine:
            engine = chess.engine.SimpleEngine.popen_uci(path, timeout=60)
            with self.lock:
                self.all.append(engine)
            engine.configure(options)
            mine[name] = engine
        return mine[name]

    def close(self):
        for engine in self.all:
            engine.quit()


def speed_share(old: str, new: str) -> float:
    """Nodes per second of the new build as a share of the old one's (best of five each)."""
    speed = {}
    engines = [(p, chess.engine.SimpleEngine.popen_uci(p, timeout=60)) for p in (old, new)]
    for fen in SPEED_FENS:
        for _ in range(5):
            for who, (_, engine) in enumerate(engines):
                info = engine.analyse(chess.Board(fen), chess.engine.Limit(nodes=1_000_000), game=object())
                speed[who, fen] = max(speed.get((who, fen), 0), info["nodes"] / max(info["time"], 1e-3))
    for _, engine in engines:
        engine.quit()
    return st.geometric_mean(speed[1, f] / speed[0, f] for f in SPEED_FENS)


def judge_all(todo: list[dict], args: argparse.Namespace, new_nodes: int) -> list[dict]:
    engines, start, count = Engines(), time.time(), [0]
    builds = {"old": (args.old, args.nodes), "new": (args.new, new_nodes)}

    def value(board: chess.Board, nodes: int, move: str | None = None) -> tuple[str, float]:
        fish = engines.get("judge", args.stockfish, {"Hash": 64, "UCI_ShowWDL": True})
        only = [chess.Move.from_uci(move)] if move else None
        info = fish.analyse(board, chess.engine.Limit(nodes=nodes), root_moves=only, game=object())
        return info["pv"][0].uci(), info["wdl"].relative.expectation()

    def one(item: dict) -> dict:
        board = item["board"]
        row = {k: item[k] for k in ("game", "ply", "white", "result", "played")} | {"fen": board.fen()}
        for name, (path, nodes) in builds.items():
            engine = engines.get(name, path, {"Hash": 64})
            row[name] = engine.play(board, chess.engine.Limit(nodes=nodes), game=object()).move.uci()
        best, points = value(board, args.judge_nodes // 5)
        choices = {row["old"], row["new"], row["played"]}
        row["value"] = {best: points} | {m: value(board, args.judge_nodes // 5, m)[1] for m in choices - {best}}
        # a deeper second look wherever the answer matters
        if row["old"] != row["new"] or loss(row, "played") >= SERIOUS / 2:
            row["value"] = {m: value(board, args.judge_nodes, m)[1] for m in choices | {best}}
        count[0] += 1
        if count[0] % 250 == 0:
            print(f"{count[0]} of {len(todo)}, {time.time() - start:.0f} s", file=sys.stderr, flush=True)
        return row

    try:
        with ThreadPoolExecutor(args.jobs) as pool:
            return list(pool.map(one, todo))
    finally:
        engines.close()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--old", required=True, help="engine binary in use until now")
    ap.add_argument("--new", required=True, help="engine binary to check")
    ap.add_argument("--user", default="LabZeroBot0")
    ap.add_argument("--hours", type=float, default=48, help="how far back to take games from Lichess")
    ap.add_argument("--games", type=Path, help="saved games (JSON list or ndjson, with clocks) instead of a download")
    ap.add_argument("--nodes", type=int, default=2_000_000, help="thinking per move of the old build")
    ap.add_argument("--speed-share", type=float, help="speed of the new build relative to the old (default: measured; needs a quiet machine)")
    ap.add_argument("--judge-nodes", type=int, default=1_000_000)
    ap.add_argument("--limit", type=int, default=0, help="only this many positions, chosen at random")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    ap.add_argument("--stockfish", default=shutil.which("stockfish") or "stockfish")
    ap.add_argument("--out", type=Path, help="save every judged position as JSON")
    ap.add_argument("--from-results", type=Path, help="only print the report of a saved --out file")
    args = ap.parse_args()
    if args.from_results:
        rows = json.loads(args.from_results.read_text())
    else:
        games = read_games(args.games) if args.games else fetch_games(args.user, args.hours)
        todo = [d for g in games if g.get("variant", "standard") == "standard" for d in decisions(g, args.user)]
        random.Random(1).shuffle(todo)
        todo = todo[: args.limit] if args.limit else todo
        if not todo:
            print("no positions to compare", file=sys.stderr)
            return 1
        share = args.speed_share or speed_share(args.old, args.new)
        print(f"{len(games)} games, {len(todo)} positions; new build runs at {share:.0%} of the old one's speed", file=sys.stderr)
        rows = judge_all(todo, args, int(args.nodes * share))
        if args.out:
            args.out.write_text(json.dumps(rows))
    print(report(rows))
    print("\nLost games with a move that cost more than 5 points of 100, and what each build plays there:\n")
    print(turning_points(rows))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
