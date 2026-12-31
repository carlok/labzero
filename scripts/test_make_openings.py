import importlib.util
import json
import sys
from pathlib import Path

import chess

spec = importlib.util.spec_from_file_location("make_openings", Path(__file__).with_name("make-openings.py"))
mo = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mo)


def after(*moves):
    board = chess.Board()
    for move in moves:
        board.push_uci(move)
    return " ".join(board.fen().split()[:4])


E4 = after("e2e4")
E4_KNIGHT = after("e2e4", "g8f6")
D4 = after("d2d4")
C4 = after("c2c4")
CHECK = after("e2e4", "f7f6", "d1h5")


def choose(tmp_path, monkeypatch, capsys, *options, rows=None):
    rows = rows or [(E4, 20, None), (E4_KNIGHT, 30, None), (D4, -10, None), (C4, 0, None)]
    source, out = tmp_path / "source.jsonl", tmp_path / "out.epd"
    source.write_text("".join(json.dumps({"fen": f, "cp": cp, "mate": mate}) + "\n" for f, cp, mate in rows))
    monkeypatch.setattr(sys, "argv", ["make-openings", str(source), "--out", str(out), *options])
    mo.main()
    return [" ".join(line.split()[:4]) for line in out.read_text().splitlines()], capsys.readouterr().out


def test_pawns_are_all_that_counts():
    assert mo.pawns(E4) == mo.pawns(E4_KNIGHT) != mo.pawns(D4)
    assert mo.pawns("8/p2P4/8/8/8/8/8/KQ6 w - -") == "/".join(["." * 8, "p..P....", *["." * 8] * 6])


def test_one_position_for_each_arrangement_of_the_pawns(tmp_path, monkeypatch, capsys):
    chosen, said = choose(tmp_path, monkeypatch, capsys, "--count", "10")
    assert len(chosen) == 3 and {mo.pawns(f) for f in chosen} == {mo.pawns(f) for f in (E4, D4, C4)}
    assert "4 level positions, 3 chosen" in said
    assert choose(tmp_path, monkeypatch, capsys, "--count", "10")[0] == chosen, "the same seed, the same choice"
    assert len(choose(tmp_path, monkeypatch, capsys, "--count", "10", "--per-pawns", "2")[0]) == 4
    assert len(choose(tmp_path, monkeypatch, capsys, "--count", "2")[0]) == 2


def test_unsuitable_positions_are_left_out(tmp_path, monkeypatch, capsys):
    few = "4k3/pppp4/8/8/8/8/PPPP4/4K3 w - -"
    rows = [(E4, 71, None), (E4_KNIGHT, None, 3), (few, 0, None), (CHECK, 0, None), (D4, 70, None)]
    assert choose(tmp_path, monkeypatch, capsys, "--count", "10", rows=rows)[0] == [D4]


def test_positions_of_other_files_are_not_used_again(tmp_path, monkeypatch, capsys):
    other = tmp_path / "other.epd"
    other.write_text(E4 + " 0 1\n")
    chosen, _ = choose(tmp_path, monkeypatch, capsys, "--count", "10", "--not", str(other))
    assert sorted(chosen) == sorted([D4, C4])
