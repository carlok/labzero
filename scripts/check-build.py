#!/usr/bin/env python3
"""Check a built engine: chess rules, UCI, and the same search on every platform.

Searches a fixed set of positions to a fixed depth with one thread. The signature
covers every best move and node count, so two builds of the same source must print
the same one. Speed is a by-product.

    scripts/check-build.py ENGINE [--depth 13] [--out FILE]
"""

import argparse
import hashlib
import subprocess
import sys
import time
from pathlib import Path

OPENINGS = Path(__file__).resolve().parent.parent / "tools" / "release_openings.epd"
PERFT5 = 4_865_609


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("engine")
    parser.add_argument("--depth", type=int, default=13)
    parser.add_argument("--out", help="also write the signature to this file")
    args = parser.parse_args()
    engine = str(Path(args.engine).resolve())

    perft = subprocess.run([engine, "perft", "5"], capture_output=True, text=True, check=True).stdout.split()
    if perft != ["perft", "5", str(PERFT5)]:
        print(f"FAIL: perft 5 gave {perft}, expected {PERFT5}")
        return 1

    fens = [line.split(";")[0].strip() for line in OPENINGS.read_text().splitlines() if line.strip()]
    fens = fens[:: len(fens) // 24][:24]
    fens.append("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1")  # mate in one, checked below

    proc = subprocess.Popen([engine], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)

    def send(text: str) -> None:
        proc.stdin.write(text + "\n")
        proc.stdin.flush()

    def until(word: str) -> list[str]:
        lines = []
        for line in proc.stdout:
            lines.append(line.strip())
            if line.startswith(word):
                return lines
        raise SystemExit(f"FAIL: the engine ended before '{word}'")

    send("uci")
    name = next(line for line in until("uciok") if line.startswith("id name"))
    digest, nodes, elapsed, best = hashlib.sha256(), 0, 0.0, ""
    for fen in fens:
        send("ucinewgame")
        send("isready")
        until("readyok")
        send(f"position fen {fen}")
        start = time.perf_counter()
        send(f"go depth {args.depth}")
        lines = until("bestmove")
        elapsed += time.perf_counter() - start
        info = [line.split() for line in lines if line.startswith("info") and " nodes " in line][-1]
        count = int(info[info.index("nodes") + 1])
        best = lines[-1].split()[1]
        nodes += count
        digest.update(f"{fen} {best} {count}\n".encode())
    send("quit")
    code = proc.wait(timeout=10)
    if best != "d1d8" or code != 0:
        print(f"FAIL: mate in one gave {best}, exit code {code}")
        return 1

    signature = f"{nodes} {digest.hexdigest()[:16]}"
    print(f"{name[8:]}: rules OK, signature {signature}, {nodes / elapsed / 1000:.0f} knps")
    if args.out:
        Path(args.out).write_text(signature + "\n", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
